#![forbid(unsafe_code)]

pub mod check;
pub mod install_kind;
mod legacy;
#[cfg(windows)]
pub mod velopack;

use crate::{HostAdapter, args, recording::request::optional_string};
use impulcifer_jobs::registry::{JobContext, JobFailure};
use impulcifer_types::{error::ServiceError, ipc::ErrorCode};
use install_kind::InstallKind;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const RELEASES_URL: &str =
    "https://github.com/115dkk/Impulcifer-pip313/releases/latest/download";
pub const LATEST_ENDPOINT: &str =
    "https://api.github.com/repos/115dkk/Impulcifer-pip313/releases/latest";
/// The release list a prerelease install reads (`/releases/latest` never
/// resolves a prerelease); thirty entries cover every 3.x release so far
/// plus the 2.x releases published after it.
pub const RELEASES_ENDPOINT: &str =
    "https://api.github.com/repos/115dkk/Impulcifer-pip313/releases?per_page=30";

#[derive(Clone)]
pub struct UpdateOptions {
    pub install_kind: InstallKind,
    pub platform: String,
    pub current_version: String,
    pub latest_endpoint: String,
    pub releases_endpoint: String,
    pub releases_url: String,
    pub timeout: Duration,
    pub download_root: PathBuf,
    pub appimage: Option<PathBuf>,
    pub velopack_root: Option<PathBuf>,
}

impl Default for UpdateOptions {
    fn default() -> Self {
        let platform = crate::platform().to_owned();
        let executable = std::env::current_exe().unwrap_or_default();
        let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from);
        Self {
            install_kind: install_kind::detect(&platform, &executable, appimage.as_deref()),
            platform,
            current_version: env!("CARGO_PKG_VERSION").into(),
            latest_endpoint: LATEST_ENDPOINT.into(),
            releases_endpoint: RELEASES_ENDPOINT.into(),
            releases_url: RELEASES_URL.into(),
            timeout: Duration::from_secs(10),
            download_root: std::env::temp_dir().join("impulcifer_updates"),
            appimage,
            velopack_root: None,
        }
    }
}

impl UpdateOptions {
    fn agent(&self) -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_global(Some(self.timeout))
            .build()
            .new_agent()
    }

    fn download_agent(&self) -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_global(None)
            .timeout_resolve(Some(self.timeout))
            .timeout_connect(Some(self.timeout))
            .timeout_recv_response(Some(self.timeout))
            .timeout_recv_body(None)
            .build()
            .new_agent()
    }
}

/// The release to install: `latest_version` and `download_url` of a
/// [`check::UpdateInfo`]. An empty link is allowed where the install kind does
/// not need one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub latest_version: String,
    pub download_url: String,
}

impl Request {
    pub(crate) fn validated(self) -> Result<Self, ServiceError> {
        let latest_version = self.latest_version.trim();
        if latest_version.is_empty() {
            return Err(args::invalid("latest_version is required."));
        }
        Ok(Self {
            latest_version: latest_version.to_owned(),
            download_url: self.download_url.trim().to_owned(),
        })
    }
}

pub fn validate(request: &Value) -> Result<Request, Value> {
    decode(request).map_err(|error| error.envelope())
}

pub(crate) fn decode(request: &Value) -> Result<Request, ServiceError> {
    if !request.is_object() {
        return Err(args::invalid("Request must be an object."));
    }
    Request {
        latest_version: optional_string(&request["latest_version"]).unwrap_or_default(),
        download_url: optional_string(&request["download_url"]).unwrap_or_default(),
    }
    .validated()
}

type Apply = Box<dyn FnOnce() -> Result<(), String> + Send>;
#[derive(Default)]
pub(crate) struct UpdateState {
    pending: Mutex<Option<Apply>>,
}

impl UpdateState {
    pub fn run(
        &self,
        request: Request,
        options: &UpdateOptions,
        host: Arc<dyn HostAdapter>,
        ctx: &JobContext,
    ) -> Result<Value, JobFailure> {
        let progress = |value: f64, message: &str| ctx.progress(value, json!({"message":message}));
        let outcome = (|| -> Result<(Value, Option<Apply>), String> {
            match options.install_kind {
                InstallKind::Tauri => {
                    progress(0.1, "update_downloading");
                    host.download_update(&request.latest_version, &progress)?;
                    progress(0.8, "update_installing");
                    Ok((
                        restart_result(),
                        Some(Box::new(move || host.apply_staged_update())),
                    ))
                }
                InstallKind::Apk => {
                    let prefix = options.releases_url
                        .strip_suffix("latest/download")
                        .unwrap_or(&options.releases_url);
                    if prefix.is_empty()
                        || !request.download_url.starts_with(prefix)
                        || !request.download_url.ends_with(".apk")
                    {
                        return Err("The update link is not a release of this app.".into());
                    }
                    host.open_url(&request.download_url)?;
                    Ok((json!({
                        "status_key":"update_apk_status", "status_default":"Opening download link…",
                        "title_key":"update_apk_title", "title_default":"Download link opened",
                        "message_key":"update_apk_message",
                        "message_default":"Download the new APK in your browser, then open it to install the update.",
                        "progress":1.0, "requires_restart":false,
                    }), None))
                }
                #[cfg(windows)]
                InstallKind::Velopack => {
                    let apply = velopack::download(options, &progress)?;
                    Ok((restart_result(), Some(apply)))
                }
                _ => {
                    legacy::execute(&request, options, &*host, &progress)?;
                    Ok((legacy_result(), None))
                }
            }
        })()
        .map_err(failure)?;
        *self.pending.lock().unwrap_or_else(|p| p.into_inner()) = outcome.1;
        Ok(outcome.0)
    }

    pub fn apply(&self) -> Result<(), ServiceError> {
        let apply = self
            .pending
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
            .ok_or_else(|| args::invalid("No staged update to apply."))?;
        apply().map_err(failure)
    }
}

fn failure(message: String) -> ServiceError {
    ServiceError::new(ErrorCode::UpdateFailed, message, json!({}), true)
}

pub fn restart_result() -> Value {
    json!({
        "status_key":"update_installing", "status_default":"Applying update...",
        "title_key":"update_ready_title", "title_default":"Update Ready",
        "message_key":"update_restart_message",
        "message_default":"The application will close to apply the update.\nIt will restart automatically in a few seconds.",
        "progress":0.9, "requires_restart":true,
    })
}

pub fn legacy_result() -> Value {
    json!({
        "status_key":"update_opening_installer", "status_default":"Opening installer...",
        "title_key":"update_manual_title", "title_default":"Installer Opened",
        "message_key":"update_manual_complete",
        "message_default":"Please follow the installer prompts to complete the update.",
        "progress":1.0, "requires_restart":false,
    })
}
