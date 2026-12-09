//! Frozen 2.x argparse surface, in dataclass order. Goldens check every field.
use clap::{Arg, ArgAction, Command};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliType {
    Str,
    Int,
    Float,
    FlagTrue,
    FlagFalse,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CliDefault {
    Suppressed,
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(&'static str),
}
impl CliDefault {
    pub fn value(self) -> Option<Value> {
        match self {
            Self::Suppressed => None,
            Self::Null => Some(Value::Null),
            Self::Bool(v) => Some(json!(v)),
            Self::Int(v) => Some(json!(v)),
            Self::Float(v) => Some(json!(v)),
            Self::Str(v) => Some(json!(v)),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CliOption {
    pub flag: &'static str,
    pub short: Option<char>,
    pub dest: &'static str,
    pub help: &'static str,
    pub kind: CliType,
    pub choices: &'static [&'static str],
    pub default: CliDefault,
}

pub fn command() -> Command {
    let mut command = Command::new("impulcifer")
        .disable_help_flag(true)
        .disable_version_flag(true)
        .version(env!("CARGO_PKG_VERSION"))
        .args_override_self(true)
        .infer_long_args(true)
        .arg(
            Arg::new("help")
                .short('h')
                .long("help")
                .help("show this help message and exit")
                .action(ArgAction::Help)
                .display_order(0),
        );
    for (index, option) in OPTIONS.iter().chain(EXTENSION_OPTIONS).enumerate() {
        let mut arg = Arg::new(option.dest)
            .long(&option.flag[2..])
            .help(option.help)
            .long_help(option.help)
            .display_order(index + 1);
        if let Some(short) = option.short {
            arg = arg.short(short);
        }
        arg = match option.kind {
            CliType::FlagTrue => arg.action(ArgAction::SetTrue),
            CliType::FlagFalse => arg.action(ArgAction::SetFalse),
            _ => arg.action(ArgAction::Set).allow_negative_numbers(true),
        };
        if option.dest == "version" {
            arg = arg.action(ArgAction::Version);
        }
        command = command.arg(arg);
    }
    command
}

/// argparse-shaped usage for diagnostics; generated from the same option table.
pub fn usage() -> String {
    let mut text = String::from("usage: impulcifer [-h]");
    for option in OPTIONS.iter().chain(EXTENSION_OPTIONS) {
        text.push_str(" [");
        text.push_str(if option.dest == "version" {
            "-V"
        } else {
            option.flag
        });
        if !matches!(option.kind, CliType::FlagTrue | CliType::FlagFalse) {
            text.push(' ');
            if option.choices.is_empty() {
                text.push_str(&option.dest.to_ascii_uppercase());
            } else {
                text.push('{');
                text.push_str(&option.choices.join(","));
                text.push('}');
            }
        }
        text.push(']');
    }
    text
}

pub static EXTENSION_OPTIONS: &[CliOption] = &[
    CliOption {
        flag: "--sofa",
        short: None,
        dest: "sofa",
        help: "Also save the BRIR as a SOFA file (brir.sofa, SimpleFreeFieldHRIR): the speakers of hrir.wav at their nominal directions, 2 m away, without LFE.",
        kind: CliType::FlagTrue,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--sofa_split_headphone_eq",
        short: None,
        dest: "sofa_split_headphone_eq",
        help: "With --sofa, also save the BRIR without headphone compensation (brir-no-headphone-eq.sofa) and the headphone EQ as a two-track FIR (headphone-eq.wav). Needs headphone compensation.",
        kind: CliType::FlagTrue,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--room_measurement_file",
        short: None,
        dest: "room_measurement_file",
        help: "Room measurements from a REW measurement file (.mdat) or a Dirac Live project (.liveproject) instead of the folder's room-*.wav files.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--room_measurement_map",
        short: None,
        dest: "room_measurement_map",
        help: "Which measurement of --room_measurement_file feeds which speaker and ear position, e.g. \"FL.left=1,FL.right=2\" or \"FL=1@1,FR=2@1\"; empty or \"auto\" assigns them from the measurement and speaker names.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--brir_measurement_file",
        short: None,
        dest: "brir_measurement_file",
        help: "Speaker measurements at both ears from a REW measurement file (.mdat) or a Dirac Live project (.liveproject) instead of the folder's speaker recordings.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--brir_measurement_map",
        short: None,
        dest: "brir_measurement_map",
        help: "Which measurement of --brir_measurement_file feeds which speaker and ear, e.g. \"FL.left=1,FL.right=2\" or \"FL.left=1@1,FL.right=1@2\"; empty or \"auto\" assigns them from the measurement and speaker names.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--brir_recording_file",
        short: None,
        dest: "brir_recording_file",
        help: "Speaker measurements at both ears from one WAV whose sweeps follow in playback order, instead of the folder's speaker recordings.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--brir_recording_speakers",
        short: None,
        dest: "brir_recording_speakers",
        help: "Comma-separated playback order in --brir_recording_file: speaker slot codes, LFE or LFE2 for measured subwoofers, and X for a sweep to skip.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--brir_recording_sweep",
        short: None,
        dest: "brir_recording_sweep",
        help: "WAV of the logarithmic sweep played in --brir_recording_file; when omitted, the job's test signal and folder-recording method are used.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--headphone_measurement_file",
        short: None,
        dest: "headphone_measurement_file",
        help: "Headphone measurement from a REW measurement file (.mdat) or a Dirac Live project (.liveproject) instead of headphones.wav.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--headphone_measurement_map",
        short: None,
        dest: "headphone_measurement_map",
        help: "Which measurement of --headphone_measurement_file is the left earcup at the left ear and which the right earcup at the right ear, e.g. \"left=1,right=2\"; empty or \"auto\" picks them from the measurement names.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--room_tuning2_mode",
        short: None,
        dest: "room_tuning2_mode",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Filter structure and latency of \"tuning2\": zero (PEQ only, no delay), mixed (8 ms, default), linear (28 ms), long (200 ms), or a latency of 30–200 ms.",
    },
    CliOption {
        flag: "--room_tuning2_max_boost",
        short: None,
        dest: "room_tuning2_max_boost",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Largest boost of \"tuning2\" in dB (0–10, default 10).",
    },
    CliOption {
        flag: "--room_tuning2_low",
        short: None,
        dest: "room_tuning2_low",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Lower end of the \"tuning2\" correction band in Hz. The upper end defaults to auto: the Schroeder frequency from --schroeder_freq or --room_volume, at most 500 Hz.",
    },
    CliOption {
        flag: "--room_tuning2_high",
        short: None,
        dest: "room_tuning2_high",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Upper end of the \"tuning2\" correction band in Hz. The upper end defaults to auto: the Schroeder frequency from --schroeder_freq or --room_volume, at most 500 Hz.",
    },
    CliOption {
        flag: "--room_tuning2_mimo",
        short: None,
        dest: "room_tuning2_mimo",
        kind: CliType::Str,
        choices: &["true", "false"],
        default: CliDefault::Suppressed,
        help: "Add MIMO supports: low-frequency copies of each speaker's signal sent to the other speakers to cancel the late bass energy at the ears (default false).",
    },
    CliOption {
        flag: "--room_tuning2_fsiso",
        short: None,
        dest: "room_tuning2_fsiso",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Upper end of the MIMO supports in Hz (50–150, default 150)",
    },
    CliOption {
        flag: "--room_tuning2_mimo_low",
        short: None,
        dest: "room_tuning2_mimo_low",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Lower end of the MIMO supports in Hz, or auto (default).",
    },
    CliOption {
        flag: "--room_range",
        short: None,
        dest: "room_range",
        kind: CliType::Str,
        choices: &["legacy", "modes", "schroeder", "extreme"],
        default: CliDefault::Suppressed,
        help: "Room correction range. \"modes\" corrects room-mode resonances and keeps the bass balance, \"schroeder\" (default) flattens everything up to the Schroeder frequency, \"extreme\" also applies a smoothed tone correction up to 10 kHz, \"legacy\" is the 2.x behaviour.",
    },
    CliOption {
        flag: "--room_volume",
        short: None,
        dest: "room_volume",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Room volume in cubic metres, used to compute the Schroeder frequency. Without it 50 m³ is assumed.",
    },
    CliOption {
        flag: "--schroeder_freq",
        short: None,
        dest: "schroeder_freq",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Schroeder frequency in Hz. Overrides the estimate from the room measurements.",
    },
    CliOption {
        flag: "--room_max_boost",
        short: None,
        dest: "room_max_boost",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Largest boost in dB that room correction may apply with speaker-ear specific room measurements. Default 12.",
    },
    CliOption {
        flag: "--room_mode",
        short: None,
        dest: "room_mode",
        kind: CliType::Str,
        choices: &["eq", "tuning", "tuning2"],
        default: CliDefault::Suppressed,
        help: "Room correction mode. \"eq\" corrects the frequency response at each ear position. \"tuning\" applies, per speaker, the correction a room-correction processor in the speaker feed would have applied during the recording (frequency response, speaker level and timing; the same filter for both ears) and delays every channel by --room_tuning_delay. --room_range and --room_max_boost apply to \"eq\" only. \"tuning2\" applies, per speaker, the room correction of SECS 2 (Speaker Gallery): a PEQ and FIR in front of each speaker that corrects its bass response and part of the room's bass timing, and optionally MIMO supports from the other speakers that cancel the late bass energy at the ears; every channel starts later by the mode's latency.",
    },
    CliOption {
        flag: "--room_tuning_delay",
        short: None,
        dest: "room_tuning_delay",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Common delay: auto (2–10 ms) or 2–20 ms. Default 10. Used only with --room_mode tuning.",
    },
    CliOption {
        flag: "--room_tuning_phase_limit",
        short: None,
        dest: "room_tuning_phase_limit",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Phase correction limit: off, schroeder, full (default), or 300–20000 Hz. Used only with --room_mode tuning.",
    },
    CliOption {
        flag: "--room_tuning_max_boost",
        short: None,
        dest: "room_tuning_max_boost",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Maximum inverse boost, 0–12 dB. Default 6. Used only with --room_mode tuning.",
    },
    CliOption {
        flag: "--room_tuning_curtain",
        short: None,
        dest: "room_tuning_curtain",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Inverse correction curtain, 100–5000 Hz. Default 300. Used only with --room_mode tuning.",
    },
    CliOption {
        flag: "--room_tuning_level_match",
        short: None,
        dest: "room_tuning_level_match",
        kind: CliType::Str,
        choices: &["true", "false"],
        default: CliDefault::Suppressed,
        help: "Match speaker levels: true (default) or false. Used with --room_mode tuning or tuning2.",
    },
    CliOption {
        flag: "--vbass_mode",
        short: None,
        dest: "vbass_mode",
        kind: CliType::Str,
        choices: &["auto", "manual", "legacy"],
        default: CliDefault::Suppressed,
        help: "Virtual bass crossover. \"auto\" (default) finds where the speakers lose bass in the measurements and crosses over one octave above it; \"manual\" uses --vbass_freq (giving --vbass_freq selects manual); \"legacy\" is the 2.x method.",
    },
    CliOption {
        flag: "--vbass_target",
        short: None,
        dest: "vbass_target",
        kind: CliType::Str,
        choices: &["standard", "harman"],
        default: CliDefault::Suppressed,
        help: "Bass target of the virtual bass. \"standard\" (default) keeps the synthesized bass at the level of the response above the crossover and, with room correction, follows the room target; \"harman\" follows the Harman in-room loudspeaker target below 300 Hz instead (not with --vbass_mode legacy).",
    },
    CliOption {
        flag: "--layout_files",
        short: None,
        dest: "layout_files",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Write the BRIR again in the official channel order of an immersive format: \"auto\" (default) writes NHK 22.2, Auro-3D 13.1, DTS:X Pro 30.2, Dolby Atmos 24.1.10, 9.1, 9.1.4 or 9.1.6 when all of its channels are measured, but only the largest complete one of 9.1/9.1.4/9.1.6; \"none\" writes none; a comma-separated list of 22.2, 13.1, 30.2, 24.1.10, 9.1, 9.1.4, 9.1.6 also writes those formats when channels are missing (silent).",
    },
    CliOption {
        flag: "--missing_speakers",
        short: None,
        dest: "missing_speakers",
        kind: CliType::Str,
        choices: &["silent", "neighbor"],
        default: CliDefault::Suppressed,
        help: "How output files handle unmeasured speakers: silent (default) or copy the nearest measured speaker on the same side and layer (neighbor).",
    },
    CliOption {
        flag: "--lfe_mode",
        short: None,
        dest: "lfe_mode",
        kind: CliType::Str,
        choices: &["none", "center", "all"],
        default: CliDefault::Suppressed,
        help: "How layout files fill LFE tracks: none (default), the measured or phantom front center (center), or a 120 Hz low-pass power average of every measured speaker (all).",
    },
    CliOption {
        flag: "--itd_mode",
        short: None,
        dest: "itd_mode",
        kind: CliType::Str,
        choices: &["off", "symmetric", "model"],
        default: CliDefault::Suppressed,
        help: "Interaural time-difference correction: off (default), symmetric, or spherical-head model.",
    },
    CliOption {
        flag: "--head_radius",
        short: None,
        dest: "head_radius",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Head radius in centimetres (5–15); when omitted it is estimated from the measurements.",
    },
    CliOption {
        flag: "--room_tuning2_dip_limit",
        short: None,
        dest: "room_tuning2_dip_limit",
        kind: CliType::Str,
        choices: &["true", "false"],
        default: CliDefault::Suppressed,
        help: "Limit correction of narrow response dips in tuning2 (default false).",
    },
    CliOption {
        flag: "--room_tuning2_low_protect",
        short: None,
        dest: "room_tuning2_low_protect",
        kind: CliType::Str,
        choices: &["true", "false"],
        default: CliDefault::Suppressed,
        help: "Prevent tuning2 from boosting below each speaker's measured low-frequency rolloff (default false).",
    },
    CliOption {
        flag: "--room_tuning2_bands",
        short: None,
        dest: "room_tuning2_bands",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Up to four extra tuning2 correction bands as LO-HI pairs separated by commas.",
    },
    CliOption {
        flag: "--room_tuning2_lf_align",
        short: None,
        dest: "room_tuning2_lf_align",
        kind: CliType::Str,
        choices: &["true", "false"],
        default: CliDefault::Suppressed,
        help: "Align tuning2 low-frequency arrival with the 3–6 kHz arrival (default false).",
    },
    CliOption {
        flag: "--room_tuning2_mode_decay",
        short: None,
        dest: "room_tuning2_mode_decay",
        kind: CliType::Str,
        choices: &["true", "false"],
        default: CliDefault::Suppressed,
        help: "Shorten long room modes with tuning2 decay cuts (default false).",
    },
    CliOption {
        flag: "--room_tuning2_hf_phase",
        short: None,
        dest: "room_tuning2_hf_phase",
        kind: CliType::Str,
        choices: &["true", "false"],
        default: CliDefault::Suppressed,
        help: "Unwind tuning2 FIR phase rotation above the correction band (default false).",
    },
    CliOption {
        flag: "--room_tuning2_high_basis",
        short: None,
        dest: "room_tuning2_high_basis",
        kind: CliType::Str,
        choices: &["strict", "lenient"],
        default: CliDefault::Suppressed,
        help: "Basis for the automatic tuning2 upper limit: strict (default) or lenient.",
    },
    CliOption {
        flag: "--room_tuning2_high_transition",
        short: None,
        dest: "room_tuning2_high_transition",
        kind: CliType::Int,
        choices: &["1", "2", "4"],
        default: CliDefault::Suppressed,
        help: "Transition multiplier above the automatic tuning2 upper limit: 1 (default), 2 or 4.",
    },
    CliOption {
        flag: "--room_tuning2_input_hp",
        short: None,
        dest: "room_tuning2_input_hp",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Common eighth-order input high-pass: off (default) or 10–50 Hz.",
    },
    CliOption {
        flag: "--room_tuning2_mimo_early",
        short: None,
        dest: "room_tuning2_mimo_early",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Suppressed,
        help: "Early window left unchanged by tuning2 MIMO supports in ms (5–60, default 60).",
    },
    CliOption {
        flag: "--room_tuning2_mimo_ear_guard",
        short: None,
        dest: "room_tuning2_mimo_ear_guard",
        kind: CliType::Str,
        choices: &["true", "false"],
        default: CliDefault::Suppressed,
        help: "Judge tuning2 MIMO guard changes separately at each ear (default false).",
    },
];

pub const OPTIONS: &[CliOption] = &[
    CliOption {
        flag: "--version",
        short: Some('V'),
        dest: "version",
        help: "show program's version number and exit",
        kind: CliType::FlagTrue,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--info",
        short: None,
        dest: "info",
        help: "Print diagnostic information (version, Python, OS, etc.) and exit.",
        kind: CliType::FlagTrue,
        choices: &[],
        default: CliDefault::Bool(false),
    },
    CliOption {
        flag: "--dir_path",
        short: None,
        dest: "dir_path",
        help: "Path to directory for recordings and outputs.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Null,
    },
    CliOption {
        flag: "--test_signal",
        short: None,
        dest: "test_signal",
        help: "Test signal source. Defaults to automatic detection: <dir>/test.wav if present, otherwise the sweep parameters are recovered from the recordings themselves (falling back to the bundled default sweep). Accepts a path to a sine sweep WAV file, the literal \"auto\", \"generate:<duration>s@<fs>\" (e.g. \"generate:6.15s@48000\") to construct the sweep from parameters, or a predefined name/number: \"default\"/\"1\", \"sweep\"/\"2\", \"stereo\"/\"3\" (FL,FR), \"mono-left\"/\"4\" (FL mono), \"left\"/\"5\" (FL stereo), \"right\"/\"6\" (FR stereo).",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--room_target",
        short: None,
        dest: "room_target",
        help: "Path to room target response AutoEQ style CSV file.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--room_mic_calibration",
        short: None,
        dest: "room_mic_calibration",
        help: "Path to room measurement microphone calibration file.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--headphone_compensation_file",
        short: None,
        dest: "headphone_compensation_file",
        help: "Path to the headphone compensation WAV file. Defaults to \"headphones.wav\" in dir_path.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Null,
    },
    CliOption {
        flag: "--fs",
        short: None,
        dest: "fs",
        help: "Output sampling rate in Hertz.",
        kind: CliType::Int,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--plot",
        short: None,
        dest: "plot",
        help: "Plot graphs for debugging.",
        kind: CliType::FlagTrue,
        choices: &[],
        default: CliDefault::Bool(false),
    },
    CliOption {
        flag: "--interactive_plots",
        short: None,
        dest: "interactive_plots",
        help: "Generate interactive Bokeh plots in HTML files.",
        kind: CliType::FlagTrue,
        choices: &[],
        default: CliDefault::Bool(false),
    },
    CliOption {
        flag: "--channel_balance",
        short: None,
        dest: "channel_balance",
        help: "Channel balance correction by equalizing left and right ear results to the same level or frequency response. \"trend\" equalizes right side by the difference trend of right and left side. \"left\" equalizes right side to left side fr, \"right\" equalizes left side to right side fr, \"avg\" equalizes both to the average fr, \"min\" equalizes both to the minimum of left and right side frs. Number values will boost or attenuate right side relative to left side by the number of dBs. \"mids\" is the same as the numerical values but guesses the value automatically from mid frequency levels.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--decay",
        short: None,
        dest: "decay",
        help: "Target decay time in milliseconds to reach -60 dB. When the natural decay time is longer than the target decay time, a downward slope will be applied to decay tail. Decay cannot be increased with this. By default no decay time adjustment is done. A comma separated list of channel name and  reverberation time pairs, separated by a colon. If only a single numeric value is given, it is used for all channels. When some channel names are give but not all, the missing channels are not affected. For example \"--decay=300\" or \"--decay=FL:500,FC:100,FR:500,SR:700,BR:700,BL:700,SL:700\" or \"--decay=FC:100\".",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--target_level",
        short: None,
        dest: "target_level",
        help: "Target average gain level for left and right channels. This will sum together all left side impulse responses and right side impulse responses respectively and take the average gain from mid frequencies. The averaged level is then normalized to the given target level. This makes it possible to compare HRIRs with somewhat similar loudness levels. This should be negative in most cases to avoid clipping.",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--fr_combination_method",
        short: None,
        dest: "fr_combination_method",
        help: "Method for combining frequency responses of generic room measurements if there are more than one tracks in the file. \"average\" will simply average the frequencyresponses. \"conservative\" will take the minimum absolute value for each frequency but only if the values in all the measurements are positive or negative at the same time.",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Str("average"),
    },
    CliOption {
        flag: "--specific_limit",
        short: None,
        dest: "specific_limit",
        help: "Upper limit for room equalization with speaker-ear specific room measurements. Equalization will drop down to 0 dB at this frequency in the leading octave. 0 disables limit. Used only with --room_range legacy.",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Int(400),
    },
    CliOption {
        flag: "--generic_limit",
        short: None,
        dest: "generic_limit",
        help: "Upper limit for room equalization with generic room measurements. Equalization will drop down to 0 dB at this frequency in the leading octave. 0 disables limit. Used only with --room_range legacy.",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Int(300),
    },
    CliOption {
        flag: "--tilt",
        short: None,
        dest: "tilt",
        help: "Target tilt in dB/octave. Positive value (upwards slope) will result in brighter frequency response and negative value (downwards slope) will result in darker frequency response. 1 dB/octave will produce nearly 10 dB difference in desired value between 20 Hz and 20 kHz. Tilt is applied with bass boost and both will affect the bass gain.",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Suppressed,
    },
    CliOption {
        flag: "--no_room_correction",
        short: None,
        dest: "do_room_correction",
        help: "Skip room correction.",
        kind: CliType::FlagFalse,
        choices: &[],
        default: CliDefault::Bool(true),
    },
    CliOption {
        flag: "--no_headphone_compensation",
        short: None,
        dest: "do_headphone_compensation",
        help: "Skip headphone compensation.",
        kind: CliType::FlagFalse,
        choices: &[],
        default: CliDefault::Bool(true),
    },
    CliOption {
        flag: "--no_equalization",
        short: None,
        dest: "do_equalization",
        help: "Skip equalization.",
        kind: CliType::FlagFalse,
        choices: &[],
        default: CliDefault::Bool(true),
    },
    CliOption {
        flag: "--remove_silent_channels",
        short: None,
        dest: "remove_silent_channels",
        help: "Remove all zero channels from combined BRIRs, including gaps. WARNING: changes channel positions and can break HeSuVi compatibility. Default: disabled.",
        kind: CliType::FlagTrue,
        choices: &[],
        default: CliDefault::Bool(false),
    },
    CliOption {
        flag: "--c",
        short: None,
        dest: "head_ms",
        help: "Head room in milliseconds for cropping impulse response heads. Default is 1.0 (ms).",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Float(1.0),
    },
    CliOption {
        flag: "--jamesdsp",
        short: None,
        dest: "jamesdsp",
        help: "Generate true stereo IR file (jamesdsp.wav) for JamesDSP from FL/FR channels.",
        kind: CliType::FlagTrue,
        choices: &[],
        default: CliDefault::Bool(false),
    },
    CliOption {
        flag: "--hangloose",
        short: None,
        dest: "hangloose",
        help: "Generate separate stereo IR for each channel for Hangloose Convolver.",
        kind: CliType::FlagTrue,
        choices: &[],
        default: CliDefault::Bool(false),
    },
    CliOption {
        flag: "--microphone_deviation_correction",
        short: None,
        dest: "microphone_deviation_correction",
        help: "Enable v4.0 interaural microphone mismatch correction (direction-independent left/right level mismatch from mic placement/sensitivity). Skipped automatically when headphone compensation is enabled, since the mic response already cancels there.",
        kind: CliType::FlagTrue,
        choices: &[],
        default: CliDefault::Bool(false),
    },
    CliOption {
        flag: "--mic_deviation_strength",
        short: None,
        dest: "mic_deviation_strength",
        help: "Microphone deviation correction strength (0.0-1.0). 0.0 = no correction, 1.0 = full correction. Default is 0.7.",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Float(0.7),
    },
    CliOption {
        flag: "--mic_deviation_debug_plots",
        short: None,
        dest: "mic_deviation_debug_plots",
        help: "Save debug plots for microphone deviation correction. (Default: disabled)",
        kind: CliType::FlagTrue,
        choices: &[],
        default: CliDefault::Bool(false),
    },
    CliOption {
        flag: "--output_truehd_layouts",
        short: None,
        dest: "output_truehd_layouts",
        help: "Generate TrueHD layouts.",
        kind: CliType::FlagTrue,
        choices: &[],
        default: CliDefault::Bool(false),
    },
    CliOption {
        flag: "--vbass",
        short: None,
        dest: "vbass",
        help: "Enable virtual bass synthesis.",
        kind: CliType::FlagTrue,
        choices: &[],
        default: CliDefault::Bool(false),
    },
    CliOption {
        flag: "--vbass_freq",
        short: None,
        dest: "vbass_freq",
        help: "Virtual bass crossover frequency in Hz (default: 250).",
        kind: CliType::Int,
        choices: &[],
        default: CliDefault::Int(250),
    },
    CliOption {
        flag: "--vbass_hp",
        short: None,
        dest: "vbass_hp",
        help: "Virtual bass sub-bass high-pass frequency in Hz (default: 15.0).",
        kind: CliType::Float,
        choices: &[],
        default: CliDefault::Float(15.0),
    },
    CliOption {
        flag: "--vbass_polarity",
        short: None,
        dest: "vbass_polarity",
        help: "Virtual bass polarity handling (default: auto).",
        kind: CliType::Str,
        choices: &["auto", "normal", "invert"],
        default: CliDefault::Str("auto"),
    },
    CliOption {
        flag: "--bass_boost",
        short: None,
        dest: "bass_boost",
        help: "Bass boost shelf. Sub-bass frequencies will be boosted by this amount. Can be either a single value for a gain in dB or a comma separated list of three values for parameters of a low shelf filter, where the first is gain in dB, second is center frequency (Fc) in Hz and the last is quality (Q). When only a single value (gain) is given, default values for Fc and Q are used which are 105 Hz and 0.76, respectively. For example \"--bass_boost=6\" or \"--bass_boost=6,150,0.69\".",
        kind: CliType::Str,
        choices: &[],
        default: CliDefault::Suppressed,
    },
];
