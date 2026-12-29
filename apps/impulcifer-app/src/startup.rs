//! Which screen a start of the desktop app shows (ADR 0023, items 2 and 7).
//!
//! The native screen is chosen by the person, never by default. A native screen
//! that ends before its first frame would leave nobody a way back to the
//! setting, so a marker file stands beside the settings from just before the
//! screen starts until the frame is there. A start that finds the marker shows
//! the Tauri screen and puts the setting back.

use std::path::{Path, PathBuf};

use impulcifer_service::settings::{self, Settings};

const ARGUMENT: &str = "--frontend=";
const NATIVE: &str = "native";
const WEBVIEW: &str = "webview";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frontend {
    Webview,
    Native,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Choice {
    frontend: Frontend,
    /// The last native start ended before its first frame.
    native_failed: bool,
}

/// `ctk`, which 2.x saved, and every name unknown here mean the Tauri screen.
fn named(value: &str) -> Frontend {
    if value == NATIVE {
        Frontend::Native
    } else {
        Frontend::Webview
    }
}

fn choose(argument: Option<&str>, marker_left: bool, saved: Option<&str>) -> Choice {
    let frontend = match argument {
        Some(value) => named(value),
        None if marker_left => Frontend::Webview,
        None => saved.map_or(Frontend::Webview, named),
    };
    Choice {
        frontend,
        native_failed: marker_left,
    }
}

/// The marker of a native start that has not shown a frame yet.
pub struct Marker(PathBuf);

impl Marker {
    fn beside(settings_path: &Path) -> Self {
        Self(settings_path.with_file_name("native-starting"))
    }

    fn set(&self) {
        // Without the marker a failed start is not noticed; the start itself
        // is as good as with it.
        let written = self
            .0
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&self.0, []));
        if let Err(error) = written {
            eprintln!("could not write {}: {error}", self.0.display());
        }
    }

    /// The first frame is on the screen.
    pub fn clear(self) {
        if let Err(error) = std::fs::remove_file(&self.0)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("could not remove {}: {error}", self.0.display());
        }
    }
}

/// The marker of the native start to make, or `None` for the Tauri screen.
pub fn native_start() -> Option<Marker> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    decide(&arguments, &settings::default_path())
}

fn decide(arguments: &[String], settings_path: &Path) -> Option<Marker> {
    let argument = arguments
        .iter()
        .rev()
        .find_map(|argument| argument.strip_prefix(ARGUMENT));
    let marker = Marker::beside(settings_path);
    let saved = settings::saved_frontend(settings_path);
    let choice = choose(argument, marker.0.exists(), saved.as_deref());
    if choice.native_failed && saved.as_deref() == Some(NATIVE) {
        // Tried again without being asked, it would fail at every other start.
        Settings::new(settings_path.to_owned()).set("frontend", WEBVIEW);
    }
    match choice.frontend {
        Frontend::Native => {
            marker.set();
            Some(marker)
        }
        Frontend::Webview => {
            marker.clear();
            None
        }
    }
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

    #[test]
    fn startup_choice_follows_argument_marker_setting_default() {
        use Frontend::{Native, Webview};
        for (argument, marker, saved, frontend) in [
            (None, false, None, Webview),
            (None, false, Some("webview"), Webview),
            (None, false, Some("native"), Native),
            // 2.x saved this for CustomTkinter, which 3.x does not have.
            (None, false, Some("ctk"), Webview),
            (None, false, Some("qt"), Webview),
            (None, true, Some("native"), Webview),
            (Some("native"), false, None, Native),
            (Some("native"), true, Some("webview"), Native),
            (Some("webview"), false, Some("native"), Webview),
            (Some("ctk"), false, Some("native"), Webview),
        ] {
            assert_eq!(
                choose(argument, marker, saved),
                Choice {
                    frontend,
                    native_failed: marker
                },
                "{argument:?} {marker} {saved:?}"
            );
        }
    }

    #[test]
    fn startup_returns_to_tauri_after_a_native_start_without_a_frame() {
        let home = Home::new();
        home.save("native");
        // The first start shows no frame: its marker stays.
        assert!(decide(&[], &home.settings()).is_some());
        // The second one falls back, puts the setting back and forgets the marker.
        assert!(decide(&[], &home.settings()).is_none());
        assert_eq!(home.saved()["frontend"], "webview");
        assert_eq!(home.saved()["other"], 17);
        assert!(!Marker::beside(&home.settings()).0.exists());
        // Chosen again, it is tried again; a frame clears the marker.
        home.save("native");
        decide(&[], &home.settings()).unwrap().clear();
        assert!(decide(&[], &home.settings()).is_some());
    }

    #[test]
    fn startup_without_settings_shows_tauri_and_writes_nothing() {
        let home = Home::new();
        assert!(decide(&[], &home.settings()).is_none());
        assert_eq!(std::fs::read_dir(&home.0).unwrap().count(), 0);
    }

    #[test]
    fn startup_takes_the_last_frontend_argument() {
        let home = Home::new();
        let arguments = ["--frontend=webview", "x", "--frontend=native"].map(String::from);
        assert!(decide(&arguments, &home.settings()).is_some());
    }
}
