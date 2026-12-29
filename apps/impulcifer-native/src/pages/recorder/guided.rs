//! Measuring more speaker positions than there are loudspeakers: the person sits
//! on a swivel chair and turns between the recordings, step by step. The plans
//! come from the service; what a step still needs is the person, so each one
//! begins with a countdown.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Recorder, ShowEnd, Take};
use crate::desk::{
    CheckResult, GuidedTake, JobKind, JobStatus, Mode, RecordingOptions, RecordingResult,
    RecordingSource, Severity,
};
use crate::form::Say;
use crate::jobs;
use crate::strings::{label, t, tf};
use crate::theme::{self, Colors};
use crate::widgets::{self, note};

/// The time to turn and to hold still, with the screen perhaps behind the person.
const COUNTDOWN: u32 = 8;
/// Most rooms are measured for this one; 9.1 adds the wide speakers.
const TARGET: &str = "7.1";

/// A step in the folder it is recorded into: the same step elsewhere is another.
pub(super) type StepKey = (String, String, String, usize);

struct Countdown {
    left: u32,
    take: Take,
    _task: Task<()>,
}

#[derive(Default)]
pub struct Guided {
    step: usize,
    /// What the checks said about the steps recorded so far.
    outcomes: HashMap<StepKey, Vec<CheckResult>>,
    countdown: Option<Countdown>,
    /// The step that the last recording is for, while it runs and afterwards. None
    /// for a recording outside a plan.
    pub(super) recorded: Option<StepKey>,
}

fn direction(azimuth: f64, cx: &App) -> SharedString {
    let angle = azimuth.abs().round();
    if angle == 0.0 {
        return t(cx, "guided_dir_ahead");
    }
    if angle == 180.0 {
        return t(cx, "guided_dir_behind");
    }
    let side = if azimuth > 0.0 {
        "guided_dir_left"
    } else {
        "guided_dir_right"
    };
    tf(cx, side, &[("angle", &angle.to_string())])
}

/// How to sit for a step, and the ear to aim with where a speaker is at the side.
fn instruction(plan: &str, take: &GuidedTake, cx: &App) -> SharedString {
    let one = plan == "mono";
    let yaw = take.yaw.round();
    let first = take.sources.iter().find(|source| source.output == 0);
    let ahead = first.is_some_and(|source| source.azimuth.round() == 0.0);
    let turn = if yaw == 0.0 {
        t(
            cx,
            if one {
                "guided_face_speaker"
            } else {
                "guided_face_between"
            },
        )
    } else if !one && ahead {
        t(cx, "guided_face_left_speaker")
    } else if yaw.abs() == 180.0 {
        t(cx, "guided_turn_around")
    } else {
        let side = if yaw > 0.0 {
            "guided_turn_left"
        } else {
            "guided_turn_right"
        };
        tf(cx, side, &[("degrees", &yaw.abs().to_string())])
    };
    let beside = first.filter(|source| source.azimuth.abs().round() == 90.0);
    let ear = beside.map(|source| match (one, source.azimuth > 0.0) {
        (true, true) => "guided_ear_speaker_left",
        (true, false) => "guided_ear_speaker_right",
        (false, true) => "guided_ear_left_speaker_left",
        (false, false) => "guided_ear_left_speaker_right",
    });
    match ear {
        Some(ear) => format!("{turn} {}", t(cx, ear)).into(),
        None => turn,
    }
}

impl Recorder {
    /// The plan of the method that was chosen; None while every speaker stands in
    /// its own place.
    pub(super) fn plan(&self, cx: &App) -> Option<&[GuidedTake]> {
        let (method, target) = (self.method.value(cx), self.target.value(cx));
        let setup = self.boot.guided.iter().find(|setup| method == setup.id)?;
        let plan = setup.plans.iter().find(|(id, _)| target == *id);
        plan.map(|(_, takes)| takes.as_slice())
    }

    pub(super) fn step(&self, cx: &App) -> Option<&GuidedTake> {
        self.plan(cx)?.get(self.guided.step)
    }

    pub(super) fn is_counting(&self) -> bool {
        self.guided.countdown.is_some()
    }

    fn step_key(&self, step: usize, cx: &App) -> StepKey {
        (
            self.folder_key(cx),
            self.method.value(cx).to_string(),
            self.target.value(cx).to_string(),
            step,
        )
    }

    /// Another method, with the layouts it can measure.
    pub(super) fn method_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let method = self.method.value(cx);
        let setup = self.boot.guided.iter().find(|setup| method == setup.id);
        let targets: Vec<_> = setup
            .into_iter()
            .flat_map(|setup| &setup.plans)
            .map(|(id, _)| (SharedString::from(*id), Say::Text((*id).into())))
            .collect();
        let known = targets.iter().any(|(id, _)| *id == self.target.value(cx));
        let guided = !targets.is_empty();
        self.target.offer(targets, window, cx);
        if !known {
            self.target.choose(TARGET, window, cx);
        }
        // A step plays its own speakers, which no file knows.
        self.source.offer(super::sources(!guided), window, cx);
        self.go_to_step(0, window, cx);
    }

    pub(super) fn go_to_step(&mut self, step: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.guided.countdown = None;
        self.guided.step = step;
        self.look(window, cx);
        cx.notify();
    }

    pub(super) fn stop_counting(&mut self, cx: &mut Context<Self>) {
        self.guided.countdown = None;
        cx.notify();
    }

    /// The request of the step: its speakers, and the angles they should be heard
    /// from, by which the service checks the turn.
    pub(super) fn step_request(
        &self,
        mut request: RecordingOptions,
        take: &GuidedTake,
    ) -> RecordingOptions {
        if let RecordingSource::Sweep(sweep) = &mut request.source {
            sweep.speakers = take.speakers.iter().map(|&name| name.into()).collect();
            sweep.tracks = take.tracks.into();
        }
        let angles = take.sources.iter();
        let angles = angles.map(|source| (source.speaker.to_owned(), source.azimuth));
        request.expected_azimuths = Some(angles.collect::<BTreeMap<_, _>>());
        request
    }

    /// Counts down, then records the step as everything is entered now.
    pub(super) fn record_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refused = None;
        cx.notify();
        let request = match self.request(Mode::Speakers, cx) {
            Ok(request) => request,
            Err(trouble) => {
                self.refused = Some(trouble);
                return;
            }
        };
        let step = Some(self.step_key(self.guided.step, cx));
        let task = cx.spawn_in(window, async move |page, cx| {
            loop {
                let second = cx.background_executor().timer(Duration::from_secs(1));
                second.await;
                let over = page.update_in(cx, |page, window, cx| page.tick(window, cx));
                if over.unwrap_or(true) {
                    return;
                }
            }
        });
        self.guided.countdown = Some(Countdown {
            left: COUNTDOWN,
            take: Take { request, step },
            _task: task,
        });
        cx.emit(ShowEnd);
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        cx.notify();
        let Some(countdown) = &mut self.guided.countdown else {
            return true;
        };
        countdown.left -= 1;
        if countdown.left > 0 {
            return false;
        }
        // Another job may have started meanwhile; this step does not then.
        if let Some(Countdown { take, .. }) = self.guided.countdown.take() {
            self.start(take, window, cx);
        }
        true
    }

    /// Whether the last recording is a step of the plan on the page, which shows
    /// what the checks said about it.
    pub(super) fn shows_recorded_step(&self, cx: &App) -> bool {
        let step = self.guided.recorded.as_ref();
        self.plan(cx).is_some() && step.is_some_and(|step| *step == self.step_key(step.3, cx))
    }

    /// A clean step moves on to the next one that is not recorded yet. One with
    /// warnings stays, so that they are read and it can be recorded again.
    pub(super) fn step_ended(
        &mut self,
        result: Option<&RecordingResult>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(key), Some(result)) = (self.guided.recorded.clone(), result) else {
            return;
        };
        let clean = result.checks.is_empty();
        let current = key == self.step_key(self.guided.step, cx);
        self.guided.outcomes.insert(key, result.checks.clone());
        let steps = self.plan(cx).map_or(0, <[_]>::len);
        let next = (self.guided.step + 1..steps)
            .find(|&step| !self.guided.outcomes.contains_key(&self.step_key(step, cx)));
        if let Some(next) = next.filter(|_| clean && current) {
            self.go_to_step(next, window, cx);
        }
    }

    fn outcome(&self, step: usize, cx: &App) -> Option<&[CheckResult]> {
        let outcome = self.guided.outcomes.get(&self.step_key(step, cx))?;
        Some(outcome)
    }

    /// The countdown while it runs, with the way out of it.
    pub(super) fn countdown(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let left = self.guided.countdown.as_ref()?.left.to_string();
        let text = tf(cx, "guided_countdown", &[("seconds", &left)]);
        let cancel = widgets::button("cancel-countdown", t(cx, "button_cancel"))
            .on_click(cx.listener(|page, _, _, cx| page.stop_counting(cx)));
        Some(
            h_flex()
                .id("countdown")
                .role(Role::Status)
                .aria_label(text.clone())
                .flex_1()
                .min_w_0()
                .justify_end()
                .gap(theme::SPACE_3)
                .child(
                    div()
                        .min_w_0()
                        .text_size(theme::TEXT_UI)
                        .line_height(px(20.0))
                        .font_weight(theme::LABEL)
                        .child(text),
                )
                .child(cancel)
                .into_any_element(),
        )
    }

    /// The steps of the plan beside what to do for the one that is chosen.
    pub(super) fn guided_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let takes: Vec<GuidedTake> = self.plan(cx).unwrap_or_default().to_vec();
        let Some(take) = takes.get(self.guided.step) else {
            return div().into_any_element();
        };
        let steps: Vec<_> = takes
            .iter()
            .enumerate()
            .map(|(at, take)| self.step_line(at, take, cx))
            .collect();
        let method = self.method.value(cx);
        let title = tf(
            cx,
            "label_guided_step",
            &[
                ("index", &(self.guided.step + 1).to_string()),
                ("total", &takes.len().to_string()),
            ],
        );
        let plays = take
            .sources
            .iter()
            .map(|source| format!("{} ({})", source.speaker, direction(source.azimuth, cx)));
        let plays = plays.collect::<Vec<_>>().join(", ");
        let plays = format!("{}: {plays}", label(cx, "label_guided_plays"));
        let done = takes.iter().enumerate().all(|(at, _)| {
            let outcome = self.outcome(at, cx);
            outcome.is_some_and(|checks| !checks.iter().any(|c| c.severity == Severity::Error))
        });
        let mut notes: Vec<AnyElement> = Vec::new();
        if let Some(checks) = self.outcome(self.guided.step, cx) {
            notes.extend(super::check_notes(checks, cx));
        }
        if done {
            notes.push(note(Severity::Info, t(cx, "guided_all_done"), None, cx).into_any_element());
        }
        let busy = self.is_counting() || self.jobs.read(cx).busy_with().is_some();
        let turn_to = |id: &'static str, key: &str, to: Option<usize>, cx: &mut Context<Self>| {
            widgets::button(id, t(cx, key))
                .disabled(busy || to.is_none())
                .on_click(cx.listener(move |page, _, window, cx| {
                    if let Some(to) = to {
                        page.go_to_step(to, window, cx);
                    }
                }))
        };
        let back = self.guided.step.checked_sub(1);
        let on = Some(self.guided.step + 1).filter(|&step| step < takes.len());
        let moves = h_flex()
            .flex_wrap()
            .gap(theme::SPACE_2)
            .child(turn_to("step-back", "button_guided_previous", back, cx))
            .child(turn_to("step-on", "button_guided_next", on, cx));
        let what = v_flex()
            .flex_1()
            .min_w(px(260.0))
            .gap(theme::SPACE_3)
            .child(
                v_flex()
                    .gap(theme::SPACE_1)
                    .child(widgets::muted(title, cx))
                    .child(
                        div()
                            .text_size(theme::TEXT_HEADING)
                            .line_height(px(22.0))
                            .font_weight(theme::LABEL)
                            .child(instruction(&method, take, cx)),
                    )
                    .child(widgets::finding(plays.into(), cx)),
            )
            .children(notes)
            .child(moves);
        h_flex()
            .id("guided")
            .w_full()
            .flex_wrap()
            .items_start()
            .py(theme::SPACE_3)
            .gap(theme::SPACE_5)
            .child(
                v_flex()
                    .id("guided-steps")
                    .role(Role::List)
                    .aria_label(t(cx, "section_guided"))
                    .w(px(230.0))
                    .flex_none()
                    .gap(px(2.0))
                    .children(steps),
            )
            .child(what)
            .into_any_element()
    }

    fn step_line(&self, at: usize, take: &GuidedTake, cx: &mut Context<Self>) -> AnyElement {
        let c = Colors::get(cx).clone();
        let chosen = at == self.guided.step;
        let jobs = self.jobs.read(cx);
        let running = jobs.busy_with().is_some() || self.is_counting();
        let recording = self.guided.recorded.as_ref() == Some(&self.step_key(at, cx))
            && jobs
                .of(JobKind::Recording)
                .is_some_and(|job| job.view.status == JobStatus::Running);
        let (state, ink) = match self.outcome(at, cx) {
            _ if recording => ("speaker_state_recording", c.accent_ink),
            None => ("guided_status_todo", c.muted),
            Some([]) => ("guided_status_ok", c.success),
            Some(checks) if checks.iter().any(|check| check.severity == Severity::Error) => {
                ("guided_status_error", c.danger)
            }
            Some(_) => ("guided_status_warning", c.warning),
        };
        let names = take.speakers.join(", ");
        let state = t(cx, state);
        let name = format!("{}. {names}: {state}", at + 1);
        h_flex()
            .id(("guided-step", at))
            .role(Role::Button)
            .aria_label(SharedString::from(name))
            .aria_selected(chosen)
            .tab_index(0)
            .test_support()
            .w_full()
            .min_h(px(32.0))
            .px(theme::SPACE_2)
            .py(theme::SPACE_1)
            .gap(theme::SPACE_2)
            .rounded(theme::RADIUS)
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |style| style.border_color(c.accent_ink))
            .when(chosen, |line| line.bg(c.pressed))
            .when(!running, |line| {
                line.hover(move |style| style.bg(c.hover))
                    .on_click(cx.listener(move |page, _, window, cx| {
                        page.go_to_step(at, window, cx);
                    }))
            })
            .child(
                widgets::code(format!("{} {names}", at + 1), cx)
                    .flex_1()
                    .min_w_0(),
            )
            .child(
                div()
                    .text_size(theme::TEXT_BADGE)
                    .text_color(ink)
                    .text_right()
                    .child(state),
            )
            .into_any_element()
    }
}

#[cfg(test)]
impl Recorder {
    pub fn guided_step(&self) -> usize {
        self.guided.step
    }
    pub fn seconds_left(&self) -> Option<u32> {
        self.guided
            .countdown
            .as_ref()
            .map(|countdown| countdown.left)
    }
}

/// The text of a check, its numbers rounded to what a person can use.
pub(super) fn check_text(check: &CheckResult, cx: &App) -> SharedString {
    let mut values = check.values.clone();
    values
        .entry("speaker")
        .or_insert_with(|| check.speaker.clone().into());
    for (name, value) in &mut values {
        if let Some(number) = value.as_f64() {
            let text = if name.ends_with("_db") {
                format!("{number:.1}")
            } else {
                format!("{number:.0}")
            };
            *value = text.into();
        }
    }
    jobs::filled(&check.key, &values, cx)
}
