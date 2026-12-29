//! Every colour, size and font of the screen. The colours are the app's own
//! palette, Pulse, which the CustomTkinter screen (`gui/theme/pulse.json`) and the
//! page of the Tauri screen (`ui/styles.css`) share. The accent marks what is
//! selected or on, the main action, links and progress; the fields and the other
//! buttons stay neutral.

use std::borrow::Cow;

use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::{Theme, ThemeColor, ThemeMode};
use gpui_kit::{
    App, Font, FontFallbacks, FontFeatures, FontWeight, Global, Hsla, Pixels, Rgba, SharedString,
    WindowAppearance, px, rgb, rgba,
};

use crate::desk::{Skin, ThemeChoice};

pub const SPACE_1: Pixels = px(4.0);
pub const SPACE_2: Pixels = px(8.0);
pub const SPACE_3: Pixels = px(12.0);
pub const SPACE_4: Pixels = px(16.0);
pub const SPACE_5: Pixels = px(20.0);
pub const SPACE_6: Pixels = px(24.0);
pub const RADIUS: Pixels = px(6.0);
pub const RADIUS_CARD: Pixels = px(12.0);

/// The type scale: badges, meta lines, everything else, headings, page titles.
pub const TEXT_BADGE: Pixels = px(12.0);
pub const TEXT_META: Pixels = px(13.0);
pub const TEXT_UI: Pixels = px(14.0);
pub const TEXT_HEADING: Pixels = px(16.0);
pub const TEXT_PAGE: Pixels = px(24.0);

/// GPUI Kit sizes its controls in rems. At 16 px a medium control is 32 px high
/// with 14 px text and a small one 24 px.
const REM: Pixels = px(16.0);

/// Labels and titles stand out from plain text ([`plain_font`]).
pub const LABEL: FontWeight = FontWeight::SEMIBOLD;
pub const TITLE: FontWeight = FontWeight::BOLD;

const UI_FONT: &str = "Pretendard";
const CODE_FONT: &str = "JetBrains Mono";

/// On Linux GPUI draws a variable font at its default weight only, so the three
/// weights in use are files of their own. JetBrains Mono is variable: its default
/// is the Regular of [`code_font`], the one weight it is used in.
static FONTS: [&[u8]; 4] = [
    include_bytes!("../fonts/Pretendard-Medium.otf"),
    include_bytes!("../fonts/Pretendard-SemiBold.otf"),
    include_bytes!("../fonts/Pretendard-Bold.otf"),
    include_bytes!("../../../font/JetBrainsMono[wght].ttf"),
];

/// The roles of the screen's colours, and the skin they are for.
#[derive(Clone, Debug)]
pub struct Colors {
    pub dark: bool,
    pub skin: Skin,
    /// Behind everything, and the sidebar.
    pub window: Hsla,
    /// The header band, the page and the tiles in a card.
    pub panel: Hsla,
    pub card: Hsla,
    /// The head of a card, the strip of the tabs, neutral buttons.
    pub raised: Hsla,
    pub field: Hsla,
    pub field_line: Hsla,
    pub text: Hsla,
    pub text_soft: Hsla,
    pub muted: Hsla,
    pub disabled: Hsla,
    pub line: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    /// The accent as a line or a mark: boxes, dots, frames, progress.
    pub accent: Hsla,
    /// The accent under white text.
    pub fill: Hsla,
    pub fill_hover: Hsla,
    pub fill_pressed: Hsla,
    pub on_fill: Hsla,
    pub accent_soft: Hsla,
    /// The accent as text: links, the names of neutral buttons, card numbers.
    pub ink: Hsla,
    /// Recording, and what breaks something off.
    pub record: Hsla,
    pub record_hover: Hsla,
    pub record_pressed: Hsla,
    pub danger: Hsla,
    pub danger_wash: Hsla,
    pub warning: Hsla,
    pub warning_wash: Hsla,
    pub success: Hsla,
    /// The marks of the ears.
    pub left: Hsla,
    pub right: Hsla,
    pub track: Hsla,
    pub scrim: Hsla,
}

impl Global for Colors {}

fn solid(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn alpha(hex_with_alpha: u32) -> Hsla {
    rgba(hex_with_alpha).into()
}

/// `share` of `one` and the rest of `other`, both opaque.
fn mix(one: Hsla, share: f32, other: Hsla) -> Hsla {
    let (one, other) = (one.to_rgb(), other.to_rgb());
    let of = |a: f32, b: f32| a * share + b * (1.0 - share);
    Rgba {
        r: of(one.r, other.r),
        g: of(one.g, other.g),
        b: of(one.b, other.b),
        a: 1.0,
    }
    .into()
}

impl Colors {
    pub fn of(dark: bool, skin: Skin) -> Self {
        if dark {
            Self::dark(skin)
        } else {
            Self::light(skin)
        }
    }

    fn dark(skin: Skin) -> Self {
        let panel = solid(0x181b1d);
        let (danger, warning, success) = (solid(0xfb594d), solid(0xe6ac3d), solid(0x4ac776));
        Self {
            dark: true,
            skin,
            window: solid(0x101214),
            panel,
            card: solid(0x23272a),
            raised: solid(0x2b2e31),
            // The fields of Studio stand on its cards, those of Stable on the panel.
            field: solid(match skin {
                Skin::Stable => 0x23272a,
                Skin::Studio => 0x2b2e31,
            }),
            field_line: solid(0x454a52),
            text: solid(0xf3f5f7),
            text_soft: solid(0xb5b8ba),
            muted: solid(0xa3a8ae),
            disabled: solid(0x7f858d),
            line: solid(0x2b2e31),
            hover: solid(0x2f3337),
            pressed: solid(0x3a3f45),
            accent: solid(0x3b82f6),
            fill: solid(0x2563eb),
            fill_hover: solid(0x1d4ed8),
            fill_pressed: solid(0x1e40af),
            on_fill: solid(0xffffff),
            accent_soft: solid(0x1e3a5f),
            ink: solid(0x9ec3ff),
            record: solid(0xdc2626),
            record_hover: solid(0xb91c1c),
            record_pressed: solid(0x991b1b),
            danger,
            danger_wash: mix(danger, 0.12, panel),
            warning,
            warning_wash: mix(warning, 0.12, panel),
            success,
            left: solid(0x60a5fa),
            right: solid(0xf87171),
            track: solid(0x454a52),
            scrim: alpha(0x000000a6),
        }
    }

    /// The accent, the green, the yellow and the red of the palette are too light
    /// for text on its greys; as text they are two steps darker here.
    fn light(skin: Skin) -> Self {
        let (danger, warning, success) = (solid(0xb91c1c), solid(0x92400e), solid(0x166534));
        let white = solid(0xffffff);
        Self {
            dark: false,
            skin,
            window: solid(0xf3f5f7),
            panel: solid(0xe6e8eb),
            card: solid(0xdde0e3),
            raised: solid(0xcdd0d3),
            field: white,
            field_line: solid(0xb5b8ba),
            text: solid(0x15171b),
            text_soft: solid(0x3a3d42),
            muted: solid(0x5f6368),
            disabled: solid(0x8b9198),
            line: solid(0xcdd0d3),
            hover: solid(0xf3f5f7),
            pressed: solid(0xdde0e3),
            accent: solid(0x3b82f6),
            fill: solid(0x2563eb),
            fill_hover: solid(0x1d4ed8),
            fill_pressed: solid(0x1e40af),
            on_fill: white,
            accent_soft: solid(0xdbeafe),
            ink: solid(0x1d4ed8),
            record: solid(0xdc2626),
            record_hover: solid(0xb91c1c),
            record_pressed: solid(0x991b1b),
            danger,
            danger_wash: mix(danger, 0.1, white),
            warning,
            warning_wash: mix(solid(0xd97706), 0.14, white),
            success,
            left: solid(0x2563eb),
            right: solid(0xdc2626),
            track: solid(0xb5b8ba),
            scrim: alpha(0x15171b80),
        }
    }

    pub fn get(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    /// Behind an option on a card of Studio.
    pub fn tile(&self) -> Hsla {
        if self.dark { self.panel } else { self.window }
    }

    /// Behind a fact or a line of a table, on whatever it stands.
    pub fn plate(&self) -> Hsla {
        match (self.dark, self.skin) {
            (true, Skin::Stable) => self.card,
            (true, Skin::Studio) => self.raised,
            (false, _) => self.window,
        }
    }

    /// What a neutral button is filled with: in the light theme it is a field.
    fn button(&self) -> Hsla {
        if self.dark { self.raised } else { self.field }
    }
}

/// Lays the roles on every colour of GPUI Kit's own theme.
fn lay_on_kit(c: &Colors, kit: &mut ThemeColor) {
    macro_rules! lay {
        ($($value:expr => $($field:ident)+;)+) => { $($(kit.$field = $value;)+)+ };
    }
    let clear = gpui_kit::transparent_black();
    let over = |ink: Hsla| mix(ink, 0.86, c.text);
    let under = |ink: Hsla| mix(ink, 0.86, c.panel);
    let light = |ink: Hsla| mix(ink, 0.16, c.panel);
    let popover = if c.dark { c.card } else { c.field };
    let teal = solid(if c.dark { 0x71bcb0 } else { 0x398e82 });
    let gold = solid(if c.dark { 0xd4ba78 } else { 0xa88435 });
    let purple = solid(if c.dark { 0xb3a3da } else { 0x8066b0 });
    let pink = solid(if c.dark { 0xd58eaa } else { 0xb0557a });
    lay! {
        c.panel => background danger_foreground warning_foreground success_foreground info_foreground;
        c.text => foreground popover_foreground accent_foreground secondary_foreground
            button_secondary_foreground sidebar_foreground sidebar_accent_foreground
            sidebar_primary_foreground tab_active_foreground caret group_box_foreground
            table_head_foreground;
        c.ink => button_foreground;
        c.muted => muted_foreground table_foot_foreground description_list_label_foreground;
        c.text_soft => tab_foreground;
        popover => popover;
        c.button() => secondary button button_secondary;
        c.raised => muted skeleton;
        c.hover => secondary_hover button_hover button_secondary_hover;
        c.pressed => secondary_active button_active button_secondary_active;
        c.field_line => border input window_border list_active_border table_active_border;
        c.line => title_bar_border status_bar_border sidebar_border table_row_border chart_grid;
        c.hover => accent list_hover table_hover sidebar_accent button_info_hover;
        c.accent_soft => list_active table_active sidebar_primary button_info_active;
        c.fill => primary button_primary drag_border;
        c.on_fill => primary_foreground button_primary_foreground switch_thumb slider_thumb;
        c.fill_hover => primary_hover button_primary_hover;
        c.fill_pressed => primary_active button_primary_active;
        c.accent => ring progress_bar info blue;
        c.ink => link link_hover link_active button_info_foreground list_highlight_foreground;
        c.accent.opacity(0.32) => selection;
        c.accent.opacity(0.16) => drop_target;
        c.accent_soft => button_info;
        over(c.accent) => info_hover;
        under(c.accent) => info_active;
        c.danger => danger red chart_bearish;
        over(c.danger) => danger_hover;
        under(c.danger) => danger_active;
        c.warning => warning yellow button_warning_foreground;
        over(c.warning) => warning_hover;
        under(c.warning) => warning_active;
        c.success => success green chart_bullish button_success_foreground;
        over(c.success) => success_hover;
        under(c.success) => success_active;
        light(c.danger) => red_light;
        light(c.warning) => yellow_light button_warning;
        light(c.success) => green_light button_success;
        light(c.accent) => blue_light;
        c.record => button_danger;
        c.on_fill => button_danger_foreground;
        c.record_hover => button_danger_hover;
        c.record_pressed => button_danger_active;
        mix(c.text, 0.08, light(c.warning)) => button_warning_hover;
        mix(c.text, 0.12, light(c.warning)) => button_warning_active;
        mix(c.text, 0.08, light(c.success)) => button_success_hover;
        mix(c.text, 0.12, light(c.success)) => button_success_active;
        c.panel => tab_bar title_bar status_bar;
        c.window => sidebar;
        c.pressed => tab_active;
        c.raised => tab_bar_segmented;
        c.card => list_even list_head table_even table_head table_foot group_box
            description_list_label;
        clear => tab list table accordion scrollbar;
        c.text.opacity(0.24) => scrollbar_thumb;
        c.text.opacity(0.42) => scrollbar_thumb_hover;
        c.disabled => switch;
        c.track => slider_bar;
        c.scrim => overlay;
        c.left => chart_1;
        teal => chart_2 cyan;
        gold => chart_3;
        purple => chart_4 magenta;
        pink => chart_5;
        light(teal) => cyan_light;
        light(purple) => magenta_light;
    }
}

/// Dark or light: `System` follows the window, the others hold whatever it says.
pub fn is_dark(choice: ThemeChoice, window: WindowAppearance) -> bool {
    match choice {
        ThemeChoice::Dark => true,
        ThemeChoice::Light => false,
        ThemeChoice::System => matches!(
            window,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    }
}

pub fn load_fonts(cx: &App) {
    let files = FONTS.map(Cow::Borrowed).to_vec();
    if let Err(error) = cx.text_system().add_fonts(files) {
        eprintln!("the built-in fonts did not load: {error:#}");
    }
}

/// What the language of the screen is written in.
struct Reading {
    family: SharedString,
    plain: FontWeight,
    /// For characters that the family and the font of figures lack.
    rest: FontFallbacks,
    /// The column of the labels: the East Asian ones are short.
    labels: Pixels,
}

impl Global for Reading {}

/// The system's fonts for the Chinese characters of a language, each with that
/// language's forms of the shared ones.
fn system_fonts(language: &str) -> &'static [&'static str] {
    match language {
        "zh_CN" => &["Microsoft YaHei UI", "PingFang SC", "Noto Sans CJK SC"],
        "zh_TW" => &["Microsoft JhengHei UI", "PingFang TC", "Noto Sans CJK TC"],
        "ja" => &["Yu Gothic UI", "Hiragino Sans", "Noto Sans CJK JP"],
        _ => &["Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans CJK KR"],
    }
}

/// Japanese and Chinese are written in the system's font altogether. Pretendard
/// has kana and the punctuation but no Chinese characters, whose cut would add 12
/// MB to the program: beside it, one word would mix two fonts and two weights.
fn reading(language: &str, cx: &App) -> Reading {
    let system = system_fonts(language);
    let installed = || {
        let names = cx.text_system().all_font_names();
        let known = |font: &&&str| names.iter().any(|name| name == **font);
        system.iter().find(known).copied()
    };
    let own = ["ja", "zh_CN", "zh_TW"]
        .contains(&language)
        .then(installed)
        .flatten();
    Reading {
        family: SharedString::new_static(own.unwrap_or(UI_FONT)),
        // Pretendard's Regular is thin for Korean on a screen, so it is one step
        // up, as in Coy. The system's fonts have no Medium on Windows.
        plain: match own {
            Some(_) => FontWeight::NORMAL,
            None => FontWeight::MEDIUM,
        },
        rest: FontFallbacks::from_fonts(system.iter().map(|&font| font.to_owned()).collect()),
        labels: match language {
            "ko" | "ja" | "zh_CN" | "zh_TW" => px(188.0),
            _ => px(204.0),
        },
    }
}

/// Applies the colours of a skin and the font of a language to the whole app.
pub fn apply(dark: bool, skin: Skin, language: &str, cx: &mut App) {
    let reading = reading(language, cx);
    let family = reading.family.clone();
    cx.set_global(reading);
    let colors = Colors::of(dark, skin);
    // Loading a mode replaces the colours, so they are laid on after it.
    Theme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        None,
        cx,
    );
    Theme::update(cx, |theme| {
        lay_on_kit(&colors, &mut theme.colors);
        theme.font_size = REM;
        theme.font_family = family;
        theme.mono_font_family = CODE_FONT.into();
        theme.mono_font_size = TEXT_META;
        theme.radius = RADIUS;
        theme.radius_lg = RADIUS_CARD;
        theme.shadow = false;
        // Nothing else says that a page goes on below the edge of the window.
        theme.scrollbar_mode = ScrollbarMode::Always;
    });
    cx.set_global(colors);
    gpui_kit::component::set_locale(match language {
        "zh_CN" => "zh-CN",
        "zh_TW" => "zh-TW",
        other => other,
    });
}

pub fn label_width(cx: &App) -> Pixels {
    cx.global::<Reading>().labels
}

/// The font of everything that is read.
pub fn plain_font(cx: &App) -> Font {
    let reading = cx.global::<Reading>();
    Font {
        weight: reading.plain,
        features: as_written(),
        fallbacks: Some(reading.rest.clone()),
        ..gpui_kit::font(reading.family.clone())
    }
}

/// The font of paths, codes and figures.
pub fn code_font(cx: &App) -> Font {
    Font {
        weight: FontWeight::NORMAL,
        features: as_written(),
        fallbacks: Some(cx.global::<Reading>().rest.clone()),
        ..gpui_kit::font(CODE_FONT)
    }
}

/// `->` stays two characters: Pretendard and JetBrains Mono would join it.
fn as_written() -> FontFeatures {
    let off = ["calt", "clig", "liga"].map(|feature| (feature.to_owned(), 0));
    FontFeatures(std::sync::Arc::new(off.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2: relative luminance, and the contrast of two colours.
    fn contrast(one: Hsla, other: Hsla) -> f32 {
        let light = |color: Hsla| {
            let color = color.to_rgb();
            let part = |c: f32| {
                if c <= 0.039_28 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(color.r) + 0.7152 * part(color.g) + 0.0722 * part(color.b)
        };
        let (one, other) = (light(one), light(other));
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    #[test]
    fn text_can_be_read_on_everything_it_stands_on() {
        for (dark, skin) in [
            (true, Skin::Stable),
            (true, Skin::Studio),
            (false, Skin::Stable),
            (false, Skin::Studio),
        ] {
            let c = Colors::of(dark, skin);
            let grounds = [c.window, c.panel, c.card];
            let words = [c.text, c.text_soft, c.muted, c.ink];
            let states = [c.success, c.warning, c.danger];
            let mut pairs: Vec<(Hsla, Hsla)> = grounds
                .iter()
                .flat_map(|ground| words.iter().chain(&states).map(|ink| (*ink, *ground)))
                .collect();
            pairs.extend([
                (c.text, c.raised),
                (c.text_soft, c.raised),
                (c.text, c.field),
                (c.muted, c.field),
                (c.text, c.hover),
                (c.ink, c.button()),
                (c.ink, c.hover),
                (c.text, c.accent_soft),
                (c.text_soft, c.accent_soft),
                (c.ink, c.accent_soft),
                (c.on_fill, c.fill),
                (c.on_fill, c.fill_hover),
                (c.on_fill, c.record),
                (c.on_fill, c.record_hover),
                (c.text, c.danger_wash),
                (c.muted, c.danger_wash),
                (c.text, c.warning_wash),
                (c.muted, c.warning_wash),
            ]);
            for (ink, ground) in pairs {
                let found = contrast(ink, ground);
                assert!(
                    found >= 4.5,
                    "{found:.2} (dark {dark}, {skin:?}): {ink:?} on {ground:?}"
                );
            }
        }
    }
}
