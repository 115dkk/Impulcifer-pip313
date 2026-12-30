//! The two arrangements of the pages, after the two of 2.x. A skin is given what
//! stands on the page and holds nothing itself. `Stable` is one panel with the
//! tabs on its upper edge, flat sections in it and the main action at its foot;
//! `Studio` has a sidebar, the main action in the head of the page, and numbered
//! cards with a tile for each step.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::{Tab, Tabs};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::desk::Skin;
use crate::pages::info::logo;
use crate::pages::{Card, Page, Parts};
use crate::shell::Shell;
use crate::strings::t;
use crate::theme::{self, Colors};
use crate::widgets::{self, Label, Strip, TabItem};

/// The window's own strip at the top, which the shell lays over both skins.
pub const TITLE_BAR: Pixels = px(34.0);
const HEADER: Pixels = px(66.0);
const SIDEBAR: Pixels = px(196.0);
/// The tabs of Stable stand half on the panel and half above it.
const TABS: Pixels = px(34.0);
const ABOVE_TABS: Pixels = px(10.0);
/// Lines of a form longer than this are hard to follow from label to control.
const PAGE_WIDTH: Pixels = px(880.0);
/// Below this width the options of a step are not moved in, and there is less
/// room beside everything else.
const ROOMY: Pixels = px(940.0);

/// Room for the buttons macOS puts into the corner.
fn corner() -> Pixels {
    if cfg!(target_os = "macos") {
        px(80.0)
    } else {
        theme::SPACE_5
    }
}

fn heading(text: SharedString) -> Div {
    div()
        .text_size(theme::TEXT_HEADING)
        .line_height(px(22.0))
        .font_weight(theme::TITLE)
        .child(text)
}

// ---- Stable

pub fn stable(
    parts: Parts,
    page: Page,
    scroll: &ScrollHandle,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let c = Colors::get(cx).clone();
    let header = h_flex()
        .w_full()
        .h(HEADER)
        .flex_none()
        .pl(corner())
        .gap(theme::SPACE_3)
        .bg(c.panel)
        .child(logo(px(36.0), window, cx))
        .child(
            v_flex()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(22.0))
                        .line_height(px(28.0))
                        .font_weight(theme::TITLE)
                        .child("Impulcifer"),
                )
                .child(widgets::muted(t(cx, "app_subtitle"), cx)),
        );
    let at = Page::ALL.iter().position(|known| *known == page);
    let items = Page::ALL.map(|page| TabItem {
        id: (ElementId::from(page.id()), "tab").into(),
        name: page.name(cx),
        icon: Some(page.icon()),
        on: None,
    });
    let go = cx.listener(|shell, at: &usize, _, cx| shell.go(Page::ALL[*at], cx));
    let tabs = widgets::tabs("pages", items.into(), at.unwrap_or(0), Strip::Pages, go, cx);
    let aside = side_room(window);
    let sections = parts.cards.into_iter().map(|card| {
        let Card { title, aside, body } = card;
        v_flex()
            .w_full()
            .flex_none()
            .gap(theme::SPACE_3)
            .child(
                h_flex()
                    .w_full()
                    .min_h(px(24.0))
                    .justify_between()
                    .child(heading(title))
                    .children(aside),
            )
            .child(body)
            .into_any_element()
    });
    let sections: Vec<_> = sections.collect();
    let foot = parts.main.map(|main| {
        v_flex()
            .w_full()
            .max_w(PAGE_WIDTH)
            .mx_auto()
            .flex_none()
            .px(aside)
            .pt(theme::SPACE_3)
            .pb(theme::SPACE_4)
            .gap(theme::SPACE_3)
            .children(
                parts
                    .trouble
                    .as_ref()
                    .map(|problem| widgets::problem_note(problem, cx)),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap(theme::SPACE_2)
                    .children(parts.others)
                    .child(main.flex_1().min_w(px(200.0))),
            )
    });
    let panel = v_flex()
        .size_full()
        .rounded(theme::RADIUS_CARD)
        .bg(c.panel)
        .pt(TABS / 2.0 + theme::SPACE_1)
        .child(scrolling(page, scroll, sections, px(30.0), aside))
        .children(foot);
    v_flex()
        .size_full()
        .bg(c.window)
        .child(header)
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .px(theme::SPACE_4)
                .pt(ABOVE_TABS + TABS / 2.0)
                .pb(theme::SPACE_4)
                .child(panel)
                .child(
                    h_flex()
                        .absolute()
                        .top(ABOVE_TABS)
                        .left_0()
                        .right_0()
                        .justify_center()
                        .child(tabs),
                ),
        )
        .into_any_element()
}

/// Space at both sides of what is on the panel.
fn side_room(window: &Window) -> Pixels {
    if window.viewport_size().width < ROOMY {
        theme::SPACE_6
    } else {
        px(40.0)
    }
}

// ---- Studio

pub fn studio(
    parts: Parts,
    page: Page,
    version: &'static str,
    scroll: &ScrollHandle,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let c = Colors::get(cx).clone();
    let (aside, inside) = if window.viewport_size().width < ROOMY {
        (theme::SPACE_3, theme::SPACE_3)
    } else {
        (theme::SPACE_5, theme::SPACE_4)
    };
    let brand = h_flex()
        .w_full()
        .pt(if cfg!(target_os = "macos") {
            TITLE_BAR
        } else {
            theme::SPACE_4
        })
        .px(theme::SPACE_2)
        .pb(theme::SPACE_4)
        .gap(px(10.0))
        .child(logo(px(30.0), window, cx))
        .child(
            v_flex()
                .child(heading("Impulcifer".into()))
                .child(widgets::code(format!("v{version}"), cx).text_color(c.muted)),
        );
    let pages: Vec<_> = Page::ALL
        .into_iter()
        .enumerate()
        .map(|(at, item)| nav_item(at, item, item == page, &c, cx))
        .collect();
    let sidebar = v_flex()
        .w(SIDEBAR)
        .h_full()
        .flex_none()
        .px(px(10.0))
        .bg(c.window)
        .child(brand)
        .child(div().w_full().h(px(1.0)).flex_none().bg(c.line))
        .child(
            Tabs::new("pages")
                .axis(Axis::Vertical)
                .flex()
                .flex_col()
                .w_full()
                .pt(theme::SPACE_3)
                .gap(px(4.0))
                .children(pages),
        );
    let cards = parts.cards.into_iter().enumerate().map(|(at, card)| {
        let number = h_flex()
            .h(px(24.0))
            .px(px(7.0))
            .flex_none()
            .rounded(px(5.0))
            .bg(c.accent_soft)
            .child(widgets::code(format!("{:02}", at + 1), cx).text_color(c.ink));
        v_flex()
            .w_full()
            .flex_none()
            .rounded(theme::RADIUS_CARD)
            .bg(c.card)
            .child(
                h_flex()
                    .w_full()
                    .rounded_t(theme::RADIUS_CARD)
                    .min_h(px(44.0))
                    .px(inside)
                    .gap(px(10.0))
                    .bg(c.raised)
                    .child(number)
                    .child(div().flex_1().min_w_0().child(heading(card.title)))
                    .children(card.aside),
            )
            .child(div().w_full().p(inside).child(card.body))
            .into_any_element()
    });
    let cards: Vec<_> = cards.collect();
    let head = v_flex()
        .w_full()
        .max_w(PAGE_WIDTH)
        .mx_auto()
        .flex_none()
        .pt(TITLE_BAR)
        .px(aside)
        .pb(theme::SPACE_3)
        .gap(theme::SPACE_3)
        .child(
            h_flex()
                .w_full()
                .flex_wrap()
                .gap(theme::SPACE_3)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(200.0))
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(theme::TEXT_PAGE)
                                .line_height(px(32.0))
                                .font_weight(theme::TITLE)
                                .child(parts.title),
                        )
                        .child(widgets::muted(parts.subtitle, cx)),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .flex_wrap()
                        .gap(theme::SPACE_2)
                        .children(parts.others)
                        .children(parts.main),
                ),
        )
        .children(
            parts
                .trouble
                .as_ref()
                .map(|problem| widgets::problem_note(problem, cx)),
        );
    h_flex()
        .size_full()
        .items_start()
        .bg(c.panel)
        .child(sidebar)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(head)
                .child(scrolling(page, scroll, cards, theme::SPACE_4, aside)),
        )
        .into_any_element()
}

fn nav_item(
    at: usize,
    page: Page,
    chosen: bool,
    c: &Colors,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let (ring, hover) = (c.ink, c.hover);
    let name = page.name(cx);
    Tab::new((ElementId::from(page.id()), "tab"))
        .selected(chosen)
        .set_position(at + 1, Page::ALL.len())
        .accessibility_label(name.clone())
        .on_click(cx.listener(move |shell, _, _, cx| shell.go(page, cx)))
        .w_full()
        .h(px(38.0))
        .px(px(10.0))
        .gap(px(10.0))
        .justify_start()
        .rounded(theme::RADIUS)
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |style| style.border_color(ring))
        .text_size(theme::TEXT_UI)
        .font_weight(theme::LABEL)
        .text_color(if chosen { c.text } else { c.text_soft })
        .when(chosen, |item| item.bg(c.accent_soft))
        .when(!chosen, |item| item.hover(move |style| style.bg(hover)))
        .child(
            Icon::new(page.icon())
                .small()
                .text_color(if chosen { c.ink } else { c.muted }),
        )
        .child(div().flex_1().min_w_0().truncate().child(name))
        .into_any_element()
}

/// The cards below each other, as far down as the person has scrolled.
fn scrolling(
    page: Page,
    scroll: &ScrollHandle,
    cards: Vec<AnyElement>,
    gap: Pixels,
    aside: Pixels,
) -> impl IntoElement + use<> {
    use gpui_kit::component::scroll::ScrollableElement as _;
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .child(
            div()
                .id(page.id())
                .size_full()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .child(
                    v_flex()
                        .w_full()
                        .max_w(PAGE_WIDTH)
                        .mx_auto()
                        .px(aside)
                        .pt(theme::SPACE_3)
                        .pb(theme::SPACE_5)
                        .gap(gap)
                        .children(cards),
                ),
        )
        .vertical_scrollbar(scroll)
}

// ---- What a page asks the skin for

/// What happens when a step is switched on or off.
pub type Turn = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// A step that the person can switch on, with the options that belong to it.
pub struct Step {
    pub label: Label,
    pub on: bool,
    pub change: Turn,
    /// Whether switching it on offers anything.
    pub opens: bool,
    /// The options, once it is on.
    pub options: Option<AnyElement>,
}

/// Stable: a box to tick with the options moved in below it. Studio: a tile whose
/// frame has the accent while it is open.
pub fn step(step: Step, window: &Window, cx: &App) -> AnyElement {
    let Step {
        label,
        on,
        change,
        opens,
        options,
    } = step;
    let c = Colors::get(cx).clone();
    if c.skin == Skin::Stable {
        let change = move |on: &bool, window: &mut Window, cx: &mut App| change(on, window, cx);
        return v_flex()
            .w_full()
            .gap(theme::SPACE_1)
            .child(widgets::check(&label, on, change))
            .children(options.map(|options| {
                div()
                    .w_full()
                    .pl(widgets::INSET)
                    .pb(theme::SPACE_3)
                    .child(options)
            }))
            .into_any_element();
    }
    let open = on && opens;
    let turn = Rc::clone(&change);
    let chevron = opens.then(|| {
        Icon::new(if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        })
        .small()
        .text_color(if open { c.ink } else { c.muted })
    });
    let head = h_flex()
        .w_full()
        .min_h(px(48.0))
        .px(theme::SPACE_4)
        .child(widgets::switch(
            &label,
            on,
            move |on, window, cx| change(on, window, cx),
            cx,
        ))
        .child(
            // The rest of the head turns it too; the switch has the keyboard.
            h_flex()
                .id("rest")
                .flex_1()
                .self_stretch()
                .justify_end()
                .on_click(move |_, window, cx| turn(&!on, window, cx))
                .children(chevron),
        );
    let aside = if window.viewport_size().width < ROOMY {
        theme::SPACE_4
    } else {
        px(64.0)
    };
    v_flex()
        .id((label.id(), "tile"))
        .w_full()
        .rounded(px(8.0))
        .border_1()
        .border_color(if open { c.accent } else { transparent_black() })
        .bg(c.tile())
        .child(head)
        .children(options.map(|options| {
            div()
                .w_full()
                .pl(aside)
                .pr(theme::SPACE_4)
                .pt(px(2.0))
                .pb(theme::SPACE_4)
                .child(options)
        }))
        .into_any_element()
}

/// What stands behind the tabs of a card: in Studio on a tile of its own.
pub fn behind_tabs(body: impl IntoElement, cx: &App) -> Div {
    let c = Colors::get(cx);
    div()
        .w_full()
        .when(c.skin == Skin::Studio, |panel| {
            panel
                .px(theme::SPACE_4)
                .py(theme::SPACE_3)
                .rounded(px(8.0))
                .bg(c.tile())
        })
        .child(body)
}
