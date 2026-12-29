//! What a finished BRIR says about its measurement: first what the person should
//! act on, in sentences, then the numbers they rest on for each speaker and ear.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use crate::desk::{Alignment, HeadphoneAverage, JobResult, JobStatus, LowEnd, SLOTS, Severity};
use crate::jobs::{self, Job};
use crate::strings::{label, t, tf};
use crate::theme::{self, Colors};
use crate::widgets::{self, Cell, Help, Mark, code, fact, note, table};

/// From here on a number is worth a word, as in the README of the output.
const HEAD_TURNED_DEG: f64 = 3.0;
const INPUTS_DIFFER_DB: f64 = 3.0;
const BALANCE_OFF_DB: f64 = 2.0;
const RECORDINGS_DIFFER_DB: f64 = 6.0;

/// Warnings of the log that the sentences here replace.
const REPLACED: [&str; 5] = [
    "cli_itd_pairing_warning",
    "cli_itd_head_turned_left",
    "cli_itd_head_turned_right",
    "cli_low_end_cut_warning_left",
    "cli_low_end_cut_warning_right",
];

pub struct Report<'a> {
    job: &'a Job,
    /// Only when the crop of the start took something from the bass, or was
    /// moved to keep it.
    low_end: Option<&'a LowEnd>,
    alignment: Option<&'a Alignment>,
    /// Only when several recordings were averaged.
    headphones: Option<&'a HeadphoneAverage>,
}

fn signed(value: f64, decimals: usize) -> String {
    let text = format!("{value:+.decimals$}");
    let nothing = text[1..].bytes().all(|byte| matches!(byte, b'0' | b'.'));
    if nothing { text[1..].into() } else { text }
}

fn or_dash(value: Option<String>) -> String {
    value.unwrap_or_else(|| "–".into())
}

fn hertz(hz: f64) -> String {
    match hz {
        hz if hz < 1000.0 => format!("{hz:.0} Hz"),
        hz => format!("{} kHz", (hz / 100.0).round() / 10.0),
    }
}

fn extended(low_end: &LowEnd) -> bool {
    low_end.mode == "extend" && low_end.effective_head_ms > low_end.requested_head_ms
}

fn turned(yaw: f64, cx: &App) -> SharedString {
    let side = if yaw >= 0.0 {
        "value_itd_left"
    } else {
        "value_itd_right"
    };
    let (deg, side) = (format!("{:.1}", yaw.abs()), t(cx, side));
    tf(cx, "value_itd_yaw", &[("deg", &deg), ("side", &side)])
}

fn section(
    id: &'static str,
    title: SharedString,
    help: Option<Help>,
    children: Vec<AnyElement>,
) -> AnyElement {
    let mark = help.map(|help| Mark::new(id, title.clone(), help));
    v_flex()
        .w_full()
        .flex_none()
        .gap(theme::SPACE_2)
        .child(
            h_flex()
                .gap(px(6.0))
                .child(
                    div()
                        .min_w_0()
                        .text_size(theme::TEXT_HEADING)
                        .line_height(px(22.0))
                        .font_weight(theme::TITLE)
                        .child(title),
                )
                .children(mark),
        )
        .children(children)
        .into_any_element()
}

impl<'a> Report<'a> {
    /// None for a job with nothing to report.
    pub fn of(job: &'a Job) -> Option<Self> {
        let Some(JobResult::Brir(result)) = &job.view.result else {
            return None;
        };
        let low_end = result.low_end.as_ref().filter(|report| report.exceeded);
        let alignment = Some(&result.alignment).filter(|report| !report.speakers.is_empty());
        let headphones = result.headphones.as_ref();
        let headphones = headphones.filter(|report| report.files.len() > 1);
        let content = low_end.is_some() || alignment.is_some() || headphones.is_some();
        (content && job.view.status == JobStatus::Succeeded).then_some(Self {
            job,
            low_end,
            alignment,
            headphones,
        })
    }

    /// `room` is the height it may take; what does not fit is scrolled to.
    pub fn show(&self, scroll: &ScrollHandle, room: Pixels, cx: &App) -> AnyElement {
        let sections = [
            Some(self.findings(cx)),
            self.low_end.map(|report| low_end(report, cx)),
            self.alignment.map(|report| alignment(report, cx)),
            self.headphones.map(|report| headphones(report, cx)),
        ];
        div()
            .relative()
            .w_full()
            .child(
                div()
                    .id("job-report")
                    .role(Role::Document)
                    .aria_label(t(cx, "job_report"))
                    .test_support()
                    .w_full()
                    .h(room)
                    .overflow_y_scroll()
                    .track_scroll(scroll)
                    .child(
                        v_flex()
                            .w_full()
                            .pr(theme::SPACE_4)
                            .pb(theme::SPACE_2)
                            .gap(theme::SPACE_5)
                            .children(sections.into_iter().flatten()),
                    ),
            )
            .vertical_scrollbar(scroll)
            .into_any_element()
    }

    /// What the person should act on.
    fn findings(&self, cx: &App) -> AnyElement {
        let mut notes: Vec<(SharedString, Option<SharedString>)> = Vec::new();
        if let Some(report) = self.low_end.filter(|report| !extended(report)) {
            notes.extend(bass_cut(report, cx).map(|text| (text, None)));
        }
        if let Some(report) = self.alignment {
            let level = |db: f64| format!("{:.1}", db.abs());
            let settled = report.predicted_balance_db.is_some();
            let predicted = report.predicted_balance_db;
            if let Some(db) = predicted.filter(|db| db.abs() >= BALANCE_OFF_DB) {
                let key = if db > 0.0 {
                    "report_balance_left"
                } else {
                    "report_balance_right"
                };
                let setting = label(cx, "label_balance");
                let advice = tf(cx, "report_balance_fix", &[("setting", &setting)]);
                notes.push((tf(cx, key, &[("db", &level(db))]), Some(advice)));
            }
            // The headphone recording passed through the same inputs, so where
            // there is one the balance above is the one that counts.
            let inputs = report.input_balance_db.filter(|_| !settled);
            if let Some(db) = inputs.filter(|db| db.abs() >= INPUTS_DIFFER_DB) {
                let key = if db > 0.0 {
                    "report_inputs_left"
                } else {
                    "report_inputs_right"
                };
                let text = tf(cx, key, &[("db", &level(db))]);
                notes.push((text, Some(t(cx, "report_inputs_fix"))));
            }
            if let Some(yaw) = report.yaw_deg.filter(|yaw| yaw.abs() >= HEAD_TURNED_DEG) {
                let text = tf(cx, "report_head_turned", &[("yaw", &turned(yaw, cx))]);
                let setting = label(cx, "label_itd_mode");
                let choice = t(cx, "option_itd_mode_symmetric");
                let values = [("setting", &*setting), ("choice", &*choice)];
                let advice = tf(cx, "report_head_turned_fix", &values);
                notes.push((text, (report.mode == "off").then_some(advice)));
            }
        }
        if let Some(report) = self.headphones {
            let spread = report.spread.iter();
            let wide = spread.filter(|b| b.left_db.max(b.right_db) >= RECORDINGS_DIFFER_DB);
            let bands = wide.map(|band| format!("{}–{}", hertz(band.lo_hz), hertz(band.hi_hz)));
            let bands = bands.collect::<Vec<_>>().join(", ");
            if !bands.is_empty() {
                notes.push((tf(cx, "headphones_vary", &[("bands", &bands)]), None));
            }
        }
        let rest = jobs::warnings(self.job);
        let rest = rest.filter(|(key, _)| key.is_none_or(|key| !REPLACED.contains(&key)));
        notes.extend(rest.map(|(_, text)| (text, None)));
        let column = v_flex().w_full().flex_none().gap(theme::SPACE_2);
        if notes.is_empty() {
            let text = t(cx, "report_nothing");
            return column
                .child(note(Severity::Info, text, None, cx))
                .into_any_element();
        }
        let notes = notes
            .into_iter()
            .map(|(text, advice)| note(Severity::Warning, text, advice, cx));
        column.children(notes).into_any_element()
    }
}

/// The ear that lost the most, and what would keep it.
fn bass_cut(report: &LowEnd, cx: &App) -> Option<SharedString> {
    let ears = report.speakers.iter().flat_map(|speaker| {
        [
            (speaker, "value_itd_left", speaker.left),
            (speaker, "value_itd_right", speaker.right),
        ]
    });
    let (speaker, ear, loss) =
        ears.max_by(|(_, _, a), (_, _, b)| a.db.abs().total_cmp(&b.db.abs()))?;
    let (ear, hz, db) = (t(cx, ear), format!("{:.0}", loss.hz), signed(loss.db, 1));
    let mut values = vec![
        ("speaker", speaker.speaker.as_str()),
        ("ear", &*ear),
        ("hz", &hz),
        ("db", &db),
    ];
    let Some(head) = report.suggested_head_ms else {
        return Some(tf(cx, "low_end_body_cut_no_fit", &values));
    };
    let suggested = format!("{head:.1}");
    let latency = format!("{:.1}", head - report.requested_head_ms);
    values.extend([("suggested", &*suggested), ("latency", &*latency)]);
    Some(tf(cx, "low_end_body_cut", &values))
}

fn low_end(report: &LowEnd, cx: &App) -> AnyElement {
    let warning = Colors::get(cx).warning;
    // In the order of the other tables; the service lists them as it read them.
    let mut speakers: Vec<_> = report.speakers.iter().collect();
    speakers.sort_by_key(|loss| SLOTS.iter().position(|slot| slot.code == loss.speaker));
    let lines = speakers.into_iter().map(|speaker| {
        let ears = [speaker.left, speaker.right].map(|ear| Cell {
            text: format!("{} dB · {}", signed(ear.db, 1), hertz(ear.hz)).into(),
            ink: (ear.db.abs() > report.threshold_db).then_some(warning),
        });
        (speaker.speaker.clone().into(), ears.to_vec())
    });
    let columns = ["th_itd_speaker", "eq_slot_left", "eq_slot_right"].map(|key| t(cx, key));
    let numbers = table("low-end-table", &columns, lines.collect(), cx);
    let from = format!("{:.1}", report.requested_head_ms);
    if !extended(report) {
        let help = Help::of(&["low_end_hint_band"], cx);
        return section("low-end", t(cx, "low_end_title_cut"), help, vec![numbers]);
    }
    let to = format!("{:.1}", report.effective_head_ms);
    let title = tf(
        cx,
        "low_end_title_extended",
        &[("from", &from), ("to", &to)],
    );
    let residual = format!("{:.1}", report.residual_db);
    let latency = format!("{:.1}", report.effective_head_ms - report.requested_head_ms);
    let values = [("residual", &*residual), ("latency", &*latency)];
    let text = widgets::finding(tf(cx, "low_end_body_extended", &values), cx);
    let hint = tf(cx, "low_end_hint_latency", &[("from", &from)]);
    section("low-end", title, Help::new([hint]), vec![text, numbers])
}

fn alignment(report: &Alignment, cx: &App) -> AnyElement {
    let c = Colors::get(cx);
    let number = |key: &str, value: Option<f64>, off: bool, cx: &App| {
        let text = or_dash(value.map(|db| format!("{} dB", signed(db, 1))));
        let value = code(text, cx);
        let value = if off {
            value.text_color(c.warning)
        } else {
            value
        };
        fact(label(cx, key), value, cx)
    };
    let reaches = |value: Option<f64>, limit: f64| value.is_some_and(|value| value.abs() >= limit);
    let words = |text: SharedString| {
        div()
            .text_size(theme::TEXT_META)
            .line_height(px(18.0))
            .child(text)
    };
    let yaw = match report.yaw_deg {
        Some(yaw) if yaw.abs() >= HEAD_TURNED_DEG => words(turned(yaw, cx)).text_color(c.warning),
        Some(yaw) => words(turned(yaw, cx)),
        None => words(or_dash(None).into()),
    };
    let offset = report.common_offset_us;
    let offset = or_dash(offset.map(|us| format!("{} µs", signed(us as f64, 0))));
    let mode = match report.mode.as_str() {
        "symmetric" => "option_itd_mode_symmetric",
        "model" => "option_itd_mode_model",
        _ => "option_itd_mode_off",
    };
    let mut facts = vec![
        fact(label(cx, "label_itd_mode"), words(t(cx, mode)), cx),
        fact(label(cx, "label_itd_yaw"), yaw, cx),
        fact(label(cx, "label_itd_offset"), code(offset, cx), cx),
        number(
            "label_itd_input_balance",
            report.input_balance_db,
            reaches(report.input_balance_db, INPUTS_DIFFER_DB),
            cx,
        ),
    ];
    if report.headphone_balance_db.is_some() || report.predicted_balance_db.is_some() {
        facts.push(number(
            "label_itd_headphone_balance",
            report.headphone_balance_db,
            false,
            cx,
        ));
        facts.push(number(
            "label_itd_predicted_balance",
            report.predicted_balance_db,
            reaches(report.predicted_balance_db, BALANCE_OFF_DB),
            cx,
        ));
    }
    let asymmetry = report.hf_asymmetry_db;
    facts.push(number("label_itd_hf_asymmetry", asymmetry, false, cx));
    let source = match report.head_radius_source.as_str() {
        "given" => "value_itd_radius_given",
        "estimated" => "value_itd_radius_estimated",
        _ => "value_itd_radius_default",
    };
    let radius = format!("{:.1} cm ({})", report.head_radius_cm, t(cx, source));
    let radius = words(radius.into());
    facts.push(fact(label(cx, "label_itd_head_radius"), radius, cx));

    let whole = |us: Option<i64>| or_dash(us.map(|us| signed(us as f64, 0)));
    let lines = report.speakers.iter().map(|speaker| {
        let cells = [
            whole(speaker.measured_us),
            whole(Some(speaker.model_us)),
            whole(speaker.after_us),
            or_dash(speaker.lf_ild_db.map(|db| signed(db, 1))),
        ];
        let cells = cells.map(|text| Cell {
            text: text.into(),
            // Its timing was too far off to be corrected.
            ink: speaker.skipped.then_some(c.muted),
        });
        (speaker.speaker.clone().into(), cells.to_vec())
    });
    let columns = [
        "th_itd_speaker",
        "th_itd_measured",
        "th_itd_model",
        "th_itd_after",
        "th_itd_lf_ild",
    ];
    let columns = columns.map(|key| t(cx, key));
    let numbers = table("timing-table", &columns, lines.collect(), cx);
    section(
        "ear-timing",
        t(cx, "label_itd_report"),
        Help::of(&["hint_itd_report"], cx),
        vec![widgets::facts(facts).into_any_element(), numbers],
    )
}

fn headphones(report: &HeadphoneAverage, cx: &App) -> AnyElement {
    let warning = Colors::get(cx).warning;
    let files = v_flex().children(report.files.iter().map(|file| code(file.clone(), cx)));
    let lines = report.spread.iter().map(|band| {
        let ears = [band.left_db, band.right_db].map(|db| Cell {
            text: format!("{db:.1} dB").into(),
            ink: (db >= RECORDINGS_DIFFER_DB).then_some(warning),
        });
        let name = format!("{}–{}", hertz(band.lo_hz), hertz(band.hi_hz));
        (name.into(), ears.to_vec())
    });
    let columns = ["th_headphone_band", "eq_slot_left", "eq_slot_right"].map(|key| t(cx, key));
    let numbers = table("spread-table", &columns, lines.collect(), cx);
    let count = report.files.len().to_string();
    let title = tf(cx, "label_headphone_average_title", &[("count", &count)]);
    let help = Help::of(&["hint_headphone_spread"], cx);
    section(
        "headphone-spread",
        title,
        help,
        vec![files.into_any_element(), numbers],
    )
}
