//! IPC seconds-based validation, application/impulcifer_service.py:1199-1329.
//! `decode` reads a JSON request in the 2.x order of errors; `validate` checks
//! a request built in Rust. Each rule is one function that both call.
use super::eq_select::{EqChoices, SLOTS};
use crate::args::invalid;
use impulcifer_types::{
    config::{ConfigError, DecaySpec, EXTENSION_FIELD_NAMES, FIELD_NAMES, ProcessingConfig},
    constants::SPEAKER_NAMES,
    error::ServiceError,
    ipc::ErrorCode,
};
use serde_json::{Value, json};
use std::path::Path;

/// One BRIR run. `config.dir_path` names the measurement folder; relative EQ
/// files are looked up from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    pub config: ProcessingConfig,
    pub eq: EqChoices,
}

impl Request {
    /// What the JSON surface makes of a `start_brir` request. Looks at the
    /// measurement folder and the EQ files.
    pub fn from_json(request: &Value) -> Result<Self, ServiceError> {
        decode(request)
    }

    /// The request as a job gets it, once it has passed every rule. Looks at the
    /// same files.
    pub fn checked(self) -> Result<Self, ServiceError> {
        validate(self)
    }
}

pub(crate) fn measurement_dir(dir: &str) -> Result<&str, ServiceError> {
    let dir = dir.trim();
    if Path::new(dir).is_dir() {
        Ok(dir)
    } else {
        Err(ServiceError::new(
            ErrorCode::FileNotFound,
            "Measurement directory does not exist.",
            json!({"path":dir}),
            false,
        ))
    }
}
fn set_text(text: &str) -> Option<&str> {
    Some(text.trim()).filter(|text| !text.is_empty())
}
fn clamp_crossover(hz: f64) -> f64 {
    hz.clamp(30.0, 500.0)
}
const FR_COMBINATION: (&str, &[&str]) = ("fr_combination_method", &["average", "conservative"]);
const VBASS_POLARITY: (&str, &[&str]) = ("vbass_polarity", &["auto", "normal", "invert"]);
fn one_of((name, choices): (&str, &[&str]), value: Option<&str>) -> Result<(), ServiceError> {
    if value.is_some_and(|value| choices.contains(&value)) {
        Ok(())
    } else {
        Err(invalid(format!(
            "{name} must be one of: {}.",
            choices.join(", ")
        )))
    }
}
fn balance_method(value: Option<&str>) -> Result<(), ServiceError> {
    if value.is_some_and(|s| ["trend", "left", "right", "avg", "min", "mids"].contains(&s)) {
        Ok(())
    } else {
        Err(invalid(
            "channel_balance must be a dB number or one of: trend, left, right, avg, min, mids.",
        ))
    }
}
/// One number stands for every speaker.
fn decay_per_channel(decay: Option<DecaySpec>) -> Result<DecaySpec, ServiceError> {
    let channels = match decay {
        Some(DecaySpec::Uniform(seconds)) => SPEAKER_NAMES
            .iter()
            .map(|name| ((*name).to_owned(), seconds))
            .collect(),
        Some(DecaySpec::PerChannel(channels)) => channels,
        None => Default::default(),
    };
    if !channels.is_empty()
        && channels
            .iter()
            .all(|(name, seconds)| SPEAKER_NAMES.contains(&name.as_str()) && *seconds > 0.0)
    {
        Ok(DecaySpec::PerChannel(channels))
    } else {
        Err(invalid(
            "decay must be a positive number of seconds or a {channel: seconds} object for FL/FC/FR/SL/SR/BL/BR.",
        ))
    }
}
fn extension_options(config: &ProcessingConfig) -> Result<(), ServiceError> {
    config.validate_room_options().map_err(|e| {
        let ConfigError::Invalid { ref field, .. } = e;
        field_error(&e, field)
    })
}
fn field_error(error: &ConfigError, field: &str) -> ServiceError {
    ServiceError::new(
        ErrorCode::InvalidRequest,
        error.to_string(),
        json!({"field":field}),
        false,
    )
}

/// JSON cannot carry NaN or infinity; a number a screen parsed from text can be
/// either, and would end as an unwritable sample after all the work.
fn finite_numbers(config: &ProcessingConfig) -> Result<(), ServiceError> {
    let decay = match &config.decay {
        Some(DecaySpec::Uniform(seconds)) => vec![*seconds],
        Some(DecaySpec::PerChannel(channels)) => channels.values().copied().collect(),
        None => Vec::new(),
    };
    let numbers = [
        ("target_level", config.target_level),
        ("specific_limit", Some(config.specific_limit)),
        ("generic_limit", Some(config.generic_limit)),
        ("bass_boost_gain", Some(config.bass_boost_gain)),
        ("bass_boost_fc", Some(config.bass_boost_fc)),
        ("bass_boost_q", Some(config.bass_boost_q)),
        ("tilt", Some(config.tilt)),
        ("head_ms", Some(config.head_ms)),
        ("head_radius", config.head_radius),
        (
            "mic_deviation_strength",
            Some(config.mic_deviation_strength),
        ),
        ("vbass_hp", Some(config.vbass_hp)),
    ];
    let broken = numbers
        .into_iter()
        .filter_map(|(field, value)| Some((field, value?)))
        .chain(decay.into_iter().map(|seconds| ("decay", seconds)))
        .find(|(_, value)| !value.is_finite());
    match broken {
        None => Ok(()),
        Some((field, _)) => Err(ServiceError::new(
            ErrorCode::InvalidRequest,
            format!("{field} must be a finite number."),
            json!({"field":field}),
            false,
        )),
    }
}

/// Apply every request rule to a request built in Rust, in the order the JSON
/// request reports them.
pub(crate) fn validate(request: Request) -> Result<Request, ServiceError> {
    let Request { mut config, eq } = request;
    let dir = measurement_dir(config.dir_path.as_deref().unwrap_or(""))?.to_owned();
    config.dir_path = Some(dir.clone());
    for text in [
        &mut config.test_signal,
        &mut config.room_target,
        &mut config.room_mic_calibration,
        &mut config.room_measurement_file,
        &mut config.brir_measurement_file,
        &mut config.brir_recording_file,
        &mut config.brir_recording_speakers,
        &mut config.brir_recording_sweep,
        &mut config.headphone_measurement_file,
        &mut config.headphone_compensation_file,
    ] {
        *text = text.as_deref().and_then(set_text).map(str::to_owned);
    }
    finite_numbers(&config)?;
    config.room_tuning2_bands = config.room_tuning2_bands.trim().to_owned();
    config.vbass_freq = clamp_crossover(f64::from(config.vbass_freq)) as u32;
    one_of(FR_COMBINATION, Some(&config.fr_combination_method))?;
    one_of(VBASS_POLARITY, Some(&config.vbass_polarity))?;
    // The config holds a dB number as text.
    if let Some(balance) = &config.channel_balance
        && !balance.parse::<f64>().is_ok_and(f64::is_finite)
    {
        balance_method(Some(balance))?;
    }
    if config.decay.is_some() {
        config.decay = Some(decay_per_channel(config.decay.take())?);
    }
    let eq = eq.resolved(Path::new(&dir))?;
    extension_options(&config)?;
    Ok(Request { config, eq })
}

pub(crate) fn decode(value: &Value) -> Result<Request, ServiceError> {
    let object = value
        .as_object()
        .ok_or_else(|| invalid("BRIR request must be an object."))?;
    let unknown: Vec<_> = object
        .keys()
        .filter(|k| {
            !FIELD_NAMES.contains(&k.as_str())
                && !EXTENSION_FIELD_NAMES.contains(&k.as_str())
                && !SLOTS.iter().any(|(f, _, _)| f == k)
        })
        .collect();
    if !unknown.is_empty() {
        return Err(ServiceError::new(
            ErrorCode::InvalidRequest,
            "Unknown BRIR fields.",
            json!({"fields":unknown}),
            false,
        ));
    }
    let dir = measurement_dir(object.get("dir_path").and_then(Value::as_str).unwrap_or(""))?;
    let mut params = object.clone();
    params.insert("dir_path".into(), json!(dir));
    for name in [
        "test_signal",
        "room_target",
        "room_mic_calibration",
        "room_measurement_file",
        "brir_measurement_file",
        "brir_recording_file",
        "brir_recording_speakers",
        "brir_recording_sweep",
        "headphone_measurement_file",
        "headphone_compensation_file",
    ] {
        if let Some(v) = params.get_mut(name)
            && let Some(s) = v.as_str()
        {
            *v = json!(set_text(s));
        }
    }
    for name in ["fs", "vbass_freq"] {
        if let Some(v) = params.get_mut(name)
            && !(name == "fs" && v.is_null())
        {
            let n = v
                .as_f64()
                .filter(|n| n.is_finite() && n.fract() == 0.0)
                .ok_or_else(|| invalid(format!("{name} must be an integer.")))?;
            let n = if name == "vbass_freq" {
                clamp_crossover(n)
            } else {
                n
            };
            if n < 0.0 || n > u32::MAX as f64 {
                return Err(invalid(format!("{name} is outside supported range.")));
            }
            *v = json!(n as u32);
        }
    }
    for rule in [FR_COMBINATION, VBASS_POLARITY] {
        if let Some(v) = params.get(rule.0) {
            one_of(rule, v.as_str())?;
        }
    }
    if let Some(v) = params.get_mut("channel_balance")
        && !v.is_null()
    {
        if v.is_number() {
            *v = json!(v.to_string());
        } else {
            balance_method(v.as_str())?;
        }
    }
    if let Some(v) = params.get_mut("decay")
        && !v.is_null()
    {
        *v = json!(decay_per_channel(serde_json::from_value(v.take()).ok())?);
    }
    let eq = EqChoices::from_request(&params, Path::new(dir))?;
    for (field, _, _) in SLOTS {
        params.remove(field);
    }
    // Deserialize extensions individually so type errors identify the field too.
    for name in EXTENSION_FIELD_NAMES {
        if let Some(value) = params.get(name) {
            let mut field = serde_json::Map::new();
            field.insert(name.into(), value.clone());
            let candidate =
                ProcessingConfig::from_kwargs(&field).map_err(|e| field_error(&e, name))?;
            if ![
                "brir_recording_file",
                "brir_recording_speakers",
                "brir_recording_sweep",
            ]
            .contains(&name)
            {
                candidate
                    .validate_room_options()
                    .map_err(|e| field_error(&e, name))?;
            }
        }
    }
    let config = ProcessingConfig::from_kwargs(&params).map_err(|e| invalid(e.to_string()))?;
    extension_options(&config)?;
    Ok(Request { config, eq })
}

#[cfg(test)]
mod tests {
    use super::super::eq_select::EqChoice;
    use super::*;

    #[test]
    fn typed_and_json_requests_reach_the_pipeline_as_the_same_config() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("own.csv"), "").unwrap();
        let path = dir.path().to_str().unwrap();
        let json = decode(&json!({
            "dir_path":path, "test_signal":"", "room_target":" target.csv ", "fs":44100,
            "channel_balance":2.5, "decay":0.4, "vbass":true, "vbass_freq":900,
            "vbass_mode":"manual", "room_tuning2_bands":" 100-200 ", "room_range":"modes",
            "headphone_files":["a.wav"], "eq_left_file":" own.csv ", "eq_right_file":false,
        }))
        .unwrap();
        let typed = validate(Request {
            config: ProcessingConfig {
                dir_path: Some(format!("{path} ")),
                test_signal: Some(String::new()),
                room_target: Some(" target.csv ".into()),
                fs: Some(44100),
                channel_balance: Some("2.5".into()),
                decay: Some(DecaySpec::Uniform(0.4)),
                vbass: true,
                vbass_freq: 900,
                vbass_mode: "manual".into(),
                room_tuning2_bands: " 100-200 ".into(),
                room_range: "modes".into(),
                headphone_files: vec!["a.wav".into()],
                ..ProcessingConfig::default()
            },
            eq: EqChoices {
                left: EqChoice::File(" own.csv ".into()),
                right: EqChoice::Off,
                ..EqChoices::default()
            },
        })
        .unwrap();
        assert_eq!(typed, json);
        assert_eq!(typed.config.vbass_freq, 500);
        // A checked request passes unchanged.
        assert_eq!(validate(typed.clone()).unwrap(), typed);
    }

    #[test]
    fn typed_requests_with_numbers_that_are_none_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let config = |change: fn(&mut ProcessingConfig)| {
            let mut config = ProcessingConfig {
                dir_path: Some(dir.path().to_str().unwrap().into()),
                ..Default::default()
            };
            change(&mut config);
            validate(Request {
                config,
                eq: EqChoices::default(),
            })
            .map_err(|error| error.details["field"].clone())
        };
        assert!(config(|_| ()).is_ok());
        for (field, change) in [
            (
                "target_level",
                (|c| c.target_level = Some(f64::NAN)) as fn(&mut ProcessingConfig),
            ),
            ("tilt", |c| c.tilt = f64::NEG_INFINITY),
            ("decay", |c| {
                c.decay = Some(DecaySpec::Uniform(f64::INFINITY))
            }),
            ("room_volume", |c| c.room_volume = Some(f64::NAN)),
            ("room_tuning2_low", |c| c.room_tuning2_low = f64::NAN),
        ] {
            assert_eq!(config(change).unwrap_err(), field);
        }
    }
}
