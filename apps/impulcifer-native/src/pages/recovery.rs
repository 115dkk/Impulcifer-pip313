//! Rebuilding output files from the ones that are left: what is there and what is
//! missing first, then the run.

use gpui_kit::component::input::InputState;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Card, Parts};
use crate::desk::{
    Check, Desk, JobKind, JobResult, JobStatus, RecoveryOptions, RecoveryPlan, RecoveryResult,
};
use crate::form::{on_typing, text_input, typed};
use crate::jobs::{self, JobNews, Jobs};
use crate::problem::Trouble;
use crate::strings::{label, t, tf};
use crate::theme::{self, Colors};
use crate::widgets::{self, Pick, Tone, row, rows, wide_row};

pub struct Recovery {
    desk: Desk,
    jobs: Entity<Jobs>,
    folder: Entity<InputState>,
    include_hangloose: bool,
    remove_silent_channels: bool,
    /// What would be made of the folder with the options as they are now.
    plan: Check<(String, RecoveryOptions), RecoveryPlan>,
    refused: Option<Trouble>,
    _subscriptions: Vec<Subscription>,
}

impl Recovery {
    pub fn new(
        desk: Desk,
        jobs: Entity<Jobs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let folder = text_input("", window, cx);
        let subscriptions = vec![
            cx.observe(&jobs, |_, _, cx| cx.notify()),
            on_typing(&folder, window, cx, Self::look),
            cx.subscribe_in(&jobs, window, |page, _, news, window, cx| {
                // What was missing is there now.
                if matches!(
                    news,
                    JobNews::Ended(JobKind::OutputRecovery | JobKind::Brir)
                ) {
                    page.plan.forget();
                    page.look(window, cx);
                }
            }),
        ];
        Self {
            desk,
            jobs,
            folder,
            include_hangloose: false,
            remove_silent_channels: false,
            plan: Check::default(),
            refused: None,
            _subscriptions: subscriptions,
        }
    }

    fn options(&self) -> RecoveryOptions {
        RecoveryOptions {
            include_hangloose: self.include_hangloose,
            remove_silent_channels: self.remove_silent_channels,
        }
    }

    /// Looks at the folder again: which files are there, and which would be made.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refused = None;
        let folder = typed(&self.folder, cx);
        let question = (!folder.is_empty()).then(|| (folder, self.options()));
        self.plan.follow(
            question,
            window,
            cx,
            |page: &Self, (folder, options), cx| page.desk.plan_recovery(folder, options, cx),
            |page| &mut page.plan,
        );
        cx.notify();
    }

    /// The folder and the options of the plan on the page, if it has files to make.
    fn ready(&self) -> Option<&(String, RecoveryOptions)> {
        let (question, plan) = self.plan.settled()?;
        (!plan.planned_files.is_empty()).then_some(question)
    }

    fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((folder, options)) = self.ready().cloned() else {
            return;
        };
        self.refused = None;
        jobs::start(
            &self.jobs,
            JobKind::OutputRecovery,
            |desk, withdrawn, cx| desk.start_recovery(folder, options, withdrawn, cx),
            window,
            cx,
            |page, answer, _, _| page.refused = answer.err().map(Trouble::from),
        );
        cx.notify();
    }

    // ---- What stands on the page

    pub fn parts(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Parts {
        Parts {
            title: t(cx, "studio_recovery_title"),
            subtitle: t(cx, "studio_recovery_subtitle"),
            trouble: self.refused.as_ref().map(|trouble| trouble.problem(cx)),
            actions: vec![self.action(cx)],
            cards: vec![
                Card {
                    title: t(cx, "recovery_card_source"),
                    aside: None,
                    body: self.source_card(cx),
                },
                Card {
                    title: t(cx, "recovery_card_options"),
                    aside: None,
                    body: self.options_card(cx),
                },
                Card {
                    title: t(cx, "recovery_card_result"),
                    aside: None,
                    body: self.result_card(cx),
                },
            ],
        }
    }

    fn action(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.jobs.read(cx).busy_with();
        let restoring = busy == Some(JobKind::OutputRecovery);
        let ready = self.ready().is_some() && busy.is_none();
        let key = if restoring {
            "recovery_running_action"
        } else {
            "recovery_action"
        };
        widgets::main_button("restore", t(cx, key))
            .loading(restoring)
            .disabled(!ready)
            .on_click(cx.listener(|page, _, window, cx| page.restore(window, cx)))
            .into_any_element()
    }

    fn source_card(&self, cx: &App) -> AnyElement {
        let folder = label(cx, "recovery_source_label");
        let field = widgets::path_field(
            "recovery-folder",
            folder.clone(),
            &self.folder,
            Pick::Folder,
            cx,
        );
        let hint = t(cx, "recovery_source_hint");
        rows([wide_row(folder, Some(hint), field, cx)], cx).into_any_element()
    }

    fn options_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let hangloose = t(cx, "recovery_include_hangloose");
        let hint = format!(
            "{} {}",
            t(cx, "recovery_include_hangloose_hint"),
            t(cx, "recovery_preserve_hint")
        );
        let silent = t(cx, "checkbox_remove_silent_channels");
        let lines = [
            row(
                hangloose.clone(),
                Some(hint.into()),
                widgets::switch(
                    "include-hangloose",
                    hangloose,
                    self.include_hangloose,
                    cx.listener(|page, on, window, cx| {
                        page.include_hangloose = *on;
                        page.look(window, cx);
                    }),
                ),
                cx,
            ),
            row(
                silent.clone(),
                Some(t(cx, "tooltip_remove_silent_channels")),
                widgets::switch(
                    "remove-silent",
                    silent,
                    self.remove_silent_channels,
                    cx.listener(|page, on, window, cx| {
                        page.remove_silent_channels = *on;
                        page.look(window, cx);
                    }),
                ),
                cx,
            ),
        ];
        rows(lines, cx).into_any_element()
    }

    fn result_card(&self, cx: &App) -> AnyElement {
        let column = v_flex().w_full().py(theme::SPACE_3).gap(theme::SPACE_3);
        let job = self.jobs.read(cx).of(JobKind::OutputRecovery);
        let done = job.and_then(|job| match &job.view.result {
            Some(JobResult::OutputRecovery(result)) => Some(result),
            _ => None,
        });
        let failed = job.filter(|job| job.view.status == JobStatus::Failed);
        let column = column
            .when_some(done, |column, result| {
                column.child(self.outcome(result, cx))
            })
            .children(failed.and_then(|job| {
                let error = job.view.error.as_ref()?;
                Some(widgets::problem_note(
                    &crate::problem::problem(error, cx),
                    cx,
                ))
            }));
        match &self.plan.answer {
            None if self.plan.is_asked() => {
                column.child(widgets::muted(t(cx, "recovery_inventory_planning"), cx))
            }
            None => column.child(widgets::muted(t(cx, "recovery_idle_detail"), cx)),
            Some(Err(error)) => column.child(widgets::problem_note(
                &crate::problem::problem(error, cx),
                cx,
            )),
            Some(Ok(plan)) => column.child(ledger(plan, cx)),
        }
        .into_any_element()
    }

    fn outcome(&self, result: &RecoveryResult, cx: &App) -> Div {
        let text = tf(
            cx,
            "recovery_success_summary",
            &[
                ("source", source_name(&result.source_kind)),
                ("sample_rate", &result.sample_rate.to_string()),
                ("samples", &result.sample_count.to_string()),
                ("created", &result.created_files.len().to_string()),
                ("existing", &result.existing_files.len().to_string()),
            ],
        );
        v_flex().w_full().gap(theme::SPACE_2).child(
            h_flex()
                .w_full()
                .flex_wrap()
                .gap(theme::SPACE_3)
                .child(widgets::pill(
                    t(cx, "webview_status_succeeded"),
                    Tone::Good,
                    cx,
                ))
                .child(widgets::muted(text, cx).flex_1().min_w(px(200.0)))
                .children(widgets::open_output(&self.jobs, &self.desk, cx)),
        )
    }
}

#[cfg(test)]
impl Recovery {
    pub fn folder(&self) -> &Entity<InputState> {
        &self.folder
    }
}

/// Every file of the folder's set, and whether it is there.
fn ledger(plan: &RecoveryPlan, cx: &App) -> Div {
    let c = Colors::get(cx);
    let nothing = plan.planned_files.is_empty();
    let head = v_flex()
        .gap(px(2.0))
        .child(
            div()
                .text_size(theme::TEXT_UI)
                .line_height(px(20.0))
                .font_weight(theme::LABEL)
                .child(t(
                    cx,
                    if nothing {
                        "recovery_inventory_nothing"
                    } else {
                        "recovery_inventory_ready"
                    },
                )),
        )
        .child(widgets::muted(
            tf(
                cx,
                "recovery_inventory_source",
                &[("source", source_name(&plan.source_kind))],
            ),
            cx,
        ));
    let name = |path: &str| {
        let path = path.strip_prefix(&plan.output_dir).unwrap_or(path);
        path.trim_start_matches(['/', '\\']).to_owned()
    };
    let there = plan
        .existing_files
        .iter()
        .map(|path| (name(path), "recovery_ledger_present", Tone::Good));
    let missing = plan
        .planned_files
        .iter()
        .map(|file| (name(&file.path), "recovery_ledger_planned", Tone::Active));
    let files = there.chain(missing).map(|(name, state, tone)| {
        h_flex()
            .w_full()
            .gap(theme::SPACE_3)
            .py(px(5.0))
            .border_t_1()
            .border_color(c.hairline)
            .child(widgets::code(name, cx).flex_1().min_w_0().truncate())
            .child(widgets::pill(t(cx, state), tone, cx))
    });
    v_flex()
        .w_full()
        .gap(theme::SPACE_3)
        .child(head)
        .child(v_flex().w_full().children(files))
}

fn source_name(kind: &str) -> &str {
    match kind {
        "hangloose" => "Hangloose",
        "hrir" => "hrir.wav",
        "hesuvi" => "hesuvi.wav",
        "hrir+hesuvi" => "hrir.wav + hesuvi.wav",
        other => other,
    }
}
