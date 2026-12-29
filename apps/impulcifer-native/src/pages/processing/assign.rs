//! The two dialogs that say what belongs to which speaker: the responses of a
//! measurement file, and the sweeps of one long recording. They work on a copy;
//! OK hands it to the page.

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::findings::measurement_name;
use super::{Entered, Processing};
use crate::confirm;
use crate::desk::{ExternalFormat, MeasurementFile, Purpose};
use crate::form::{Choice, Say};
use crate::measured::{self, Assigned, Ears};
use crate::options::Values as _;
use crate::problem::Trouble;
use crate::strings::{label, t, tf};
use crate::theme;
use crate::widgets;

const SPEAKER_WIDTH: Pixels = px(150.0);
const EAR_WIDTH: Pixels = px(150.0);

fn speakers(first: Say, more: &[&'static str], subwoofers: bool) -> Vec<(SharedString, Say)> {
    let codes = more.iter().copied().chain(measured::speaker_codes());
    let codes = codes.filter(|code| subwoofers || !code.starts_with("LFE"));
    let codes = codes.map(|code| (code.into(), Say::Text(code.into())));
    std::iter::once((SharedString::default(), first))
        .chain(codes)
        .collect()
}

fn dialog<V: Render>(
    title: &'static str,
    sheet: &Entity<V>,
    window: &mut Window,
    cx: &mut App,
    take: impl Fn(&Entity<V>, &mut Window, &mut App) + Clone + 'static,
) {
    let sheet = sheet.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let (taken, take) = (sheet.clone(), take.clone());
        let cancel = widgets::button("assign-cancel", t(cx, "button_cancel"))
            .on_click(|_, window, cx| window.close_dialog(cx));
        let ok =
            widgets::main_button("assign-ok", t(cx, "button_ok")).on_click(move |_, window, cx| {
                take(&taken, window, cx);
                window.close_dialog(cx);
            });
        confirm::with_own_buttons(dialog)
            .width(px(640.0))
            .title(t(cx, title))
            .child(sheet.clone())
            .footer(DialogFooter::new().child(cancel).child(ok))
    });
}

/// Lines that scroll when they are many. `rest` is what else stands in the
/// dialog, so that all of it fits into the smallest window.
fn list(
    id: &'static str,
    lines: Vec<AnyElement>,
    scroll: &ScrollHandle,
    rest: Pixels,
    window: &Window,
    cx: &App,
) -> AnyElement {
    use gpui_kit::component::scroll::ScrollableElement as _;
    let room = (window.viewport_size().height - rest).clamp(px(140.0), px(480.0));
    div()
        .relative()
        .w_full()
        .child(
            div()
                .id(id)
                .w_full()
                .max_h(room)
                .overflow_y_scroll()
                .track_scroll(scroll)
                .child(widgets::rows(lines, cx).pr(theme::SPACE_4)),
        )
        .vertical_scrollbar(scroll)
        .into_any_element()
}

// ---- A measurement file

struct Line {
    id: String,
    name: SharedString,
    subwoofer: bool,
    speaker: Choice,
    /// Only a REW file has a measurement for each ear.
    ears: Option<Choice>,
}

struct Measurements {
    file: MeasurementFile,
    lines: Vec<Line>,
    /// The left and the right one: positions of Dirac Live, or headphone cups.
    sides: Option<[Choice; 2]>,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl Measurements {
    fn new(
        file: MeasurementFile,
        assigned: &Assigned,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let dirac = file.format == ExternalFormat::Dirac;
        let room = file.purpose == Purpose::Room;
        let name = |id: &str| {
            let speaker = file.speakers.iter().find(|s| s.index.to_string() == id);
            let measurement = file.measurements.iter().find(|m| m.id == id);
            match (speaker.filter(|_| dirac), measurement) {
                (Some(speaker), _) => (speaker.name.clone(), speaker.subwoofer),
                (None, Some(measurement)) => (measurement.name.clone(), false),
                (None, None) => (id.to_owned(), false),
            }
        };
        let lines: Vec<_> = assigned
            .rows
            .iter()
            .map(|row| {
                let (name, subwoofer) = name(&row.id);
                let unused = Say::Key("option_room_file_unused");
                let speaker = row.speaker.unwrap_or_default();
                let speaker = Choice::new(speakers(unused, &[], true), speaker, window, cx);
                let ears = (!dirac).then(|| {
                    let mut ears = vec![
                        ("left".into(), Say::Key("option_room_file_left")),
                        ("right".into(), Say::Key("option_room_file_right")),
                    ];
                    if room {
                        ears.insert(0, ("both".into(), Say::Key("option_room_file_both")));
                    }
                    let now = match row.ears {
                        Ears::Both => "both",
                        Ears::Left => "left",
                        Ears::Right => "right",
                    };
                    Choice::new(ears, now, window, cx)
                });
                Line {
                    id: row.id.clone(),
                    name: name.into(),
                    subwoofer,
                    speaker,
                    ears,
                }
            })
            .collect();
        let sides = if file.purpose == Purpose::Headphones {
            let mut entries = vec![("".into(), Say::Key("option_headphone_file_none"))];
            entries.extend(measured::usable(&file).map(|measurement| {
                let name = measurement_name(measurement, cx);
                (measurement.id.clone().into(), Say::Text(name))
            }));
            let cups = assigned.cups.each_ref().map(|cup| {
                let now = cup.as_deref().unwrap_or_default();
                Choice::new(entries.clone(), now, window, cx)
            });
            Some(cups)
        } else if dirac {
            let entries: Vec<_> = file
                .positions
                .iter()
                .map(|position| {
                    let position = position.to_string();
                    let name = tf(cx, "option_room_file_position", &[("n", &position)]);
                    (position.into(), Say::Text(name))
                })
                .collect();
            let positions = assigned
                .positions
                .map(|position| Choice::new(entries.clone(), &position.to_string(), window, cx));
            Some(positions)
        } else {
            None
        };
        let choices = lines
            .iter()
            .flat_map(|line| std::iter::once(&line.speaker).chain(&line.ears))
            .chain(sides.iter().flatten());
        let subscriptions = choices
            .map(|choice| choice.on_choice(window, cx, |_, _, _, _| {}))
            .collect();
        Self {
            lines,
            sides,
            file,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    fn assigned(&self, cx: &App) -> Assigned {
        let mut assigned = Assigned::automatic(&self.file);
        if let Some(sides) = &self.sides {
            let sides = sides.each_ref().map(|side| side.value(cx).to_string());
            if self.file.purpose == Purpose::Headphones {
                assigned.cups = sides.map(|id| Some(id).filter(|id| !id.is_empty()));
            } else {
                let [left, right] = sides.map(|position| position.parse().unwrap_or(1));
                assigned.positions = [left, right];
            }
        }
        for (row, line) in assigned.rows.iter_mut().zip(&self.lines) {
            debug_assert_eq!(row.id, line.id);
            let speaker = line.speaker.value(cx);
            row.speaker = measured::speaker_codes().find(|code| speaker == *code);
            row.ears = match line.ears.as_ref().map(|ears| ears.value(cx)).as_deref() {
                Some("left") => Ears::Left,
                Some("right") => Ears::Right,
                _ => Ears::Both,
            };
        }
        assigned
    }

    fn side_rows(&self, cx: &App) -> Vec<AnyElement> {
        let Some(sides) = &self.sides else {
            return Vec::new();
        };
        let keys = if self.file.purpose == Purpose::Headphones {
            ["label_headphone_file_left", "label_headphone_file_right"]
        } else {
            [
                "label_room_file_left_position",
                "label_room_file_right_position",
            ]
        };
        let sides = sides.iter().zip(keys).zip(["side-left", "side-right"]);
        sides
            .map(|((side, key), id)| {
                let label = label(cx, key);
                let select = side.select(id, label.clone());
                widgets::row(label, None, div().w(px(280.0)).child(select), cx)
            })
            .collect()
    }
}

impl Render for Measurements {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let purpose = self.file.purpose;
        let mut hints = vec![match purpose {
            Purpose::Room => "hint_room_file",
            Purpose::Brir => "hint_brir_file",
            Purpose::Headphones => "hint_headphone_file",
        }];
        if purpose == Purpose::Brir && self.file.format == ExternalFormat::Dirac {
            hints.push("hint_brir_file_dirac");
        }
        let hint = hints.iter().map(|key| t(cx, key)).collect::<Vec<_>>();
        let lines: Vec<_> = self
            .lines
            .iter()
            .enumerate()
            .map(|(at, line)| {
                let about = line.subwoofer.then(|| {
                    let key = match purpose {
                        Purpose::Brir => "brir_file_subwoofer",
                        _ => "room_file_subwoofer",
                    };
                    t(cx, key)
                });
                let named =
                    |key: &str| SharedString::from(format!("{}: {}", line.name, t(cx, key)));
                let speaker = line
                    .speaker
                    .select(("assign-speaker", at), named("room_file_col_speaker"));
                let unused = line.speaker.value(cx).is_empty();
                let control = h_flex()
                    .gap(theme::SPACE_2)
                    .child(div().w(SPEAKER_WIDTH).child(speaker))
                    .when_some(line.ears.as_ref(), |line, ears| {
                        let ears = ears
                            .select(("assign-ears", at), named("room_file_col_ear"))
                            .disabled(unused);
                        line.child(div().w(EAR_WIDTH).child(ears))
                    });
                widgets::row(line.name.clone(), about, control, cx)
            })
            .collect();
        let problem = self.assigned(cx).problem(&self.file);
        let sides = self.side_rows(cx);
        let rest = px(if sides.is_empty() { 280.0 } else { 390.0 });
        v_flex()
            .w_full()
            .gap(theme::SPACE_3)
            .child(widgets::muted(hint.join(" "), cx))
            .when(!sides.is_empty(), |column| {
                column.child(widgets::rows(sides, cx))
            })
            .when(!lines.is_empty(), |column| {
                column.child(list("assign-lines", lines, &self.scroll, rest, window, cx))
            })
            .children(
                problem
                    .map(|problem| widgets::problem_note(&Trouble::from(problem).problem(cx), cx)),
            )
    }
}

/// Which response of a measurement file belongs to which ear.
pub fn measurements(
    page: &mut Processing,
    purpose: Purpose,
    window: &mut Window,
    cx: &mut Context<Processing>,
) {
    let Some((file, assigned)) = page.assigned(purpose) else {
        return;
    };
    let file = file.clone();
    let sheet = cx.new(|cx| Measurements::new(file, &assigned, window, cx));
    let page = cx.weak_entity();
    dialog(
        "dialog_assign_title",
        &sheet,
        window,
        cx,
        move |sheet, window, cx| {
            let sheet = sheet.read(cx);
            let (path, assigned) = (sheet.file.path.clone(), sheet.assigned(cx));
            let _ = page.update(cx, |page, cx| {
                // Another file may have been chosen behind the dialog.
                if page
                    .assigned(purpose)
                    .is_some_and(|(file, _)| file.path == path)
                {
                    page.measured_mut(purpose).own = Some(assigned);
                }
                page.changed(window, cx);
            });
        },
    );
}

// ---- One long recording

struct Sweeps {
    starts: Vec<f64>,
    speakers: Vec<Choice>,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl Sweeps {
    fn order(&self, cx: &App) -> Vec<String> {
        let speakers = self.speakers.iter().map(|choice| choice.value(cx));
        let mut order: Vec<String> = speakers.map(|speaker| speaker.to_string()).collect();
        while order.last().is_some_and(String::is_empty) {
            order.pop();
        }
        order
    }
}

impl Render for Sweeps {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lines = self.starts.iter().zip(&self.speakers).enumerate();
        let lines = lines.map(|(at, (start, speaker))| {
            let (index, seconds) = ((at + 1).to_string(), format!("{start:.2}"));
            let name = tf(cx, "sweep_at", &[("index", &index), ("seconds", &seconds)]);
            let select = speaker.select(("sweep", at), name.clone());
            widgets::row(name, None, div().w(SPEAKER_WIDTH).child(select), cx)
        });
        let lines = lines.collect();
        let problem = measured::order_problem(&self.order(cx));
        v_flex()
            .w_full()
            .gap(theme::SPACE_3)
            .child(widgets::muted(t(cx, "sweeps_hint"), cx))
            .child(list(
                "sweep-lines",
                lines,
                &self.scroll,
                px(240.0),
                window,
                cx,
            ))
            .children(
                problem
                    .map(|problem| widgets::problem_note(&Trouble::from(problem).problem(cx), cx)),
            )
    }
}

/// Which speaker each sweep of the long recording played from.
pub fn sweeps(page: &mut Processing, window: &mut Window, cx: &mut Context<Processing>) {
    let Some(found) = page.recording.found() else {
        return;
    };
    let starts = found.starts_seconds.clone();
    let entries = measured::entries(&Entered(page, cx).text("brir_recording_speakers"));
    let sheet = cx.new(|cx| {
        let speakers: Vec<_> = (0..starts.len())
            .map(|at| {
                let blank = Say::Key("sweep_not_named");
                let now = entries.get(at).map(String::as_str).unwrap_or_default();
                Choice::new(speakers(blank, &["X"], true), now, window, cx)
            })
            .collect();
        let subscriptions = speakers
            .iter()
            .map(|choice| choice.on_choice(window, cx, |_: &mut Sweeps, _, _, _| {}))
            .collect();
        Sweeps {
            starts,
            speakers,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    });
    let page = cx.weak_entity();
    dialog(
        "label_brir_recording_sweeps",
        &sheet,
        window,
        cx,
        move |sheet, window, cx| {
            let order = sheet.read(cx).order(cx).join(",");
            let _ = page.update(cx, |page, cx| {
                page.put("brir_recording_speakers", &order, window, cx);
            });
        },
    );
}
