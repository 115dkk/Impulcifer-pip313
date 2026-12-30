//! Rebuilding output files from the ones that are left: what is there and what is
//! missing first, then the run.

use gpui_kit::component::button::Button;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::*;

use super::{Card, Parts};
use crate::desk::{Check, Desk, JobKind, RecoveryOptions, RecoveryPlan};
use crate::form::{on_typing, text_input, typed};
use crate::jobs::{self, JobNews, Jobs};
use crate::strings::{label, t, tf};
use crate::theme::{self, Colors};
use crate::widgets::{self, Help, Label, Pick, Tone, row, rows};

pub struct Recovery {
    desk: Desk,
    jobs: Entity<Jobs>,
    folder: Entity<InputState>,
    include_hangloose: bool,
    remove_silent_channels: bool,
    /// What would be made of the folder with the options as they are now.
    plan: Check<(String, RecoveryOptions), RecoveryPlan>,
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
        jobs::start(
            &self.jobs,
            JobKind::OutputRecovery,
            |desk, withdrawn, cx| desk.start_recovery(folder, options, withdrawn, cx),
            window,
            cx,
            |_, _, _, _| {},
        );
        cx.notify();
    }

    // ---- What stands on the page

    pub fn parts(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Parts {
        Parts {
            title: t(cx, "studio_recovery_title"),
            subtitle: t(cx, "studio_recovery_subtitle"),
            trouble: None,
            main: Some(self.action(cx)),
            others: Vec::from_iter(widgets::result_button(
                &self.jobs,
                JobKind::OutputRecovery,
                cx,
            )),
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

    fn action(&self, cx: &mut Context<Self>) -> Button {
        let free = self.jobs.read(cx).is_free_for(JobKind::OutputRecovery);
        let ready = self.ready().is_some() && free;
        let button = widgets::main_button("restore", t(cx, "recovery_action"));
        widgets::action(button, cx)
            .disabled(!ready)
            .on_click(cx.listener(|page, _, window, cx| page.restore(window, cx)))
    }

    fn source_card(&self, cx: &App) -> AnyElement {
        let name = label(cx, "recovery_source_label");
        let field = widgets::path_field(
            "recovery-folder",
            name.clone(),
            &self.folder,
            Pick::Folder,
            false,
            cx,
        );
        let help = Help::of(&["recovery_source_hint"], cx);
        row(&Label::new("recovery-folder", name).help(help), field, cx)
    }

    fn options_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let help = Help::of(
            &["recovery_include_hangloose_hint", "recovery_preserve_hint"],
            cx,
        );
        let hangloose =
            Label::new("include-hangloose", t(cx, "recovery_include_hangloose")).help(help);
        let help = Help::of(&["tooltip_remove_silent_channels"], cx);
        let silent =
            Label::new("remove-silent", t(cx, "checkbox_remove_silent_channels")).help(help);
        let lines = [
            widgets::check(
                &hangloose,
                self.include_hangloose,
                cx.listener(|page, on, window, cx| {
                    page.include_hangloose = *on;
                    page.look(window, cx);
                }),
            ),
            widgets::check(
                &silent,
                self.remove_silent_channels,
                cx.listener(|page, on, window, cx| {
                    page.remove_silent_channels = *on;
                    page.look(window, cx);
                }),
            ),
        ];
        rows(lines.map(IntoElement::into_any_element)).into_any_element()
    }

    /// What is there and what is missing.
    fn result_card(&self, cx: &App) -> AnyElement {
        match &self.plan.answer {
            None if self.plan.is_asked() => {
                widgets::muted(t(cx, "recovery_inventory_planning"), cx).into_any_element()
            }
            None => widgets::muted(t(cx, "recovery_idle_detail"), cx).into_any_element(),
            Some(Err(error)) => {
                let problem = crate::problem::problem(error, cx);
                widgets::problem_note(&problem, cx).into_any_element()
            }
            Some(Ok(plan)) => ledger(plan, cx).into_any_element(),
        }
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
            .px(theme::SPACE_3)
            .py(px(5.0))
            .rounded(theme::RADIUS)
            .bg(c.plate())
            .child(widgets::code(name, cx).flex_1().min_w_0().truncate())
            .child(widgets::pill(t(cx, state), tone, cx))
    });
    v_flex()
        .w_full()
        .gap(theme::SPACE_3)
        .child(head)
        .child(v_flex().w_full().gap(px(4.0)).children(files))
}

pub fn source_name(kind: &str) -> &str {
    match kind {
        "hangloose" => "Hangloose",
        "hrir" => "hrir.wav",
        "hesuvi" => "hesuvi.wav",
        "hrir+hesuvi" => "hrir.wav + hesuvi.wav",
        other => other,
    }
}
