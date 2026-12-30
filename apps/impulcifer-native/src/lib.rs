#![forbid(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]
#![cfg(not(target_os = "android"))]

//! The native screen on GPUI (ADR 0024). `desk` is the only way to the service
//! and works beside the thread that draws; `shell` holds the pages, `skins`
//! arranges what they are made of, and `sheet` is the dialog of a job.

mod confirm;
mod data_dir;
mod desk;
mod form;
mod jobs;
mod measured;
mod options;
mod pages;
mod problem;
mod report;
mod sheet;
mod shell;
mod skins;
mod strings;
#[cfg(test)]
mod tests;
mod theme;
mod updates;
mod widgets;

use std::borrow::Cow;
use std::sync::Arc;

use gpui_kit::base::{Root, RootPlugin};
use gpui_kit::component::TitleBar;
use gpui_kit::*;
use impulcifer_service::{HostAdapter, ImpulciferService};

use desk::{Bootstrap, Desk, Errands, Preferences};
use shell::{Quit, Shell};
use strings::Strings;

/// The window of the 2.x CustomTkinter screen (`gui/constants.py`), whose
/// layout this screen follows.
const WINDOW: Size<Pixels> = Size {
    width: px(1000.0),
    height: px(700.0),
};
const SMALLEST_WINDOW: Size<Pixels> = Size {
    width: px(800.0),
    height: px(560.0),
};

gpui_kit::assets::icon_assets!(
    PageIcons,
    [
        SlidersHorizontal,
        RotateCcw,
        X,
        RefreshCw,
        CircleCheck,
        CircleX
    ]
);

/// The icons the Kit's own controls use, and those of the pages.
struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match PageIcons.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

/// Runs the native screen until its window is closed. `on_shown` is called once
/// a frame has been presented, and never when the screen could not be opened.
pub fn run(on_shown: impl FnOnce() + 'static) {
    start(Desk::open, on_shown);
}

/// The screen on a service of the caller's: with stand-in devices, say.
#[doc(hidden)]
pub fn run_on(service: impl FnOnce(Box<dyn HostAdapter>) -> ImpulciferService + Send + 'static) {
    start(|| Desk::over(service), || {});
}

fn start(
    open: impl FnOnce() -> (Desk, Errands) + Send + 'static,
    on_shown: impl FnOnce() + 'static,
) {
    gpui_kit::application()
        .with_assets(Icons)
        .run(|cx: &mut App| {
            // Without a display GPUI on Linux opens windows that nobody sees.
            if cfg!(target_os = "linux") && cx.graphical_environment().is_none() {
                eprintln!("the native screen found no display");
                return cx.quit();
            }
            set_up(cx);
            cx.set_quit_mode(QuitMode::LastWindowClosed);
            cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
            // The first frame stands in the language and the colours that were
            // saved, so the window waits for them.
            let opened = cx.background_spawn(async move { open() });
            cx.spawn(async move |cx| {
                let (desk, errands) = opened.await;
                if let Err(error) = show(desk, errands, on_shown, cx).await {
                    eprintln!("the native screen could not be opened: {error}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}

/// What the app needs before its first window.
fn set_up(cx: &mut App) {
    gpui_kit::init(cx);
    theme::load_fonts(cx);
    Root::register_plugin::<WindowText>(cx, |_, _| WindowText);
}

/// Starts the desk and sets the words and the colours the first frame needs.
async fn get_ready(
    desk: &Desk,
    errands: Errands,
    cx: &mut AsyncApp,
) -> Result<(Bootstrap, Preferences), String> {
    cx.update(|cx| desk.attend(errands, cx));
    let (boot, language) = cx
        .update(|cx| desk.bootstrap(cx))
        .answer()
        .await
        .map_err(|error| error.message)?;
    let preferences = language.preferences;
    cx.update(|cx| {
        let dark = theme::is_dark(preferences.theme, cx.window_appearance());
        cx.set_global(Strings(Arc::new(language.words)));
        shell::set_menus(cx);
        theme::apply(dark, preferences.skin, &preferences.language, cx);
    });
    Ok((boot, preferences))
}

async fn show(
    desk: Desk,
    errands: Errands,
    on_shown: impl FnOnce() + 'static,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let (boot, preferences) = get_ready(&desk, errands, cx).await?;
    let opening = cx.update(|cx| {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, WINDOW, cx))),
            window_min_size: Some(SMALLEST_WINDOW),
            titlebar: Some(TitlebarOptions {
                title: Some("Impulcifer".into()),
                ..TitleBar::title_bar_options()
            }),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            // Callbacks run before their frame is drawn and presented. A second
            // one asked for by the first keeps GPUI asking for frames, so it runs
            // after the first frame has been presented.
            window.on_next_frame(|window, _| window.on_next_frame(|_, _| on_shown()));
            let shell = cx.new(|cx| Shell::new(desk, boot, preferences, window, cx));
            shell.update(cx, |shell, cx| shell.look_for_updates(window, cx));
            shell
        })
    });
    opening.await.map_err(|error| format!("{error:#}"))?;
    Ok(())
}

/// The text of the whole window, its menus and dialogs included: the font's
/// family is the Kit theme's, the rest is set here.
struct WindowText;

impl Render for WindowText {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

impl RootPlugin for WindowText {
    fn style(&self, surface: &mut Stateful<Div>, _: &mut Window, cx: &mut App) {
        let font = theme::plain_font(cx);
        let text = &mut surface.style().text;
        text.font_weight = Some(font.weight);
        text.font_features = Some(font.features);
        text.font_fallbacks = font.fallbacks;
    }

    fn has_open_layers(&self, _: &App) -> bool {
        false
    }
}
