//! The two arrangements of the pages. A skin is given what stands on the page and
//! holds nothing itself: `Stable` puts tabs above and the actions below, `Studio`
//! a sidebar beside and the actions into the head of the page.

use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::pages::info::logo;
use crate::pages::{Card, Page, Parts};
use crate::shell::Shell;
use crate::strings::t;
use crate::theme::{self, Colors};
use crate::widgets;

/// The window's own strip at the top, which the shell lays over both skins.
pub const TITLE_BAR: Pixels = px(34.0);
const HEADER: Pixels = px(72.0);
const SIDEBAR: Pixels = px(200.0);
/// Lines of a form longer than this are hard to follow from label to control.
const PAGE_WIDTH: Pixels = px(880.0);

/// Room for the buttons macOS puts into the corner.
fn corner() -> Pixels {
    if cfg!(target_os = "macos") {
        px(80.0)
    } else {
        theme::SPACE_5
    }
}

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
        .bg(c.band)
        .child(logo(px(32.0), window, cx))
        .child(
            v_flex()
                .min_w_0()
                .child(
                    div()
                        .text_size(theme::TEXT_PAGE)
                        .line_height(px(26.0))
                        .font_weight(theme::TITLE)
                        .child("Impulcifer"),
                )
                .child(widgets::muted(t(cx, "app_subtitle"), cx)),
        );
    let at = Page::ALL.iter().position(|known| *known == page);
    let tabs = TabBar::new("pages")
        .segmented()
        .selected_index(at.unwrap_or(0))
        .children(Page::ALL.map(|page| Tab::new().label(page.name(cx))))
        .on_click(cx.listener(|shell, at: &usize, _, cx| shell.go(Page::ALL[*at], cx)));
    let cards = parts.cards.into_iter().map(|card| {
        let Card { title, aside, body } = card;
        frame(cx)
            .px(theme::SPACE_5)
            .child(
                h_flex()
                    .w_full()
                    .h(px(44.0))
                    .justify_between()
                    .child(heading(title))
                    .children(aside),
            )
            .child(div().w_full().pb(theme::SPACE_1).child(body))
            .into_any_element()
    });
    let cards: Vec<_> = cards.collect();
    let foot = (!parts.actions.is_empty()).then(|| {
        v_flex()
            .w_full()
            .flex_none()
            .px(theme::SPACE_5)
            .py(theme::SPACE_3)
            .gap(theme::SPACE_3)
            .border_t_1()
            .border_color(c.hairline)
            .bg(c.band)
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
                    .justify_end()
                    .gap(theme::SPACE_2)
                    .children(parts.actions),
            )
    });
    v_flex()
        .size_full()
        .child(header)
        .child(
            h_flex()
                .w_full()
                .flex_none()
                .justify_center()
                .px(theme::SPACE_5)
                .pb(theme::SPACE_3)
                .bg(c.band)
                .border_b_1()
                .border_color(c.hairline)
                .child(tabs),
        )
        .child(scrolling(page, scroll, cards, window, cx))
        .children(foot)
        .into_any_element()
}

pub fn studio(
    parts: Parts,
    page: Page,
    version: &'static str,
    scroll: &ScrollHandle,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let c = Colors::get(cx).clone();
    let brand = h_flex()
        .w_full()
        .pt(if cfg!(target_os = "macos") {
            TITLE_BAR
        } else {
            theme::SPACE_4
        })
        .px(theme::SPACE_3)
        .pb(theme::SPACE_4)
        .gap(px(10.0))
        .child(logo(px(28.0), window, cx))
        .child(
            v_flex()
                .child(heading("Impulcifer".into()))
                .child(widgets::code(format!("v{version}"), cx).text_color(c.muted)),
        );
    let pages: Vec<_> = Page::ALL
        .map(|item| nav_item(item, item == page, &c, cx))
        .into();
    let sidebar = v_flex()
        .w(SIDEBAR)
        .h_full()
        .flex_none()
        .bg(c.band)
        .border_r_1()
        .border_color(c.hairline)
        .child(brand)
        .child(
            v_flex()
                .id("pages")
                .role(Role::TabList)
                .w_full()
                .px(theme::SPACE_2)
                .gap(px(2.0))
                .children(pages),
        );
    let cards = parts.cards.into_iter().enumerate().map(|(at, card)| {
        let Card { title, aside, body } = card;
        let number = div()
            .px(px(6.0))
            .rounded(px(3.0))
            .bg(c.hover)
            .child(widgets::code(format!("{:02}", at + 1), cx).text_color(c.muted));
        frame(cx)
            .child(
                h_flex()
                    .w_full()
                    // The frame's own corners, one hairline further in.
                    .rounded_t(theme::RADIUS_CARD - px(1.0))
                    .min_h(px(44.0))
                    .px(theme::SPACE_4)
                    .gap(px(10.0))
                    .bg(c.plate)
                    .border_b_1()
                    .border_color(c.hairline)
                    .child(number)
                    .child(div().flex_1().min_w_0().child(heading(title)))
                    .children(aside),
            )
            .child(
                div()
                    .w_full()
                    .px(theme::SPACE_4)
                    .py(theme::SPACE_1)
                    .child(body),
            )
            .into_any_element()
    });
    let cards: Vec<_> = cards.collect();
    let head = v_flex()
        .w_full()
        .max_w(PAGE_WIDTH)
        .mx_auto()
        .flex_none()
        .pt(TITLE_BAR)
        .px(theme::SPACE_5)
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
                        .min_w(px(240.0))
                        .child(
                            div()
                                .text_size(theme::TEXT_PAGE)
                                .line_height(px(28.0))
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
                        .children(parts.actions),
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
        .child(sidebar)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(head)
                .child(scrolling(page, scroll, cards, window, cx)),
        )
        .into_any_element()
}

fn nav_item(page: Page, chosen: bool, c: &Colors, cx: &mut Context<Shell>) -> AnyElement {
    let ring = c.accent_ink;
    let (ink, icon_ink) = if chosen {
        (c.text, c.accent_ink)
    } else {
        (c.text_soft, c.muted)
    };
    let name = page.name(cx);
    h_flex()
        .id(page.id())
        .role(Role::Tab)
        .aria_label(name.clone())
        .aria_selected(chosen)
        .tab_index(0)
        .test_support()
        .w_full()
        .h(px(36.0))
        .px(px(10.0))
        .gap(px(10.0))
        .rounded(theme::RADIUS)
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |style| style.border_color(ring))
        .text_color(ink)
        .text_size(theme::TEXT_UI)
        .when(chosen, |item| item.bg(c.pressed).font_weight(theme::LABEL))
        .when(!chosen, |item| {
            let hover = c.hover;
            item.hover(move |style| style.bg(hover))
        })
        .child(Icon::new(page.icon()).small().text_color(icon_ink))
        .child(div().min_w_0().truncate().child(name))
        .on_click(cx.listener(move |shell, _, _, cx| shell.go(page, cx)))
        .into_any_element()
}

fn heading(text: SharedString) -> Div {
    div()
        .text_size(theme::TEXT_HEADING)
        .line_height(px(20.0))
        .font_weight(theme::TITLE)
        .child(text)
}

/// A card: a hairline frame without a fill of its own.
fn frame(cx: &App) -> Div {
    v_flex()
        .w_full()
        .flex_none()
        .rounded(theme::RADIUS_CARD)
        .border_1()
        .border_color(Colors::get(cx).hairline)
}

/// The cards below each other, as far down as the person has scrolled.
fn scrolling(
    page: Page,
    scroll: &ScrollHandle,
    cards: Vec<AnyElement>,
    _: &mut Window,
    _: &mut App,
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
                        .px(theme::SPACE_5)
                        .py(theme::SPACE_4)
                        .gap(theme::SPACE_4)
                        .children(cards),
                ),
        )
        .vertical_scrollbar(scroll)
}
