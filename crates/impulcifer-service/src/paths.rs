//! Pure preview naming and sweep validation; never reads or generates audio.
//! The preview reads the folder only to say where the run's recording lands
//! (recording::session) and changes nothing.
use crate::args::{Args, invalid};
use crate::recording::{
    naming,
    request::{Mode, RecordingSource, checked_sweep, decode_sweep, optional_string},
    session::Sessions,
    sweep::SweepSpec,
};
use impulcifer_types::error::ServiceError;
use serde_json::{Value, json};
use std::path::Path;

/// `resolve_recording_paths` of the JSON surface, in the 2.x order of errors.
pub fn resolve(args: &Args, sessions: &Sessions) -> Result<Value, ServiceError> {
    args.count(1, 5)?;
    let dir = optional_string(args.get(0)).ok_or_else(|| invalid("record_dir is required."))?;
    let mode = args.string(2, "mode", Some("speakers"))?;
    let append = match args.get(4) {
        Value::Null => false,
        value => value
            .as_bool()
            .ok_or_else(|| invalid("append must be a boolean."))?,
    };
    // Python deliberately bypasses sweep/play validation for headphones.
    let path = if mode == "headphones" {
        return Ok(json!({"record_path": place_headphones(&dir, append, sessions)}));
    } else if let Some(spec) = decode_sweep(args.get(3), Mode::Speakers)? {
        sweep_path(&dir, &spec)?
    } else {
        file_path(&dir, &optional_string(args.get(1)).unwrap_or_default())?
    };
    Ok(json!({"record_path": place(Mode::Speakers, &dir, &path, append, sessions)}))
}

/// The same answer for a caller in Rust.
pub fn recording_path(
    dir: &str,
    mode: Mode,
    source: RecordingSource,
    append: bool,
    sessions: &Sessions,
) -> Result<String, ServiceError> {
    let dir = dir.trim();
    if dir.is_empty() {
        return Err(invalid("record_dir is required."));
    }
    let path = match (mode, source) {
        (Mode::Headphones, _) => return Ok(place_headphones(dir, append, sessions)),
        (Mode::Speakers, RecordingSource::Sweep(spec)) => {
            sweep_path(dir, &checked_sweep(spec, mode)?)?
        }
        (Mode::Speakers, RecordingSource::File(play)) => file_path(dir, play.trim())?,
    };
    Ok(place(mode, dir, &path, append, sessions))
}

fn sweep_path(dir: &str, spec: &SweepSpec) -> Result<String, ServiceError> {
    naming::resolve_record_path_for_speakers(dir, &spec.speakers).map_err(invalid)
}

fn file_path(dir: &str, play: &str) -> Result<String, ServiceError> {
    if play.is_empty() {
        return Err(invalid("play_path is required for speaker recordings."));
    }
    Ok(naming::resolve_record_path(dir, play))
}

fn place_headphones(dir: &str, append: bool, sessions: &Sessions) -> String {
    let path = naming::resolve_headphones_record_path(dir);
    place(Mode::Headphones, dir, &path, append, sessions)
}

fn place(mode: Mode, dir: &str, path: &str, append: bool, sessions: &Sessions) -> String {
    let name = Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    sessions.place(mode, append, dir, &name).record_path
}

pub fn text(args: &Args, index: usize, name: &str) -> Result<Option<String>, ServiceError> {
    Ok(args
        .optional_string(index, name)?
        .map(|text| text.trim().to_owned())
        .filter(|s| !s.is_empty()))
}
