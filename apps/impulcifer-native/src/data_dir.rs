//! The folder of the bundled data, found where Tauri's bundler puts it
//! (`tauri_utils::platform::resource_dir`) without starting Tauri: both screens
//! run from the same installation.
#![allow(
    clippy::disallowed_methods,
    reason = "called once, beside the window, before it opens"
)]

use std::path::{Path, PathBuf};

/// `productName` of tauri.conf.json, which names the folder on Linux.
const PRODUCT: &str = "Impulcifer";

pub fn find() -> PathBuf {
    if std::env::var_os("IMPULCIFER_DATA_DIR").is_none()
        && let Ok(executable) = std::env::current_exe()
        && let Some(found) = bundled(
            std::env::consts::OS,
            &executable,
            std::env::var_os("APPDIR").map(PathBuf::from).as_deref(),
        )
        .into_iter()
        .find(|folder| folder.is_dir())
    {
        // `..` in the way would show in the paths the person reads.
        return found.canonicalize().unwrap_or(found);
    }
    impulcifer_service::default_data_dir()
}

/// Where the data can lie beside an executable, the likeliest first.
fn bundled(os: &str, executable: &Path, appdir: Option<&Path>) -> Vec<PathBuf> {
    let Some(beside) = executable.parent() else {
        return Vec::new();
    };
    let folders = match os {
        "windows" => vec![beside.to_owned()],
        "macos" => vec![beside.join("../Resources"), beside.to_owned()],
        _ => {
            let library = Path::new("lib").join(PRODUCT);
            let mut folders = vec![beside.join("..").join(&library)];
            folders.extend(appdir.map(|appdir| appdir.join("usr").join(&library)));
            folders.push(Path::new("/usr").join(&library));
            folders.push(beside.to_owned());
            folders
        }
    };
    folders
        .into_iter()
        .map(|folder| folder.join("data"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lays out an installation and finds its data as `find` does.
    fn found(os: &str, executable: &str, data: &str, appdir: Option<&str>) -> bool {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join(data);
        std::fs::create_dir_all(&data).unwrap();
        let executable = root.path().join(executable);
        std::fs::create_dir_all(executable.parent().unwrap()).unwrap();
        let appdir = appdir.map(|appdir| root.path().join(appdir));
        bundled(os, &executable, appdir.as_deref())
            .into_iter()
            .find(|folder| folder.is_dir())
            .is_some_and(|folder| folder.canonicalize().unwrap() == data.canonicalize().unwrap())
    }

    #[test]
    fn bundled_data_is_found_on_each_system() {
        assert!(found("windows", "current/app.exe", "current/data", None));
        let bundle = "Impulcifer.app/Contents";
        assert!(found(
            "macos",
            &format!("{bundle}/MacOS/app"),
            &format!("{bundle}/Resources/data"),
            None
        ));
        let library = "mount/usr/lib/Impulcifer/data";
        assert!(found("linux", "mount/usr/bin/app", library, Some("mount")));
        assert!(found("linux", "elsewhere/app", library, Some("mount")));
        assert!(!found("linux", "elsewhere/app", library, None));
    }
}
