#![forbid(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

//! The frozen pywebview IPC surface. Host functions are injected; panics are
//! caught at the outer call boundary, including host and backend panics.

mod args;
pub mod brir;
mod browse;
mod paths;
pub mod recording;
pub mod recovery;
pub mod settings;
pub mod update;

use args::Args;
use impulcifer_jobs::registry::{JobRegistry, panic_message};
use impulcifer_types::audio::{AudioBackend, ShareMode};
use impulcifer_types::config::ProcessingConfig;
use impulcifer_types::constants::{
    SPEAKER_NAMES, SWEEP_TRACK_LAYOUTS, hdmi_track_order, sweep_layout_speakers, sweep_track_order,
};
use impulcifer_types::guided::{GUIDED_SETUPS, guided_plan};
use impulcifer_types::ipc::{self, ErrorCode, IpcMethod};
use impulcifer_types::job::JobSnapshot;
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

/// A place the folder browser of `list_directory` can start from. Android's
/// shared storage volumes are the only ones a shell reports so far (ADR 0020).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageRoot {
    pub path: String,
    /// The name the platform shows for the volume, in the system language.
    pub label: String,
    pub removable: bool,
}

pub trait HostAdapter: Send + Sync {
    fn select_file(&self, kind: &str) -> Option<String>;
    fn select_directory(&self) -> Option<String>;
    fn open_path(&self, path: &str) -> Result<(), String>;
    fn open_url(&self, url: &str) -> Result<(), String>;
    fn apply_title_theme(&self, theme: &str);
    fn shell_info(&self) -> serde_json::Map<String, Value> {
        serde_json::Map::new()
    }
    /// What only the shell can read about the platform. `os` (a string)
    /// replaces the service's own OS description and `device` (a string) names
    /// the machine; a shell that knows neither returns nothing.
    fn platform_info(&self) -> serde_json::Map<String, Value> {
        serde_json::Map::new()
    }
    /// Whether the app may read and write the folders people keep their
    /// measurements in. `None` where the platform asks for no such grant
    /// (every desktop); Android answers with its all-files access state.
    fn storage_access(&self) -> Option<bool> {
        None
    }
    /// Opens the system screen where the person grants storage access.
    /// `Ok(false)` where there is no such screen.
    fn request_storage_access(&self) -> Result<bool, String> {
        Ok(false)
    }
    /// The volumes `list_directory` offers as roots. Empty means the service
    /// uses the home directory.
    fn storage_roots(&self) -> Vec<StorageRoot> {
        Vec::new()
    }
    fn download_update(
        &self,
        _latest_version: &str,
        _progress: &(dyn Fn(f64, &str) + Sync),
    ) -> Result<(), String> {
        Err("not supported".into())
    }
    fn apply_staged_update(&self) -> Result<(), String> {
        Err("not supported".into())
    }
}

/// Host adapter for headless contexts (CLI, tests): dialogs return None.
pub struct NoopHost;
impl HostAdapter for NoopHost {
    fn select_file(&self, _kind: &str) -> Option<String> {
        None
    }
    fn select_directory(&self) -> Option<String> {
        None
    }
    fn open_path(&self, _path: &str) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
    fn apply_title_theme(&self, _theme: &str) {}
}

pub struct ImpulciferService {
    host: Arc<dyn HostAdapter>,
    update_options: update::UpdateOptions,
    updates: Arc<update::UpdateState>,
    settings: Mutex<settings::Settings>,
    backend: Arc<dyn AudioBackend>,
    jobs: JobRegistry,
    data_dir: PathBuf,
    /// Which folder this run records into, per requested folder.
    recording_sessions: Mutex<recording::session::Sessions>,
}

impl ImpulciferService {
    pub fn new(host: Box<dyn HostAdapter>) -> Self {
        Self::with_dependencies(
            host,
            settings::default_path(),
            impulcifer_audio_io::default_backend(),
            JobRegistry::new(),
            default_data_dir(),
        )
    }

    /// Tests and installed shells can inject paths without mutating HOME or
    /// touching real devices. Settings are loaded lazily on the first UI call.
    pub fn with_dependencies(
        host: Box<dyn HostAdapter>,
        settings_path: PathBuf,
        backend: Box<dyn AudioBackend>,
        jobs: JobRegistry,
        data_dir: PathBuf,
    ) -> Self {
        Self {
            host: Arc::from(host),
            update_options: update::UpdateOptions::default(),
            updates: Arc::new(update::UpdateState::default()),
            settings: Mutex::new(settings::Settings::new(settings_path)),
            backend: Arc::from(backend),
            jobs,
            data_dir: plain_path(&data_dir),
            recording_sessions: Mutex::default(),
        }
    }

    /// Configure update endpoints and install probes before sharing the service.
    /// Offline tests must supply local endpoints, never the production defaults.
    pub fn with_update_options(mut self, options: update::UpdateOptions) -> Self {
        self.update_options = options;
        self
    }

    pub fn call(&self, method: &str, args: Vec<Value>) -> Value {
        catch_unwind(AssertUnwindSafe(|| self.dispatch(method, Args(args))))
            .unwrap_or_else(|panic| internal(panic_message(&*panic)))
    }

    fn settings(&self) -> MutexGuard<'_, settings::Settings> {
        self.settings
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn recording_sessions(&self) -> MutexGuard<'_, recording::session::Sessions> {
        self.recording_sessions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn dispatch(&self, name: &str, args: Args) -> Value {
        let Some(method) = IpcMethod::from_wire_name(name) else {
            return args::invalid(format!("unknown method: {name}"));
        };
        self.execute(method, args)
            .map(|data| {
                Value::Object(serde_json::Map::from_iter([
                    ("ok".to_owned(), Value::Bool(true)),
                    ("data".to_owned(), data),
                ]))
            })
            .unwrap_or_else(|error| error)
    }

    fn execute(&self, method: IpcMethod, args: Args) -> Result<Value, Value> {
        match method {
            IpcMethod::Bootstrap => {
                args.count(0, 0)?;
                let mut share_modes = vec!["auto"];
                let selectable = self.backend.selectable_share_modes();
                if selectable.contains(&ShareMode::Exclusive) {
                    share_modes.push("exclusive");
                }
                if selectable.contains(&ShareMode::SharedAutoConvert) {
                    share_modes.push("shared");
                }
                let mut defaults = serde_json::to_value(ProcessingConfig::default())
                    .map_err(|error| internal(error.to_string()))?;
                defaults
                    .as_object_mut()
                    .expect("config is an object")
                    .remove("dir_path");
                let guided = GUIDED_SETUPS
                    .iter()
                    .map(|setup| {
                        let plans = setup
                            .targets
                            .iter()
                            .map(|target| {
                                (
                                    (*target).to_owned(),
                                    json!(guided_plan(setup.id, target).expect("guided target")),
                                )
                            })
                            .collect::<serde_json::Map<_, _>>();
                        (
                            setup.id.to_owned(),
                            json!({"outputs":setup.outputs,"plans":plans}),
                        )
                    })
                    .collect::<serde_json::Map<_, _>>();
                Ok(json!({
                    "version": env!("CARGO_PKG_VERSION"), "platform": platform(),
                    "install_kind": self.update_options.install_kind.as_str(),
                    "brir_defaults": defaults,
                    "sweep": {"layouts": SWEEP_TRACK_LAYOUTS, "default_fs": paths::DEFAULT_SWEEP_FS,
                        "default_duration": paths::DEFAULT_SWEEP_DURATION, "speaker_names": SPEAKER_NAMES.as_slice(),
                        "guided": guided,
                        "hdmi_orders": SWEEP_TRACK_LAYOUTS.iter()
                            .filter_map(|layout| hdmi_track_order(layout).map(|order| (layout.to_string(), json!(order))))
                            .collect::<serde_json::Map<_, _>>(),
                        "track_orders": SWEEP_TRACK_LAYOUTS.iter()
                            .filter_map(|layout| sweep_track_order(layout).map(|order| (layout.to_string(), json!(order))))
                            .collect::<serde_json::Map<_, _>>(),
                        "layout_speakers": SWEEP_TRACK_LAYOUTS.iter()
                            .map(|layout| (layout.to_string(), json!(sweep_layout_speakers(layout))))
                            .collect::<serde_json::Map<_, _>>(),
                        "immersive": impulcifer_types::layouts::IMMERSIVE_LAYOUTS.iter().map(|layout| json!({
                            "id": layout.id, "name": layout.name, "file_name": layout.file_name,
                            "channels": layout.channels.iter().map(|channel| json!({
                                "label": channel.label, "slot": channel.slot
                            })).collect::<Vec<_>>()
                        })).collect::<Vec<_>>()},
                    "capabilities": {"recording":self.backend.can_record(),"brir":true,"output_recovery":true,
                        "recording_cancel":self.backend.can_record(),"brir_cancel":true,"output_recovery_cancel":false,
                        "share_modes":share_modes},
                    "active_job": self.jobs.active().as_ref().map(snapshot),
                    "ui": self.settings().payload(),
                    "webview_backend": match platform() { "windows" => "edgechromium", "darwin" => "cocoa", "android" => "android", _ => "gtk" },
                }))
            }
            IpcMethod::GetUiSettings => {
                args.count(0, 0)?;
                Ok(self.settings().payload())
            }
            IpcMethod::SetLanguage
            | IpcMethod::SetTheme
            | IpcMethod::SetSkin
            | IpcMethod::SetFrontend => {
                args.count(1, 1)?;
                let (key, choices, message) = match method {
                    IpcMethod::SetLanguage => (
                        "language",
                        settings::LANGUAGES
                            .iter()
                            .map(|(code, _)| *code)
                            .collect::<Vec<_>>(),
                        "Unsupported language code.",
                    ),
                    IpcMethod::SetTheme => (
                        "theme",
                        vec!["dark", "light", "system"],
                        "Theme must be one of: dark, light, system.",
                    ),
                    IpcMethod::SetSkin => (
                        "skin",
                        vec!["stable", "studio"],
                        "Skin must be one of: stable, studio.",
                    ),
                    _ => (
                        "frontend",
                        vec!["webview", "ctk"],
                        "Frontend must be one of: webview, ctk.",
                    ),
                };
                let value = args.string(0, key, None)?;
                if !choices.contains(&value.as_str()) {
                    return Err(ipc::error(
                        ErrorCode::InvalidRequest,
                        message,
                        json!({key: value}),
                        false,
                    ));
                }
                self.settings().set(key, &value);
                if method == IpcMethod::SetTheme {
                    self.host.apply_title_theme(&value);
                }
                if method == IpcMethod::SetLanguage {
                    Ok(self.settings().payload())
                } else {
                    Ok(json!({key: value}))
                }
            }
            IpcMethod::GetSystemInfo => {
                args.count(0, 0)?;
                let cpus = std::thread::available_parallelism().map(usize::from).ok();
                let mut runtime = serde_json::Map::from_iter([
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
                };
                let os = platform_text("os")
                    .map(str::to_owned)
                    .unwrap_or_else(os_description);
                let mut info = json!({
                    "version":env!("CARGO_PKG_VERSION"),
                    "install_kind":self.update_options.install_kind.as_str(),
                    "os":os,
                    "cpu_count":cpus,
                    "runtime":runtime,
                    "paths":{"data_dir":path_text(&self.data_dir),"settings_path":settings_path},
                    "update_channel":if update::check::is_prerelease(env!("CARGO_PKG_VERSION")) { "prerelease" } else { "stable" },
                });
                if let Some(device) = platform_text("device") {
                    info["device"] = json!(device);
                }
                Ok(info)
            }
            IpcMethod::ListAudioDevices => {
                args.count(0, 1)?;
                let filter = args.optional_string(0, "host_api")?;
                recording::devices::list_audio_devices(&*self.backend, filter.as_deref())
            }
            IpcMethod::StartRecording => {
                args.count(1, 1)?;
                let confirm_warnings = args
                    .get(0)
                    .get("confirm_warnings")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let request = recording::request::validate(args.get(0))?;
                if !confirm_warnings
                    && let Some(warning) =
                        recording::devices::output_warning(&*self.backend, &request)
                {
                    let shortage = warning.shortage;
                    return Err(ipc::error(
                        ErrorCode::ConfirmationRequired,
                        shortage.message(&warning.device),
                        json!({
                            "warning":"output_channels_short",
                            "device":warning.device,
                            "available":shortage.available,
                            "required":shortage.required,
                            "first":shortage.first,
                            "last":shortage.last,
                            "missing":shortage.missing_text(),
                            "layout":warning.layout,
                        }),
                        false,
                    ));
                }
                if let Some(mode) = request.share.fixed_mode()
                    && !self.backend.selectable_share_modes().contains(&mode)
                {
                    return Err(ipc::error(
                        ErrorCode::InvalidRequest,
                        "This audio backend cannot fix the device access mode; use auto.",
                        json!({"kind":"share_mode_unavailable","share_mode":request.share.as_str(),"backend":self.backend.name()}),
                        false,
                    ));
                }
                let mut request = request;
                let name = std::path::Path::new(&request.record_path)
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
                let job = self
                    .jobs
                    .start(
                        impulcifer_types::job::JobKind::Recording,
                        true,
                        move |ctx| {
                            if let Some(folder) = new_folder {
                                ctx.log(json!({
                                    "level":"info",
                                    "key":"recording_session_folder",
                                    "folder":folder,
                                    "message":format!("This folder already holds an earlier recording, so until the app is closed recordings go into its subfolder {folder}. Choose that subfolder when processing this set."),
                                }));
                            }
                            recording::run::run_recording(&request, &*backend, ctx)
                        },
                    )
                    .map_err(|code| {
                        ipc::error(
                            code,
                            "Another job is already running.",
                            json!({"job":self.jobs.active().as_ref().map(snapshot)}),
                            code == ErrorCode::JobBusy,
                        )
                    })?;
                self.recording_sessions().commit(placement);
                Ok(json!({"job":snapshot(&job)}))
            }
            IpcMethod::PollJob => {
                args.count(1, 2)?;
                let id = args.job_id()?;
                let poll = self
                    .jobs
                    .poll(&id, args.after_seq()?)
                    .map_err(|code| self.job_error(code, &id))?;
                let events = poll
                    .events
                    .into_iter()
                    .map(|event| {
                        let mut value = serde_json::Map::new();
                        value.insert("seq".into(), json!(event.seq));
                        value.insert("timestamp_ms".into(), json!(poll.timestamps_ms[&event.seq]));
                        value.insert("type".into(), json!(event.kind));
                        value.insert("payload".into(), event.payload);
                        Value::Object(value)
                    })
                    .collect();
                Ok(Value::Object(serde_json::Map::from_iter([
                    ("job".to_owned(), snapshot(&poll.job)),
                    ("events".to_owned(), Value::Array(events)),
                    ("next_seq".to_owned(), json!(poll.next_seq)),
                ])))
            }
            IpcMethod::CancelJob => {
                args.count(1, 1)?;
                let id = args.job_id()?;
                let job = self
                    .jobs
                    .cancel(&id)
                    .map_err(|code| self.job_error(code, &id))?;
                Ok(json!({"job":snapshot(&job)}))
            }
            IpcMethod::StartBrir => {
                args.count(1, 1)?;
                let request = brir::validation::validate(args.get(0))?;
                let mut ui = self.settings().payload();
                let strings = ui.as_object_mut().and_then(|ui| ui.remove("strings"));
                let catalog = brir::Catalog::from_strings(match strings {
                    Some(Value::Object(strings)) => strings,
                    _ => serde_json::Map::new(),
                });
                let data = self.data_dir.clone();
                let job = self
                    .jobs
                    .start(impulcifer_types::job::JobKind::Brir, true, move |ctx| {
                        ctx.check_cancelled()?;
                        let run = brir::run::run_with_choices(
                            &request.config,
                            &request.eq,
                            &catalog,
                            ctx,
                            &data,
                        )?;
                        Ok(json!({"output_path":run.output_path,"alignment":run.alignment,"low_end":run.low_end,"headphones":run.headphones}))
                    })
                    .map_err(|code| {
                        ipc::error(
                            code,
                            "Another job is already running.",
                            json!({"job":self.jobs.active().as_ref().map(snapshot)}),
                            code == ErrorCode::JobBusy,
                        )
                    })?;
                Ok(json!({"job":snapshot(&job)}))
            }
            IpcMethod::InspectRoomMeasurements => {
                args.count(1, 1)?;
                brir::measurement_file::inspect(args.get(0))
            }
            IpcMethod::InspectBrirRecording => {
                args.count(1, 1)?;
                brir::recording_inspect::inspect(args.get(0), &self.data_dir)
            }
            IpcMethod::InspectEq => {
                args.count(1, 1)?;
                brir::eq_select::inspect(args.get(0))
            }
            IpcMethod::PlanOutputRecovery => {
                args.count(1, 1)?;
                let (directory, options) = recovery::validate_request(args.get(0))?;
                let plan =
                    recovery::plan_brir_outputs(&directory, &options).map_err(recovery_error)?;
                serde_json::to_value(plan).map_err(|error| internal(error.to_string()))
            }
            IpcMethod::StartOutputRecovery => {
                args.count(1, 1)?;
                let (directory, options) = recovery::validate_request(args.get(0))?;
                let job = self
                    .jobs
                    .start(
                        impulcifer_types::job::JobKind::OutputRecovery,
                        false,
                        move |_ctx| {
                            let result = recovery::recover_brir_outputs(&directory, &options)
                                .map_err(recovery::RecoveryError::failure)?;
                            serde_json::to_value(result).map_err(|error| {
                                impulcifer_jobs::registry::JobFailure {
                                    error: internal(error.to_string())["error"].clone(),
                                    cancelled: false,
                                }
                            })
                        },
                    )
                    .map_err(|code| {
                        ipc::error(
                            code,
                            "Another job is already running.",
                            json!({"job":self.jobs.active().as_ref().map(snapshot)}),
                            code == ErrorCode::JobBusy,
                        )
                    })?;
                Ok(json!({"job":snapshot(&job)}))
            }
            IpcMethod::DetectSweep | IpcMethod::GenerateSweepSet => {
                args.count(
                    1,
                    if method == IpcMethod::DetectSweep {
                        2
                    } else {
                        1
                    },
                )?;
                let raw = paths::text(&args, 0, "dir_path")?;
                let path = std::path::Path::new(raw.as_deref().unwrap_or(""));
                if !path.is_dir() {
                    return Err(ipc::error(
                        ErrorCode::FileNotFound,
                        "Measurement directory does not exist.",
                        json!({"path":args.get(0)}),
                        false,
                    ));
                }
                if method == IpcMethod::GenerateSweepSet {
                    brir::estimator::generate_sweep_set(path).map_err(|e| e.envelope())
                } else {
                    let detection = brir::sweep_grid::detect_sweep_parameters(path)
                        .map_err(|e| e.envelope())?;
                    let sidecar = path.join("test.wav").is_file();
                    let mut payload = detection.map_or_else(
                        || json!({"found":false,"sidecar":sidecar}),
                        |d| d.payload(sidecar),
                    );
                    // The optional second argument asks whether a test signal
                    // file fits the recordings the job would read.
                    if let Some(check) = test_signal_check_request(args.get(1))? {
                        payload["test_signal"] = brir::sweep_grid::test_signal_check(
                            path,
                            std::path::Path::new(&check.test_signal),
                            check.speakers,
                            check.headphone_file.as_deref(),
                            check.headphone_files.as_deref(),
                        )
                        .map_err(|e| e.envelope())?;
                    }
                    Ok(payload)
                }
            }
            IpcMethod::ResolveRecordingPaths => paths::resolve(&args, &self.recording_sessions()),
            IpcMethod::OpenPath => {
                args.count(0, 1)?;
                let raw = match args.optional_string(0, "path")? {
                    None => json!(self.data_dir.to_string_lossy()),
                    Some(path) => json!(path),
                };
                let target = raw.as_str().map(str::trim).filter(|s| !s.is_empty());
                let target = target
                    .filter(|path| std::path::Path::new(path).is_dir())
                    .ok_or_else(|| {
                        ipc::error(
                            ErrorCode::FileNotFound,
                            "Folder does not exist.",
                            json!({"path":raw}),
                            false,
                        )
                    })?;
                self.host.open_path(target).map_err(internal)?;
                Ok(json!({"path":target}))
            }
            IpcMethod::OpenUrl => {
                args.count(1, 1)?;
                let name = args.string(0, "name", None)?;
                let url = match name.as_str() {
                    "original_repo" => "https://github.com/jaakkopasanen/Impulcifer",
                    "fork_repo" => "https://github.com/115dkk/Impulcifer-pip313",
                    "report_bug" => "https://github.com/115dkk/Impulcifer-pip313/issues/new",
                    "license" => "https://github.com/115dkk/Impulcifer-pip313/blob/master/LICENSE",
                    _ => return Err(args::invalid("Unknown project link.")),
                };
                self.host.open_url(url).map_err(internal)?;
                Ok(json!({"url":url}))
            }
            IpcMethod::SelectFile => {
                args.count(0, 1)?;
                let kind = args
                    .optional_string(0, "kind")?
                    .unwrap_or_else(|| "audio".into());
                let kind = if ["audio", "text", "wav", "measurement"].contains(&kind.as_str()) {
                    &kind
                } else {
                    "audio"
                };
                Ok(json!({"path":self.host.select_file(kind)}))
            }
            IpcMethod::SelectDirectory => {
                args.count(0, 0)?;
                Ok(json!({"path":self.host.select_directory()}))
            }
            IpcMethod::ListDirectory => {
                args.count(0, 1)?;
                browse::list(args.get(0), &self.host.storage_roots())
            }
            IpcMethod::GetStorageAccess => {
                args.count(0, 0)?;
                Ok(json!({"state":match self.host.storage_access() {
                    None => "not_required",
                    Some(true) => "granted",
                    Some(false) => "denied",
                }}))
            }
            IpcMethod::RequestStorageAccess => {
                args.count(0, 0)?;
                Ok(json!({"opened":self.host.request_storage_access().map_err(internal)?}))
            }
            IpcMethod::CheckForUpdates => {
                args.count(0, 0)?;
                update::check::check(&self.update_options).map_err(|message| {
                    ipc::error(ErrorCode::UpdateCheckFailed, message, json!({}), true)
                })
            }
            IpcMethod::StartUpdate => {
                args.count(1, 1)?;
                let request = update::validate(args.get(0))?;
                let host = Arc::clone(&self.host);
                let options = self.update_options.clone();
                let updates = Arc::clone(&self.updates);
                let job = self
                    .jobs
                    .start(impulcifer_types::job::JobKind::Update, false, move |ctx| {
                        updates.run(request, &options, host, ctx)
                    })
                    .map_err(|code| {
                        ipc::error(
                            code,
                            "Another job is already running.",
                            json!({"job":self.jobs.active().as_ref().map(snapshot)}),
                            code == ErrorCode::JobBusy,
                        )
                    })?;
                Ok(json!({"job":snapshot(&job)}))
            }
            IpcMethod::ApplyPendingUpdate => {
                args.count(0, 0)?;
                self.updates.apply()
            }
        }
    }

    fn job_error(&self, code: ErrorCode, id: &str) -> Value {
        let message = if code == ErrorCode::JobNotCancellable {
            let kind = self.jobs.poll(id, 0).ok().map(|poll| json!(poll.job.kind));
            format!(
                "{} jobs cannot be cancelled safely.",
                kind.as_ref().and_then(Value::as_str).unwrap_or("recording")
            )
        } else {
            "Job not found.".into()
        };
        ipc::error(code, message, json!({"job_id":id}), false)
    }
}

fn snapshot(job: &JobSnapshot) -> Value {
    json!({"job_id":job.job_id,"kind":job.kind,"status":job.status,"cancellable":job.cancellable,"result":job.result,"error":job.error})
}
fn internal(message: impl Into<String>) -> Value {
    ipc::error(ErrorCode::InternalError, message, json!({}), false)
}
fn recovery_error(error: recovery::RecoveryError) -> Value {
    json!({"ok":false,"error":{"code":error.code,"message":error.message,"details":error.details,"retryable":false}})
}
fn path_text(path: &std::path::Path) -> String {
    plain_path(path).to_string_lossy().into_owned()
}
/// Windows' verbatim form (`\\?\C:\…`, `\\?\UNC\server\share\…`) is what
/// `canonicalize` and Tauri's resource directory hand back. The file APIs accept
/// it, but it is not a path anyone reads or pastes, so the service stores and
/// reports the ordinary form whenever that addresses the same file.
pub fn plain_path(path: &std::path::Path) -> PathBuf {
    if cfg!(windows)
        && let Some(plain) = path.to_str().and_then(strip_verbatim)
    {
        return PathBuf::from(plain);
    }
    path.to_path_buf()
}
/// `\\?\C:\x` becomes `C:\x` and `\\?\UNC\srv\share\x` becomes `\\srv\share\x`.
/// `None` for non-verbatim paths and for those only the verbatim form can
/// address: MAX_PATH or longer, `.`/`..` components, names ending in a dot or
/// space, or DOS device names, all of which the ordinary form would reinterpret.
fn strip_verbatim(text: &str) -> Option<String> {
    let rest = text.strip_prefix(r"\\?\")?;
    let (plain, components) = if let Some(unc) = rest.strip_prefix(r"UNC\") {
        (format!(r"\\{unc}"), unc)
    } else {
        let bytes = rest.as_bytes();
        let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
        // `D:` alone is drive-relative, not the root the verbatim form names.
        if !drive || bytes.get(2) != Some(&b'\\') {
            return None;
        }
        (rest.to_owned(), rest.get(3..).unwrap_or(""))
    };
    const DEVICES: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let reinterpreted = components.split('\\').filter(|c| !c.is_empty()).any(|c| {
        let stem = c
            .split('.')
            .next()
            .unwrap_or(c)
            .trim_end()
            .to_ascii_uppercase();
        c == "."
            || c == ".."
            || c.ends_with('.')
            || c.ends_with(' ')
            || c.contains('/')
            || DEVICES.contains(&stem.as_str())
    });
    (plain.len() < 260 && !reinterpreted).then_some(plain)
}
fn platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "darwin"
    } else {
        std::env::consts::OS
    }
}
/// `platform.system() platform.release()` of 2.x plus the architecture, without
/// spawning anything: os_info reads the registry on Windows; on Linux the kernel
/// release comes from procfs (what Python's `platform.release()` reports) and on
/// macOS the product version from SystemVersion.plist (Python reports the Darwin
/// kernel release there, so that string differs).
fn os_description() -> String {
    let version = os_version();
    let version = if version.is_empty() {
        "unknown".to_owned()
    } else {
        version
    };
    format!(
        "{} {version} {}",
        os_platform_name(),
        std::env::consts::ARCH
    )
}

#[cfg(windows)]
fn os_version() -> String {
    os_info::get().version().to_string()
}
#[cfg(target_os = "linux")]
fn os_version() -> String {
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}
#[cfg(target_os = "macos")]
fn os_version() -> String {
    let plist = std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist")
        .unwrap_or_default();
    plist
        .split("<key>ProductVersion</key>")
        .nth(1)
        .and_then(|rest| rest.split("<string>").nth(1))
        .and_then(|rest| rest.split("</string>").next())
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}
#[cfg(target_os = "android")]
fn os_version() -> String {
    format!(
        "Linux {}",
        rustix::system::uname().release().to_string_lossy()
    )
}
#[cfg(not(any(
    windows,
    target_os = "linux",
    target_os = "macos",
    target_os = "android"
)))]
fn os_version() -> String {
    String::new()
}

fn os_platform_name() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "linux" => "Linux",
        "macos" => "macOS",
        "android" => "Android",
        other => other,
    }
}

/// The second `detect_sweep` argument: `{test_signal, speakers?, headphone_file?, headphone_files?}`.
struct TestSignalCheck {
    test_signal: String,
    /// Whether the job reads the folder's speaker recordings (not when the
    /// BRIR measurement comes from a REW or Dirac Live file).
    speakers: bool,
    /// The headphone compensation request, empty for the folder's own
    /// recording; None when the job reads no headphone recording.
    headphone_file: Option<String>,
    headphone_files: Option<Vec<String>>,
}
fn test_signal_check_request(value: &Value) -> Result<Option<TestSignalCheck>, Value> {
    let fields = match value {
        Value::Null => return Ok(None),
        Value::Object(fields) => fields,
        _ => return Err(args::invalid("check must be an object.")),
    };
    let text = |name: &str| match fields.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.trim().to_owned())),
        Some(_) => Err(args::invalid(format!("{name} must be a string."))),
    };
    let test_signal = text("test_signal")?
        .filter(|s| !s.is_empty())
        .ok_or_else(|| args::invalid("test_signal is required."))?;
    let speakers = match fields.get("speakers") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(speakers)) => *speakers,
        Some(_) => return Err(args::invalid("speakers must be a boolean.")),
    };
    Ok(Some(TestSignalCheck {
        test_signal,
        speakers,
        headphone_file: text("headphone_file")?,
        headphone_files: match fields.get("headphone_files") {
            None | Some(Value::Null) => None,
            Some(value) => Some(
                serde_json::from_value(value.clone())
                    .map_err(|_| args::invalid("headphone_files must be an array of strings."))?,
            ),
        },
    }))
}

#[cfg(test)]
mod os_description_tests {
    #[test]
    fn os_description_names_the_platform() {
        let description = super::os_description();
        let platform = match std::env::consts::OS {
            "windows" => "Windows",
            "linux" => "Linux",
            "macos" => "macOS",
            "android" => "Android",
            other => other,
        };
        assert!(description.contains(platform), "{description}");
        assert!(
            description.chars().any(|c| c.is_ascii_digit()),
            "{description}"
        );
        assert!(
            description.ends_with(std::env::consts::ARCH),
            "{description}"
        );
        assert!(!description.contains("unknown"), "{description}");
    }
}
pub fn default_data_dir() -> PathBuf {
    // Candidates in priority order: an explicit override, executable-adjacent
    // resources (installed builds; the Tauri bundle will place `data` there or
    // under `resources/`), then the checkout-root data directory. Only an
    // existing directory is returned so `open_path` never reports a path that
    // was merely assumed; when none exists the first candidate is returned and
    // `open_path` answers FILE_NOT_FOUND with that path.
    let mut candidates = Vec::new();
    if let Some(dir) = std::env::var_os("IMPULCIFER_DATA_DIR") {
        candidates.push(PathBuf::from(dir));
    }
    if let Some(parent) = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(PathBuf::from))
    {
        candidates.push(parent.join("data"));
        candidates.push(parent.join("resources").join("data"));
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    pick_data_dir(&candidates).unwrap_or_else(|| {
        candidates
            .first()
            .cloned()
            .unwrap_or_else(|| PathBuf::from("data"))
    })
}

/// First candidate that is an existing directory.
fn pick_data_dir(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|path| path.is_dir()).cloned()
}

#[cfg(test)]
mod plain_path_tests {
    use super::strip_verbatim;

    #[test]
    fn verbatim_prefixes_are_removed_when_the_plain_form_is_equivalent() {
        assert_eq!(
            strip_verbatim(r"\\?\C:\Users\me\AppData\Local\Impulcifer\current\data").as_deref(),
            Some(r"C:\Users\me\AppData\Local\Impulcifer\current\data")
        );
        assert_eq!(strip_verbatim(r"\\?\D:\").as_deref(), Some(r"D:\"));
        assert_eq!(
            strip_verbatim(r"\\?\UNC\server\share\data").as_deref(),
            Some(r"\\server\share\data")
        );
    }

    #[test]
    fn paths_only_the_verbatim_form_can_address_are_kept() {
        assert_eq!(strip_verbatim(r"C:\Users\me"), None);
        assert_eq!(strip_verbatim("/home/me/data"), None);
        assert_eq!(strip_verbatim(r"\\?\GLOBALROOT\Device\x"), None);
        assert_eq!(strip_verbatim(r"\\?\D:"), None);
        assert_eq!(strip_verbatim(r"\\?\C:\a\..\b"), None);
        assert_eq!(strip_verbatim(r"\\?\C:\dir.\x"), None);
        assert_eq!(strip_verbatim(r"\\?\C:\dir \x"), None);
        assert_eq!(strip_verbatim(r"\\?\C:\data\nul.txt"), None);
        let long = format!(r"\\?\C:\{}", "a".repeat(300));
        assert_eq!(strip_verbatim(&long), None);
    }
}

#[cfg(test)]
mod data_dir_tests {
    use super::pick_data_dir;

    #[test]
    fn data_dir_picks_first_existing_candidate() {
        let unique = format!("impulcifer-data-dir-{}", std::process::id());
        let existing = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&existing).unwrap();
        let missing = existing.join("does-not-exist");
        let picked = pick_data_dir(&[missing.clone(), existing.clone()]);
        assert_eq!(picked, Some(existing.clone()));
        assert_eq!(pick_data_dir(std::slice::from_ref(&missing)), None);
        assert_eq!(pick_data_dir(&[]), None);
        std::fs::remove_dir_all(&existing).unwrap();
    }
}
