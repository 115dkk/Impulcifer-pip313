//! A question before something starts or is lost. The focus begins on Cancel, Tab
//! moves it, Escape cancels, and Enter presses the button that has it (the Kit's
//! own alert dialog confirms on Enter wherever the focus is). After Coy's
//! `confirm.rs`.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::dialog::{Dialog, DialogFooter};
use gpui_kit::*;

use crate::strings::t;
use crate::theme;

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
}

/// Asks, and runs `act` once the person has pressed the button that goes ahead.
pub fn ask(
    question: Question,
    window: &mut Window,
    cx: &mut App,
    act: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    let Question {
        title,
        about,
        confirm,
        look,
    } = question;
    // The buttons are still there while the dialog fades out: the first press
    // takes the answer.
    let act = Rc::new(Cell::new(Some(act)));
    window.open_alert_dialog(cx, move |alert, _, cx| {
        let act = act.clone();
        let buttons = DialogFooter::new()
            .child(
                Button::new("cancel")
                    .label(t(cx, "button_cancel"))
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
        alert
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
    });
}
