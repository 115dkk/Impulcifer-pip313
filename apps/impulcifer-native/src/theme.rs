//! Every colour, size and font of the screen. The values are Coy's tokens
//! (115dkk/Coy, `assets/theme/css/01-tokens.css` and `ui-tokens.css`): neutral
//! greys, hairline borders, and the accent for the one main action of a page,
//! for what is selected, for the focus and for progress.

use std::borrow::Cow;

use gpui_kit::component::{Theme, ThemeColor, ThemeMode};
use gpui_kit::{
    App, Font, FontFallbacks, FontFeatures, FontWeight, Global, Hsla, Pixels, Rgba, SharedString,
    WindowAppearance, px, rgb, rgba,
};

use crate::desk::ThemeChoice;

pub const SPACE_1: Pixels = px(4.0);
pub const SPACE_2: Pixels = px(8.0);
pub const SPACE_3: Pixels = px(12.0);
pub const SPACE_4: Pixels = px(16.0);
pub const SPACE_5: Pixels = px(20.0);
pub const SPACE_6: Pixels = px(24.0);
pub const RADIUS: Pixels = px(6.0);
pub const RADIUS_CARD: Pixels = px(10.0);

/// The type scale: badges, meta lines, everything else, headings, page titles.
pub const TEXT_BADGE: Pixels = px(12.0);
pub const TEXT_META: Pixels = px(13.0);
pub const TEXT_UI: Pixels = px(14.0);
pub const TEXT_HEADING: Pixels = px(15.0);
pub const TEXT_PAGE: Pixels = px(20.0);

/// GPUI Kit sizes its controls in rems. At 16 px a medium control is 32 px high
/// with 14 px text and a small one 24 px, the steps of Coy's scale.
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

/// The roles of the screen's colours.
#[derive(Clone, Debug)]
pub struct Colors {
    pub dark: bool,
    /// Behind the header, the sidebar and the bottom bars.
    pub band: Hsla,
    /// Behind the page.
    pub sheet: Hsla,
    /// Behind fields, menus and dialogs.
    pub base: Hsla,
    pub raised: Hsla,
    /// The head of a card.
    pub plate: Hsla,
    pub text: Hsla,
    pub text_soft: Hsla,
    pub muted: Hsla,
    pub hairline: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    /// The accent as a fill, and the text on it.
    pub accent: Hsla,
    pub accent_text: Hsla,
    pub accent_hover: Hsla,
    pub accent_pressed: Hsla,
    /// The accent as ink: links, the focus ring, the bar of a running job.
    pub accent_ink: Hsla,
    pub accent_wash: Hsla,
    pub danger: Hsla,
    pub danger_wash: Hsla,
    pub warning: Hsla,
    pub warning_wash: Hsla,
    pub success: Hsla,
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
    fn dark() -> Self {
        let (text, base) = (solid(0xe9e9e9), solid(0x222225));
        let (accent, ink) = (solid(0x1967d2), solid(0x5bb0ff));
        let (danger, warning) = (solid(0xff6e69), solid(0xffb52e));
        Self {
            dark: true,
            band: solid(0x18181b),
            sheet: solid(0x111113),
            base,
            raised: solid(0x2a2a2d),
            plate: alpha(0xffffff09),
            text,
            text_soft: text.opacity(0.85),
            muted: solid(0xa8a8a8),
            hairline: alpha(0xffffff17),
            border: alpha(0xffffff20),
            border_strong: alpha(0xffffff3d),
            hover: alpha(0xffffff14),
            pressed: alpha(0xffffff1f),
            accent,
            accent_text: solid(0xffffff),
            accent_hover: mix(accent, 0.86, solid(0xffffff)),
            accent_pressed: mix(accent, 0.86, solid(0x000000)),
            accent_ink: ink,
            accent_wash: ink.opacity(0.14),
            danger,
            danger_wash: danger.opacity(0.1),
            warning,
            warning_wash: warning.opacity(0.1),
            success: solid(0x3ddc6e),
            track: text.opacity(0.13),
            scrim: alpha(0x00000080),
        }
    }

    fn light() -> Self {
        let text = solid(0x222222);
        let (accent, ink) = (solid(0x1967d2), solid(0x0a5fd1));
        let (danger, warning) = (solid(0xc8201f), solid(0xa35200));
        Self {
            dark: false,
            band: solid(0xf7f7f7),
            sheet: solid(0xfcfcfc),
            base: solid(0xffffff),
            raised: solid(0xf3f3f3),
            plate: alpha(0x77777717),
            text,
            text_soft: text.opacity(0.85),
            muted: solid(0x606060),
            hairline: alpha(0x1414141a),
            border: alpha(0x14141426),
            border_strong: alpha(0x1414144d),
            hover: alpha(0x77777717),
            pressed: alpha(0x7777772b),
            accent,
            accent_text: solid(0xffffff),
            accent_hover: mix(accent, 0.86, solid(0xffffff)),
            accent_pressed: mix(accent, 0.86, solid(0x000000)),
            accent_ink: ink,
            accent_wash: ink.opacity(0.1),
            danger,
            danger_wash: danger.opacity(0.1),
            warning,
            warning_wash: warning.opacity(0.1),
            success: solid(0x077528),
            track: solid(0xe4e4e4),
            scrim: alpha(0x14141480),
        }
    }

    pub fn get(cx: &App) -> &Self {
        cx.global::<Self>()
    }
}

/// Lays the roles on every colour of GPUI Kit's own theme.
fn lay_on_kit(c: &Colors, kit: &mut ThemeColor) {
    macro_rules! lay {
        ($($value:expr => $($field:ident)+;)+) => { $($(kit.$field = $value;)+)+ };
    }
    let clear = gpui_kit::transparent_black();
    let over = |ink: Hsla| mix(ink, 0.86, c.text);
    let under = |ink: Hsla| mix(ink, 0.86, c.sheet);
    let light = |ink: Hsla| mix(ink, 0.16, c.sheet);
    let teal = solid(if c.dark { 0x71bcb0 } else { 0x398e82 });
    let gold = solid(if c.dark { 0xd4ba78 } else { 0xa88435 });
    let blue = solid(if c.dark { 0x8fa9d4 } else { 0x4f6fa8 });
    let pink = solid(if c.dark { 0xd58eaa } else { 0xb0557a });
    let purple = solid(if c.dark { 0xb3a3da } else { 0x8066b0 });
    lay! {
        c.sheet => background danger_foreground warning_foreground success_foreground info_foreground;
        c.text => foreground popover_foreground accent_foreground secondary_foreground button_foreground
            button_secondary_foreground sidebar_foreground sidebar_accent_foreground
            sidebar_primary_foreground tab_active_foreground caret group_box_foreground
            table_head_foreground;
        c.muted => muted_foreground table_foot_foreground description_list_label_foreground;
        c.text.opacity(0.67) => tab_foreground;
        c.base => popover secondary button button_secondary;
        c.raised => muted skeleton secondary_hover button_hover button_secondary_hover;
        mix(c.text, 0.12, c.base) => secondary_active button_active button_secondary_active;
        c.border => border input window_border;
        c.border_strong => list_active_border table_active_border;
        c.hairline => title_bar_border status_bar_border sidebar_border table_row_border chart_grid;
        c.hover => accent list_hover table_hover sidebar_accent button_info_hover;
        c.pressed => list_active table_active sidebar_primary button_info_active;
        c.accent => primary button_primary drag_border;
        c.accent_text => primary_foreground button_primary_foreground switch_thumb slider_thumb;
        c.accent_hover => primary_hover button_primary_hover;
        c.accent_pressed => primary_active button_primary_active;
        c.accent_ink => ring link link_hover link_active progress_bar info blue
            button_info_foreground list_highlight_foreground;
        c.accent_ink.opacity(0.32) => selection;
        c.accent.opacity(0.16) => drop_target;
        c.accent_wash => button_info;
        over(c.accent_ink) => info_hover;
        under(c.accent_ink) => info_active;
        c.danger => danger red chart_bearish button_danger_foreground;
        over(c.danger) => danger_hover;
        under(c.danger) => danger_active;
        c.warning => warning yellow button_warning_foreground;
        over(c.warning) => warning_hover;
        under(c.warning) => warning_active;
        c.success => success green chart_bullish button_success_foreground;
        over(c.success) => success_hover;
        under(c.success) => success_active;
        light(c.danger) => red_light button_danger;
        light(c.warning) => yellow_light button_warning;
        light(c.success) => green_light button_success;
        light(c.accent_ink) => blue_light;
        mix(c.text, 0.08, light(c.danger)) => button_danger_hover;
        mix(c.text, 0.12, light(c.danger)) => button_danger_active;
        mix(c.text, 0.08, light(c.warning)) => button_warning_hover;
        mix(c.text, 0.12, light(c.warning)) => button_warning_active;
        mix(c.text, 0.08, light(c.success)) => button_success_hover;
        mix(c.text, 0.12, light(c.success)) => button_success_active;
        c.band => tab_bar title_bar status_bar sidebar;
        c.pressed => tab_active;
        c.hover => tab_bar_segmented;
        c.plate => list_even list_head table_even table_head table_foot group_box
            description_list_label;
        clear => tab list table accordion scrollbar;
        c.text.opacity(0.24) => scrollbar_thumb;
        c.text.opacity(0.42) => scrollbar_thumb_hover;
        c.text.opacity(0.48) => switch;
        c.track => slider_bar;
        c.scrim => overlay;
        blue => chart_1;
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
    }
}

/// Applies the colours and the font of a language to the whole app.
pub fn apply(dark: bool, language: &str, cx: &mut App) {
    let reading = reading(language, cx);
    let family = reading.family.clone();
    cx.set_global(reading);
    let colors = if dark {
        Colors::dark()
    } else {
        Colors::light()
    };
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
    });
    cx.set_global(colors);
    gpui_kit::component::set_locale(match language {
        "zh_CN" => "zh-CN",
        "zh_TW" => "zh-TW",
        other => other,
    });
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
