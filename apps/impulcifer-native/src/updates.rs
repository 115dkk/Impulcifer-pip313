//! A newer version: finding out, telling, and on Windows installing it. On macOS
//! and Linux the page of the release opens instead (ADR 0024).

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::{Disableable as _, v_flex};
use gpui_kit::*;

use crate::confirm;
use crate::desk::{
    Desk, InstallKind, JobKind, JobResult, Latest, ProjectLink, Severity, UpdateInfo, UpdateRequest,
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
    /// Whether a newer version was found that the person has not been told of yet.
    untold: bool,
    installing: Latest,
    refused: Option<Trouble>,
    _subscription: Subscription,
}

impl Updates {
    pub fn new(
        desk: Desk,
        install: InstallKind,
        jobs: Entity<Jobs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            desk,
            install,
            checking: Latest::default(),
            asked: false,
            answer: None,
            untold: false,
            installing: Latest::default(),
            refused: None,
            _subscription: cx.observe_in(&jobs, window, |updates, _, window, cx| {
                updates.tell(window, cx);
                cx.notify();
            }),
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
                updates.heard(answer.map_err(Trouble::from), window, cx);
            });
    }

    pub fn heard(
        &mut self,
        answer: Result<UpdateInfo, Trouble>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.untold = matches!(&answer, Ok(info) if info.update_available);
        self.answer = Some(answer);
        self.tell(window, cx);
    }

    /// Tells of the newer version. The person is not disturbed at a job for it: it
    /// waits until the dialog of the job is closed.
    fn tell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.untold && self.jobs.read(cx).shown.is_none() {
            self.untold = false;
            show(&cx.entity(), window, cx);
        }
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

    pub fn download(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.jobs.read(cx).is_free_for(JobKind::Update) {
            return;
        }
        // The dialog of the job takes the place of this one.
        window.close_dialog(cx);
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
            // The dialog of the job says why it did not start.
            |_, _, _, _| {},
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
    pub fn is_staged(&self, cx: &App) -> bool {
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
                    .bg(if c.dark { c.window } else { c.field })
                    .text_size(theme::TEXT_META)
                    .children(notes.lines().map(|line| {
                        div()
                            .min_h(px(18.0))
                            .child(SharedString::from(line.to_owned()))
                    })),
            )
            .into_any_element()
    }

    /// Why the new version could not be put in place.
    pub fn trouble(&self, cx: &App) -> Option<AnyElement> {
        let trouble = self.refused.as_ref()?;
        Some(widgets::problem_note(&trouble.problem(cx), cx).into_any_element())
    }

    fn footer(updates: &Entity<Self>, cx: &App) -> DialogFooter {
        let this = updates.read(cx);
        let free = this.jobs.read(cx).is_free_for(JobKind::Update);
        let busy = this.installing.is_waiting() || !free;
        let later = widgets::button("later", t(cx, "update_button_later"))
            .on_click(|_, window, cx| window.close_dialog(cx));
        let main = if !this.installs_here() {
            let desk = this.desk.clone();
            widgets::main_button("open-release", t(cx, "action_open_release"))
                .on_click(move |_, window, cx| {
                    desk.open_link(ProjectLink::Releases);
                    window.close_dialog(cx);
                })
                .into_any_element()
        } else if this.is_staged(cx) {
            restart_button(updates, cx)
        } else {
            let target = updates.clone();
            widgets::main_button("install", t(cx, "action_install_update"))
                .disabled(busy)
                .on_click(move |_, window, cx| {
                    target.update(cx, |updates, cx| updates.download(window, cx));
                })
                .into_any_element()
        };
        DialogFooter::new().child(later).child(main)
    }
}

/// Ends the app and starts the version that has been downloaded.
pub fn restart_button(updates: &Entity<Updates>, cx: &App) -> AnyElement {
    let target = updates.clone();
    widgets::main_button("restart", t(cx, "action_restart"))
        .disabled(updates.read(cx).installing.is_waiting())
        .on_click(move |_, window, cx| {
            target.update(cx, |updates, cx| updates.restart(window, cx));
        })
        .into_any_element()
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
