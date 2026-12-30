//! What the app is, who made it, what it runs on, and where to read more.

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::*;

use super::{Card, Parts};
use crate::desk::{Bootstrap, Desk, InstallKind, JobKind, Latest, ProjectLink, SystemInfo};
use crate::jobs::Jobs;
use crate::strings::{label, t};
use crate::theme::{self, Colors};
use crate::updates::Updates;
use crate::widgets;

/// Drawn for each size, so that the thin lines survive in the small ones.
static LOGOS: [(f32, &[u8]); 5] = [
    (32.0, include_bytes!("../../../../logo/pulse-32.png")),
    (48.0, include_bytes!("../../../../logo/pulse-48.png")),
    (64.0, include_bytes!("../../../../logo/pulse-64.png")),
    (128.0, include_bytes!("../../../../logo/pulse-128.png")),
    (256.0, include_bytes!("../../../../logo/pulse-256.png")),
];

/// The mark of the app, from the smallest picture that has the pixels for it.
pub fn logo(size: Pixels, window: &Window, cx: &mut App) -> Img {
    struct Logos([Arc<Image>; LOGOS.len()]);
    impl Global for Logos {}
    if !cx.has_global::<Logos>() {
        let decoded =
            LOGOS.map(|(_, png)| Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec())));
        cx.set_global(Logos(decoded));
    }
    let pixels = f32::from(size) * window.scale_factor();
    let fits = LOGOS.iter().position(|(side, _)| *side >= pixels);
    let image = &cx.global::<Logos>().0[fits.unwrap_or(LOGOS.len() - 1)];
    img(Arc::clone(image)).size(size).flex_none()
}

const CONTRIBUTORS: [(&str, &str); 4] = [
    ("Jaakko Pasanen", "contributor_role_original"),
    ("115dkk", "contributor_role_py313"),
    ("LionLion123", "contributor_role_contributor"),
    ("SDC (DCinside)", "contributor_role_contributor"),
];

pub struct Info {
    desk: Desk,
    updates: Entity<Updates>,
    jobs: Entity<Jobs>,
    version: &'static str,
    install: InstallKind,
    asking: Latest,
    system: Option<SystemInfo>,
    _subscription: Subscription,
}

impl Info {
    pub fn new(
        desk: Desk,
        boot: &Bootstrap,
        updates: Entity<Updates>,
        jobs: Entity<Jobs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut page = Self {
            version: boot.version,
            install: boot.install_kind,
            asking: Latest::default(),
            system: None,
            _subscription: cx.observe(&updates, |_, _, cx| cx.notify()),
            updates,
            jobs,
            desk,
        };
        let request = page.desk.system_info(cx);
        page.asking.ask(request, window, cx, |page, answer, _, _| {
            page.system = answer.ok();
        });
        page
    }

    pub fn parts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Parts {
        Parts {
            title: t(cx, "studio_info_title"),
            subtitle: t(cx, "studio_info_subtitle"),
            trouble: None,
            main: None,
            others: Vec::new(),
            cards: vec![
                Card {
                    title: t(cx, "section_about"),
                    aside: None,
                    body: self.about_card(window, cx),
                },
                Card {
                    title: t(cx, "section_contributors"),
                    aside: None,
                    body: contributors_card(cx),
                },
                Card {
                    title: t(cx, "section_system_info"),
                    aside: None,
                    body: self.system_card(cx),
                },
                Card {
                    title: t(cx, "section_project_links"),
                    aside: None,
                    body: self.links_card(cx),
                },
            ],
        }
    }

    fn install_name(&self, cx: &App) -> SharedString {
        match self.install {
            InstallKind::Velopack => t(cx, "info_install_velopack"),
            InstallKind::Dev => t(cx, "info_install_dev"),
            InstallKind::Tauri if cfg!(target_os = "macos") => "app".into(),
            _ => "AppImage".into(),
        }
    }

    fn about_card(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let muted = Colors::get(cx).muted;
        let updates = self.updates.read(cx);
        let checking = updates.is_checking();
        let news = updates.answer(cx);
        let open = |id: &'static str, key: &str, link: ProjectLink, cx: &App| {
            let desk = self.desk.clone();
            widgets::button(id, t(cx, key)).on_click(move |_, _, _| desk.open_link(link))
        };
        let license = open("license", "button_view_license", ProjectLink::License, cx);
        let report = open(
            "report-bug",
            "button_report_bug",
            ProjectLink::ReportBug,
            cx,
        );
        let check = widgets::button("check-updates", t(cx, "button_check_updates"))
            .loading(checking)
            .disabled(checking)
            .on_click(cx.listener(|page, _, window, cx| {
                page.updates
                    .update(cx, |updates, cx| updates.check(true, window, cx));
            }));
        let version = format!("{} · {}", self.version, self.install_name(cx));
        h_flex()
            .w_full()
            .items_start()
            .gap(theme::SPACE_5)
            .child(logo(px(72.0), window, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(theme::SPACE_1)
                    .child(
                        div()
                            .text_size(theme::TEXT_PAGE)
                            .line_height(px(28.0))
                            .font_weight(theme::TITLE)
                            .child("Impulcifer"),
                    )
                    .child(widgets::code(version, cx).text_color(muted))
                    .child(
                        div()
                            .text_size(theme::TEXT_UI)
                            .line_height(px(20.0))
                            .child(t(cx, "app_subtitle")),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .pt(theme::SPACE_3)
                            .gap(theme::SPACE_2)
                            .child(check)
                            .children(widgets::last_result(&self.jobs, JobKind::Update, cx))
                            .child(license)
                            .child(report),
                    )
                    .children(news.map(|news| div().pt(theme::SPACE_2).child(news))),
            )
            .into_any_element()
    }

    fn system_card(&self, cx: &App) -> AnyElement {
        let Some(system) = &self.system else {
            return widgets::muted(t(cx, "chooser_loading"), cx).into_any_element();
        };
        let runtime = |name: &str| {
            system
                .runtime
                .get(name)
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_owned()
        };
        let channel = t(
            cx,
            if system.update_channel == "prerelease" {
                "update_channel_prerelease"
            } else {
                "update_channel_stable"
            },
        );
        let cores = system
            .cpu_count
            .map(|count| count.to_string())
            .unwrap_or_default();
        let facts = [
            ("label_version", system.version.to_owned()),
            ("label_update_channel", channel.to_string()),
            ("label_os", system.os.clone()),
            ("label_cpu_cores", cores),
            ("label_runtime", runtime("toolchain")),
            ("label_shell", runtime("shell")),
        ];
        let cells =
            facts.map(|(key, value)| widgets::fact(label(cx, key), widgets::code(value, cx), cx));
        widgets::facts(cells).into_any_element()
    }

    fn links_card(&self, cx: &App) -> AnyElement {
        let links = [
            (
                "original",
                "button_original_repo",
                ProjectLink::OriginalRepo,
            ),
            ("fork", "button_fork_repo", ProjectLink::ForkRepo),
            ("changelog", "link_changelog", ProjectLink::Changelog),
        ];
        let c = Colors::get(cx).clone();
        let lines = links.map(|(id, key, link)| {
            let name = t(cx, key);
            let desk = self.desk.clone();
            let address = link.url().trim_start_matches("https://");
            h_flex()
                .id(id)
                .role(Role::Link)
                .aria_label(name.clone())
                .aria_description(address)
                .tab_index(0)
                .test_support()
                .w_full()
                .px(theme::SPACE_3)
                .py(theme::SPACE_2)
                .gap(theme::SPACE_3)
                .rounded(theme::RADIUS)
                .border_1()
                .border_color(transparent_black())
                .focus_visible(|style| style.border_color(c.ink))
                .bg(c.plate())
                .hover(|style| style.bg(c.hover))
                .cursor_pointer()
                .on_click(move |_, _, _| desk.open_link(link))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(widgets::label_text(name).text_color(c.ink))
                        .child(widgets::code(address, cx).text_color(c.muted)),
                )
                .child(
                    Icon::new(IconName::ExternalLink)
                        .small()
                        .text_color(c.muted),
                )
        });
        v_flex()
            .w_full()
            .gap(px(6.0))
            .children(lines)
            .into_any_element()
    }
}

fn contributors_card(cx: &App) -> AnyElement {
    let lines = CONTRIBUTORS.map(|(name, role)| {
        h_flex()
            .w_full()
            .flex_wrap()
            .gap_x(theme::SPACE_4)
            .child(widgets::label_text(name.into()).w(px(180.0)))
            .child(widgets::muted(t(cx, role), cx))
    });
    v_flex()
        .w_full()
        .gap(px(10.0))
        .children(lines)
        .into_any_element()
}
