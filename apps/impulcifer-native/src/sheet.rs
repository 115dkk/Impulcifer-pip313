//! The dialog of a job, after those of 2.x (`gui/dialogs.py`). It comes up when
//! the person presses start and stays until the person closes it after the end:
//! while something runs neither Escape nor a press beside it puts it away.

mod recording;

use gpui_kit::assets::IconName;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::dialog::{Dialog, DialogFooter};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{Disableable as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::desk::{JobKind, JobResult, JobStatus, RecoveryResult, Severity};
use crate::jobs::{self, Job, Jobs};
use crate::pages::recorder::Turning;
use crate::pages::recovery::source_name;
use crate::problem::problem;
use crate::report::Report;
use crate::shell::Shell;
use crate::strings::{parts, t, tf};
use crate::theme::{self, Colors};
use crate::widgets::{self, Strip, TabItem, note};

struct Sheet {
    title: SharedString,
    lines: Vec<AnyElement>,
    buttons: Vec<AnyElement>,
    /// Whether the person may put it away.
    over: bool,
}

pub fn build(
    dialog: Dialog,
    shell: &Entity<Shell>,
    kind: JobKind,
    window: &Window,
    cx: &App,
) -> Dialog {
    let sheet = sheet(shell, kind, window, cx);
    let (over, target) = (sheet.over, shell.clone());
    let footer = (!sheet.buttons.is_empty()).then(|| DialogFooter::new().children(sheet.buttons));
    dialog
        .close_button(false)
        .overlay_closable(false)
        // Enter goes on to the button that has the focus.
        .on_ok(|_, _, cx| {
            cx.propagate();
            false
        })
        .on_cancel(move |_, window, cx| {
            if over {
                target.update(cx, |shell, cx| shell.close_sheet(window, cx));
            }
            false
        })
        .width(match kind {
            JobKind::Brir => px(740.0),
            JobKind::Recording => px(640.0),
            JobKind::OutputRecovery => px(600.0),
            JobKind::Update => px(500.0),
        })
        .title(sheet.title)
        .child(
            v_flex()
                .id("job-sheet")
                .test_support()
                .w_full()
                .gap(theme::SPACE_3)
                .children(sheet.lines),
        )
        .when_some(footer, Dialog::footer)
}

fn sheet(shell: &Entity<Shell>, kind: JobKind, window: &Window, cx: &App) -> Sheet {
    let this = shell.read(cx);
    let state = this.jobs().read(cx);
    let turning = this.recorder().read(cx).turning(cx);
    if let Some(turning) = turning.filter(|_| kind == JobKind::Recording) {
        return countdown(shell, turning, cx);
    }
    let waits = this
        .is_closing()
        .then(|| note(Severity::Warning, t(cx, "closing_after_job"), None, cx).into_any_element());
    let job = state.of(kind).filter(|_| state.asked().is_none());
    if let Some(trouble) = state.refused(kind) {
        let reason = widgets::problem_note(&trouble.problem(cx), cx);
        return Sheet {
            title: t(cx, title(kind, false)),
            lines: vec![reason.into_any_element()],
            buttons: vec![close(shell, cx).into_any_element()],
            over: true,
        };
    }
    let mut sheet = match job {
        Some(job) if !job.is_running() => ended(shell, job, window, cx),
        Some(job) => running(shell, job, window, cx),
        None => Sheet {
            title: t(cx, title(kind, false)),
            lines: vec![
                large(t(cx, "job_starting"), None),
                bar(kind, cx).loading(true).into_any_element(),
            ],
            buttons: Vec::new(),
            over: false,
        },
    };
    if !sheet.over {
        sheet.buttons.extend(cancel(this.jobs(), cx));
        sheet.lines.splice(0..0, waits);
    }
    sheet
}

fn title(kind: JobKind, runs: bool) -> &'static str {
    match (kind, runs) {
        (JobKind::Recording, true) => "dialog_recording_message",
        (JobKind::Recording, false) => "dialog_recording_title",
        (JobKind::Brir, true) => "dialog_processing_message",
        (JobKind::Brir, false) => "studio_processing_title",
        (JobKind::OutputRecovery, true) => "recovery_running_action",
        (JobKind::OutputRecovery, false) => "dialog_recovery_title",
        (JobKind::Update, _) => "job_kind_update",
    }
}

// ---- Pieces

fn bar(kind: JobKind, cx: &App) -> Progress {
    Progress::new("job-progress")
        .color(Colors::get(cx).accent)
        .accessibility_label(jobs::kind_name(kind, cx))
}

fn progress(job: &Job, cx: &App) -> AnyElement {
    let share = job.view.progress.clamp(0.0, 1.0) * 100.0;
    bar(job.view.kind, cx)
        .value(share as f32)
        .into_any_element()
}

fn line(text: SharedString, cx: &App) -> Div {
    div()
        .text_size(theme::TEXT_UI)
        .line_height(px(20.0))
        .text_color(Colors::get(cx).text_soft)
        .child(text)
}

/// The one thing to read from across the room.
fn large(text: SharedString, mark: Option<AnyElement>) -> AnyElement {
    h_flex()
        .id("job-state")
        .role(Role::Status)
        .aria_label(text.clone())
        .w_full()
        .gap(px(10.0))
        .children(mark)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(22.0))
                .line_height(px(30.0))
                .font_weight(theme::TITLE)
                .child(text),
        )
        .into_any_element()
}

fn dot(ink: Hsla) -> AnyElement {
    div()
        .size(px(12.0))
        .flex_none()
        .rounded_full()
        .bg(ink)
        .into_any_element()
}

/// That the job is done, or that it was called off.
fn outcome(job: &Job, cx: &App) -> AnyElement {
    let c = Colors::get(cx);
    let (key, icon, ink) = match (job.view.status, job.view.kind) {
        (JobStatus::Succeeded, JobKind::Recording) => (
            "recording_status_complete",
            IconName::CircleCheck,
            c.success,
        ),
        (JobStatus::Succeeded, _) => ("webview_status_succeeded", IconName::CircleCheck, c.success),
        (_, JobKind::Recording) => ("recording_status_cancelled", IconName::CircleX, c.muted),
        _ => ("webview_status_cancelled", IconName::CircleX, c.muted),
    };
    let mark = Icon::new(icon).size(px(24.0)).text_color(ink);
    large(t(cx, key), Some(mark.into_any_element()))
}

fn close(shell: &Entity<Shell>, cx: &App) -> Button {
    let shell = shell.clone();
    widgets::button("close-job", t(cx, "button_close")).on_click(move |_, window, cx| {
        shell.update(cx, |shell, cx| shell.close_sheet(window, cx));
    })
}

fn cancel(jobs: &Entity<Jobs>, cx: &App) -> Option<AnyElement> {
    let this = jobs.read(cx);
    if this.busy_with().is_none() || !this.can_stop() {
        return None;
    }
    let job = this.running().filter(|_| this.asked().is_none());
    let stopping = job.is_some_and(|job| job.view.status == JobStatus::CancelRequested);
    let jobs = jobs.clone();
    Some(
        widgets::button("cancel-job", t(cx, "button_cancel"))
            .disabled(stopping)
            .on_click(move |_, window, cx| jobs.update(cx, |jobs, cx| jobs.cancel(window, cx)))
            .into_any_element(),
    )
}

/// The title, the buttons and the lines above take the rest of the window.
fn room(window: &Window, rest: f32) -> Pixels {
    (window.viewport_size().height - px(rest)).clamp(px(150.0), px(420.0))
}

// ---- Before, during and after

/// The time to turn before a step of a guided measurement.
fn countdown(shell: &Entity<Shell>, turning: Turning, cx: &App) -> Sheet {
    let c = Colors::get(cx);
    let seconds = turning.seconds.to_string();
    let text = tf(cx, "guided_countdown", &[("seconds", &seconds)]);
    let recorder = shell.read(cx).recorder().clone();
    let cancel = widgets::button("cancel-countdown", t(cx, "button_cancel"))
        .on_click(move |_, _, cx| recorder.update(cx, |page, cx| page.stop_counting(cx)));
    let number = h_flex()
        .size(px(84.0))
        .flex_none()
        .justify_center()
        .rounded_full()
        .bg(c.accent_soft)
        .text_size(px(42.0))
        .line_height(px(50.0))
        .font_weight(theme::TITLE)
        .text_color(c.ink)
        .child(seconds);
    let what = v_flex()
        .flex_1()
        .min_w_0()
        .gap(theme::SPACE_1)
        .child(
            div()
                .text_size(px(20.0))
                .line_height(px(28.0))
                .font_weight(theme::TITLE)
                .child(turning.instruction),
        )
        .child(line(turning.plays, cx))
        .child(line(text.clone(), cx));
    let row = h_flex()
        .id("countdown")
        .role(Role::Status)
        .aria_label(text)
        .w_full()
        .py(theme::SPACE_2)
        .gap(theme::SPACE_5)
        .child(number)
        .child(what);
    Sheet {
        title: turning.step,
        lines: vec![row.into_any_element()],
        buttons: vec![cancel.into_any_element()],
        over: false,
    }
}

fn running(shell: &Entity<Shell>, job: &Job, window: &Window, cx: &App) -> Sheet {
    let c = Colors::get(cx);
    let kind = job.view.kind;
    let state = jobs::state_line(job, cx);
    let lines = match kind {
        JobKind::Recording => {
            let timing = recording::timing(job, cx);
            let red = timing.is_some().then(|| dot(c.danger));
            let timing = timing.unwrap_or_default();
            vec![
                large(state, red),
                progress(job, cx),
                // It stays there between the sweeps, so that nothing moves.
                line(timing, cx).min_h(px(20.0)).into_any_element(),
                recording::speakers(job, cx).into_any_element(),
            ]
        }
        JobKind::Brir => {
            let share = job.view.progress.clamp(0.0, 1.0) * 100.0;
            let log = job.log(shell.read(cx).jobs(), cx);
            vec![
                progress(job, cx),
                line(format!("{share:.0} % - {state}").into(), cx).into_any_element(),
                div()
                    .w_full()
                    .h(room(window, 270.0))
                    .child(log)
                    .into_any_element(),
            ]
        }
        JobKind::OutputRecovery | JobKind::Update => {
            vec![progress(job, cx), line(state, cx).into_any_element()]
        }
    };
    Sheet {
        title: t(cx, title(kind, true)),
        lines,
        buttons: Vec::new(),
        over: false,
    }
}

fn ended(shell: &Entity<Shell>, job: &Job, window: &Window, cx: &App) -> Sheet {
    let this = shell.read(cx);
    let kind = job.view.kind;
    let failure = job.view.error.as_ref();
    let failure = failure.filter(|_| job.view.status == JobStatus::Failed);
    let failure =
        failure.map(|error| widgets::problem_note(&problem(error, cx), cx).into_any_element());
    let failed = failure.is_some();
    let mut lines = vec![failure.unwrap_or_else(|| outcome(job, cx))];
    let mut buttons = Vec::new();
    match kind {
        JobKind::Recording => {
            if let Some(result) = recording::result(job) {
                let facts = recording::summary(result, cx);
                lines.push(widgets::divided("recorded", &facts, cx));
                lines.push(recording::speakers(job, cx).into_any_element());
            }
            lines.extend(recording::findings(job, cx));
        }
        JobKind::Brir => {
            let jobs = this.jobs();
            lines.push(brir(job, jobs, window, cx));
            let (jobs, copied) = (jobs.clone(), t(cx, "button_copy_log"));
            let copy = widgets::button("copy-log", copied).on_click(move |_, _, cx| {
                let text = jobs.read(cx).of(kind).map(|job| job.log_text(cx));
                cx.write_to_clipboard(ClipboardItem::new_string(text.unwrap_or_default()));
            });
            buttons.push(copy.into_any_element());
        }
        JobKind::OutputRecovery => {
            if let Some(JobResult::OutputRecovery(result)) = &job.view.result {
                lines.extend(restored(result, cx));
            }
        }
        JobKind::Update => {
            let updates = this.updates();
            if updates.read(cx).is_staged(cx) {
                lines = vec![line(t(cx, "update_restart_message"), cx).into_any_element()];
                lines.extend(updates.read(cx).trouble(cx));
                let later = close(shell, cx).label(t(cx, "update_button_later"));
                let restart = crate::updates::restart_button(updates, cx);
                buttons = vec![later.into_any_element(), restart];
            }
        }
    }
    if !failed {
        buttons.extend(widgets::open_output(job, this.desk(), cx));
    }
    if kind != JobKind::Update || buttons.is_empty() {
        buttons.push(close(shell, cx).into_any_element());
    }
    Sheet {
        title: t(cx, title(kind, false)),
        lines,
        buttons,
        over: true,
    }
}

/// The report of a finished BRIR with its log behind a tab, or the log alone.
fn brir(job: &Job, jobs: &Entity<Jobs>, window: &Window, cx: &App) -> AnyElement {
    let kind = job.view.kind;
    let report = Report::of(job);
    let column = v_flex().w_full().gap(theme::SPACE_3);
    let Some(report) = report else {
        let warnings: Vec<_> = jobs::warnings(job)
            .map(|(_, text)| note(Severity::Warning, text, None, cx).flex_none())
            .collect();
        let above = (!warnings.is_empty()).then(|| {
            v_flex()
                .id("job-warnings")
                .w_full()
                .max_h(px(110.0))
                .overflow_y_scroll()
                .gap(theme::SPACE_2)
                .children(warnings)
        });
        let rest = if above.is_some() { 410.0 } else { 290.0 };
        let log = div()
            .w_full()
            .h(room(window, rest))
            .child(job.log(jobs, cx));
        return column.children(above).child(log).into_any_element();
    };
    let target = jobs.clone();
    let tab = |id: &'static str, key: &str| TabItem {
        id: id.into(),
        name: t(cx, key),
        icon: None,
        on: None,
    };
    let tabs = widgets::tabs(
        "job-views",
        vec![
            tab("view-report", "job_report"),
            tab("view-log", "job_sheet_log"),
        ],
        usize::from(job.reads_log),
        Strip::Groups,
        move |at, _, cx| target.update(cx, |jobs, cx| jobs.read_log(kind, *at == 1, cx)),
        cx,
    );
    let room = room(window, 320.0);
    let view = if job.reads_log {
        let log = div().w_full().h(room).child(job.log(jobs, cx));
        log.into_any_element()
    } else {
        report.show(&job.report, room, cx)
    };
    column
        .child(h_flex().child(tabs))
        .child(view)
        .into_any_element()
}

fn restored(result: &RecoveryResult, cx: &App) -> Vec<AnyElement> {
    let facts = parts(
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
    let c = Colors::get(cx);
    let files = result.created_files.iter().map(|path| {
        let name = path.strip_prefix(&result.output_dir).unwrap_or(path);
        widgets::code(name.trim_start_matches(['/', '\\']).to_owned(), cx)
    });
    let mut lines = vec![widgets::divided("restored", &facts, cx)];
    if result.created_files.is_empty() {
        return lines;
    }
    let files = v_flex()
        .id("created-files")
        .w_full()
        .max_h(px(220.0))
        .overflow_y_scroll()
        .px(theme::SPACE_3)
        .py(theme::SPACE_2)
        .gap(px(2.0))
        .rounded(theme::RADIUS)
        .bg(if c.dark { c.window } else { c.field })
        .children(files);
    lines.push(files.into_any_element());
    lines
}
