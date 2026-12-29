//! What went wrong, as the person reads it. The service words its errors in
//! English and its fixed messages are the keys to translate them by, as the
//! Tauri page does (`errorSentence` in ui/core.js).

use gpui_kit::{App, SharedString};
use serde_json::Value;

use crate::desk::{ErrorCode, ServiceError, ServiceErrorCode};
use crate::strings::{label, t, tf};

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub sentence: SharedString,
    /// The service's own words where the sentence only says what kind of thing
    /// failed.
    pub detail: Option<SharedString>,
}

/// A sentence of the catalogue with its values. It is put into words when it is
/// drawn, so it follows the language.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentence {
    key: &'static str,
    values: Vec<(&'static str, String)>,
}

impl Sentence {
    pub fn plain(key: &'static str) -> Self {
        Self::new(key, &[])
    }

    pub fn new(key: &'static str, values: &[(&'static str, String)]) -> Self {
        Self {
            key,
            values: values.to_vec(),
        }
    }

    pub fn text(&self, cx: &App) -> SharedString {
        let values = self.values.iter();
        let values: Vec<(&str, &str)> = values.map(|(name, text)| (*name, text.as_str())).collect();
        tf(cx, self.key, &values)
    }
}

/// What a page holds of a failure, for the same reason not yet in words.
#[derive(Clone, Debug)]
pub enum Trouble {
    Service(ServiceError),
    /// The label of a field whose text is no number.
    NotANumber(&'static str),
    Said(Sentence),
    /// A sentence, and the service's own words for the reason.
    Because(Sentence, String),
}

impl From<Sentence> for Trouble {
    fn from(sentence: Sentence) -> Self {
        Self::Said(sentence)
    }
}

impl From<ServiceError> for Trouble {
    fn from(error: ServiceError) -> Self {
        Self::Service(error)
    }
}

impl Trouble {
    /// A key that says it all.
    pub fn said(key: &'static str) -> Self {
        Self::Said(Sentence::plain(key))
    }

    pub fn problem(&self, cx: &App) -> Problem {
        let sentence = match self {
            Self::Service(error) => return problem(error, cx),
            Self::NotANumber(field) => {
                tf(cx, "error_number_field", &[("field", &label(cx, field))])
            }
            Self::Said(sentence) => sentence.text(cx),
            Self::Because(sentence, reason) => {
                return Problem {
                    sentence: sentence.text(cx),
                    detail: Some(reason.clone().into()),
                };
            }
        };
        Problem {
            sentence,
            detail: None,
        }
    }
}

pub fn problem(error: &ServiceError, cx: &App) -> Problem {
    if let Some(sentence) = sentence(error, cx) {
        return Problem {
            sentence,
            detail: None,
        };
    }
    let key = match error.code {
        ServiceErrorCode::Service(code) => match code {
            ErrorCode::FileNotFound => "error_file_not_found",
            ErrorCode::DeviceError => "error_device",
            ErrorCode::UpdateCheckFailed => "error_update_check",
            ErrorCode::UpdateFailed => "update_error_apply",
            ErrorCode::InvalidRequest => "error_request_refused",
            _ => "error_unexpected",
        },
        ServiceErrorCode::Recovery(_) => "recovery_inventory_error",
    };
    Problem {
        sentence: t(cx, key),
        detail: Some(detail(error)),
    }
}

/// One line of all that is known.
pub fn line(error: &ServiceError, cx: &App) -> SharedString {
    let problem = problem(error, cx);
    match problem.detail {
        Some(detail) => format!("{} {detail}", problem.sentence).into(),
        None => problem.sentence,
    }
}

fn detail(error: &ServiceError) -> SharedString {
    match error.details.get("path").and_then(Value::as_str) {
        Some(path) if !error.message.contains(path) => format!("{} {path}", error.message).into(),
        _ => error.message.clone().into(),
    }
}

fn sentence(error: &ServiceError, cx: &App) -> Option<SharedString> {
    let text = |name: &str| match error.details.get(name) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    };
    let decimals = |value: &Value| format!("{:.2}", value.as_f64().unwrap_or_default());
    let seconds = |name: &str| error.details.get(name).map(decimals).unwrap_or_default();
    match text("kind").as_str() {
        "share_mode_unavailable" => return Some(t(cx, "error_share_mode_unavailable")),
        "share_mode_refused" => {
            let mode = match text("share_mode").as_str() {
                "exclusive" => "option_share_exclusive",
                _ => "option_share_shared",
            };
            let reason = match text("reason") {
                reason if reason.is_empty() => error.message.clone(),
                reason => reason,
            };
            let values = [("mode", &*t(cx, mode)), ("reason", &reason)];
            return Some(tf(cx, "error_share_mode_refused", &values));
        }
        _ => {}
    }
    let path = || match text("path") {
        path if path.is_empty() => text("directory"),
        path => path,
    };
    Some(match error.message.as_str() {
        "Measurement directory does not exist." => {
            tf(cx, "error_measurement_dir_missing", &[("path", &path())])
        }
        "No HRIR recordings found in the directory." => t(cx, "error_no_hrir_recordings"),
        "Folder does not exist."
        | "Recovery directory does not exist."
        | "The selected recovery directory does not exist." => {
            tf(cx, "error_folder_missing", &[("path", &path())])
        }
        "Custom EQ file does not exist." => tf(cx, "error_eq_file_missing", &[("path", &path())]),
        "Playback file does not exist." => {
            tf(cx, "message_play_file_not_exist", &[("file", &path())])
        }
        "Another job is already running." => t(cx, "error_job_busy"),
        "record_dir is required." => t(cx, "message_record_folder_required"),
        "The test signal does not match the headphone recording." => tf(
            cx,
            "error_headphone_test_signal",
            &[
                ("recording", &seconds("recording_seconds")),
                ("sweep", &seconds("sweep_seconds")),
                ("needed", &seconds("needed_seconds")),
            ],
        ),
        "The recording does not hold the listed number of sweeps." => {
            if text("found") == "0" {
                return Some(t(cx, "error_brir_recording_none"));
            }
            let starts = error
                .details
                .get("starts_seconds")
                .and_then(Value::as_array);
            let starts: Vec<_> = starts.into_iter().flatten().map(decimals).collect();
            let values = [
                ("found", &*text("found")),
                ("listed", &text("listed")),
                ("starts", &starts.join(", ")),
            ];
            tf(cx, "error_brir_recording_count", &values)
        }
        "The test signal does not match the recording file." => tf(
            cx,
            "error_brir_recording_test_signal",
            &[("read", &text("read")), ("listed", &text("listed"))],
        ),
        "The sweep file is not a logarithmic sweep." => t(cx, "error_brir_recording_sweep_file"),
        "The sweep file and the recording have different sampling rates." => tf(
            cx,
            "error_brir_recording_sweep_rate",
            &[
                ("sweep", &text("sweep_fs")),
                ("recording", &text("recording_fs")),
            ],
        ),
        _ => return None,
    })
}
