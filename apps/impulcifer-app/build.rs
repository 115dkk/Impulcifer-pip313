#![forbid(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

fn main() {
    // The Windows manifest comes with GPUI (vendor/gpui/resources/windows): it
    // reaches every program that links the native screen, the unit tests of this
    // library among them. The dialogs the shell links exist only in version 6 of
    // the common controls, which it asks for, so a program without it ends before
    // `main` (STATUS_ENTRYPOINT_NOT_FOUND, rust.yml run 43683166685). A program
    // with two manifests does not link, so tauri-build leaves its own out.
    let attributes = tauri_build::Attributes::new()
        .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
    if let Err(error) = tauri_build::try_build(attributes) {
        panic!("{error:#}");
    }
}
