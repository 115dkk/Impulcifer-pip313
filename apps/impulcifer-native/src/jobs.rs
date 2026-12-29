//! The jobs of the app, as the screens see them. They live here and not in a page
//! or a dialog: closing either, or changing skin or language, does not touch them.
//! What a job looks like is in [`crate::sheet`].

use gpui_kit::*;
use serde_json::Value;

use crate::desk::{
    Answer, CancelToken, Desk, JobEventData, JobKind, JobResult, JobStatus, JobUpdate, JobView,
    Latest, LogLevel, LogLine, RecorderProgressEvent, Request,
};
use crate::problem::Trouble;
use crate::strings::{t, tf};
use crate::theme::{self, Colors};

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
    log: ListState,
    /// Whether the person turned from the report of the job to its log.
    pub reads_log: bool,
    pub report: ScrollHandle,
}

impl Job {
    pub fn is_running(&self) -> bool {
        !self.view.status.is_terminal()
    }
}

/// Something the pages and the window act on; the state itself they read.
pub enum JobNews {
    /// The person has pressed start, and the service has not answered yet.
    Asked(JobKind),
    Started(JobKind),
    Ended(JobKind),
    /// The person has withdrawn a start.
    GivenUp,
    /// The service has answered to a start that was withdrawn: no job began.
    Withdrawn(JobKind),
    /// The service wants an answer of the person before it starts.
    Questioned,
    /// The last job of a kind is wanted on the screen again.
    Wanted(JobKind),
}

/// A job that the service has been asked for and has not answered about yet.
struct Asked {
    kind: JobKind,
    withdrawn: CancelToken,
}

pub struct Jobs {
    desk: Desk,
    asked: Option<Asked>,
    /// Why the last start came to nothing.
    refused: Option<(JobKind, Trouble)>,
    /// The last job of each kind, the newest one at the end. Only that can run.
    jobs: Vec<Job>,
    /// The kind of job whose dialog is on the screen, from the press on start (or
    /// on a countdown before it) until the person closes it.
    pub shown: Option<JobKind>,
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
            refused: None,
            jobs: Vec::new(),
            shown: None,
            following: None,
            cancelling: Latest::default(),
        }
    }

    /// The job that runs, or the last one that ran.
    pub fn job(&self) -> Option<&Job> {
        self.jobs.last()
    }

    /// The last job of a kind.
    pub fn of(&self, kind: JobKind) -> Option<&Job> {
        self.jobs.iter().find(|job| job.view.kind == kind)
    }

    pub fn running(&self) -> Option<&Job> {
        self.job().filter(|job| job.is_running())
    }

    /// The job that has been asked for and has not begun.
    pub fn asked(&self) -> Option<JobKind> {
        self.asked.as_ref().map(|asked| asked.kind)
    }

    /// Why the last start of this kind came to nothing.
    pub fn refused(&self, kind: JobKind) -> Option<&Trouble> {
        let (of, trouble) = self.refused.as_ref()?;
        (*of == kind).then_some(trouble)
    }

    /// The job that runs or is about to: only one of all can.
    pub fn busy_with(&self) -> Option<JobKind> {
        self.asked()
            .or_else(|| self.running().map(|job| job.view.kind))
    }

    /// Whether a job of this kind can be asked for. The dialog of another one has
    /// to be closed first: a job is never without its own.
    pub fn is_free_for(&self, kind: JobKind) -> bool {
        self.busy_with().is_none() && self.shown.is_none_or(|shown| shown == kind)
    }

    /// Whether what the app is busy with ends when the person cancels it.
    pub fn can_stop(&self) -> bool {
        self.asked.is_some() || self.running().is_none_or(|job| job.view.cancellable)
    }

    /// Asks for the last job of a kind to be shown again.
    pub fn show(&mut self, kind: JobKind, cx: &mut Context<Self>) {
        self.refused = None;
        cx.emit(JobNews::Wanted(kind));
    }

    /// Turns from the report of a job to its log and back.
    pub fn read_log(&mut self, kind: JobKind, on: bool, cx: &mut Context<Self>) {
        if let Some(job) = self.jobs.iter_mut().find(|job| job.view.kind == kind) {
            job.reads_log = on;
            cx.notify();
        }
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
                // One that had begun when it was withdrawn is shown until it has
                // ended, and may be one that cannot be stopped.
                cx.emit(JobNews::Started(kind));
                if withdrawn {
                    self.stop(window, cx);
                }
                Some(Ok(()))
            }
            Err(_) if withdrawn => {
                cx.emit(JobNews::Withdrawn(kind));
                None
            }
            Err(error) => {
                if error.confirmation.is_some() {
                    cx.emit(JobNews::Questioned);
                } else {
                    self.refused = Some((kind, error.clone().into()));
                }
                Some(Err(error))
            }
        }
    }

    /// Follows a job that has started to its end.
    pub fn follow(&mut self, view: JobView, cx: &mut Context<Self>) {
        let id = view.job_id.clone();
        self.jobs.retain(|job| job.view.kind != view.kind);
        self.jobs.push(Job {
            view,
            stage: SharedString::default(),
            recording: None,
            sweep: 0,
            lines: Vec::new(),
            lost: 0,
            log: new_log(),
            reads_log: false,
            report: ScrollHandle::new(),
        });
        self.following = Some(self.desk.follow(id, cx, Self::read));
        cx.notify();
    }

    fn read(&mut self, update: JobUpdate, cx: &mut Context<Self>) {
        let mut jobs = self.jobs.iter_mut();
        let Some(job) = jobs.find(|job| job.view.job_id == update.job.job_id) else {
            return;
        };
        let before = job.lines.len();
        if update.dropped > 0 && job.lost == 0 {
            job.log.splice(0..0, 1);
        }
        job.lost += update.dropped;
        for event in update.events {
            match event.event {
                JobEventData::Progress(progress) => {
                    job.stage = progress.message.into();
                    if let Some(event) = progress.recording {
                        job.sweep = event.segment_index.unwrap_or(job.sweep);
                        job.recording = Some(event);
                    }
                }
                JobEventData::Log(line) => job.lines.push(line),
                JobEventData::Status(_) => {}
            }
        }
        let end = job.log.item_count();
        job.log.splice(end..end, job.lines.len() - before);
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
                cx.emit(JobNews::GivenUp);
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
                if let (Ok(view), Some(job)) = (answer, jobs.jobs.last_mut())
                    && job.is_running()
                    && job.view.job_id == view.job_id
                {
                    job.view = view;
                }
            });
    }
}

impl Job {
    /// What the log shows, as text.
    pub fn log_text(&self, cx: &App) -> String {
        let lines = 0..self.log.item_count();
        let lines = lines.filter_map(|at| self.log_line(at, cx));
        lines.map(|(text, _)| format!("{text}\n")).collect()
    }

    /// The lines of the job so far, scrolled to the newest one.
    pub fn log(&self, jobs: &Entity<Jobs>, cx: &App) -> AnyElement {
        let c = Colors::get(cx);
        let (jobs, kind) = (jobs.downgrade(), self.view.kind);
        let lines = list(self.log.clone(), move |at, _, cx| {
            let Some(jobs) = jobs.upgrade() else {
                return div().into_any_element();
            };
            let line = jobs.read(cx).of(kind).and_then(|job| job.log_line(at, cx));
            log_row(line, cx)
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
            .bg(if c.dark { c.window } else { c.field })
            .child(lines)
            .into_any_element()
    }

    /// A line of the log and its colour. The lines that were lost stand first.
    fn log_line(&self, at: usize, cx: &App) -> Option<(SharedString, Hsla)> {
        let c = Colors::get(cx);
        let lost = usize::from(self.lost > 0);
        if at < lost {
            let count = self.lost.to_string();
            let text = tf(cx, "job_log_lines_lost", &[("count", &count)]);
            return Some((text, c.warning));
        }
        let line = self.lines.get(at - lost)?;
        let ink = match line.level {
            LogLevel::Error => c.danger,
            LogLevel::Warning => c.warning,
            LogLevel::Success => c.success,
            LogLevel::Progress => c.text,
            LogLevel::Info => c.muted,
        };
        Some((line_text(self.view.kind, line, cx), ink))
    }
}

fn log_row(line: Option<(SharedString, Hsla)>, cx: &App) -> AnyElement {
    let Some((text, ink)) = line else {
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

/// One line about what a running job does.
pub fn state_line(job: &Job, cx: &App) -> SharedString {
    if job.view.status == JobStatus::CancelRequested {
        return t(cx, "webview_status_cancel_requested");
    }
    match &job.recording {
        Some(event) => recording_line(event, cx),
        None if job.view.kind == JobKind::Recording => t(cx, "recording_status_preparing"),
        None if job.stage.is_empty() => t(cx, "webview_status_running"),
        // A processing job sends text, an update a key or plain English.
        None => match job.stage.strip_prefix("Downloading: ") {
            Some(share) => {
                let percent = share.trim_end_matches('%');
                tf(cx, "update_downloading_progress", &[("percent", percent)])
            }
            None => t(cx, &job.stage),
        },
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
        if !jobs.is_free_for(kind) {
            return;
        }
        jobs.refused = None;
        let withdrawn = CancelToken::new();
        let answer = request(&jobs.desk, withdrawn.clone(), cx).answer();
        jobs.asked = Some(Asked {
            kind,
            withdrawn: withdrawn.clone(),
        });
        cx.emit(JobNews::Asked(kind));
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
