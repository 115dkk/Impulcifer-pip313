#![forbid(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

//! Tauri 2 shell. One command (`pywebview_api`) forwards positional calls
//! from the injected bridge to `ImpulciferService`; dialogs, open path/url and
//! the title-bar theme live in `TauriHost`, backed by the dialog and opener
//! plugins and the core window API.
//!
//! The desktop executable (`main.rs`) calls [`run`]; Android loads this
//! library and enters the same function (ADR 0020). There the page is
//! `android.html`, there is no recording backend, and what only the platform
//! knows (storage access, volumes, the device) comes from the Kotlin plugin
//! behind `android.rs`.

#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "android", test))]
mod bundled;
#[cfg(not(target_os = "android"))]
mod dialog;
#[cfg(not(target_os = "android"))]
mod paths;
mod smoke;
#[cfg(not(target_os = "android"))]
mod startup;
#[cfg(not(target_os = "android"))]
mod updater;

use std::sync::Arc;

use impulcifer_service::{HostAdapter, ImpulciferService};
use impulcifer_types::ipc::{self, ErrorCode};
use serde_json::{Value, json};
#[cfg(not(target_os = "android"))]
use tauri::Theme;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder, window::Color};
#[cfg(not(target_os = "android"))]
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_opener::OpenerExt;

/// Native file-dialog filters, mirroring 2.x `impulcifer_webview._FILE_DIALOG_FILTERS`.
#[cfg(not(target_os = "android"))]
fn dialog_filters(kind: &str) -> (&'static str, &'static [&'static str]) {
    match kind {
        "text" => ("EQ / CSV files", &["csv", "txt"]),
        "wav" => ("WAV files", &["wav"]),
        "measurement" => ("REW / Dirac Live files", &["mdat", "liveproject"]),
        _ => ("Audio files", &["wav", "mlp", "thd", "truehd"]),
    }
}

#[cfg(not(target_os = "android"))]
fn file_path_to_string(path: FilePath) -> String {
    match path {
        FilePath::Path(path) => path.to_string_lossy().into_owned(),
        FilePath::Url(url) => url.to_string(),
    }
}

/// Maps the persisted UI theme name (2.x vocabulary: "dark", "light", "system")
/// to a native window theme; "system" follows the OS.
#[cfg(not(target_os = "android"))]
fn theme_from_name(name: &str) -> Option<Theme> {
    match name {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None,
    }
}

/// The OS colour preference, as far as the platform reports it.
#[cfg(not(target_os = "android"))]
fn system_is_dark() -> bool {
    matches!(dark_light::detect(), Ok(dark_light::Mode::Dark))
}

/// Resolves the saved theme name to the theme the page will actually show:
/// "system" follows the OS preference, exactly as ui/core.js resolves
/// `prefers-color-scheme` (an unspecified OS answer is light, the browser default).
fn effective_theme(setting: &str, system_is_dark: bool) -> &'static str {
    match setting {
        "dark" => "dark",
        "light" => "light",
        _ if system_is_dark => "dark",
        _ => "light",
    }
}

#[cfg(any(not(target_os = "android"), test))]
const STABLE_FEED: &str =
    "https://github.com/115dkk/Impulcifer-pip313/releases/latest/download/latest.json";
#[cfg(any(not(target_os = "android"), test))]
const PRERELEASE_FEED: &str =
    "https://github.com/115dkk/Impulcifer-pip313/releases/download/updater-3x-pre/latest.json";

/// Tauri updater endpoints for this build: a prerelease install reads the rolling
/// prerelease feed first (GitHub's `/releases/latest` never resolves a
/// prerelease, so alpha-to-alpha updates would be invisible), a stable install
/// reads the stable feed only.
#[cfg(any(not(target_os = "android"), test))]
pub(crate) fn updater_endpoints(version: &str) -> Vec<&'static str> {
    if impulcifer_service::update::check::is_prerelease(version) {
        vec![PRERELEASE_FEED, STABLE_FEED]
    } else {
        vec![STABLE_FEED]
    }
}

/// The Pulse `--bg-0` tokens of ui/styles.css, painted as the window's
/// own background so the pre-load flash matches the page (2.x
/// `_WINDOW_BACKGROUNDS`). `theme` is the resolved theme (see `effective_theme`).
fn window_background(theme: &str) -> Color {
    if theme == "light" {
        Color(0xf3, 0xf5, 0xf7, 255)
    } else {
        Color(0x10, 0x12, 0x14, 255)
    }
}

struct TauriHost {
    app: AppHandle,
    #[cfg(not(target_os = "android"))]
    update: updater::StagedUpdate,
}

/// The name people know the page's engine by.
fn webview_engine() -> &'static str {
    match std::env::consts::OS {
        "windows" => "WebView2",
        "macos" => "WKWebView",
        "android" => "Android System WebView",
        _ => "WebKitGTK",
    }
}

impl HostAdapter for TauriHost {
    fn shell_info(&self) -> serde_json::Map<String, Value> {
        let mut info = serde_json::Map::from_iter([(
            "shell".into(),
            json!(format!("Tauri {}", tauri::VERSION)),
        )]);
        if let Ok(version) = tauri::webview_version() {
            info.insert(
                "webview".into(),
                json!(format!("{} {version}", webview_engine())),
            );
        }
        info
    }

    #[cfg(not(target_os = "android"))]
    fn download_update(
        &self,
        latest_version: &str,
        progress: &(dyn Fn(f64, &str) + Sync),
    ) -> Result<(), String> {
        self.update.download(&self.app, latest_version, progress)
    }

    #[cfg(not(target_os = "android"))]
    fn apply_staged_update(&self) -> Result<(), String> {
        self.update.apply(&self.app)
    }

    #[cfg(not(target_os = "android"))]
    fn select_file(&self, kind: &str) -> Option<String> {
        let (name, extensions) = dialog_filters(kind);
        self.app
            .dialog()
            .file()
            .add_filter(name, extensions)
            .add_filter("All files", &["*"])
            .blocking_pick_file()
            .map(file_path_to_string)
    }

    #[cfg(not(target_os = "android"))]
    fn select_directory(&self) -> Option<String> {
        self.app
            .dialog()
            .file()
            .blocking_pick_folder()
            .map(file_path_to_string)
    }

    // Android's page browses folders itself (`list_directory`): the system
    // picker hands out content URIs, and the service works on paths (ADR 0020).
    #[cfg(target_os = "android")]
    fn select_file(&self, _kind: &str) -> Option<String> {
        None
    }

    #[cfg(target_os = "android")]
    fn select_directory(&self) -> Option<String> {
        None
    }

    #[cfg(not(target_os = "android"))]
    fn open_path(&self, path: &str) -> Result<(), String> {
        self.app
            .opener()
            .open_path(path, None::<&str>)
            .map_err(|err| err.to_string())
    }

    #[cfg(target_os = "android")]
    fn open_path(&self, path: &str) -> Result<(), String> {
        android::bridge(&self.app).open_folder(path)
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        self.app
            .opener()
            .open_url(url, None::<&str>)
            .map_err(|err| err.to_string())
    }

    #[cfg(not(target_os = "android"))]
    fn apply_title_theme(&self, theme: &str) {
        if let Some(window) = self.app.get_webview_window("main") {
            let _ = window.set_theme(theme_from_name(theme));
        }
    }

    #[cfg(target_os = "android")]
    fn apply_title_theme(&self, theme: &str) {
        android::bridge(&self.app).apply_theme(theme);
    }

    #[cfg(target_os = "android")]
    fn platform_info(&self) -> serde_json::Map<String, Value> {
        android::bridge(&self.app).platform_info()
    }

    #[cfg(target_os = "android")]
    fn storage_access(&self) -> Option<bool> {
        Some(android::bridge(&self.app).storage_access())
    }

    #[cfg(target_os = "android")]
    fn request_storage_access(&self) -> Result<bool, String> {
        android::bridge(&self.app).request_storage_access()
    }

    #[cfg(target_os = "android")]
    fn storage_roots(&self) -> Vec<impulcifer_service::StorageRoot> {
        android::bridge(&self.app).storage_roots()
    }
}

struct AppState {
    service: Arc<ImpulciferService>,
    smoke: Option<Arc<smoke::SmokeConfig>>,
}

/// The single IPC entry point. It is `async` so Tauri runs it off the main
/// thread; the service call (which may open a blocking native dialog) runs on
/// the blocking pool. The command never rejects: failures become envelopes.
#[tauri::command]
async fn pywebview_api(
    state: State<'_, AppState>,
    method: String,
    args: Vec<Value>,
) -> Result<Value, String> {
    let service = Arc::clone(&state.service);
    let smoke = state.smoke.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        smoke::dispatch(smoke.as_deref(), &method, args, |method, args| {
            service.call(method, args)
        })
    })
    .await;
    Ok(outcome.unwrap_or_else(|err| {
        ipc::error(
            ErrorCode::InternalError,
            format!("command worker failed: {err}"),
            json!({}),
            false,
        )
    }))
}

const BRIDGE_JS: &str = include_str!("bridge.js");

/// The page each platform opens: the desktop's two skins, or the screen made
/// for a phone (ADR 0020).
const PAGE: &str = if cfg!(target_os = "android") {
    "android.html"
} else {
    "index.html"
};

/// Where the settings file and the bundled data live, and the service built
/// on them.
#[cfg(not(target_os = "android"))]
fn build_service(app: &tauri::App, host: TauriHost) -> ImpulciferService {
    let data_dir = paths::bundled_data_dir(
        app.path().resource_dir().ok(),
        std::env::var_os("IMPULCIFER_DATA_DIR").is_some(),
    )
    .unwrap_or_else(impulcifer_service::default_data_dir);
    ImpulciferService::with_dependencies(
        Box::new(host),
        impulcifer_service::settings::default_path(),
        impulcifer_audio_io::default_backend(),
        impulcifer_jobs::registry::JobRegistry::new(),
        data_dir,
    )
}

/// An Android app has no home directory and its package holds no files the
/// service could open by path: the settings go to the app's own config
/// folder, and the bundled data is written out to its data folder.
#[cfg(target_os = "android")]
fn build_service(app: &tauri::App, host: TauriHost) -> ImpulciferService {
    let (settings_path, data_dir) = android::private_paths(app);
    if let Err(error) = bundled::install(&data_dir, android::BUNDLED_DATA) {
        // The default test signal is then missing; a job that needs it says so.
        eprintln!(
            "could not write the bundled data to {}: {error}",
            data_dir.display()
        );
    }
    ImpulciferService::with_dependencies(
        Box::new(host),
        settings_path,
        impulcifer_audio_io::default_backend(),
        impulcifer_jobs::registry::JobRegistry::new(),
        data_dir,
    )
}

/// Runs the app: the Tauri shell, or the native screen where the person chose it
/// (ADR 0023). On Android this is the entry point the activity calls.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(windows)]
    velopack::VelopackApp::build().run();
    #[cfg(not(target_os = "android"))]
    let native_failed = match startup::from_environment() {
        startup::Start::Native(marker) => {
            return impulcifer_native::run(|| marker.clear());
        }
        startup::Start::Webview { native_failed } => native_failed,
    };
    let smoke = smoke::SmokeConfig::from_environment()
        .expect("invalid smoke startup configuration")
        .map(Arc::new);
    let builder = tauri::Builder::default();
    // Windows installs use only Velopack, never the Tauri updater.
    // The endpoints are chosen per build in updater.rs (UpdaterBuilder::endpoints).
    #[cfg(not(any(windows, target_os = "android")))]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(not(target_os = "android"))]
    let builder = builder.plugin(dialog::NativeDialogs::new());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android::plugin());
    builder
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![pywebview_api])
        .setup(move |app| {
            let host = TauriHost {
                app: app.handle().clone(),
                #[cfg(not(target_os = "android"))]
                update: updater::StagedUpdate::default(),
            };
            app.manage(AppState {
                service: Arc::new(build_service(app, host)),
                smoke: smoke.clone(),
            });
            // Read the persisted theme before the window exists: the native
            // title bar and the pre-load background must match the page from
            // the first frame. 2.x applied its DWM dark-title-bar workaround
            // before show and painted the window with the Pulse background.
            let setting = app.state::<AppState>().service.call("get_ui_settings", Vec::new())
                ["data"]["theme"]
                .as_str()
                .unwrap_or("dark")
                .to_owned();
            // "system" is resolved against the OS here so the pre-load background
            // matches the page on a light OS too; the native title bar keeps
            // following the OS on its own (theme None).
            #[cfg(not(target_os = "android"))]
            let system_is_dark = system_is_dark();
            #[cfg(target_os = "android")]
            let system_is_dark = android::bridge(app.handle()).system_is_dark();
            let theme = effective_theme(&setting, system_is_dark);
            let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App(PAGE.into()))
                .background_color(window_background(theme));
            #[cfg(not(target_os = "android"))]
            let mut builder = builder
                .theme(theme_from_name(&setting))
                .title("Impulcifer")
                .inner_size(1180.0, 820.0)
                .devtools(cfg!(debug_assertions) || smoke.is_some());
            #[cfg(target_os = "android")]
            let mut builder = builder;
            if let Some(config) = smoke.as_deref() {
                builder = builder.initialization_script(include_str!("smoke-observer.js"));
                #[cfg(not(target_os = "android"))]
                if let Some(directory) = &config.data_directory {
                    builder = builder.data_directory(directory.clone());
                }
                #[cfg(windows)]
                if let Some(port) = config.cdp_port {
                    builder = builder.additional_browser_args(&format!(
                        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port={port}"
                    ));
                }
                #[cfg(target_os = "android")]
                let _ = config;
            }
            builder = builder.initialization_script(BRIDGE_JS);
            #[cfg(not(target_os = "android"))]
            if native_failed {
                builder = builder
                    .initialization_script("window.__impulciferNativeFailed = true;");
            }
            if let Some(driver) = smoke.as_ref().and_then(|config| config.driver.as_ref()) {
                builder = builder.initialization_script(driver);
            }
            let window = builder.build()?;
            // The builder already applied the theme; repeat it on the live
            // window for runtimes that only honour it after creation. Later
            // `set_theme` IPC calls go through TauriHost.
            if smoke.is_some() {
                eprintln!("app smoke: settings loaded, applying theme");
            }
            #[cfg(not(target_os = "android"))]
            let _ = window.set_theme(theme_from_name(&setting));
            // Android has no title bar: the system bars and the area behind
            // them take the page's background instead.
            #[cfg(target_os = "android")]
            {
                let _ = window;
                android::bridge(app.handle()).apply_theme(&setting);
            }
            if smoke.is_some() {
                eprintln!("app smoke: setup completed");
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Impulcifer");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prerelease_installs_read_the_rolling_feed_first() {
        assert_eq!(
            updater_endpoints("3.0.0-alpha.0"),
            vec![PRERELEASE_FEED, STABLE_FEED]
        );
        assert_eq!(updater_endpoints("3.0.0"), vec![STABLE_FEED]);
        for endpoint in [PRERELEASE_FEED, STABLE_FEED] {
            assert!(endpoint.starts_with("https://github.com/115dkk/Impulcifer-pip313/releases/"));
            assert!(endpoint.ends_with("/latest.json"));
            let _: tauri::Url = endpoint.parse().unwrap();
        }
    }

    #[test]
    fn system_theme_resolves_to_the_os_preference() {
        assert_eq!(effective_theme("dark", false), "dark");
        assert_eq!(effective_theme("light", true), "light");
        assert_eq!(effective_theme("system", true), "dark");
        // An OS that reports light, or no preference at all, shows the light page.
        assert_eq!(effective_theme("system", false), "light");
        assert_eq!(window_background("light"), Color(0xf3, 0xf5, 0xf7, 255));
        assert_eq!(window_background("dark"), Color(0x10, 0x12, 0x14, 255));
    }
}
