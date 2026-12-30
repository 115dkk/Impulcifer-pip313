//! The pieces every page is made of. GPUI Kit's controls carry the keyboard, the
//! focus ring and the accessibility; what stands here arranges them in one way:
//! a label in a column of its own, its control beside it, and what there is to
//! know behind a mark right after the label.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::{Tab, Tabs, TestSupportExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::native_menu::NativeMenu;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::desk::{Desk, JobKind, Severity, Skin};
use crate::form::enter;
use crate::jobs::{self, Job, Jobs};
use crate::problem::{Problem, problem};
use crate::strings::t;
use crate::theme::{self, Colors};

/// How far what a box opens is moved in.
pub const INSET: Pixels = px(24.0);
/// The height of a line with a control: labels stand in the middle of it.
const LINE: Pixels = px(32.0);
const NUMBER_WIDTH: Pixels = px(130.0);
pub const CHOICE_WIDTH: Pixels = px(320.0);

// ---- Buttons

pub fn button(id: impl Into<ElementId>, label: SharedString) -> Button {
    Button::new(id).label(label)
}

/// A button that goes ahead, in the accent.
pub fn main_button(id: impl Into<ElementId>, label: SharedString) -> Button {
    button(id, label).primary()
}

/// An action of a page: Stable has its actions below the page, as wide and high
/// as in 2.x, Studio in the head of the page.
pub fn action(button: Button, cx: &App) -> Button {
    let button = button.large().font_weight(theme::LABEL);
    match Colors::get(cx).skin {
        Skin::Stable => button.h(px(46.0)).px(theme::SPACE_5),
        Skin::Studio => button.h(px(38.0)).px(theme::SPACE_4),
    }
}

/// Brings the last result of a page back, beside its main action.
pub fn result_button(jobs: &Entity<Jobs>, kind: JobKind, cx: &App) -> Option<AnyElement> {
    let button = action(last_result(jobs, kind, cx)?, cx);
    Some(button.font_weight(FontWeight::MEDIUM).into_any_element())
}

/// Brings the last job of a kind back, once it has ended.
pub fn last_result(jobs: &Entity<Jobs>, kind: JobKind, cx: &App) -> Option<Button> {
    let ended = jobs.read(cx).of(kind).is_some_and(|job| !job.is_running());
    if !ended || jobs.read(cx).busy_with().is_some() {
        return None;
    }
    let jobs = jobs.clone();
    let button = button("show-result", t(cx, "action_show_result")).ghost();
    Some(
        button
            .text_color(Colors::get(cx).ink)
            .on_click(move |_, _, cx| jobs.update(cx, |jobs, cx| jobs.show(kind, cx))),
    )
}

/// A button that only has a mark; `name` is what it is called.
pub fn icon_button(id: impl Into<ElementId>, icon: IconName, name: SharedString) -> Button {
    Button::new(id).ghost().small().icon(icon).tooltip(name)
}

// ---- Text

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

/// A plain sentence about what stands in the field above.
pub fn finding(text: SharedString, cx: &App) -> AnyElement {
    muted(text, cx)
        .text_color(Colors::get(cx).text_soft)
        .into_any_element()
}

/// A heading between the rows of a card.
pub fn subheading(text: SharedString, cx: &App) -> AnyElement {
    div()
        .pt(theme::SPACE_1)
        .text_size(theme::TEXT_META)
        .line_height(px(20.0))
        .font_weight(theme::TITLE)
        .text_color(Colors::get(cx).text_soft)
        .child(text)
        .into_any_element()
}

// ---- What there is to know

/// Explanations, a paragraph each. They never stand on the page: only the
/// tooltip of a [`Mark`], or of a control that is locked, shows them.
#[derive(Clone)]
pub struct Help(Rc<[SharedString]>);

impl Help {
    pub fn new(paragraphs: impl IntoIterator<Item = SharedString>) -> Option<Self> {
        let paragraphs: Rc<[_]> = paragraphs.into_iter().collect();
        (!paragraphs.is_empty()).then_some(Self(paragraphs))
    }

    pub fn of(keys: &[&str], cx: &App) -> Option<Self> {
        Self::new(keys.iter().map(|key| t(cx, key)))
    }

    /// The same for a screen reader.
    pub fn spoken(&self) -> SharedString {
        self.0.join(" ").into()
    }

    fn bubble(&self, cx: &App) -> Div {
        let c = Colors::get(cx);
        let shadow = BoxShadow {
            color: black().opacity(if c.dark { 0.5 } else { 0.18 }),
            offset: point(px(0.0), px(6.0)),
            blur_radius: px(20.0),
            spread_radius: px(0.0),
            inset: false,
        };
        v_flex()
            .w(px(360.0))
            .px(theme::SPACE_3)
            .py(px(10.0))
            .gap(theme::SPACE_2)
            .rounded(px(8.0))
            .border_1()
            .border_color(c.field_line)
            .bg(if c.dark { c.raised } else { c.field })
            .shadow(vec![shadow])
            .font(theme::plain_font(cx))
            .text_size(theme::TEXT_META)
            .line_height(px(20.0))
            .text_color(c.text)
            .whitespace_normal()
            .children(self.0.iter().map(|text| div().w_full().child(text.clone())))
    }
}

/// What the system's place for a tooltip shows: the same bubble at the pointer.
struct AtPointer(Help);

impl Render for AtPointer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().pt(theme::SPACE_4).child(self.0.bubble(cx))
    }
}

/// A control that says why it is locked while the pointer rests on it.
pub fn locked(
    id: impl Into<ElementId>,
    control: impl IntoElement,
    why: Option<Help>,
) -> AnyElement {
    let Some(why) = why else {
        return control.into_any_element();
    };
    div()
        .id((id.into(), "why"))
        .min_w_0()
        .tooltip(tooltip(why))
        .child(control)
        .into_any_element()
}

/// Shows explanations while the pointer rests on an element.
pub fn tooltip(help: Help) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| cx.new(|_| AtPointer(help.clone())).into()
}

const MARK: Pixels = px(16.0);
/// Above the menus and dialogs, which it can stand in.
const TIP_LAYER: usize = 300;

/// The small mark after a label. It shows what there is to know while the pointer
/// is on it or the keyboard has reached it.
#[derive(IntoElement)]
pub struct Mark {
    id: ElementId,
    about: SharedString,
    help: Help,
}

struct Pointed {
    here: bool,
    focus: FocusHandle,
}

impl Mark {
    pub fn new(id: impl Into<ElementId>, about: SharedString, help: Help) -> Self {
        Self {
            id: (id.into(), "help").into(),
            about,
            help,
        }
    }
}

impl RenderOnce for Mark {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = Colors::get(cx).clone();
        let state = window.use_keyed_state((self.id.clone(), "state"), cx, |_, cx| Pointed {
            here: false,
            focus: cx.focus_handle(),
        });
        let Pointed { here, focus } = state.read(cx);
        let (here, focus) = (*here, focus.clone());
        let reached = focus.is_focused(window) && window.last_input_was_keyboard();
        let open = here || reached;
        let name = format!("{}: {}", self.about, t(cx, "button_more_info"));
        let bubble = open.then(|| {
            let mark = Bounds::new(Point::default(), size(MARK, MARK));
            let tip = anchored()
                .position_mode(AnchoredPositionMode::Local)
                .attach(mark, Anchor::BottomLeft)
                .anchor(Anchor::TopLeft)
                .offset(point(px(-10.0), px(6.0)))
                .snap_to_window_with_margin(px(8.0))
                .child(
                    self.help
                        .bubble(cx)
                        .id((self.id.clone(), "tip"))
                        .role(Role::Tooltip)
                        .aria_label(self.help.spoken())
                        .test_support(),
                );
            div()
                .absolute()
                .top_0()
                .left_0()
                .child(deferred(tip).with_priority(TIP_LAYER))
        });
        div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(name)
            .aria_description(self.help.spoken())
            .track_focus(&focus.tab_index(0).tab_stop(true))
            .test_support()
            .relative()
            .flex_none()
            .size(MARK)
            .rounded_full()
            .on_hover(move |here, _, cx| {
                state.update(cx, |state, cx| {
                    state.here = *here;
                    cx.notify();
                });
            })
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(Icon::new(IconName::Info).size(MARK).text_color(if open {
                c.ink
            } else {
                c.muted
            }))
            .children(bubble)
    }
}

// ---- Rows

/// What a row is called, and what there is to know about it.
#[derive(Clone)]
pub struct Label {
    id: ElementId,
    name: SharedString,
    help: Option<Help>,
    off: bool,
    inset: Pixels,
}

impl Label {
    pub fn new(id: impl Into<ElementId>, name: SharedString) -> Self {
        Self {
            id: id.into(),
            name,
            help: None,
            off: false,
            inset: px(0.0),
        }
    }

    pub fn help(mut self, help: Option<Help>) -> Self {
        self.help = help;
        self
    }

    /// Says this before everything else there is to know.
    pub fn first(mut self, paragraphs: Vec<SharedString>) -> Self {
        let help = self.help.iter().flat_map(|help| help.0.iter().cloned());
        self.help = Help::new(paragraphs.into_iter().chain(help));
        self
    }

    /// Dimmed, for a control that cannot be used now.
    pub fn off(mut self, off: bool) -> Self {
        self.off = off;
        self
    }

    /// How far its row is moved in. The controls stay in their column.
    pub fn inset(mut self, inset: Pixels) -> Self {
        self.inset = inset;
        self
    }

    pub fn id(&self) -> ElementId {
        self.id.clone()
    }

    pub fn name(&self) -> SharedString {
        self.name.clone()
    }

    pub fn is_off(&self) -> bool {
        self.off
    }

    fn mark(&self) -> Option<Mark> {
        let help = self.help.clone()?;
        Some(Mark::new(self.id.clone(), self.name.clone(), help))
    }

    /// The name with its mark.
    pub fn show(&self, cx: &App) -> Div {
        let c = Colors::get(cx);
        h_flex()
            .min_w_0()
            .gap(px(6.0))
            .child(
                div()
                    .min_w_0()
                    .text_size(theme::TEXT_UI)
                    .line_height(px(18.0))
                    .text_color(if self.off { c.disabled } else { c.text })
                    .child(self.name.clone()),
            )
            .children(self.mark())
    }
}

/// A line of the form: what leads it stands in the column of the labels. Where
/// both do not fit beside each other, the controls go below.
pub fn line(lead: impl IntoElement, inset: Pixels, controls: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .w_full()
        .flex_wrap()
        .items_start()
        .gap_x(theme::SPACE_3)
        .gap_y(theme::SPACE_1)
        .child(
            h_flex()
                .w(theme::label_width(cx) - inset)
                .flex_none()
                .min_h(LINE)
                .items_center()
                .child(lead),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w(px(230.0))
                .gap(px(6.0))
                .child(controls),
        )
}

/// A control behind its label.
pub fn row(label: &Label, control: impl IntoElement, cx: &App) -> AnyElement {
    let spoken = label.help.as_ref().map(Help::spoken);
    line(label.show(cx), label.inset, control, cx)
        .id((label.id.clone(), "row"))
        .role(Role::Group)
        .aria_label(label.name.clone())
        .when_some(spoken, |row, spoken| row.aria_description(spoken))
        .into_any_element()
}

/// [`row`] with what was found out about the value below the control.
pub fn found_row(
    label: &Label,
    control: impl IntoElement,
    below: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    let control = v_flex()
        .w_full()
        .gap(px(6.0))
        .child(control)
        .children(below);
    row(label, control, cx)
}

/// A control with its label on the line of another one.
pub fn beside(label: &Label, control: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .min_h(LINE)
        .gap(theme::SPACE_2)
        .child(label.show(cx).flex_none())
        .child(control)
}

/// Controls that belong together, on one line where there is room.
pub fn together(controls: impl IntoIterator<Item = AnyElement>) -> Div {
    h_flex()
        .w_full()
        .flex_wrap()
        .gap_x(theme::SPACE_4)
        .gap_y(px(6.0))
        .children(controls)
}

/// Rows below each other, apart by space alone.
pub fn rows(rows: impl IntoIterator<Item = AnyElement>) -> Div {
    v_flex().w_full().gap(theme::SPACE_2).children(rows)
}

/// An option that is on or off.
pub fn check(
    label: &Label,
    on: bool,
    change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Div {
    let spoken = label.help.as_ref().map(Help::spoken);
    let id = label.id.clone();
    h_flex()
        .max_w_full()
        .min_w_0()
        .min_h(LINE)
        .gap(px(6.0))
        .child(
            Checkbox::new(id)
                .label(label.name.clone())
                .checked(on)
                .disabled(label.off)
                .when_some(spoken, |check, spoken| check.aria_description(spoken))
                .on_change(change)
                .min_w_0()
                .flex_shrink(1.0),
        )
        .children(label.mark())
}

/// The same as a switch, its name in the weight of a title.
pub fn switch(
    label: &Label,
    on: bool,
    change: impl Fn(&bool, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let c = Colors::get(cx);
    h_flex()
        .min_w_0()
        .min_h(LINE)
        .gap(theme::SPACE_3)
        .child(
            Switch::new(label.id.clone())
                .checked(on)
                .disabled(label.off)
                .accessibility_label(label.name.clone())
                .on_change(change),
        )
        .child(
            h_flex()
                .min_w_0()
                .gap(px(6.0))
                .child(
                    label_text(label.name.clone())
                        .min_w_0()
                        .when(label.off, |name| name.text_color(c.disabled)),
                )
                .children(label.mark()),
        )
}

/// One of several small tiles: a name and the file it stands for.
pub fn tile(
    label: &Label,
    file: &'static str,
    on: bool,
    change: impl Fn(&bool, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let c = Colors::get(cx).clone();
    let spoken = label.help.as_ref().map(Help::spoken);
    let marked = label.help.is_some();
    let live = on && !label.off;
    div()
        .relative()
        .min_w_0()
        .child(
            Checkbox::new(label.id.clone())
                .label(label.name.clone())
                .checked(on)
                .disabled(label.off)
                .when_some(spoken, |tile, spoken| tile.aria_description(spoken))
                .on_change(change)
                .size_full()
                .px(px(10.0))
                .py(px(7.0))
                .when(marked, |tile| tile.pr(px(30.0)))
                .rounded(theme::RADIUS)
                .border_1()
                .border_color(if live { c.accent } else { c.field_line })
                .bg(if live { c.accent_soft } else { c.field })
                .child(
                    div()
                        .font(theme::code_font(cx))
                        .text_size(px(11.0))
                        .line_height(px(15.0))
                        .text_color(match (label.off, live) {
                            (true, _) => c.disabled,
                            (false, true) => c.text_soft,
                            (false, false) => c.muted,
                        })
                        .child(file),
                ),
        )
        .children(
            label
                .mark()
                .map(|mark| div().absolute().top(px(8.0)).right(px(9.0)).child(mark)),
        )
}

pub fn tiles(tiles: impl IntoIterator<Item = AnyElement>) -> Div {
    div()
        .grid()
        .grid_cols(2)
        .w_full()
        .max_w(px(560.0))
        .gap(px(6.0))
        .children(tiles)
}

// ---- Tabs

pub struct TabItem {
    pub id: ElementId,
    pub name: SharedString,
    pub icon: Option<IconName>,
    /// Whether what stands behind the tab is switched on.
    pub on: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strip {
    /// The pages of Stable.
    Pages,
    /// Groups of options.
    Groups,
}

/// A strip of tabs. The arrow keys, Home and End move along it, Enter chooses.
pub fn tabs(
    id: &'static str,
    items: Vec<TabItem>,
    chosen: usize,
    strip: Strip,
    pick: impl Fn(&usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Tabs {
    let c = Colors::get(cx).clone();
    let pick = Rc::new(pick);
    let total = items.len();
    let items = items.into_iter().enumerate().map(|(at, item)| {
        let here = at == chosen;
        let pick = Rc::clone(&pick);
        let state = item.on.map(|on| {
            t(
                cx,
                if on {
                    "studio_adv_state_on"
                } else {
                    "studio_adv_state_off"
                },
            )
        });
        let spoken = match state {
            Some(state) => format!("{}: {state}", item.name).into(),
            None => item.name.clone(),
        };
        let (ground, ink) = match (here, strip) {
            (true, Strip::Pages) => (c.fill, c.on_fill),
            (true, Strip::Groups) => (c.accent_soft, c.text),
            (false, _) => (transparent_black(), c.text_soft),
        };
        let dot = item.on.map(|on| {
            div()
                .size(px(8.0))
                .flex_none()
                .rounded_full()
                .border_1()
                .border_color(if on { c.accent } else { c.muted })
                .when(on, |dot| dot.bg(c.accent))
        });
        Tab::new(item.id)
            .selected(here)
            .set_position(at + 1, total)
            .accessibility_label(spoken)
            .on_click(move |_, window, cx| pick(&at, window, cx))
            .h(px(28.0))
            .px(px(11.0))
            .gap(px(7.0))
            .flex_none()
            .rounded(theme::RADIUS)
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |style| style.border_color(c.ink))
            .bg(ground)
            .text_color(ink)
            .text_size(theme::TEXT_UI)
            .whitespace_nowrap()
            .when(here, |tab| tab.font_weight(theme::LABEL))
            .when(!here, |tab| {
                tab.hover(move |style| style.bg(c.hover).text_color(c.text))
            })
            .children(dot)
            .children(item.icon.map(|icon| Icon::new(icon).size(px(16.0))))
            .child(item.name)
    });
    Tabs::new(id)
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(2.0))
        .p(px(3.0))
        .rounded(px(9.0))
        .bg(c.raised)
        .children(items)
}

// ---- Facts and numbers

/// A name and its value. Several stand in [`facts`].
pub fn fact(name: SharedString, value: Div, cx: &App) -> Div {
    h_flex()
        .min_w_0()
        .min_h(px(34.0))
        .px(theme::SPACE_3)
        .py(px(6.0))
        .gap(theme::SPACE_3)
        .justify_between()
        .rounded(theme::RADIUS)
        .bg(Colors::get(cx).plate())
        .child(muted(name, cx).min_w_0())
        .child(value.min_w_0().text_right())
}

/// Two of them share a line.
pub fn facts(facts: impl IntoIterator<Item = Div>) -> Div {
    div()
        .grid()
        .grid_cols(2)
        .w_full()
        .gap(px(6.0))
        .children(facts)
}

/// Short facts one after the other, with a thin rule between two of them.
pub fn divided(id: &'static str, parts: &[SharedString], cx: &App) -> AnyElement {
    const RULE: Pixels = px(1.0);
    const APART: Pixels = px(10.0);
    let c = Colors::get(cx);
    let items = parts.iter().map(|part| {
        h_flex()
            .max_w_full()
            .gap(APART)
            .child(div().flex_none().w(RULE).h(px(12.0)).bg(c.field_line))
            .child(div().min_w_0().child(part.clone()))
    });
    // The rule before the first fact of every line falls outside and is cut off.
    let items = h_flex()
        .flex_wrap()
        .ml(-(RULE + APART))
        .gap_x(APART)
        .children(items);
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(SharedString::from(parts.join(", ")))
        .w_full()
        .overflow_hidden()
        .text_size(theme::TEXT_UI)
        .line_height(px(20.0))
        .text_color(c.text_soft)
        .child(items)
        .into_any_element()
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
    let ground = Colors::get(cx).plate();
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
        .px(theme::SPACE_2)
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
            .px(theme::SPACE_2)
            .py(px(5.0))
            .rounded(px(4.0))
            .when(line % 2 == 0, |row| row.bg(ground))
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

// ---- Fields

/// A text field, with the edit menu in the language of the screen.
pub fn field(
    id: impl Into<ElementId>,
    label: SharedString,
    state: &Entity<InputState>,
    off: bool,
    cx: &App,
) -> Input {
    use gpui_kit::base::input::{Copy, Cut, Paste, SelectAll};
    let c = Colors::get(cx);
    Input::new(state)
        .id(id)
        .aria_label(label)
        .disabled(off)
        .bg(if off { c.field.opacity(0.5) } else { c.field })
        .when(off, |field| field.text_color(c.disabled))
        .context_menu(|_, _, cx| {
            NativeMenu::new()
                .menu(t(cx, "edit_cut"), Box::new(Cut))
                .menu(t(cx, "edit_copy"), Box::new(Copy))
                .menu(t(cx, "edit_paste"), Box::new(Paste))
                .separator()
                .menu(t(cx, "edit_select_all"), Box::new(SelectAll))
        })
}

/// A field for a number, with its unit and maybe a short name of its own inside.
pub fn number(
    id: impl Into<ElementId>,
    label: SharedString,
    state: &Entity<InputState>,
    caption: Option<SharedString>,
    unit: Option<SharedString>,
    off: bool,
    cx: &App,
) -> Div {
    // The text of a number needs little room; what stands beside it varies.
    let letters = |text: &Option<SharedString>| {
        let count = text.as_ref().map_or(0, |text| text.chars().count());
        px(count as f32 * 8.0)
    };
    let more = letters(&caption) + (letters(&unit) - px(24.0)).max(px(0.0));
    let ink = if off {
        Colors::get(cx).disabled
    } else {
        Colors::get(cx).muted
    };
    let inside = |text: SharedString| muted(text, cx).text_color(ink).whitespace_nowrap();
    div().w(NUMBER_WIDTH + more).flex_none().child(
        field(id, label, state, off, cx)
            .when_some(caption, |field, caption| field.prefix(inside(caption)))
            .when_some(unit, |field, unit| field.suffix(inside(unit))),
    )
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
    off: bool,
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
                .child(field(id.clone(), label, state, off, cx)),
        )
        .child(
            button((id.clone(), "browse"), browse)
                .accessibility_label(named)
                .disabled(off)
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
        Severity::Info => (c.accent_soft, c.ink, IconName::Info),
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
                .children(detail.map(|detail| muted(detail, cx).text_color(c.text_soft))),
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

/// Leads to what a job wrote.
pub fn open_output(job: &Job, desk: &Desk, cx: &App) -> Option<AnyElement> {
    let folder = jobs::output_folder(job)?;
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
        Tone::Active => c.accent,
        Tone::Good => c.success,
    };
    h_flex()
        .flex_none()
        .h(px(20.0))
        .px(theme::SPACE_2)
        .gap(px(6.0))
        .rounded_full()
        .bg(c.raised)
        .text_size(theme::TEXT_BADGE)
        .text_color(c.text_soft)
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
