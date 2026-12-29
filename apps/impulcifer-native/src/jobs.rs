//! The job of the app, as the screens see it. It lives here and not in a page or
//! a dialog: closing either, or changing skin or language, does not touch it.

use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{h_flex, progress::Progress, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;

use crate::desk::{
    Answer, CancelToken, Desk, JobEventData, JobKind, JobResult, JobStatus, JobUpdate, JobView,
    Latest, LogLevel, LogLine, RecorderProgressEvent, Request, Severity,
};
use crate::strings::{t, tf};
use crate::theme::{self, Colors};
use crate::{problem, report, widgets};

pub struct Job {
    pub view: JobView,
    /// What the job is doing: the text of the stage it entered last.
    pub stage: SharedString,
    pub recording: Option<RecorderProgressEvent>,
    /// The sweep a recording has come to, counted from 1; it stays while the
    /// silence before the next one is recorded.
    pub sweep: usize,
    pub lines: Vec<LogLine>,
    /// Log lines the service had dropped before the screen read them.
    pub lost: u64,
}

impl Job {
    pub fn is_running(&self) -> bool {
        !self.view.status.is_terminal()
    }
}

/// Something the pages act on; the state itself they read.
pub enum JobNews {
    Started(JobKind),
    /// The first sweep of a recording plays.
    Playing,
    Ended(JobKind),
    /// A start was withdrawn before a job began.
    Withdrawn(JobKind),
}

/// A job that the service has been asked for and has not answered about yet.
struct Asked {
    kind: JobKind,
    withdrawn: CancelToken,
}

pub struct Jobs {
    desk: Desk,
    asked: Option<Asked>,
    /// The job that runs, or the last one that ran.
    job: Option<Job>,
    log: ListState,
    /// Whether the person turned from the report of the job to its log.
    reads_log: bool,
    report: ScrollHandle,
    following: Option<Task<()>>,
    cancelling: Latest,
}

impl EventEmitter<JobNews> for Jobs {}

fn new_log() -> ListState {
    let log = ListState::new(0, ListAlignment::Top, px(200.0));
    log.set_follow_mode(FollowMode::Tail);
    log
}

impl Jobs {
    pub fn new(desk: Desk) -> Self {
        Self {
            desk,
            asked: None,
            job: None,
            log: new_log(),
            reads_log: false,
            report: ScrollHandle::new(),
            following: None,
            cancelling: Latest::default(),
        }
    }

    pub fn job(&self) -> Option<&Job> {
        self.job.as_ref()
    }

    pub fn of(&self, kind: JobKind) -> Option<&Job> {
        self.job.as_ref().filter(|job| job.view.kind == kind)
    }

    pub fn running(&self) -> Option<&Job> {
        self.job.as_ref().filter(|job| job.is_running())
    }

    /// The job that has been asked for and has not begun.
    pub fn asked(&self) -> Option<JobKind> {
        self.asked.as_ref().map(|asked| asked.kind)
    }

    /// The job that runs or is about to: only one of all can.
    pub fn busy_with(&self) -> Option<JobKind> {
        self.asked()
            .or_else(|| self.running().map(|job| job.view.kind))
    }

    /// Whether what the app is busy with ends when the person cancels it.
    pub fn can_stop(&self) -> bool {
        self.asked.is_some() || self.running().is_none_or(|job| job.view.cancellable)
    }

    /// What the service said about a start, for the page that asked. Nothing for
    /// one that was withdrawn in time.
    fn answered(
        &mut self,
        kind: JobKind,
        answer: Answer<JobView>,
        withdrawn: &CancelToken,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Answer<()>> {
        cx.notify();
        let withdrawn = withdrawn.is_cancelled();
        if !withdrawn {
            self.asked = None;
        }
        match answer {
            Ok(job) => {
                self.follow(job, cx);
                if withdrawn {
                    self.stop(window, cx);
                } else {
                    cx.emit(JobNews::Started(kind));
                }
                Some(Ok(()))
            }
            Err(_) if withdrawn => {
                cx.emit(JobNews::Withdrawn(kind));
                None
            }
            Err(error) => Some(Err(error)),
        }
    }

    /// Follows a job that has started to its end.
    pub fn follow(&mut self, view: JobView, cx: &mut Context<Self>) {
        let id = view.job_id.clone();
        self.job = Some(Job {
            view,
            stage: SharedString::default(),
            recording: None,
            sweep: 0,
            lines: Vec::new(),
            lost: 0,
        });
        self.log = new_log();
        self.reads_log = false;
        self.report = ScrollHandle::new();
        self.following = Some(self.desk.follow(id, cx, Self::read));
        cx.notify();
    }

    fn read(&mut self, update: JobUpdate, cx: &mut Context<Self>) {
        let Some(job) = &mut self.job else { return };
        let before = job.lines.len();
        if update.dropped > 0 && job.lost == 0 {
            self.log.splice(0..0, 1);
        }
        job.lost += update.dropped;
        for event in update.events {
            match event.event {
                JobEventData::Progress(progress) => {
                    job.stage = progress.message.into();
                    if let Some(event) = progress.recording {
                        job.sweep = event.segment_index.unwrap_or(job.sweep);
                        let plays = event.phase == "recording";
                        let before = job.recording.replace(event);
                        if plays && before.is_none_or(|event| event.phase != "recording") {
                            cx.emit(JobNews::Playing);
                        }
                    }
                }
                JobEventData::Log(line) => job.lines.push(line),
                JobEventData::Status(_) => {}
            }
        }
        let end = self.log.item_count();
        self.log.splice(end..end, job.lines.len() - before);
        job.view = update.job;
        if !job.is_running() {
            cx.emit(JobNews::Ended(job.view.kind));
        }
        cx.notify();
    }

    /// Withdraws the start that is under way, or asks the job that runs to stop.
    pub fn cancel(&mut self, window: &Window, cx: &mut Context<Self>) {
        match self.asked.take() {
            Some(asked) => {
                asked.withdrawn.cancel();
                cx.notify();
            }
            None => self.stop(window, cx),
        }
    }

    fn stop(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(job) = self.running().filter(|job| job.view.cancellable) else {
            return;
        };
        let request = self.desk.cancel_job(job.view.job_id.clone(), cx);
        self.cancelling
            .ask(request, window, cx, |jobs, answer, _, _| {
                // A job that ended in the meantime has nothing to cancel.
                if let (Ok(view), Some(job)) = (answer, &mut jobs.job)
                    && job.is_running()
                    && job.view.job_id == view.job_id
                {
                    job.view = view;
                }
            });
    }

    /// Puts the job that has ended away.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        if self.job.as_ref().is_some_and(|job| !job.is_running()) {
            self.job = None;
            cx.notify();
        }
    }

    /// What the log shows, as text.
    pub fn log_text(&self, cx: &App) -> String {
        let lines = 0..self.log.item_count();
        let lines = lines.filter_map(|at| log_line(self, at, cx));
        lines.map(|(text, _)| format!("{text}\n")).collect()
    }

    /// The lines of the job so far, scrolled to the newest one.
    pub fn log(&self, jobs: &Entity<Self>, cx: &App) -> AnyElement {
        let c = Colors::get(cx);
        let jobs = jobs.downgrade();
        let lines = list(self.log.clone(), move |at, _, cx| {
            let Some(jobs) = jobs.upgrade() else {
                return div().into_any_element();
            };
            line(jobs.read(cx), at, cx)
        })
        .size_full();
        div()
            .id("job-log")
            .role(Role::Log)
            .aria_label(t(cx, "job_sheet_log"))
            .size_full()
            .px(theme::SPACE_3)
            .py(theme::SPACE_2)
            .rounded(theme::RADIUS)
            .border_1()
            .border_color(c.border)
            .bg(c.base)
            .child(lines)
            .into_any_element()
    }
}

/// A line of the log and its colour. The lines that were lost stand first.
fn log_line(jobs: &Jobs, at: usize, cx: &App) -> Option<(SharedString, Hsla)> {
    let c = Colors::get(cx);
    let job = jobs.job()?;
    let lost = usize::from(job.lost > 0);
    if at < lost {
        let text = tf(
            cx,
            "job_log_lines_lost",
            &[("count", &job.lost.to_string())],
        );
        return Some((text, c.warning));
    }
    let line = job.lines.get(at - lost)?;
    let ink = match line.level {
        LogLevel::Error => c.danger,
        LogLevel::Warning => c.warning,
        LogLevel::Success => c.success,
        LogLevel::Progress => c.text,
        LogLevel::Info => c.muted,
    };
    Some((line_text(job.view.kind, line, cx), ink))
}

fn line(jobs: &Jobs, at: usize, cx: &App) -> AnyElement {
    let Some((text, ink)) = log_line(jobs, at, cx) else {
        return div().into_any_element();
    };
    div()
        .w_full()
        .py(px(1.0))
        .font(theme::code_font(cx))
        .text_size(theme::TEXT_BADGE)
        .line_height(px(18.0))
        .text_color(ink)
        .child(text)
        .into_any_element()
}

/// A processing job writes in the language it started with; the other jobs give
/// a key and its values.
fn line_text(kind: JobKind, line: &LogLine, cx: &App) -> SharedString {
    let Some(key) = line.key.as_deref().filter(|_| kind != JobKind::Brir) else {
        return line.message.clone().into();
    };
    if key == "recording_share_mode_opened" {
        let side = |name: &str| match line
            .args
            .get("share")
            .and_then(|share| share[name].as_str())
        {
            Some("exclusive") => t(cx, "option_share_exclusive"),
            _ => t(cx, "option_share_auto_convert"),
        };
        let (output, input) = (side("output"), side("input"));
        return tf(cx, key, &[("output", &output), ("input", &input)]);
    }
    filled(key, &line.args, cx)
}

/// The text of `key` filled from what a job reported.
pub fn filled(key: &str, values: &serde_json::Map<String, Value>, cx: &App) -> SharedString {
    let values: Vec<(&str, String)> = values
        .iter()
        .map(|(name, value)| {
            let text = match value {
                Value::String(text) => text.clone(),
                Value::Array(list) => list
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", "),
                other => other.to_string(),
            };
            (name.as_str(), text)
        })
        .collect();
    let values: Vec<(&str, &str)> = values
        .iter()
        .map(|(name, text)| (*name, text.as_str()))
        .collect();
    tf(cx, key, &values)
}

pub fn kind_name(kind: JobKind, cx: &App) -> SharedString {
    t(
        cx,
        match kind {
            JobKind::Recording => "dialog_recording_title",
            JobKind::Brir => "dialog_processing_title",
            JobKind::OutputRecovery => "dialog_recovery_title",
            JobKind::Update => "job_kind_update",
        },
    )
}

pub fn status_name(status: JobStatus, cx: &App) -> SharedString {
    t(
        cx,
        match status {
            JobStatus::Running => "webview_status_running",
            JobStatus::CancelRequested => "webview_status_cancel_requested",
            JobStatus::Succeeded => "webview_status_succeeded",
            JobStatus::Failed => "webview_status_failed",
            JobStatus::Cancelled => "webview_status_cancelled",
        },
    )
}

/// One line about where the job stands.
pub fn state_line(job: &Job, cx: &App) -> SharedString {
    match job.view.status {
        JobStatus::Running => match &job.recording {
            Some(event) => recording_line(event, cx),
            None if job.stage.is_empty() => t(cx, "webview_status_running"),
            // A processing job sends text, an update a key or plain English.
            None => match job.stage.strip_prefix("Downloading: ") {
                Some(share) => {
                    let percent = share.trim_end_matches('%');
                    tf(cx, "update_downloading_progress", &[("percent", percent)])
                }
                None => t(cx, &job.stage),
            },
        },
        JobStatus::Failed => match &job.view.error {
            Some(error) => problem::line(error, cx),
            None => t(cx, "webview_status_failed"),
        },
        status => status_name(status, cx),
    }
}

/// What a recording is doing, by the phase it reports.
pub fn recording_line(event: &RecorderProgressEvent, cx: &App) -> SharedString {
    match (event.phase.as_str(), &event.speaker) {
        ("recording", Some(speaker)) => {
            let index = event.segment_index.unwrap_or(0).to_string();
            let total = event.segment_total.to_string();
            tf(
                cx,
                "recording_status_recording_speaker",
                &[("speaker", speaker), ("index", &index), ("total", &total)],
            )
        }
        ("recording", None) => t(cx, "recording_status_recording_gap"),
        ("devices", _) => t(cx, "recording_status_devices_ready"),
        ("saving", _) => t(cx, "recording_status_saving"),
        ("complete", _) => t(cx, "recording_status_complete"),
        ("cancelled", _) => t(cx, "recording_status_cancelled"),
        ("error", _) => t(cx, "recording_status_error"),
        _ => t(cx, "recording_status_preparing"),
    }
}

/// How far the job is, as a number and a bar.
pub fn progress(id: &'static str, job: &Job, cx: &App) -> Div {
    let c = Colors::get(cx);
    let done = if job.view.status == JobStatus::Succeeded {
        1.0
    } else {
        job.view.progress.clamp(0.0, 1.0)
    };
    let ink = match job.view.status {
        JobStatus::Failed => c.danger,
        JobStatus::Cancelled => c.muted,
        _ => c.accent_ink,
    };
    h_flex()
        .w_full()
        .gap(theme::SPACE_3)
        .child(
            div().flex_1().child(
                Progress::new(id)
                    .value((done * 100.0) as f32)
                    .color(ink)
                    .accessibility_label(kind_name(job.view.kind, cx)),
            ),
        )
        .child(
            div()
                .w(px(44.0))
                .flex_none()
                .text_right()
                .font(theme::code_font(cx))
                .text_size(theme::TEXT_BADGE)
                .text_color(c.muted)
                .child(format!("{:.0} %", done * 100.0)),
        )
}

/// The folder a job that succeeded wrote into.
pub fn output_folder(job: &Job) -> Option<String> {
    let file = match job.view.result.as_ref()? {
        JobResult::Brir(result) => &result.output_path,
        JobResult::Recording(result) => &result.record_path,
        JobResult::OutputRecovery(result) => return Some(result.output_dir.clone()),
        _ => return None,
    };
    let folder = std::path::Path::new(file).parent()?;
    Some(folder.to_string_lossy().into_owned())
}

/// Asks the service for a job and follows it. `then` hears that it runs, or why it
/// does not. The answer is waited for even after the person has withdrawn the
/// start: a job that had begun by then has to be stopped.
pub fn start<V: 'static>(
    jobs: &Entity<Jobs>,
    kind: JobKind,
    request: impl FnOnce(&Desk, CancelToken, &App) -> Request<JobView>,
    window: &Window,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, Answer<()>, &mut Window, &mut Context<V>) + 'static,
) {
    let view = cx.weak_entity();
    jobs.update(cx, |jobs, cx| {
        if jobs.busy_with().is_some() {
            return;
        }
        let withdrawn = CancelToken::new();
        let answer = request(&jobs.desk, withdrawn.clone(), cx).answer();
        jobs.asked = Some(Asked {
            kind,
            withdrawn: withdrawn.clone(),
        });
        cx.notify();
        cx.spawn_in(window, async move |jobs, cx| {
            let answer = answer.await;
            let heard = jobs.update_in(cx, |jobs, window, cx| {
                jobs.answered(kind, answer, &withdrawn, window, cx)
            });
            if let Ok(Some(heard)) = heard {
                let _ = view.update_in(cx, |view, window, cx| {
                    then(view, heard, window, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    });
}

/// What the log of a processing job warns of, with the key of each line.
pub fn warnings(job: &Job) -> impl Iterator<Item = (Option<&str>, SharedString)> {
    let lines = job.lines.iter();
    let lines = lines.filter(|line| line.level == LogLevel::Warning);
    lines.map(|line| (line.key.as_deref(), line.message.clone().into()))
}

/// What the dialog of a processing job holds: where the job stands and its log.
/// Once it is done its report comes first, if there is something to report.
pub fn sheet(jobs: &Entity<Jobs>, window: &Window, cx: &App) -> Div {
    let this = jobs.read(cx);
    let column = v_flex().w_full().gap(theme::SPACE_3);
    let Some(job) = this.job() else {
        return column;
    };
    let c = Colors::get(cx);
    let failed = job.view.status == JobStatus::Failed;
    let done = job.view.status == JobStatus::Succeeded;
    let report = report::Report::of(job);
    let views = report.is_some().then(|| {
        let target = jobs.clone();
        TabBar::new("job-views")
            .segmented()
            .selected_index(usize::from(this.reads_log))
            .child(Tab::new().label(t(cx, "job_report")))
            .child(Tab::new().label(t(cx, "job_sheet_log")))
            .on_click(move |at: &usize, _, cx| {
                target.update(cx, |jobs, cx| {
                    jobs.reads_log = *at == 1;
                    cx.notify();
                });
            })
    });
    let head = h_flex()
        .w_full()
        .gap(theme::SPACE_3)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(theme::TEXT_UI)
                .line_height(px(20.0))
                .when(failed, |div| div.text_color(c.danger))
                .child(state_line(job, cx)),
        )
        .children(views);
    let column = column.child(head).when(!done, |column| {
        column.child(progress("job-progress", job, cx))
    });
    // The title, the buttons and the lines above take the rest of the window.
    let room = (window.viewport_size().height - px(270.0)).clamp(px(200.0), px(440.0));
    let warnings: Vec<_> = if job.is_running() || report.is_some() {
        Vec::new()
    } else {
        warnings(job)
            .map(|(_, text)| widgets::note(Severity::Warning, text, None, cx).flex_none())
            .collect()
    };
    if let Some(report) = report.filter(|_| !this.reads_log) {
        return column.child(report.show(&this.report, room, cx));
    }
    let (above, room) = if warnings.is_empty() {
        (None, room)
    } else {
        let above = v_flex()
            .id("job-warnings")
            .w_full()
            .max_h(px(110.0))
            .overflow_y_scroll()
            .gap(theme::SPACE_2)
            .children(warnings);
        (Some(above), room - px(110.0))
    };
    column
        .children(above)
        .child(div().h(room).child(this.log(jobs, cx)))
}
