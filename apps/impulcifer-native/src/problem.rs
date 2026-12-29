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

/// What a page holds of a failure: it is put into words when it is drawn, so it
/// follows the language.
#[derive(Clone, Debug)]
pub enum Trouble {
    Service(ServiceError),
    /// The label of a field whose text is no number.
    NotANumber(&'static str),
    /// A key that says it all.
    Said(&'static str),
}

impl From<ServiceError> for Trouble {
    fn from(error: ServiceError) -> Self {
        Self::Service(error)
    }
}

impl Trouble {
    pub fn problem(&self, cx: &App) -> Problem {
        let sentence = match self {
            Self::Service(error) => return problem(error, cx),
            Self::NotANumber(field) => {
                tf(cx, "error_number_field", &[("field", &label(cx, field))])
            }
            Self::Said(key) => t(cx, key),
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
        Some(Value::Number(number)) => format!("{:.2}", number.as_f64().unwrap_or_default()),
        _ => String::new(),
    };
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
                ("recording", &text("recording_seconds")),
                ("sweep", &text("sweep_seconds")),
                ("needed", &text("needed_seconds")),
            ],
        ),
        _ => return None,
    })
}
