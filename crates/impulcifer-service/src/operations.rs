//! What the app can do, in Rust types (ADR 0024). A native screen calls this
//! directly; the pywebview surface ([`ImpulciferService::call`]) decodes JSON
//! and ends in the same functions. Every rule a request has to pass is applied
//! here, whoever calls.
//!
//! Methods marked *May take long* touch devices, the network or folders that can
//! be on a network drive: call them off the screen's thread. They hold no lock
//! that the unmarked ones need. A panic of an audio backend or a host adapter
//! passes through; only the JSON surface catches it.
//!
//! Checking a request can take longer than a person wants to wait, so every
//! `start_*` has a token that withdraws it: no job begins once it is cancelled.
//! A job that has begun is stopped with [`Operations::cancel_job`].
//!
//! [`ImpulciferService::call`]: crate::ImpulciferService::call

use crate::brir::{self, Catalog, sweep_grid};
use crate::recording::{self, request::ValidatedRecording};
use crate::settings;
use crate::update::{self, install_kind::InstallKind};
use crate::{HostAdapter, args::invalid, path_text, paths, platform, recovery};
use impulcifer_jobs::registry::{JobContext, JobFailure, JobRegistry};
use impulcifer_types::audio::{AudioBackend, CancelToken, ShareMode, SharePreference};
use impulcifer_types::config::ProcessingConfig;
use impulcifer_types::constants::{
    SWEEP_TRACK_LAYOUTS, hdmi_track_order, sweep_layout_speakers, sweep_track_order,
};
use impulcifer_types::guided::{GUIDED_SETUPS, GuidedTake, guided_plan};
use impulcifer_types::ipc::ErrorCode;
use impulcifer_types::job::{JobKind, JobSnapshot};
use impulcifer_types::layouts::{IMMERSIVE_LAYOUTS, ImmersiveLayout};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

pub use crate::brir::eq_select::{
    EqApoSummary, EqChannels, EqChoice, EqChoices, EqCurves, EqEars, EqFeed, EqFormat,
    EqInspection, EqSlot, EqSlotReport, EqSource,
};
pub use crate::brir::measurement_file::{MeasuredResponse, MeasuredSpeaker, MeasurementFile};
pub use crate::brir::recording_inspect::{RecordingInspection, SweepLocations, SweepReference};
pub use crate::brir::sweep_grid::{SweepDetection, SweepMismatch, TestSignalVerdict};
pub use crate::brir::validation::Request as BrirRequest;
pub use crate::job_view::*;
pub use crate::recording::channel_order::ChannelOrder;
pub use crate::recording::checks::{DirectSound, Measurement, ReferenceMeasurement};
pub use crate::recording::devices::{AudioDevice, AudioDevices};
pub use crate::recording::progress::RecorderProgressEvent;
pub use crate::recording::request::{Mode, RecordingOptions, RecordingSource};
pub use crate::recording::sweep::SweepSpec;
pub use crate::recovery::{PlannedFile, RecoveryOptions, RecoveryPlan, RecoveryResult};
pub use crate::settings::{Frontend, Preferences, Skin, Theme};
pub use crate::update::{Request as UpdateRequest, check::UpdateInfo};
pub use impulcifer_io::external::{
    ExternalFormat, Skip,
    assign::{Assignment, EarSide, Purpose},
};
pub use impulcifer_jobs::signal::JobSubscription;
pub use impulcifer_types::error::{
    Confirmation, RecoveryErrorCode, ServiceError, ServiceErrorCode,
};

pub struct Operations {
    pub(crate) host: Arc<dyn HostAdapter>,
    pub(crate) update_options: update::UpdateOptions,
    updates: Arc<update::UpdateState>,
    settings: Mutex<settings::Settings>,
    backend: Arc<dyn AudioBackend>,
    pub(crate) jobs: JobRegistry,
    pub(crate) data_dir: PathBuf,
    /// Which folder this run records into, per requested folder.
    recording_sessions: Mutex<recording::session::Sessions>,
}

/// What this build and machine offer; it does not change while the app runs.
#[derive(Clone, Debug)]
pub struct Bootstrap {
    pub version: &'static str,
    /// `windows`, `darwin`, `linux` or `android`.
    pub platform: &'static str,
    pub install_kind: InstallKind,
    pub brir_defaults: ProcessingConfig,
    pub sweep_defaults: SweepSpec,
    pub sweep_layouts: Vec<SweepLayout>,
    pub guided: Vec<GuidedSetupPlans>,
    pub immersive_layouts: &'static [ImmersiveLayout],
    pub capabilities: Capabilities,
}

/// A track layout the recorder can play a sweep in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SweepLayout {
    pub id: &'static str,
    /// The speakers a full recording of it sweeps, in order; none where the
    /// person names them.
    pub speakers: Option<Vec<&'static str>>,
    pub track_order: Option<Vec<&'static str>>,
    /// The order on a macOS HDMI output, for the layouts that define one.
    pub hdmi_order: Option<Vec<&'static str>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GuidedSetupPlans {
    pub id: &'static str,
    /// Azimuths of the loudspeakers the person has.
    pub outputs: &'static [f64],
    /// Per target layout, the takes to record.
    pub plans: Vec<(&'static str, Vec<GuidedTake>)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub recording: bool,
    pub brir: bool,
    pub output_recovery: bool,
    pub recording_cancel: bool,
    pub brir_cancel: bool,
    pub output_recovery_cancel: bool,
    /// The device access choices this backend can keep to.
    pub share_modes: Vec<SharePreference>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SystemInfo {
    pub version: &'static str,
    pub install_kind: InstallKind,
    pub os: String,
    pub cpu_count: Option<usize>,
    /// Free-form name and value pairs; the shell adds its own.
    pub runtime: Map<String, Value>,
    pub data_dir: String,
    pub settings_path: String,
    /// `stable` or `prerelease`.
    pub update_channel: &'static str,
    pub device: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DetectedSweep {
    /// The folder has a `test.wav`, which a job reads before any detection.
    pub sidecar: bool,
    pub detection: Option<SweepDetection>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectLink {
    OriginalRepo,
    ForkRepo,
    ReportBug,
    License,
    Changelog,
    /// Where every release can be downloaded.
    Releases,
}

impl ProjectLink {
    pub fn url(self) -> &'static str {
        match self {
            Self::OriginalRepo => "https://github.com/jaakkopasanen/Impulcifer",
            Self::ForkRepo => "https://github.com/115dkk/Impulcifer-pip313",
            Self::ReportBug => "https://github.com/115dkk/Impulcifer-pip313/issues/new",
            Self::License => "https://github.com/115dkk/Impulcifer-pip313/blob/master/LICENSE",
            Self::Changelog => {
                "https://github.com/115dkk/Impulcifer-pip313/blob/master/CHANGELOG.md"
            }
            Self::Releases => "https://github.com/115dkk/Impulcifer-pip313/releases",
        }
    }
}

/// Which recordings to hold a test signal against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestSignalCheck {
    pub test_signal: String,
    /// Whether the job reads the folder's speaker recordings (not when the
    /// BRIR measurement comes from a REW or Dirac Live file).
    pub speakers: bool,
    /// The headphone compensation request, empty for the folder's own
    /// recording; None when the job reads no headphone recording.
    pub headphone_file: Option<String>,
    pub headphone_files: Option<Vec<String>>,
}

/// The trimmed path of the test signal file.
pub(crate) fn test_signal_path(text: &str) -> Result<&str, ServiceError> {
    Some(text.trim())
        .filter(|text| !text.is_empty())
        .ok_or_else(|| invalid("test_signal is required."))
}

impl Operations {
    pub(crate) fn new(
        host: Arc<dyn HostAdapter>,
        settings_path: PathBuf,
        backend: Arc<dyn AudioBackend>,
        jobs: JobRegistry,
        data_dir: PathBuf,
    ) -> Self {
        Self {
            host,
            update_options: update::UpdateOptions::default(),
            updates: Arc::default(),
            settings: Mutex::new(settings::Settings::new(settings_path)),
            backend,
            jobs,
            data_dir,
            recording_sessions: Mutex::default(),
        }
    }

    pub(crate) fn settings(&self) -> MutexGuard<'_, settings::Settings> {
        self.settings
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn recording_sessions(&self) -> MutexGuard<'_, recording::session::Sessions> {
        self.recording_sessions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // ---- What the app offers, and its preferences

    pub fn bootstrap(&self) -> Bootstrap {
        let selectable = self.backend.selectable_share_modes();
        let mut share_modes = vec![SharePreference::Auto];
        if selectable.contains(&ShareMode::Exclusive) {
            share_modes.push(SharePreference::Exclusive);
        }
        if selectable.contains(&ShareMode::SharedAutoConvert) {
            share_modes.push(SharePreference::Shared);
        }
        let recording = self.backend.can_record();
        Bootstrap {
            version: env!("CARGO_PKG_VERSION"),
            platform: platform(),
            install_kind: self.update_options.install_kind,
            brir_defaults: ProcessingConfig::default(),
            sweep_defaults: SweepSpec::default(),
            sweep_layouts: SWEEP_TRACK_LAYOUTS
                .iter()
                .map(|id| SweepLayout {
                    id,
                    speakers: sweep_layout_speakers(id),
                    track_order: sweep_track_order(id),
                    hdmi_order: hdmi_track_order(id),
                })
                .collect(),
            guided: GUIDED_SETUPS
                .iter()
                .map(|setup| GuidedSetupPlans {
                    id: setup.id,
                    outputs: setup.outputs,
                    plans: setup
                        .targets
                        .iter()
                        .map(|target| {
                            let plan = guided_plan(setup.id, target).expect("guided target");
                            (*target, plan)
                        })
                        .collect(),
                })
                .collect(),
            immersive_layouts: &IMMERSIVE_LAYOUTS,
            capabilities: Capabilities {
                recording,
                brir: true,
                output_recovery: true,
                recording_cancel: recording,
                brir_cancel: true,
                output_recovery_cancel: false,
                share_modes,
            },
        }
    }

    pub fn preferences(&self) -> Preferences {
        self.settings().preferences()
    }

    /// The merged strings of the chosen language.
    pub fn catalogue(&self) -> Catalog {
        let language = self.preferences().language;
        settings::catalog(&language)
    }

    /// `code` is one of [`settings::LANGUAGES`]. Ends the first-run choice.
    pub fn set_language(&self, code: &str) -> Result<(), ServiceError> {
        if !settings::LANGUAGES.iter().any(|(known, _)| *known == code) {
            return Err(unsupported("language", code, "Unsupported language code."));
        }
        self.settings().set("language", code);
        Ok(())
    }

    /// Also colours the title bar.
    pub fn set_theme(&self, theme: Theme) {
        self.settings().set("theme", theme.as_str());
        self.host.apply_title_theme(theme.as_str());
    }

    pub fn set_skin(&self, skin: Skin) {
        self.settings().set("skin", skin.as_str());
    }

    /// Takes effect at the next start.
    pub fn set_frontend(&self, frontend: Frontend) {
        self.settings().set("frontend", frontend.as_str());
    }

    pub fn system_info(&self) -> SystemInfo {
        let mut runtime = Map::from_iter([
            ("language".into(), json!("Rust")),
            ("toolchain".into(), json!(env!("IMPULCIFER_RUSTC_VERSION"))),
            ("audio_backend".into(), json!(self.backend.name())),
        ]);
        runtime.extend(self.host.shell_info());
        let settings_path = path_text(self.settings().path());
        let platform_info = self.host.platform_info();
        let platform_text = |key: &str| {
            platform_info
                .get(key)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let version = env!("CARGO_PKG_VERSION");
        SystemInfo {
            version,
            install_kind: self.update_options.install_kind,
            os: platform_text("os").unwrap_or_else(crate::os_description),
            cpu_count: std::thread::available_parallelism().map(usize::from).ok(),
            runtime,
            data_dir: path_text(&self.data_dir),
            settings_path,
            update_channel: if update::check::is_prerelease(version) {
                "prerelease"
            } else {
                "stable"
            },
            device: platform_text("device"),
        }
    }

    // ---- Jobs

    pub fn active_job(&self) -> Option<JobView> {
        self.jobs.active().map(Into::into)
    }

    pub fn job(&self, job_id: &str) -> Result<JobView, ServiceError> {
        // Past every sequence number: the snapshot alone.
        Ok(self.poll(job_id, u64::MAX)?.job.into())
    }

    /// The job and its events after `after_seq` (0 for all that are kept).
    pub fn job_update(&self, job_id: &str, after_seq: u64) -> Result<JobUpdate, ServiceError> {
        self.poll(job_id, after_seq).map(Into::into)
    }

    /// Asks the job to stop; it ends as cancelled once its thread has stopped.
    pub fn cancel_job(&self, job_id: &str) -> Result<JobView, ServiceError> {
        self.cancel(job_id).map(Into::into)
    }

    /// Learn that some job changed, then read it with [`Self::job_update`].
    pub fn subscribe_jobs(&self) -> JobSubscription {
        self.jobs.subscribe()
    }

    pub(crate) fn poll(
        &self,
        job_id: &str,
        after_seq: u64,
    ) -> Result<impulcifer_jobs::registry::PollResult, ServiceError> {
        self.jobs
            .poll(job_id, after_seq)
            .map_err(|code| self.job_error(code, job_id))
    }

    pub(crate) fn cancel(&self, job_id: &str) -> Result<JobSnapshot, ServiceError> {
        self.jobs
            .cancel(job_id)
            .map_err(|code| self.job_error(code, job_id))
    }

    fn job_error(&self, code: ErrorCode, id: &str) -> ServiceError {
        let message = if code == ErrorCode::JobNotCancellable {
            let kind = self
                .jobs
                .poll(id, u64::MAX)
                .ok()
                .map(|poll| json!(poll.job.kind));
            format!(
                "{} jobs cannot be cancelled safely.",
                kind.as_ref().and_then(Value::as_str).unwrap_or("recording")
            )
        } else {
            "Job not found.".into()
        };
        ServiceError::new(code, message, json!({"job_id":id}), false)
    }

    /// One job runs at a time.
    fn launch(
        &self,
        kind: JobKind,
        cancellable: bool,
        withdrawn: &CancelToken,
        body: impl FnOnce(&JobContext) -> Result<Value, JobFailure> + Send + 'static,
    ) -> Result<JobSnapshot, ServiceError> {
        if withdrawn.is_cancelled() {
            return Err(invalid("The start was withdrawn."));
        }
        self.jobs.start(kind, cancellable, body).map_err(|code| {
            ServiceError::new(
                code,
                "Another job is already running.",
                json!({"job":self.jobs.active().as_ref().map(crate::snapshot)}),
                code == ErrorCode::JobBusy,
            )
        })
    }

    // ---- BRIR

    /// *May take long:* checks the measurement folder and the EQ files.
    pub fn start_brir(
        &self,
        request: BrirRequest,
        withdrawn: &CancelToken,
    ) -> Result<JobView, ServiceError> {
        self.launch_brir(request.checked()?, withdrawn)
            .map(Into::into)
    }

    /// `request` has passed the rules.
    pub(crate) fn launch_brir(
        &self,
        request: BrirRequest,
        withdrawn: &CancelToken,
    ) -> Result<JobSnapshot, ServiceError> {
        let catalog = self.catalogue();
        let data = self.data_dir.clone();
        self.launch(JobKind::Brir, true, withdrawn, move |ctx| {
            ctx.check_cancelled()?;
            let run =
                brir::run::run_with_choices(&request.config, &request.eq, &catalog, ctx, &data)?;
            Ok(json!({"output_path":run.output_path,"alignment":run.alignment,"low_end":run.low_end,"headphones":run.headphones}))
        })
    }

    /// Reads a REW or Dirac Live file. An empty `map` assigns the responses by
    /// name. *May take long.*
    pub fn inspect_measurement_file(
        &self,
        path: &str,
        map: &str,
        purpose: Purpose,
    ) -> Result<MeasurementFile, ServiceError> {
        brir::measurement_file::inspect(path, map, purpose)
    }

    /// Finds the sweeps in one recording of every speaker. *May take long.*
    pub fn inspect_brir_recording(
        &self,
        request: &RecordingInspection,
    ) -> Result<SweepLocations, ServiceError> {
        brir::recording_inspect::inspect(request, &self.data_dir)
    }

    /// What each EQ slot resolves to and does to each ear. *May take long.*
    pub fn inspect_eq(&self, dir: &str, eq: EqChoices) -> Result<EqInspection, ServiceError> {
        let dir = Path::new(brir::validation::measurement_dir(dir)?);
        Ok(brir::eq_select::inspect(dir, &eq.resolved(dir)?))
    }

    /// The sweep a folder's recordings were made with. *May take long.*
    pub fn detect_sweep(&self, dir: &str) -> Result<DetectedSweep, ServiceError> {
        Self::detect_in(Path::new(brir::validation::measurement_dir(dir)?))
    }

    pub(crate) fn detect_in(dir: &Path) -> Result<DetectedSweep, ServiceError> {
        Ok(DetectedSweep {
            detection: sweep_grid::detect_sweep_parameters(dir)?,
            sidecar: dir.join("test.wav").is_file(),
        })
    }

    /// Whether a test signal file fits the recordings a job on `dir` would
    /// read. *May take long.*
    pub fn check_test_signal(
        &self,
        dir: &str,
        check: &TestSignalCheck,
    ) -> Result<TestSignalVerdict, ServiceError> {
        Self::check_in(Path::new(brir::validation::measurement_dir(dir)?), check)
    }

    pub(crate) fn check_in(
        dir: &Path,
        check: &TestSignalCheck,
    ) -> Result<TestSignalVerdict, ServiceError> {
        Ok(sweep_grid::test_signal_check(
            dir,
            Path::new(test_signal_path(&check.test_signal)?),
            check.speakers,
            check.headphone_file.as_deref().map(str::trim),
            check.headphone_files.as_deref(),
        )?)
    }

    /// Writes the playback files and `test.wav` into the folder and returns the
    /// former. *May take long.*
    pub fn generate_sweep_set(&self, dir: &str) -> Result<Vec<PathBuf>, ServiceError> {
        let dir = Path::new(brir::validation::measurement_dir(dir)?);
        Ok(brir::estimator::generate_sweep_set(dir)?)
    }

    // ---- Recording

    /// Devices of every host API, or of one. *May take long.*
    pub fn list_audio_devices(&self, host_api: Option<&str>) -> Result<AudioDevices, ServiceError> {
        recording::devices::audio_devices(&*self.backend, host_api)
    }

    /// Where a recording would land now; nothing is reserved. *May take long.*
    pub fn resolve_recording_path(
        &self,
        dir: &str,
        mode: Mode,
        source: RecordingSource,
        append: bool,
    ) -> Result<String, ServiceError> {
        paths::recording_path(dir, mode, source, append, &self.recording_sessions())
    }

    /// Ends in [`ServiceError::confirmation`] when a person should decide first;
    /// `confirm_warnings` goes ahead. *May take long:* reads the playback file
    /// and lists the devices.
    pub fn start_recording(
        &self,
        request: RecordingOptions,
        withdrawn: &CancelToken,
    ) -> Result<JobView, ServiceError> {
        let confirmed = request.confirm_warnings;
        self.launch_recording(request.validated()?, confirmed, withdrawn)
            .map(Into::into)
    }

    /// `request` has passed the rules that need no device.
    pub(crate) fn launch_recording(
        &self,
        mut request: ValidatedRecording,
        confirmed: bool,
        withdrawn: &CancelToken,
    ) -> Result<JobSnapshot, ServiceError> {
        if !confirmed
            && let Some(warning) = recording::devices::output_warning(&*self.backend, &request)
        {
            let shortage = warning.shortage;
            return Err(ServiceError::confirm(
                shortage.message(&warning.device),
                Confirmation::OutputChannelsShort {
                    device: warning.device,
                    available: shortage.available,
                    required: shortage.required,
                    first: shortage.first,
                    last: shortage.last,
                    missing: shortage.missing,
                    layout: warning.layout,
                },
            ));
        }
        if let Some(mode) = request.share.fixed_mode()
            && !self.backend.selectable_share_modes().contains(&mode)
        {
            return Err(ServiceError::new(
                ErrorCode::InvalidRequest,
                "This audio backend cannot fix the device access mode; use auto.",
                json!({"kind":"share_mode_unavailable","share_mode":request.share.as_str(),"backend":self.backend.name()}),
                false,
            ));
        }
        let name = Path::new(&request.record_path)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let placement = self.recording_sessions().place(
            request.mode,
            request.append,
            &request.record_dir,
            &name,
        );
        request.record_path = placement.record_path.clone();
        let new_folder = placement.new_folder.clone();
        let backend = Arc::clone(&self.backend);
        let job = self.launch(JobKind::Recording, true, withdrawn, move |ctx| {
            if let Some(folder) = new_folder {
                ctx.log(json!({
                    "level":"info",
                    "key":"recording_session_folder",
                    "folder":folder,
                    "message":format!("This folder already holds an earlier recording, so until the app is closed recordings go into its subfolder {folder}. Choose that subfolder when processing this set."),
                }));
            }
            recording::run::run_recording(&request, &*backend, ctx)
        })?;
        self.recording_sessions().commit(placement);
        Ok(job)
    }

    // ---- Output recovery

    /// A dry run of [`Self::start_output_recovery`]. *May take long.*
    pub fn plan_output_recovery(
        &self,
        dir: &str,
        options: &RecoveryOptions,
    ) -> Result<RecoveryPlan, ServiceError> {
        let dir = recovery::validate_directory(dir)?;
        Ok(recovery::plan_brir_outputs(&dir, options)?)
    }

    /// *May take long:* checks the folder.
    pub fn start_output_recovery(
        &self,
        dir: &str,
        options: RecoveryOptions,
        withdrawn: &CancelToken,
    ) -> Result<JobView, ServiceError> {
        self.launch_output_recovery(recovery::validate_directory(dir)?, options, withdrawn)
            .map(Into::into)
    }

    pub(crate) fn launch_output_recovery(
        &self,
        dir: PathBuf,
        options: RecoveryOptions,
        withdrawn: &CancelToken,
    ) -> Result<JobSnapshot, ServiceError> {
        self.launch(JobKind::OutputRecovery, false, withdrawn, move |_ctx| {
            let result = recovery::recover_brir_outputs(&dir, &options)
                .map_err(recovery::RecoveryError::failure)?;
            serde_json::to_value(result)
                .map_err(|error| ServiceError::internal(error.to_string()).into())
        })
    }

    // ---- Folders and pages in other programs

    /// Shows a folder in the system's file manager; the data folder for `None`.
    /// Returns the folder. *May take long.*
    pub fn open_folder(&self, path: Option<&str>) -> Result<String, ServiceError> {
        let asked = match path {
            Some(path) => path.to_owned(),
            None => self.data_dir.to_string_lossy().into_owned(),
        };
        let folder = asked.trim();
        if folder.is_empty() || !Path::new(folder).is_dir() {
            return Err(ServiceError::new(
                ErrorCode::FileNotFound,
                "Folder does not exist.",
                json!({"path":asked}),
                false,
            ));
        }
        self.host
            .open_path(folder)
            .map_err(ServiceError::internal)?;
        Ok(folder.to_owned())
    }

    /// Opens a page of the project in the browser and returns its address.
    pub fn open_link(&self, link: ProjectLink) -> Result<&'static str, ServiceError> {
        let url = link.url();
        self.host.open_url(url).map_err(ServiceError::internal)?;
        Ok(url)
    }

    // ---- Update

    /// Asks GitHub. *May take long.*
    pub fn check_for_updates(&self) -> Result<UpdateInfo, ServiceError> {
        Ok(UpdateInfo::from_payload(&self.release_payload()?))
    }

    pub(crate) fn release_payload(&self) -> Result<Value, ServiceError> {
        update::check::check(&self.update_options).map_err(|message| {
            ServiceError::new(ErrorCode::UpdateCheckFailed, message, json!({}), true)
        })
    }

    pub fn start_update(
        &self,
        request: UpdateRequest,
        withdrawn: &CancelToken,
    ) -> Result<JobView, ServiceError> {
        self.launch_update(request.validated()?, withdrawn)
            .map(Into::into)
    }

    pub(crate) fn launch_update(
        &self,
        request: UpdateRequest,
        withdrawn: &CancelToken,
    ) -> Result<JobSnapshot, ServiceError> {
        let host = Arc::clone(&self.host);
        let options = self.update_options.clone();
        let updates = Arc::clone(&self.updates);
        self.launch(JobKind::Update, false, withdrawn, move |ctx| {
            updates.run(request, &options, host, ctx)
        })
    }

    /// Installs what an update job staged; the app restarts. *May take long.*
    pub fn apply_pending_update(&self) -> Result<(), ServiceError> {
        self.updates.apply()
    }
}

pub(crate) fn unsupported(key: &str, value: &str, message: impl Into<String>) -> ServiceError {
    ServiceError::new(
        ErrorCode::InvalidRequest,
        message,
        json!({key: value}),
        false,
    )
}
