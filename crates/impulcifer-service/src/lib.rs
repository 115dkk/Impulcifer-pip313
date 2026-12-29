#![forbid(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

//! What the app can do ([`operations::Operations`]) and the frozen pywebview
//! IPC surface on top of it ([`ImpulciferService`]). Host functions are
//! injected; panics are caught at the outer call boundary of the latter,
//! including host and backend panics.

mod args;
pub mod brir;
mod browse;
mod job_view;
pub mod operations;
mod paths;
pub mod recording;
pub mod recovery;
pub mod settings;
pub mod update;

use args::Args;
use impulcifer_jobs::registry::{JobRegistry, panic_message};
use impulcifer_types::audio::AudioBackend;
use impulcifer_types::constants::SPEAKER_NAMES;
use impulcifer_types::ipc::{ErrorCode, IpcMethod};
use impulcifer_types::job::JobSnapshot;
use operations::{Frontend, Operations, ServiceError, Skin, TestSignalCheck, Theme};
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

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

/// The JSON adapter of [`Operations`]: it decodes positional arguments in the
/// 2.x order of errors and shapes the answers.
pub struct ImpulciferService {
    operations: Operations,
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
            operations: Operations::new(
                Arc::from(host),
                settings_path,
                Arc::from(backend),
                jobs,
                plain_path(&data_dir),
            ),
        }
    }

    /// The same service for a caller in Rust.
    pub fn operations(&self) -> &Operations {
        &self.operations
    }

    /// For a screen that never uses the JSON surface.
    pub fn into_operations(self) -> Operations {
        self.operations
    }

    /// Configure update endpoints and install probes before sharing the service.
    /// Offline tests must supply local endpoints, never the production defaults.
    pub fn with_update_options(mut self, options: update::UpdateOptions) -> Self {
        self.operations.update_options = options;
        self
    }

    pub fn call(&self, method: &str, args: Vec<Value>) -> Value {
        catch_unwind(AssertUnwindSafe(|| self.dispatch(method, Args(args))))
            .unwrap_or_else(|panic| ServiceError::internal(panic_message(&*panic)).envelope())
    }

    fn dispatch(&self, name: &str, args: Args) -> Value {
        let Some(method) = IpcMethod::from_wire_name(name) else {
            return args::invalid(format!("unknown method: {name}")).envelope();
        };
        self.execute(method, args)
            .map(|data| {
                Value::Object(serde_json::Map::from_iter([
                    ("ok".to_owned(), Value::Bool(true)),
                    ("data".to_owned(), data),
                ]))
            })
            .unwrap_or_else(|error| error.envelope())
    }

    fn execute(&self, method: IpcMethod, args: Args) -> Result<Value, ServiceError> {
        let operations = &self.operations;
        match method {
            IpcMethod::Bootstrap => {
                args.count(0, 0)?;
                bootstrap_json(operations)
            }
            IpcMethod::GetUiSettings => {
                args.count(0, 0)?;
                Ok(operations.settings().payload())
            }
            IpcMethod::SetLanguage => {
                args.count(1, 1)?;
                operations.set_language(&args.string(0, "language", None)?)?;
                Ok(operations.settings().payload())
            }
            IpcMethod::SetTheme => {
                args.count(1, 1)?;
                let theme = choice(&args, "theme", "Theme", Theme::ALL, Theme::as_str)?;
                operations.set_theme(theme);
                Ok(json!({"theme":theme.as_str()}))
            }
            IpcMethod::SetSkin => {
                args.count(1, 1)?;
                let skin = choice(&args, "skin", "Skin", Skin::ALL, Skin::as_str)?;
                operations.set_skin(skin);
                Ok(json!({"skin":skin.as_str()}))
            }
            IpcMethod::SetFrontend => {
                args.count(1, 1)?;
                let frontend = choice(
                    &args,
                    "frontend",
                    "Frontend",
                    Frontend::ALL,
                    Frontend::as_str,
                )?;
                operations.set_frontend(frontend);
                Ok(json!({"frontend":frontend.as_str()}))
            }
            IpcMethod::GetSystemInfo => {
                args.count(0, 0)?;
                let info = operations.system_info();
                let mut value = json!({
                    "version":info.version,
                    "install_kind":info.install_kind.as_str(),
                    "os":info.os,
                    "cpu_count":info.cpu_count,
                    "runtime":info.runtime,
                    "paths":{"data_dir":info.data_dir,"settings_path":info.settings_path},
                    "update_channel":info.update_channel,
                });
                if let Some(device) = info.device {
                    value["device"] = json!(device);
                }
                Ok(value)
            }
            IpcMethod::ListAudioDevices => {
                args.count(0, 1)?;
                let filter = args.optional_string(0, "host_api")?;
                Ok(json!(operations.list_audio_devices(filter.as_deref())?))
            }
            IpcMethod::StartRecording => {
                args.count(1, 1)?;
                let confirmed = args
                    .get(0)
                    .get("confirm_warnings")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let request = recording::request::decode(args.get(0))?;
                started(operations.launch_recording(request, confirmed)?)
            }
            IpcMethod::PollJob => {
                args.count(1, 2)?;
                let id = args.job_id()?;
                let poll = operations.poll(&id, args.after_seq()?)?;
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
                started(operations.cancel(&args.job_id()?)?)
            }
            IpcMethod::StartBrir => {
                args.count(1, 1)?;
                started(operations.launch_brir(brir::validation::decode(args.get(0))?)?)
            }
            IpcMethod::InspectRoomMeasurements => {
                args.count(1, 1)?;
                Ok(brir::measurement_file::inspect_request(args.get(0))?.json())
            }
            IpcMethod::InspectBrirRecording => {
                args.count(1, 1)?;
                let request = brir::recording_inspect::decode(args.get(0))?;
                Ok(json!(operations.inspect_brir_recording(&request)?))
            }
            IpcMethod::InspectEq => {
                args.count(1, 1)?;
                Ok(json!(brir::eq_select::inspect_request(args.get(0))?))
            }
            IpcMethod::PlanOutputRecovery => {
                args.count(1, 1)?;
                let (directory, options) = recovery::decode_request(args.get(0))?;
                serde_json::to_value(recovery::plan_brir_outputs(&directory, &options)?)
                    .map_err(|error| internal(error.to_string()))
            }
            IpcMethod::StartOutputRecovery => {
                args.count(1, 1)?;
                let (directory, options) = recovery::decode_request(args.get(0))?;
                started(operations.launch_output_recovery(directory, options)?)
            }
            IpcMethod::DetectSweep | IpcMethod::GenerateSweepSet => {
                let detect = method == IpcMethod::DetectSweep;
                args.count(1, if detect { 2 } else { 1 })?;
                let raw = paths::text(&args, 0, "dir_path")?.unwrap_or_default();
                let dir = brir::validation::measurement_dir(&raw).map_err(|mut error| {
                    error.details = json!({"path":args.get(0)});
                    error
                })?;
                let dir = Path::new(dir);
                if !detect {
                    let files = brir::estimator::generate_sweep_set(dir)?;
                    return Ok(json!({"files":files,"play_path":files.first()}));
                }
                let found = Operations::detect_in(dir)?;
                let mut payload = found.detection.map_or_else(
                    || json!({"found":false,"sidecar":found.sidecar}),
                    |d| d.payload(found.sidecar),
                );
                // The optional second argument asks whether a test signal
                // file fits the recordings the job would read.
                if let Some(check) = test_signal_check_request(args.get(1))? {
                    payload["test_signal"] = json!(Operations::check_in(dir, &check)?);
                }
                Ok(payload)
            }
            IpcMethod::ResolveRecordingPaths => {
                paths::resolve(&args, &operations.recording_sessions())
            }
            IpcMethod::OpenPath => {
                args.count(0, 1)?;
                let raw = match args.optional_string(0, "path")? {
                    None => json!(operations.data_dir.to_string_lossy()),
                    Some(path) => json!(path),
                };
                let target = raw.as_str().map(str::trim).filter(|s| !s.is_empty());
                let target = target
                    .filter(|path| std::path::Path::new(path).is_dir())
                    .ok_or_else(|| {
                        ServiceError::new(
                            ErrorCode::FileNotFound,
                            "Folder does not exist.",
                            json!({"path":raw}),
                            false,
                        )
                    })?;
                operations.host.open_path(target).map_err(internal)?;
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
                operations.host.open_url(url).map_err(internal)?;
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
                Ok(json!({"path":operations.host.select_file(kind)}))
            }
            IpcMethod::SelectDirectory => {
                args.count(0, 0)?;
                Ok(json!({"path":operations.host.select_directory()}))
            }
            IpcMethod::ListDirectory => {
                args.count(0, 1)?;
                browse::list(args.get(0), &operations.host.storage_roots())
            }
            IpcMethod::GetStorageAccess => {
                args.count(0, 0)?;
                Ok(json!({"state":match operations.host.storage_access() {
                    None => "not_required",
                    Some(true) => "granted",
                    Some(false) => "denied",
                }}))
            }
            IpcMethod::RequestStorageAccess => {
                args.count(0, 0)?;
                Ok(json!({"opened":operations.host.request_storage_access().map_err(internal)?}))
            }
            IpcMethod::CheckForUpdates => {
                args.count(0, 0)?;
                operations.release_payload()
            }
            IpcMethod::StartUpdate => {
                args.count(1, 1)?;
                started(operations.launch_update(update::decode(args.get(0))?)?)
            }
            IpcMethod::ApplyPendingUpdate => {
                args.count(0, 0)?;
                operations.apply_pending_update()?;
                Ok(json!({"restarting":true}))
            }
        }
    }
}

fn bootstrap_json(operations: &Operations) -> Result<Value, ServiceError> {
    let boot = operations.bootstrap();
    let mut defaults =
        serde_json::to_value(&boot.brir_defaults).map_err(|error| internal(error.to_string()))?;
    defaults
        .as_object_mut()
        .expect("config is an object")
        .remove("dir_path");
    let layouts = &boot.sweep_layouts;
    let orders = |order: fn(&operations::SweepLayout) -> &Option<Vec<&'static str>>| {
        layouts
            .iter()
            .filter_map(|layout| Some((layout.id.to_owned(), json!(order(layout).as_ref()?))))
            .collect::<serde_json::Map<_, _>>()
    };
    let guided = boot
        .guided
        .iter()
        .map(|setup| {
            let plans = setup
                .plans
                .iter()
                .map(|(target, takes)| ((*target).to_owned(), json!(takes)))
                .collect::<serde_json::Map<_, _>>();
            (
                setup.id.to_owned(),
                json!({"outputs":setup.outputs,"plans":plans}),
            )
        })
        .collect::<serde_json::Map<_, _>>();
    let can = &boot.capabilities;
    Ok(json!({
        "version": boot.version, "platform": boot.platform,
        "install_kind": boot.install_kind.as_str(),
        "brir_defaults": defaults,
        "sweep": {"layouts": layouts.iter().map(|layout| layout.id).collect::<Vec<_>>(),
            "default_fs": boot.sweep_defaults.fs,
            "default_duration": boot.sweep_defaults.duration, "speaker_names": SPEAKER_NAMES.as_slice(),
            "guided": guided,
            "hdmi_orders": orders(|layout| &layout.hdmi_order),
            "track_orders": orders(|layout| &layout.track_order),
            "layout_speakers": layouts.iter()
                .map(|layout| (layout.id.to_owned(), json!(layout.speakers)))
                .collect::<serde_json::Map<_, _>>(),
            "immersive": boot.immersive_layouts.iter().map(|layout| json!({
                "id": layout.id, "name": layout.name, "file_name": layout.file_name,
                "channels": layout.channels.iter().map(|channel| json!({
                    "label": channel.label, "slot": channel.slot
                })).collect::<Vec<_>>()
            })).collect::<Vec<_>>()},
        "capabilities": {"recording":can.recording,"brir":can.brir,"output_recovery":can.output_recovery,
            "recording_cancel":can.recording_cancel,"brir_cancel":can.brir_cancel,"output_recovery_cancel":can.output_recovery_cancel,
            "share_modes":can.share_modes.iter().map(|mode| mode.as_str()).collect::<Vec<_>>()},
        "active_job": operations.jobs.active().as_ref().map(snapshot),
        "ui": operations.settings().payload(),
        "webview_backend": match boot.platform { "windows" => "edgechromium", "darwin" => "cocoa", "android" => "android", _ => "gtk" },
    }))
}

/// The first argument as one of a setting's saved names.
fn choice<T: Copy>(
    args: &Args,
    key: &str,
    title: &str,
    all: &[T],
    name: fn(T) -> &'static str,
) -> Result<T, ServiceError> {
    let value = args.string(0, key, None)?;
    all.iter()
        .copied()
        .find(|choice| name(*choice) == value)
        .ok_or_else(|| {
            let names: Vec<_> = all.iter().map(|choice| name(*choice)).collect();
            let message = format!("{title} must be one of: {}.", names.join(", "));
            operations::unsupported(key, &value, message)
        })
}

fn started(job: JobSnapshot) -> Result<Value, ServiceError> {
    Ok(json!({"job":snapshot(&job)}))
}
fn snapshot(job: &JobSnapshot) -> Value {
    json!({"job_id":job.job_id,"kind":job.kind,"status":job.status,"cancellable":job.cancellable,"result":job.result,"error":job.error})
}
fn internal(message: impl Into<String>) -> ServiceError {
    ServiceError::internal(message)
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
fn test_signal_check_request(value: &Value) -> Result<Option<TestSignalCheck>, ServiceError> {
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
    let test_signal =
        operations::test_signal_path(&text("test_signal")?.unwrap_or_default())?.to_owned();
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
