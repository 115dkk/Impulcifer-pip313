//! Making the BRIR. What can be chosen stands in [`crate::options`]; the page
//! holds the values, asks the service about them as they change, and says below
//! a field what it found out.

mod assign;
mod findings;

use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Card, Parts};
use crate::desk::{
    Bootstrap, BrirRequest, Check, DECAY_SPEAKERS, Desk, DetectedSweep, EqChoices, EqInspection,
    JobKind, Latest, MeasurementFile, Purpose, RecordingInspection, Skin, SweepLocations,
    TestSignalCheck, TestSignalVerdict,
};
use crate::form::{Choice, enter, on_typing, text_input, typed};
use crate::jobs::{self, Jobs};
use crate::measured::Assigned;
use crate::options::{
    self, Blank, Block, CARDS, Entry, Fold, Group, Opt, Place, SignalReads, Values, Wrong,
};
use crate::problem::Trouble;
use crate::skins::{self, Step};
use crate::strings::{label, label_and_unit, t, tf};
use crate::theme::{self, Colors};
use crate::widgets::{
    self, CHOICE_WIDTH, Help, Label, Pick, Strip, TabItem, field, found_row, row, rows,
};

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
    /// The tab that is open, by the strip it is on.
    tabs: HashMap<&'static str, usize>,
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

/// The page as the option table reads it. An option of a group that is off
/// answers with the value it started with: this is the one place that keeps what
/// was typed there from everything that follows.
struct Entered<'a>(&'a Processing, &'a App);

impl Values for Entered<'_> {
    fn text(&self, id: &str) -> String {
        let Self(page, cx) = self;
        if options::held_back(self, id) {
            return page.starts[id].clone();
        }
        page.typed_in(id, cx)
    }

    fn on(&self, id: &str) -> bool {
        self.text(id) == "true"
    }
}

/// What stands in the controls, whether it counts or not: a group that is off
/// still shows it.
struct Typed<'a>(&'a Processing, &'a App);

impl Values for Typed<'_> {
    fn text(&self, id: &str) -> String {
        self.0.typed_in(id, self.1)
    }

    fn on(&self, id: &str) -> bool {
        self.text(id) == "true"
    }
}

/// How the options of a part of the page are drawn.
#[derive(Clone, Copy)]
struct Shown {
    /// They stand there, dimmed, and cannot be used.
    off: bool,
    /// How far they are moved in.
    inset: Pixels,
}

const FLUSH: Shown = Shown {
    off: false,
    inset: px(0.0),
};

impl Processing {
    /// What stands in the control of an option, whether it counts or not.
    pub fn typed_in(&self, id: &str, cx: &App) -> String {
        match self.controls.get(id) {
            Some(Control::Toggle(on)) => on.to_string(),
            Some(Control::Text(state)) => typed(state, cx),
            Some(Control::Choice(choice)) => choice.value(cx).to_string(),
            Some(Control::Several(chosen)) => chosen.join(","),
            Some(Control::Takes(takes)) => self.takes(takes, cx).join("\n"),
            Some(Control::PerSpeaker(states)) => states
                .iter()
                .map(|(speaker, state)| (speaker, typed(state, cx)))
                .filter(|(_, ms)| !ms.is_empty())
                .map(|(speaker, ms)| format!("{speaker}:{}", ms.replace(',', ".")))
                .collect::<Vec<_>>()
                .join(","),
            Some(Control::Map(purpose)) => self
                .assigned(*purpose)
                .map(|(file, assigned)| assigned.map(file))
                .unwrap_or_default(),
            Some(Control::Nothing) | None => String::new(),
        }
    }
}

/// What the switch of a group says, and what it does.
fn fold_label(fold: &Fold, cx: &App) -> Label {
    let about: Vec<_> = fold.about.into_iter().chain(["hint_group_off"]).collect();
    Label::new(fold.id, t(cx, fold.label)).help(Help::of(&about, cx))
}

/// Whether nothing but a caption inside the field names an option on the line of
/// `first`.
fn has_no_label(option: &Opt, first: &Opt) -> bool {
    option.caption.is_some() || option.label == first.label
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
            tabs: HashMap::new(),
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
            for fold in block.folds {
                page.controls.insert(fold.id, Control::Toggle(false));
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
            Entry::Choice(entries) | Entry::Segments(entries) => {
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
                let entries = entries.into_iter().flatten().map(|(value, ..)| value);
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
            // The dialog of the job says why it did not start.
            |_, _, _, _| {},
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

    pub fn parts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Parts {
        let cards = CARDS.iter().map(|card| {
            let blocks = card.blocks.iter();
            let blocks: Vec<_> = blocks.map(|block| self.block(block, window, cx)).collect();
            Card {
                title: t(cx, card.title),
                aside: None,
                body: v_flex()
                    .id(card.id)
                    .w_full()
                    .gap(theme::SPACE_2)
                    .children(blocks)
                    .into_any_element(),
            }
        });
        let cards = cards.collect();
        let start = widgets::main_button("generate-brir", t(cx, "action_generate_brir"));
        let start = widgets::action(start, cx)
            .disabled(!self.jobs.read(cx).is_free_for(JobKind::Brir))
            .on_click(cx.listener(|page, _, window, cx| page.start(window, cx)));
        Parts {
            cards,
            title: t(cx, "studio_processing_title"),
            subtitle: t(cx, "studio_processing_subtitle"),
            trouble: self.refused.as_ref().map(|trouble| trouble.problem(cx)),
            main: Some(start),
            others: Vec::from_iter(widgets::result_button(&self.jobs, JobKind::Brir, cx)),
        }
    }

    /// A step of the processing with its options, or options that always count.
    fn block(&self, block: &'static Block, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let on = match &block.switch {
            Some(switch) => Entered(self, cx).on(switch.id),
            None => true,
        };
        let opens = !block.rows.is_empty() || !block.folds.is_empty();
        let shown = match (&block.switch, Colors::get(cx).skin) {
            (Some(_), Skin::Stable) => Shown {
                inset: widgets::INSET,
                ..FLUSH
            },
            _ => FLUSH,
        };
        let options = (on && opens).then(|| {
            let mut lines = self.lines(block.rows, shown, cx);
            if block.folds.iter().any(|fold| fold.tab.is_some()) {
                lines.push(self.tabbed(block.folds, cx));
            } else {
                let folds = block
                    .folds
                    .iter()
                    .filter_map(|fold| self.fold(fold, shown, cx));
                lines.extend(folds);
            }
            rows(lines).into_any_element()
        });
        let Some(switch) = &block.switch else {
            return div().w_full().children(options).into_any_element();
        };
        let help = Help::of(&[switch.help], cx);
        let step = Step {
            label: Label::new(switch.id, label(cx, switch.label)).help(help),
            on,
            change: Rc::new(self.turn(switch.id, cx)),
            opens,
            options,
        };
        skins::step(step, window, cx)
    }

    /// Turns a box or a switch.
    fn turn(
        &self,
        id: &'static str,
        cx: &Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + use<> {
        let page = cx.weak_entity();
        move |on, window, cx| {
            let _ = page.update(cx, |page, cx| {
                page.controls.insert(id, Control::Toggle(*on));
                page.changed(window, cx);
            });
        }
    }

    /// Opens another tab of a strip.
    fn open_tab(
        &self,
        strip: &'static str,
        cx: &Context<Self>,
    ) -> impl Fn(&usize, &mut Window, &mut App) + use<> {
        let page = cx.weak_entity();
        move |at, _, cx| {
            let _ = page.update(cx, |page, cx| {
                page.tabs.insert(strip, *at);
                cx.notify();
            });
        }
    }

    /// Groups that stand behind tabs, each with the switch that makes it count.
    /// The options of one that is off can be seen and not used.
    fn tabbed(&self, folds: &'static [Fold], cx: &mut Context<Self>) -> AnyElement {
        let strip = "advanced-tabs";
        let chosen = self.tabs.get(strip).copied().unwrap_or(0);
        let is_on = |fold: &Fold, cx: &App| Entered(self, cx).on(fold.id);
        let items = folds.iter().map(|fold| TabItem {
            id: (ElementId::from("tab"), fold.id).into(),
            name: t(cx, fold.tab.unwrap_or_default()),
            icon: None,
            on: Some(is_on(fold, cx)),
        });
        let items = items.collect();
        let open = self.open_tab(strip, cx);
        let tabs = widgets::tabs(strip, items, chosen, Strip::Groups, open, cx);
        let fold = &folds[chosen];
        let on = is_on(fold, cx);
        let shown = Shown { off: !on, ..FLUSH };
        let reset = widgets::button(
            (ElementId::from("reset"), fold.id),
            t(cx, "studio_adv_reset"),
        )
        .small()
        .on_click(cx.listener(move |page, _, window, cx| {
            for option in fold.options() {
                let start = page.starts[option.id].clone();
                page.put(option.id, &start, window, cx);
            }
        }));
        let switch = fold_label(fold, cx);
        let turn = self.turn(fold.id, cx);
        let switch = match Colors::get(cx).skin {
            Skin::Stable => widgets::check(&switch, on, turn).font_weight(theme::LABEL),
            Skin::Studio => widgets::switch(&switch, on, turn, cx),
        };
        let head = h_flex()
            .w_full()
            .flex_wrap()
            .justify_between()
            .gap(theme::SPACE_2)
            .child(switch)
            .child(reset);
        let groups = self.groups(fold.groups, shown, cx);
        let body = v_flex()
            .id((ElementId::from("panel"), fold.id))
            .role(Role::TabPanel)
            .aria_label(t(cx, fold.tab.unwrap_or_default()))
            .w_full()
            .gap(theme::SPACE_3)
            .child(head)
            .child(groups);
        v_flex()
            .w_full()
            .gap(theme::SPACE_3)
            .child(h_flex().w_full().child(tabs))
            .child(skins::behind_tabs(body, cx))
            .into_any_element()
    }

    /// The details of a step, which are out of sight until the person wants to set
    /// them.
    fn fold(
        &self,
        fold: &'static Fold,
        shown: Shown,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (offered, on) = {
            let values = Entered(self, cx);
            ((fold.offered)(&values), values.on(fold.id))
        };
        if !offered {
            return None;
        }
        let switch = fold_label(fold, cx);
        let turn = self.turn(fold.id, cx);
        let switch = match Colors::get(cx).skin {
            Skin::Stable => widgets::check(&switch, on, turn),
            Skin::Studio => widgets::switch(&switch, on, turn, cx),
        };
        let below = match Colors::get(cx).skin {
            Skin::Stable => widgets::INSET,
            Skin::Studio => px(0.0),
        };
        let shown = Shown {
            inset: shown.inset + below,
            ..shown
        };
        let options = on.then(|| {
            let options = if fold.tabbed {
                self.tabbed_groups(fold, shown, cx)
            } else {
                self.groups(fold.groups, shown, cx).into_any_element()
            };
            div().w_full().pt(px(6.0)).pl(below).child(options)
        });
        let fold = v_flex().w_full().child(switch).children(options);
        Some(fold.into_any_element())
    }

    /// The groups of a fold, one tab for each.
    fn tabbed_groups(
        &self,
        fold: &'static Fold,
        shown: Shown,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chosen = self.tabs.get(fold.id).copied().unwrap_or(0);
        let items = fold.groups.iter().map(|group| {
            let title = group.title.unwrap_or_default();
            TabItem {
                id: (ElementId::from("tab"), title).into(),
                name: t(cx, title),
                icon: None,
                on: None,
            }
        });
        let items = items.collect();
        let open = self.open_tab(fold.id, cx);
        // The strip and the switch above it are not the same element.
        let tabs = widgets::tabs("detail-tabs", items, chosen, Strip::Groups, open, cx);
        let lines = self.lines(fold.groups[chosen].options, shown, cx);
        v_flex()
            .w_full()
            .gap(theme::SPACE_3)
            .child(h_flex().w_full().child(tabs))
            .child(rows(lines))
            .into_any_element()
    }

    fn groups(&self, groups: &'static [Group], shown: Shown, cx: &mut Context<Self>) -> Div {
        let groups = groups.iter().filter_map(|group| {
            let lines = self.lines(group.options, shown, cx);
            if lines.is_empty() {
                return None;
            }
            let title = group.title.map(|key| widgets::subheading(t(cx, key), cx));
            Some(rows(title.into_iter().chain(lines)))
        });
        let groups: Vec<_> = groups.collect();
        v_flex().w_full().gap(theme::SPACE_4).children(groups)
    }

    /// The options that are offered, line by line. An option may bring others onto
    /// its line, and tiles that follow each other make one grid.
    fn lines(
        &self,
        options: &'static [Opt],
        shown: Shown,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let offered: Vec<&'static Opt> = {
            let offered = |option: &&Opt| {
                if shown.off {
                    (option.offered)(&Typed(self, cx))
                } else {
                    (option.offered)(&Entered(self, cx))
                }
            };
            let offered = options.iter().filter(offered);
            offered
                .filter(|option| !matches!(option.entry, Entry::Map(_)))
                .collect()
        };
        let mut lines = Vec::new();
        let mut rest = offered.as_slice();
        while let [first, others @ ..] = rest {
            let tiles = matches!(first.place, Place::Tile(_));
            let joins = |option: &&Opt| match option.place {
                Place::Line => false,
                Place::Beside => !tiles,
                Place::Tile(_) => tiles,
            };
            let count = others.iter().take_while(|option| joins(option)).count();
            lines.push(if tiles {
                self.files(&rest[..=count], shown, cx)
            } else {
                self.line(first, &others[..count], shown, cx)
            });
            rest = &others[count..];
        }
        lines
    }

    /// What the option is called, what there is to know about it, and whether it
    /// can be used now.
    fn known(&self, option: &'static Opt, shown: Shown, cx: &App) -> (Label, Option<Help>) {
        let (reason, help) = if shown.off {
            (None, (option.help)(&Typed(self, cx)))
        } else {
            let values = Entered(self, cx);
            ((option.locked)(&values), (option.help)(&values))
        };
        let name = match option.entry {
            Entry::Number(_) | Entry::Text => label_and_unit(cx, option.label).0,
            _ => label(cx, option.label),
        };
        let off = reason.is_some() || shown.off;
        let why = reason.and_then(|reason| Help::of(&[reason], cx));
        let help: Vec<_> = reason.into_iter().chain(help).collect();
        let label = Label::new(option.id, name)
            .help(Help::of(&help, cx))
            .off(off)
            .inset(shown.inset);
        (label, why)
    }

    /// Why fields without a label of their own are locked, for the mark of their
    /// line: only the pointer can ask the fields themselves.
    fn locked_beside(
        &self,
        first: &Opt,
        others: &[&'static Opt],
        shown: Shown,
        cx: &App,
    ) -> Vec<SharedString> {
        if shown.off {
            return Vec::new();
        }
        let values = Entered(self, cx);
        let told = (first.locked)(&values);
        let mut reasons: Vec<(&str, String)> = Vec::new();
        for option in others.iter().filter(|option| has_no_label(option, first)) {
            let Some(reason) = (option.locked)(&values).filter(|reason| told != Some(reason))
            else {
                continue;
            };
            let name = label_and_unit(cx, option.caption.unwrap_or(option.label)).0;
            match reasons.iter_mut().find(|(known, _)| *known == reason) {
                Some((_, names)) => *names += &format!(", {name}"),
                None => reasons.push((reason, name.to_string())),
            }
        }
        let reasons = reasons.into_iter();
        reasons
            .map(|(reason, names)| format!("{names}: {}", t(cx, reason)).into())
            .collect()
    }

    fn line(
        &self,
        first: &'static Opt,
        others: &[&'static Opt],
        shown: Shown,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (name, why) = self.known(first, shown, cx);
        let name = name.first(self.locked_beside(first, others, shown, cx));
        let mut below = if shown.off {
            Vec::new()
        } else {
            self.below(first.id, cx)
        };
        let mut controls = Vec::new();
        for option in others {
            let (name, why) = self.known(option, shown, cx);
            let control = match &self.controls[option.id] {
                Control::Toggle(on) => {
                    let check = widgets::check(&name, *on, self.turn(option.id, cx));
                    widgets::locked(option.id, check, why)
                }
                _ => {
                    let control = self.control_of(option, &name, cx);
                    let control = widgets::locked(option.id, control, why);
                    if has_no_label(option, first) {
                        control
                    } else {
                        widgets::beside(&name, control, cx).into_any_element()
                    }
                }
            };
            controls.push(control);
        }
        if let Control::Toggle(on) = &self.controls[first.id] {
            let check = widgets::check(&name, *on, self.turn(first.id, cx));
            let check = widgets::locked(first.id, check, why);
            if controls.is_empty() {
                return v_flex()
                    .w_full()
                    .child(h_flex().w_full().child(check))
                    .children(below)
                    .into_any_element();
            }
            let controls = widgets::together(controls);
            return widgets::line(check, shown.inset, controls, cx).into_any_element();
        }
        let control = self.control_of(first, &name, cx);
        let control = widgets::locked(first.id, control, why);
        if controls.is_empty() && below.is_empty() {
            return row(&name, control, cx);
        }
        if controls.is_empty() {
            return found_row(&name, control, below, cx);
        }
        controls.insert(0, control);
        let controls = widgets::together(controls);
        below.insert(0, controls.into_any_element());
        row(&name, v_flex().w_full().gap(px(6.0)).children(below), cx)
    }

    /// The files that can be made in addition, a tile for each.
    fn files(&self, options: &[&'static Opt], shown: Shown, cx: &mut Context<Self>) -> AnyElement {
        let tiles = options.iter().map(|option| {
            let (name, why) = self.known(option, shown, cx);
            let file = match option.place {
                Place::Tile(file) => file,
                Place::Line | Place::Beside => "",
            };
            let on = matches!(self.controls[option.id], Control::Toggle(true));
            let live = why.is_none();
            let tile = widgets::tile(&name, file, on && live, self.turn(option.id, cx), cx);
            match why {
                Some(why) => tile
                    .id((ElementId::from(option.id), "why"))
                    .tooltip(widgets::tooltip(why))
                    .into_any_element(),
                None => tile.into_any_element(),
            }
        });
        let tiles: Vec<_> = tiles.collect();
        let name = Label::new("extra-files", label(cx, "studio_adv_label_extra_files"));
        let name = name.off(shown.off).inset(shown.inset);
        row(&name, widgets::tiles(tiles), cx)
    }

    /// The control of an option that is not a box to tick.
    fn control_of(&self, option: &'static Opt, name: &Label, cx: &mut Context<Self>) -> AnyElement {
        let (label, off) = (name.name(), name.is_off());
        match (&self.controls[option.id], &option.entry) {
            (Control::Text(state), Entry::File(what)) => {
                widgets::path_field(option.id, label, state, *what, off, cx).into_any_element()
            }
            (Control::Text(state), Entry::Number(unit)) => {
                let unit = match unit {
                    Some(unit) => Some(t(cx, unit)),
                    None => label_and_unit(cx, option.label).1,
                };
                let caption = option.caption.map(|key| label_and_unit(cx, key).0);
                widgets::number(option.id, label, state, caption, unit, off, cx).into_any_element()
            }
            (Control::Text(state), _) => {
                let unit = label_and_unit(cx, option.label).1;
                field(option.id, label, state, off, cx)
                    .when_some(unit, |field, unit| field.suffix(widgets::muted(unit, cx)))
                    .into_any_element()
            }
            (Control::Choice(choice), _) if option.id == "test_signal" => {
                self.signal_control(choice, label, cx).into_any_element()
            }
            (Control::Choice(choice), Entry::Segments(_)) => {
                choice.segments(option.id, label, off, cx)
            }
            (Control::Choice(choice), _) => {
                let select = choice.select(option.id, label, cx).disabled(off);
                let narrow = option.place == Place::Beside;
                div()
                    .w_full()
                    .when(!option.wide, |control| control.max_w(CHOICE_WIDTH))
                    .when(narrow, |control| control.w(px(140.0)))
                    .child(select)
                    .into_any_element()
            }
            (Control::Several(chosen), Entry::Several(entries)) => self
                .several(option.id, chosen, entries(), off, cx)
                .into_any_element(),
            (Control::Takes(takes), _) => self.take_list(option, takes, cx).into_any_element(),
            (Control::PerSpeaker(states), _) => {
                let unit = t(cx, "studio_adv_unit_ms");
                let fields = states.iter().map(|(speaker, state)| {
                    let field = field(*speaker, (*speaker).into(), state, off, cx)
                        .prefix(widgets::code(*speaker, cx).w(px(30.0)))
                        .suffix(widgets::muted(unit.clone(), cx));
                    div().w(px(124.0)).child(field)
                });
                h_flex()
                    .id(option.id)
                    .w_full()
                    .flex_wrap()
                    .gap(px(6.0))
                    .children(fields)
                    .into_any_element()
            }
            _ => div().into_any_element(),
        }
    }

    fn signal_control(&self, choice: &Choice, label: SharedString, cx: &mut Context<Self>) -> Div {
        let no_folder = !Entered(self, cx).given("dir_path");
        let looking = self.detecting.is_waiting();
        h_flex()
            .w_full()
            .flex_wrap()
            .gap(theme::SPACE_2)
            .child(
                div()
                    .flex_1()
                    .min_w(px(200.0))
                    .child(choice.select("test_signal", label, cx)),
            )
            .child(
                widgets::button("detect-sweep", t(cx, "button_detect_sweep"))
                    .loading(looking)
                    .disabled(looking || no_folder)
                    .on_click(cx.listener(|page, _, window, cx| page.detect(window, cx))),
            )
    }

    /// Any of several files, a tile for each.
    fn several(
        &self,
        id: &'static str,
        chosen: &[&'static str],
        entries: Vec<(&'static str, crate::form::Say, &'static str)>,
        off: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let chosen: Vec<&str> = chosen.to_vec();
        let tiles = entries.into_iter().map(|(value, say, file)| {
            let mut others = chosen.clone();
            others.retain(|known| *known != value);
            let turn = cx.listener(move |page, on: &bool, window, cx| {
                let mut chosen = others.clone();
                if *on {
                    chosen.push(value);
                }
                page.put(id, &chosen.join(","), window, cx);
            });
            let name = Label::new((ElementId::from(id), value), say.text(cx)).off(off);
            widgets::tile(&name, file, chosen.contains(&value), turn, cx).into_any_element()
        });
        let tiles: Vec<_> = tiles.collect();
        widgets::tiles(tiles)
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
                            false,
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
