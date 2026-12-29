#![forbid(unsafe_code)]

//! The native screen with audio devices that exist nowhere, to see the recording
//! page at work without playing a sound:
//! `cargo run -p impulcifer-native --example stand_in`. Its settings are those of
//! the home folder, so give it another one to leave your own alone.

#[cfg(not(target_os = "android"))]
mod backend;

fn main() {
    #[cfg(not(target_os = "android"))]
    impulcifer_native::run_on(|host| {
        let mut devices = backend::StandIn::new(1.0);
        // As long as a bad driver takes: the window has to go on meanwhile.
        devices.listing = std::time::Duration::from_secs(3);
        impulcifer_service::ImpulciferService::with_dependencies(
            host,
            impulcifer_service::settings::default_path(),
            Box::new(devices),
            impulcifer_jobs::registry::JobRegistry::new(),
            impulcifer_service::default_data_dir(),
        )
    });
}
