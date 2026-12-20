//! `ProcessingConfig` mirrors `core/pipeline.py::ProcessingConfig` (2.x) field
//! for field. Defaults here are the single source of truth for the CLI, the
//! service's `brir_defaults` and the Python wheel.

use serde::{Deserialize, Serialize};

/// Decay specification: a single value applied to every channel, or a
/// per-channel map (2.x accepts a number or a dict keyed by speaker name).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DecaySpec {
    Uniform(f64),
    PerChannel(std::collections::BTreeMap<String, f64>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProcessingConfig {
    pub dir_path: Option<String>,
    pub test_signal: Option<String>,
    pub room_target: Option<String>,
    pub room_mic_calibration: Option<String>,
    pub room_measurement_file: Option<String>,
    pub room_measurement_map: Option<String>,
    pub brir_measurement_file: Option<String>,
    pub brir_measurement_map: Option<String>,
    pub brir_recording_file: Option<String>,
    pub brir_recording_speakers: Option<String>,
    pub brir_recording_sweep: Option<String>,
    pub headphone_measurement_file: Option<String>,
    pub headphone_measurement_map: Option<String>,
    pub headphone_compensation_file: Option<String>,
    pub headphone_files: Vec<String>,
    pub fs: Option<u32>,
    pub plot: bool,
    pub interactive_plots: bool,
    pub channel_balance: Option<String>,
    pub decay: Option<DecaySpec>,
    pub target_level: Option<f64>,
    pub fr_combination_method: String,
    pub specific_limit: f64,
    pub generic_limit: f64,
    pub room_range: String,
    pub room_volume: Option<f64>,
    pub schroeder_freq: Option<f64>,
    pub room_max_boost: f64,
    pub room_mode: String,
    #[serde(deserialize_with = "string_or_number")]
    pub room_tuning_delay: String,
    #[serde(deserialize_with = "string_or_number")]
    pub room_tuning_phase_limit: String,
    pub room_tuning_max_boost: f64,
    pub room_tuning_curtain: f64,
    pub room_tuning_level_match: bool,
    #[serde(deserialize_with = "string_or_number")]
    pub room_tuning2_mode: String,
    pub room_tuning2_max_boost: f64,
    pub room_tuning2_low: f64,
    #[serde(deserialize_with = "string_or_number")]
    pub room_tuning2_high: String,
    pub room_tuning2_mimo: bool,
    pub room_tuning2_fsiso: f64,
    #[serde(deserialize_with = "string_or_number")]
    pub room_tuning2_mimo_low: String,
    pub room_tuning2_dip_limit: bool,
    pub room_tuning2_low_protect: bool,
    #[serde(deserialize_with = "trimmed_string")]
    pub room_tuning2_bands: String,
    pub room_tuning2_lf_align: bool,
    pub room_tuning2_mode_decay: bool,
    pub room_tuning2_hf_phase: bool,
    pub room_tuning2_high_basis: String,
    pub room_tuning2_high_transition: u32,
    #[serde(deserialize_with = "string_or_number")]
    pub room_tuning2_input_hp: String,
    pub room_tuning2_mimo_early: f64,
    pub room_tuning2_mimo_ear_guard: bool,
    pub vbass_mode: String,
    pub vbass_target: String,
    pub layout_files: String,
    pub missing_speakers: String,
    pub lfe_mode: String,
    pub sofa: bool,
    pub sofa_split_headphone_eq: bool,
    pub itd_mode: String,
    pub head_radius: Option<f64>,
    pub bass_boost_gain: f64,
    pub bass_boost_fc: f64,
    pub bass_boost_q: f64,
    pub tilt: f64,
    pub do_room_correction: bool,
    pub do_headphone_compensation: bool,
    pub do_equalization: bool,
    pub remove_silent_channels: bool,
    pub head_ms: f64,
    pub head_mode: String,
    pub jamesdsp: bool,
    pub hangloose: bool,
    pub microphone_deviation_correction: bool,
    pub mic_deviation_strength: f64,
    pub mic_deviation_debug_plots: bool,
    pub output_truehd_layouts: bool,
    pub vbass: bool,
    pub vbass_freq: u32,
    pub vbass_hp: f64,
    pub vbass_polarity: String,
}

impl Default for ProcessingConfig {
    fn default() -> Self {
        Self {
            dir_path: None,
            test_signal: None,
            room_target: None,
            room_mic_calibration: None,
            room_measurement_file: None,
            room_measurement_map: None,
            brir_measurement_file: None,
            brir_measurement_map: None,
            brir_recording_file: None,
            brir_recording_speakers: None,
            brir_recording_sweep: None,
            headphone_measurement_file: None,
            headphone_measurement_map: None,
            headphone_compensation_file: None,
            headphone_files: Vec::new(),
            fs: None,
            plot: false,
            interactive_plots: false,
            channel_balance: None,
            decay: None,
            target_level: None,
            fr_combination_method: "average".to_string(),
            specific_limit: 400.0,
            generic_limit: 300.0,
            room_range: "schroeder".into(),
            room_volume: None,
            schroeder_freq: None,
            room_max_boost: 12.0,
            room_mode: "eq".into(),
            room_tuning_delay: "10".into(),
            room_tuning_phase_limit: "full".into(),
            room_tuning_max_boost: 6.0,
            room_tuning_curtain: 300.0,
            room_tuning_level_match: true,
            room_tuning2_mode: "mixed".into(),
            room_tuning2_max_boost: 10.0,
            room_tuning2_low: 20.0,
            room_tuning2_high: "auto".into(),
            room_tuning2_mimo: false,
            room_tuning2_fsiso: 150.0,
            room_tuning2_mimo_low: "auto".into(),
            room_tuning2_dip_limit: false,
            room_tuning2_low_protect: false,
            room_tuning2_bands: String::new(),
            room_tuning2_lf_align: false,
            room_tuning2_mode_decay: false,
            room_tuning2_hf_phase: false,
            room_tuning2_high_basis: "strict".into(),
            room_tuning2_high_transition: 1,
            room_tuning2_input_hp: "off".into(),
            room_tuning2_mimo_early: 60.0,
            room_tuning2_mimo_ear_guard: false,
            vbass_mode: "auto".into(),
            vbass_target: "standard".into(),
            layout_files: "auto".into(),
            missing_speakers: "silent".into(),
            lfe_mode: "none".into(),
            sofa: false,
            sofa_split_headphone_eq: false,
            itd_mode: "off".into(),
            head_radius: None,
            bass_boost_gain: 0.0,
            bass_boost_fc: 105.0,
            bass_boost_q: 0.76,
            tilt: 0.0,
            do_room_correction: true,
            do_headphone_compensation: true,
            do_equalization: true,
            remove_silent_channels: false,
            head_ms: 1.0,
            head_mode: "warn".into(),
            jamesdsp: false,
            hangloose: false,
            microphone_deviation_correction: false,
            mic_deviation_strength: 0.7,
            mic_deviation_debug_plots: false,
            output_truehd_layouts: false,
            vbass: false,
            vbass_freq: 250,
            vbass_hp: 15.0,
            vbass_polarity: "auto".to_string(),
        }
    }
}

/// Field names in canonical (2.x dataclass) order. The CLI, the service
/// defaults and the feature registry are checked against this list.
pub const FIELD_NAMES: [&str; 33] = [
    "dir_path",
    "test_signal",
    "room_target",
    "room_mic_calibration",
    "headphone_compensation_file",
    "fs",
    "plot",
    "interactive_plots",
    "channel_balance",
    "decay",
    "target_level",
    "fr_combination_method",
    "specific_limit",
    "generic_limit",
    "bass_boost_gain",
    "bass_boost_fc",
    "bass_boost_q",
    "tilt",
    "do_room_correction",
    "do_headphone_compensation",
    "do_equalization",
    "remove_silent_channels",
    "head_ms",
    "jamesdsp",
    "hangloose",
    "microphone_deviation_correction",
    "mic_deviation_strength",
    "mic_deviation_debug_plots",
    "output_truehd_layouts",
    "vbass",
    "vbass_freq",
    "vbass_hp",
    "vbass_polarity",
];

/// 3.x-only options, separate from the frozen 2.x dataclass surface.
pub const EXTENSION_FIELD_NAMES: [&str; 48] = [
    "room_range",
    "room_volume",
    "schroeder_freq",
    "room_max_boost",
    "room_mode",
    "room_tuning_delay",
    "room_tuning_phase_limit",
    "room_tuning_max_boost",
    "room_tuning_curtain",
    "room_tuning_level_match",
    "room_tuning2_mode",
    "room_tuning2_max_boost",
    "room_tuning2_low",
    "room_tuning2_high",
    "room_tuning2_mimo",
    "room_tuning2_fsiso",
    "room_tuning2_mimo_low",
    "vbass_mode",
    "vbass_target",
    "layout_files",
    "missing_speakers",
    "lfe_mode",
    "sofa",
    "sofa_split_headphone_eq",
    "itd_mode",
    "head_mode",
    "head_radius",
    "room_measurement_file",
    "room_measurement_map",
    "brir_measurement_file",
    "brir_measurement_map",
    "brir_recording_file",
    "brir_recording_speakers",
    "brir_recording_sweep",
    "headphone_measurement_file",
    "headphone_measurement_map",
    "headphone_files",
    "room_tuning2_dip_limit",
    "room_tuning2_low_protect",
    "room_tuning2_bands",
    "room_tuning2_lf_align",
    "room_tuning2_mode_decay",
    "room_tuning2_hf_phase",
    "room_tuning2_high_basis",
    "room_tuning2_high_transition",
    "room_tuning2_input_hp",
    "room_tuning2_mimo_early",
    "room_tuning2_mimo_ear_guard",
];

fn string_or_number<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::String(s) => Ok(s),
        serde_json::Value::Number(n) => Ok(n.to_string()),
        _ => Err(serde::de::Error::custom("expected a string or number")),
    }
}

fn trimmed_string<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    String::deserialize(deserializer).map(|value| value.trim().to_owned())
}

/// Parse the playback-order list of a single BRIR recording.
///
/// Speaker slot codes are case-sensitive. `LFE` and `LFE2` name measured
/// subwoofers, while `X` may appear more than once to skip recorded sweeps.
pub fn parse_recording_speakers(value: &str) -> Result<Vec<String>, String> {
    let mut seen = std::collections::HashSet::new();
    let mut entries = Vec::new();
    for (index, raw) in value.split(',').enumerate() {
        let entry = raw.trim();
        if entry.is_empty() {
            return Err(format!("recording speaker entry {} is empty", index + 1));
        }
        let known = crate::layouts::SLOTS.iter().any(|slot| slot.code == entry)
            || matches!(entry, "LFE" | "LFE2" | "X");
        if !known {
            return Err(format!("unknown recording speaker entry: {entry}"));
        }
        if entry != "X" && !seen.insert(entry.to_owned()) {
            return Err(format!("recording speaker entry is listed twice: {entry}"));
        }
        entries.push(entry.to_owned());
    }
    if !entries.iter().any(|entry| entry == "FL") {
        return Err("recording speaker list must contain FL".into());
    }
    Ok(entries)
}

fn parse_tuning2_bands(value: &str) -> Result<Vec<(f64, f64)>, &'static str> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(Vec::new());
    }
    let pairs: Vec<_> = value.split(',').collect();
    if pairs.len() > 4 {
        return Err("must contain at most four pairs");
    }
    let mut parsed = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let values: Vec<_> = pair.trim().split('-').collect();
        if values.len() != 2 {
            return Err("must contain lo-hi pairs");
        }
        let lo = values[0]
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or("must contain finite numbers")?;
        let hi = values[1]
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or("must contain finite numbers")?;
        if lo < 20.0 || hi > 20_000.0 || lo >= hi {
            return Err("must satisfy 20 <= lo < hi <= 20000");
        }
        parsed.push((lo, hi));
    }
    parsed.sort_by(|left, right| left.0.total_cmp(&right.0).then(left.1.total_cmp(&right.1)));
    Ok(parsed)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TuningDelay {
    Auto,
    Ms(f64),
}
impl TuningDelay {
    pub fn parse(s: &str) -> Option<Self> {
        if s == "auto" {
            return Some(Self::Auto);
        }
        s.parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && (2.0..=20.0).contains(v))
            .map(Self::Ms)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PhaseLimit {
    Off,
    Schroeder,
    Full,
    Hz(f64),
}
impl PhaseLimit {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "off" => Some(Self::Off),
            "schroeder" => Some(Self::Schroeder),
            "full" => Some(Self::Full),
            _ => s
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && (300.0..=20000.0).contains(v))
                .map(Self::Hz),
        }
    }
    pub fn frequency(self, fs: u32, schroeder: f64) -> f64 {
        match self {
            Self::Off => 0.0,
            Self::Schroeder => schroeder.min(300.0),
            Self::Full => fs as f64 / 2.0,
            Self::Hz(f) if f >= 0.45 * fs as f64 => fs as f64 / 2.0,
            Self::Hz(f) => f,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tuning2Mode {
    Zero,
    Mixed,
    Linear,
    Long,
    Ultra(f64),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModeParams {
    pub taps: usize,
    pub peq_bands: usize,
    pub lift_ms: f64,
    pub phase_frac: f64,
}
impl Tuning2Mode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "zero" => Some(Self::Zero),
            "mixed" => Some(Self::Mixed),
            "linear" => Some(Self::Linear),
            "long" => Some(Self::Long),
            _ => s
                .parse::<f64>()
                .ok()
                .filter(|x| x.is_finite() && (30. ..=200.).contains(x))
                .map(Self::Ultra),
        }
    }
    pub fn params(&self, fs: u32) -> ModeParams {
        let (taps, bands, lift, beta) = match *self {
            Self::Zero => (0, 32, 0., 0.),
            Self::Mixed => (2048, 16, 8., 6.),
            Self::Linear => (2048, 16, 28., 24.),
            Self::Long => (32768, 16, 200., 6.),
            Self::Ultra(ms) => {
                let mut n = 2048;
                while n < 16384 && 0.7 * n as f64 / 48. < ms - 2. {
                    n *= 2;
                }
                (n, 16, ms - 2., 24.)
            }
        };
        let taps = (taps as f64 * fs as f64 / 48000.).round_ties_even() as usize;
        ModeParams {
            taps,
            peq_bands: bands,
            lift_ms: lift.min(0.7 * taps as f64 / fs as f64 * 1000.),
            phase_frac: beta,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("invalid value for {field}: {reason}")]
    Invalid { field: String, reason: String },
}

impl ProcessingConfig {
    /// The 2.x dataclass defaults; use in tests that compare against 2.x oracle output.
    pub fn oracle_defaults() -> Self {
        Self {
            room_range: "legacy".into(),
            vbass_mode: "legacy".into(),
            ..Self::default()
        }
    }

    /// Parsed extra tuning2 correction bands, sorted by their lower edge.
    /// Validation must run before callers use this method.
    pub fn room_tuning2_bands(&self) -> Vec<(f64, f64)> {
        parse_tuning2_bands(&self.room_tuning2_bands).unwrap_or_default()
    }

    /// Validate the 3.x extension options without changing legacy validation semantics.
    pub fn validate_room_options(&self) -> Result<(), ConfigError> {
        let invalid = |field: &str, reason: &str| ConfigError::Invalid {
            field: field.into(),
            reason: reason.into(),
        };
        let set = |value: &Option<String>| {
            value
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty())
        };
        if !self.headphone_files.is_empty() {
            if set(&self.headphone_measurement_file) || set(&self.headphone_compensation_file) {
                return Err(invalid(
                    "headphone_files",
                    "cannot be used with headphone_measurement_file or headphone_compensation_file",
                ));
            }
            if self
                .headphone_files
                .iter()
                .any(|file| file.trim().is_empty())
            {
                return Err(invalid("headphone_files", "expected non-empty file paths"));
            }
        }
        let recording_file = set(&self.brir_recording_file);
        if recording_file && set(&self.brir_measurement_file) {
            return Err(invalid(
                "brir_recording_file",
                "cannot be used with brir_measurement_file",
            ));
        }
        if recording_file && !set(&self.brir_recording_speakers) {
            return Err(invalid(
                "brir_recording_speakers",
                "is required with brir_recording_file",
            ));
        }
        if !recording_file && set(&self.brir_recording_speakers) {
            return Err(invalid(
                "brir_recording_speakers",
                "requires brir_recording_file",
            ));
        }
        if !recording_file && set(&self.brir_recording_sweep) {
            return Err(invalid(
                "brir_recording_sweep",
                "requires brir_recording_file",
            ));
        }
        if recording_file {
            parse_recording_speakers(
                self.brir_recording_speakers
                    .as_deref()
                    .expect("checked as set"),
            )
            .map_err(|reason| invalid("brir_recording_speakers", &reason))?;
        }
        if !["legacy", "modes", "schroeder", "extreme"].contains(&self.room_range.as_str()) {
            return Err(invalid(
                "room_range",
                "must be legacy, modes, schroeder or extreme",
            ));
        }
        if !["eq", "tuning", "tuning2"].contains(&self.room_mode.as_str()) {
            return Err(invalid("room_mode", "must be eq, tuning or tuning2"));
        }
        if !["auto", "manual", "legacy"].contains(&self.vbass_mode.as_str()) {
            return Err(invalid("vbass_mode", "must be auto, manual or legacy"));
        }
        if !["standard", "harman"].contains(&self.vbass_target.as_str()) {
            return Err(invalid("vbass_target", "must be standard or harman"));
        }
        if self.vbass_target == "harman" && self.vbass_mode == "legacy" {
            return Err(invalid(
                "vbass_target",
                "harman requires vbass_mode auto or manual",
            ));
        }
        crate::layouts::LayoutFiles::parse(&self.layout_files)
            .map_err(|reason| invalid("layout_files", &reason))?;
        if !["silent", "neighbor"].contains(&self.missing_speakers.as_str()) {
            return Err(invalid("missing_speakers", "must be silent or neighbor"));
        }
        if !["none", "center", "all"].contains(&self.lfe_mode.as_str()) {
            return Err(invalid("lfe_mode", "must be none, center or all"));
        }
        if !["warn", "extend"].contains(&self.head_mode.as_str()) {
            return Err(invalid("head_mode", "must be warn or extend"));
        }
        if !["off", "symmetric", "model"].contains(&self.itd_mode.as_str()) {
            return Err(invalid("itd_mode", "must be off, symmetric or model"));
        }
        if self
            .head_radius
            .is_some_and(|radius| !radius.is_finite() || !(5.0..=15.0).contains(&radius))
        {
            return Err(invalid("head_radius", "must be between 5 and 15 cm"));
        }
        if TuningDelay::parse(&self.room_tuning_delay).is_none() {
            return Err(invalid("room_tuning_delay", "must be auto or 2–20 ms"));
        }
        if PhaseLimit::parse(&self.room_tuning_phase_limit).is_none() {
            return Err(invalid(
                "room_tuning_phase_limit",
                "must be off, schroeder, full or 300–20000 Hz",
            ));
        }
        if Tuning2Mode::parse(&self.room_tuning2_mode).is_none() {
            return Err(invalid(
                "room_tuning2_mode",
                "must be zero, mixed, linear, long or 30–200 ms",
            ));
        }
        parse_tuning2_bands(&self.room_tuning2_bands)
            .map_err(|reason| invalid("room_tuning2_bands", reason))?;
        if !["strict", "lenient"].contains(&self.room_tuning2_high_basis.as_str()) {
            return Err(invalid(
                "room_tuning2_high_basis",
                "must be strict or lenient",
            ));
        }
        if ![1, 2, 4].contains(&self.room_tuning2_high_transition) {
            return Err(invalid("room_tuning2_high_transition", "must be 1, 2 or 4"));
        }
        if self.room_tuning2_input_hp != "off" {
            self.room_tuning2_input_hp
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite() && (10.0..=50.0).contains(value))
                .ok_or_else(|| {
                    invalid(
                        "room_tuning2_input_hp",
                        "must be off or between 10 and 50 Hz",
                    )
                })?;
        }
        for (field, value, lo, hi) in [
            ("room_tuning2_high", &self.room_tuning2_high, 100.0, 20000.0),
            (
                "room_tuning2_mimo_low",
                &self.room_tuning2_mimo_low,
                15.0,
                150.0,
            ),
        ] {
            if value != "auto" {
                let v = value
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && (lo..=hi).contains(v))
                    .ok_or_else(|| invalid(field, "must be auto or within supported range"))?;
                if field == "room_tuning2_high" && v <= self.room_tuning2_low {
                    return Err(invalid(field, "must be above room_tuning2_low"));
                }
            }
        }
        for (field, value, lo, hi, exclusive) in [
            (
                "room_tuning2_max_boost",
                Some(self.room_tuning2_max_boost),
                0.0,
                10.0,
                false,
            ),
            (
                "room_tuning2_low",
                Some(self.room_tuning2_low),
                10.0,
                200.0,
                false,
            ),
            (
                "room_tuning2_fsiso",
                Some(self.room_tuning2_fsiso),
                50.0,
                150.0,
                false,
            ),
            (
                "room_tuning2_mimo_early",
                Some(self.room_tuning2_mimo_early),
                5.0,
                60.0,
                false,
            ),
            (
                "room_tuning_max_boost",
                Some(self.room_tuning_max_boost),
                0.0,
                12.0,
                false,
            ),
            (
                "room_tuning_curtain",
                Some(self.room_tuning_curtain),
                100.0,
                5000.0,
                false,
            ),
            ("room_volume", self.room_volume, 0.0, 10000.0, true),
            ("schroeder_freq", self.schroeder_freq, 50.0, 1000.0, false),
            (
                "room_max_boost",
                Some(self.room_max_boost),
                0.0,
                24.0,
                false,
            ),
        ] {
            if let Some(v) = value
                && (!v.is_finite() || v > hi || v < lo || (exclusive && v == lo))
            {
                return Err(invalid(field, "outside supported range"));
            }
        }
        Ok(())
    }

    /// Build a config from a loose JSON object, ignoring unknown keys exactly
    /// like 2.x `ProcessingConfig.from_kwargs`. Known keys with the wrong type
    /// are an error.
    pub fn from_kwargs(
        kwargs: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<Self, ConfigError> {
        let mut filtered = serde_json::Map::new();
        for (key, value) in kwargs {
            if key == "room_tuning2_bands" && !value.is_string() {
                return Err(ConfigError::Invalid {
                    field: key.clone(),
                    reason: "expected a string".into(),
                });
            }
            if key == "room_tuning2_input_hp" && !(value.is_string() || value.is_number()) {
                return Err(ConfigError::Invalid {
                    field: key.clone(),
                    reason: "expected a string or number".into(),
                });
            }
            if key == "room_tuning2_high_transition" && value.as_u64().is_none() {
                return Err(ConfigError::Invalid {
                    field: key.clone(),
                    reason: "expected a non-negative integer".into(),
                });
            }
            if matches!(key.as_str(), "sofa" | "sofa_split_headphone_eq") && !value.is_boolean() {
                return Err(ConfigError::Invalid {
                    field: key.clone(),
                    reason: "expected a boolean".into(),
                });
            }
            if FIELD_NAMES.contains(&key.as_str()) || EXTENSION_FIELD_NAMES.contains(&key.as_str())
            {
                filtered.insert(key.clone(), value.clone());
            }
        }
        let explicit_crossover =
            kwargs.contains_key("vbass_freq") && !kwargs.contains_key("vbass_mode");
        let mut config: Self = serde_json::from_value(serde_json::Value::Object(filtered))
            .map_err(|e| ConfigError::Invalid {
                field: "<kwargs>".to_string(),
                reason: e.to_string(),
            })?;
        // An explicit crossover opts into manual mode unless the caller chose a mode.
        if explicit_crossover {
            config.vbass_mode = "manual".into();
        }
        Ok(config)
    }
}
