//! How the screen looks and speaks, which one opens at the next start, and where
//! the bundled data lies.

use gpui_kit::component::h_flex;
use gpui_kit::component::input::InputState;
use gpui_kit::*;

use super::{Card, Parts};
use crate::desk::{Desk, Frontend, LANGUAGES, Latest, Preferences, Skin, ThemeChoice};
use crate::form::{Choice, Say, text_input};
use crate::strings::{label, t};
use crate::theme;
use crate::widgets::{self, CHOICE_WIDTH, field, row, rows, wide_row};

/// What the person has chosen. The shell applies and saves it.
pub enum Chosen {
    Skin(Skin),
    Frontend(Frontend),
    Language(&'static str),
    Theme(ThemeChoice),
}

pub struct Settings {
    desk: Desk,
    skin: Choice,
    frontend: Choice,
    language: Choice,
    theme: Choice,
    /// The skin on the screen, whose description stands below its name.
    shown: Skin,
    asking: Latest,
    /// Shown in fields that can be read and copied and not changed.
    data_dir: Entity<InputState>,
    settings_file: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Chosen> for Settings {}

fn keyed(entries: &[(&'static str, &'static str)]) -> Vec<(SharedString, Say)> {
    entries
        .iter()
        .map(|&(value, key)| (value.into(), Say::Key(key)))
        .collect()
}

impl Settings {
    pub fn new(
        desk: Desk,
        preferences: &Preferences,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let skins = keyed(&[
            (Skin::Stable.as_str(), "option_skin_stable"),
            (Skin::Studio.as_str(), "option_skin_studio"),
        ]);
        let frontends = keyed(&[
            (Frontend::Webview.as_str(), "option_frontend_webview"),
            (Frontend::Native.as_str(), "option_frontend_native"),
        ]);
        let themes = keyed(&[
            (ThemeChoice::Dark.as_str(), "option_theme_dark"),
            (ThemeChoice::Light.as_str(), "option_theme_light"),
            (ThemeChoice::System.as_str(), "option_theme_system"),
        ]);
        let languages = LANGUAGES
            .iter()
            .map(|&(code, name)| (code.into(), Say::Text(name.into())))
            .collect();
        let skin = Choice::new(skins, preferences.skin.as_str(), window, cx);
        // What 2.x saved for CustomTkinter opens the WebView screen, which is the
        // first entry.
        let frontend = Choice::new(frontends, preferences.frontend.as_str(), window, cx);
        let language = Choice::new(languages, &preferences.language, window, cx);
        let theme = Choice::new(themes, preferences.theme.as_str(), window, cx);
        let subscriptions = vec![
            skin.on_choice(window, cx, |page, value, _, cx| {
                if let Some(skin) = Skin::parse(&value) {
                    page.shown = skin;
                    cx.emit(Chosen::Skin(skin));
                }
            }),
            frontend.on_choice(window, cx, |_, value, _, cx| {
                if let Some(frontend) = Frontend::parse(&value) {
                    cx.emit(Chosen::Frontend(frontend));
                }
            }),
            language.on_choice(window, cx, |_, value, _, cx| {
                if let Some((code, _)) = LANGUAGES.iter().find(|(code, _)| value == *code) {
                    cx.emit(Chosen::Language(code));
                }
            }),
            theme.on_choice(window, cx, |_, value, _, cx| {
                if let Some(theme) = ThemeChoice::parse(&value) {
                    cx.emit(Chosen::Theme(theme));
                }
            }),
        ];
        let mut page = Self {
            skin,
            frontend,
            language,
            theme,
            shown: preferences.skin,
            asking: Latest::default(),
            data_dir: text_input("", window, cx),
            settings_file: text_input("", window, cx),
            desk,
            _subscriptions: subscriptions,
        };
        let request = page.desk.system_info(cx);
        page.asking
            .ask(request, window, cx, |page, answer, window, cx| {
                let Ok(system) = answer else { return };
                for (state, path) in [
                    (&page.data_dir, system.data_dir),
                    (&page.settings_file, system.settings_path),
                ] {
                    state.update(cx, |state, cx| state.set_value(path, window, cx));
                }
            });
        page
    }

    pub fn translate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for choice in [&mut self.skin, &mut self.frontend, &mut self.theme] {
            choice.translate(window, cx);
        }
    }

    /// The language was chosen somewhere else: in the first question.
    pub fn show_language(&self, code: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.language.choose(code, window, cx);
    }

    pub fn parts(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Parts {
        Parts {
            title: t(cx, "studio_settings_title"),
            subtitle: t(cx, "studio_settings_subtitle"),
            trouble: None,
            actions: Vec::new(),
            cards: vec![
                Card {
                    title: t(cx, "studio_card_appearance"),
                    aside: None,
                    body: self.appearance_card(cx),
                },
                Card {
                    title: t(cx, "section_data_access"),
                    aside: None,
                    body: self.data_card(cx),
                },
            ],
        }
    }

    fn appearance_card(&self, cx: &App) -> AnyElement {
        let skin_help = match self.shown {
            Skin::Stable => "tooltip_skin_stable",
            Skin::Studio => "tooltip_skin_studio",
        };
        let lines = [
            ("skin", "section_skin", Some(skin_help), &self.skin),
            (
                "frontend",
                "section_frontend",
                Some("tooltip_frontend"),
                &self.frontend,
            ),
            ("language", "section_language", None, &self.language),
            ("theme", "section_theme", None, &self.theme),
        ];
        let lines = lines.map(|(id, key, help, choice)| {
            let label = label(cx, key);
            let select = choice.select(id, label.clone());
            let control = div().w(CHOICE_WIDTH).child(select);
            row(label, help.map(|key| t(cx, key)), control, cx)
        });
        rows(lines, cx).into_any_element()
    }

    fn data_card(&self, cx: &App) -> AnyElement {
        let desk = self.desk.clone();
        let open = widgets::button("open-data-folder", t(cx, "button_open_data_folder")).on_click(
            move |_, window, cx| {
                widgets::show_folder(&desk, None, window, cx);
            },
        );
        let folder = label(cx, "label_data_directory");
        let file = label(cx, "label_settings_file");
        let data = h_flex()
            .w_full()
            .flex_wrap()
            .gap(theme::SPACE_2)
            .child(
                div()
                    .flex_1()
                    .min_w(px(220.0))
                    .child(field("data-folder", folder.clone(), &self.data_dir).readonly(true)),
            )
            .child(open);
        let lines = [
            wide_row(
                folder,
                Some(t(cx, "label_data_folder_description")),
                data,
                cx,
            ),
            wide_row(
                file.clone(),
                None,
                field("settings-file", file, &self.settings_file).readonly(true),
                cx,
            ),
        ];
        rows(lines, cx).into_any_element()
    }
}
