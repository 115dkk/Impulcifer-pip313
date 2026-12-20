use super::{BrirError, BrirEvents, discovery::MeasurementDir};
use impulcifer_dsp::{
    estimator::SweepEstimator,
    fr::FrequencyResponse,
    hrir::{Hrir, NO_VALID_COLUMNS, SpeakerIrs, ingest_recording},
    pipeline::{LfeInputs, PipelineInputs},
    stages::{
        eq_files::{finalize_eq, looks_like_eqapo_config, read_eq_settings, select_eq_pair},
        eqapo::EqApoLoader,
        headphone::{
            HeadphoneCompensation, HeadphoneSpreadBand, headphone_compensation,
            headphone_compensation_average,
        },
        lfe,
        low_end::{self, HeadMode},
        room::{self, FrCombination, RoomCorrectionOptions, RoomFrs, RoomTerm},
    },
    virtual_bass::{VirtualBassMode, VirtualBassPlan},
};
use impulcifer_io::{read_wav, write_wav};
use impulcifer_types::{
    config::ProcessingConfig,
    constants::{HEXADECAGONAL_TRACK_ORDER, Side},
};
use rayon::prelude::*;
use serde_json::{Value, json};
use std::path::Path;

fn empty(fs: u32) -> Hrir {
    Hrir {
        fs,
        speakers: Vec::new(),
    }
}
/// Seconds of silence the recorder plays before every sweep.
const SILENCE: f64 = 2.0;
fn ingest(
    hrir: &mut Hrir,
    path: &Path,
    names: &[&str],
    side: Option<Side>,
    estimator: &SweepEstimator,
) -> Result<(), BrirError> {
    let wav = read_wav(path)?;
    hrir.open_recording_samples(
        estimator,
        wav.sample_rate,
        &wav.tracks,
        names,
        side,
        SILENCE,
    )?;
    Ok(())
}
/// The two earcups of a headphone recording, FL then FR, cut with the job's
/// test signal as 2.x cuts them. A recording made with another test signal
/// rarely holds two sweeps of this one: with one, FR has no response and the
/// compensation only said that the right earcup is missing; with none, the
/// job ended in the ingestion's text about columns. Both end here instead, in
/// an error that names the test signal and carries the lengths.
fn open_headphones(path: &Path, estimator: &SweepEstimator) -> Result<Hrir, BrirError> {
    let fs = estimator.fs;
    let wav = read_wav(path)?;
    let mut hp = empty(fs);
    let opened = hp.open_recording_samples(
        estimator,
        wav.sample_rate,
        &wav.tracks,
        &["FL", "FR"],
        None,
        SILENCE,
    );
    let no_sweep = matches!(
        &opened,
        Err(impulcifer_dsp::DspError::InvalidArgument(text)) if text.starts_with(NO_VALID_COLUMNS)
    );
    if !no_sweep {
        opened?;
    }
    let left = hp.get("FL").is_some_and(|s| s.left.is_some());
    let right = hp.get("FR").is_some_and(|s| s.right.is_some());
    if !(left && right) {
        let seconds = |samples: usize| samples as f64 / f64::from(fs);
        let sweep_seconds = seconds(estimator.test_signal.len());
        return Err(BrirError::HeadphoneTestSignal {
            path: path.to_path_buf(),
            recording_seconds: seconds(wav.tracks.first().map_or(0, Vec::len)),
            sweep_seconds,
            needed_seconds: 2.0 * (SILENCE + sweep_seconds),
        });
    }
    Ok(hp)
}
fn open_measurements(
    dir: &MeasurementDir,
    estimator: &SweepEstimator,
    config: &ProcessingConfig,
    events: &mut dyn BrirEvents,
) -> Result<(Hrir, Vec<SpeakerIrs>), BrirError> {
    if let Some(file) = &config.brir_measurement_file {
        let path = std::path::PathBuf::from(file);
        if !dir.recordings.is_empty() {
            events.log(
                "info",
                "cli_brir_measurement_file_replaces_folder",
                json!({"count":dir.recordings.len()}),
            );
        }
        let (hrir, lfe, _) = super::measurement_file::load_brir(
            &path,
            config.brir_measurement_map.as_deref().unwrap_or(""),
            estimator.fs,
            events,
        )?;
        return Ok((hrir, lfe));
    }
    if let Some(file) = config
        .brir_recording_file
        .as_deref()
        .filter(|file| !file.trim().is_empty())
    {
        if !dir.recordings.is_empty() {
            events.log(
                "info",
                "cli_brir_recording_replaces_folder",
                json!({"count":dir.recordings.len()}),
            );
        }
        let path = std::path::PathBuf::from(file);
        let sweep = config
            .brir_recording_sweep
            .as_deref()
            .filter(|sweep| !sweep.trim().is_empty())
            .map(std::path::PathBuf::from);
        return super::recording_file::load(
            &path,
            config
                .brir_recording_speakers
                .as_deref()
                .unwrap_or_default(),
            sweep.as_deref(),
            estimator,
            events,
        );
    }
    let mut hrir = empty(estimator.fs);
    for (path, names) in &dir.recordings {
        events.check_cancelled()?;
        ingest(
            &mut hrir,
            path,
            &names.iter().map(String::as_str).collect::<Vec<_>>(),
            None,
            estimator,
        )?;
    }
    Ok((hrir, Vec::new()))
}

fn external_format(format: impulcifer_io::external::ExternalFormat) -> &'static str {
    match format {
        impulcifer_io::external::ExternalFormat::Rew => "REW",
        impulcifer_io::external::ExternalFormat::Dirac => "Dirac Live",
    }
}
fn csv(path: &Path) -> Result<FrequencyResponse, BrirError> {
    let text = std::fs::read_to_string(path)?;
    Ok(FrequencyResponse::parse_csv(
        path.file_stem().and_then(|s| s.to_str()).unwrap_or(""),
        &text.replace("\r\n", "\n").replace('\r', "\n"),
    )?)
}
/// Python's text decoding for eq files: utf-8-sig first, then cp1252.
pub(crate) fn decode_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.trim_start_matches('\u{feff}').to_owned(),
        Err(_) => bytes.iter().map(|b| cp1252(*b)).collect(),
    }
    .replace("\r\n", "\n")
    .replace('\r', "\n")
}
/// File access for `Include:` and `Convolution:` lines of an EqualizerAPO
/// config (the dsp parser is file-free; core/eqapo.py:593-600, 860-874).
pub(crate) struct EqFileLoader;
impl EqApoLoader for EqFileLoader {
    fn read_text(&mut self, path: &Path) -> Result<String, String> {
        std::fs::read(path)
            .map(|bytes| decode_text(&bytes))
            .map_err(|e| e.to_string())
    }
    fn read_wav(&mut self, path: &Path) -> Result<(u32, Vec<Vec<f64>>), String> {
        read_wav(path)
            .map(|w| (w.sample_rate, w.tracks))
            .map_err(|e| e.to_string())
    }
}
/// Python `%g` for the preamp report (core/pipeline_stages.py:254-258).
fn fmt_g(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        let s = format!("{v:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}
const EQAPO_MAX_BYPASS_WARNINGS: usize = 20;
/// Python _read_eq_settings, core/pipeline_stages.py:199-291: a plain CSV or
/// an EqualizerAPO config, returning (left, right-when-channel-split).
fn eq(
    path: Option<&Path>,
    fs: u32,
    events: &mut dyn BrirEvents,
) -> Result<Option<(FrequencyResponse, Option<FrequencyResponse>)>, BrirError> {
    let Some(path) = path else {
        return Ok(None);
    };
    let text = decode_text(&std::fs::read(path)?);
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let file = path.file_name().unwrap().to_string_lossy().into_owned();
    if !looks_like_eqapo_config(&text) {
        let raw = FrequencyResponse::parse_csv(name, &text)?;
        if raw.error.is_empty() && !raw.raw.is_empty() {
            events.log("info", "cli_eq_plain_gain_curve", json!({"file":file}));
        }
    }
    let frequency = impulcifer_dsp::fr::generate_frequencies(10.0, f64::from(fs) / 2.0, 1.01);
    let (left, right, report) = read_eq_settings(
        name,
        &text,
        fs,
        &frequency,
        path.parent(),
        &mut EqFileLoader,
    )?;
    if let Some(report) = report {
        events.log(
            "info",
            "cli_eqapo_detected",
            json!({"file":file,"applied":report.applied.len(),"bypassed":report.bypassed.len(),"skipped":report.skipped_count}),
        );
        if report.preamp_left != 0.0 || report.preamp_right != 0.0 {
            events.log(
                "info",
                "cli_eqapo_preamp",
                json!({"left":fmt_g(report.preamp_left),"right":fmt_g(report.preamp_right)}),
            );
        }
        for item in report.bypassed.iter().take(EQAPO_MAX_BYPASS_WARNINGS) {
            let reason = events.translate(&format!("cli_eqapo_reason_{}", item.reason));
            events.log(
                "warning",
                "cli_eqapo_bypassed_line",
                json!({"line":item.line_number,"command":item.command,"reason":reason}),
            );
        }
        if report.bypassed.len() > EQAPO_MAX_BYPASS_WARNINGS {
            events.log(
                "warning",
                "cli_eqapo_bypassed_more",
                json!({"count":report.bypassed.len() - EQAPO_MAX_BYPASS_WARNINGS}),
            );
        }
        if report.channel_split {
            events.log("info", "cli_eqapo_channel_split", json!({}));
        }
    }
    Ok(Some((left, right)))
}
fn shared_level_speakers(brir: &Hrir, room: &Hrir) -> usize {
    brir.speakers
        .iter()
        .filter(|speaker| {
            speaker.left.is_some()
                && speaker.right.is_some()
                && room
                    .get(&speaker.speaker)
                    .is_some_and(|room| room.left.is_some() || room.right.is_some())
        })
        .count()
}

fn scale_lfe_pair(pair: &SpeakerIrs, left_db: f64, right_db: f64) -> SpeakerIrs {
    let mut pair = pair.clone();
    for (response, db) in [(&mut pair.left, left_db), (&mut pair.right, right_db)] {
        let scalar = 10.0_f64.powf(db / 20.0);
        if let Some(response) = response {
            response
                .data
                .iter_mut()
                .for_each(|sample| *sample *= scalar);
        }
    }
    pair
}

fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    if (0x80..0xa0).contains(&b) {
        HIGH[(b - 0x80) as usize]
    } else {
        char::from(b)
    }
}
pub fn load_inputs(
    dir: &MeasurementDir,
    estimator: &SweepEstimator,
    config: &ProcessingConfig,
    events: &mut dyn BrirEvents,
) -> Result<PipelineInputs, BrirError> {
    load_inputs_with_report(dir, estimator, config, events).map(|(inputs, _)| inputs)
}

pub(crate) fn load_inputs_with_report(
    dir: &MeasurementDir,
    estimator: &SweepEstimator,
    config: &ProcessingConfig,
    events: &mut dyn BrirEvents,
) -> Result<(PipelineInputs, Option<HeadphoneReport>), BrirError> {
    let fs = estimator.fs;
    let mode = VirtualBassMode::parse(&config.vbass_mode)
        .ok_or_else(|| impulcifer_dsp::DspError::InvalidArgument("invalid vbass_mode".into()))?;
    let mut opened_hrir = None;
    let mut vbass_plan = None;
    if config.vbass && mode != VirtualBassMode::Legacy {
        let (hrir, lfe) = open_measurements(dir, estimator, config, events)?;
        let mut cropped = hrir.clone();
        // Room correction needs the crossover before the pipeline starts.
        // Use the same uncropped pair and decision as CropAndAlign. In warn
        // mode the head is known without running the analysis twice.
        let head_ms = if config.head_mode == "extend" {
            low_end::assess(&hrir, config.head_ms, HeadMode::Extend)?.effective_head_ms
        } else {
            config.head_ms
        };
        cropped.crop_heads(head_ms)?;
        cropped.crop_tails(estimator)?;
        vbass_plan = Some(VirtualBassPlan::resolve(
            mode,
            config.vbass_freq as f64,
            &cropped,
        )?);
        opened_hrir = Some((hrir, lfe));
    }
    let mut room_result = None;
    let mut room_lfe_pairs = Vec::new();
    let mut room_lfe_corrections: Vec<(String, Side, lfe::LfeCorrection)> = Vec::new();
    let mut room_speakers_uncropped = None;
    let mut prepared_room_calibration = None;
    if config.do_room_correction {
        events.step("cli_running_room_correction", json!({}))?;
        // Python _open_room_target: a target path that is not a file, even one
        // asked for with --room_target, is a flat target rather than an error.
        let target_csv = dir
            .room
            .target
            .as_deref()
            .filter(|p| p.is_file())
            .map(csv)
            .transpose()?;
        let target = room::prepare_room_target(target_csv.as_ref(), fs)?;
        if let Some(plan) = &mut vbass_plan {
            plan.room_correction_target = Some(target.clone());
            if matches!(config.room_mode.as_str(), "tuning" | "tuning2")
                || config.room_range != "legacy"
            {
                plan.room_target = Some(target.clone());
            }
        }
        events.check_cancelled()?;
        let mut project_calibration = None;
        let mut rir = if let Some(path) = &config.room_measurement_file {
            // Read in place like room_target and room_mic_calibration, so the
            // job and inspect_room_measurements open the same file.
            let path = std::path::PathBuf::from(path);
            let (rir, lfe_pairs, calibration, format) = super::measurement_file::load_room(
                &path,
                config.room_measurement_map.as_deref().unwrap_or(""),
                fs,
            )?;
            room_lfe_pairs = lfe_pairs;
            project_calibration = calibration;
            if !dir.room.recordings.is_empty() {
                events.log(
                    "info",
                    "cli_room_measurement_file_replaces_folder",
                    json!({"count":dir.room.recordings.len()}),
                );
            }
            let count: usize = rir
                .speakers
                .iter()
                .map(|s| usize::from(s.left.is_some()) + usize::from(s.right.is_some()))
                .sum();
            events.log("info", "cli_room_measurement_file_loaded", json!({"file":path.file_name().unwrap_or_default().to_string_lossy(),"format":match format { impulcifer_io::external::ExternalFormat::Rew => "REW", impulcifer_io::external::ExternalFormat::Dirac => "Dirac Live" },"count":count}));
            rir
        } else {
            empty(fs)
        };
        let calibration = match dir.room.calibration.as_deref() {
            Some(path) => Some(csv(path)?),
            None => {
                if project_calibration.is_some() {
                    events.log(
                        "info",
                        "cli_room_measurement_file_mic_calibration",
                        json!({}),
                    );
                }
                project_calibration
            }
        }
        .as_ref()
        .map(|fr| room::prepare_mic_calibration(fr, fs))
        .transpose()?;
        prepared_room_calibration = calibration.clone();
        let mut room_pairs = Vec::new();
        if config.room_measurement_file.is_none() {
            // Each worker consults the job before its decode, so a cancel still
            // stops at the next recording instead of after the whole batch.
            let token = events.cancel_token();
            let room_recordings: Vec<_> = dir
                .room
                .recordings
                .par_iter()
                .map(|(path, names)| {
                    if token.as_ref().is_some_and(|t| t.is_cancelled()) {
                        return Err(BrirError::Cancelled);
                    }
                    let wav = read_wav(path)?;
                    let speakers = names
                        .speakers
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>();
                    let incoming = ingest_recording(
                        estimator,
                        fs,
                        wav.sample_rate,
                        &wav.tracks,
                        &speakers,
                        names.side,
                        2.0,
                    )?;
                    Ok(incoming)
                })
                .collect();
            let room_recordings = room_recordings
                .into_iter()
                .collect::<Result<Vec<_>, BrirError>>()?;
            for ((_, names), incoming) in dir.room.recordings.iter().zip(room_recordings) {
                events.check_cancelled()?;
                rir.merge_recording(incoming);
                if matches!(config.room_mode.as_str(), "tuning" | "tuning2") {
                    room_pairs.extend(impulcifer_dsp::stages::room_tuning::recording_pairs(
                        &rir,
                        &names.speakers,
                        names.side,
                    ));
                }
            }
        }
        let generic = if matches!(config.room_mode.as_str(), "tuning" | "tuning2") {
            if dir.room.generic.is_some() {
                events.log("info", "cli_room_tuning_room_wav_ignored", json!({}));
            }
            Vec::new()
        } else if let Some(path) = &dir.room.generic {
            let wav = read_wav(path)?;
            room::split_generic_room_recording(estimator, wav.sample_rate, &wav.tracks)?
        } else {
            Vec::new()
        };
        if !room_lfe_pairs.is_empty() {
            room_speakers_uncropped = Some(rir.clone());
            for pair in &room_lfe_pairs {
                for (side, response) in [(Side::Left, &pair.left), (Side::Right, &pair.right)] {
                    if let Some(response) = response {
                        room_lfe_corrections.push((
                            pair.speaker.clone(),
                            side,
                            lfe::room_correction(
                                response,
                                &target,
                                prepared_room_calibration.as_ref(),
                            )?,
                        ));
                    }
                }
            }
        }
        let options = RoomCorrectionOptions {
            fr_combination_method: if config.fr_combination_method == "conservative" {
                FrCombination::Conservative
            } else {
                FrCombination::Average
            },
            specific_limit: config.specific_limit,
            generic_limit: config.generic_limit,
            range: room::RoomRange::parse(&config.room_range).ok_or_else(|| {
                impulcifer_dsp::DspError::InvalidArgument("invalid room_range".into())
            })?,
            room_volume: config.room_volume,
            schroeder_freq: config.schroeder_freq,
            max_boost_db: config.room_max_boost,
            vbass_crossover: if !config.vbass {
                None
            } else if let Some(plan) = &vbass_plan {
                plan.crossover
            } else {
                Some(config.vbass_freq as f64)
            },
        };
        room_result = if config.room_mode == "tuning2" {
            use impulcifer_dsp::stages::room_tuning2::{
                MimoOptions, PositionPolicy, RcOptions, Tuning2Options,
            };
            Some(room::room_correction_tuning2(
                &rir,
                &target,
                calibration.as_ref(),
                &Tuning2Options {
                    rc: RcOptions {
                        mode: impulcifer_types::config::Tuning2Mode::parse(
                            &config.room_tuning2_mode,
                        )
                        .ok_or_else(|| {
                            impulcifer_dsp::DspError::InvalidArgument(
                                "invalid room_tuning2_mode".into(),
                            )
                        })?,
                        max_boost: config.room_tuning2_max_boost,
                        low: config.room_tuning2_low,
                        high: config.room_tuning2_high.parse().ok(),
                        schroeder: config.schroeder_freq,
                        room_volume: config.room_volume,
                        policy: PositionPolicy::Symmetric,
                        dip_limit: config.room_tuning2_dip_limit,
                        low_protect: config.room_tuning2_low_protect,
                        extra_bands: config.room_tuning2_bands(),
                        lf_align: config.room_tuning2_lf_align,
                        mode_decay: config.room_tuning2_mode_decay,
                        hf_phase: config.room_tuning2_hf_phase,
                        high_basis: config.room_tuning2_high_basis.clone(),
                        high_transition: config.room_tuning2_high_transition,
                    },
                    level_match: config.room_tuning_level_match,
                    mimo: config.room_tuning2_mimo.then(|| MimoOptions {
                        fsiso: config.room_tuning2_fsiso,
                        low: config.room_tuning2_mimo_low.parse().ok(),
                        input_hp: config.room_tuning2_input_hp.parse().ok(),
                        early_ms: config.room_tuning2_mimo_early,
                        ear_guard: config.room_tuning2_mimo_ear_guard,
                    }),
                    input_hp: config.room_tuning2_input_hp.parse().ok(),
                    pairs: room_pairs,
                },
            )?)
        } else if config.room_mode == "tuning" {
            Some(room::room_correction_tuning(
                &mut rir,
                &generic,
                &target,
                calibration.as_ref(),
                estimator,
                &options,
                &impulcifer_dsp::stages::room_tuning::TuningOptions {
                    delay: impulcifer_types::config::TuningDelay::parse(&config.room_tuning_delay)
                        .ok_or_else(|| {
                            impulcifer_dsp::DspError::InvalidArgument(
                                "invalid room_tuning_delay".into(),
                            )
                        })?,
                    phase_limit: impulcifer_types::config::PhaseLimit::parse(
                        &config.room_tuning_phase_limit,
                    )
                    .ok_or_else(|| {
                        impulcifer_dsp::DspError::InvalidArgument(
                            "invalid room_tuning_phase_limit".into(),
                        )
                    })?,
                    max_boost: config.room_tuning_max_boost,
                    curtain: config.room_tuning_curtain,
                    level_match: config.room_tuning_level_match,
                    pairs: room_pairs,
                    ..Default::default()
                },
            )?)
        } else {
            room::room_correction(
                &mut rir,
                &generic,
                &target,
                calibration.as_ref(),
                estimator,
                &options,
            )?
        };
        if let Some(d) = room_result.as_ref().and_then(|r| r.diagnostics.as_ref()) {
            use impulcifer_dsp::stages::room_v2::{RolloffSource, SchroederSource};
            events.log(
                "info",
                "cli_room_range",
                json!({"range":d.range.as_str(), "f_hi":d.f_hi.round() as i64}),
            );
            let s = &d.schroeder;
            let (level, key, args) = match s.source {
                SchroederSource::Override => (
                    "info",
                    "cli_room_schroeder_override",
                    json!({"freq":s.freq.round() as i64}),
                ),
                SchroederSource::Fallback => (
                    "warning",
                    "cli_room_schroeder_fallback",
                    json!({"freq":s.freq.round() as i64}),
                ),
                SchroederSource::Volume => (
                    "info",
                    "cli_room_schroeder",
                    json!({"freq":s.freq.round() as i64,"t60":format!("{:.2}",s.t60.unwrap()),"volume":format!("{:.1}",s.volume.unwrap())}),
                ),
                SchroederSource::AssumedVolume => (
                    "info",
                    "cli_room_schroeder_assumed",
                    json!({"freq":s.freq.round() as i64,"t60":format!("{:.2}",s.t60.unwrap())}),
                ),
            };
            events.log(level, key, args);
            for ear in &d.ears {
                let side = match ear.side {
                    Some(Side::Left) => "left",
                    Some(Side::Right) => "right",
                    _ => "both",
                };
                if let Some(r) = ear.rolloff {
                    events.log(
                        "info",
                        match r.source {
                            RolloffSource::Slope => "cli_room_rolloff",
                            RolloffSource::Snr => "cli_room_rolloff_snr",
                        },
                        json!({"speaker":ear.speaker,"side":side,"freq":r.freq.round() as i64}),
                    );
                }
                if !ear.snr_available {
                    events.log(
                        "warning",
                        "cli_room_snr_unavailable",
                        json!({"speaker":ear.speaker,"side":side}),
                    );
                }
                if let Some(rms) = ear.residual_rms_db.filter(|r| *r > 3.0) {
                    events.log("warning","cli_room_selfcheck_warning",json!({"speaker":ear.speaker,"side":side,"rms":format!("{rms:.1}"),"lo":ear.residual_lo.round() as i64,"hi":ear.residual_hi.round() as i64}));
                }
            }
            if let Some(freq) = d.vbass_crossover {
                events.log(
                    "info",
                    "cli_room_vbass_handoff",
                    json!({"freq":freq.round() as i64}),
                );
            }
        }
        if config.plot
            && !matches!(config.room_mode.as_str(), "tuning" | "tuning2")
            && let Some(room) = &room_result
        {
            let token = events.cancel_token();
            let cancelled = move || token.as_ref().is_some_and(|t| t.is_cancelled());
            super::plots::room(&dir.dir, &rir, room, &cancelled)?;
            super::plots::generic_room(
                &dir.dir,
                &generic,
                &target,
                calibration.as_ref(),
                config,
                &room.frs,
                &cancelled,
            )?;
        }
        if let Some(room) = &room_result
            && !room.responses_tracks.is_empty()
        {
            write_wav(
                &dir.dir.join("room-responses.wav"),
                fs,
                &room.responses_tracks,
                32,
            )?;
        }
        events.check_cancelled()?;
    }
    let mut headphone = None;
    let mut report = None;
    if config.do_headphone_compensation {
        events.step("cli_running_headphone_compensation", json!({}))?;
        if !config.headphone_files.is_empty() {
            let (compensation, averaging) =
                selected_headphones(dir, estimator, &config.headphone_files, events)?;
            headphone = Some(compensation);
            report = averaging;
        } else {
            if config.headphone_measurement_file.is_none()
                && let Some(request) = &config.headphone_compensation_file
            {
                events.log(
                    "info",
                    "cli_info_hp_param_provided",
                    json!({"file":request}),
                );
                if Path::new(request).is_dir() {
                    events.log("info", "cli_info_hp_searching_dir", json!({}));
                    if let Some(path) = &dir.headphones {
                        events.log("info", "cli_info_hp_found", json!({"file":path}));
                    }
                }
                if !Path::new(request).is_dir() && !dir.dir.join(request).is_file() {
                    events.log(
                        "warning",
                        "cli_warning_hp_file_not_found",
                        json!({"file":dir.dir.join(request)}),
                    );
                }
            } else if config.headphone_measurement_file.is_none() {
                events.log(
                    "info",
                    "cli_info_hp_default",
                    json!({"file":dir.dir.join("headphones.wav")}),
                );
            }
            let imported_hp = if let Some(file) = &config.headphone_measurement_file {
                let path = std::path::PathBuf::from(file);
                if let Some(folder) = &dir.headphones {
                    events.log(
                        "info",
                        "cli_headphone_measurement_file_replaces_folder",
                        json!({"file":folder.file_name().unwrap_or_default().to_string_lossy()}),
                    );
                }
                let (hp, format, left, right) = super::measurement_file::load_headphones(
                    &path,
                    config.headphone_measurement_map.as_deref().unwrap_or(""),
                    fs,
                )?;
                events.log(
                "info",
                "cli_headphone_measurement_file_loaded",
                json!({"file":path.file_name().unwrap_or_default().to_string_lossy(),"format":external_format(format),"left":left,"right":right}),
            );
                Some(hp)
            } else {
                None
            };
            if imported_hp.is_some() || dir.headphones.is_some() {
                let hp = if let Some(hp) = imported_hp {
                    hp
                } else {
                    let path = dir.headphones.as_ref().expect("checked");
                    events.log("info", "cli_info_using_hp_file", json!({"file":path}));
                    open_headphones(path, estimator)?
                };
                // Python writes before computing headphone compensation curves.
                write_wav(
                    &dir.dir.join("headphone-responses.wav"),
                    fs,
                    &hp.stack_tracks(&HEXADECAGONAL_TRACK_ORDER, false)?,
                    32,
                )?;
                headphone = Some(headphone_compensation(&hp)?);
            } else {
                events.log(
                    "error",
                    "cli_error_hp_file_missing",
                    json!({"file":dir.dir.join("headphones.wav")}),
                );
                events.log(
                    "error",
                    "cli_error_hp_ensure_exists",
                    json!({"dir":dir.dir}),
                );
            }
        }
        if let Some(hp) = &headphone {
            super::plots::headphones(
                &dir.dir.join("plots/headphones.png"),
                &hp.left,
                &hp.right,
                None,
                report.as_ref().map(|r| r.recordings.as_slice()),
            )?;
        }
        events.check_cancelled()?;
    }
    let (mut eq_left, mut eq_right) = (None, None);
    if config.do_equalization {
        events.step("cli_creating_equalization", json!({}))?;
        if dir.eq.deprecated_wav {
            events.log("warning", "cli_warning_eq_wav_deprecated", json!({}));
        }
        // Python: eq.csv|txt may be channel-split; eq-left takes a file's left
        // curve, eq-right takes its right curve when split, else its only one.
        let (common, common_right) = match eq(dir.eq.common.as_deref(), fs, events)? {
            Some((l, r)) => (Some(l), r),
            None => (None, None),
        };
        let left = eq(dir.eq.left.as_deref(), fs, events)?.map(|(l, _)| l);
        let right = eq(dir.eq.right.as_deref(), fs, events)?.map(|(l, r)| r.unwrap_or(l));
        (eq_left, eq_right) = select_eq_pair(common, common_right, left, right);
        (eq_left, eq_right) = finalize_eq(eq_left, eq_right, fs)?;
        super::plots::eq(
            &dir.dir.join("plots/eq.png"),
            eq_left.as_ref(),
            eq_right.as_ref(),
        )?;
        events.check_cancelled()?;
    }
    events.step("cli_creating_target", json!({}))?;
    events.step("cli_opening_measurements", json!({}))?;
    let (hrir, measured_lfe) = match opened_hrir {
        Some(opened) => opened,
        None => open_measurements(dir, estimator, config, events)?,
    };
    if hrir.speakers.is_empty() {
        return Err(BrirError::Missing(
            "No HRIR recordings found in the directory.".into(),
        ));
    }

    let needs_room_transfer = room_lfe_pairs.iter().any(|room_pair| {
        !measured_lfe.iter().any(|measured| {
            measured.speaker == room_pair.speaker
                && measured.left.is_some()
                && measured.right.is_some()
        })
    });
    let shared = room_speakers_uncropped
        .as_ref()
        .map_or(0, |room| shared_level_speakers(&hrir, room));
    let transfer = if needs_room_transfer {
        room_speakers_uncropped
            .as_ref()
            .map(|room| lfe::level_transfer(&hrir, room, prepared_room_calibration.as_ref()))
            .transpose()?
            .flatten()
    } else {
        None
    };
    let mut lfe_inputs = LfeInputs::default();
    let mut correction_entries = Vec::new();
    for slot in ["LFE", "LFE2"] {
        let measured = measured_lfe
            .iter()
            .find(|pair| pair.speaker == slot && pair.left.is_some() && pair.right.is_some());
        let room_pair = room_lfe_pairs.iter().find(|pair| pair.speaker == slot);
        let has_correction = room_lfe_corrections
            .iter()
            .any(|(candidate, _, _)| candidate == slot);
        let (pair, label) = if let Some(measured) = measured {
            if has_correction {
                (Some(measured.clone()), "measured_corrected")
            } else {
                if config.do_room_correction {
                    events.log("info", "cli_room_lfe_uncorrected", json!({"slot":slot}));
                }
                (Some(measured.clone()), "measured")
            }
        } else if let Some(room_pair) = room_pair {
            if let Some(transfer) = &transfer {
                events.log(
                    "info",
                    "cli_room_lfe_created",
                    json!({"slot":slot,"count":transfer.speakers}),
                );
                if transfer.spread_db > 3.0 {
                    events.log(
                        "warning",
                        "cli_room_lfe_level_spread",
                        json!({"slot":slot,"spread":format!("{:.1}",transfer.spread_db)}),
                    );
                }
                (
                    Some(scale_lfe_pair(
                        room_pair,
                        transfer.left_db,
                        transfer.right_db,
                    )),
                    "room",
                )
            } else {
                events.log(
                    "warning",
                    "cli_room_lfe_no_level",
                    json!({"slot":slot,"count":shared}),
                );
                (None, "room")
            }
        } else {
            (None, "measured")
        };
        let Some(pair) = pair else {
            continue;
        };
        lfe_inputs.pairs.push(pair);
        lfe_inputs.labels.push((slot.into(), label.into()));
        let selected: Vec<_> = room_lfe_corrections
            .iter()
            .filter(|(candidate, _, _)| candidate == slot)
            .collect();
        if !selected.is_empty() {
            let low = selected
                .iter()
                .map(|(_, _, correction)| correction.low)
                .fold(f64::INFINITY, f64::min);
            let high = selected
                .iter()
                .map(|(_, _, correction)| correction.high)
                .fold(f64::NEG_INFINITY, f64::max);
            events.log(
                "info",
                "cli_room_lfe_correction",
                json!({"slot":slot,"low":low.round() as i64,"high":high.round() as i64}),
            );
            for (_, side, correction) in selected {
                let mut fr = correction.fr.clone();
                if label == "room"
                    && let Some(calibration) = &prepared_room_calibration
                {
                    if fr.equalization.len() != calibration.raw.len() {
                        return Err(BrirError::Dsp(impulcifer_dsp::DspError::InvalidArgument(
                            "LFE calibration grid lengths differ".into(),
                        )));
                    }
                    for (gain, calibration) in fr.equalization.iter_mut().zip(&calibration.raw) {
                        *gain -= calibration;
                    }
                }
                correction_entries.push((slot.into(), *side, fr));
            }
        }
    }
    if !correction_entries.is_empty() {
        lfe_inputs.correction = Some(RoomFrs {
            term: RoomTerm::Gain,
            entries: correction_entries,
        });
    }

    events.check_cancelled()?;
    Ok((
        PipelineInputs {
            estimator: estimator.clone(),
            hrir,
            lfe: lfe_inputs,
            vbass: vbass_plan,
            room: room_result,
            headphone,
            eq_left,
            eq_right,
        },
        report,
    ))
}

pub(crate) struct HeadphoneReport {
    pub files: Vec<String>,
    pub recordings: Vec<(FrequencyResponse, FrequencyResponse)>,
    pub spread: Vec<HeadphoneSpreadBand>,
}

pub(crate) fn spread_args(band: &HeadphoneSpreadBand) -> Value {
    json!({
        "lo":band.lo_hz.round() as u32, "hi":band.hi_hz.round() as u32,
        "left_db":format!("{:.1}", band.left_db), "right_db":format!("{:.1}", band.right_db),
    })
}

fn selected_headphones(
    dir: &MeasurementDir,
    estimator: &SweepEstimator,
    requests: &[String],
    events: &mut dyn BrirEvents,
) -> Result<(HeadphoneCompensation, Option<HeadphoneReport>), BrirError> {
    let mut seen = std::collections::HashSet::new();
    let mut canonical = std::collections::HashSet::new();
    let mut files = Vec::new();
    let mut paths = Vec::new();
    for file in requests {
        let path = dir.dir.join(file);
        let absolute = std::path::absolute(&path).map_err(|e| BrirError::HeadphoneFile {
            path: path.clone(),
            reason: e.to_string(),
        })?;
        if !seen.insert(absolute)
            || std::fs::canonicalize(&path).is_ok_and(|p| !canonical.insert(p))
        {
            events.log("warning", "cli_headphone_duplicate", json!({"file":file}));
            continue;
        }
        files.push(file.clone());
        paths.push(path);
    }
    if paths.len() == 1 {
        events.log(
            "info",
            "cli_info_hp_param_provided",
            json!({"file":files[0]}),
        );
        events.log("info", "cli_info_using_hp_file", json!({"file":paths[0]}));
    } else {
        events.log(
            "info",
            "cli_headphone_average",
            json!({"count":files.len()}),
        );
        for (i, file) in files.iter().enumerate() {
            events.log(
                "info",
                "cli_headphone_average_file",
                json!({"index":i+1,"file":file}),
            );
        }
    }
    let mut hps = Vec::with_capacity(paths.len());
    for path in paths {
        events.check_cancelled()?;
        if !path.is_file() {
            return Err(BrirError::Missing(format!(
                "Headphone recording not found: {}",
                path.display()
            )));
        }
        // A shorter test signal can still cut two columns. Explicit selections
        // must fail even in that case, not just warn as legacy discovery does.
        if super::sweep_grid::mismatched_sweep(&path, 2, estimator.fs, estimator.test_signal.len())
            .is_some()
            && let Some((fs, frames)) = super::sweep_grid::wav_length(&path)
        {
            let sweep_seconds = estimator.test_signal.len() as f64 / f64::from(estimator.fs);
            return Err(BrirError::HeadphoneTestSignal {
                path,
                recording_seconds: frames as f64 / f64::from(fs),
                sweep_seconds,
                needed_seconds: 2.0 * (SILENCE + sweep_seconds),
            });
        }
        let hp = open_headphones(&path, estimator).map_err(|e| match e {
            BrirError::HeadphoneTestSignal { .. } => e,
            _ => BrirError::HeadphoneFile {
                path,
                reason: e.to_string(),
            },
        })?;
        hps.push(hp);
    }
    let (compensation, report) = if hps.len() == 1 {
        (headphone_compensation(&hps[0])?, None)
    } else {
        let average = headphone_compensation_average(&hps)?;
        for band in &average.spread {
            events.log("info", "cli_headphone_spread_row", spread_args(band));
        }
        (
            average.compensation,
            Some(HeadphoneReport {
                files,
                recordings: average.recordings,
                spread: average.spread,
            }),
        )
    };
    write_wav(
        &dir.dir.join("headphone-responses.wav"),
        estimator.fs,
        &compensation.responses_tracks,
        32,
    )?;
    Ok((compensation, report))
}
