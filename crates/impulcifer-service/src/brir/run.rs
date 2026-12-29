use super::{
    BrirError, BrirEvents, Catalog,
    discovery::discover,
    eq_select::EqChoices,
    estimator::open_with_events,
    inputs::load_inputs_with_report,
    outputs::{by_side, low_end_summary_args, write_outputs_checked},
    sweep_grid::{recording_test_signal_mismatch, test_signal_mismatches},
};
use impulcifer_dsp::{
    DspError,
    channel_balance::ChannelBalance,
    fr::FrequencyResponse,
    itd::{AlignmentReport, Correction},
    pipeline::{StageObserver, StageProgress, run_pipeline, total_steps},
    stages::{equalize::AppliedEqualization, low_end::LowEndReport},
    virtual_bass::{VirtualBassMode, VirtualBassPlan, VirtualBassReport},
};
use impulcifer_jobs::registry::{JobContext, JobFailure};
use impulcifer_types::{
    config::{ProcessingConfig, parse_recording_speakers},
    error::ServiceError,
    ipc::ErrorCode,
    stages::StageKey,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub struct BrirRun {
    pub output_path: PathBuf,
    pub alignment: Value,
    pub low_end: Option<LowEndReport>,
    pub headphones: Value,
}

fn one_decimal(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn optional_integer(value: Option<f64>) -> Value {
    value.map_or(Value::Null, |value| json!(value.round() as i64))
}

fn optional_decimal(value: Option<f64>) -> Value {
    value.map_or(Value::Null, |value| json!(one_decimal(value)))
}

pub fn alignment_json(report: &AlignmentReport) -> Value {
    json!({
        "mode": report.mode,
        "head_radius_cm": one_decimal(report.head_radius_cm),
        "head_radius_source": report.head_radius_source,
        "yaw_deg": optional_decimal(report.yaw_deg),
        "common_offset_us": optional_integer(report.common_offset_us),
        "input_balance_db": optional_decimal(report.input_balance_db),
        "hf_asymmetry_db": optional_decimal(report.hf_asymmetry_db),
        "headphone_balance_db": optional_decimal(report.headphone_balance_db),
        "predicted_balance_db": optional_decimal(report.predicted_balance_db),
        "speakers": report.speakers.iter().map(|speaker| json!({
            "speaker": speaker.speaker,
            "measured_us": optional_integer(speaker.measured_us),
            "model_us": speaker.model_us.round() as i64,
            "target_us": optional_integer(speaker.target_us),
            "after_us": optional_integer(speaker.after_us),
            "applied_us": optional_integer(speaker.applied_us),
            "lf_ild_db": optional_decimal(speaker.lf_ild_db),
            "hf_ild_db": optional_decimal(speaker.hf_ild_db),
            "skipped": speaker.skipped,
        })).collect::<Vec<_>>(),
        "pairs": report.pairs.iter().map(|pair| json!({
            "left": pair.left,
            "right": pair.right,
            "sum_us": pair.sum_us.round() as i64,
            "yaw_deg": optional_decimal(pair.yaw_deg),
        })).collect::<Vec<_>>(),
    })
}

struct Events<'a> {
    ctx: &'a JobContext,
    catalog: &'a Catalog,
    step: usize,
    total: usize,
    same_fs: bool,
}
impl BrirEvents for Events<'_> {
    fn step(&mut self, key: &str, args: Value) -> Result<(), BrirError> {
        self.check_cancelled()?;
        self.step += 1;
        let message = self.catalog.translate(key, &args);
        // Python emits a PROGRESS log before its progress callback. Preserve both.
        self.ctx
            .log(json!({"level":"PROGRESS","message":message,"key":key}));
        // logger.step truncates to integer percent before service division by 100.
        self.ctx.progress(
            ((self.step as f64 / self.total as f64) * 100.0).trunc() / 100.0,
            json!({"message":message,"key":key}),
        );
        Ok(())
    }
    fn log(&mut self, level: &str, key: &str, args: Value) {
        self.ctx.log(json!({"level":level.to_ascii_uppercase(),"message":self.catalog.translate(key,&args),"key":key}));
    }
    fn check_cancelled(&self) -> Result<(), BrirError> {
        self.ctx.check_cancelled().map_err(|_| BrirError::Cancelled)
    }
    fn translate(&self, key: &str) -> String {
        self.catalog.translate(key, &json!({}))
    }
    fn cancel_token(&self) -> Option<impulcifer_types::audio::CancelToken> {
        Some(self.ctx.cancel.clone())
    }
}
fn stage_key(key: StageKey) -> Option<&'static str> {
    use StageKey::*;
    Some(match key {
        PlotPre => "cli_plotting_pre",
        CropAndAlign => "cli_cropping_responses",
        VirtualBass => "vbass_status_processing",
        MicDeviation => "cli_correcting_deviation",
        Equalize => "cli_equalizing",
        Decay => "cli_adjusting_decay",
        ChannelBalance => "cli_correcting_balance",
        Normalize => "cli_normalizing_gain",
        PlotPost => "cli_plotting_post",
        PlotResults => "cli_plotting_results",
        PlotAdditional => "cli_plotting_additional",
        InteractivePlots => "cli_generating_interactive",
        Resample => "cli_resampling",
        WriteBrirs => "cli_writing_brirs",
        TruehdLayouts => "cli_generating_truehd",
        Jamesdsp => "cli_generating_jamesdsp",
        Hangloose => "cli_generating_hangloose",
        _ => return None,
    })
}
struct Observer<'a, 'b> {
    events: &'a mut Events<'b>,
    config: &'a ProcessingConfig,
    channels: usize,
    decay_channels: usize,
    sample_rate: u32,
    previous: Option<StageKey>,
    vbass_crossover: Option<f64>,
    vbass_applied: bool,
    directory: &'a Path,
    estimator: &'a impulcifer_dsp::estimator::SweepEstimator,
    headphone: Option<(FrequencyResponse, FrequencyResponse)>,
    headphone_recordings: Option<&'a [(FrequencyResponse, FrequencyResponse)]>,
    alignment: Option<AlignmentReport>,
}
impl StageObserver for Observer<'_, '_> {
    fn on_virtual_bass(
        &mut self,
        plan: &VirtualBassPlan,
        report: Option<&VirtualBassReport>,
    ) -> Result<(), DspError> {
        match (plan.mode, plan.crossover) {
            (VirtualBassMode::Auto, Some(crossover)) => {
                if let Some(limiting) = plan.limiting_rolloff() {
                    self.events.log(
                        "info",
                        "cli_vbass_auto",
                        json!({"freq":crossover.round() as i64,"speaker":limiting.speaker,"rolloff":limiting.freq.round() as i64}),
                    );
                }
            }
            (VirtualBassMode::Auto, None) => {
                self.events.log("warning", "cli_vbass_auto_none", json!({}));
            }
            (VirtualBassMode::Manual, _) => {
                if let Some(rolloff) = plan.crossover_below_rolloff() {
                    self.events.log(
                        "warning",
                        "cli_vbass_below_rolloff",
                        json!({"freq":plan.crossover.unwrap().round() as i64,"speaker":rolloff.speaker,"rolloff":rolloff.freq.round() as i64}),
                    );
                }
            }
            (VirtualBassMode::Legacy, _) => {}
        }
        if let Some(report) = report {
            self.vbass_applied = true;
            self.events.log(
                "info",
                "cli_vbass_match",
                json!({"lo":report.band.0.round() as i64,"hi":report.band.1.round() as i64,"delay":format!("{:.1}",report.delay_samples as f64 * 1000.0 / self.sample_rate as f64)}),
            );
            // With Harman the room target's bass is swapped out, so the line
            // that says the bass follows the room target would be wrong.
            if report.target_shaped && !report.harman {
                self.events.log("info", "cli_vbass_room_target", json!({}));
            }
            if report.harman {
                self.events.log("info", "cli_vbass_harman", json!({}));
            }
            if report.harman_replaced_room {
                self.events.log("info", "cli_vbass_harman_room", json!({}));
            }
            if report.harman_matches_room {
                self.events.log("info", "cli_vbass_harman_same", json!({}));
            }
        }
        Ok(())
    }
    fn on_room_tuned(
        &mut self,
        report: &impulcifer_dsp::stages::room_tuning::TuningReport,
    ) -> Result<(), DspError> {
        if report.speakers.is_empty() {
            self.events
                .log("info", "cli_room_tuning_no_data", json!({}));
        } else {
            if report.f_ph == 0.0 {
                self.events.log("info", "cli_room_tuning_off", json!({}));
            }
            self.events.log("info", "cli_room_tuning", json!({"freq":report.f_ph.round() as u32,"delay":(report.delay_samples as f64 * 1000.0 / self.sample_rate as f64).round() as u32}));
        }
        for speaker in &report.speakers {
            if speaker.points == 1 {
                self.events.log(
                    "info",
                    "cli_room_tuning_single_point",
                    json!({"speaker":speaker.speaker}),
                );
            }
            if speaker.mismatch {
                self.events.log(
                    "warning",
                    "cli_room_tuning_mismatch",
                    json!({"speaker":speaker.speaker}),
                );
            }
            if speaker.weak() {
                let db = speaker.representation_mean_db().unwrap_or_default();
                self.events.log(
                    "warning",
                    "cli_room_tuning_weak",
                    json!({"speaker":speaker.speaker,"db":format!("{db:.1}")}),
                );
            }
            if self.config.room_tuning_level_match && speaker.level_difference_db.abs() > 2.0 {
                self.events.log("warning", "cli_room_tuning_level_inconsistent", json!({"speaker":speaker.speaker,"db":format!("{:.1}",speaker.level_difference_db)}));
            }
            if let Some(db) = speaker.pre_echo_warning_db() {
                self.events.log(
                    "warning",
                    "cli_room_tuning_preecho",
                    json!({"speaker":speaker.speaker,"db":format!("{db:.1}")}),
                );
            }
        }
        Ok(())
    }
    fn on_room_tuned2(
        &mut self,
        report: &impulcifer_dsp::stages::room_tuning2::Tuning2Report,
    ) -> Result<(), DspError> {
        if report.speakers.is_empty() {
            self.events
                .log("info", "cli_room_tuning_no_data", json!({}));
        } else if let Some(band) = &report.band {
            self.events.log("info", "cli_room_tuning2", json!({
                "mode": super::outputs::tuning2_mode_name(report.mode),
                "delay": (report.latency_samples as f64 * 1000.0 / report.fs as f64).round() as i64,
                "low": band.low.round() as i64, "high": band.high.round() as i64,
            }));
        }
        if let Some(band) = &report.band {
            match super::outputs::tuning2_high_key(band) {
                Some("cli_room_tuning2_high_no_volume") => self.events.log(
                    "warning",
                    "cli_room_tuning2_high_no_volume",
                    json!({}),
                ),
                Some("cli_room_tuning2_high") => self.events.log(
                    "info",
                    "cli_room_tuning2_high",
                    json!({
                        "basis":band.basis,
                        "factor":band.transition,
                        "schroeder":band.schroeder.map_or_else(|| "none".into(), |value| format!("{value:.0}")),
                        "band":band.lenient.map_or_else(|| "none".into(), |value| format!("{value:.0}")),
                        "band_t60":band.lenient_t60_s.map_or_else(|| "none".into(), |value| format!("{value:.2}")),
                        "high":format!("{:.0}",band.high),
                    }),
                ),
                Some(_) | None => {}
            }
        }
        if let Some(cutoff) = report.input_hp {
            self.events.log(
                "info",
                "cli_room_tuning2_input_hp",
                json!({"freq":format!("{cutoff:.1}")}),
            );
        }
        if self.config.room_tuning2_mimo && self.config.room_tuning2_mimo_early != 60.0 {
            self.events.log(
                "info",
                "cli_room_tuning2_mimo_early",
                json!({"ms":format!("{:.1}", self.config.room_tuning2_mimo_early)}),
            );
        }
        if !self.config.room_tuning2_bands.trim().is_empty()
            && let Some(band) = &report.band
        {
            let format_hz = |value: f64| {
                if value.fract() == 0.0 {
                    format!("{value:.0}")
                } else {
                    value.to_string()
                }
            };
            let bands = band
                .bands
                .iter()
                .map(|(low, high)| format!("{}-{}", format_hz(*low), format_hz(*high)))
                .collect::<Vec<_>>()
                .join(", ");
            self.events
                .log("info", "cli_room_tuning2_bands", json!({"bands":bands}));
        }
        if report.mode == impulcifer_types::config::Tuning2Mode::Zero {
            let mut inert = Vec::new();
            if report.lf_align {
                inert.push("room_tuning2_lf_align");
            }
            if report.hf_phase {
                inert.push("room_tuning2_hf_phase");
            }
            if !inert.is_empty() {
                self.events.log(
                    "info",
                    "cli_room_tuning2_zero_inert",
                    json!({"options":inert.join(", ")}),
                );
            }
        }
        for speaker in &report.speakers {
            if speaker.points == 1 {
                self.events.log(
                    "info",
                    "cli_room_tuning_single_point",
                    json!({"speaker":speaker.speaker}),
                );
            }
            if self.config.room_tuning2_low_protect {
                let rolloff = speaker
                    .rolloff_hz
                    .map_or_else(|| "none".to_owned(), |value| format!("{value:.1}"));
                self.events.log(
                    "info",
                    "cli_room_tuning2_low_protect",
                    json!({
                        "speaker":speaker.speaker,
                        "rolloff":rolloff,
                        "reduced":speaker.low_protect_reduced,
                        "cuts":speaker.low_protect_cuts,
                        "limited":speaker.low_protect_limited,
                    }),
                );
            }
            if self.config.room_tuning2_dip_limit
                && let Some((hz, depth, fill)) = speaker.limited_dips.first()
            {
                self.events.log(
                    "info",
                    "cli_room_tuning2_dip_limit",
                    json!({
                        "speaker":speaker.speaker,
                        "count":speaker.limited_dips.len(),
                        "hz":format!("{hz:.1}"),
                        "depth":format!("{depth:.1}"),
                        "fill":format!("{fill:.1}"),
                    }),
                );
            }
            if let Some(result) = &speaker.lf_align {
                self.events.log(
                    "info",
                    "cli_room_tuning2_lf_align",
                    json!({
                        "speaker":speaker.speaker,
                        "f_lin":format!("{:.1}", result.f_lin_hz),
                        "strength":format!("{:.1}", speaker.phase_strength),
                        "arrival":result.arrival_ms.map_or_else(|| "none".to_owned(), |value| format!("{value:.1}")),
                        "limited":result.limited,
                    }),
                );
            }
            if let Some(result) = &speaker.mode_decay {
                if result.cuts.is_empty() {
                    self.events.log(
                        "info",
                        "cli_room_tuning2_mode_decay_none",
                        json!({"speaker":speaker.speaker,"target":format!("{:.2}",result.target_t60_s)}),
                    );
                } else {
                    let cuts = result
                        .cuts
                        .iter()
                        .map(|cut| {
                            format!(
                                "{:.1} Hz {:.2} s -{:.1} dB",
                                cut.frequency_hz, cut.measured_t60_s, cut.depth_db
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.events.log(
                        "info",
                        "cli_room_tuning2_mode_decay",
                        json!({"speaker":speaker.speaker,"target":format!("{:.2}",result.target_t60_s),"count":result.cuts.len(),"cuts":cuts}),
                    );
                }
            }
            if let Some(result) = &speaker.hf_phase {
                if let Some(rotation) = result.rotation_deg {
                    self.events.log(
                        "info",
                        "cli_room_tuning2_hf_phase",
                        json!({"speaker":speaker.speaker,"rotation":format!("{rotation:.1}"),"limited":result.limited}),
                    );
                } else {
                    let high = speaker.bands.last().map_or(0.0, |band| band.1);
                    let low = high * 2_f64.sqrt();
                    self.events.log(
                        "info",
                        "cli_room_tuning2_hf_phase_none",
                        json!({"speaker":speaker.speaker,"low":low.round() as i64,"high":(8.0 * low).min(0.45 * report.fs as f64).round() as i64}),
                    );
                }
            }
            if self.config.room_tuning_level_match && speaker.level_difference_db.abs() > 2.0 {
                self.events.log("warning", "cli_room_tuning_level_inconsistent", json!({"speaker":speaker.speaker,"db":format!("{:.1}",speaker.level_difference_db)}));
            }
            if speaker.mismatch {
                self.events.log(
                    "warning",
                    "cli_room_tuning_mismatch",
                    json!({"speaker":speaker.speaker}),
                );
            }
            if speaker.weak {
                let db = super::outputs::tuning2_representation(speaker).unwrap_or_default();
                self.events.log(
                    "warning",
                    "cli_room_tuning_weak",
                    json!({"speaker":speaker.speaker,"db":format!("{db:.1}")}),
                );
            }
            if let Some(db) = speaker
                .pre_echo_channels
                .iter()
                .filter(|p| p.warns())
                .map(|p| p.after_db)
                .reduce(f64::max)
            {
                self.events.log(
                    "warning",
                    "cli_room_tuning2_preecho",
                    json!({"speaker":speaker.speaker,"db":format!("{db:.1}")}),
                );
            }
            if self.config.room_tuning2_mimo {
                let input = report
                    .mimo
                    .as_ref()
                    .and_then(|m| m.inputs.iter().find(|i| i.speaker == speaker.speaker));
                if let Some(input) = input.filter(|i| !i.supports.is_empty()) {
                    self.events.log("info", "cli_room_tuning2_mimo", json!({"speaker":speaker.speaker,"supports":input.supports.len(),"db":format!("{:.1}",input.level_db)}));
                } else {
                    self.events.log(
                        "info",
                        "cli_room_tuning2_mimo_off",
                        json!({"speaker":speaker.speaker}),
                    );
                }
                if let Some(limit) = input.and_then(|input| input.ear_limit.as_ref()) {
                    let ear = |index| if index == 0 { "left" } else { "right" };
                    if let Some(band) = &limit.band {
                        self.events.log(
                            "info",
                            "cli_room_tuning2_mimo_ear_band",
                            json!({
                                "speaker":speaker.speaker,
                                "scale":limit.scale_db.round() as i64,
                                "ear":ear(band.ear),
                                "lo":format!("{:.1}",band.lo),
                                "hi":format!("{:.1}",band.hi),
                                "db":format!("{:.1}",band.db),
                            }),
                        );
                    }
                    if let Some(tail) = &limit.tail {
                        self.events.log(
                            "info",
                            "cli_room_tuning2_mimo_ear_tail",
                            json!({
                                "speaker":speaker.speaker,
                                "scale":limit.scale_db.round() as i64,
                                "ear":ear(tail.ear),
                                "freq":format!("{:.1}",tail.hz),
                                "db":format!("{:.1}",tail.db),
                            }),
                        );
                    }
                }
            }
        }
        for pair in &report.pair_phase {
            for (ear, bands) in [("left", &pair.left), ("right", &pair.right)] {
                if bands.is_empty() {
                    continue;
                }
                self.events.log(
                    "info",
                    "cli_room_tuning2_pair_phase",
                    json!({
                        "a":pair.a,
                        "b":pair.b,
                        "ear":ear,
                        "spans":super::outputs::pair_phase_spans(bands),
                    }),
                );
            }
        }
        if !report.pair_phase.is_empty()
            && report.mode != impulcifer_types::config::Tuning2Mode::Zero
            && !report.lf_align
        {
            self.events
                .log("info", "cli_room_tuning2_pair_phase_hint", json!({}));
        }
        Ok(())
    }
    fn on_low_end(&mut self, report: &LowEndReport) -> Result<(), DspError> {
        if !report.exceeded {
            return Ok(());
        }
        let mut args = low_end_summary_args(report);
        if report.mode == "extend" {
            self.events.log("info", "cli_low_end_head_extended", args);
        } else if let Some((speaker, ear, loss)) = report
            .speakers
            .iter()
            .flat_map(|s| {
                [
                    (&s.speaker, "left", &s.left),
                    (&s.speaker, "right", &s.right),
                ]
            })
            .find(|(_, _, loss)| loss.db.abs() == report.worst_db)
        {
            args["speaker"] = json!(speaker);
            args["hz"] = json!(loss.hz.round() as i64);
            args["db"] = json!(format!("{:+.1}", loss.db));
            // One key per ear: the catalogues name the ear in their own words.
            let key = if ear == "left" {
                "cli_low_end_cut_warning_left"
            } else {
                "cli_low_end_cut_warning_right"
            };
            self.events.log("warning", key, args);
        }
        Ok(())
    }
    fn on_alignment(
        &mut self,
        report: &AlignmentReport,
        corrections: &[Correction],
    ) -> Result<(), DspError> {
        let mut report = report.clone();
        if self.config.do_headphone_compensation
            && let Some((left, right)) = &self.headphone
        {
            let differences: Vec<_> = left
                .frequency
                .iter()
                .zip(&left.raw)
                .zip(&right.raw)
                .filter_map(|((frequency, left), right)| {
                    (200.0..=2_000.0)
                        .contains(frequency)
                        .then_some(left - right)
                })
                .collect();
            if !differences.is_empty() {
                let headphone = differences.iter().sum::<f64>() / differences.len() as f64;
                report.headphone_balance_db = Some(headphone);
                // The channel balance stage runs after this report. A number
                // raises the right ear by that many dB; a method name equalises
                // the ears from the data, which removes the flat offset this
                // prediction is about.
                let channel_balance = self
                    .config
                    .channel_balance
                    .as_deref()
                    .and_then(|value| ChannelBalance::parse(value).ok());
                report.predicted_balance_db =
                    report
                        .input_balance_db
                        .map(|speaker| match channel_balance {
                            None => speaker - headphone,
                            Some(ChannelBalance::GainDb(gain)) => speaker - headphone - gain,
                            Some(_) => 0.0,
                        });
            }
        }
        let decimal =
            |value: Option<f64>| value.map_or_else(|| "?".into(), |value| format!("{value:.1}"));
        let integer = |value: Option<f64>| {
            value.map_or_else(|| "?".into(), |value| format!("{:.0}", value.round()))
        };
        let summary = by_side(
            report.yaw_deg,
            [
                "cli_itd_report_left",
                "cli_itd_report_right",
                "cli_itd_report",
            ],
        );
        self.events.log(
            "info",
            summary,
            json!({
                "yaw": decimal(report.yaw_deg.map(f64::abs)),
                "offset_us": integer(report.common_offset_us),
                "balance": decimal(report.input_balance_db),
            }),
        );
        if let (Some(speaker), Some(headphone), Some(predicted)) = (
            report.input_balance_db,
            report.headphone_balance_db,
            report.predicted_balance_db,
        ) {
            let values = json!({
                "speaker_db": format!("{speaker:.1}"),
                "headphone_db": format!("{headphone:.1}"),
                "predicted_db": format!("{predicted:.1}"),
            });
            if predicted.abs() >= 2.0 {
                self.events
                    .log("warning", "cli_itd_pairing_warning", values);
            } else {
                self.events.log("info", "cli_itd_pairing", values);
            }
        }
        if let Some(yaw) = report.yaw_deg.filter(|yaw| yaw.abs() >= 3.0) {
            let key = if yaw < 0.0 {
                "cli_itd_head_turned_right"
            } else {
                "cli_itd_head_turned_left"
            };
            let yaw = yaw.abs();
            self.events
                .log("warning", key, json!({"yaw":format!("{yaw:.1}")}));
        }
        let adjusted: Vec<_> = corrections
            .iter()
            .filter(|correction| !correction.skipped && correction.applied_us.abs() >= 0.5)
            .collect();
        if !adjusted.is_empty() {
            let max_us = adjusted
                .iter()
                .map(|correction| correction.applied_us.abs())
                .fold(0.0, f64::max);
            self.events.log(
                "info",
                "cli_itd_corrected",
                json!({
                    "mode":report.mode,
                    "count":adjusted.len(),
                    "max_us":max_us.round() as i64,
                }),
            );
        }
        for correction in corrections.iter().filter(|correction| correction.skipped) {
            self.events.log(
                "warning",
                "cli_itd_skipped",
                json!({
                    "speaker":correction.speaker,
                    "us":correction.applied_us.round() as i64,
                }),
            );
        }
        self.alignment = Some(report);
        Ok(())
    }
    fn on_equalized(&mut self, applied: &[AppliedEqualization]) -> Result<(), DspError> {
        self.check_cancelled()?;
        if let (Some((headphone_left, headphone_right)), Some((applied_left, applied_right))) = (
            self.headphone.as_ref(),
            super::plots::headphone_applied_curves(applied),
        ) {
            super::plots::headphones(
                &self.directory.join("plots/headphones.png"),
                headphone_left,
                headphone_right,
                Some((&applied_left, &applied_right)),
                self.headphone_recordings,
            )?;
        }
        Ok(())
    }
    fn on_mic_deviation(
        &mut self,
        analysis: &impulcifer_dsp::mic_deviation::MicDeviationAnalysis,
    ) -> Result<(), DspError> {
        if self.config.mic_deviation_debug_plots {
            self.check_cancelled()?;
            super::plots::mic_deviation(
                &self.directory.join("plots/microphone_deviation_v4.png"),
                analysis,
            )?;
        }
        Ok(())
    }
    fn on_plot(
        &mut self,
        key: StageKey,
        hrir: &impulcifer_dsp::hrir::Hrir,
    ) -> Result<(), DspError> {
        self.check_cancelled()?;
        let token = self.events.cancel_token();
        let cancelled = move || token.as_ref().is_some_and(|t| t.is_cancelled());
        let outcome =
            super::plots::render_stage(self.directory, key, hrir, self.estimator, &cancelled)?;
        // 2.x _stage_interactive_plots: per-panel warnings, then success or "none".
        if let Some(outcome) = outcome {
            for (title, error) in &outcome.errors {
                self.events.log(
                    "warning",
                    "cli_warning_interactive_plot_error",
                    json!({"title": title, "error": error}),
                );
            }
            match &outcome.path {
                Some(path) => self.events.log(
                    "success",
                    "cli_success_interactive_saved",
                    json!({"path": path.display().to_string()}),
                ),
                None => self
                    .events
                    .log("warning", "cli_warning_no_interactive", json!({})),
            }
        }
        Ok(())
    }
    fn on_stage(&mut self, progress: StageProgress) {
        let key = progress.key;
        if self.previous == Some(StageKey::VirtualBass) && self.vbass_applied {
            self.events
                .log("success", "vbass_status_complete", json!({}));
        }
        self.previous = Some(key);
        if key == StageKey::Resample && self.events.same_fs {
            return;
        }
        if let Some(cli) = stage_key(key) {
            let _ = self.events.step(
                cli,
                if key == StageKey::Resample {
                    json!({"fs":self.config.fs})
                } else {
                    json!({})
                },
            );
        }
        if key == StageKey::MicDeviationSkipped {
            self.events
                .log("warning", "cli_mic_deviation_skipped_hpcomp", json!({}));
        }
        if key == StageKey::VirtualBass {
            self.events
                .log("info", "vbass_status_processing", json!({}));
            if let Some(crossover) = self.vbass_crossover {
                if crossover >= self.sample_rate as f64 / 2.0 {
                    self.events.log("error", "vbass_error_sr_limit", json!({}));
                } else if crossover > 300.0 {
                    self.events.log(
                        "warning",
                        "vbass_warning_high_crossover",
                        json!({"freq":crossover.round() as i64}),
                    );
                }
            }
        }
        if key == StageKey::Decay && self.decay_channels > 0 {
            self.events.log(
                "info",
                "cli_info_parallel_decay",
                json!({"count":self.decay_channels}),
            );
        }
        if key == StageKey::Equalize {
            // The 2.x line reads "(Python {version}, GIL {status})"; the Rust
            // pipeline has its own wording with the worker thread count.
            self.events.log(
                "info",
                "cli_info_parallel_threads",
                json!({"threads":rayon::current_num_threads()}),
            );
            self.events.log(
                "info",
                "cli_info_parallel_eq",
                json!({"count":self.channels}),
            );
        }
        if key == StageKey::WriteBrirs && self.config.remove_silent_channels {
            self.events
                .log("warning", "cli_warning_compact_channels", json!({}));
        }
    }
    fn check_cancelled(&self) -> Result<(), DspError> {
        self.events
            .check_cancelled()
            .map_err(|_| DspError::InvalidArgument("cancelled".into()))
    }
}
pub fn run_brir(
    config: &ProcessingConfig,
    i18n: &Catalog,
    ctx: &JobContext,
) -> Result<BrirRun, JobFailure> {
    run_with_data(config, i18n, ctx, &crate::default_data_dir())
}
pub(crate) fn run_with_data(
    config: &ProcessingConfig,
    i18n: &Catalog,
    ctx: &JobContext,
    data_dir: &Path,
) -> Result<BrirRun, JobFailure> {
    run_with_choices(config, &EqChoices::default(), i18n, ctx, data_dir)
}
/// `run_with_data` with the custom EQ slots of an IPC request applied over
/// the folder discovery.
pub(crate) fn run_with_choices(
    config: &ProcessingConfig,
    eq: &EqChoices,
    i18n: &Catalog,
    ctx: &JobContext,
    data_dir: &Path,
) -> Result<BrirRun, JobFailure> {
    let result = (|| -> Result<BrirRun, BrirError> {
        let mut events = Events {
            ctx,
            catalog: i18n,
            step: 0,
            total: total_steps(config),
            same_fs: false,
        };
        events.log(
            "info",
            "cli_starting_brir_generation",
            json!({"total_steps":events.total}),
        );
        events.check_cancelled()?;
        let mut dir = discover(Path::new(config.dir_path.as_deref().unwrap_or("")), config)?;
        eq.apply(&mut dir.eq);
        let recording_source = config
            .brir_recording_file
            .as_deref()
            .filter(|file| !file.trim().is_empty())
            .map(|file| {
                let entries = parse_recording_speakers(
                    config
                        .brir_recording_speakers
                        .as_deref()
                        .unwrap_or_default(),
                )
                .map_err(BrirError::Unsupported)?;
                Ok::<_, BrirError>((PathBuf::from(file), entries.len()))
            })
            .transpose()?;
        let recording_sweep = config
            .brir_recording_sweep
            .as_deref()
            .is_some_and(|sweep| !sweep.trim().is_empty());
        events.step("cli_creating_estimator", json!({}))?;
        let estimator = open_with_events(
            &dir,
            config.test_signal.as_deref(),
            data_dir,
            config.brir_measurement_file.is_some(),
            recording_source
                .as_ref()
                .map(|(path, entries)| (path.as_path(), *entries)),
            recording_sweep,
            Some(&mut events),
        )?;
        events.same_fs = config.fs == Some(estimator.fs);
        // A test signal the recordings were not made with gives responses
        // that mean nothing, often without any error: say so before the work.
        let signal_seconds = estimator.test_signal.len() as f64 / f64::from(estimator.fs);
        let mut mismatches = test_signal_mismatches(
            &dir,
            config.brir_measurement_file.is_none() && recording_source.is_none(),
            config.do_headphone_compensation && config.headphone_measurement_file.is_none(),
            estimator.fs,
            estimator.test_signal.len(),
        );
        if !recording_sweep
            && let Some((path, entries)) = &recording_source
            && let Some(mismatch) = recording_test_signal_mismatch(
                path,
                *entries,
                estimator.fs,
                estimator.test_signal.len(),
            )
        {
            mismatches.insert(0, mismatch);
        }
        for mismatch in mismatches {
            events.log(
                "warning",
                "cli_warning_test_signal_mismatch",
                json!({
                    "file":mismatch.file,
                    "recording":format!("{:.2}", mismatch.seconds),
                    "signal":format!("{signal_seconds:.2}"),
                }),
            );
        }
        events.check_cancelled()?;
        let (inputs, report) = load_inputs_with_report(&dir, &estimator, config, &mut events)?;
        let vbass_crossover = inputs
            .vbass
            .as_ref()
            .map_or(Some(config.vbass_freq as f64), |plan| plan.crossover);
        let headphone = inputs
            .headphone
            .as_ref()
            .map(|hp| (hp.left.clone(), hp.right.clone()));
        let channels = inputs
            .hrir
            .speakers
            .iter()
            .map(|s| usize::from(s.left.is_some()) + usize::from(s.right.is_some()))
            .sum();
        let decay_channels = inputs
            .hrir
            .speakers
            .iter()
            .filter(|s| match &config.decay {
                Some(impulcifer_types::config::DecaySpec::Uniform(_)) => true,
                Some(impulcifer_types::config::DecaySpec::PerChannel(m)) => {
                    m.contains_key(&s.speaker)
                }
                None => false,
            })
            .map(|s| usize::from(s.left.is_some()) + usize::from(s.right.is_some()))
            .sum();
        let mut observer = Observer {
            events: &mut events,
            config,
            channels,
            decay_channels,
            sample_rate: estimator.fs,
            previous: None,
            vbass_crossover,
            vbass_applied: config.vbass_mode == "legacy",
            directory: &dir.dir,
            estimator: &estimator,
            headphone,
            headphone_recordings: report.as_ref().map(|r| r.recordings.as_slice()),
            alignment: None,
        };
        let mut outputs = run_pipeline(config, inputs, &mut observer)?;
        if let Some(alignment) = observer.alignment.take() {
            outputs.alignment = alignment;
        }
        events.check_cancelled()?;
        let written = write_outputs_checked(
            &dir.dir,
            &outputs,
            config,
            i18n,
            &estimator,
            &mut events,
            report.as_ref(),
        )?;
        events.check_cancelled()?;
        Ok(BrirRun {
            output_path: written.hesuvi,
            alignment: alignment_json(&outputs.alignment),
            low_end: outputs.low_end,
            headphones: report.map_or(Value::Null, |r| {
                json!({
                    "files":r.files,
                    "spread":r.spread.iter().map(|band| json!({
                        "lo_hz":band.lo_hz, "hi_hz":band.hi_hz,
                        "left_db":band.left_db, "right_db":band.right_db,
                    })).collect::<Vec<_>>(),
                })
            }),
        })
    })();
    // An observer cancellation is carried through a DSP error; retain the job contract.
    ctx.check_cancelled()?;
    let run = result.map_err(BrirError::failure)?;
    ensure_output(&run.output_path)?;
    Ok(run)
}
pub fn ensure_output(path: &Path) -> Result<(), JobFailure> {
    if path.is_file() {
        Ok(())
    } else {
        Err(ServiceError::new(
            ErrorCode::OutputMissing,
            "BRIR processing finished without producing hesuvi.wav.",
            json!({"output_path":path}),
            false,
        )
        .into())
    }
}
