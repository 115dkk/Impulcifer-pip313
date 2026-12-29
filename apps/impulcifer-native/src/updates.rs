//! A newer version: finding out, telling, and on Windows installing it. On macOS
//! and Linux the page of the release opens instead (ADR 0024).

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::{Disableable as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::confirm;
use crate::desk::{
    Desk, InstallKind, JobKind, JobResult, JobStatus, Latest, ProjectLink, Severity, UpdateInfo,
    UpdateRequest,
};
use crate::jobs::{self, Jobs};
use crate::problem::Trouble;
use crate::strings::{t, tf};
use crate::theme::{self, Colors};
use crate::widgets;

pub struct Updates {
    desk: Desk,
    jobs: Entity<Jobs>,
    install: InstallKind,
    checking: Latest,
    /// Whether the person asked, and so wants to hear of no news too.
    asked: bool,
    answer: Option<Result<UpdateInfo, Trouble>>,
    installing: Latest,
    refused: Option<Trouble>,
    _subscription: Subscription,
}

impl Updates {
    pub fn new(
        desk: Desk,
        install: InstallKind,
        jobs: Entity<Jobs>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            desk,
            install,
            checking: Latest::default(),
            asked: false,
            answer: None,
            installing: Latest::default(),
            refused: None,
            _subscription: cx.observe(&jobs, |_, _, cx| cx.notify()),
            jobs,
        }
    }

    pub fn is_checking(&self) -> bool {
        self.asked && self.checking.is_waiting()
    }

    /// Looks for a newer version. Unasked, only a newer one is heard of.
    pub fn check(&mut self, asked: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.asked = asked;
        self.answer = None;
        cx.notify();
        let request = self.desk.check_for_updates(cx);
        self.checking
            .ask(request, window, cx, |updates, answer, window, cx| {
                let newer = matches!(&answer, Ok(info) if info.update_available);
                updates.answer = Some(answer.map_err(Trouble::from));
                if newer {
                    show(&cx.entity(), window, cx);
                }
            });
    }

    /// What there is to say on the page about the last check.
    pub fn answer(&self, cx: &App) -> Option<AnyElement> {
        if !self.asked {
            return None;
        }
        Some(match self.answer.as_ref()? {
            Ok(info) if info.update_available => return None,
            Ok(info) => {
                let latest = info.latest_version.as_deref().unwrap_or_default();
                let text = tf(cx, "update_up_to_date", &[("latest", latest)]);
                widgets::note(Severity::Info, text, None, cx).into_any_element()
            }
            Err(trouble) => widgets::problem_note(&trouble.problem(cx), cx).into_any_element(),
        })
    }

    fn found(&self) -> Option<&UpdateInfo> {
        self.answer
            .as_ref()?
            .as_ref()
            .ok()
            .filter(|info| info.update_available)
    }

    fn installs_here(&self) -> bool {
        self.install == InstallKind::Velopack
    }

    fn download(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(info) = self.found() else { return };
        let request = UpdateRequest {
            latest_version: info.latest_version.clone().unwrap_or_default(),
            download_url: info.download_url.clone().unwrap_or_default(),
        };
        self.refused = None;
        jobs::start(
            &self.jobs,
            JobKind::Update,
            |desk, withdrawn, cx| desk.start_update(request, withdrawn, cx),
            window,
            cx,
            |updates, answer, _, _| updates.refused = answer.err().map(Trouble::from),
        );
        cx.notify();
    }

    fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let request = self.desk.apply_update(cx);
        self.installing
            .ask(request, window, cx, |updates, answer, _, cx| match answer {
                // The installer waits for the app to end.
                Ok(()) => cx.quit(),
                Err(error) => updates.refused = Some(error.into()),
            });
        cx.notify();
    }

    /// Whether the new version is downloaded and waits for a restart.
    fn is_staged(&self, cx: &App) -> bool {
        self.jobs
            .read(cx)
            .of(JobKind::Update)
            .is_some_and(|job| match &job.view.result {
                Some(JobResult::Update(result)) => result.requires_restart,
                _ => false,
            })
    }

    fn body(&self, cx: &App) -> AnyElement {
        let c = Colors::get(cx);
        let Some(info) = self.found() else {
            return div().into_any_element();
        };
        let notes = info
            .release_notes
            .clone()
            .filter(|notes| !notes.trim().is_empty())
            .map_or_else(|| t(cx, "update_no_notes"), SharedString::from);
        let versions = tf(
            cx,
            "update_version_info",
            &[
                ("current", &info.current_version),
                ("latest", info.latest_version.as_deref().unwrap_or_default()),
            ],
        );
        let jobs = self.jobs.read(cx);
        let job = jobs.of(JobKind::Update);
        v_flex()
            .w_full()
            .gap(theme::SPACE_3)
            .text_size(theme::TEXT_UI)
            .line_height(px(20.0))
            .child(widgets::code(versions, cx))
            .child(
                div()
                    .font_weight(theme::LABEL)
                    .child(t(cx, "update_release_notes")),
            )
            .child(
                div()
                    .id("release-notes")
                    .h(px(220.0))
                    .w_full()
                    .overflow_y_scroll()
                    .px(theme::SPACE_3)
                    .py(theme::SPACE_2)
                    .rounded(theme::RADIUS)
                    .border_1()
                    .border_color(c.border)
                    .bg(c.base)
                    .text_size(theme::TEXT_META)
                    .children(notes.lines().map(|line| {
                        div()
                            .min_h(px(18.0))
                            .child(SharedString::from(line.to_owned()))
                    })),
            )
            .when_some(job, |column, job| {
                column
                    .child(jobs::progress("update-progress", job, cx))
                    .child(if self.is_staged(cx) {
                        widgets::muted(t(cx, "update_restart_message"), cx)
                    } else if job.view.status == JobStatus::Failed {
                        div().text_color(c.danger).child(jobs::state_line(job, cx))
                    } else {
                        widgets::muted(jobs::state_line(job, cx), cx)
                    })
            })
            .children(
                self.refused
                    .as_ref()
                    .map(|trouble| widgets::problem_note(&trouble.problem(cx), cx)),
            )
            .into_any_element()
    }

    fn footer(updates: &Entity<Self>, cx: &App) -> DialogFooter {
        let this = updates.read(cx);
        let busy = this.installing.is_waiting() || this.jobs.read(cx).busy_with().is_some();
        let later = widgets::button("later", t(cx, "update_button_later"))
            .on_click(|_, window, cx| window.close_dialog(cx));
        let target = updates.clone();
        let main = if !this.installs_here() {
            let desk = this.desk.clone();
            widgets::main_button("open-release", t(cx, "action_open_release")).on_click(
                move |_, window, cx| {
                    desk.open_link(ProjectLink::Releases);
                    window.close_dialog(cx);
                },
            )
        } else if this.is_staged(cx) {
            widgets::main_button("restart", t(cx, "action_restart"))
                .disabled(this.installing.is_waiting())
                .on_click(move |_, window, cx| {
                    target.update(cx, |updates, cx| updates.restart(window, cx));
                })
        } else {
            widgets::main_button("install", t(cx, "action_install_update"))
                .loading(busy)
                .disabled(busy)
                .on_click(move |_, window, cx| {
                    target.update(cx, |updates, cx| updates.download(window, cx));
                })
        };
        DialogFooter::new().child(later).child(main)
    }
}

/// Tells of the version that was found.
fn show(updates: &Entity<Updates>, window: &mut Window, cx: &mut App) {
    let updates = updates.clone();
    // The check answers inside an update of `updates`, which the dialog reads.
    window.defer(cx, move |window, cx| {
        window.open_dialog(cx, move |dialog, _, cx| {
            let body = updates.read(cx).body(cx);
            confirm::with_own_buttons(dialog)
                .width(px(600.0))
                .title(t(cx, "update_new_version"))
                .child(body)
                .footer(Updates::footer(&updates, cx))
        });
    });
}
