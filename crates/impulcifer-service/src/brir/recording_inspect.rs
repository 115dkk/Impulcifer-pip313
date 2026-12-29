//! Read-only sweep locations for one two-ear BRIR recording.

use super::{
    BrirError,
    discovery::{EqDiscovery, MeasurementDir, RoomDiscovery, discover},
    estimator::{self, open_with_events},
    recording_file::{read_recording, read_sweep_reference},
};
use crate::args::invalid;
use impulcifer_dsp::sweep_import::{
    NO_SWEEP_FOUND, NOT_LOGARITHMIC_SWEEP, ReferenceSweep, locate_sweeps, trim_reference,
};
use impulcifer_types::config::ProcessingConfig;
use impulcifer_types::error::ServiceError;
use serde::Serialize;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

fn text(object: &Map<String, Value>, field: &str) -> Result<Option<String>, ServiceError> {
    match object.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(invalid(format!("{field} must be a string."))),
    }
}

fn empty_dir(path: PathBuf) -> MeasurementDir {
    MeasurementDir {
        dir: path,
        recordings: Vec::new(),
        headphones: None,
        room: RoomDiscovery {
            recordings: Vec::new(),
            generic: None,
            target: None,
            calibration: None,
        },
        eq: EqDiscovery {
            common: None,
            left: None,
            right: None,
            deprecated_wav: false,
        },
        test_signal: None,
    }
}

fn measurement_dir(path: Option<&str>) -> Result<MeasurementDir, BrirError> {
    let path = PathBuf::from(path.unwrap_or_default());
    if path.is_dir() {
        discover(&path, &ProcessingConfig::default())
    } else {
        Ok(empty_dir(path))
    }
}

fn test_signal_reference(
    dir: &MeasurementDir,
    test_signal: Option<&str>,
    data: &Path,
    recording_fs: u32,
) -> Result<(ReferenceSweep, PathBuf), BrirError> {
    let estimator = open_with_events(dir, test_signal, data, true, None, true, None)?;
    let source = match test_signal {
        Some("auto") | None => dir
            .test_signal
            .clone()
            .unwrap_or_else(|| data.join(estimator::DEFAULT_SIGNAL)),
        Some(signal) => PathBuf::from(signal),
    };
    if estimator.fs != recording_fs {
        return Err(BrirError::RecordingSweepRate {
            path: source,
            sweep_fs: estimator.fs,
            recording_fs,
        });
    }
    let reference = trim_reference(&estimator.test_signal, estimator.fs).map_err(|_| {
        BrirError::RecordingSweepFile {
            path: source.clone(),
        }
    })?;
    Ok((reference, source))
}

fn hundredths(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// One recording of every speaker, and the sweep to look for in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordingInspection {
    pub recording_file: String,
    /// The sweep it was made with; without one the job's test signal is used.
    pub recording_sweep: Option<String>,
    pub test_signal: Option<String>,
    pub dir_path: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SweepReference {
    File,
    TestSignal,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SweepLocations {
    pub found: usize,
    pub starts_seconds: Vec<f64>,
    pub sweep_seconds: f64,
    pub fs: u32,
    pub reference: SweepReference,
}

pub(crate) fn decode(request: &Value) -> Result<RecordingInspection, ServiceError> {
    let object = request
        .as_object()
        .ok_or_else(|| invalid("request must be an object."))?;
    let recording_file = text(object, "recording_file")?.unwrap_or_default();
    required_file(&recording_file)?;
    Ok(RecordingInspection {
        recording_file,
        recording_sweep: text(object, "recording_sweep")?,
        test_signal: text(object, "test_signal")?,
        dir_path: text(object, "dir_path")?,
    })
}

fn required_file(path: &str) -> Result<&str, ServiceError> {
    set(path).ok_or_else(|| invalid("recording_file is required."))
}

fn set(text: &str) -> Option<&str> {
    Some(text.trim()).filter(|text| !text.is_empty())
}

pub(crate) fn inspect(
    request: &RecordingInspection,
    data: &Path,
) -> Result<SweepLocations, ServiceError> {
    let recording_path = PathBuf::from(required_file(&request.recording_file)?);
    let recording_sweep = request.recording_sweep.as_deref().and_then(set);
    let test_signal = request.test_signal.as_deref().and_then(set);
    let dir_path = request.dir_path.as_deref().and_then(set);
    let recording = read_recording(&recording_path)?;
    if recording.tracks.len() < 2 {
        return Err(BrirError::Unsupported(
            "brir_recording_file must have at least two tracks".into(),
        )
        .into());
    }

    let (reference, reference_kind, reference_path) = if let Some(sweep) = recording_sweep {
        let path = PathBuf::from(sweep);
        let reference = read_sweep_reference(&path, recording.sample_rate)?;
        (reference, SweepReference::File, path)
    } else {
        let dir = measurement_dir(dir_path)?;
        let (reference, path) =
            test_signal_reference(&dir, test_signal, data, recording.sample_rate)?;
        (reference, SweepReference::TestSignal, path)
    };
    let located = |starts_seconds: Vec<f64>| SweepLocations {
        found: starts_seconds.len(),
        starts_seconds,
        sweep_seconds: hundredths(reference.samples.len() as f64 / f64::from(reference.fs)),
        fs: recording.sample_rate,
        reference: reference_kind,
    };

    let locations = match locate_sweeps(&recording.tracks[0], &recording.tracks[1], &reference) {
        Ok(locations) => locations,
        Err(impulcifer_dsp::DspError::InvalidArgument(message)) if message == NO_SWEEP_FOUND => {
            return Ok(located(Vec::new()));
        }
        Err(impulcifer_dsp::DspError::InvalidArgument(message))
            if message == NOT_LOGARITHMIC_SWEEP =>
        {
            return Err(BrirError::RecordingSweepFile {
                path: reference_path,
            }
            .into());
        }
        Err(error) => return Err(BrirError::Unsupported(error.to_string()).into()),
    };
    let starts_seconds = locations
        .picks
        .iter()
        .map(|pick| hundredths(*pick as f64 / f64::from(recording.sample_rate)))
        .collect();
    Ok(located(starts_seconds))
}
