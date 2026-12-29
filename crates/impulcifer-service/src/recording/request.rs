//! Ordered Python request validation. Do not deserialize before checking errors.
//! `decode` reads a JSON request in the 2.x order of errors;
//! `RecordingOptions::validated` checks a request built in Rust. Each rule is
//! one function that both call.
use super::{
    channel_order::ChannelOrder,
    checks::{DirectSound, ReferenceMeasurement},
    naming,
    sweep::{SweepSpec, validate_sweep_spec},
};
use crate::args::invalid;
use impulcifer_types::{
    audio::SharePreference,
    error::{Confirmation, ServiceError},
    ipc::ErrorCode,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Speakers,
    Headphones,
}

/// Raw wire fields remain Values to preserve Python's validation precedence.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RecordingRequest {
    pub mode: Value,
    pub play_path: Value,
    pub record_dir: Value,
    pub input_device: Value,
    pub output_device: Value,
    pub host_api: Value,
    pub channels: Value,
    pub force_channels: Value,
    pub append: Value,
    pub debug_plots: Value,
    pub confirm_warnings: Value,
    pub sweep: Value,
    pub expected_azimuths: Value,
    pub reference_measurements: Value,
}
#[derive(Clone, Debug, Serialize)]
pub struct ValidatedRecording {
    pub mode: Mode,
    pub share: SharePreference,
    pub channel_order: ChannelOrder,
    pub play_path: Option<String>,
    pub sweep_spec: Option<SweepSpec>,
    pub record_path: String,
    /// The folder as requested; record_path may be in a subfolder of it
    /// (recording::session). Not part of the 2.x validation golden.
    #[serde(skip_serializing)]
    pub record_dir: String,
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    pub host_api: Option<String>,
    pub channels: u16,
    pub append: bool,
    pub debug_plots: bool,
    pub expected_azimuths: Option<BTreeMap<String, f64>>,
    pub reference_measurements: Option<Vec<ReferenceMeasurement>>,
}
pub fn python_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(python_repr).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{}: {}", python_repr(&json!(k)), python_repr(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => v.to_string(),
    }
}
fn python_repr(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
    } else {
        python_string(v)
    }
}
pub fn optional_string(v: &Value) -> Option<String> {
    if v.is_null() {
        None
    } else {
        let s = python_string(v).trim().to_owned();
        (!s.is_empty()).then_some(s)
    }
}
fn unknown(
    v: &serde_json::Map<String, Value>,
    fields: &[&str],
    message: &str,
) -> Result<(), ServiceError> {
    let mut names: Vec<_> = v.keys().filter(|k| !fields.contains(&k.as_str())).collect();
    names.sort();
    if names.is_empty() {
        Ok(())
    } else {
        Err(ServiceError::new(
            ErrorCode::InvalidRequest,
            message,
            json!({"fields":names}),
            false,
        ))
    }
}
pub fn validate_sweep(sweep: &Value, mode: Mode) -> Result<Option<SweepSpec>, Value> {
    decode_sweep(sweep, mode).map_err(|error| error.envelope())
}
pub(crate) fn decode_sweep(sweep: &Value, mode: Mode) -> Result<Option<SweepSpec>, ServiceError> {
    if sweep.is_null() {
        return Ok(None);
    }
    let o = sweep
        .as_object()
        .ok_or_else(|| invalid("sweep must be an object."))?;
    unknown(
        o,
        &["mode", "fs", "duration", "speakers", "tracks"],
        "Unknown sweep fields.",
    )?;
    let m = o.get("mode").cloned().unwrap_or(json!("default"));
    let m = m
        .as_str()
        .filter(|m| ["default", "custom", "file"].contains(m))
        .ok_or_else(|| invalid("sweep.mode must be default, custom or file."))?;
    if m == "file" {
        return Ok(None);
    }
    let mut spec = SweepSpec::default();
    if mode != Mode::Headphones {
        let names = o.get("speakers").cloned().unwrap_or(json!(["FL", "FR"]));
        spec.speakers = match names {
            Value::String(s) => s.split(',').map(str::to_owned).collect(),
            Value::Array(a) => a.iter().map(python_string).collect(),
            _ => {
                return Err(invalid(
                    "sweep.speakers must be a list or comma-separated string.",
                ));
            }
        };
        spec.tracks = o
            .get("tracks")
            .cloned()
            .unwrap_or(json!("stereo"))
            .as_str()
            .ok_or_else(|| invalid("sweep.tracks must be a string."))?
            .into();
    }
    if m == "custom" {
        let fs = o.get("fs").cloned().unwrap_or(json!(48000));
        let fs = fs
            .as_f64()
            .filter(|n| n.is_finite() && n.fract() == 0.0)
            .ok_or_else(|| invalid("sweep.fs must be an integer."))?;
        spec.duration = o
            .get("duration")
            .cloned()
            .unwrap_or(json!(5.0))
            .as_f64()
            .ok_or_else(|| invalid("sweep.duration must be a number."))?;
        // Out-of-range rates still follow speaker/layout errors, as in Python.
        spec.fs = if (0.0..=u32::MAX as f64).contains(&fs) {
            fs as u32
        } else {
            0
        };
    }
    validate_sweep_spec(spec).map(Some).map_err(invalid)
}
fn boolean(o: &serde_json::Map<String, Value>, name: &str) -> Result<bool, ServiceError> {
    o.get(name).map_or(Ok(false), |v| {
        v.as_bool()
            .ok_or_else(|| invalid(format!("{name} must be a boolean.")))
    })
}
// Python re.search(SPEAKER_LIST_PATTERN, basename), not a known-speaker lookup:
// names of two or three capitals or a lone X (skipped sweep), with at least one
// real name ahead (core/constants.py, 2.14.3), extended with known digit slots.
fn filename_speakers(path: &str) -> Option<Vec<String>> {
    let name = path.rsplit(std::path::is_separator).next().unwrap_or("");
    let b = name.as_bytes();
    // `[A-Z]{2,3}|X` at `pos`: the end of the name, greedy like the regex.
    let element = |pos: usize| -> Option<usize> {
        let mut end = pos;
        while end < b.len() && end - pos < 3 && b[end].is_ascii_uppercase() {
            end += 1;
        }
        if end - pos == 2
            && b.get(end).is_some_and(u8::is_ascii_digit)
            && impulcifer_types::constants::SPEAKER_NAMES.contains(&&name[pos..end + 1])
        {
            end += 1;
        }
        if end - pos >= 2 {
            Some(end)
        } else if b.get(pos) == Some(&b'X') {
            Some(pos + 1)
        } else {
            None
        }
    };
    // `(?=[A-Z,]*[A-Z]{2})`: two adjacent capitals before the run of capitals
    // and commas starting at `pos` ends.
    let real_name_ahead = |pos: usize| {
        let run = b[pos..]
            .iter()
            .take_while(|c| c.is_ascii_uppercase() || **c == b',')
            .count();
        b[pos..pos + run]
            .windows(2)
            .any(|w| w[0].is_ascii_uppercase() && w[1].is_ascii_uppercase())
    };
    for start in 0..b.len() {
        if !real_name_ahead(start) {
            continue;
        }
        let Some(mut pos) = element(start) else {
            continue;
        };
        let mut names = vec![name[start..pos].to_owned()];
        while b.get(pos) == Some(&b',') {
            let Some(end) = element(pos + 1) else { break };
            names.push(name[pos + 1..end].to_owned());
            pos = end;
        }
        return Some(names);
    }
    None
}
fn record_dir(dir: &str) -> Result<String, ServiceError> {
    optional_text(Some(dir)).ok_or_else(|| invalid("record_dir is required."))
}
fn optional_text(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}
fn checked_azimuths<'a>(
    values: impl Iterator<Item = (&'a String, Option<f64>)>,
    sweep: Option<&SweepSpec>,
) -> Result<BTreeMap<String, f64>, ServiceError> {
    let speakers = sweep.map(|spec| spec.speakers.as_slice()).unwrap_or(&[]);
    let mut expected = BTreeMap::new();
    for (speaker, value) in values {
        let speaker = speaker.to_ascii_uppercase();
        if !speakers.contains(&speaker) {
            return Err(invalid(format!(
                "expected_azimuths speaker {speaker} is not in the sweep speaker list."
            )));
        }
        let angle = value
            .filter(|angle| angle.is_finite() && (-180.0..=180.0).contains(angle))
            .ok_or_else(|| {
                invalid(format!(
                    "expected_azimuths.{speaker} must be a finite number from -180 to 180."
                ))
            })?;
        expected.insert(speaker, angle);
    }
    Ok(expected)
}
fn reference_count(count: usize) -> Result<(), ServiceError> {
    if count > 64 {
        return Err(invalid(
            "reference_measurements may contain at most 64 entries.",
        ));
    }
    Ok(())
}
fn reference_speaker(name: &str) -> Result<String, ServiceError> {
    let speaker = name.to_ascii_uppercase();
    if !impulcifer_types::constants::SPEAKER_NAMES.contains(&speaker.as_str()) {
        return Err(invalid(format!(
            "reference_measurements speaker {speaker} is not recognised."
        )));
    }
    Ok(speaker)
}
fn reference_number(name: &str, value: Option<f64>) -> Result<f64, ServiceError> {
    value.filter(|number| number.is_finite()).ok_or_else(|| {
        invalid(format!(
            "reference_measurements.{name} must be a finite number or null."
        ))
    })
}
fn reference_azimuth(azimuth: Option<f64>) -> Result<Option<f64>, ServiceError> {
    if azimuth.is_some_and(|value| !(-180.0..=180.0).contains(&value)) {
        return Err(invalid(
            "reference_measurements.azimuth must be from -180 to 180.",
        ));
    }
    Ok(azimuth)
}
/// The rate and the number of samples each ear must hold: 6 ms.
fn direct_rate(fs: Option<u64>) -> Result<(u32, usize), ServiceError> {
    let fs = fs
        .filter(|fs| (8_000..=768_000).contains(fs))
        .and_then(|fs| u32::try_from(fs).ok())
        .ok_or_else(|| {
            invalid("reference_measurements.direct.fs must be an integer from 8000 to 768000.")
        })?;
    let length = (6.0 * f64::from(fs) / 1000.0).round() as usize;
    if length > 4096 {
        return Err(invalid(
            "reference_measurements.direct length must not exceed 4096.",
        ));
    }
    Ok((fs, length))
}
fn direct_samples(
    name: &str,
    length: usize,
    values: impl ExactSizeIterator<Item = Option<f64>>,
) -> Result<Vec<f64>, ServiceError> {
    if values.len() != length {
        return Err(invalid(format!(
            "reference_measurements.direct.{name} must contain exactly {length} numbers."
        )));
    }
    values
        .map(|value| {
            value.filter(|value| value.is_finite()).ok_or_else(|| {
                invalid(format!(
                    "reference_measurements.direct.{name} must contain only finite numbers."
                ))
            })
        })
        .collect()
}
fn checked_reference(
    reference: ReferenceMeasurement,
) -> Result<ReferenceMeasurement, ServiceError> {
    let number = |name, value: Option<f64>| {
        value
            .map(|value| reference_number(name, Some(value)))
            .transpose()
    };
    let speaker = reference_speaker(&reference.speaker)?;
    let azimuth = reference_azimuth(number("azimuth", reference.azimuth)?)?;
    let direct = reference
        .direct
        .map(|direct| {
            let (fs, length) = direct_rate(Some(direct.fs.into()))?;
            let samples =
                |name, ear: Vec<f64>| direct_samples(name, length, ear.into_iter().map(Some));
            Ok::<_, ServiceError>(DirectSound {
                fs,
                left: samples("left", direct.left)?,
                right: samples("right", direct.right)?,
            })
        })
        .transpose()?;
    Ok(ReferenceMeasurement {
        speaker,
        itd_us: number("itd_us", reference.itd_us)?,
        lf_db: number("lf_db", reference.lf_db)?,
        lf_ild_db: number("lf_ild_db", reference.lf_ild_db)?,
        azimuth,
        direct,
    })
}
fn playback_file(path: &str) -> Result<String, ServiceError> {
    let play = path.trim().to_owned();
    if !Path::new(&play).is_file() {
        return Err(ServiceError::new(
            ErrorCode::FileNotFound,
            "Playback file does not exist.",
            json!({"path":play}),
            false,
        ));
    }
    Ok(play)
}
fn channel_count(channels: Option<u64>) -> Result<u16, ServiceError> {
    channels
        .filter(|n| (1..=64).contains(n))
        .map(|n| n as u16)
        .ok_or_else(|| invalid("channels must be an integer from 1 to 64."))
}
/// The channels to capture and the file to write, after the warnings that a
/// person can wave through with `confirm`.
fn recording_target(
    mode: Mode,
    play_path: Option<&str>,
    sweep: Option<&SweepSpec>,
    dir: &str,
    channels: u16,
    force_channels: bool,
    confirm: bool,
) -> Result<(u16, String), ServiceError> {
    if mode == Mode::Headphones {
        if let Some(play) = play_path {
            let wav = impulcifer_io::read_wav(Path::new(play));
            let count = wav.as_ref().map(|w| w.tracks.len()).unwrap_or(0);
            if count == 0 || count > 2 {
                let key = if !Path::new(play).exists() {
                    "error_headphones_play_file_missing"
                } else if count > 2 {
                    "error_headphones_play_file_too_many_channels"
                } else {
                    "error_headphones_play_file_unreadable"
                };
                return Err(ServiceError::new(
                    ErrorCode::InvalidRequest,
                    key,
                    json!({"path":play,"channels":count}),
                    false,
                ));
            }
            if count == 1 && !confirm {
                return Err(ServiceError::confirm(
                    "Mono playback produces generic L=R headphone compensation.",
                    Confirmation::HeadphonesMono,
                ));
            }
        }
        return Ok((2, naming::resolve_headphones_record_path(dir)));
    }
    let channels = if force_channels { channels } else { 2 };
    let path = if let Some(spec) = sweep {
        naming::resolve_record_path_for_speakers(dir, &spec.speakers).map_err(invalid)?
    } else {
        naming::resolve_record_path(dir, play_path.unwrap_or(""))
    };
    if force_channels
        && !confirm
        && let Some(expected_speakers) = filename_speakers(&path)
        && expected_speakers.len() * 2 != usize::from(channels)
    {
        return Err(ServiceError::confirm(
            "Selected recording channels do not match the sweep speaker count.",
            Confirmation::ChannelCountMismatch {
                expected_speakers,
                selected_channels: channels,
            },
        ));
    }
    Ok((channels, path))
}

/// What a recording plays.
#[derive(Clone, Debug, PartialEq)]
pub enum RecordingSource {
    /// A generated sweep. A headphone recording always plays FL,FR in stereo.
    Sweep(SweepSpec),
    /// A WAV or TrueHD/MLP file.
    File(String),
}

/// One recording, as a caller in Rust asks for it.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordingOptions {
    pub mode: Mode,
    pub share: SharePreference,
    pub channel_order: ChannelOrder,
    pub source: RecordingSource,
    pub record_dir: String,
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    pub host_api: Option<String>,
    /// Channels to capture, used only with `force_channels`; two otherwise.
    pub channels: u16,
    pub force_channels: bool,
    pub append: bool,
    pub debug_plots: bool,
    /// Go ahead although the request would end in `CONFIRMATION_REQUIRED`.
    pub confirm_warnings: bool,
    /// Speaker directions to check the recording against; needs a sweep and is
    /// ignored for headphones.
    pub expected_azimuths: Option<BTreeMap<String, f64>>,
    pub reference_measurements: Option<Vec<ReferenceMeasurement>>,
}

impl RecordingOptions {
    /// The defaults of the JSON request.
    pub fn new(mode: Mode, source: RecordingSource, record_dir: impl Into<String>) -> Self {
        Self {
            mode,
            share: SharePreference::Auto,
            channel_order: ChannelOrder::Auto,
            source,
            record_dir: record_dir.into(),
            input_device: None,
            output_device: None,
            host_api: None,
            channels: 2,
            force_channels: false,
            append: false,
            debug_plots: false,
            confirm_warnings: false,
            expected_azimuths: None,
            reference_measurements: None,
        }
    }

    /// Apply every request rule, in the order the JSON request reports them.
    pub(crate) fn validated(self) -> Result<ValidatedRecording, ServiceError> {
        let dir = record_dir(&self.record_dir)?;
        let (sweep_spec, file) = match self.source {
            RecordingSource::Sweep(spec) => (Some(checked_sweep(spec, self.mode)?), None),
            RecordingSource::File(path) => (None, Some(path)),
        };
        let expected_azimuths = self
            .expected_azimuths
            .filter(|_| self.mode == Mode::Speakers)
            .map(|values| {
                checked_azimuths(
                    values.iter().map(|(name, value)| (name, Some(*value))),
                    sweep_spec.as_ref(),
                )
            })
            .transpose()?;
        let reference_measurements = self
            .reference_measurements
            .map(|references| {
                reference_count(references.len())?;
                references.into_iter().map(checked_reference).collect()
            })
            .transpose()?;
        let play_path = file.as_deref().map(playback_file).transpose()?;
        let (channels, record_path) = recording_target(
            self.mode,
            play_path.as_deref(),
            sweep_spec.as_ref(),
            &dir,
            channel_count(Some(self.channels.into()))?,
            self.force_channels,
            self.confirm_warnings,
        )?;
        Ok(ValidatedRecording {
            mode: self.mode,
            share: self.share,
            channel_order: self.channel_order,
            play_path,
            sweep_spec,
            record_path,
            record_dir: dir,
            input_device: optional_text(self.input_device.as_deref()),
            output_device: optional_text(self.output_device.as_deref()),
            host_api: optional_text(self.host_api.as_deref()),
            channels,
            append: self.append && self.mode == Mode::Speakers,
            debug_plots: self.debug_plots,
            expected_azimuths,
            reference_measurements,
        })
    }
}

pub(crate) fn checked_sweep(mut spec: SweepSpec, mode: Mode) -> Result<SweepSpec, ServiceError> {
    if mode == Mode::Headphones {
        let SweepSpec {
            speakers, tracks, ..
        } = SweepSpec::default();
        spec.speakers = speakers;
        spec.tracks = tracks;
    }
    validate_sweep_spec(spec).map_err(invalid)
}

pub fn validate(request: &Value) -> Result<ValidatedRecording, Value> {
    decode(request).map_err(|error| error.envelope())
}

pub(crate) fn decode(request: &Value) -> Result<ValidatedRecording, ServiceError> {
    let o = request
        .as_object()
        .ok_or_else(|| invalid("Recording request must be an object."))?;
    unknown(
        o,
        &[
            "mode",
            "share_mode",
            "channel_order",
            "play_path",
            "record_dir",
            "input_device",
            "output_device",
            "host_api",
            "channels",
            "force_channels",
            "append",
            "debug_plots",
            "confirm_warnings",
            "sweep",
            "expected_azimuths",
            "reference_measurements",
        ],
        "Unknown recording fields.",
    )?;
    let mode = match o.get("mode").cloned().unwrap_or(json!("speakers")).as_str() {
        Some("speakers") => Mode::Speakers,
        Some("headphones") => Mode::Headphones,
        _ => return Err(invalid("mode must be speakers or headphones.")),
    };
    let raw_share = o.get("share_mode").unwrap_or(&Value::Null);
    let share = if raw_share.is_null() {
        SharePreference::Auto
    } else {
        raw_share
            .as_str()
            .and_then(SharePreference::parse)
            .ok_or_else(|| {
                ServiceError::new(
                    ErrorCode::InvalidRequest,
                    "share_mode must be auto, exclusive or shared.",
                    json!({"share_mode":raw_share}),
                    false,
                )
            })?
    };
    let raw_channel_order = o.get("channel_order").unwrap_or(&Value::Null);
    let channel_order = if raw_channel_order.is_null() {
        ChannelOrder::Auto
    } else {
        raw_channel_order
            .as_str()
            .and_then(ChannelOrder::parse)
            .ok_or_else(|| {
                ServiceError::new(
                    ErrorCode::InvalidRequest,
                    "channel_order must be auto, standard or hdmi.",
                    json!({"channel_order":raw_channel_order}),
                    false,
                )
            })?
    };
    let dir = record_dir(&python_string(o.get("record_dir").unwrap_or(&json!(""))))?;
    let sweep_spec = decode_sweep(&request["sweep"], mode)?;
    let expected_azimuths =
        if mode == Mode::Headphones || o.get("expected_azimuths").is_none_or(Value::is_null) {
            None
        } else {
            let values = o["expected_azimuths"]
                .as_object()
                .ok_or_else(|| invalid("expected_azimuths must be an object."))?;
            Some(checked_azimuths(
                values.iter().map(|(name, value)| (name, value.as_f64())),
                sweep_spec.as_ref(),
            )?)
        };
    let reference_measurements =
        if o.get("reference_measurements").is_none_or(Value::is_null) {
            None
        } else {
            let values = o["reference_measurements"]
                .as_array()
                .ok_or_else(|| invalid("reference_measurements must be an array."))?;
            reference_count(values.len())?;
            let mut references = Vec::with_capacity(values.len());
            for value in values {
                let object = value
                    .as_object()
                    .ok_or_else(|| invalid("reference_measurements entries must be objects."))?;
                unknown(
                    object,
                    &[
                        "speaker",
                        "itd_us",
                        "lf_db",
                        "lf_ild_db",
                        "azimuth",
                        "direct",
                    ],
                    "Unknown reference_measurements fields.",
                )?;
                let speaker =
                    reference_speaker(object.get("speaker").and_then(Value::as_str).ok_or_else(
                        || invalid("reference_measurements speaker must be a string."),
                    )?)?;
                let optional_number = |name: &str| match object.get(name) {
                    None | Some(Value::Null) => Ok(None),
                    Some(value) => reference_number(name, value.as_f64()).map(Some),
                };
                let azimuth = reference_azimuth(optional_number("azimuth")?)?;
                let direct = match object.get("direct") {
                    None | Some(Value::Null) => None,
                    Some(value) => {
                        let direct = value.as_object().ok_or_else(|| {
                            invalid("reference_measurements.direct must be an object or null.")
                        })?;
                        unknown(
                            direct,
                            &["fs", "left", "right"],
                            "Unknown reference_measurements.direct fields.",
                        )?;
                        let (fs, length) = direct_rate(direct.get("fs").and_then(Value::as_u64))?;
                        let samples = |name: &str| -> Result<Vec<f64>, ServiceError> {
                            let values =
                                direct.get(name).and_then(Value::as_array).ok_or_else(|| {
                                    invalid(format!(
                                        "reference_measurements.direct.{name} must be an array."
                                    ))
                                })?;
                            direct_samples(name, length, values.iter().map(Value::as_f64))
                        };
                        Some(DirectSound {
                            fs,
                            left: samples("left")?,
                            right: samples("right")?,
                        })
                    }
                };
                references.push(ReferenceMeasurement {
                    speaker,
                    itd_us: optional_number("itd_us")?,
                    lf_db: optional_number("lf_db")?,
                    lf_ild_db: optional_number("lf_ild_db")?,
                    azimuth,
                    direct,
                });
            }
            Some(references)
        };
    let play_path = if sweep_spec.is_some() {
        None
    } else {
        Some(playback_file(&python_string(
            o.get("play_path").unwrap_or(&json!("")),
        ))?)
    };
    let channels = channel_count(o.get("channels").map_or(Some(2), Value::as_u64))?;
    let force_channels = boolean(o, "force_channels")?;
    let confirm = boolean(o, "confirm_warnings")?;
    // 2.x ignores append for headphones without looking at it.
    let append = mode == Mode::Speakers && boolean(o, "append")?;
    let (channels, record_path) = recording_target(
        mode,
        play_path.as_deref(),
        sweep_spec.as_ref(),
        &dir,
        channels,
        force_channels,
        confirm,
    )?;
    let debug_plots = boolean(o, "debug_plots")?;
    Ok(ValidatedRecording {
        mode,
        share,
        channel_order,
        play_path,
        sweep_spec,
        record_path,
        record_dir: dir,
        input_device: optional_string(&request["input_device"]),
        output_device: optional_string(&request["output_device"]),
        host_api: optional_string(&request["host_api"]),
        channels,
        append,
        debug_plots,
        expected_azimuths,
        reference_measurements,
    })
}

#[cfg(test)]
mod tests {
    use super::filename_speakers;

    #[test]
    fn filename_speakers_read_digit_slot_codes_whole() {
        assert_eq!(
            filename_speakers("SL1,SR1.wav"),
            Some(vec!["SL1".to_owned(), "SR1".to_owned()])
        );
        assert_eq!(
            filename_speakers("take BL1,BR1,BL2,BR2.wav"),
            Some(vec!["BL1".into(), "BR1".into(), "BL2".into(), "BR2".into()])
        );
        // An unknown digit code is not a slot: only its capitals match, as before.
        assert_eq!(
            filename_speakers("FC,XY1.wav"),
            Some(vec!["FC".into(), "XY".into()])
        );
    }

    /// Expected values are `re.search(SPEAKER_LIST_PATTERN, name).group(1)` of
    /// the 2.14.3 pattern in core/constants.py.
    #[test]
    fn filename_speakers_follow_the_python_pattern_with_the_skip_placeholder() {
        let cases: [(&str, Option<&[&str]>); 18] = [
            ("FL,FR.wav", Some(&["FL", "FR"])),
            ("FC,X.wav", Some(&["FC", "X"])),
            ("X,FC.wav", Some(&["X", "FC"])),
            ("X.wav", None),
            ("X,X.wav", None),
            ("C.wav", None),
            ("headphones.wav", None),
            (
                "FL,FR,FC,SL,SR,BL,BR.wav",
                Some(&["FL", "FR", "FC", "SL", "SR", "BL", "BR"]),
            ),
            ("TFL,TFR.wav", Some(&["TFL", "TFR"])),
            ("FLFR.wav", Some(&["FLF"])),
            ("aX,FL.wav", Some(&["X", "FL"])),
            ("FC,x.wav", Some(&["FC"])),
            ("FL,X,FR.wav", Some(&["FL", "X", "FR"])),
            ("FL,.wav", Some(&["FL"])),
            ("my FC,X take 2.wav", Some(&["FC", "X"])),
            ("room-FC,X-left.wav", Some(&["FC", "X"])),
            ("FC,XY.wav", Some(&["FC", "XY"])),
            ("X,Xa,FL.wav", Some(&["FL"])),
        ];
        for (name, expected) in cases {
            assert_eq!(
                filename_speakers(name),
                expected.map(|v| v.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
                "{name}"
            );
        }
    }
}
