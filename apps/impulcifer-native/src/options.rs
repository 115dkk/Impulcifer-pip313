//! The options of a processing job as one table. A row says what an option is
//! called, how it is entered, when it is offered and where it goes in the
//! request; the page draws whatever stands here. A new option is a new row.
//!
//! The first row of a topic asks for a method or a source, and only the rows of
//! the answer are offered. An option that is not offered is not sent, so what
//! can be reached on the page is what the job does. The options that few people
//! need stand in a [`Fold`], which the person switches on. While it is off, every
//! one of them has the value it started with ([`held_back`]), whatever was typed.

use std::path::PathBuf;

use crate::desk::{
    BrirRequest, DecaySpec, EqChoice, EqChoices, IMMERSIVE_LAYOUTS, ProcessingConfig, Purpose,
};
use crate::form::{Say, number, whole};
use crate::measured::entries;
use crate::widgets::Pick;

/// The values entered so far, by the id of their option.
pub trait Values {
    fn text(&self, id: &str) -> String;
    fn on(&self, id: &str) -> bool;

    fn is(&self, id: &str, value: &str) -> bool {
        self.text(id) == value
    }
    fn given(&self, id: &str) -> bool {
        !self.text(id).is_empty()
    }
}

/// Whether the option stands in a [`Fold`] that is off now. Some stand in more
/// than one: the fold that is offered decides.
pub fn held_back(values: &dyn Values, id: &str) -> bool {
    let folds = blocks().flat_map(|block| block.folds);
    let mut holding = folds
        .filter(|fold| fold.options().any(|option| option.id == id))
        .peekable();
    holding.peek().is_some() && !holding.any(|fold| (fold.offered)(values) && values.on(fold.id))
}

pub enum Entry {
    Toggle,
    /// A number and the key of its unit, unless the label ends with it.
    Number(Option<&'static str>),
    Text,
    Choice(fn() -> Vec<(&'static str, Say)>),
    /// One of a few short answers, all of them in sight.
    Segments(fn() -> Vec<(&'static str, Say)>),
    /// Any of several, as `9.1,22.2`, each with the file it makes.
    Several(fn() -> Vec<(&'static str, Say, &'static str)>),
    File(Pick),
    /// Files of one kind, a line for each.
    Takes,
    /// One number for each speaker, as `FL:300,FR:250`.
    PerSpeaker,
    /// Which response of the file above belongs to which ear. It is entered in a
    /// dialog from that file's row, so it has no row of its own.
    Map(Purpose),
    /// Nothing to enter: what the page has found out.
    Finding,
}

/// Where an option stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// On a line of its own.
    Line,
    /// On the line of the option before it.
    Beside,
    /// Among small tiles, each with the file it makes.
    Tile(&'static str),
}

/// What stands in an empty field.
#[derive(Clone, Copy)]
pub enum Blank {
    /// A key of the catalogue.
    Key(&'static str),
    Text(&'static str),
}

/// Why a text is no value for its option.
pub enum Wrong {
    /// It should be a number.
    NoNumber,
    /// The key of the sentence that says it.
    Said(&'static str),
}

/// The value as text (`true` or `false` for a toggle), and the others.
type Write = fn(&str, &dyn Values, &mut BrirRequest) -> Result<(), Wrong>;

pub struct Opt {
    /// The field of `ProcessingConfig` where there is one: an error of the
    /// service names its field.
    pub id: &'static str,
    pub label: &'static str,
    /// A short name that stands in the field: of one that shares its line.
    pub caption: Option<&'static str>,
    /// Keys of what there is to know, a paragraph each.
    pub help: fn(&dyn Values) -> Vec<&'static str>,
    pub place: Place,
    pub entry: Entry,
    /// What an empty field means.
    pub blank: Option<Blank>,
    pub start: fn(&ProcessingConfig) -> String,
    pub offered: fn(&dyn Values) -> bool,
    /// Why the option cannot be used right now. It stays visible.
    pub locked: fn(&dyn Values) -> Option<&'static str>,
    pub write: Write,
    /// Whether `write` is asked about an empty field too. Else the service's
    /// own default stands.
    pub needed: bool,
    /// Whether the control takes the rest of its line: a source, whose file
    /// stands below it.
    pub wide: bool,
}

/// Options below a heading.
pub struct Group {
    pub title: Option<&'static str>,
    pub options: &'static [Opt],
}

/// Options that count only once the person has switched them on.
pub struct Fold {
    /// Also the id of the switch.
    pub id: &'static str,
    /// Its name on a strip of tabs. Without one it stands below the rows.
    pub tab: Option<&'static str>,
    /// What its switch says.
    pub label: &'static str,
    /// What is in it, where neither the switch nor a tab names that.
    pub about: Option<&'static str>,
    pub offered: fn(&dyn Values) -> bool,
    pub groups: &'static [Group],
    /// Whether each group has a tab of its own.
    pub tabbed: bool,
}

impl Fold {
    pub fn options(&self) -> impl Iterator<Item = &'static Opt> + use<> {
        self.groups.iter().flat_map(|group| group.options)
    }
}

/// A step of the processing that can be left out, with all its options.
pub struct Switch {
    pub id: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub start: fn(&ProcessingConfig) -> bool,
    pub write: fn(bool, &mut BrirRequest),
}

pub struct Block {
    pub switch: Option<Switch>,
    pub rows: &'static [Opt],
    pub folds: &'static [Fold],
}

impl Block {
    pub fn options(&self) -> impl Iterator<Item = &'static Opt> + use<> {
        let folds = self.folds.iter().flat_map(Fold::options);
        self.rows.iter().chain(folds)
    }
}

pub struct Card {
    pub id: &'static str,
    pub title: &'static str,
    pub blocks: &'static [Block],
}

const PLAIN: Opt = Opt {
    id: "",
    label: "",
    caption: None,
    help: |_| Vec::new(),
    place: Place::Line,
    entry: Entry::Toggle,
    blank: None,
    start: |_| "false".into(),
    offered: |_| true,
    locked: |_| None,
    write: |_, _, _| Ok(()),
    needed: false,
    wide: false,
};

const AUTO: Option<Blank> = Some(Blank::Key("placeholder_room_tuning2_auto"));
/// Nothing is done.
const NOTHING: Option<Blank> = Some(Blank::Text("–"));

fn num(text: &str) -> Result<f64, Wrong> {
    number(text).ok_or(Wrong::NoNumber)
}

fn set<T>(field: &mut T, value: T) -> Result<(), Wrong> {
    *field = value;
    Ok(())
}

fn sets(text: &str, field: &mut bool) -> Result<(), Wrong> {
    set(field, text == "true")
}

fn text(text: &str, field: &mut Option<String>) -> Result<(), Wrong> {
    set(field, Some(text.to_owned()))
}

/// A file or folder that the choice above asks for.
fn asked(path: &str, field: &mut Option<String>, missing: &'static str) -> Result<(), Wrong> {
    if path.is_empty() {
        return Err(Wrong::Said(missing));
    }
    text(path, field)
}

fn keys(entries: &[(&'static str, &'static str)]) -> Vec<(&'static str, Say)> {
    entries
        .iter()
        .map(|&(value, key)| (value, Say::Key(key)))
        .collect()
}

fn fixed(text: &'static str) -> Say {
    Say::Text(gpui_kit::SharedString::new_static(text))
}

/// Bass boost and tilt shape the target of an equalization, so without one they
/// would do nothing.
fn needs_equalization(values: &dyn Values) -> Option<&'static str> {
    let equalizing = [
        "do_room_correction",
        "do_headphone_compensation",
        "do_equalization",
    ]
    .iter()
    .any(|id| values.on(id));
    (!equalizing).then_some("studio_adv_locked_no_eq")
}

/// Where the boost begins and how wide it is means nothing without one.
fn needs_boost(values: &dyn Values) -> Option<&'static str> {
    let boosts = number(&values.text("bass_boost_gain")).is_some_and(|gain| gain != 0.0);
    needs_equalization(values).or((!boosts).then_some("locked_bass_boost"))
}

fn decays(text: &str) -> Result<DecaySpec, Wrong> {
    let mut channels = std::collections::BTreeMap::new();
    for pair in text.split(',') {
        let (speaker, ms) = pair.split_once(':').ok_or(Wrong::NoNumber)?;
        channels.insert(speaker.to_owned(), num(ms)? / 1000.0);
    }
    Ok(DecaySpec::PerChannel(channels))
}

const DETAILS: Fold = Fold {
    id: "",
    tab: None,
    label: "switch_own_details",
    about: None,
    offered: |_| true,
    groups: &[],
    tabbed: false,
};

pub const CARDS: &[Card] = &[
    Card {
        id: "input",
        title: "studio_card_input_files",
        blocks: &[Block {
            switch: None,
            rows: INPUT,
            folds: &[],
        }],
    },
    Card {
        id: "options",
        title: "studio_card_processing_options",
        blocks: &[
            Block {
                switch: Some(Switch {
                    id: "do_room_correction",
                    label: "section_room_correction",
                    help: "studio_disclosure_room_correction_desc",
                    start: |config| config.do_room_correction,
                    write: |on, request| request.config.do_room_correction = on,
                }),
                rows: ROOM,
                folds: &[
                    Fold {
                        id: "more_room_eq",
                        about: Some("fold_room_eq_about"),
                        offered: room_eq,
                        groups: &[Group {
                            title: None,
                            options: ROOM_EQ_MORE,
                        }],
                        ..DETAILS
                    },
                    Fold {
                        id: "more_tuning",
                        about: Some("fold_tuning_about"),
                        offered: tuning,
                        groups: &[Group {
                            title: None,
                            options: TUNING_MORE,
                        }],
                        ..DETAILS
                    },
                    Fold {
                        id: "more_tuning2",
                        about: Some("fold_tuning2_about"),
                        offered: tuning2,
                        groups: &[
                            Group {
                                title: Some("section_room_tuning2_band"),
                                options: TUNING2_BAND,
                            },
                            Group {
                                title: Some("section_room_tuning2_protect"),
                                options: TUNING2_PROTECT,
                            },
                            Group {
                                title: Some("section_room_tuning2_timing"),
                                options: TUNING2_TIMING,
                            },
                            Group {
                                title: Some("section_room_tuning2_speakers"),
                                options: TUNING2_SPEAKERS,
                            },
                        ],
                        tabbed: true,
                        ..DETAILS
                    },
                ],
            },
            Block {
                switch: Some(Switch {
                    id: "do_headphone_compensation",
                    label: "section_headphone_compensation",
                    help: "studio_disclosure_headphone_comp_desc",
                    start: |config| config.do_headphone_compensation,
                    write: |on, request| request.config.do_headphone_compensation = on,
                }),
                rows: HEADPHONES,
                folds: &[],
            },
            Block {
                switch: Some(Switch {
                    id: "do_equalization",
                    label: "checkbox_custom_eq",
                    help: "studio_disclosure_custom_eq_desc",
                    start: |config| config.do_equalization,
                    write: |on, request| request.config.do_equalization = on,
                }),
                rows: EQ,
                folds: &[],
            },
            Block {
                switch: Some(Switch {
                    id: "plot",
                    label: "action_plot_results",
                    help: "studio_toggle_plot_desc",
                    start: |config| config.plot,
                    write: |on, request| request.config.plot = on,
                }),
                rows: &[],
                folds: &[],
            },
        ],
    },
    Card {
        id: "advanced",
        title: "section_advanced_options",
        blocks: &[Block {
            switch: None,
            rows: &[],
            folds: &[
                Fold {
                    id: "tone",
                    tab: Some("studio_adv_tab_tone"),
                    label: "studio_adv_apply_tone",
                    groups: &[
                        Group {
                            title: Some("studio_adv_group_tone"),
                            options: TONE,
                        },
                        Group {
                            title: Some("studio_adv_group_level"),
                            options: LEVEL,
                        },
                    ],
                    ..DETAILS
                },
                Fold {
                    id: "time",
                    tab: Some("studio_adv_tab_time"),
                    label: "studio_adv_apply_time",
                    groups: &[Group {
                        title: None,
                        options: TIME,
                    }],
                    ..DETAILS
                },
                Fold {
                    id: "output",
                    tab: Some("studio_adv_tab_output"),
                    label: "studio_adv_apply_output",
                    groups: &[Group {
                        title: None,
                        options: OUTPUT,
                    }],
                    ..DETAILS
                },
                Fold {
                    id: "correction",
                    tab: Some("studio_adv_tab_correction"),
                    label: "studio_adv_apply_correction",
                    groups: &[
                        Group {
                            title: Some("studio_adv_group_correction"),
                            options: CORRECTION,
                        },
                        Group {
                            title: Some("studio_adv_group_graphs"),
                            options: GRAPHS,
                        },
                    ],
                    ..DETAILS
                },
            ],
        }],
    },
    Card {
        id: "virtual_bass",
        title: "studio_card_virtual_bass",
        blocks: &[Block {
            switch: Some(Switch {
                id: "vbass",
                label: "vbass_enable",
                help: "studio_disclosure_virtual_bass_desc",
                start: |config| config.vbass,
                write: |on, request| request.config.vbass = on,
            }),
            rows: VIRTUAL_BASS,
            folds: &[Fold {
                id: "more_vbass",
                about: Some("fold_vbass_about"),
                groups: &[Group {
                    title: None,
                    options: VIRTUAL_BASS_MORE,
                }],
                ..DETAILS
            }],
        }],
    },
];

// ---- What is processed

/// Which recordings the job reads with the test signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalReads {
    All,
    /// The speakers stand in one file with a sweep of its own, so only the
    /// headphone and room recordings of the folder are left.
    Folder,
    Nothing,
}

pub fn signal_reads(values: &dyn Values) -> SignalReads {
    if !(values.is("brir_source", "recording") && values.on("own_sweep")) {
        return SignalReads::All;
    }
    let headphones =
        values.on("do_headphone_compensation") && values.is("headphone_source", "folder");
    let room = values.on("do_room_correction") && values.is("room_source", "folder");
    if headphones || room {
        SignalReads::Folder
    } else {
        SignalReads::Nothing
    }
}

/// The test signal as the service names it. `None` leaves the choice to the
/// service, which looks at the recordings.
pub fn test_signal(values: &dyn Values) -> Result<Option<String>, Wrong> {
    match values.text("test_signal").as_str() {
        "auto" => Ok(None),
        "manual" => {
            let wrong = || Wrong::Said("error_test_signal_manual_invalid");
            let seconds = number(&values.text("test_signal_seconds")).ok_or_else(wrong)?;
            let rate = whole(&values.text("test_signal_rate")).ok_or_else(wrong)?;
            Ok(Some(format!("generate:{seconds}s@{rate}")))
        }
        "file" => Some(values.text("test_signal_file"))
            .filter(|file| !file.is_empty())
            .map(Some)
            .ok_or(Wrong::Said("error_test_signal_file_required")),
        bundled => Ok(Some(bundled.to_owned())),
    }
}

fn one_recording(values: &dyn Values) -> bool {
    values.is("brir_source", "recording")
}

const INPUT: &[Opt] = &[
    Opt {
        id: "dir_path",
        label: "label_your_recordings",
        entry: Entry::File(Pick::Folder),
        start: |_| String::new(),
        write: |path, _, request| {
            asked(
                path,
                &mut request.config.dir_path,
                "error_processing_folder_required",
            )
        },
        needed: true,
        ..PLAIN
    },
    Opt {
        id: "brir_source",
        label: "label_brir_measurements",
        entry: Entry::Choice(|| {
            keys(&[
                ("folder", "option_brir_measurements_folder"),
                ("recording", "option_brir_measurements_recording"),
                ("file", "option_room_measurements_file"),
            ])
        }),
        start: |_| "folder".into(),
        wide: true,
        ..PLAIN
    },
    Opt {
        id: "brir_recording_file",
        label: "label_brir_recording_file",
        entry: Entry::File(Pick::Audio),
        start: |_| String::new(),
        offered: one_recording,
        write: |path, _, request| {
            asked(
                path,
                &mut request.config.brir_recording_file,
                "brir_recording_choose",
            )
        },
        needed: true,
        ..PLAIN
    },
    Opt {
        id: "brir_recording_speakers",
        label: "label_brir_recording_speakers",
        help: |_| vec!["tooltip_brir_recording_speakers"],
        entry: Entry::Text,
        blank: Some(Blank::Text("FL,FC,FR,SR,BR,BL,SL,LFE,X")),
        start: |_| String::new(),
        offered: one_recording,
        write: |list, _, request| {
            asked(
                &entries(list).join(","),
                &mut request.config.brir_recording_speakers,
                "brir_recording_choose",
            )
        },
        needed: true,
        ..PLAIN
    },
    Opt {
        id: "own_sweep",
        label: "option_brir_recording_sweep_file",
        help: |_| vec!["studio_disclosure_recording_sweep_desc"],
        offered: one_recording,
        ..PLAIN
    },
    Opt {
        id: "brir_recording_sweep",
        label: "label_brir_recording_sweep_file",
        help: |_| vec!["tooltip_brir_recording_sweep"],
        entry: Entry::File(Pick::Audio),
        start: |_| String::new(),
        offered: |values| one_recording(values) && values.on("own_sweep"),
        write: |path, _, request| {
            asked(
                path,
                &mut request.config.brir_recording_sweep,
                "brir_recording_choose_sweep",
            )
        },
        needed: true,
        ..PLAIN
    },
    Opt {
        id: "brir_measurement_file",
        label: "label_room_measurement_file",
        entry: Entry::File(Pick::Measurement),
        start: |_| String::new(),
        offered: |values| values.is("brir_source", "file"),
        write: |path, _, request| {
            asked(
                path,
                &mut request.config.brir_measurement_file,
                "room_file_choose",
            )
        },
        needed: true,
        ..PLAIN
    },
    Opt {
        id: "brir_measurement_map",
        entry: Entry::Map(Purpose::Brir),
        offered: |values| values.is("brir_source", "file"),
        write: |map, _, request| text(map, &mut request.config.brir_measurement_map),
        ..PLAIN
    },
    Opt {
        id: "test_signal",
        label: "label_test_signal_source",
        help: |values| match signal_reads(values) {
            SignalReads::Folder => vec!["hint_test_signal_other_recordings"],
            _ => Vec::new(),
        },
        entry: Entry::Choice(|| {
            keys(&[
                ("auto", "option_test_signal_auto"),
                ("default", "option_test_signal_default"),
                ("manual", "option_test_signal_manual"),
                ("file", "option_test_signal_file"),
            ])
        }),
        start: |_| "auto".into(),
        offered: |values| signal_reads(values) != SignalReads::Nothing,
        write: |_, values, request| set(&mut request.config.test_signal, test_signal(values)?),
        ..PLAIN
    },
    Opt {
        id: "test_signal_seconds",
        label: "label_sweep_duration",
        entry: Entry::Number(None),
        start: |_| "6.15".into(),
        offered: |values| {
            signal_reads(values) != SignalReads::Nothing && values.is("test_signal", "manual")
        },
        ..PLAIN
    },
    Opt {
        id: "test_signal_rate",
        label: "label_sweep_fs",
        place: Place::Beside,
        entry: Entry::Number(None),
        start: |_| "48000".into(),
        offered: |values| {
            signal_reads(values) != SignalReads::Nothing && values.is("test_signal", "manual")
        },
        ..PLAIN
    },
    Opt {
        id: "test_signal_file",
        label: "label_test_signal",
        entry: Entry::File(Pick::Audio),
        start: |_| String::new(),
        offered: |values| {
            signal_reads(values) != SignalReads::Nothing && values.is("test_signal", "file")
        },
        ..PLAIN
    },
];

// ---- Room correction

fn room_eq(values: &dyn Values) -> bool {
    values.is("room_mode", "eq")
}
fn tuning(values: &dyn Values) -> bool {
    values.is("room_mode", "tuning")
}
fn tuning2(values: &dyn Values) -> bool {
    values.is("room_mode", "tuning2")
}
fn mimo(values: &dyn Values) -> bool {
    tuning2(values) && values.on("room_tuning2_mimo")
}
fn legacy_range(values: &dyn Values) -> bool {
    room_eq(values) && values.is("room_range", "legacy")
}
fn newer_range(values: &dyn Values) -> bool {
    room_eq(values) && !values.is("room_range", "legacy")
}
/// PEQ alone has no filter that could move anything in time.
fn needs_fir(values: &dyn Values) -> Option<&'static str> {
    values
        .is("room_tuning2_mode", "zero")
        .then_some("hint_room_tuning2_fir_only")
}
/// Whether a rule for the automatic upper limit is chosen that has nothing to
/// work with.
pub fn limit_lacks_facts(values: &dyn Values) -> bool {
    let chosen = values.is("room_tuning2_high_basis", "lenient")
        || !values.is("room_tuning2_high_transition", "1");
    let known = values.given("room_volume") || values.given("schroeder_freq");
    chosen && !known && !values.given("room_tuning2_high")
}
fn needs_automatic_limit(values: &dyn Values) -> Option<&'static str> {
    values
        .given("room_tuning2_high")
        .then_some("locked_upper_limit")
}

const ROOM: &[Opt] = &[
    Opt {
        id: "room_mode",
        label: "label_room_mode",
        help: |values| {
            vec![match values.text("room_mode").as_str() {
                "tuning" => "about_room_tuning",
                "tuning2" => "about_room_tuning2",
                _ => "tooltip_room_mode_eq",
            }]
        },
        entry: Entry::Segments(|| {
            keys(&[
                ("eq", "option_room_mode_eq"),
                ("tuning", "option_room_mode_tuning"),
                ("tuning2", "option_room_mode_tuning2"),
            ])
        }),
        start: |config| config.room_mode.clone(),
        write: |mode, _, request| set(&mut request.config.room_mode, mode.to_owned()),
        ..PLAIN
    },
    Opt {
        id: "room_range",
        label: "label_room_range",
        help: |values| {
            vec![match values.text("room_range").as_str() {
                "modes" => "tooltip_room_range_modes",
                "extreme" => "tooltip_room_range_extreme",
                "legacy" => "tooltip_room_range_legacy",
                _ => "tooltip_room_range_schroeder",
            }]
        },
        entry: Entry::Choice(|| {
            keys(&[
                ("modes", "option_room_range_modes"),
                ("schroeder", "option_room_range_schroeder"),
                ("extreme", "option_room_range_extreme"),
                ("legacy", "option_room_range_legacy"),
            ])
        }),
        start: |config| config.room_range.clone(),
        offered: room_eq,
        write: |range, _, request| set(&mut request.config.room_range, range.to_owned()),
        ..PLAIN
    },
    Opt {
        id: "specific_limit",
        label: "label_specific_limit",
        entry: Entry::Number(None),
        start: |config| config.specific_limit.to_string(),
        offered: legacy_range,
        write: |hz, _, request| set(&mut request.config.specific_limit, num(hz)?),
        ..PLAIN
    },
    Opt {
        id: "generic_limit",
        label: "label_generic_limit",
        place: Place::Beside,
        entry: Entry::Number(None),
        start: |config| config.generic_limit.to_string(),
        offered: legacy_range,
        write: |hz, _, request| set(&mut request.config.generic_limit, num(hz)?),
        ..PLAIN
    },
    Opt {
        id: "room_tuning_phase_limit",
        label: "label_room_tuning_phase_limit",
        help: |_| vec!["tooltip_room_tuning_phase_limit"],
        entry: Entry::Choice(|| {
            let mut stops = keys(&[
                ("off", "option_room_tuning_phase_off"),
                ("schroeder", "option_room_tuning_phase_schroeder"),
            ]);
            stops.extend([
                ("500", fixed("500 Hz")),
                ("1000", fixed("1 kHz")),
                ("2000", fixed("2 kHz")),
                ("5000", fixed("5 kHz")),
                ("10000", fixed("10 kHz")),
            ]);
            stops.extend(keys(&[("full", "option_room_tuning_phase_full")]));
            stops
        }),
        start: |config| config.room_tuning_phase_limit.clone(),
        offered: tuning,
        write: |limit, _, request| {
            set(
                &mut request.config.room_tuning_phase_limit,
                limit.to_owned(),
            )
        },
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_mode",
        label: "label_room_tuning2_mode",
        help: |values| {
            vec![match values.text("room_tuning2_mode").as_str() {
                "zero" => "tooltip_room_tuning2_mode_zero",
                "linear" => "tooltip_room_tuning2_mode_linear",
                "long" => "tooltip_room_tuning2_mode_long",
                "custom" => "tooltip_room_tuning2_mode_custom",
                _ => "tooltip_room_tuning2_mode_mixed",
            }]
        },
        entry: Entry::Choice(|| {
            keys(&[
                ("zero", "option_room_tuning2_mode_zero"),
                ("mixed", "option_room_tuning2_mode_mixed"),
                ("linear", "option_room_tuning2_mode_linear"),
                ("long", "option_room_tuning2_mode_long"),
                ("custom", "option_room_tuning2_mode_custom"),
            ])
        }),
        start: |config| config.room_tuning2_mode.clone(),
        offered: tuning2,
        write: |mode, values, request| {
            let mode = match mode {
                "custom" => num(&values.text("room_tuning2_latency"))?.to_string(),
                named => named.to_owned(),
            };
            set(&mut request.config.room_tuning2_mode, mode)
        },
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_latency",
        label: "label_room_tuning2_latency",
        entry: Entry::Number(None),
        start: |_| "200".into(),
        offered: |values| tuning2(values) && values.is("room_tuning2_mode", "custom"),
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_mimo",
        label: "checkbox_room_tuning2_mimo",
        help: |_| vec!["tooltip_room_tuning2_mimo"],
        start: |config| config.room_tuning2_mimo.to_string(),
        offered: tuning2,
        write: |on, _, request| sets(on, &mut request.config.room_tuning2_mimo),
        ..PLAIN
    },
    Opt {
        id: "room_source",
        label: "label_room_measurements",
        entry: Entry::Choice(|| {
            keys(&[
                ("folder", "option_room_measurements_folder"),
                ("file", "option_room_measurements_file"),
            ])
        }),
        start: |_| "folder".into(),
        wide: true,
        ..PLAIN
    },
    Opt {
        id: "room_measurement_file",
        label: "label_room_measurement_file",
        entry: Entry::File(Pick::Measurement),
        start: |_| String::new(),
        offered: |values| values.is("room_source", "file"),
        write: |path, _, request| {
            asked(
                path,
                &mut request.config.room_measurement_file,
                "room_file_choose",
            )
        },
        needed: true,
        ..PLAIN
    },
    Opt {
        id: "room_measurement_map",
        entry: Entry::Map(Purpose::Room),
        offered: |values| values.is("room_source", "file"),
        write: |map, _, request| text(map, &mut request.config.room_measurement_map),
        ..PLAIN
    },
    Opt {
        id: "room_mic_calibration",
        label: "label_mic_calibration",
        help: |_| vec!["hint_room_mic_calibration"],
        entry: Entry::File(Pick::Curve),
        blank: Some(Blank::Text("room-mic-calibration.csv / .txt")),
        start: |_| String::new(),
        write: |path, _, request| text(path, &mut request.config.room_mic_calibration),
        ..PLAIN
    },
    Opt {
        id: "room_target",
        label: "label_target_curve",
        help: |_| vec!["hint_room_target"],
        entry: Entry::File(Pick::Curve),
        blank: Some(Blank::Text("room-target.csv / .txt")),
        start: |_| String::new(),
        write: |path, _, request| text(path, &mut request.config.room_target),
        ..PLAIN
    },
];

/// Two facts about the room that every method can use, in its own way.
const VOLUME: Opt = Opt {
    id: "room_volume",
    label: "label_room_volume",
    help: |_| vec!["hint_room_volume"],
    entry: Entry::Number(None),
    blank: Some(Blank::Text("50")),
    start: |_| String::new(),
    write: |volume, _, request| set(&mut request.config.room_volume, Some(num(volume)?)),
    ..PLAIN
};
const SCHROEDER: Opt = Opt {
    id: "schroeder_freq",
    label: "label_schroeder_freq",
    place: Place::Beside,
    help: |_| vec!["hint_schroeder_freq"],
    entry: Entry::Number(None),
    blank: AUTO,
    start: |_| String::new(),
    write: |hz, _, request| set(&mut request.config.schroeder_freq, Some(num(hz)?)),
    ..PLAIN
};

const ROOM_EQ_MORE: &[Opt] = &[
    Opt {
        offered: newer_range,
        ..VOLUME
    },
    Opt {
        offered: newer_range,
        ..SCHROEDER
    },
    Opt {
        id: "room_max_boost",
        label: "label_room_max_boost",
        entry: Entry::Number(None),
        start: |config| config.room_max_boost.to_string(),
        offered: newer_range,
        write: |db, _, request| set(&mut request.config.room_max_boost, num(db)?),
        ..PLAIN
    },
    Opt {
        id: "fr_combination_method",
        label: "label_fr_combination",
        entry: Entry::Segments(|| {
            keys(&[
                ("average", "option_average"),
                ("conservative", "option_conservative"),
            ])
        }),
        start: |config| config.fr_combination_method.clone(),
        offered: room_eq,
        write: |method, _, request| {
            set(&mut request.config.fr_combination_method, method.to_owned())
        },
        ..PLAIN
    },
];

const LEVEL_MATCH: Opt = Opt {
    id: "room_tuning_level_match",
    label: "checkbox_room_tuning_level_match",
    start: |config| config.room_tuning_level_match.to_string(),
    write: |on, _, request| sets(on, &mut request.config.room_tuning_level_match),
    ..PLAIN
};

const TUNING_MORE: &[Opt] = &[
    Opt {
        id: "room_tuning_max_boost",
        label: "label_room_max_boost",
        entry: Entry::Number(None),
        start: |config| config.room_tuning_max_boost.to_string(),
        offered: tuning,
        write: |db, _, request| set(&mut request.config.room_tuning_max_boost, num(db)?),
        ..PLAIN
    },
    Opt {
        id: "room_tuning_curtain",
        label: "label_room_tuning_curtain",
        help: |_| vec!["tooltip_room_tuning_curtain"],
        entry: Entry::Number(None),
        start: |config| config.room_tuning_curtain.to_string(),
        offered: tuning,
        write: |hz, _, request| set(&mut request.config.room_tuning_curtain, num(hz)?),
        ..PLAIN
    },
    Opt {
        help: |_| vec!["tooltip_room_tuning_level_match"],
        offered: tuning,
        ..LEVEL_MATCH
    },
    Opt {
        id: "room_tuning_delay",
        label: "label_room_tuning_delay",
        help: |_| vec!["hint_tuning_delay"],
        entry: Entry::Number(None),
        blank: AUTO,
        start: |config| config.room_tuning_delay.clone(),
        // Without a timing correction there is no delay.
        offered: |values| tuning(values) && !values.is("room_tuning_phase_limit", "off"),
        write: |ms, _, request| {
            let delay = match ms {
                "" => "auto".to_owned(),
                ms => num(ms)?.to_string(),
            };
            set(&mut request.config.room_tuning_delay, delay)
        },
        needed: true,
        ..PLAIN
    },
    Opt {
        offered: |values| tuning(values) && values.is("room_tuning_phase_limit", "schroeder"),
        ..VOLUME
    },
    Opt {
        offered: |values| tuning(values) && values.is("room_tuning_phase_limit", "schroeder"),
        ..SCHROEDER
    },
];

const TUNING2_SPEAKERS: &[Opt] = &[
    Opt {
        help: |_| vec!["tooltip_room_tuning2_level_match"],
        offered: tuning2,
        ..LEVEL_MATCH
    },
    Opt {
        id: "room_tuning2_mimo_low",
        label: "label_room_tuning2_mimo_low",
        entry: Entry::Number(None),
        blank: AUTO,
        start: |_| String::new(),
        offered: mimo,
        write: |hz, _, request| {
            set(
                &mut request.config.room_tuning2_mimo_low,
                num(hz)?.to_string(),
            )
        },
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_fsiso",
        label: "label_room_tuning2_fsiso",
        place: Place::Beside,
        entry: Entry::Number(None),
        start: |config| config.room_tuning2_fsiso.to_string(),
        offered: mimo,
        write: |hz, _, request| set(&mut request.config.room_tuning2_fsiso, num(hz)?),
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_mimo_early",
        label: "label_room_tuning2_mimo_early",
        help: |_| vec!["tooltip_room_tuning2_mimo_early"],
        entry: Entry::Number(None),
        start: |config| config.room_tuning2_mimo_early.to_string(),
        offered: mimo,
        write: |ms, _, request| set(&mut request.config.room_tuning2_mimo_early, num(ms)?),
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_mimo_ear_guard",
        label: "checkbox_room_tuning2_mimo_ear_guard",
        help: |_| vec!["tooltip_room_tuning2_mimo_ear_guard"],
        offered: mimo,
        write: |on, _, request| sets(on, &mut request.config.room_tuning2_mimo_ear_guard),
        ..PLAIN
    },
];

const TUNING2_BAND: &[Opt] = &[
    Opt {
        id: "room_tuning2_low",
        label: "label_room_tuning2_low",
        entry: Entry::Number(None),
        start: |config| config.room_tuning2_low.to_string(),
        offered: tuning2,
        write: |hz, _, request| set(&mut request.config.room_tuning2_low, num(hz)?),
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_high",
        label: "label_room_tuning2_high",
        place: Place::Beside,
        help: |_| vec!["tooltip_room_tuning2_high"],
        entry: Entry::Number(None),
        blank: AUTO,
        start: |_| String::new(),
        offered: tuning2,
        write: |hz, _, request| set(&mut request.config.room_tuning2_high, num(hz)?.to_string()),
        ..PLAIN
    },
    Opt {
        offered: |values| tuning2(values) && !values.given("room_tuning2_high"),
        ..VOLUME
    },
    Opt {
        offered: |values| tuning2(values) && !values.given("room_tuning2_high"),
        ..SCHROEDER
    },
    Opt {
        id: "room_tuning2_high_basis",
        label: "label_room_tuning2_high_basis",
        help: |_| vec!["tooltip_room_tuning2_high_basis"],
        entry: Entry::Choice(|| {
            keys(&[
                ("strict", "option_room_tuning2_high_basis_strict"),
                ("lenient", "option_room_tuning2_high_basis_lenient"),
            ])
        }),
        start: |config| config.room_tuning2_high_basis.clone(),
        offered: tuning2,
        locked: needs_automatic_limit,
        write: |basis, _, request| {
            set(
                &mut request.config.room_tuning2_high_basis,
                basis.to_owned(),
            )
        },
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_high_transition",
        label: "label_room_tuning2_high_transition",
        help: |_| vec!["tooltip_room_tuning2_high_transition"],
        entry: Entry::Segments(|| vec![("1", fixed("×1")), ("2", fixed("×2")), ("4", fixed("×4"))]),
        start: |config| config.room_tuning2_high_transition.to_string(),
        offered: tuning2,
        locked: needs_automatic_limit,
        write: |reach, _, request| {
            let reach = reach.parse().map_err(|_| Wrong::NoNumber)?;
            set(&mut request.config.room_tuning2_high_transition, reach)
        },
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_bands",
        label: "label_room_tuning2_bands",
        help: |_| vec!["tooltip_room_tuning2_bands"],
        entry: Entry::Text,
        blank: Some(Blank::Text("1000-3000, 6000-9000")),
        start: |_| String::new(),
        offered: tuning2,
        write: |bands, _, request| set(&mut request.config.room_tuning2_bands, bands.to_owned()),
        ..PLAIN
    },
];

const TUNING2_PROTECT: &[Opt] = &[
    Opt {
        id: "room_tuning2_max_boost",
        label: "label_room_max_boost",
        entry: Entry::Number(None),
        start: |config| config.room_tuning2_max_boost.to_string(),
        offered: tuning2,
        write: |db, _, request| set(&mut request.config.room_tuning2_max_boost, num(db)?),
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_dip_limit",
        label: "checkbox_room_tuning2_dip_limit",
        help: |_| vec!["tooltip_room_tuning2_dip_limit"],
        offered: tuning2,
        write: |on, _, request| sets(on, &mut request.config.room_tuning2_dip_limit),
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_low_protect",
        label: "checkbox_room_tuning2_low_protect",
        help: |_| vec!["tooltip_room_tuning2_low_protect"],
        offered: tuning2,
        write: |on, _, request| sets(on, &mut request.config.room_tuning2_low_protect),
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_input_hp",
        label: "label_room_tuning2_input_hp",
        help: |_| vec!["tooltip_room_tuning2_input_hp"],
        entry: Entry::Number(None),
        blank: Some(Blank::Key("placeholder_room_tuning2_off")),
        start: |_| String::new(),
        offered: tuning2,
        write: |hz, _, request| {
            set(
                &mut request.config.room_tuning2_input_hp,
                num(hz)?.to_string(),
            )
        },
        ..PLAIN
    },
];

const TUNING2_TIMING: &[Opt] = &[
    Opt {
        id: "room_tuning2_mode_decay",
        label: "checkbox_room_tuning2_mode_decay",
        help: |_| vec!["tooltip_room_tuning2_mode_decay"],
        offered: tuning2,
        write: |on, _, request| sets(on, &mut request.config.room_tuning2_mode_decay),
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_lf_align",
        label: "checkbox_room_tuning2_lf_align",
        help: |_| vec!["tooltip_room_tuning2_lf_align"],
        offered: tuning2,
        locked: needs_fir,
        write: |on, _, request| sets(on, &mut request.config.room_tuning2_lf_align),
        ..PLAIN
    },
    Opt {
        id: "room_tuning2_hf_phase",
        label: "checkbox_room_tuning2_hf_phase",
        help: |_| vec!["tooltip_room_tuning2_hf_phase"],
        offered: tuning2,
        locked: needs_fir,
        write: |on, _, request| sets(on, &mut request.config.room_tuning2_hf_phase),
        ..PLAIN
    },
];

// ---- Headphones

const HEADPHONES: &[Opt] = &[
    Opt {
        id: "headphone_source",
        label: "label_headphone_measurements",
        entry: Entry::Choice(|| {
            keys(&[
                ("folder", "option_headphone_measurements_folder"),
                ("file", "option_room_measurements_file"),
            ])
        }),
        start: |_| "folder".into(),
        wide: true,
        ..PLAIN
    },
    // One recording goes to the field of 2.x, several are averaged.
    Opt {
        id: "headphone_files",
        label: "label_headphone_files",
        help: |_| vec!["hint_headphone_files"],
        entry: Entry::Takes,
        start: |_| String::new(),
        offered: |values| values.is("headphone_source", "folder"),
        write: |files, _, request| {
            let files: Vec<String> = files.lines().map(str::to_owned).collect();
            let config = &mut request.config;
            match files.as_slice() {
                [one] => text(one, &mut config.headphone_compensation_file),
                _ => set(&mut config.headphone_files, files),
            }
        },
        ..PLAIN
    },
    Opt {
        id: "headphone_measurement_file",
        label: "label_room_measurement_file",
        entry: Entry::File(Pick::Measurement),
        start: |_| String::new(),
        offered: |values| values.is("headphone_source", "file"),
        write: |path, _, request| {
            asked(
                path,
                &mut request.config.headphone_measurement_file,
                "room_file_choose",
            )
        },
        needed: true,
        ..PLAIN
    },
    Opt {
        id: "headphone_measurement_map",
        entry: Entry::Map(Purpose::Headphones),
        offered: |values| values.is("headphone_source", "file"),
        write: |map, _, request| text(map, &mut request.config.headphone_measurement_map),
        ..PLAIN
    },
];

// ---- Equalization

/// The rows of a slot: what feeds it, and its file.
pub const EQ_SLOTS: [(&str, &str); 3] = [
    ("eq_both", "eq_file"),
    ("eq_left", "eq_left_file"),
    ("eq_right", "eq_right_file"),
];

fn eq_choice(values: &dyn Values, (source, file): (&str, &str)) -> Result<EqChoice, Wrong> {
    match values.text(source).as_str() {
        "file" => match values.text(file) {
            path if path.is_empty() => Err(Wrong::Said("eq_file_needed")),
            path => Ok(EqChoice::File(PathBuf::from(path))),
        },
        "off" => Ok(EqChoice::Off),
        _ => Ok(EqChoice::Folder),
    }
}

/// The three slots. One that still waits for its file is off.
pub fn eq_choices(values: &dyn Values) -> EqChoices {
    let [both, left, right] = EQ_SLOTS.map(|slot| eq_choice(values, slot).unwrap_or(EqChoice::Off));
    EqChoices { both, left, right }
}

const EQ_SOURCE: Opt = Opt {
    entry: Entry::Choice(|| {
        keys(&[
            ("folder", "option_eq_auto"),
            ("file", "option_eq_file"),
            ("off", "option_eq_off"),
        ])
    }),
    start: |_| "folder".into(),
    wide: true,
    ..PLAIN
};
const EQ_FILE: Opt = Opt {
    label: "option_eq_file",
    entry: Entry::File(Pick::Curve),
    start: |_| String::new(),
    ..PLAIN
};

const EQ: &[Opt] = &[
    Opt {
        id: "eq_both",
        label: "eq_slot_both",
        write: |_, values, request| set(&mut request.eq.both, eq_choice(values, EQ_SLOTS[0])?),
        ..EQ_SOURCE
    },
    Opt {
        id: "eq_file",
        offered: |values| values.is("eq_both", "file"),
        ..EQ_FILE
    },
    Opt {
        id: "eq_left",
        label: "eq_slot_left",
        write: |_, values, request| set(&mut request.eq.left, eq_choice(values, EQ_SLOTS[1])?),
        ..EQ_SOURCE
    },
    Opt {
        id: "eq_left_file",
        offered: |values| values.is("eq_left", "file"),
        ..EQ_FILE
    },
    Opt {
        id: "eq_right",
        label: "eq_slot_right",
        write: |_, values, request| set(&mut request.eq.right, eq_choice(values, EQ_SLOTS[2])?),
        ..EQ_SOURCE
    },
    Opt {
        id: "eq_right_file",
        offered: |values| values.is("eq_right", "file"),
        ..EQ_FILE
    },
    Opt {
        id: "eq_result",
        label: "eq_preview_title",
        entry: Entry::Finding,
        ..PLAIN
    },
];

// ---- Virtual bass

const VIRTUAL_BASS: &[Opt] = &[
    Opt {
        id: "vbass_mode",
        label: "label_vbass_mode",
        help: |values| {
            vec![match values.text("vbass_mode").as_str() {
                "manual" => "tooltip_vbass_mode_manual",
                "legacy" => "tooltip_vbass_mode_legacy",
                _ => "tooltip_vbass_mode_auto",
            }]
        },
        entry: Entry::Choice(|| {
            keys(&[
                ("auto", "option_vbass_mode_auto"),
                ("manual", "option_vbass_mode_manual"),
                ("legacy", "option_vbass_mode_legacy"),
            ])
        }),
        start: |config| config.vbass_mode.clone(),
        write: |mode, _, request| set(&mut request.config.vbass_mode, mode.to_owned()),
        ..PLAIN
    },
    // Automatic finds its own.
    Opt {
        id: "vbass_freq",
        label: "vbass_crossover_freq",
        help: |_| vec!["tooltip_vbass_room_handoff"],
        entry: Entry::Number(None),
        start: |config| config.vbass_freq.to_string(),
        offered: |values| !values.is("vbass_mode", "auto"),
        write: |hz, _, request| {
            // The service holds it within its own limits.
            let hz = whole(hz).ok_or(Wrong::NoNumber)?;
            set(&mut request.config.vbass_freq, hz as u32)
        },
        ..PLAIN
    },
    Opt {
        id: "vbass_target",
        label: "label_vbass_target",
        help: |values| {
            vec![match values.text("vbass_target").as_str() {
                "harman" => "tooltip_vbass_target_harman",
                _ => "tooltip_vbass_target_standard",
            }]
        },
        entry: Entry::Segments(|| {
            keys(&[
                ("standard", "option_vbass_target_standard"),
                ("harman", "option_vbass_target_harman"),
            ])
        }),
        start: |config| config.vbass_target.clone(),
        offered: |values| !values.is("vbass_mode", "legacy"),
        write: |target, _, request| set(&mut request.config.vbass_target, target.to_owned()),
        ..PLAIN
    },
];

const VIRTUAL_BASS_MORE: &[Opt] = &[
    Opt {
        id: "vbass_hp",
        label: "vbass_hp_freq",
        help: |_| vec!["vbass_hp_freq_tooltip"],
        entry: Entry::Number(None),
        start: |config| config.vbass_hp.to_string(),
        write: |hz, _, request| set(&mut request.config.vbass_hp, num(hz)?),
        ..PLAIN
    },
    Opt {
        id: "vbass_polarity",
        label: "vbass_polarity",
        help: |_| vec!["vbass_polarity_tooltip"],
        entry: Entry::Segments(|| {
            keys(&[
                ("auto", "vbass_polarity_auto"),
                ("normal", "vbass_polarity_normal"),
                ("invert", "vbass_polarity_invert"),
            ])
        }),
        start: |config| config.vbass_polarity.clone(),
        write: |polarity, _, request| set(&mut request.config.vbass_polarity, polarity.to_owned()),
        ..PLAIN
    },
];

// ---- The rest

const TONE: &[Opt] = &[
    Opt {
        id: "bass_boost_gain",
        label: "label_bass_boost",
        caption: Some("studio_adv_gain"),
        help: |_| vec!["tooltip_bass_boost"],
        entry: Entry::Number(Some("studio_adv_unit_db")),
        start: |config| config.bass_boost_gain.to_string(),
        locked: needs_equalization,
        write: |db, _, request| set(&mut request.config.bass_boost_gain, num(db)?),
        ..PLAIN
    },
    Opt {
        id: "bass_boost_fc",
        label: "label_fc",
        caption: Some("label_fc"),
        place: Place::Beside,
        entry: Entry::Number(Some("studio_adv_unit_hz")),
        start: |config| config.bass_boost_fc.to_string(),
        locked: needs_boost,
        write: |hz, _, request| set(&mut request.config.bass_boost_fc, num(hz)?),
        ..PLAIN
    },
    Opt {
        id: "bass_boost_q",
        label: "label_q",
        caption: Some("label_q"),
        place: Place::Beside,
        entry: Entry::Number(None),
        start: |config| config.bass_boost_q.to_string(),
        locked: needs_boost,
        write: |q, _, request| set(&mut request.config.bass_boost_q, num(q)?),
        ..PLAIN
    },
    Opt {
        id: "tilt",
        label: "studio_adv_label_tilt",
        help: |_| vec!["tooltip_tilt"],
        entry: Entry::Number(Some("studio_adv_unit_db_per_octave")),
        start: |config| config.tilt.to_string(),
        locked: needs_equalization,
        write: |tilt, _, request| set(&mut request.config.tilt, num(tilt)?),
        ..PLAIN
    },
];

const LEVEL: &[Opt] = &[
    Opt {
        id: "target_level",
        label: "studio_adv_label_target_level",
        help: |_| vec!["tooltip_target_level"],
        entry: Entry::Number(Some("studio_adv_unit_db")),
        blank: NOTHING,
        start: |_| String::new(),
        write: |db, _, request| set(&mut request.config.target_level, Some(num(db)?)),
        ..PLAIN
    },
    Opt {
        id: "channel_balance",
        label: "label_balance",
        help: |_| vec!["tooltip_balance"],
        entry: Entry::Choice(|| {
            keys(&[
                ("none", "option_balance_none"),
                ("trend", "option_balance_trend"),
                ("mids", "option_balance_mids"),
                ("avg", "option_balance_avg"),
                ("min", "option_balance_min"),
                ("left", "option_balance_left"),
                ("right", "option_balance_right"),
                ("number", "option_balance_number"),
            ])
        }),
        start: |_| "none".into(),
        write: |balance, values, request| {
            let balance = match balance {
                "none" => return Ok(()),
                "number" => {
                    let db = whole(&values.text("channel_balance_db")).ok_or(Wrong::NoNumber)?;
                    (db as i64).to_string()
                }
                method => method.to_owned(),
            };
            set(&mut request.config.channel_balance, Some(balance))
        },
        ..PLAIN
    },
    Opt {
        id: "channel_balance_db",
        label: "studio_adv_gain",
        place: Place::Beside,
        entry: Entry::Number(Some("studio_adv_unit_db")),
        start: |_| "0".into(),
        offered: |values| values.is("channel_balance", "number"),
        ..PLAIN
    },
];

const TIME: &[Opt] = &[
    Opt {
        id: "head_ms",
        label: "studio_adv_label_pre_response",
        entry: Entry::Number(Some("studio_adv_unit_ms")),
        start: |config| config.head_ms.to_string(),
        write: |ms, _, request| set(&mut request.config.head_ms, num(ms)?),
        ..PLAIN
    },
    Opt {
        id: "head_mode",
        label: "label_head_mode",
        help: |_| vec!["tooltip_head_mode"],
        entry: Entry::Choice(|| {
            keys(&[
                ("warn", "option_head_mode_warn"),
                ("extend", "option_head_mode_extend"),
            ])
        }),
        start: |config| config.head_mode.clone(),
        write: |mode, _, request| set(&mut request.config.head_mode, mode.to_owned()),
        ..PLAIN
    },
    Opt {
        id: "itd_mode",
        label: "label_itd_mode",
        help: |values| {
            vec![match values.text("itd_mode").as_str() {
                "symmetric" => "hint_itd_mode_symmetric",
                "model" => "hint_itd_mode_model",
                _ => "hint_itd_mode_off",
            }]
        },
        entry: Entry::Choice(|| {
            keys(&[
                ("off", "option_itd_mode_off"),
                ("symmetric", "option_itd_mode_symmetric"),
                ("model", "option_itd_mode_model"),
            ])
        }),
        start: |config| config.itd_mode.clone(),
        write: |mode, _, request| set(&mut request.config.itd_mode, mode.to_owned()),
        ..PLAIN
    },
    // The report of the job compares with the model whatever the choice above.
    Opt {
        id: "head_radius",
        label: "label_head_radius",
        help: |_| vec!["hint_head_radius"],
        entry: Entry::Number(None),
        blank: AUTO,
        start: |_| String::new(),
        write: |cm, _, request| set(&mut request.config.head_radius, Some(num(cm)?)),
        ..PLAIN
    },
    Opt {
        id: "decay",
        label: "studio_adv_label_decay",
        entry: Entry::Number(Some("studio_adv_unit_ms")),
        blank: NOTHING,
        start: |_| String::new(),
        locked: |values| values.on("decay_per_channel").then_some("locked_decay"),
        write: |ms, _, request| {
            let seconds = num(ms)? / 1000.0;
            set(&mut request.config.decay, Some(DecaySpec::Uniform(seconds)))
        },
        ..PLAIN
    },
    Opt {
        id: "decay_per_channel",
        label: "checkbox_per_channel",
        place: Place::Beside,
        ..PLAIN
    },
    Opt {
        id: "decay_channels",
        label: "studio_adv_label_decay_channels",
        entry: Entry::PerSpeaker,
        start: |_| String::new(),
        offered: |values| values.on("decay_per_channel"),
        write: |list, _, request| set(&mut request.config.decay, Some(decays(list)?)),
        ..PLAIN
    },
];

const OUTPUT: &[Opt] = &[
    Opt {
        id: "jamesdsp",
        label: "JamesDSP",
        place: Place::Tile("jamesdsp.wav"),
        write: |on, _, request| sets(on, &mut request.config.jamesdsp),
        ..PLAIN
    },
    Opt {
        id: "hangloose",
        label: "Hangloose",
        place: Place::Tile("Hangloose/"),
        write: |on, _, request| sets(on, &mut request.config.hangloose),
        ..PLAIN
    },
    Opt {
        id: "output_truehd_layouts",
        label: "studio_adv_truehd",
        place: Place::Tile("truehd_11ch · truehd_13ch"),
        write: |on, _, request| sets(on, &mut request.config.output_truehd_layouts),
        ..PLAIN
    },
    Opt {
        id: "sofa",
        label: "SOFA",
        place: Place::Tile("brir.sofa"),
        help: |_| vec!["tooltip_sofa"],
        write: |on, _, request| sets(on, &mut request.config.sofa),
        ..PLAIN
    },
    Opt {
        id: "sofa_split_headphone_eq",
        label: "studio_adv_sofa_split",
        place: Place::Tile("brir-no-headphone-eq.sofa · headphone-eq.wav"),
        help: |_| vec!["tooltip_sofa_split_headphone_eq"],
        locked: |values| {
            let ready = values.on("sofa") && values.on("do_headphone_compensation");
            (!ready).then_some("tooltip_sofa_split_locked")
        },
        write: |on, _, request| sets(on, &mut request.config.sofa_split_headphone_eq),
        ..PLAIN
    },
    Opt {
        id: "layout_files",
        label: "label_layout_files",
        help: |values| {
            vec![match values.text("layout_files").as_str() {
                "listed" => "hint_layout_files",
                "none" => "hint_layout_files_none",
                _ => "hint_layout_files_auto",
            }]
        },
        entry: Entry::Choice(|| {
            keys(&[
                ("auto", "option_layout_files_auto"),
                ("listed", "option_layout_files_listed"),
                ("none", "option_layout_files_none"),
            ])
        }),
        start: |config| config.layout_files.clone(),
        write: |files, values, request| {
            let files = match files {
                "listed" => Some(values.text("layout_formats"))
                    .filter(|formats| !formats.is_empty())
                    .unwrap_or_else(|| "auto".into()),
                named => named.to_owned(),
            };
            set(&mut request.config.layout_files, files)
        },
        ..PLAIN
    },
    Opt {
        id: "layout_formats",
        label: "label_layout_files_force",
        entry: Entry::Several(|| {
            let mut formats = IMMERSIVE_LAYOUTS;
            // From the smallest: 9.1.6 before 13.1.
            formats.sort_by_key(|format| {
                let around = format
                    .id
                    .split('.')
                    .next()
                    .and_then(|n| n.parse::<u32>().ok());
                (around, format.channels.len())
            });
            let formats = formats.iter();
            formats
                .map(|f| (f.id, fixed(f.name), f.file_name))
                .collect()
        }),
        start: |_| String::new(),
        offered: |values| values.is("layout_files", "listed"),
        ..PLAIN
    },
    Opt {
        id: "missing_speakers",
        label: "label_missing_speakers",
        help: |_| vec!["hint_missing_speakers"],
        entry: Entry::Choice(|| {
            keys(&[
                ("silent", "option_missing_speakers_silent"),
                ("neighbor", "option_missing_speakers_neighbor"),
            ])
        }),
        start: |config| config.missing_speakers.clone(),
        write: |fill, _, request| set(&mut request.config.missing_speakers, fill.to_owned()),
        ..PLAIN
    },
    Opt {
        id: "lfe_mode",
        label: "label_lfe_mode",
        help: |values| {
            let mode = match values.text("lfe_mode").as_str() {
                "center" => "hint_lfe_mode_center",
                "all" => "hint_lfe_mode_all",
                _ => "hint_lfe_mode_none",
            };
            vec![mode, "hint_lfe_measured"]
        },
        entry: Entry::Choice(|| {
            keys(&[
                ("none", "option_lfe_mode_none"),
                ("center", "option_lfe_mode_center"),
                ("all", "option_lfe_mode_all"),
            ])
        }),
        start: |config| config.lfe_mode.clone(),
        write: |mode, _, request| set(&mut request.config.lfe_mode, mode.to_owned()),
        ..PLAIN
    },
    Opt {
        id: "resample",
        label: "studio_adv_label_resample",
        help: |_| vec!["tooltip_resample"],
        ..PLAIN
    },
    Opt {
        id: "fs",
        label: "studio_adv_label_resample",
        place: Place::Beside,
        entry: Entry::Choice(|| {
            vec![
                ("44100", fixed("44100 Hz")),
                ("48000", fixed("48000 Hz")),
                ("88200", fixed("88200 Hz")),
                ("96000", fixed("96000 Hz")),
                ("176400", fixed("176400 Hz")),
                ("192000", fixed("192000 Hz")),
                ("352800", fixed("352800 Hz")),
                ("384000", fixed("384000 Hz")),
            ]
        }),
        start: |_| "48000".into(),
        offered: |values| values.on("resample"),
        write: |rate, _, request| {
            let rate = rate.parse().map_err(|_| Wrong::NoNumber)?;
            set(&mut request.config.fs, Some(rate))
        },
        ..PLAIN
    },
    Opt {
        id: "remove_silent_channels",
        label: "checkbox_remove_silent_channels",
        help: |_| vec!["tooltip_remove_silent_channels"],
        write: |on, _, request| sets(on, &mut request.config.remove_silent_channels),
        ..PLAIN
    },
];

fn corrects_microphones(values: &dyn Values) -> bool {
    values.on("microphone_deviation_correction") && !values.on("do_headphone_compensation")
}

const CORRECTION: &[Opt] = &[
    Opt {
        id: "microphone_deviation_correction",
        label: "checkbox_enable_mic_deviation",
        help: |_| vec!["tooltip_mic_deviation"],
        locked: |values| {
            values
                .on("do_headphone_compensation")
                .then_some("studio_adv_locked_headphone")
        },
        write: |on, _, request| sets(on, &mut request.config.microphone_deviation_correction),
        ..PLAIN
    },
    Opt {
        id: "mic_deviation_strength",
        label: "label_strength",
        place: Place::Beside,
        entry: Entry::Number(None),
        start: |config| config.mic_deviation_strength.to_string(),
        offered: corrects_microphones,
        write: |share, _, request| set(&mut request.config.mic_deviation_strength, num(share)?),
        ..PLAIN
    },
    Opt {
        id: "mic_deviation_debug_plots",
        label: "checkbox_mic_deviation_debug_plots",
        place: Place::Beside,
        offered: corrects_microphones,
        write: |on, _, request| sets(on, &mut request.config.mic_deviation_debug_plots),
        ..PLAIN
    },
];

const GRAPHS: &[Opt] = &[Opt {
    id: "interactive_plots",
    label: "checkbox_interactive_plots",
    write: |on, _, request| sets(on, &mut request.config.interactive_plots),
    ..PLAIN
}];

// ---- The whole table

pub fn blocks() -> impl Iterator<Item = &'static Block> {
    CARDS.iter().flat_map(|card| card.blocks)
}

/// Whether the option stands on the page and can be used.
pub fn usable(option: &Opt, values: &dyn Values) -> bool {
    (option.offered)(values) && (option.locked)(values).is_none()
}

/// Fills `request` with every option that can be used. The error names the
/// first one whose text is no value for it.
pub fn write(values: &dyn Values, request: &mut BrirRequest) -> Result<(), (&'static Opt, Wrong)> {
    for block in blocks() {
        if let Some(switch) = &block.switch {
            let on = values.on(switch.id);
            (switch.write)(on, request);
            if !on {
                continue;
            }
        }
        for option in block.options().filter(|option| usable(option, values)) {
            let text = values.text(option.id);
            if option.needed || !text.is_empty() {
                (option.write)(&text, values, request).map_err(|wrong| (option, wrong))?;
            }
        }
    }
    Ok(())
}
