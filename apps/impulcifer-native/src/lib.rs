#![forbid(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]
#![cfg(not(target_os = "android"))]

//! The native screen on GPUI (ADR 0023). The screens ask `Desk` alone, and
//! `Desk` calls the service away from the thread that draws the window.

use gpui_kit::component::label::Label;
use gpui_kit::*;

/// The window of the 2.x CustomTkinter screen (`gui/constants.py`), whose
/// layout this screen follows.
const WINDOW: Size<Pixels> = Size {
    width: px(1000.0),
    height: px(700.0),
};

struct Shell;

impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(Label::new("Impulcifer"))
    }
}

/// Runs the native screen until its window is closed. `on_shown` is called once
/// the first frame is there, and never when the screen could not be opened.
pub fn run(on_shown: impl FnOnce() + 'static) {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx: &mut App| {
            // Without a display GPUI on Linux opens windows that nobody sees.
            if cfg!(target_os = "linux") && cx.graphical_environment().is_none() {
                eprintln!("the native screen found no display");
                return cx.quit();
            }
            gpui_kit::init(cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, WINDOW, cx))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Impulcifer".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let opening = gpui_kit::open_window(options, cx, move |window, cx| {
                window.on_next_frame(|_, _| on_shown());
                cx.new(|_| Shell)
            });
            cx.spawn(async move |cx| {
                if let Err(error) = opening.await {
                    eprintln!("the native screen could not be opened: {error:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}
