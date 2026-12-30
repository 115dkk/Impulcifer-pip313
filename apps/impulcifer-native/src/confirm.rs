//! A question before something starts or is lost. The focus begins on Cancel, Tab
//! moves it, Escape cancels, and Enter presses the button that has it (the Kit's
//! own alert dialog confirms on Enter wherever the focus is). After Coy's
//! `confirm.rs`.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::dialog::{Dialog, DialogFooter, DialogId};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::strings::t;
use crate::theme::{self, Colors};

/// A dialog whose buttons stand in its footer: Enter goes on to the one that has
/// the focus instead of closing the dialog, Escape closes it.
pub fn with_own_buttons(dialog: Dialog) -> Dialog {
    dialog.close_button(false).on_ok(|_, _, cx| {
        cx.propagate();
        false
    })
}

type Text = Rc<dyn Fn(&App) -> SharedString>;

/// What the dialog says, asked for again on every frame so that it follows the
/// language and what it is about.
pub struct Question {
    pub title: fn(&App) -> SharedString,
    pub about: Text,
    pub confirm: Text,
    pub look: ButtonVariant,
    /// Whether it stands on the dialog of a job. That one has a "Cancel" of its
    /// own, which stops the job.
    pub over_job: bool,
}

/// Asks, and runs `act` once the person has pressed the button that goes ahead.
pub fn ask(
    question: Question,
    window: &mut Window,
    cx: &mut App,
    act: impl FnOnce(&mut Window, &mut App) + 'static,
) -> DialogId {
    let Question {
        title,
        about,
        confirm,
        look,
        over_job,
    } = question;
    let keep = if over_job {
        "button_keep_running"
    } else {
        "button_cancel"
    };
    // The buttons are still there while the dialog fades out: the first press
    // takes the answer.
    let act = Rc::new(Cell::new(Some(act)));
    window.open_alert_dialog(cx, move |alert, window, cx| {
        let act = act.clone();
        let buttons = DialogFooter::new()
            .child(
                Button::new("cancel")
                    .label(t(cx, keep))
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .child(
                Button::new("confirm")
                    .label(confirm(cx))
                    .with_variant(look)
                    .on_click(move |_, window, cx| {
                        if let Some(act) = act.take() {
                            window.close_dialog(cx);
                            act(window, cx);
                        }
                    }),
            );
        let lines = about(cx);
        let c = Colors::get(cx);
        // The Kit dims the page below all dialogs and none of the dialogs.
        let scrim = BoxShadow {
            color: c.scrim,
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(0.0),
            spread_radius: window.viewport_size().width + window.viewport_size().height,
            inset: false,
        };
        alert
            .bg(if c.dark { c.card } else { c.field })
            .when(over_job, |alert| alert.shadow(vec![scrim]))
            .width(px(520.0))
            .title(title(cx))
            .child(
                div()
                    .text_size(theme::TEXT_UI)
                    .line_height(px(20.0))
                    .children(lines.lines().map(|line| {
                        div()
                            .min_h(px(20.0))
                            .child(SharedString::from(line.to_owned()))
                    })),
            )
            .footer(buttons)
            .on_ok(|_, _, cx| {
                cx.propagate();
                false
            })
    })
}
