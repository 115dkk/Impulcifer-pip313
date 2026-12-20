#![forbid(unsafe_code)]
//! In-memory stage driver; core/pipeline.py:424-972.
use crate::{
    DspError,
    channel_balance::{ChannelBalance, apply_channel_balance, channel_balance_corrections},
    estimator::SweepEstimator,
    fr::FrequencyResponse,
    hrir::{Hrir, SpeakerIrs, compact_tracks},
    itd::{self, AlignmentReport, Correction, ItdMode},
    mic_deviation::{
        MicDeviationAnalysis, MicDeviationOptions, apply_mic_deviation_correction_with_analysis,
    },
    stages::{
        equalize::{AppliedEqualization, EqInputs, equalize_hrir, headphone_eq_fir},
        fill::fill_output,
        headphone::HeadphoneCompensation,
        lfe::{band_limit, place_onsets},
        low_end::{self, HeadMode, LowEndReport},
        readme::{ReadmeData, readme_data},
        room::{RoomCorrection, RoomFrs},
    },
    virtual_bass::{
        VirtualBassMode, VirtualBassOptions, VirtualBassPlan, VirtualBassReport, VirtualBassTarget,
        VirtualBassV2Options, apply_virtual_bass, apply_virtual_bass_v2,
    },
};
use impulcifer_types::{
    config::{DecaySpec, ProcessingConfig},
    constants::{
        HESUVI_TRACK_ORDER, HEXADECAGONAL_TRACK_ORDER, IPSILATERAL_PAIRS, SPEAKER_NAMES,
        TRUEHD_11CH_ORDER, TRUEHD_13CH_ORDER, base_channel_count,
    },
    layouts::{FormatChannel, IMMERSIVE_LAYOUTS, ImmersiveLayout, LayoutFiles, SLOTS},
    stages::StageKey,
};
#[derive(Clone, Debug, Default)]
pub struct LfeInputs {
    pub pairs: Vec<SpeakerIrs>,
    pub labels: Vec<(String, String)>,
    pub correction: Option<RoomFrs>,
}
#[derive(Clone, Debug)]
pub struct PipelineInputs {
    pub estimator: SweepEstimator,
    pub hrir: Hrir,
    pub lfe: LfeInputs,
    pub vbass: Option<VirtualBassPlan>,
    pub room: Option<RoomCorrection>,
    pub headphone: Option<HeadphoneCompensation>,
    pub eq_left: Option<FrequencyResponse>,
    pub eq_right: Option<FrequencyResponse>,
}
#[derive(Clone, Debug)]
pub struct StageProgress {
    pub key: StageKey,
    pub step: usize,
    pub total: usize,
}
pub trait StageObserver {
    fn on_virtual_bass(
        &mut self,
        _plan: &VirtualBassPlan,
        _report: Option<&VirtualBassReport>,
    ) -> Result<(), DspError> {
        Ok(())
    }
    fn on_room_tuned(
        &mut self,
        _report: &crate::stages::room_tuning::TuningReport,
    ) -> Result<(), DspError> {
        Ok(())
    }
    fn on_room_tuned2(
        &mut self,
        _report: &crate::stages::room_tuning2::Tuning2Report,
    ) -> Result<(), DspError> {
        Ok(())
    }
    fn on_low_end(&mut self, _report: &LowEndReport) -> Result<(), DspError> {
        Ok(())
    }
    fn on_alignment(
        &mut self,
        _report: &AlignmentReport,
        _corrections: &[Correction],
    ) -> Result<(), DspError> {
        Ok(())
    }
    /// Read-only plot snapshot before any later resampling; no progress step added.
    fn on_plot(&mut self, _key: StageKey, _hrir: &Hrir) -> Result<(), DspError> {
        Ok(())
    }
    /// The corrections the equalize stage applied, one per speaker and ear, in
    /// task order. Not called when the stage does not run.
    fn on_equalized(&mut self, _applied: &[AppliedEqualization]) -> Result<(), DspError> {
        Ok(())
    }
    /// The mic-deviation correction's curves, when it changed the HRIR.
    fn on_mic_deviation(&mut self, _analysis: &MicDeviationAnalysis) -> Result<(), DspError> {
        Ok(())
    }
    /// Python logger.step, core/pipeline.py:516-972; p10_stage_table.
    fn on_stage(&mut self, progress: StageProgress);
    /// Python check_cancelled, core/pipeline.py:505-509; p10_stage_table.
    fn check_cancelled(&self) -> Result<(), DspError>;
}
#[derive(Clone, Debug)]
pub struct LayoutOutput {
    pub layout: &'static ImmersiveLayout,
    pub tracks: Vec<Vec<f64>>,
    pub missing: Vec<&'static FormatChannel>,
    pub filled: Vec<(&'static str, String)>,
}
#[derive(Clone, Debug)]
pub struct SofaSpeaker {
    pub slot: &'static str,
    pub azimuth: f64,
    pub elevation: f64,
    pub left: Vec<f64>,
    pub right: Vec<f64>,
}
#[derive(Clone, Debug)]
pub struct SofaSet {
    pub fs: u32,
    pub speakers: Vec<SofaSpeaker>,
}
#[derive(Clone, Debug)]
pub struct SofaOutputs {
    pub brir: SofaSet,
    pub split: Option<(SofaSet, [Vec<f64>; 2])>,
    pub split_skipped: bool,
}
#[derive(Clone, Debug)]
pub struct PipelineOutputs {
    pub hrir: Hrir,
    pub lfe: Vec<SpeakerIrs>,
    pub alignment: AlignmentReport,
    pub low_end: Option<LowEndReport>,
    pub applied_gain_db: f64,
    pub readme: ReadmeData,
    pub hrir_tracks: Vec<Vec<f64>>,
    pub hesuvi_tracks: Vec<Vec<f64>>,
    /// Track names of the compacted hrir.wav and hesuvi.wav, taken from the
    /// filled tracks that are written; empty unless `remove_silent_channels`.
    pub hrir_track_names: Vec<String>,
    pub hesuvi_track_names: Vec<String>,
    pub hrir_filled: Vec<(&'static str, String)>,
    pub hesuvi_filled: Vec<(&'static str, String)>,
    pub responses_tracks: Vec<Vec<f64>>,
    pub layouts: Vec<LayoutOutput>,
    pub layout_notices: Vec<(&'static ImmersiveLayout, Vec<&'static FormatChannel>)>,
    pub truehd: Vec<(String, Vec<String>, Vec<Vec<f64>>)>,
    pub jamesdsp: Option<Vec<Vec<f64>>>,
    pub hangloose: Vec<(String, Vec<Vec<f64>>)>,
    pub sofa: Option<SofaOutputs>,
}
/// Python bool(cfg.decay), core/pipeline.py:457; p10_stage_table.
fn has_decay(c: &ProcessingConfig) -> bool {
    match &c.decay {
        None => false,
        Some(DecaySpec::Uniform(v)) => *v != 0.0,
        Some(DecaySpec::PerChannel(m)) => !m.is_empty(),
    }
}
/// Python _stage_table, core/pipeline.py:424-470; p10_stage_table.
pub fn stage_table(c: &ProcessingConfig) -> Vec<(StageKey, bool, usize)> {
    use StageKey::*;
    vec![
        (Estimator, true, 1),
        (RoomCorrection, c.do_room_correction, 1),
        (HeadphoneCompensation, c.do_headphone_compensation, 1),
        (EqualizationFiles, c.do_equalization, 1),
        (Target, true, 1),
        (OpenMeasurements, true, 1),
        (PlotPre, c.plot, 1),
        (CropAndAlign, true, 1),
        (VirtualBass, c.vbass, 1),
        (
            MicDeviationSkipped,
            c.microphone_deviation_correction && c.do_headphone_compensation,
            0,
        ),
        (
            MicDeviation,
            c.microphone_deviation_correction && !c.do_headphone_compensation,
            1,
        ),
        (WriteResponses, true, 0),
        (
            Equalize,
            c.do_room_correction || c.do_headphone_compensation || c.do_equalization,
            1,
        ),
        (Decay, has_decay(c), 1),
        (ChannelBalance, c.channel_balance.is_some(), 1),
        (Normalize, true, 1),
        (WriteReadme, true, 0),
        (PlotPost, c.plot, 1),
        (PlotResults, true, 1),
        (PlotAdditional, c.plot, 1),
        (InteractivePlots, c.interactive_plots, 1),
        (Resample, c.fs.is_some(), 1),
        (WriteBrirs, true, 1),
        (TruehdLayouts, c.output_truehd_layouts, 1),
        (Jamesdsp, c.jamesdsp, 1),
        (Hangloose, c.hangloose, 1),
    ]
}
/// Python run total_steps, core/pipeline.py:487-489; p10_stage_table.
pub fn total_steps(c: &ProcessingConfig) -> usize {
    stage_table(c)
        .iter()
        .filter(|(_, enabled, _)| *enabled)
        .map(|(_, _, n)| n)
        .sum()
}
/// Python normalize and discarded second gain, core/pipeline.py:733-743,859-871; p10_resample.
fn normalize(hrir: &mut Hrir, c: &ProcessingConfig) -> Result<f64, DspError> {
    hrir.normalize(
        if c.target_level.is_none() {
            Some(-0.1)
        } else {
            None
        },
        c.target_level,
    )
}
fn apply_gain_db(hrir: &mut Hrir, gain_db: f64) {
    let scalar = 10.0_f64.powf(gain_db / 20.0);
    hrir.for_each_ir(|ir| ir.data.iter_mut().for_each(|sample| *sample *= scalar));
}
fn sofa_set(hrir: &Hrir) -> SofaSet {
    let speakers = SLOTS
        .iter()
        .filter_map(|slot| {
            hrir.pair(slot.code).map(|(left, right)| SofaSpeaker {
                slot: slot.code,
                azimuth: slot.azimuth,
                elevation: slot.elevation,
                left: left.data.clone(),
                right: right.data.clone(),
            })
        })
        .collect();
    SofaSet {
        fs: hrir.fs,
        speakers,
    }
}
fn match_lengths(source: &mut Hrir, reference: &Hrir) -> Result<(), DspError> {
    if source.fs != reference.fs {
        return Err(DspError::InvalidArgument(
            "measured LFE and speaker sample rates differ".into(),
        ));
    }
    let length = reference
        .speakers
        .iter()
        .flat_map(|speaker| speaker.left.iter().chain(speaker.right.iter()))
        .next()
        .ok_or_else(|| DspError::InvalidArgument("No speaker IR available for LFE output".into()))?
        .data
        .len();
    source.for_each_ir(|ir| ir.data.resize(length, 0.0));
    Ok(())
}
/// Python _stage_write_brirs, core/pipeline.py:873-895; p10_default_final.
/// The tracks of hrir.wav or hesuvi.wav and, when compacted, the names of the
/// tracks kept (empty otherwise).
fn output_tracks(
    hrir: &Hrir,
    order: &[&str],
    compact: bool,
) -> Result<(Vec<Vec<f64>>, Vec<String>), DspError> {
    let tracks = hrir.stack_tracks(order, !compact)?;
    if compact {
        let (tracks, names) = compact_tracks(&tracks, order);
        if tracks.is_empty() {
            return Err(DspError::InvalidArgument(
                "all output channels are silent".into(),
            ));
        }
        Ok((tracks, names))
    } else {
        Ok((tracks, Vec::new()))
    }
}
/// Both ears of each format channel, with missing slots silent and never compacted.
pub fn layout_tracks(hrir: &Hrir, layout: &ImmersiveLayout) -> Result<Vec<Vec<f64>>, DspError> {
    let names = layout.track_names();
    hrir.stack_tracks(&names.iter().map(String::as_str).collect::<Vec<_>>(), false)
}
/// Python run and DSP stage bodies, core/pipeline.py:424-972; p10_default,
/// p10_vbass, p10_decay, p10_resample. File/plot rows only emit progress.
pub fn run_pipeline(
    config: &ProcessingConfig,
    inputs: PipelineInputs,
    observer: &mut dyn StageObserver,
) -> Result<PipelineOutputs, DspError> {
    let PipelineInputs {
        estimator,
        mut hrir,
        lfe,
        vbass,
        room,
        headphone,
        eq_left,
        eq_right,
    } = inputs;
    let LfeInputs {
        pairs,
        labels: lfe_labels,
        correction: lfe_correction,
    } = lfe;
    let mut lfe = Hrir {
        fs: hrir.fs,
        speakers: pairs,
    };
    let total = total_steps(config);
    let mut step = 0;
    let mut target = None;
    let mut vbass = vbass;
    let mut applied_gain_db = 0.0;
    let mut readme = None;
    let mut alignment = None;
    let mut low_end = None;
    let mut tuning_report = None;
    let mut tuning2_report = None;
    let mut responses_tracks = Vec::new();
    let mut hrir_tracks = Vec::new();
    let mut hesuvi_tracks = Vec::new();
    let mut hrir_track_names = Vec::new();
    let mut hesuvi_track_names = Vec::new();
    let mut hrir_filled = Vec::new();
    let mut hesuvi_filled = Vec::new();
    let mut layouts = Vec::new();
    let mut layout_notices = Vec::new();
    let mut truehd = Vec::new();
    let mut jamesdsp = None;
    let mut hangloose = Vec::new();
    let split_requested = config.sofa && config.sofa_split_headphone_eq;
    let split_enabled = split_requested && config.do_headphone_compensation && headphone.is_some();
    let mut split = None;
    let mut headphone_eq = None;
    let mut sofa = None;
    for (key, enabled, n) in stage_table(config) {
        if !enabled {
            continue;
        }
        observer.check_cancelled()?;
        step += n;
        observer.on_stage(StageProgress { key, step, total });
        match key {
            StageKey::PlotPre
            | StageKey::PlotPost
            | StageKey::PlotResults
            | StageKey::PlotAdditional
            | StageKey::InteractivePlots => {
                observer.on_plot(key, &hrir)?;
            }
            StageKey::Target => {
                target = Some(crate::stages::target::create_target(
                    estimator.fs,
                    config.bass_boost_gain,
                    config.bass_boost_fc,
                    config.bass_boost_q,
                    config.tilt,
                ))
            }
            StageKey::CropAndAlign => {
                let mode = HeadMode::parse(&config.head_mode)
                    .ok_or_else(|| DspError::InvalidArgument("invalid head_mode".into()))?;
                let report = low_end::assess(&hrir, config.head_ms, mode)?;
                observer.on_low_end(&report)?;
                let head_ms = low_end.insert(report).effective_head_ms;
                hrir.crop_heads(head_ms)?;
                let mut report = itd::analyze(&hrir, config.head_radius, 1.5);
                let mode = ItdMode::parse(&config.itd_mode)
                    .ok_or_else(|| DspError::InvalidArgument("invalid itd_mode".into()))?;
                let corrections = if mode == ItdMode::Off {
                    Vec::new()
                } else {
                    itd::correct(&mut hrir, &mut report, mode)
                };
                hrir.align_ipsilateral_all(&IPSILATERAL_PAIRS, 30.0);
                hrir.align_onset_groups_peak_leftref(None)?;
                itd::measure_after(&hrir, &mut report, 1.5);
                observer.on_alignment(&report, &corrections)?;
                alignment = Some(report);
                let reference = hrir
                    .pair("FL")
                    .ok_or_else(|| {
                        DspError::InvalidArgument("FL needs both ears for LFE alignment".into())
                    })?
                    .0
                    .peak_index(0, None, 0.12589);
                place_onsets(&mut lfe, reference, head_ms);
                let tail = hrir.crop_tails(&estimator)?;
                lfe.crop_tails_to(&estimator, tail)?;
                band_limit(&mut lfe);
                if config.do_room_correction
                    && config.room_mode == "tuning"
                    && let Some(plan) = room.as_ref().and_then(|r| r.tuning.as_ref())
                {
                    let report = crate::stages::room_tuning::apply_tuning(&mut hrir, plan)?;
                    observer.on_room_tuned(&report)?;
                    tuning_report = Some(report);
                }
                if config.do_room_correction
                    && config.room_mode == "tuning2"
                    && let Some(plan) = room.as_ref().and_then(|r| r.tuning2.as_ref())
                {
                    let report = crate::stages::room_tuning2::apply_tuning2(&mut hrir, plan)?;
                    observer.on_room_tuned2(&report)?;
                    tuning2_report = Some(report);
                }
            }
            StageKey::VirtualBass => {
                let head_ms = low_end
                    .as_ref()
                    .expect("crop precedes virtual bass")
                    .effective_head_ms;
                let mode = VirtualBassMode::parse(&config.vbass_mode)
                    .ok_or_else(|| DspError::InvalidArgument("invalid vbass_mode".into()))?;
                if mode == VirtualBassMode::Legacy {
                    apply_virtual_bass(
                        &mut hrir,
                        &VirtualBassOptions {
                            crossover_freq: config.vbass_freq,
                            head_ms,
                            hp_freq: config.vbass_hp,
                            invert_polarity: match config.vbass_polarity.as_str() {
                                "normal" => Some(false),
                                "invert" => Some(true),
                                _ => None,
                            },
                        },
                    )?;
                } else {
                    let plan = match vbass.take() {
                        Some(plan) => plan,
                        None => VirtualBassPlan::resolve(mode, config.vbass_freq as f64, &hrir)?,
                    };
                    let report = if let Some(crossover) = plan.crossover {
                        apply_virtual_bass_v2(
                            &mut hrir,
                            &VirtualBassV2Options {
                                target: VirtualBassTarget::parse(&config.vbass_target).ok_or_else(
                                    || DspError::InvalidArgument("invalid vbass_target".into()),
                                )?,
                                crossover,
                                head_ms,
                                hp_freq: config.vbass_hp,
                                invert_polarity: config.vbass_polarity == "invert",
                                room_gains: room
                                    .as_ref()
                                    .filter(|_| {
                                        config.do_room_correction && config.room_mode == "eq"
                                    })
                                    .map(|r| &r.frs)
                                    .filter(|frs| frs.term == crate::stages::room::RoomTerm::Gain),
                                room_target: plan.room_target.as_ref(),
                                room_correction_target: plan.room_correction_target.as_ref(),
                            },
                        )?
                    } else {
                        None
                    };
                    observer.on_virtual_bass(&plan, report.as_ref())?;
                }
            }
            StageKey::MicDeviation => {
                let (_, analysis) = apply_mic_deviation_correction_with_analysis(
                    &mut hrir,
                    &MicDeviationOptions {
                        correction_strength: config.mic_deviation_strength,
                        ..Default::default()
                    },
                )?;
                if let Some(analysis) = analysis {
                    observer.on_mic_deviation(&analysis)?;
                }
            }
            StageKey::WriteResponses => {
                responses_tracks = hrir.stack_tracks(&HEXADECAGONAL_TRACK_ORDER, false)?
            }
            StageKey::Equalize => {
                let eq_inputs = EqInputs {
                    room_frs: room
                        .as_ref()
                        .filter(|_| config.do_room_correction)
                        .map(|r| &r.frs),
                    hp: headphone
                        .as_ref()
                        .filter(|_| config.do_headphone_compensation),
                    eq_left: eq_left.as_ref().filter(|_| config.do_equalization),
                    eq_right: eq_right.as_ref().filter(|_| config.do_equalization),
                    target: target.as_ref().unwrap(),
                    fs: estimator.fs,
                };
                if split_enabled {
                    let mut split_hrir = hrir.clone();
                    let split_inputs = EqInputs {
                        hp: None,
                        ..eq_inputs
                    };
                    equalize_hrir(&mut split_hrir, &split_inputs)?;
                    let hp = headphone
                        .as_ref()
                        .expect("split requires headphone compensation");
                    let eq = [
                        headphone_eq_fir(
                            hp,
                            impulcifer_types::constants::Side::Left,
                            estimator.fs,
                        )?,
                        headphone_eq_fir(
                            hp,
                            impulcifer_types::constants::Side::Right,
                            estimator.fs,
                        )?,
                    ];
                    headphone_eq = Some(eq);
                    split = Some(split_hrir);
                }
                let applied = equalize_hrir(&mut hrir, &eq_inputs)?;
                let lfe_inputs = EqInputs {
                    room_frs: lfe_correction.as_ref(),
                    ..eq_inputs
                };
                equalize_hrir(&mut lfe, &lfe_inputs)?;
                observer.on_equalized(&applied)?;
            }
            StageKey::Decay => {
                let targets: Vec<(String, f64)> = match config.decay.as_ref().unwrap() {
                    DecaySpec::Uniform(v) => {
                        SPEAKER_NAMES.iter().map(|s| ((*s).into(), *v)).collect()
                    }
                    DecaySpec::PerChannel(m) => m.iter().map(|(s, v)| (s.clone(), *v)).collect(),
                };
                crate::stages::decay::adjust_decay(&mut hrir, &targets)?;
                if let Some(split) = &mut split {
                    crate::stages::decay::adjust_decay(split, &targets)?;
                }
            }
            StageKey::ChannelBalance => {
                let corrections = channel_balance_corrections(
                    &hrir,
                    ChannelBalance::parse(config.channel_balance.as_ref().unwrap())?,
                )?;
                apply_channel_balance(&mut hrir, &corrections)?;
                if let Some(split) = &mut split {
                    apply_channel_balance(split, &corrections)?;
                }
            }
            StageKey::Normalize => {
                applied_gain_db = normalize(&mut hrir, config)?;
                apply_gain_db(&mut lfe, applied_gain_db);
                if let Some(split) = &mut split {
                    apply_gain_db(split, applied_gain_db);
                }
            }
            StageKey::WriteReadme => {
                let mut data = readme_data(&hrir, config.fs.unwrap_or(hrir.fs), applied_gain_db);
                data.tuning = tuning_report.take();
                data.tuning2 = tuning2_report.take();
                readme = Some(data);
            }
            StageKey::Resample => {
                if let Some(fs) = config.fs.filter(|fs| *fs != hrir.fs) {
                    let old_fs = hrir.fs;
                    hrir.resample(fs)?;
                    lfe.resample(fs)?;
                    if let Some(split) = &mut split {
                        split.resample(fs)?;
                    }
                    if let Some(eq) = &mut headphone_eq {
                        // Resampling keeps a waveform's amplitude, so an FIR's sum
                        // (its convolution gain) grows with fs / old_fs. The split
                        // HRIR gets the final's renormalization, which does not
                        // undo that, so scale the FIR back to keep its gain.
                        let gain = f64::from(old_fs) / f64::from(fs);
                        for fir in eq {
                            *fir = crate::resample::nnresample(fir, fs, old_fs)?;
                            fir.iter_mut().for_each(|sample| *sample *= gain);
                        }
                    }
                    let gain = normalize(&mut hrir, config)?;
                    apply_gain_db(&mut lfe, gain);
                    if let Some(split) = &mut split {
                        apply_gain_db(split, gain);
                    }
                }
            }
            StageKey::WriteBrirs => {
                if !lfe.speakers.is_empty() {
                    match_lengths(&mut lfe, &hrir)?;
                }
                fn output_targets<'a>(order: &'a [&'a str]) -> Vec<&'a str> {
                    order[..base_channel_count(order)]
                        .iter()
                        .filter_map(|track| track.split_once('-').map(|(speaker, _)| speaker))
                        .filter(|speaker| *speaker != "LFE" && *speaker != "LFE2")
                        .collect()
                }
                let filled_hrir = fill_output(
                    &hrir,
                    &lfe.speakers,
                    &lfe_labels,
                    &output_targets(&HEXADECAGONAL_TRACK_ORDER),
                    &config.missing_speakers,
                    "none",
                )?;
                (hrir_tracks, hrir_track_names) = output_tracks(
                    &filled_hrir.hrir,
                    &HEXADECAGONAL_TRACK_ORDER,
                    config.remove_silent_channels,
                )?;
                if config.sofa {
                    let brir = sofa_set(&filled_hrir.hrir);
                    let split_output = if let (Some(split), Some(eq)) = (&split, &headphone_eq) {
                        let filled_split = fill_output(
                            split,
                            &[],
                            &[],
                            &output_targets(&HEXADECAGONAL_TRACK_ORDER),
                            &config.missing_speakers,
                            "none",
                        )?;
                        Some((sofa_set(&filled_split.hrir), eq.clone()))
                    } else {
                        None
                    };
                    sofa = Some(SofaOutputs {
                        brir,
                        split: split_output,
                        split_skipped: split_requested && !split_enabled,
                    });
                }
                hrir_filled = filled_hrir.filled;
                let filled_hesuvi = fill_output(
                    &hrir,
                    &lfe.speakers,
                    &lfe_labels,
                    &output_targets(&HESUVI_TRACK_ORDER),
                    &config.missing_speakers,
                    "none",
                )?;
                (hesuvi_tracks, hesuvi_track_names) = output_tracks(
                    &filled_hesuvi.hrir,
                    &HESUVI_TRACK_ORDER,
                    config.remove_silent_channels,
                )?;
                hesuvi_filled = filled_hesuvi.filled;
                let selection =
                    LayoutFiles::parse(&config.layout_files).map_err(DspError::InvalidArgument)?;
                for layout in &IMMERSIVE_LAYOUTS {
                    let measured = |s: &str| hrir.get(s).is_some();
                    let originally_missing = layout.missing(measured);
                    if selection.writes(layout.id, layout.written_automatically(measured)) {
                        let targets: Vec<_> =
                            layout.channels.iter().map(|channel| channel.slot).collect();
                        let filled_output = fill_output(
                            &hrir,
                            &lfe.speakers,
                            &lfe_labels,
                            &targets,
                            &config.missing_speakers,
                            &config.lfe_mode,
                        )?;
                        let missing = originally_missing
                            .into_iter()
                            .filter(|channel| filled_output.hrir.pair(channel.slot).is_none())
                            .collect();
                        layouts.push(LayoutOutput {
                            layout,
                            tracks: layout_tracks(&filled_output.hrir, layout)?,
                            missing,
                            filled: filled_output.filled,
                        });
                    } else if selection != LayoutFiles::None && layout.near_miss(measured) {
                        layout_notices.push((layout, originally_missing));
                    }
                }
            }
            StageKey::TruehdLayouts => {
                for (label, order, min) in [
                    ("11ch", TRUEHD_11CH_ORDER.as_slice(), 8),
                    ("13ch", TRUEHD_13CH_ORDER.as_slice(), 10),
                ] {
                    let available: Vec<_> =
                        order.iter().filter(|s| hrir.get(s).is_some()).collect();
                    if available.len() >= min {
                        let names: Vec<_> = available
                            .iter()
                            .flat_map(|s| [format!("{s}-left"), format!("{s}-right")])
                            .collect();
                        let tracks = hrir.stack_tracks(
                            &names.iter().map(String::as_str).collect::<Vec<_>>(),
                            false,
                        )?;
                        truehd.push((
                            format!("truehd_{label}_{}ch.wav", available.len()),
                            names,
                            tracks,
                        ));
                    }
                }
            }
            StageKey::Jamesdsp => {
                let mut subset = hrir.subset(&["FL", "FR"]);
                normalize(&mut subset, config)?;
                jamesdsp = Some(
                    subset.stack_tracks(&["FL-left", "FL-right", "FR-left", "FR-right"], false)?,
                );
            }
            StageKey::Hangloose => {
                for s in SPEAKER_NAMES {
                    if hrir.get(s).is_some() {
                        hangloose.push((
                            s.into(),
                            hrir.stack_tracks(
                                &[&format!("{s}-left"), &format!("{s}-right")],
                                false,
                            )?,
                        ));
                    }
                }
            }
            _ => (),
        }
        observer.check_cancelled()?;
    }
    Ok(PipelineOutputs {
        hrir,
        lfe: lfe.speakers,
        alignment: alignment.expect("crop and align always runs"),
        low_end,
        applied_gain_db,
        readme: readme.unwrap(),
        hrir_tracks,
        hesuvi_tracks,
        hrir_track_names,
        hesuvi_track_names,
        hrir_filled,
        hesuvi_filled,
        responses_tracks,
        layouts,
        layout_notices,
        truehd,
        jamesdsp,
        hangloose,
        sofa,
    })
}
