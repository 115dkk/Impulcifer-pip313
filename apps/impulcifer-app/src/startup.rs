//! Which screen a start of the desktop app shows (ADR 0023, items 2 and 7).
//!
//! The native screen is chosen by the person, never by default. A native screen
//! that ends before its first frame would leave nobody a way back to the
//! setting, so a marker file stands beside the settings from just before the
//! screen starts until the frame is there. A start that finds the marker shows
//! the Tauri screen and puts the setting back.
//!
//! The starting program keeps the marker locked, so that a second start beside
//! it, such as a double click taken twice, is not told from a failure.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

use impulcifer_service::settings::{self, Settings};

const ARGUMENT: &str = "--frontend=";
const NATIVE: &str = "native";
const WEBVIEW: &str = "webview";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frontend {
    Webview,
    Native,
}

/// `ctk`, which 2.x saved, and every name unknown here mean the Tauri screen.
fn named(value: &str) -> Frontend {
    if value == NATIVE {
        Frontend::Native
    } else {
        Frontend::Webview
    }
}

fn choose(argument: Option<&str>, last: LastStart, saved: Option<&str>) -> Frontend {
    match argument {
        Some(value) => named(value),
        None if last == LastStart::Failed => Frontend::Webview,
        None => saved.map_or(Frontend::Webview, named),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LastStart {
    Shown,
    /// Another program is starting the native screen right now.
    Running,
    Failed,
}

/// The marker of a native start that has not shown a frame yet.
pub struct Marker {
    path: PathBuf,
    /// Holds the lock; none while another start owns the marker.
    file: Option<File>,
}

fn marker_path(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name("native-starting")
}

fn last_start(marker: &Path) -> LastStart {
    match File::options().read(true).write(true).open(marker) {
        Err(_) => LastStart::Shown,
        Ok(file) => match file.try_lock() {
            Err(TryLockError::WouldBlock) => LastStart::Running,
            _ => LastStart::Failed,
        },
    }
}

impl Marker {
    fn set(path: PathBuf) -> std::io::Result<Self> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)?;
        let file = match file.try_lock() {
            Err(TryLockError::WouldBlock) => None,
            _ => Some(file),
        };
        Ok(Self { path, file })
    }

    /// The first frame is on the screen.
    pub fn clear(self) {
        if self.file.is_some() {
            forget(&self.path);
        }
    }
}

fn forget(marker: &Path) {
    if let Err(error) = std::fs::remove_file(marker)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("could not remove {}: {error}", marker.display());
    }
}

/// What the start of the desktop app shows.
pub enum Start {
    Native(Marker),
    /// `native_failed`: the native screen was to be shown, but its last start
    /// ended before a frame, and the page says so.
    Webview {
        native_failed: bool,
    },
}

pub fn from_environment() -> Start {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    decide(&arguments, &settings::default_path())
}

fn decide(arguments: &[String], settings_path: &Path) -> Start {
    let argument = arguments
        .iter()
        .rev()
        .find_map(|argument| argument.strip_prefix(ARGUMENT));
    let path = marker_path(settings_path);
    let last = last_start(&path);
    let saved = settings::saved_frontend(settings_path);
    let frontend = choose(argument, last, saved.as_deref());
    let native_failed = last == LastStart::Failed;
    if native_failed && saved.as_deref() == Some(NATIVE) {
        // Tried again without being asked, it would fail at every other start.
        Settings::new(settings_path.to_owned()).set("frontend", WEBVIEW);
    }
    if frontend == Frontend::Native {
        match Marker::set(path.clone()) {
            Ok(marker) => return Start::Native(marker),
            // A failure would go unnoticed, and every start would repeat it.
            Err(error) => eprintln!("could not write {}: {error}", path.display()),
        }
    }
    if native_failed {
        forget(&path);
    }
    Start::Webview { native_failed }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Home(PathBuf);

    impl Home {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "impulcifer-startup-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn settings(&self) -> PathBuf {
            self.0.join("settings.json")
        }

        fn save(&self, frontend: &str) {
            std::fs::write(
                self.settings(),
                format!(r#"{{"frontend":"{frontend}","other":17}}"#),
            )
            .unwrap();
        }

        fn saved(&self) -> serde_json::Value {
            serde_json::from_slice(&std::fs::read(self.settings()).unwrap()).unwrap()
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn is_native(start: &Start) -> bool {
        matches!(start, Start::Native(_))
    }

    #[test]
    fn startup_choice_follows_argument_marker_setting_default() {
        use Frontend::{Native, Webview};
        use LastStart::{Failed, Running, Shown};
        for (argument, last, saved, frontend) in [
            (None, Shown, None, Webview),
            (None, Shown, Some("webview"), Webview),
            (None, Shown, Some("native"), Native),
            // 2.x saved this for CustomTkinter, which 3.x does not have.
            (None, Shown, Some("ctk"), Webview),
            (None, Shown, Some("qt"), Webview),
            (None, Failed, Some("native"), Webview),
            (None, Running, Some("native"), Native),
            (Some("native"), Shown, None, Native),
            (Some("native"), Failed, Some("webview"), Native),
            (Some("webview"), Shown, Some("native"), Webview),
            (Some("ctk"), Shown, Some("native"), Webview),
        ] {
            assert_eq!(
                choose(argument, last, saved),
                frontend,
                "{argument:?} {last:?} {saved:?}"
            );
        }
    }

    #[test]
    fn startup_returns_to_tauri_after_a_native_start_without_a_frame() {
        let home = Home::new();
        home.save("native");
        // The first start ends without a frame: its marker stays, its lock goes.
        assert!(is_native(&decide(&[], &home.settings())));
        // The second one falls back, puts the setting back and forgets the marker.
        assert!(matches!(
            decide(&[], &home.settings()),
            Start::Webview {
                native_failed: true
            }
        ));
        assert_eq!(home.saved()["frontend"], "webview");
        assert_eq!(home.saved()["other"], 17);
        assert!(!marker_path(&home.settings()).exists());
        // Chosen again, it is tried again; a frame clears the marker.
        home.save("native");
        match decide(&[], &home.settings()) {
            Start::Native(marker) => marker.clear(),
            Start::Webview { .. } => panic!("not tried again"),
        }
        assert!(is_native(&decide(&[], &home.settings())));
    }

    #[test]
    fn startup_beside_a_running_native_start_is_no_failure() {
        let home = Home::new();
        home.save("native");
        let first = decide(&[], &home.settings());
        let second = decide(&[], &home.settings());
        assert!(is_native(&first) && is_native(&second));
        assert_eq!(home.saved()["frontend"], "native");
        // The second one's frame says nothing about the first.
        if let Start::Native(marker) = second {
            marker.clear();
        }
        assert!(marker_path(&home.settings()).exists());
        drop(first);
        assert!(!is_native(&decide(&[], &home.settings())));
    }

    #[test]
    fn startup_without_a_marker_file_shows_tauri() {
        let home = Home::new();
        home.save("native");
        std::fs::create_dir(marker_path(&home.settings())).unwrap();
        assert!(!is_native(&decide(&[], &home.settings())));
    }

    #[test]
    fn startup_without_settings_shows_tauri_and_writes_nothing() {
        let home = Home::new();
        assert!(!is_native(&decide(&[], &home.settings())));
        assert_eq!(std::fs::read_dir(&home.0).unwrap().count(), 0);
    }

    #[test]
    fn startup_takes_the_last_frontend_argument() {
        let home = Home::new();
        let arguments = ["--frontend=webview", "x", "--frontend=native"].map(String::from);
        assert!(is_native(&decide(&arguments, &home.settings())));
    }
}
