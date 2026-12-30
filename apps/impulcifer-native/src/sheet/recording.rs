//! What the dialog of a recording shows: the sweep that plays with a tile for each
//! speaker, and at the end what was saved and what the checks found.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::desk::{JobResult, LogLevel, RecordingResult, Severity, ShareMode};
use crate::jobs::{self, Job};
use crate::pages::recorder::check_notes;
use crate::strings::{parts, t, tf};
use crate::theme::{self, Colors};
use crate::widgets::{self, note};

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub fn result(job: &Job) -> Option<&RecordingResult> {
    match &job.view.result {
        Some(JobResult::Recording(result)) => Some(result),
        _ => None,
    }
}

/// How long the sweep that plays has been running.
pub fn timing(job: &Job, cx: &App) -> Option<SharedString> {
    let event = job.recording.as_ref();
    let event = event.filter(|event| job.is_running() && event.phase == "recording")?;
    let (elapsed, duration) = (clock(event.elapsed), clock(event.duration));
    let values = [("elapsed", &*elapsed), ("duration", &duration)];
    Some(tf(cx, "recording_status_recording", &values))
}

/// What was saved, a text for each fact.
pub fn summary(result: &RecordingResult, cx: &App) -> Vec<SharedString> {
    // It may stand in a subfolder, when the folder already held a recording.
    let path = result.record_path.replace('\\', "/");
    let folder = result.record_dir.replace('\\', "/");
    let inside = path.strip_prefix(folder.trim_end_matches('/'));
    let file = match inside.and_then(|rest| rest.strip_prefix('/')) {
        Some(file) => file,
        None => path.rsplit('/').next().unwrap_or(&path),
    };
    let side = |mode: ShareMode| match mode {
        ShareMode::Exclusive => t(cx, "option_share_exclusive"),
        ShareMode::SharedAutoConvert => t(cx, "option_share_auto_convert"),
    };
    let (output, input) = (side(result.share.output), side(result.share.input));
    let values = [("output", &*output), ("input", &*input)];
    let opened = parts(cx, "recording_share_mode_opened", &values);
    let mut facts = match &result.summary {
        Some(summary) => {
            let mut facts = parts(
                cx,
                "recording_status_summary",
                &[
                    ("file", file),
                    ("channels", &summary.channels.to_string()),
                    ("duration", &clock(summary.duration)),
                    ("peak_db", &format!("{:.1}", summary.peak_db)),
                    ("active", &summary.active_channels.to_string()),
                    ("total", &summary.channels.to_string()),
                ],
            );
            // The line above says already that it was saved.
            facts[0] = file.to_owned().into();
            facts
        }
        None => vec![tf(
            cx,
            "recording_status_summary_unavailable",
            &[("file", file)],
        )],
    };
    facts.extend(opened);
    facts
}

/// One tile for each speaker of the sweep: how far it is, and once the recording
/// is saved how loud it came out.
pub fn speakers(job: &Job, cx: &App) -> Div {
    let c = Colors::get(cx);
    let result = result(job);
    let event = job.recording.as_ref();
    let names = event.map_or(&[][..], |event| &event.speakers);
    let now = event
        .filter(|event| job.is_running() && event.speaker.is_some())
        .and_then(|event| event.segment_progress);
    let tiles = names.iter().enumerate().map(|(at, name)| {
        let measured = result.and_then(|result| {
            let mut measurements = result.measurements.iter();
            measurements.find(|measurement| measurement.speaker == *name)
        });
        let active = now.filter(|_| at + 1 == job.sweep);
        let over = result.is_some() || (active.is_none() && at < job.sweep);
        let share = active.unwrap_or(if over { 1.0 } else { 0.0 });
        let state = match measured {
            Some(measured) => tf(
                cx,
                "speaker_level",
                &[
                    ("peak", &format!("{:.1}", measured.peak_db)),
                    ("snr", &format!("{:.0}", measured.snr_db)),
                ],
            ),
            None if active.is_some() => t(cx, "speaker_state_recording"),
            None if over => t(cx, "speaker_state_done"),
            None => t(cx, "speaker_state_waiting"),
        };
        let (frame, bar) = match (active.is_some(), over) {
            (true, _) => (c.danger, c.danger),
            (false, true) => (transparent_black(), c.success),
            (false, false) => (transparent_black(), c.accent),
        };
        v_flex()
            .id(("speaker", at))
            .role(Role::Group)
            .aria_label(SharedString::from(format!("{name}: {state}")))
            .w(px(134.0))
            .px(px(10.0))
            .py(theme::SPACE_2)
            .gap(px(6.0))
            .rounded(theme::RADIUS)
            .border_1()
            .border_color(frame)
            .bg(if c.dark { c.card } else { c.field })
            .child(widgets::label_text(name.clone().into()))
            .child(
                div().h(px(4.0)).w_full().rounded_full().bg(c.track).child(
                    div()
                        .h_full()
                        .rounded_full()
                        .w(relative(share as f32))
                        .bg(bar),
                ),
            )
            .child(
                div()
                    .text_size(theme::TEXT_BADGE)
                    .line_height(px(16.0))
                    .text_color(c.muted)
                    .child(state),
            )
    });
    h_flex()
        .w_full()
        .flex_wrap()
        .items_stretch()
        .gap(theme::SPACE_2)
        .children(tiles)
}

/// What the checks of the recording found, and what its log tells the person to
/// act on.
pub fn findings(job: &Job, cx: &App) -> Vec<AnyElement> {
    let lines = job.lines.iter().filter_map(|line| {
        let key = line.key.as_deref()?;
        // The checks come with the result.
        let severity = match line.level {
            _ if key.starts_with("record_check_") => return None,
            LogLevel::Warning => Severity::Warning,
            _ if key == "recording_session_folder" => Severity::Info,
            _ => return None,
        };
        let text = jobs::filled(key, &line.args, cx);
        Some(note(severity, text, None, cx).into_any_element())
    });
    let mut notes: Vec<_> = lines.collect();
    let checked =
        result(job).filter(|found| !found.measurements.is_empty() || !found.checks.is_empty());
    if let Some(result) = checked {
        notes.extend(check_notes(&result.checks, cx));
    }
    notes
}
