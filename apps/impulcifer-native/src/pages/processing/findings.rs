//! What the service has found out about the values on the page, as sentences
//! below their fields, and what of it keeps a job from starting.

use std::rc::Rc;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use super::{Entered, Processing, Take, assign};
use crate::desk::{
    EqChannels, EqCurves, EqFeed, EqFormat, EqInspection, EqSlot, EqSlotReport, EqSource,
    ErrorCode, ExternalFormat, MeasurementFile, Purpose, ServiceError, ServiceErrorCode, Severity,
};
use crate::form::typed;
use crate::measured::{self, Assigned};
use crate::options::{self, Values as _};
use crate::problem::{Sentence, Trouble};
use crate::strings::{t, tf};
use crate::theme::{self, Colors};
use crate::widgets::{self, finding, note, problem_note};

/// Why a measurement file could not be read.
fn unreadable(error: &ServiceError) -> Trouble {
    match error.code {
        ServiceErrorCode::Service(ErrorCode::FileNotFound) => Trouble::said("room_file_missing"),
        _ => Trouble::Because(Sentence::plain("room_file_error"), error.message.clone()),
    }
}

/// The same file, however its path is written. Windows does not tell capitals
/// from small letters.
fn same_file(path: &str) -> String {
    let path = path.replace('\\', "/");
    let windows = path.starts_with("//") || path.as_bytes().get(1) == Some(&b':');
    if windows { path.to_lowercase() } else { path }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

impl Processing {
    /// What keeps the job from starting although every field is filled in.
    pub(super) fn blocked(&self, cx: &App) -> Option<Trouble> {
        if Entered(self, cx).is("brir_source", "recording")
            && let Some(trouble) = self.order_trouble(cx)
        {
            return Some(trouble);
        }
        [Purpose::Brir, Purpose::Room, Purpose::Headphones]
            .into_iter()
            .filter(|purpose| self.measured(*purpose).check.is_asked())
            .find_map(|purpose| match &self.measured(purpose).check.answer {
                None => Some(Trouble::said("measurement_reading")),
                Some(Err(error)) => Some(unreadable(error)),
                Some(Ok(_)) => {
                    let (file, assigned) = self.assigned(purpose)?;
                    assigned.problem(file).map(Trouble::from)
                }
            })
    }

    fn order_trouble(&self, cx: &App) -> Option<Trouble> {
        let values = Entered(self, cx);
        let entries = measured::entries(&values.text("brir_recording_speakers"));
        if let Some(problem) = measured::order_problem(&entries) {
            return Some(problem.into());
        }
        // Another program's sweep is looked for as here, so the count is known.
        // A sweep of the app's own is read in its own way, and the count only a
        // hint.
        if !values.on("own_sweep") || !self.recording.is_asked() {
            return None;
        }
        match &self.recording.answer {
            None => Some(Trouble::said("measurement_reading")),
            Some(Err(error)) => Some(error.clone().into()),
            Some(Ok(found)) if found.found == 0 => Some(Trouble::said("error_brir_recording_none")),
            Some(Ok(found)) => measured::count_problem(found, &entries).map(Trouble::from),
        }
    }

    /// What stands below a field.
    pub(super) fn below(&self, id: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        match id {
            "brir_recording_speakers" => self.about_order(cx),
            "brir_measurement_file" => self.about_file(Purpose::Brir, cx),
            "room_measurement_file" => self.about_file(Purpose::Room, cx),
            "headphone_measurement_file" => self.about_file(Purpose::Headphones, cx),
            "test_signal" => self.about_detected(cx),
            "test_signal_file" => self.about_signal(cx),
            "headphone_files" => self.about_average(cx),
            "eq_both" | "eq_file" => self.about_eq(id, EqSlot::Both, cx),
            "eq_left" | "eq_left_file" => self.about_eq(id, EqSlot::Left, cx),
            "eq_right" | "eq_right_file" => self.about_eq(id, EqSlot::Right, cx),
            "eq_result" => self.about_ears(cx),
            "room_tuning2_high_basis" => self.about_limit(cx),
            "remove_silent_channels" => self.about_silent(cx),
            _ => Vec::new(),
        }
    }

    /// A rule for the automatic limit that has nothing to work with.
    fn about_limit(&self, cx: &App) -> Vec<AnyElement> {
        if !options::limit_lacks_facts(&Entered(self, cx)) {
            return Vec::new();
        }
        let text = t(cx, "hint_room_tuning2_high_needs_facts");
        vec![note(Severity::Warning, text, None, cx).into_any_element()]
    }

    /// Other programs may not find the channels any more.
    fn about_silent(&self, cx: &App) -> Vec<AnyElement> {
        if !Entered(self, cx).on("remove_silent_channels") {
            return Vec::new();
        }
        let text = t(cx, "tooltip_remove_silent_channels");
        vec![note(Severity::Warning, text, None, cx).into_any_element()]
    }

    // ---- Recordings

    fn about_order(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let entries = measured::entries(&Entered(self, cx).text("brir_recording_speakers"));
        let mut lines = Vec::new();
        if let Some(problem) = measured::order_problem(&entries) {
            lines.push(problem_note(&Trouble::from(problem).problem(cx), cx).into_any_element());
        } else if !entries.is_empty() {
            lines.push(finding(measured::order_summary(&entries).text(cx), cx));
        }
        if !self.recording.is_asked() {
            return lines;
        }
        let found = match &self.recording.answer {
            None => {
                lines.push(finding(t(cx, "chooser_loading"), cx));
                return lines;
            }
            Some(Err(error)) => {
                let trouble = Trouble::from(error.clone());
                lines.push(problem_note(&trouble.problem(cx), cx).into_any_element());
                return lines;
            }
            Some(Ok(found)) => found,
        };
        let warning = |sentence: Sentence, cx: &App| {
            note(Severity::Warning, sentence.text(cx), None, cx).into_any_element()
        };
        if found.found == 0 {
            lines.push(warning(Sentence::plain("error_brir_recording_none"), cx));
            return lines;
        }
        if entries.is_empty() {
            let seconds = format!("{:.2}", found.sweep_seconds);
            let values = [("found", found.found.to_string()), ("seconds", seconds)];
            lines.push(finding(
                Sentence::new("brir_recording_found", &values).text(cx),
                cx,
            ));
        } else if let Some(problem) = measured::count_problem(found, &entries) {
            lines.push(warning(problem, cx));
        }
        let button = widgets::button("assign-sweeps", t(cx, "button_assign_sweeps"))
            .on_click(cx.listener(|page, _, window, cx| assign::sweeps(page, window, cx)));
        lines.push(h_flex().child(button).into_any_element());
        lines
    }

    fn about_detected(&self, cx: &App) -> Vec<AnyElement> {
        let folder = Entered(self, cx).text("dir_path");
        let Some((_, found)) = self.detected.as_ref().filter(|(of, _)| *of == folder) else {
            return Vec::new();
        };
        let found = match found {
            Ok(found) => found,
            Err(trouble) => {
                return vec![problem_note(&trouble.problem(cx), cx).into_any_element()];
            }
        };
        let Some(sweep) = &found.detection else {
            let text = t(cx, "message_sweep_detect_failed");
            return vec![note(Severity::Warning, text, None, cx).into_any_element()];
        };
        let sure = sweep.confidence == "high";
        let (key, severity) = if sure {
            ("message_sweep_detect_confidence_high", Severity::Info)
        } else {
            ("message_sweep_detect_confidence_low", Severity::Warning)
        };
        let text = tf(
            cx,
            "message_sweep_detected",
            &[
                ("fs", &sweep.fs.to_string()),
                ("duration", &format!("{:.2}", sweep.duration())),
                ("segments", &sweep.n_segments.to_string()),
                ("files", &sweep.source_files.join(", ")),
                ("confidence", &t(cx, key)),
            ],
        );
        vec![note(severity, text, None, cx).into_any_element()]
    }

    fn about_signal(&self, cx: &App) -> Vec<AnyElement> {
        let Some(verdict) = self.signal.found() else {
            return Vec::new();
        };
        if verdict.mismatches.is_empty() {
            return Vec::new();
        }
        let files = verdict.mismatches.iter().map(|recording| {
            let seconds = format!("{:.2}", recording.seconds);
            let values = [("file", &*recording.file), ("duration", &seconds)];
            tf(cx, "message_test_signal_mismatch_item", &values)
        });
        let files: Vec<_> = files.collect();
        let signal = format!("{:.2}", verdict.duration_seconds.unwrap_or_default());
        let values = [("signal", &*signal), ("files", &files.join(", "))];
        let text = tf(cx, "message_test_signal_mismatch", &values);
        vec![note(Severity::Warning, text, None, cx).into_any_element()]
    }

    /// Below one of several headphone recordings.
    pub(super) fn about_take(&self, at: usize, takes: &[Take], cx: &App) -> Option<AnyElement> {
        let path = |take: &Take| typed(&take.file, cx);
        let mine = path(&takes[at]);
        if mine.is_empty() {
            return None;
        }
        let name = file_name(&mine);
        let verdict = self.signal.found();
        let other = verdict.and_then(|verdict| {
            let mut recordings = verdict.mismatches.iter();
            recordings.find(|recording| recording.file == name)
        });
        if let (Some(other), Some(verdict)) = (other, verdict) {
            let signal = verdict.duration_seconds.unwrap_or_default();
            let text = tf(
                cx,
                "message_headphone_file_mismatch",
                &[
                    ("file", name),
                    ("duration", &format!("{:.2}", other.seconds)),
                    ("signal", &format!("{signal:.2}")),
                ],
            );
            return Some(note(Severity::Error, text, None, cx).into_any_element());
        }
        let same = |take: &Take| same_file(&path(take)) == same_file(&mine);
        let first = takes[..at].iter().position(same)?;
        let row = (first + 1).to_string();
        let text = tf(cx, "message_headphone_file_duplicate", &[("row", &row)]);
        Some(note(Severity::Warning, text, None, cx).into_any_element())
    }

    fn about_average(&self, cx: &App) -> Vec<AnyElement> {
        let mut files: Vec<_> = Entered(self, cx)
            .text("headphone_files")
            .lines()
            .map(same_file)
            .collect();
        files.sort();
        files.dedup();
        if files.len() < 2 {
            return Vec::new();
        }
        let count = files.len().to_string();
        let text = tf(cx, "status_headphone_files_average", &[("count", &count)]);
        vec![finding(text, cx)]
    }

    // ---- Measurement files

    fn about_file(&self, purpose: Purpose, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let check = &self.measured(purpose).check;
        if !check.is_asked() {
            return Vec::new();
        }
        match &check.answer {
            None => return vec![finding(t(cx, "chooser_loading"), cx)],
            Some(Err(error)) => {
                let problem = unreadable(error).problem(cx);
                return vec![problem_note(&problem, cx).into_any_element()];
            }
            Some(Ok(_)) => {}
        }
        let Some((file, assigned)) = self.assigned(purpose) else {
            return Vec::new();
        };
        let facts = summary(file, &assigned, cx).into_iter();
        let facts = facts.map(|fact| finding(fact, cx));
        let mut lines = vec![v_flex().children(facts).into_any_element()];
        if let Some(problem) = assigned.problem(file) {
            lines.push(problem_note(&Trouble::from(problem).problem(cx), cx).into_any_element());
        }
        let id = ("assign-measurements", purpose as usize);
        let button = widgets::button(id, t(cx, "button_assign_measurements")).on_click(
            cx.listener(move |page, _, window, cx| assign::measurements(page, purpose, window, cx)),
        );
        lines.push(h_flex().child(button).into_any_element());
        lines
    }

    // ---- Equalization

    fn about_eq(&self, id: &str, slot: EqSlot, cx: &App) -> Vec<AnyElement> {
        let Some(found) = self.eq.found() else {
            return Vec::new();
        };
        let report = found.slots.iter().find(|report| report.slot == slot);
        // An automatic slot answers below its choice, a file below its path.
        let source = if id.ends_with("file") {
            EqSource::File
        } else {
            EqSource::Folder
        };
        report
            .filter(|report| report.source == source)
            .map(|report| slot_lines(report, cx))
            .unwrap_or_default()
    }

    fn about_ears(&self, cx: &App) -> Vec<AnyElement> {
        let found = match &self.eq.answer {
            Some(Ok(found)) => found,
            Some(Err(error)) => {
                let trouble = Trouble::from(error.clone());
                return vec![problem_note(&trouble.problem(cx), cx).into_any_element()];
            }
            None if self.eq.is_asked() => return vec![finding(t(cx, "chooser_loading"), cx)],
            None => return vec![finding(t(cx, "eq_dir_needed"), cx)],
        };
        if found.blocked {
            let text = t(cx, "eq_preview_blocked");
            return vec![note(Severity::Error, text, None, cx).into_any_element()];
        }
        if found.ears.left.is_none() && found.ears.right.is_none() {
            return vec![finding(t(cx, "eq_preview_empty"), cx)];
        }
        let left = ear_text(found, found.ears.left, cx);
        let right = ear_text(found, found.ears.right, cx);
        let text = tf(cx, "eq_ears", &[("left", &left), ("right", &right)]);
        vec![finding(text, cx), plot(&found.curves, cx)]
    }
}

/// What a measurement file holds and who uses it, a line for each fact.
fn summary(file: &MeasurementFile, assigned: &Assigned, cx: &App) -> Vec<SharedString> {
    let rate = file.sample_rate.to_string();
    let mut sentences = vec![match file.format {
        ExternalFormat::Rew => {
            let count = measured::usable(file).count().to_string();
            let values = [("count", &*count), ("rate", &rate)];
            tf(cx, "room_file_summary_rew", &values)
        }
        ExternalFormat::Dirac => tf(
            cx,
            "room_file_summary_dirac",
            &[
                ("title", file.title.as_deref().unwrap_or_default()),
                ("speakers", &file.speakers.len().to_string()),
                ("positions", &file.positions.len().to_string()),
                ("rate", &rate),
            ],
        ),
    }];
    // The calibration of a project belongs to its room microphone.
    if let Some(name) = &file.microphone
        && file.purpose == Purpose::Room
        && file.mic_calibration
    {
        let values = [("name", &**name)];
        sentences.push(tf(cx, "room_file_microphone_calibrated", &values));
    }
    let name = |id: &Option<String>| {
        let mut measurements = file.measurements.iter();
        let found = measurements.find(|measurement| Some(&measurement.id) == id.as_ref());
        found.map(|measurement| measurement_name(measurement, cx))
    };
    let used = assigned.speakers();
    if let [Some(left), Some(right)] = &assigned.cups.each_ref().map(name) {
        let values = [("left", &**left), ("right", &**right)];
        sentences.push(tf(cx, "measurement_used_cups", &values));
    } else if !used.is_empty() {
        let values = [("speakers", &*used.join(", "))];
        sentences.push(tf(cx, "measurement_used", &values));
    }
    sentences
}

pub(super) fn measurement_name(
    measurement: &crate::desk::MeasuredResponse,
    cx: &App,
) -> SharedString {
    match measurement.position {
        Some(position) => {
            let position = position.to_string();
            let values = [("name", &*measurement.name), ("n", &position)];
            tf(cx, "option_measurement_at_position", &values)
        }
        None => measurement.name.clone().into(),
    }
}

fn slot_lines(report: &EqSlotReport, cx: &App) -> Vec<AnyElement> {
    let Some(name) = &report.name else {
        let text_file = report.folder_default.replace(".csv", ".txt");
        let values = [("csv", &*report.folder_default), ("txt", &text_file)];
        return vec![finding(tf(cx, "eq_folder_missing", &values), cx)];
    };
    if let Some(error) = &report.error {
        let text = tf(cx, "eq_error", &[("message", error)]);
        return vec![note(Severity::Error, text, None, cx).into_any_element()];
    }
    let mut facts = Vec::new();
    match report.format {
        Some(EqFormat::EqApo) => facts.push(t(cx, "eq_format_eqapo")),
        Some(EqFormat::Csv) => facts.push(t(cx, "eq_format_csv")),
        None => {}
    }
    if report.channels == Some(EqChannels::Split) {
        facts.push(t(cx, "eq_channels_split"));
    }
    if let Some(config) = &report.eqapo {
        let [left, right] = config.preamp_db;
        if left != 0.0 || right != 0.0 {
            let [left_db, right_db] = [left, right].map(|db| format!("{db:+.1}"));
            facts.push(if left == right {
                tf(cx, "eq_preamp", &[("value", &left_db)])
            } else {
                let values = [("left", &*left_db), ("right", &right_db)];
                tf(cx, "eq_preamp_split", &values)
            });
        }
        if config.bypassed > 0 {
            let count = config.bypassed.to_string();
            facts.push(tf(cx, "eq_bypassed", &[("count", &count)]));
        }
    }
    let values = [("file", &**name), ("facts", &facts.join(" · "))];
    let mut lines = vec![finding(tf(cx, "eq_uses", &values), cx)];
    if !report.ignored.is_empty() {
        let names = report.ignored.join(", ");
        let values = [("names", &*names), ("name", name)];
        lines.push(finding(tf(cx, "eq_ignored", &values), cx));
    }
    lines
}

/// The file that feeds an ear, with its channel where it has one for each.
fn ear_text(found: &EqInspection, feed: Option<EqFeed>, cx: &App) -> SharedString {
    let Some(feed) = feed else {
        return t(cx, "eq_ear_none");
    };
    let report = found.slots.iter().find(|report| report.slot == feed.slot);
    let name = report.and_then(|report| report.name.clone());
    let name = name.unwrap_or_default();
    match feed.channel {
        EqSlot::Both => name.into(),
        EqSlot::Left => format!("{name} ({})", t(cx, "eq_channel_left")).into(),
        EqSlot::Right => format!("{name} ({})", t(cx, "eq_channel_right")).into(),
    }
}

/// The gain of the equalization over the audible range, one line for each ear
/// that has its own.
fn plot(curves: &EqCurves, cx: &App) -> AnyElement {
    let c = Colors::get(cx).clone();
    let ears = [(&curves.left, c.left), (&curves.right, c.right)];
    let same = curves.left == curves.right;
    let lines: Vec<(Vec<f64>, Hsla)> = ears
        .into_iter()
        .take(if same { 1 } else { 2 })
        .filter_map(|(curve, ink)| Some((curve.clone()?, ink)))
        .collect();
    let peak = lines.iter().flat_map(|(curve, _)| curve);
    let peak = peak.fold(6.0_f64, |peak, db| peak.max(db.abs()));
    let reach = (peak / 6.0).ceil() * 6.0;
    let frequency = Rc::new(curves.frequency.clone());
    let (grid, axis) = (c.line, c.field_line);
    let drawing = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let across = |hz: f64| {
                let share = (hz / 20.0).ln() / 1000.0_f64.ln();
                bounds.left() + bounds.size.width * share as f32
            };
            let down = |db: f64| {
                let share = (reach - db) / (2.0 * reach);
                bounds.top() + bounds.size.height * share as f32
            };
            let hair = |from: Point<Pixels>, across: Size<Pixels>, ink: Hsla| {
                fill(Bounds::new(from, across), ink)
            };
            for hz in [100.0, 1000.0, 10000.0] {
                let from = point(across(hz), bounds.top());
                window.paint_quad(hair(from, size(px(1.0), bounds.size.height), grid));
            }
            let from = point(bounds.left(), down(0.0));
            window.paint_quad(hair(from, size(bounds.size.width, px(1.0)), axis));
            for (curve, ink) in &lines {
                let mut path = PathBuilder::stroke(px(1.5));
                for (at, (hz, db)) in frequency.iter().zip(curve).enumerate() {
                    let to = point(across(*hz), down(*db));
                    if at == 0 {
                        path.move_to(to);
                    } else {
                        path.line_to(to);
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, *ink);
                }
            }
        },
    )
    .size_full();
    let mark = |text: String| {
        div()
            .text_size(theme::TEXT_BADGE)
            .text_color(c.muted)
            .child(text)
    };
    let scale = h_flex()
        .w_full()
        .justify_between()
        .child(mark("20 Hz".into()))
        .child(mark(format!("±{reach:.0} dB")))
        .child(mark("20 kHz".into()));
    let legend = (!same).then(|| {
        let ear = |ink: Hsla, key: &str| {
            h_flex()
                .gap(theme::SPACE_1)
                .child(div().w(px(12.0)).h(px(2.0)).bg(ink))
                .child(mark(t(cx, key).to_string()))
        };
        h_flex()
            .gap(theme::SPACE_4)
            .child(ear(c.left, "eq_slot_left"))
            .child(ear(c.right, "eq_slot_right"))
    });
    div()
        .w_full()
        .child(
            div()
                .w_full()
                .h(px(120.0))
                .rounded(theme::RADIUS)
                .border_1()
                .border_color(c.field_line)
                .bg(if c.dark { c.window } else { c.field })
                .overflow_hidden()
                .child(drawing),
        )
        .child(scale)
        .children(legend)
        .into_any_element()
}
