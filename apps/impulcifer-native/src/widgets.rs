//! The pieces every page is made of. GPUI Kit's controls carry the keyboard, the
//! focus ring and the accessibility; what stands here arranges them in one way:
//! a label with a line of help on the left, its control on the right, a hairline
//! between rows.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::native_menu::NativeMenu;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::desk::{Desk, Severity};
use crate::form::enter;
use crate::jobs::{self, Jobs};
use crate::problem::{Problem, problem};
use crate::strings::t;
use crate::theme::{self, Colors};

const LABEL_WIDTH: Pixels = px(220.0);
pub const NUMBER_WIDTH: Pixels = px(120.0);
pub const CHOICE_WIDTH: Pixels = px(280.0);

pub fn button(id: impl Into<ElementId>, label: SharedString) -> Button {
    Button::new(id).label(label)
}

/// The one action a page leads with, the only button in the accent.
pub fn main_button(id: impl Into<ElementId>, label: SharedString) -> Button {
    button(id, label).primary()
}

pub fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(theme::TEXT_META)
        .line_height(px(18.0))
        .text_color(Colors::get(cx).muted)
        .child(text.into())
}

pub fn label_text(label: SharedString) -> Div {
    div()
        .text_size(theme::TEXT_UI)
        .line_height(px(20.0))
        .font_weight(theme::LABEL)
        .child(label)
}

fn label_block(label: SharedString, help: Option<SharedString>, cx: &App) -> Div {
    v_flex()
        .min_w_0()
        .gap(px(2.0))
        .child(label_text(label))
        .children(help.map(|help| muted(help, cx)))
}

/// A setting whose control has a width of its own. Where both do not fit beside
/// each other, the control goes below its label.
pub fn row(
    label: SharedString,
    help: Option<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> AnyElement {
    h_flex()
        .w_full()
        .flex_wrap()
        .gap_x(theme::SPACE_6)
        .gap_y(theme::SPACE_2)
        .child(label_block(label, help, cx).flex_1().min_w(LABEL_WIDTH))
        .child(div().flex_none().max_w_full().child(control))
        .into_any_element()
}

/// A setting whose control takes the rest of the line: paths and lists.
pub fn wide_row(
    label: SharedString,
    help: Option<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> AnyElement {
    h_flex()
        .w_full()
        .flex_wrap()
        .items_start()
        .gap_x(theme::SPACE_4)
        .gap_y(theme::SPACE_2)
        .child(
            div()
                .w(LABEL_WIDTH)
                .flex_none()
                .pt(px(6.0))
                .child(label_text(label)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w(px(300.0))
                .gap(theme::SPACE_1)
                .child(control)
                .children(help.map(|help| muted(help, cx))),
        )
        .into_any_element()
}

/// [`wide_row`] with what was found out about the value below it.
pub fn found_row(
    label: SharedString,
    help: Option<SharedString>,
    control: impl IntoElement,
    below: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    let help = help.map(|help| muted(help, cx));
    let control = v_flex()
        .w_full()
        .gap(theme::SPACE_2)
        .child(v_flex().gap(theme::SPACE_1).child(control).children(help))
        .children(below);
    wide_row(label, None, control, cx)
}

/// A finished row with what was found out about its value below it.
pub fn with_findings(row: AnyElement, below: Vec<AnyElement>) -> AnyElement {
    if below.is_empty() {
        return row;
    }
    v_flex()
        .w_full()
        .gap(theme::SPACE_2)
        .child(row)
        .children(below)
        .into_any_element()
}

/// A plain sentence about what stands in the field above.
pub fn finding(text: SharedString, cx: &App) -> AnyElement {
    muted(text, cx)
        .text_color(Colors::get(cx).text)
        .into_any_element()
}

/// Rows below each other with a hairline between them.
pub fn rows(rows: impl IntoIterator<Item = AnyElement>, cx: &App) -> Div {
    let hairline = Colors::get(cx).hairline;
    v_flex()
        .w_full()
        .children(rows.into_iter().enumerate().map(move |(at, row)| {
            div()
                .w_full()
                .py(px(10.0))
                .when(at > 0, |div| div.border_t_1().border_color(hairline))
                .child(row)
        }))
}

/// A name and its value. Several stand in [`facts`].
pub fn fact(name: SharedString, value: Div, cx: &App) -> Div {
    h_flex()
        .flex_1()
        .min_w(px(280.0))
        .py(px(5.0))
        .gap(theme::SPACE_3)
        .justify_between()
        .child(muted(name, cx).flex_none())
        .child(value.min_w_0().text_right())
}

/// Two of them share a line where there is room.
pub fn facts(facts: impl IntoIterator<Item = Div>) -> Div {
    h_flex()
        .w_full()
        .flex_wrap()
        .items_start()
        .gap_x(theme::SPACE_6)
        .children(facts)
}

#[derive(Clone)]
pub struct Cell {
    pub text: SharedString,
    pub ink: Option<Hsla>,
}

/// Numbers below their columns; the first column names the line.
pub fn table(
    id: &'static str,
    columns: &[SharedString],
    lines: Vec<(SharedString, Vec<Cell>)>,
    cx: &App,
) -> AnyElement {
    let hairline = Colors::get(cx).hairline;
    let cell = |at: usize, line: usize, role: Role, name: SharedString| {
        div()
            .id(("cell", line * columns.len() + at))
            .role(role)
            .aria_label(name)
            .flex_1()
            .min_w_0()
            .when(at > 0, |cell| cell.text_right())
    };
    let head = h_flex()
        .id("head")
        .role(Role::Row)
        .w_full()
        .items_end()
        .gap(theme::SPACE_3)
        .py(px(5.0))
        .children(columns.iter().enumerate().map(|(at, name)| {
            cell(at, 0, Role::ColumnHeader, name.clone()).child(muted(name.clone(), cx))
        }));
    let lines = lines.into_iter().enumerate().map(|(line, (name, cells))| {
        h_flex()
            .id(("line", line))
            .role(Role::Row)
            .w_full()
            .gap(theme::SPACE_3)
            .py(px(5.0))
            .border_t_1()
            .border_color(hairline)
            .child(cell(0, line + 1, Role::RowHeader, name.clone()).child(code(name, cx)))
            .children(cells.into_iter().enumerate().map(|(at, value)| {
                let text = code(value.text.clone(), cx);
                cell(at + 1, line + 1, Role::Cell, value.text)
                    .child(text.when_some(value.ink, |text, ink| text.text_color(ink)))
            }))
    });
    v_flex()
        .id(id)
        .role(Role::Table)
        .w_full()
        .child(head)
        .children(lines)
        .into_any_element()
}

/// A heading between the rows of a card.
pub fn subheading(text: SharedString, cx: &App) -> AnyElement {
    div()
        .pt(theme::SPACE_2)
        .text_size(theme::TEXT_META)
        .font_weight(theme::LABEL)
        .text_color(Colors::get(cx).muted)
        .child(text)
        .into_any_element()
}

pub fn switch(
    id: impl Into<ElementId>,
    label: SharedString,
    on: bool,
    change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Switch {
    Switch::new(id)
        .checked(on)
        .accessibility_label(label)
        .on_change(change)
}

/// A text field, with the edit menu in the language of the screen.
pub fn field(id: impl Into<ElementId>, label: SharedString, state: &Entity<InputState>) -> Input {
    use gpui_kit::base::input::{Copy, Cut, Paste, SelectAll};
    Input::new(state)
        .id(id)
        .aria_label(label)
        .context_menu(|_, _, cx| {
            NativeMenu::new()
                .menu(t(cx, "edit_cut"), Box::new(Cut))
                .menu(t(cx, "edit_copy"), Box::new(Copy))
                .menu(t(cx, "edit_paste"), Box::new(Paste))
                .separator()
                .menu(t(cx, "edit_select_all"), Box::new(SelectAll))
        })
}

/// Which files a picker offers first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Folder,
    /// WAV and TrueHD.
    Audio,
    Wav,
    /// Curves: CSV and text.
    Curve,
    /// Files of REW and Dirac Live.
    Measurement,
}

impl Pick {
    fn kinds(self, cx: &App) -> Vec<PathPromptKind> {
        let (name, extensions): (_, &[&'static str]) = match self {
            Self::Folder => return Vec::new(),
            Self::Audio => ("file_kind_audio", &["wav", "mlp", "thd", "truehd"]),
            Self::Wav => ("file_kind_wav", &["wav"]),
            Self::Curve => ("file_kind_curve", &["csv", "txt"]),
            Self::Measurement => ("file_kind_measurement", &["mdat", "liveproject"]),
        };
        let kind = |name: &str, extensions: &[&'static str]| PathPromptKind {
            name: t(cx, name),
            extensions: extensions.iter().map(|&end| end.into()).collect(),
        };
        vec![kind(name, extensions), kind("file_kind_all", &[])]
    }
}

/// Asks for a file or folder in the system's dialog and hands its path over.
/// The dialog runs beside the window.
pub fn pick(
    what: Pick,
    window: &Window,
    cx: &mut App,
    then: impl FnOnce(String, &mut Window, &mut App) + 'static,
) {
    let options = PathPromptOptions {
        files: what != Pick::Folder,
        directories: what == Pick::Folder,
        multiple: false,
        prompt: None,
    };
    let picked = cx.prompt_for_paths_of(options, what.kinds(cx));
    window
        .spawn(cx, async move |cx| {
            let Ok(answer) = picked.await else {
                return;
            };
            let _ = cx.update(|window, cx| match answer {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.first() {
                        then(path.to_string_lossy().into_owned(), window, cx);
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    let problem = Problem {
                        sentence: t(cx, "error_unexpected"),
                        detail: Some(format!("{error:#}").into()),
                    };
                    toast(&problem, window, cx);
                }
            });
        })
        .detach();
}

/// A path that is typed or picked.
pub fn path_field(
    id: impl Into<ElementId>,
    label: SharedString,
    state: &Entity<InputState>,
    what: Pick,
    cx: &App,
) -> Div {
    let id = id.into();
    let target = state.clone();
    let browse = t(cx, "button_browse");
    let named = format!("{label}: {browse}");
    h_flex()
        .w_full()
        .gap(theme::SPACE_2)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(field(id.clone(), label, state)),
        )
        .child(
            button((id.clone(), "browse"), browse)
                .accessibility_label(named)
                .on_click(move |_, window, cx| {
                    let target = target.clone();
                    pick(what, window, cx, move |path, window, cx| {
                        enter(&target, path, window, cx);
                    });
                }),
        )
}

/// A plate with something the person should know.
pub fn note(severity: Severity, text: SharedString, detail: Option<SharedString>, cx: &App) -> Div {
    let c = Colors::get(cx);
    let (wash, ink, icon) = match severity {
        Severity::Info => (c.hover, c.muted, IconName::Info),
        Severity::Warning => (c.warning_wash, c.warning, IconName::TriangleAlert),
        Severity::Error => (c.danger_wash, c.danger, IconName::TriangleAlert),
    };
    h_flex()
        .w_full()
        .items_start()
        .gap(theme::SPACE_2)
        .px(theme::SPACE_3)
        .py(theme::SPACE_2)
        .rounded(theme::RADIUS)
        .bg(wash)
        .child(
            div()
                .h(px(20.0))
                .flex()
                .flex_none()
                .items_center()
                .child(Icon::new(icon).small().text_color(ink)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(theme::TEXT_UI)
                        .line_height(px(20.0))
                        .child(text),
                )
                .children(detail.map(|detail| muted(detail, cx))),
        )
}

pub fn problem_note(problem: &Problem, cx: &App) -> Div {
    note(
        Severity::Error,
        problem.sentence.clone(),
        problem.detail.clone(),
        cx,
    )
}

/// A failure that belongs to no place on the page.
pub fn toast(problem: &Problem, window: &mut Window, cx: &mut App) {
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::component::notification::Notification;
    let text = match &problem.detail {
        Some(detail) => format!("{} {detail}", problem.sentence).into(),
        None => problem.sentence.clone(),
    };
    window.push_notification(Notification::error(text), cx);
}

/// Shows a folder in the system's file manager, the data folder for `None`.
pub fn show_folder(desk: &Desk, path: Option<String>, window: &mut Window, cx: &mut App) {
    desk.open_folder(path, cx)
        .or_tell(window, cx, |error, window, cx| {
            toast(&problem(&error, cx), window, cx);
        });
}

/// Leads to what the last job wrote.
pub fn open_output(jobs: &Entity<Jobs>, desk: &Desk, cx: &App) -> Option<AnyElement> {
    let folder = jobs::output_folder(jobs.read(cx).job()?)?;
    let desk = desk.clone();
    Some(
        button("open-output", t(cx, "webview_open_output_folder"))
            .on_click(move |_, window, cx| {
                show_folder(&desk, Some(folder.clone()), window, cx);
            })
            .into_any_element(),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Active,
    Good,
}

/// A small state beside a name; its dot alone is coloured.
pub fn pill(text: SharedString, tone: Tone, cx: &App) -> Div {
    let c = Colors::get(cx);
    let dot = match tone {
        Tone::Active => c.accent_ink,
        Tone::Good => c.success,
    };
    h_flex()
        .flex_none()
        .h(px(20.0))
        .px(theme::SPACE_2)
        .gap(px(6.0))
        .rounded_full()
        .bg(c.hover)
        .text_size(theme::TEXT_BADGE)
        .text_color(c.muted)
        .whitespace_nowrap()
        .child(div().size(px(6.0)).rounded_full().bg(dot))
        .child(text)
}

/// Codes and paths in the font of figures.
pub fn code(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .font(theme::code_font(cx))
        .text_size(theme::TEXT_META)
        .line_height(px(18.0))
        .child(text.into())
}

/// A button that only has a mark; `name` is what it is called.
pub fn icon_button(id: impl Into<ElementId>, icon: IconName, name: SharedString) -> Button {
    Button::new(id).ghost().small().icon(icon).tooltip(name)
}
