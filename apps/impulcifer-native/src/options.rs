//! The options of a processing job as one table. A row says what an option is
//! called, how it is entered, when it is offered and where it goes in the
//! request; the page draws whatever stands here. A new option is a new row.
//!
//! An option that is not offered is not sent, so what stands on the screen is
//! what the job does. An empty number keeps the service's own default.

use std::path::PathBuf;

use crate::desk::{BrirRequest, DecaySpec, EqChoice, ProcessingConfig};
use crate::form::{Say, number};
use crate::widgets::Pick;

/// The values entered so far, by the id of their option.
pub trait Values {
    fn text(&self, id: &str) -> String;
    fn on(&self, id: &str) -> bool;
}

pub enum Entry {
    Toggle,
    /// A number and the key of its unit.
    Number(Option<&'static str>),
    Choice(fn() -> Vec<(&'static str, Say)>),
    File(Pick),
    /// One number for each speaker, as `FL:300,FR:250`.
    PerSpeaker,
}

/// The value as text; `true` or `false` for a toggle.
type Write = fn(&str, &mut BrirRequest) -> Option<()>;

pub struct Opt {
    /// The field of `ProcessingConfig` where there is one: an error of the
    /// service names its field.
    pub id: &'static str,
    pub label: &'static str,
    pub help: fn(&dyn Values) -> Option<&'static str>,
    pub entry: Entry,
    pub start: fn(&ProcessingConfig) -> String,
    pub offered: fn(&dyn Values) -> bool,
    /// Why the option cannot be used right now. It stays visible.
    pub locked: fn(&dyn Values) -> Option<&'static str>,
    /// `None` when the text is no value for the option.
    pub write: Write,
}

/// Options below a heading.
pub struct Group {
    pub title: Option<&'static str>,
    pub options: &'static [Opt],
}

/// A switch and the options it turns on.
pub struct Part {
    pub id: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub start: fn(&ProcessingConfig) -> bool,
    pub write: fn(bool, &mut BrirRequest),
    pub groups: &'static [Group],
}

/// The cards of the page below the input files.
pub struct Card {
    pub id: &'static str,
    pub title: &'static str,
    pub parts: &'static [Part],
}

const PLAIN: Opt = Opt {
    id: "",
    label: "",
    help: |_| None,
    entry: Entry::Toggle,
    start: |_| "false".into(),
    offered: |_| true,
    locked: |_| None,
    write: |_, _| None,
};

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

fn boosts(values: &dyn Values) -> bool {
    number(&values.text("bass_boost_gain")).is_some_and(|gain| gain != 0.0)
}

fn sets(text: &str, field: &mut bool) -> Option<()> {
    *field = text == "true";
    Some(())
}

fn file(text: &str, field: &mut Option<String>) -> Option<()> {
    *field = Some(text.to_owned());
    Some(())
}

fn decays(text: &str) -> Option<DecaySpec> {
    let mut channels = std::collections::BTreeMap::new();
    for pair in text.split(',') {
        let (speaker, ms) = pair.split_once(':')?;
        channels.insert(speaker.to_owned(), number(ms)? / 1000.0);
    }
    Some(DecaySpec::PerChannel(channels))
}

fn eq_file(text: &str, slot: &mut EqChoice) -> Option<()> {
    *slot = EqChoice::File(PathBuf::from(text));
    Some(())
}

fn keys(entries: &[(&'static str, &'static str)]) -> Vec<(&'static str, Say)> {
    entries
        .iter()
        .map(|&(value, key)| (value, Say::Key(key)))
        .collect()
}

pub const CARDS: &[Card] = &[
    Card {
        id: "options",
        title: "studio_card_processing_options",
        parts: &[
            Part {
                id: "do_room_correction",
                label: "section_room_correction",
                help: "studio_disclosure_room_correction_desc",
                start: |config| config.do_room_correction,
                write: |on, request| request.config.do_room_correction = on,
                groups: &[Group {
                    title: None,
                    options: ROOM,
                }],
            },
            Part {
                id: "do_headphone_compensation",
                label: "section_headphone_compensation",
                help: "studio_disclosure_headphone_comp_desc",
                start: |config| config.do_headphone_compensation,
                write: |on, request| request.config.do_headphone_compensation = on,
                groups: &[Group {
                    title: None,
                    options: &[Opt {
                        id: "headphone_compensation_file",
                        label: "label_headphone_file",
                        help: |_| Some("hint_headphone_file_blank"),
                        entry: Entry::File(Pick::Wav),
                        start: |_| String::new(),
                        write: |text, request| {
                            file(text, &mut request.config.headphone_compensation_file)
                        },
                        ..PLAIN
                    }],
                }],
            },
            Part {
                id: "do_equalization",
                label: "checkbox_custom_eq",
                help: "studio_disclosure_custom_eq_desc",
                start: |config| config.do_equalization,
                write: |on, request| request.config.do_equalization = on,
                groups: &[Group {
                    title: None,
                    options: EQ,
                }],
            },
            Part {
                id: "plot",
                label: "action_plot_results",
                help: "studio_toggle_plot_desc",
                start: |config| config.plot,
                write: |on, request| request.config.plot = on,
                groups: &[],
            },
        ],
    },
    Card {
        id: "advanced",
        title: "section_advanced_options",
        parts: &[Part {
            id: "advanced",
            label: "action_use_advanced",
            help: "studio_disclosure_advanced_desc",
            start: |_| false,
            write: |_, _| {},
            groups: &[
                Group {
                    title: Some("studio_adv_tab_tone"),
                    options: TONE,
                },
                Group {
                    title: Some("studio_adv_tab_time"),
                    options: TIME,
                },
                Group {
                    title: Some("studio_adv_tab_output"),
                    options: OUTPUT,
                },
                Group {
                    title: Some("studio_adv_tab_correction"),
                    options: CORRECTION,
                },
            ],
        }],
    },
    Card {
        id: "virtual_bass",
        title: "studio_card_virtual_bass",
        parts: &[Part {
            id: "vbass",
            label: "vbass_enable",
            help: "studio_disclosure_virtual_bass_desc",
            start: |config| config.vbass,
            write: |on, request| request.config.vbass = on,
            groups: &[Group {
                title: None,
                options: VIRTUAL_BASS,
            }],
        }],
    },
];

const ROOM: &[Opt] = &[
    Opt {
        id: "room_mic_calibration",
        label: "label_mic_calibration",
        help: |_| Some("hint_room_mic_calibration"),
        entry: Entry::File(Pick::Curve),
        start: |_| String::new(),
        write: |text, request| file(text, &mut request.config.room_mic_calibration),
        ..PLAIN
    },
    Opt {
        id: "room_target",
        label: "label_target_curve",
        help: |_| Some("hint_room_target"),
        entry: Entry::File(Pick::Curve),
        start: |_| String::new(),
        write: |text, request| file(text, &mut request.config.room_target),
        ..PLAIN
    },
    // The two limits of the old screen work in the legacy range alone.
    Opt {
        id: "room_range",
        label: "label_room_range",
        help: |values| {
            Some(match values.text("room_range").as_str() {
                "modes" => "tooltip_room_range_modes",
                "extreme" => "tooltip_room_range_extreme",
                "legacy" => "tooltip_room_range_legacy",
                _ => "tooltip_room_range_schroeder",
            })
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
        write: |text, request| {
            request.config.room_range = text.to_owned();
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "specific_limit",
        label: "label_specific_limit",
        entry: Entry::Number(Some("studio_adv_unit_hz")),
        start: |config| config.specific_limit.to_string(),
        offered: |values| values.text("room_range") == "legacy",
        write: |text, request| {
            request.config.specific_limit = number(text)?;
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "generic_limit",
        label: "label_generic_limit",
        entry: Entry::Number(Some("studio_adv_unit_hz")),
        start: |config| config.generic_limit.to_string(),
        offered: |values| values.text("room_range") == "legacy",
        write: |text, request| {
            request.config.generic_limit = number(text)?;
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "fr_combination_method",
        label: "label_fr_combination",
        entry: Entry::Choice(|| {
            keys(&[
                ("average", "option_average"),
                ("conservative", "option_conservative"),
            ])
        }),
        start: |config| config.fr_combination_method.clone(),
        write: |text, request| {
            request.config.fr_combination_method = text.to_owned();
            Some(())
        },
        ..PLAIN
    },
];

const EQ: &[Opt] = &[
    Opt {
        id: "eq_file",
        label: "eq_slot_both",
        help: |_| Some("eq_formats_hint"),
        entry: Entry::File(Pick::Curve),
        start: |_| String::new(),
        write: |text, request| eq_file(text, &mut request.eq.both),
        ..PLAIN
    },
    Opt {
        id: "eq_left_file",
        label: "eq_slot_left",
        entry: Entry::File(Pick::Curve),
        start: |_| String::new(),
        write: |text, request| eq_file(text, &mut request.eq.left),
        ..PLAIN
    },
    Opt {
        id: "eq_right_file",
        label: "eq_slot_right",
        entry: Entry::File(Pick::Curve),
        start: |_| String::new(),
        write: |text, request| eq_file(text, &mut request.eq.right),
        ..PLAIN
    },
];

const TONE: &[Opt] = &[
    Opt {
        id: "target_level",
        label: "studio_adv_label_target_level",
        help: |_| Some("tooltip_target_level"),
        entry: Entry::Number(Some("studio_adv_unit_db")),
        start: |_| String::new(),
        write: |text, request| {
            request.config.target_level = Some(number(text)?);
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "bass_boost_gain",
        label: "label_bass_boost",
        help: |_| Some("tooltip_bass_boost"),
        entry: Entry::Number(Some("studio_adv_unit_db")),
        start: |config| config.bass_boost_gain.to_string(),
        locked: needs_equalization,
        write: |text, request| {
            request.config.bass_boost_gain = number(text)?;
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "bass_boost_fc",
        label: "label_fc",
        entry: Entry::Number(Some("studio_adv_unit_hz")),
        start: |config| config.bass_boost_fc.to_string(),
        offered: boosts,
        locked: needs_equalization,
        write: |text, request| {
            request.config.bass_boost_fc = number(text)?;
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "bass_boost_q",
        label: "label_q",
        entry: Entry::Number(None),
        start: |config| config.bass_boost_q.to_string(),
        offered: boosts,
        locked: needs_equalization,
        write: |text, request| {
            request.config.bass_boost_q = number(text)?;
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "tilt",
        label: "studio_adv_label_tilt",
        help: |_| Some("tooltip_tilt"),
        entry: Entry::Number(Some("studio_adv_unit_db_per_octave")),
        start: |config| config.tilt.to_string(),
        locked: needs_equalization,
        write: |text, request| {
            request.config.tilt = number(text)?;
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "channel_balance",
        label: "label_balance",
        help: |_| Some("tooltip_balance"),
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
        write: |text, request| {
            if !["none", "number"].contains(&text) {
                request.config.channel_balance = Some(text.to_owned());
            }
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "channel_balance_db",
        label: "studio_adv_gain",
        entry: Entry::Number(Some("studio_adv_unit_db")),
        start: |_| "0".into(),
        offered: |values| values.text("channel_balance") == "number",
        write: |text, request| {
            request.config.channel_balance = Some(number(text)?.to_string());
            Some(())
        },
        ..PLAIN
    },
];

const TIME: &[Opt] = &[
    Opt {
        id: "decay_per_channel",
        label: "studio_adv_label_decay_channels",
        write: |_, _| Some(()),
        ..PLAIN
    },
    Opt {
        id: "decay",
        label: "studio_adv_label_decay",
        entry: Entry::Number(Some("studio_adv_unit_ms")),
        start: |_| String::new(),
        offered: |values| !values.on("decay_per_channel"),
        write: |text, request| {
            request.config.decay = Some(DecaySpec::Uniform(number(text)? / 1000.0));
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "decay_channels",
        label: "label_decay",
        entry: Entry::PerSpeaker,
        start: |_| String::new(),
        offered: |values| values.on("decay_per_channel"),
        write: |text, request| {
            request.config.decay = Some(decays(text)?);
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "head_ms",
        label: "studio_adv_label_pre_response",
        entry: Entry::Number(Some("studio_adv_unit_ms")),
        start: |config| config.head_ms.to_string(),
        write: |text, request| {
            request.config.head_ms = number(text)?;
            Some(())
        },
        ..PLAIN
    },
];

const OUTPUT: &[Opt] = &[
    Opt {
        id: "fs",
        label: "studio_adv_label_resample",
        help: |_| Some("tooltip_resample"),
        entry: Entry::Choice(|| {
            let rates = [
                "44100", "48000", "88200", "96000", "176400", "192000", "352800", "384000",
            ];
            let rates = rates.map(|rate| (rate, Say::Text(format!("{rate} Hz").into())));
            let mut entries = keys(&[("", "option_resample_none")]);
            entries.extend(rates);
            entries
        }),
        start: |_| String::new(),
        write: |text, request| {
            request.config.fs = Some(text.parse().ok()?);
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "jamesdsp",
        label: "checkbox_jamesdsp",
        write: |text, request| sets(text, &mut request.config.jamesdsp),
        ..PLAIN
    },
    Opt {
        id: "hangloose",
        label: "checkbox_hangloose",
        write: |text, request| sets(text, &mut request.config.hangloose),
        ..PLAIN
    },
    Opt {
        id: "output_truehd_layouts",
        label: "checkbox_truehd_layouts",
        write: |text, request| sets(text, &mut request.config.output_truehd_layouts),
        ..PLAIN
    },
    Opt {
        id: "remove_silent_channels",
        label: "checkbox_remove_silent_channels",
        help: |_| Some("tooltip_remove_silent_channels"),
        write: |text, request| sets(text, &mut request.config.remove_silent_channels),
        ..PLAIN
    },
];

const CORRECTION: &[Opt] = &[
    Opt {
        id: "microphone_deviation_correction",
        label: "checkbox_enable_mic_deviation",
        help: |_| Some("tooltip_mic_deviation"),
        locked: |values| {
            values
                .on("do_headphone_compensation")
                .then_some("studio_adv_locked_headphone")
        },
        write: |text, request| sets(text, &mut request.config.microphone_deviation_correction),
        ..PLAIN
    },
    Opt {
        id: "mic_deviation_strength",
        label: "label_strength",
        entry: Entry::Number(None),
        start: |config| config.mic_deviation_strength.to_string(),
        offered: corrects_microphones,
        write: |text, request| {
            request.config.mic_deviation_strength = number(text)?;
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "mic_deviation_debug_plots",
        label: "checkbox_mic_deviation_debug_plots",
        offered: corrects_microphones,
        write: |text, request| sets(text, &mut request.config.mic_deviation_debug_plots),
        ..PLAIN
    },
    Opt {
        id: "interactive_plots",
        label: "checkbox_interactive_plots",
        write: |text, request| sets(text, &mut request.config.interactive_plots),
        ..PLAIN
    },
];

fn corrects_microphones(values: &dyn Values) -> bool {
    values.on("microphone_deviation_correction") && !values.on("do_headphone_compensation")
}

const VIRTUAL_BASS: &[Opt] = &[
    // A frequency of the person's own counts only when it is chosen here.
    Opt {
        id: "vbass_mode",
        label: "label_vbass_mode",
        help: |values| {
            Some(match values.text("vbass_mode").as_str() {
                "manual" => "tooltip_vbass_mode_manual",
                "legacy" => "tooltip_vbass_mode_legacy",
                _ => "tooltip_vbass_mode_auto",
            })
        },
        entry: Entry::Choice(|| {
            keys(&[
                ("auto", "option_vbass_mode_auto"),
                ("manual", "option_vbass_mode_manual"),
                ("legacy", "option_vbass_mode_legacy"),
            ])
        }),
        start: |config| config.vbass_mode.clone(),
        write: |text, request| {
            request.config.vbass_mode = text.to_owned();
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "vbass_freq",
        label: "vbass_crossover_freq",
        help: |_| Some("vbass_crossover_freq_tooltip"),
        entry: Entry::Number(Some("studio_adv_unit_hz")),
        start: |config| config.vbass_freq.to_string(),
        offered: |values| values.text("vbass_mode") != "auto",
        write: |text, request| {
            // The service holds it within its own limits.
            request.config.vbass_freq = number(text)?.round().clamp(0.0, 1e6) as u32;
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "vbass_hp",
        label: "vbass_hp_freq",
        help: |_| Some("vbass_hp_freq_tooltip"),
        entry: Entry::Number(Some("studio_adv_unit_hz")),
        start: |config| config.vbass_hp.to_string(),
        write: |text, request| {
            request.config.vbass_hp = number(text)?;
            Some(())
        },
        ..PLAIN
    },
    Opt {
        id: "vbass_polarity",
        label: "vbass_polarity",
        help: |_| Some("vbass_polarity_tooltip"),
        entry: Entry::Choice(|| {
            keys(&[
                ("auto", "vbass_polarity_auto"),
                ("normal", "vbass_polarity_normal"),
                ("invert", "vbass_polarity_invert"),
            ])
        }),
        start: |config| config.vbass_polarity.clone(),
        write: |text, request| {
            request.config.vbass_polarity = text.to_owned();
            Some(())
        },
        ..PLAIN
    },
];

/// Every switch with the options it turns on.
pub fn parts() -> impl Iterator<Item = &'static Part> {
    CARDS.iter().flat_map(|card| card.parts)
}

pub fn options_of(part: &'static Part) -> impl Iterator<Item = &'static Opt> {
    part.groups.iter().flat_map(|group| group.options)
}

/// Fills `request` with every option that is on offer. The error is the label
/// of the first one whose text is no value for it.
pub fn write(values: &dyn Values, request: &mut BrirRequest) -> Result<(), &'static str> {
    for part in parts() {
        let on = values.on(part.id);
        (part.write)(on, request);
        if !on {
            continue;
        }
        for option in options_of(part) {
            if !(option.offered)(values) || (option.locked)(values).is_some() {
                continue;
            }
            let text = values.text(option.id);
            if !text.is_empty() {
                (option.write)(&text, request).ok_or(option.label)?;
            }
        }
    }
    Ok(())
}
