//! Making the BRIR: the measurement folder, the test signal, and the options of
//! [`crate::options`].

use std::collections::HashMap;

use gpui_kit::component::input::InputState;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Card, Parts};
use crate::desk::{
    Bootstrap, BrirRequest, DECAY_SPEAKERS, Desk, DetectedSweep, JobKind, Latest, Severity,
};
use crate::form::{Choice, Say, enter, number, on_typing, text_input, typed};
use crate::jobs::{self, Jobs};
use crate::options::{self, CARDS, Entry, Group, Opt, Part, Values};
use crate::problem::Trouble;
use crate::strings::{label, t, tf};
use crate::theme::{self, Colors};
use crate::widgets::{self, CHOICE_WIDTH, NUMBER_WIDTH, Pick, field, note, row, rows, wide_row};

/// The state of one option, as its row in the table asks for it.
enum Control {
    Toggle(bool),
    Text(Entity<InputState>),
    Choice(Choice),
    PerSpeaker(Vec<(&'static str, Entity<InputState>)>),
}

struct Controls(HashMap<&'static str, Control>);

/// The controls with the context they are read in.
struct Entered<'a>(&'a Controls, &'a App);

impl Values for Entered<'_> {
    fn text(&self, id: &str) -> String {
        let Self(controls, cx) = self;
        match controls.0.get(id) {
            Some(Control::Toggle(on)) => on.to_string(),
            Some(Control::Text(state)) => typed(state, cx),
            Some(Control::Choice(choice)) => choice.value(cx).to_string(),
            Some(Control::PerSpeaker(states)) => states
                .iter()
                .map(|(speaker, state)| (speaker, typed(state, cx)))
                .filter(|(_, ms)| !ms.is_empty())
                .map(|(speaker, ms)| format!("{speaker}:{}", ms.replace(',', ".")))
                .collect::<Vec<_>>()
                .join(","),
            None => String::new(),
        }
    }

    fn on(&self, id: &str) -> bool {
        matches!(self.0.0.get(id), Some(Control::Toggle(true)))
    }
}

pub struct Processing {
    desk: Desk,
    jobs: Entity<Jobs>,

    folder: Entity<InputState>,
    signal: Choice,
    signal_seconds: Entity<InputState>,
    signal_rate: Entity<InputState>,
    signal_file: Entity<InputState>,
    detecting: Latest,
    detected: Option<Result<DetectedSweep, Trouble>>,

    controls: Controls,
    starting: Latest,
    refused: Option<Trouble>,
    _subscriptions: Vec<Subscription>,
}

impl Processing {
    pub fn new(
        desk: Desk,
        boot: &Bootstrap,
        jobs: Entity<Jobs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let config = &boot.brir_defaults;
        let mut controls = HashMap::new();
        let mut subscriptions = vec![cx.observe(&jobs, |_, _, cx| cx.notify())];
        let mut redraw = |state: &Entity<InputState>, window: &Window, cx: &mut Context<Self>| {
            subscriptions.push(on_typing(state, window, cx, |page, _, _| {
                page.refused = None;
            }));
        };
        for part in options::parts() {
            controls.insert(part.id, Control::Toggle((part.start)(config)));
            for option in options::options_of(part) {
                let start = (option.start)(config);
                let control = match &option.entry {
                    Entry::Toggle => Control::Toggle(start == "true"),
                    Entry::Number(_) | Entry::File(_) => {
                        let state = text_input(&start, window, cx);
                        redraw(&state, window, cx);
                        Control::Text(state)
                    }
                    Entry::Choice(entries) => {
                        let entries = entries()
                            .into_iter()
                            .map(|(value, say)| (value.into(), say))
                            .collect();
                        Control::Choice(Choice::new(entries, &start, window, cx))
                    }
                    Entry::PerSpeaker => Control::PerSpeaker(
                        DECAY_SPEAKERS
                            .iter()
                            .map(|&speaker| (speaker, text_input("", window, cx)))
                            .collect(),
                    ),
                };
                controls.insert(option.id, control);
            }
        }
        for control in controls.values() {
            if let Control::Choice(choice) = control {
                subscriptions.push(choice.on_choice(window, cx, |page, _, _, _| {
                    page.refused = None;
                }));
            }
        }

        let signals = [
            ("auto", "option_test_signal_auto"),
            ("default", "option_test_signal_default"),
            ("manual", "option_test_signal_manual"),
            ("file", "option_test_signal_file"),
        ];
        let signals = signals
            .map(|(value, key)| (value.into(), Say::Key(key)))
            .to_vec();
        let signal = Choice::new(signals, "auto", window, cx);
        subscriptions.push(signal.on_choice(window, cx, |page, _, _, _| page.refused = None));
        let folder = text_input("", window, cx);
        subscriptions.push(on_typing(&folder, window, cx, |page, _, _| {
            page.refused = None;
            page.detected = None;
            page.detecting.give_up();
        }));
        Self {
            desk,
            jobs,
            folder,
            signal,
            signal_seconds: text_input("6.15", window, cx),
            signal_rate: text_input("48000", window, cx),
            signal_file: text_input("", window, cx),
            detecting: Latest::default(),
            detected: None,
            controls: Controls(controls),
            starting: Latest::default(),
            refused: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn translate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.signal.translate(window, cx);
        for control in self.controls.0.values_mut() {
            if let Control::Choice(choice) = control {
                choice.translate(window, cx);
            }
        }
    }

    // ---- The request

    pub fn request(&self, cx: &App) -> Result<BrirRequest, Trouble> {
        let folder = typed(&self.folder, cx);
        if folder.is_empty() {
            return Err(Trouble::Said("error_processing_folder_required"));
        }
        let mut request = BrirRequest::default();
        request.config.dir_path = Some(folder);
        request.config.test_signal = self.test_signal(cx)?;
        options::write(&Entered(&self.controls, cx), &mut request).map_err(Trouble::NotANumber)?;
        Ok(request)
    }

    /// `None` leaves the choice to the service, which looks at the recordings.
    fn test_signal(&self, cx: &App) -> Result<Option<String>, Trouble> {
        match self.signal.value(cx).as_ref() {
            "auto" => Ok(None),
            "manual" => {
                let wrong = || Trouble::Said("error_test_signal_manual_invalid");
                let seconds = number(&typed(&self.signal_seconds, cx)).ok_or_else(wrong)?;
                let rate = number(&typed(&self.signal_rate, cx)).ok_or_else(wrong)?;
                Ok(Some(format!("generate:{seconds}s@{}", rate.round())))
            }
            "file" => match typed(&self.signal_file, cx) {
                file if file.is_empty() => Err(Trouble::Said("error_test_signal_file_required")),
                file => Ok(Some(file)),
            },
            bundled => Ok(Some(bundled.to_owned())),
        }
    }

    pub fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refused = None;
        cx.notify();
        let request = match self.request(cx) {
            Ok(request) => request,
            Err(trouble) => {
                self.refused = Some(trouble);
                return;
            }
        };
        let started = self.desk.start_brir(request, cx);
        jobs::start(
            &mut self.starting,
            &self.jobs,
            started,
            window,
            cx,
            |page, error, _, _| page.refused = Some(error.into()),
        );
    }

    fn detect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.detected = None;
        let request = self.desk.detect_sweep(typed(&self.folder, cx), cx);
        self.detecting
            .ask(request, window, cx, |page, answer, window, cx| {
                if let Ok(DetectedSweep {
                    detection: Some(found),
                    ..
                }) = &answer
                {
                    let seconds = format!("{:.2}", found.duration());
                    let rate = found.fs.to_string();
                    for (state, text) in
                        [(&page.signal_seconds, seconds), (&page.signal_rate, rate)]
                    {
                        enter(state, text, window, cx);
                    }
                }
                page.detected = Some(answer.map_err(Trouble::from));
            });
    }

    // ---- What stands on the page

    pub fn parts(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Parts {
        let mut cards = vec![Card {
            title: t(cx, "studio_card_input_files"),
            aside: None,
            body: self.input_card(cx),
        }];
        for card in CARDS {
            cards.push(Card {
                title: t(cx, card.title),
                aside: None,
                body: v_flex()
                    .id(card.id)
                    .w_full()
                    .children(
                        card.parts
                            .iter()
                            .enumerate()
                            .map(|(at, part)| self.part(at, part, cx)),
                    )
                    .into_any_element(),
            });
        }
        Parts {
            title: t(cx, "studio_processing_title"),
            subtitle: t(cx, "studio_processing_subtitle"),
            trouble: self.refused.as_ref().map(|trouble| trouble.problem(cx)),
            actions: self.actions(cx),
            cards,
        }
    }

    fn actions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let running = self.jobs.read(cx).running();
        let ready = running.is_none() && !self.starting.is_waiting();
        // The strip of the job has the button that cancels it.
        let busy = running.is_some_and(|job| job.view.kind == JobKind::Brir);
        vec![
            widgets::main_button("generate-brir", t(cx, "action_generate_brir"))
                .loading(busy || self.starting.is_waiting())
                .disabled(!ready)
                .on_click(cx.listener(|page, _, window, cx| page.start(window, cx)))
                .into_any_element(),
        ]
    }

    fn input_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let folder = label(cx, "label_your_recordings");
        let mut lines = vec![wide_row(
            folder.clone(),
            None,
            widgets::path_field("measurement-folder", folder, &self.folder, Pick::Folder, cx),
            cx,
        )];
        let signal = label(cx, "label_test_signal_source");
        let control = v_flex()
            .w_full()
            .gap(theme::SPACE_2)
            .child(
                h_flex()
                    .w_full()
                    .gap(theme::SPACE_2)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.signal.select("test-signal", signal.clone())),
                    )
                    .child(
                        widgets::button("detect-sweep", t(cx, "button_detect_sweep"))
                            .loading(self.detecting.is_waiting())
                            .disabled(
                                self.detecting.is_waiting() || typed(&self.folder, cx).is_empty(),
                            )
                            .on_click(cx.listener(|page, _, window, cx| {
                                page.detect(window, cx);
                                cx.notify();
                            })),
                    ),
            )
            .children(self.detection(cx));
        lines.push(wide_row(signal, None, control, cx));
        match self.signal.value(cx).as_ref() {
            "manual" => {
                for (id, key, state) in [
                    (
                        "signal-seconds",
                        "label_sweep_duration",
                        &self.signal_seconds,
                    ),
                    ("signal-rate", "label_sweep_fs", &self.signal_rate),
                ] {
                    let label = label(cx, key);
                    let field = div().w(NUMBER_WIDTH).child(field(id, label.clone(), state));
                    lines.push(row(label, None, field, cx));
                }
            }
            "file" => {
                let label = label(cx, "label_test_signal");
                lines.push(wide_row(
                    label.clone(),
                    None,
                    widgets::path_field("signal-file", label, &self.signal_file, Pick::Audio, cx),
                    cx,
                ));
            }
            _ => {}
        }
        rows(lines, cx).into_any_element()
    }

    /// What the recordings say about the sweep they were made with.
    fn detection(&self, cx: &App) -> Option<Div> {
        let found = match self.detected.as_ref()? {
            Ok(found) => found,
            Err(trouble) => return Some(widgets::problem_note(&trouble.problem(cx), cx)),
        };
        let Some(sweep) = &found.detection else {
            let text = t(cx, "message_sweep_detect_failed");
            return Some(note(Severity::Warning, text, None, cx));
        };
        let sure = sweep.confidence == "high";
        let confidence = t(
            cx,
            if sure {
                "message_sweep_detect_confidence_high"
            } else {
                "message_sweep_detect_confidence_low"
            },
        );
        let text = tf(
            cx,
            "message_sweep_detected",
            &[
                ("fs", &sweep.fs.to_string()),
                ("duration", &format!("{:.2}", sweep.duration())),
                ("segments", &sweep.n_segments.to_string()),
                ("files", &sweep.source_files.join(", ")),
                ("confidence", &confidence),
            ],
        );
        let severity = if sure {
            Severity::Info
        } else {
            Severity::Warning
        };
        Some(note(severity, text, None, cx))
    }

    /// A switch, and below it the options it turns on.
    fn part(&self, at: usize, part: &'static Part, cx: &mut Context<Self>) -> AnyElement {
        let (hairline, border) = {
            let c = Colors::get(cx);
            (c.hairline, c.border)
        };
        let on = Entered(&self.controls, cx).on(part.id);
        let title = label(cx, part.label);
        let head = row(
            title.clone(),
            Some(t(cx, part.help)),
            self.toggle(part.id, title, on, false, cx),
            cx,
        );
        v_flex()
            .w_full()
            .py(px(10.0))
            .when(at > 0, |div| div.border_t_1().border_color(hairline))
            .child(head)
            .when(on && !part.groups.is_empty(), |column| {
                column.child(
                    v_flex()
                        .w_full()
                        .mt(theme::SPACE_2)
                        .pl(theme::SPACE_4)
                        .border_l_1()
                        .border_color(border)
                        .children(part.groups.iter().map(|group| self.group(group, cx))),
                )
            })
            .into_any_element()
    }

    fn group(&self, group: &'static Group, cx: &mut Context<Self>) -> AnyElement {
        let offered: Vec<&'static Opt> = {
            let values = Entered(&self.controls, cx);
            let offered = group.options.iter();
            offered.filter(|option| (option.offered)(&values)).collect()
        };
        let lines: Vec<AnyElement> = offered
            .into_iter()
            .map(|option| self.option(option, cx))
            .collect();
        v_flex()
            .w_full()
            .children(
                group
                    .title
                    .map(|title| widgets::subheading(t(cx, title), cx)),
            )
            .child(rows(lines, cx))
            .into_any_element()
    }

    fn option(&self, option: &'static Opt, cx: &mut Context<Self>) -> AnyElement {
        let label = label(cx, option.label);
        let (locked, help) = {
            let values = Entered(&self.controls, cx);
            ((option.locked)(&values), (option.help)(&values))
        };
        let help = locked.or(help).map(|key| t(cx, key));
        let locked = locked.is_some();
        match (&self.controls.0[option.id], &option.entry) {
            (Control::Toggle(on), _) => {
                let switch = self.toggle(option.id, label.clone(), *on && !locked, locked, cx);
                row(label, help, switch, cx)
            }
            (Control::Text(state), Entry::File(what)) => {
                let field = widgets::path_field(option.id, label.clone(), state, *what, cx);
                wide_row(label, help, field, cx)
            }
            (Control::Text(state), entry) => {
                let unit = match entry {
                    Entry::Number(Some(unit)) => Some(t(cx, unit)),
                    _ => None,
                };
                let field = field(option.id, label.clone(), state)
                    .disabled(locked)
                    .when_some(unit, |field, unit| field.suffix(widgets::muted(unit, cx)));
                row(label, help, div().w(NUMBER_WIDTH).child(field), cx)
            }
            (Control::Choice(choice), _) => {
                let select = choice.select(option.id, label.clone()).disabled(locked);
                row(label, help, div().w(CHOICE_WIDTH).child(select), cx)
            }
            (Control::PerSpeaker(states), _) => {
                let fields = states.iter().map(|(speaker, state)| {
                    h_flex()
                        .w(px(116.0))
                        .gap(theme::SPACE_2)
                        .child(widgets::code(*speaker, cx).w(px(32.0)).flex_none())
                        .child(div().flex_1().min_w_0().child(field(
                            *speaker,
                            (*speaker).into(),
                            state,
                        )))
                });
                let grid = h_flex()
                    .id(option.id)
                    .w_full()
                    .flex_wrap()
                    .gap_x(theme::SPACE_4)
                    .gap_y(theme::SPACE_2)
                    .children(fields);
                wide_row(label, help, grid, cx)
            }
        }
    }

    fn toggle(
        &self,
        id: &'static str,
        label: SharedString,
        on: bool,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let turn = cx.listener(move |page, on, _, cx| {
            page.controls.0.insert(id, Control::Toggle(*on));
            page.refused = None;
            cx.notify();
        });
        widgets::switch(id, label, on, turn).disabled(locked)
    }
}

#[cfg(test)]
impl Processing {
    pub fn folder(&self) -> &Entity<InputState> {
        &self.folder
    }
}
