//! Making the BRIR. What can be chosen stands in [`crate::options`]; the page
//! holds the values, asks the service about them as they change, and says below
//! a field what it found out.

mod assign;
mod findings;

use std::collections::{HashMap, HashSet};

use gpui_kit::assets::IconName;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Card, Parts};
use crate::desk::{
    Bootstrap, BrirRequest, Check, DECAY_SPEAKERS, Desk, DetectedSweep, EqChoices, EqInspection,
    JobKind, Latest, MeasurementFile, Purpose, RecordingInspection, SweepLocations,
    TestSignalCheck, TestSignalVerdict,
};
use crate::form::{Choice, enter, on_typing, text_input, typed};
use crate::jobs::{self, Jobs};
use crate::measured::Assigned;
use crate::options::{self, Blank, Block, CARDS, Entry, Fold, Opt, SignalReads, Values, Wrong};
use crate::problem::Trouble;
use crate::strings::{label, t, tf};
use crate::theme::{self, Colors};
use crate::widgets::{self, CHOICE_WIDTH, NUMBER_WIDTH, Pick, field, row, rows, wide_row};

/// The state of one option, as its row in the table asks for it.
enum Control {
    Toggle(bool),
    Text(Entity<InputState>),
    Choice(Choice),
    Several(Vec<&'static str>),
    /// Never empty: the first line stands for the folder's own file.
    Takes(Vec<Take>),
    PerSpeaker(Vec<(&'static str, Entity<InputState>)>),
    Map(Purpose),
    Nothing,
}

/// What the first line of a list means while it is empty.
const HEADPHONES_BLANK: Option<Blank> = Some(Blank::Text("headphones.wav"));

struct Take {
    /// Told apart from the others for as long as the app runs.
    number: usize,
    file: Entity<InputState>,
    _subscription: Subscription,
}

/// A measurement file: what it holds, and what the person has made of that.
#[derive(Default)]
struct Measured {
    check: Check<String, MeasurementFile>,
    /// What the person assigned, and in which file. It holds whenever the file
    /// that is read is that one, however often the file was put away meanwhile.
    /// Without it the service's own assignment stands.
    own: Option<(MeasurementFile, Assigned)>,
}

pub struct Processing {
    desk: Desk,
    jobs: Entity<Jobs>,
    controls: HashMap<&'static str, Control>,
    /// What each option stood at when the app started.
    starts: HashMap<&'static str, String>,
    /// The folds that are open.
    open: HashSet<&'static str>,
    takes: usize,

    detecting: Latest,
    /// The folder that was looked at, and what it said.
    detected: Option<(String, Result<DetectedSweep, Trouble>)>,
    room: Measured,
    speakers: Measured,
    headphones: Measured,
    recording: Check<RecordingInspection, SweepLocations>,
    signal: Check<(String, TestSignalCheck), TestSignalVerdict>,
    eq: Check<(String, EqChoices), EqInspection>,

    refused: Option<Trouble>,
    _subscriptions: Vec<Subscription>,
}

/// The page as the option table reads it.
struct Entered<'a>(&'a Processing, &'a App);

impl Values for Entered<'_> {
    fn text(&self, id: &str) -> String {
        let Self(page, cx) = self;
        match page.controls.get(id) {
            Some(Control::Toggle(on)) => on.to_string(),
            Some(Control::Text(state)) => typed(state, cx),
            Some(Control::Choice(choice)) => choice.value(cx).to_string(),
            Some(Control::Several(chosen)) => chosen.join(","),
            Some(Control::Takes(takes)) => page.takes(takes, cx).join("\n"),
            Some(Control::PerSpeaker(states)) => states
                .iter()
                .map(|(speaker, state)| (speaker, typed(state, cx)))
                .filter(|(_, ms)| !ms.is_empty())
                .map(|(speaker, ms)| format!("{speaker}:{}", ms.replace(',', ".")))
                .collect::<Vec<_>>()
                .join(","),
            Some(Control::Map(purpose)) => page
                .assigned(*purpose)
                .map(|(file, assigned)| assigned.map(file))
                .unwrap_or_default(),
            Some(Control::Nothing) | None => String::new(),
        }
    }

    fn on(&self, id: &str) -> bool {
        matches!(self.0.controls.get(id), Some(Control::Toggle(true)))
    }
}

fn blank_text(blank: Option<Blank>, cx: &App) -> SharedString {
    match blank {
        Some(Blank::Key(key)) => t(cx, key),
        Some(Blank::Text(text)) => text.into(),
        None => SharedString::default(),
    }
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
        let mut page = Self {
            desk,
            controls: HashMap::new(),
            starts: HashMap::new(),
            open: HashSet::new(),
            takes: 0,
            detecting: Latest::default(),
            detected: None,
            room: Measured::default(),
            speakers: Measured::default(),
            headphones: Measured::default(),
            recording: Check::default(),
            signal: Check::default(),
            eq: Check::default(),
            refused: None,
            _subscriptions: vec![cx.observe(&jobs, |_, _, cx| cx.notify())],
            jobs,
        };
        for block in options::blocks() {
            if let Some(switch) = &block.switch {
                let on = (switch.start)(config);
                page.controls.insert(switch.id, Control::Toggle(on));
                page.starts.insert(switch.id, on.to_string());
            }
            for option in block.options() {
                if page.controls.contains_key(option.id) {
                    continue;
                }
                let start = (option.start)(config);
                let control = page.control(option, &start, window, cx);
                page.controls.insert(option.id, control);
                page.starts.insert(option.id, start);
            }
        }
        page.ask_again(window, cx);
        page
    }

    fn control(
        &mut self,
        option: &Opt,
        start: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Control {
        match &option.entry {
            Entry::Toggle => Control::Toggle(start == "true"),
            Entry::Number(_) | Entry::Text | Entry::File(_) => {
                let state = text_input(start, window, cx);
                let blank = blank_text(option.blank, cx);
                state.update(cx, |state, cx| state.set_placeholder(blank, window, cx));
                self._subscriptions
                    .push(on_typing(&state, window, cx, Self::changed));
                Control::Text(state)
            }
            Entry::Choice(entries) => {
                let entries = entries().into_iter();
                let entries = entries.map(|(value, say)| (value.into(), say)).collect();
                let choice = Choice::new(entries, start, window, cx);
                self._subscriptions
                    .push(choice.on_choice(window, cx, |page, _, window, cx| {
                        page.changed(window, cx);
                    }));
                Control::Choice(choice)
            }
            Entry::Several(_) => Control::Several(Vec::new()),
            Entry::Takes => Control::Takes(vec![self.take("", HEADPHONES_BLANK, window, cx)]),
            Entry::PerSpeaker => Control::PerSpeaker(
                DECAY_SPEAKERS
                    .iter()
                    .map(|&speaker| {
                        let state = text_input("", window, cx);
                        self._subscriptions
                            .push(on_typing(&state, window, cx, Self::changed));
                        (speaker, state)
                    })
                    .collect(),
            ),
            Entry::Map(purpose) => Control::Map(*purpose),
            Entry::Finding => Control::Nothing,
        }
    }

    fn take(
        &mut self,
        path: &str,
        blank: Option<Blank>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Take {
        self.takes += 1;
        let file = text_input(path, window, cx);
        let blank = blank_text(blank, cx);
        file.update(cx, |state, cx| state.set_placeholder(blank, window, cx));
        Take {
            number: self.takes,
            _subscription: on_typing(&file, window, cx, Self::changed),
            file,
        }
    }

    pub fn translate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for control in self.controls.values_mut() {
            if let Control::Choice(choice) = control {
                choice.translate(window, cx);
            }
        }
        for option in options::blocks().flat_map(Block::options) {
            if let Some(Control::Text(state)) = self.controls.get(option.id) {
                let blank = blank_text(option.blank, cx);
                state.update(cx, |state, cx| state.set_placeholder(blank, window, cx));
            }
        }
    }

    // ---- The values

    /// The recordings that the lines of a list stand for. An empty first line is
    /// the folder's own file once another line names one; alone it leaves the
    /// choice to the service.
    fn takes(&self, takes: &[Take], cx: &App) -> Vec<String> {
        let mut files: Vec<_> = takes.iter().map(|take| typed(&take.file, cx)).collect();
        if files[0].is_empty() && files.iter().any(|file| !file.is_empty()) {
            files[0] = "headphones.wav".into();
        }
        files.retain(|file| !file.is_empty());
        files
    }

    fn measured(&self, purpose: Purpose) -> &Measured {
        match purpose {
            Purpose::Room => &self.room,
            Purpose::Brir => &self.speakers,
            Purpose::Headphones => &self.headphones,
        }
    }

    fn measured_mut(&mut self, purpose: Purpose) -> &mut Measured {
        match purpose {
            Purpose::Room => &mut self.room,
            Purpose::Brir => &mut self.speakers,
            Purpose::Headphones => &mut self.headphones,
        }
    }

    /// What a measurement file holds, and which of it is used for which ear.
    fn assigned(&self, purpose: Purpose) -> Option<(&MeasurementFile, Assigned)> {
        let measured = self.measured(purpose);
        let file = measured.check.found()?;
        let own = measured.own.as_ref().filter(|(of, _)| of == file);
        let assigned = match own {
            Some((_, assigned)) => assigned.clone(),
            None => Assigned::automatic(file),
        };
        Some((file, assigned))
    }

    /// Takes over what the person assigned in `file`.
    pub fn assign(
        &mut self,
        file: MeasurementFile,
        assigned: Assigned,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let purpose = file.purpose;
        self.measured_mut(purpose).own = Some((file, assigned));
        self.changed(window, cx);
    }

    /// Enters a value for the person, written as the option table writes it.
    pub fn put(
        &mut self,
        id: &'static str,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.controls.get_mut(id) {
            Some(Control::Toggle(on)) => *on = value == "true",
            Some(Control::Text(state)) => enter(state, value.to_owned(), window, cx),
            Some(Control::Choice(choice)) => choice.choose(value, window, cx),
            Some(Control::Several(chosen)) => {
                let known = options::blocks().flat_map(Block::options);
                let entries =
                    known
                        .filter(|option| option.id == id)
                        .find_map(|option| match option.entry {
                            Entry::Several(entries) => Some(entries()),
                            _ => None,
                        });
                let entries = entries.into_iter().flatten().map(|(value, _)| value);
                *chosen = entries
                    .filter(|entry| value.split(',').any(|listed| listed == *entry))
                    .collect();
            }
            Some(Control::PerSpeaker(states)) => {
                let given: HashMap<_, _> =
                    value.split(',').filter_map(|p| p.split_once(':')).collect();
                for (speaker, state) in states {
                    let ms = given.get(speaker).copied().unwrap_or_default();
                    enter(state, ms.to_owned(), window, cx);
                }
            }
            Some(Control::Takes(_)) => {
                let mut lines = value.lines();
                let first = lines.next().unwrap_or_default();
                let mut takes = vec![self.take(first, HEADPHONES_BLANK, window, cx)];
                takes.extend(lines.map(|line| self.take(line, None, window, cx)));
                self.controls.insert(id, Control::Takes(takes));
            }
            Some(Control::Map(_) | Control::Nothing) | None => {}
        }
        self.changed(window, cx);
    }

    /// Something on the page is another than before.
    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refused = None;
        self.ask_again(window, cx);
        cx.notify();
    }

    /// Asks the service about whatever has changed since it was asked last.
    fn ask_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let values = Entered(&*self, cx);
        let folder = values.text("dir_path");
        let known_folder = !folder.is_empty();

        let eq = (known_folder && values.on("do_equalization"))
            .then(|| (folder.clone(), options::eq_choices(&values)));
        let of_file = |wanted: bool, source: &str, id: &str| {
            Some(values.text(id))
                .filter(|file| wanted && values.is(source, "file") && !file.is_empty())
        };
        let files = [
            (
                Purpose::Brir,
                of_file(true, "brir_source", "brir_measurement_file"),
            ),
            (
                Purpose::Room,
                of_file(
                    values.on("do_room_correction"),
                    "room_source",
                    "room_measurement_file",
                ),
            ),
            (
                Purpose::Headphones,
                of_file(
                    values.on("do_headphone_compensation"),
                    "headphone_source",
                    "headphone_measurement_file",
                ),
            ),
        ];
        let own_sweep = values
            .on("own_sweep")
            .then(|| values.text("brir_recording_sweep"));
        let recording = RecordingInspection {
            recording_file: values.text("brir_recording_file"),
            test_signal: match own_sweep {
                Some(_) => None,
                None => options::test_signal(&values).unwrap_or_default(),
            },
            recording_sweep: own_sweep,
            dir_path: known_folder.then(|| folder.clone()),
        };
        let recording = (values.is("brir_source", "recording")
            && !recording.recording_file.is_empty()
            && recording.recording_sweep.as_deref() != Some(""))
        .then_some(recording);
        let takes: Vec<_> = values
            .text("headphone_files")
            .lines()
            .map(str::to_owned)
            .collect();
        let reads_takes =
            values.on("do_headphone_compensation") && values.is("headphone_source", "folder");
        let check = TestSignalCheck {
            test_signal: values.text("test_signal_file"),
            speakers: values.is("brir_source", "folder"),
            headphone_file: (reads_takes && takes.len() < 2)
                .then(|| takes.first().cloned().unwrap_or_default()),
            headphone_files: (reads_takes && takes.len() > 1).then_some(takes),
        };
        let signal = (known_folder
            && options::signal_reads(&values) != SignalReads::Nothing
            && values.is("test_signal", "file")
            && !check.test_signal.is_empty())
        .then_some((folder, check));

        self.eq.follow(
            eq,
            window,
            cx,
            |page: &Self, (dir, eq), cx| page.desk.inspect_eq(dir, eq, cx),
            |page| &mut page.eq,
        );
        self.recording.follow(
            recording,
            window,
            cx,
            |page: &Self, request, cx| page.desk.inspect_brir_recording(request, cx),
            |page| &mut page.recording,
        );
        self.signal.follow(
            signal,
            window,
            cx,
            |page: &Self, (dir, check), cx| page.desk.check_test_signal(dir, check, cx),
            |page| &mut page.signal,
        );
        for (purpose, file) in files {
            self.measured_mut(purpose).check.follow(
                file,
                window,
                cx,
                move |page: &Self, path, cx| page.desk.inspect_measurement_file(path, purpose, cx),
                move |page| &mut page.measured_mut(purpose).check,
            );
        }
    }

    // ---- The request

    pub fn request(&self, cx: &App) -> Result<BrirRequest, Trouble> {
        let values = Entered(self, cx);
        let mut request = BrirRequest::default();
        options::write(&values, &mut request).map_err(|(option, wrong)| match wrong {
            Wrong::NoNumber => Trouble::NotANumber(option.label),
            Wrong::Said(key) => Trouble::said(key),
        })?;
        match self.blocked(cx) {
            Some(trouble) => Err(trouble),
            None => Ok(request),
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
        jobs::start(
            &self.jobs,
            JobKind::Brir,
            |desk, withdrawn, cx| desk.start_brir(request, withdrawn, cx),
            window,
            cx,
            |page, answer, _, _| page.refused = answer.err().map(Trouble::from),
        );
    }

    /// Looks up the sweep that the folder's recordings were made with.
    fn detect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.detected = None;
        let folder = Entered(self, cx).text("dir_path");
        let request = self.desk.detect_sweep(folder.clone(), cx);
        self.detecting
            .ask(request, window, cx, move |page, answer, window, cx| {
                let current = Entered(page, cx).text("dir_path") == folder;
                if let Ok(DetectedSweep {
                    detection: Some(found),
                    ..
                }) = &answer
                    && current
                {
                    let seconds = format!("{:.2}", found.duration());
                    page.put("test_signal_seconds", &seconds, window, cx);
                    page.put("test_signal_rate", &found.fs.to_string(), window, cx);
                }
                page.detected = Some((folder, answer.map_err(Trouble::from)));
            });
        cx.notify();
    }

    // ---- What stands on the page

    pub fn parts(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Parts {
        let cards = CARDS.iter().map(|card| {
            let blocks = card.blocks.iter().enumerate();
            let blocks: Vec<_> = blocks
                .map(|(at, block)| self.block(at, block, cx))
                .collect();
            Card {
                title: t(cx, card.title),
                aside: None,
                body: v_flex()
                    .id(card.id)
                    .w_full()
                    .children(blocks)
                    .into_any_element(),
            }
        });
        Parts {
            cards: cards.collect(),
            title: t(cx, "studio_processing_title"),
            subtitle: t(cx, "studio_processing_subtitle"),
            trouble: self.refused.as_ref().map(|trouble| trouble.problem(cx)),
            actions: self.actions(cx),
        }
    }

    fn actions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        // The strip of the job has the button that cancels it.
        let busy = self.jobs.read(cx).busy_with();
        vec![
            widgets::main_button("generate-brir", t(cx, "action_generate_brir"))
                .loading(busy == Some(JobKind::Brir))
                .disabled(busy.is_some())
                .on_click(cx.listener(|page, _, window, cx| page.start(window, cx)))
                .into_any_element(),
        ]
    }

    /// A switch, and below it the options it turns on.
    fn block(&self, at: usize, block: &'static Block, cx: &mut Context<Self>) -> AnyElement {
        let (hairline, border) = {
            let c = Colors::get(cx);
            (c.hairline, c.border)
        };
        let on = match &block.switch {
            Some(switch) => Entered(self, cx).on(switch.id),
            None => true,
        };
        let has_options = !block.rows.is_empty() || !block.folds.is_empty();
        let lines = (on && has_options).then(|| {
            let mut lines = self.options(block.rows, cx);
            lines.extend(block.folds.iter().filter_map(|fold| self.fold(fold, cx)));
            rows(lines, cx)
        });
        let Some(switch) = &block.switch else {
            return div().w_full().children(lines).into_any_element();
        };
        let title = label(cx, switch.label);
        let head = row(
            title.clone(),
            Some(t(cx, switch.help)),
            self.toggle(switch.id, title, on, false, cx),
            cx,
        );
        v_flex()
            .w_full()
            .py(px(10.0))
            .when(at > 0, |div| div.border_t_1().border_color(hairline))
            .child(head)
            .children(lines.map(|lines| {
                lines
                    .mt(theme::SPACE_2)
                    .pl(theme::SPACE_4)
                    .border_l_1()
                    .border_color(border)
            }))
            .into_any_element()
    }

    fn options(&self, options: &'static [Opt], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let offered: Vec<&'static Opt> = {
            let values = Entered(self, cx);
            let offered = options.iter().filter(|option| (option.offered)(&values));
            offered
                .filter(|option| !matches!(option.entry, Entry::Map(_)))
                .collect()
        };
        offered
            .into_iter()
            .map(|option| self.option(option, cx))
            .collect()
    }

    /// One line that says what is in it, and the options once it is open.
    fn fold(&self, fold: &'static Fold, cx: &mut Context<Self>) -> Option<AnyElement> {
        let offered: Vec<&'static Opt> = {
            let values = Entered(self, cx);
            let offered = fold.options().filter(|option| (option.offered)(&values));
            offered.collect()
        };
        if offered.is_empty() {
            return None;
        }
        let changed = {
            let values = Entered(self, cx);
            let changed = |option: &&&Opt| values.text(option.id) != self.starts[option.id];
            offered.iter().filter(changed).count()
        };
        let open = self.open.contains(fold.id);
        let ring = Colors::get(cx).accent_ink;
        let muted = Colors::get(cx).muted;
        let title = t(cx, fold.title);
        let about = t(cx, fold.about);
        let head = h_flex()
            .id(fold.id)
            .role(Role::Button)
            .aria_label(title.clone())
            .aria_description(about.clone())
            .aria_expanded(open)
            .tab_index(0)
            .test_support()
            .flex_1()
            .min_w_0()
            .items_start()
            .gap(theme::SPACE_2)
            .rounded(theme::RADIUS)
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |style| style.border_color(ring))
            .on_click(cx.listener(move |page, _, _, cx| {
                if !page.open.remove(fold.id) {
                    page.open.insert(fold.id);
                }
                cx.notify();
            }))
            .child(
                div().flex_none().pt(px(2.0)).child(
                    Icon::new(if open {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .small()
                    .text_color(muted),
                ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(widgets::label_text(title))
                    .child(widgets::muted(about, cx)),
            );
        let back = (changed > 0).then(|| {
            let count = tf(cx, "fold_changed", &[("count", &changed.to_string())]);
            let reset = open.then(|| {
                let id = ElementId::from((ElementId::from("reset"), fold.id));
                widgets::button(id, t(cx, "studio_adv_reset"))
                    .small()
                    .on_click(cx.listener(move |page, _, window, cx| {
                        for option in fold.options() {
                            let start = page.starts[option.id].clone();
                            page.put(option.id, &start, window, cx);
                        }
                    }))
            });
            h_flex()
                .flex_none()
                .gap(theme::SPACE_2)
                .child(widgets::muted(count, cx))
                .children(reset)
        });
        let body = open.then(|| {
            let mut later = false;
            let groups: Vec<_> = fold
                .groups
                .iter()
                .filter_map(|group| {
                    let lines = self.options(group.options, cx);
                    (!lines.is_empty()).then(|| {
                        let after = std::mem::replace(&mut later, true);
                        v_flex()
                            .w_full()
                            .when(after, |group| group.pt(theme::SPACE_4))
                            .children(
                                group
                                    .title
                                    .map(|title| widgets::subheading(t(cx, title), cx)),
                            )
                            .child(rows(lines, cx))
                    })
                })
                .collect();
            v_flex()
                .w_full()
                .pt(theme::SPACE_1)
                .pl(theme::SPACE_6)
                .children(groups)
        });
        Some(
            v_flex()
                .w_full()
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap(theme::SPACE_3)
                        .child(head)
                        .children(back),
                )
                .children(body)
                .into_any_element(),
        )
    }

    fn option(&self, option: &'static Opt, cx: &mut Context<Self>) -> AnyElement {
        let label = label(cx, option.label);
        let (locked, help) = {
            let values = Entered(self, cx);
            ((option.locked)(&values), (option.help)(&values))
        };
        let help = match locked {
            Some(reason) => vec![reason],
            None => help,
        };
        let help: Vec<_> = help.into_iter().map(|key| t(cx, key)).collect();
        let help = (!help.is_empty()).then(|| SharedString::from(help.join(" ")));
        let locked = locked.is_some();
        let below = self.below(option.id, cx);
        match (&self.controls[option.id], &option.entry) {
            (Control::Toggle(on), _) => {
                let switch = self.toggle(option.id, label.clone(), *on && !locked, locked, cx);
                row(label, help, switch, cx)
            }
            (Control::Text(state), Entry::File(what)) => {
                let field = widgets::path_field(option.id, label.clone(), state, *what, cx);
                widgets::found_row(label, help, field, below, cx)
            }
            (Control::Text(state), Entry::Number(unit)) => {
                let unit = unit.map(|unit| t(cx, unit));
                let field = field(option.id, label.clone(), state)
                    .disabled(locked)
                    .when_some(unit, |field, unit| field.suffix(widgets::muted(unit, cx)));
                row(label, help, div().w(NUMBER_WIDTH).child(field), cx)
            }
            (Control::Text(state), _) => {
                let field = field(option.id, label.clone(), state).disabled(locked);
                widgets::found_row(label, help, field, below, cx)
            }
            (Control::Choice(choice), _) if option.id == "test_signal" => {
                let control = self.signal_control(choice, label.clone(), cx);
                widgets::found_row(label, help, control, below, cx)
            }
            (Control::Choice(choice), _) if option.wide => {
                let select = choice.select(option.id, label.clone()).disabled(locked);
                widgets::found_row(label, help, select, below, cx)
            }
            (Control::Choice(choice), _) => {
                let select = choice.select(option.id, label.clone()).disabled(locked);
                let line = row(label, help, div().w(CHOICE_WIDTH).child(select), cx);
                widgets::with_findings(line, below)
            }
            (Control::Several(chosen), Entry::Several(entries)) => {
                let boxes = self.boxes(option.id, chosen, entries(), cx);
                wide_row(label, help, boxes, cx)
            }
            (Control::Takes(takes), _) => {
                let list = self.take_list(option, takes, cx);
                widgets::found_row(label, help, list, below, cx)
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
            _ => widgets::found_row(label, help, div(), below, cx),
        }
    }

    fn signal_control(
        &self,
        choice: &Choice,
        label: SharedString,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let no_folder = !Entered(self, cx).given("dir_path");
        let looking = self.detecting.is_waiting();
        h_flex()
            .w_full()
            .gap(theme::SPACE_2)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(choice.select("test_signal", label)),
            )
            .child(
                widgets::button("detect-sweep", t(cx, "button_detect_sweep"))
                    .loading(looking)
                    .disabled(looking || no_folder)
                    .on_click(cx.listener(|page, _, window, cx| page.detect(window, cx))),
            )
    }

    fn boxes(
        &self,
        id: &'static str,
        chosen: &[&'static str],
        entries: Vec<(&'static str, crate::form::Say)>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let chosen: Vec<&str> = chosen.to_vec();
        let boxes = entries.into_iter().map(|(value, say)| {
            let mut others = chosen.clone();
            others.retain(|known| *known != value);
            let turn = cx.listener(move |page, on: &bool, window, cx| {
                let mut chosen = others.clone();
                if *on {
                    chosen.push(value);
                }
                page.put(id, &chosen.join(","), window, cx);
            });
            Checkbox::new((ElementId::from(id), value))
                .label(say.text(cx))
                .checked(chosen.contains(&value))
                .on_change(turn)
        });
        let boxes: Vec<_> = boxes.collect();
        h_flex()
            .id(id)
            .w_full()
            .flex_wrap()
            .pt(px(6.0))
            .gap_x(theme::SPACE_5)
            .gap_y(theme::SPACE_2)
            .children(boxes)
    }

    fn take_list(
        &self,
        option: &'static Opt,
        takes: &[Take],
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = option.id;
        let alone = takes.len() == 1;
        let lines = takes.iter().enumerate().map(|(at, take)| {
            let number = take.number;
            let name = tf(cx, "aria_headphone_file_n", &[("n", &(at + 1).to_string())]);
            let remove = (!alone).then(|| {
                widgets::icon_button(
                    ("remove-take", number),
                    IconName::X,
                    t(cx, "aria_headphone_file_remove"),
                )
                .on_click(cx.listener(move |page, _, window, cx| {
                    if let Some(Control::Takes(takes)) = page.controls.get_mut(id) {
                        takes.retain(|take| take.number != number);
                        // Whichever line is the first now stands for the folder's.
                        let blank = blank_text(HEADPHONES_BLANK, cx);
                        takes[0]
                            .file
                            .update(cx, |state, cx| state.set_placeholder(blank, window, cx));
                    }
                    page.changed(window, cx);
                }))
            });
            v_flex()
                .w_full()
                .gap(theme::SPACE_1)
                .child(
                    h_flex()
                        .w_full()
                        .gap(theme::SPACE_1)
                        .child(div().flex_1().min_w_0().child(widgets::path_field(
                            (id, number),
                            name,
                            &take.file,
                            Pick::Wav,
                            cx,
                        )))
                        .children(remove),
                )
                .children(self.about_take(at, takes, cx))
        });
        let lines: Vec<_> = lines.collect();
        let add = widgets::button("add-take", t(cx, "button_add_recording")).on_click(cx.listener(
            move |page, _, window, cx| {
                let take = page.take("", None, window, cx);
                if let Some(Control::Takes(takes)) = page.controls.get_mut(id) {
                    takes.push(take);
                }
                page.changed(window, cx);
            },
        ));
        v_flex()
            .id(id)
            .w_full()
            .gap(theme::SPACE_2)
            .children(lines)
            .child(h_flex().child(add))
    }

    fn toggle(
        &self,
        id: &'static str,
        label: SharedString,
        on: bool,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let turn = cx.listener(move |page, on, window, cx| {
            page.controls.insert(id, Control::Toggle(*on));
            page.changed(window, cx);
        });
        widgets::switch(id, label, on, turn).disabled(locked)
    }
}

#[cfg(test)]
impl Processing {
    /// Whether the option stands on the page and can be used.
    pub fn offers(&self, id: &str, cx: &App) -> bool {
        let values = Entered(self, cx);
        options::blocks().any(|block| {
            block
                .switch
                .as_ref()
                .is_none_or(|switch| values.on(switch.id))
                && block
                    .options()
                    .any(|option| option.id == id && options::usable(option, &values))
        })
    }

    /// The request without the last checks, as far as the fields allow.
    pub fn as_entered(&self, cx: &App) -> BrirRequest {
        let mut request = BrirRequest::default();
        let _ = options::write(&Entered(self, cx), &mut request);
        request
    }

    pub fn assignment(&self, purpose: Purpose) -> Option<(MeasurementFile, Assigned)> {
        let (file, assigned) = self.assigned(purpose)?;
        Some((file.clone(), assigned))
    }

    pub fn eq_found(&self) -> Option<&EqInspection> {
        self.eq.found()
    }

    pub fn is_asking(&self) -> bool {
        let files = [&self.room, &self.speakers, &self.headphones];
        files.iter().any(|file| file.check.is_waiting())
            || self.recording.is_waiting()
            || self.signal.is_waiting()
            || self.eq.is_waiting()
    }
}
