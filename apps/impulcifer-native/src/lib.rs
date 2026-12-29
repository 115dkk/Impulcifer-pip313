#![forbid(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]
#![cfg(not(target_os = "android"))]

//! The native screen on GPUI (ADR 0023). The screens ask `Desk` alone, and
//! `Desk` calls the service away from the thread that draws the window.

use gpui_kit::component::label::Label;
use gpui_kit::*;

struct Shell;

impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(Label::new("Impulcifer"))
    }
}

/// Runs the native screen until its window is closed.
pub fn run() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx: &mut App| {
            gpui_kit::init(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Shell)).detach();
        });
}
