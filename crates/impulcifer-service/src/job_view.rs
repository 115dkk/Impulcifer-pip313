//! Jobs as a caller in Rust reads them. The journal keeps the JSON payloads the
//! pywebview surface answers with; these types name their parts.

use crate::recording::{
    channel_order::ChannelOrder, checks::Measurement, progress::RecorderProgressEvent,
    request::Mode,
};
use crate::recovery::RecoveryResult;
use impulcifer_jobs::registry::PollResult;
use impulcifer_types::audio::{ShareMode, SharePreference};
use impulcifer_types::error::ServiceError;
use impulcifer_types::job::{JobEventKind, JobKind, JobSnapshot, JobStatus};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

#[derive(Clone, Debug, PartialEq)]
pub struct JobView {
    pub job_id: String,
    pub kind: JobKind,
    pub status: JobStatus,
    pub cancellable: bool,
    /// 0 to 1.
    pub progress: f64,
    /// Sequence number of the newest event.
    pub next_seq: u64,
    /// Set once the job succeeded.
    pub result: Option<JobResult>,
    /// Set once the job failed; a cancelled job has none.
    pub error: Option<ServiceError>,
}

impl From<JobSnapshot> for JobView {
    fn from(job: JobSnapshot) -> Self {
        let kind = job.kind;
        Self {
            job_id: job.job_id,
            kind,
            status: job.status,
            cancellable: job.cancellable,
            progress: job.progress,
            next_seq: job.next_seq,
            result: job.result.map(|value| JobResult::read(kind, value)),
            error: job.error.map(|value| {
                ServiceError::deserialize(&value).unwrap_or_else(|_| ServiceError {
                    details: json!({ "error": value }),
                    ..ServiceError::internal("The job failed.")
                })
            }),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum JobResult {
    Recording(Box<RecordingResult>),
    Brir(Box<BrirResult>),
    OutputRecovery(RecoveryResult),
    Update(UpdateResult),
    /// A payload that has none of the shapes above. The jobs `Operations`
    /// starts never end in it.
    Other(Value),
}

impl JobResult {
    fn read(kind: JobKind, value: Value) -> Self {
        fn typed<T: DeserializeOwned>(value: &Value) -> Option<T> {
            T::deserialize(value).ok()
        }
        match kind {
            JobKind::Recording => typed(&value).map(|r| Self::Recording(Box::new(r))),
            JobKind::Brir => typed(&value).map(|r| Self::Brir(Box::new(r))),
            JobKind::OutputRecovery => typed(&value).map(Self::OutputRecovery),
            JobKind::Update => typed(&value).map(Self::Update),
        }
        .unwrap_or(Self::Other(value))
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RecordingResult {
    pub mode: Mode,
    pub record_path: String,
    /// The folder as requested; `record_path` may be in a subfolder of it.
    pub record_dir: String,
    pub summary: Option<RecordingSummary>,
    /// Name of the generated sweep, none when a file was played.
    pub sweep: Option<String>,
    pub sidecar_path: Option<String>,
    pub share: ShareUsed,
    pub channel_order: Option<ChannelOrder>,
    #[serde(default)]
    pub measurements: Vec<Measurement>,
    #[serde(default)]
    pub checks: Vec<CheckResult>,
    /// Set when the output played fewer channels than the sweep has.
    pub output_channels: Option<OutputChannels>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RecordingSummary {
    pub sample_rate: u32,
    pub channels: usize,
    pub duration: f64,
    pub peak_db: f64,
    pub active_channels: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct ShareUsed {
    pub requested: SharePreference,
    pub output: ShareMode,
    pub input: ShareMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CheckResult {
    /// Catalogue key of the message.
    pub key: String,
    /// Empty when the check is about the whole recording.
    pub speaker: String,
    pub severity: Severity,
    /// Free-form: the placeholders of the message.
    pub values: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct OutputChannels {
    pub available: u16,
    pub required: u16,
    pub missing: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BrirResult {
    pub output_path: String,
    pub alignment: Alignment,
    pub low_end: Option<LowEnd>,
    /// Set when several headphone recordings were averaged.
    pub headphones: Option<HeadphoneAverage>,
}

/// Interaural time differences (ADR 0014), rounded for display.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Alignment {
    pub mode: String,
    pub head_radius_cm: f64,
    pub head_radius_source: String,
    pub yaw_deg: Option<f64>,
    pub common_offset_us: Option<i64>,
    pub input_balance_db: Option<f64>,
    pub hf_asymmetry_db: Option<f64>,
    pub headphone_balance_db: Option<f64>,
    pub predicted_balance_db: Option<f64>,
    pub speakers: Vec<SpeakerAlignment>,
    pub pairs: Vec<PairAlignment>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SpeakerAlignment {
    pub speaker: String,
    pub measured_us: Option<i64>,
    pub model_us: i64,
    pub target_us: Option<i64>,
    pub after_us: Option<i64>,
    pub applied_us: Option<i64>,
    pub lf_ild_db: Option<f64>,
    pub hf_ild_db: Option<f64>,
    pub skipped: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PairAlignment {
    pub left: String,
    pub right: String,
    pub sum_us: i64,
    pub yaw_deg: Option<f64>,
}

/// What the head crop costs at low frequencies.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LowEnd {
    pub mode: String,
    pub requested_head_ms: f64,
    pub effective_head_ms: f64,
    pub threshold_db: f64,
    pub speakers: Vec<LowEndSpeaker>,
    pub worst_db: f64,
    pub exceeded: bool,
    pub suggested_head_ms: Option<f64>,
    pub residual_db: f64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LowEndSpeaker {
    pub speaker: String,
    pub left: LowEndEar,
    pub right: LowEndEar,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct LowEndEar {
    pub db: f64,
    pub hz: f64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct HeadphoneAverage {
    pub files: Vec<String>,
    pub spread: Vec<HeadphoneSpread>,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct HeadphoneSpread {
    pub lo_hz: f64,
    pub hi_hz: f64,
    pub left_db: f64,
    pub right_db: f64,
}

/// Each `_key` is a catalogue key and the `_default` beside it its English text.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct UpdateResult {
    pub status_key: String,
    pub status_default: String,
    pub title_key: String,
    pub title_default: String,
    pub message_key: String,
    pub message_default: String,
    pub progress: f64,
    /// `Operations::apply_pending_update` finishes the installation.
    pub requires_restart: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct JobEventView {
    pub seq: u64,
    pub timestamp_ms: u64,
    pub event: JobEventData,
}

#[derive(Clone, Debug, PartialEq)]
pub enum JobEventData {
    Progress(Progress),
    Log(LogLine),
    Status(JobStatus),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    /// 0 to 1.
    pub fraction: f64,
    /// Catalogue key of the stage a BRIR job entered.
    pub key: Option<String>,
    /// Text of the stage in the language the job started with. An update job
    /// sends a catalogue key or plain English here instead.
    pub message: String,
    /// Set for a recording job.
    pub recording: Option<RecorderProgressEvent>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Progress,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogLine {
    pub level: LogLevel,
    /// Catalogue key of the message.
    pub key: Option<String>,
    /// A BRIR job translates its messages into the language it started with;
    /// the other jobs write English to be translated by `key` and `args`.
    pub message: String,
    /// Free-form: what a recording job gives beside the message, its
    /// placeholders included. Empty for a BRIR job.
    pub args: Map<String, Value>,
}

impl JobEventData {
    fn read(job: JobKind, event: JobEventKind, payload: Value) -> Self {
        if event == JobEventKind::Status {
            return Self::Status(
                serde_json::from_value(payload["status"].clone())
                    .expect("the registry writes every status event"),
            );
        }
        let recording = (event == JobEventKind::Progress && job == JobKind::Recording)
            .then(|| RecorderProgressEvent::deserialize(&payload).ok())
            .flatten();
        let mut args = match payload {
            Value::Object(fields) => fields,
            _ => Map::new(),
        };
        let mut text = |name: &str| match args.remove(name) {
            Some(Value::String(text)) => Some(text),
            _ => None,
        };
        let key = text("key");
        let message = text("message").unwrap_or_default();
        let level = text("level");
        if event == JobEventKind::Progress {
            return Self::Progress(Progress {
                fraction: args.get("progress").and_then(Value::as_f64).unwrap_or(0.0),
                key,
                message,
                recording,
            });
        }
        // Recording jobs spell levels in lower case, BRIR jobs in upper case.
        let level = match level.unwrap_or_default().to_ascii_lowercase().as_str() {
            "progress" => LogLevel::Progress,
            "success" => LogLevel::Success,
            "warning" => LogLevel::Warning,
            "error" => LogLevel::Error,
            _ => LogLevel::Info,
        };
        Self::Log(LogLine {
            level,
            key,
            message,
            args,
        })
    }
}

/// A job and its events after the sequence number asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct JobUpdate {
    pub job: JobView,
    pub events: Vec<JobEventView>,
    /// Ask for the events after this number next time.
    pub next_seq: u64,
    /// How many events in between the journal's limit already dropped.
    pub dropped: u64,
}

impl From<PollResult> for JobUpdate {
    fn from(poll: PollResult) -> Self {
        let kind = poll.job.kind;
        Self {
            job: poll.job.into(),
            events: poll
                .events
                .into_iter()
                .map(|event| JobEventView {
                    seq: event.seq,
                    timestamp_ms: poll.timestamps_ms[&event.seq],
                    event: JobEventData::read(kind, event.kind, event.payload),
                })
                .collect(),
            next_seq: poll.next_seq,
            dropped: poll.dropped,
        }
    }
}
