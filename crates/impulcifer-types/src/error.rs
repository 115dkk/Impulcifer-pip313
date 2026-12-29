//! The one error of the service: typed callers get it as it is, and the JSON
//! envelope of the pywebview surface is made from it here and nowhere else.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::ipc::ErrorCode;

/// Codes of the output recovery (`core/brir_recovery.py`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RecoveryErrorCode {
    InvalidDirectory,
    NoRecoverySource,
    AmbiguousSource,
    InvalidWav,
    InvalidChannelMap,
    InvalidChannelCount,
    NonSilentLfe,
    SampleRateMismatch,
    SampleCountMismatch,
    SourceMismatch,
    AllChannelsSilent,
    OutputConflict,
    OutputWriteFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ServiceErrorCode {
    Service(ErrorCode),
    Recovery(RecoveryErrorCode),
}
impl From<ErrorCode> for ServiceErrorCode {
    fn from(code: ErrorCode) -> Self {
        Self::Service(code)
    }
}
impl From<RecoveryErrorCode> for ServiceErrorCode {
    fn from(code: RecoveryErrorCode) -> Self {
        Self::Recovery(code)
    }
}
impl PartialEq<ErrorCode> for ServiceErrorCode {
    fn eq(&self, other: &ErrorCode) -> bool {
        *self == Self::Service(*other)
    }
}

/// What a `CONFIRMATION_REQUIRED` error asks about. The same request with
/// `confirm_warnings` set goes ahead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirmation {
    /// The output plays fewer channels than the sweep uses. `first` and `last`
    /// count device channels from 1; `missing` names the lost speakers.
    OutputChannelsShort {
        device: String,
        available: u16,
        required: u16,
        first: usize,
        last: usize,
        missing: Vec<String>,
        layout: String,
    },
    /// A mono playback file compensates both earcups alike.
    HeadphonesMono,
    /// The forced channel count is not two per swept speaker.
    ChannelCountMismatch {
        expected_speakers: Vec<String>,
        selected_channels: u16,
    },
}
impl Confirmation {
    fn details(&self) -> Value {
        match self {
            Self::OutputChannelsShort {
                device,
                available,
                required,
                first,
                last,
                missing,
                layout,
            } => json!({
                "warning":"output_channels_short",
                "device":device,
                "available":available,
                "required":required,
                "first":first,
                "last":last,
                "missing":missing.join(", "),
                "layout":layout,
            }),
            Self::HeadphonesMono => json!({"warning":"headphones_mono"}),
            Self::ChannelCountMismatch {
                expected_speakers,
                selected_channels,
            } => json!({
                "has_mismatch":true,
                "expected_channels":expected_speakers.len() * 2,
                "expected_speakers":expected_speakers,
                "selected_channels":selected_channels,
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct ServiceError {
    pub code: ServiceErrorCode,
    /// English, and the key the screens translate by.
    pub message: String,
    /// Free-form: the fields depend on the code and the message.
    pub details: Value,
    pub retryable: bool,
    /// Set exactly when `code` is `CONFIRMATION_REQUIRED`. It is not on the
    /// wire, where `details` carries the same values.
    #[serde(skip)]
    pub confirmation: Option<Box<Confirmation>>,
}

impl ServiceError {
    pub fn new(
        code: impl Into<ServiceErrorCode>,
        message: impl Into<String>,
        details: Value,
        retryable: bool,
    ) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            details,
            retryable,
            confirmation: None,
        }
    }
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidRequest, message, json!({}), false)
    }
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InternalError, message, json!({}), false)
    }
    pub fn confirm(message: impl Into<String>, confirmation: Confirmation) -> Self {
        let mut error = Self::new(
            ErrorCode::ConfirmationRequired,
            message,
            confirmation.details(),
            false,
        );
        error.confirmation = Some(Box::new(confirmation));
        error
    }

    /// `{"code", "message", "details", "retryable"}`, as job snapshots carry it.
    pub fn payload(&self) -> Value {
        json!({
            "code": self.code,
            "message": self.message,
            "details": self.details,
            "retryable": self.retryable,
        })
    }
    /// `{"ok": false, "error": {"code", "message", "details", "retryable"}}`
    pub fn envelope(&self) -> Value {
        json!({ "ok": false, "error": self.payload() })
    }
}
