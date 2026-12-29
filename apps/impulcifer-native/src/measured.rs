//! What the person says about measurements that carry no names of their own: which
//! response of a REW or Dirac Live file belongs to which ear, and in which order
//! the speakers stand in one long recording. No screen here, only the rules.

use crate::desk::{
    EarSide, ExternalFormat, MeasuredResponse, MeasurementFile, Purpose, SLOTS, SweepLocations,
};
use crate::problem::Sentence;

/// The speakers a measurement can belong to. Headphones know only the two ears.
pub fn speaker_codes() -> impl Iterator<Item = &'static str> {
    SLOTS.iter().map(|slot| slot.code).chain(SUBWOOFERS)
}

const SUBWOOFERS: [&str; 2] = ["LFE", "LFE2"];

// ---- A measurement file

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ears {
    Both,
    Left,
    Right,
}

impl Ears {
    pub fn has(self, side: EarSide) -> bool {
        match self {
            Self::Both => true,
            Self::Left => side == EarSide::Left,
            Self::Right => side == EarSide::Right,
        }
    }
}

/// One line of the assignment: a measurement of a REW file, or a loudspeaker of a
/// Dirac Live project, which was measured at every position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    /// None leaves it out.
    pub speaker: Option<&'static str>,
    pub ears: Ears,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assigned {
    pub rows: Vec<Row>,
    /// Dirac Live: the positions the left and the right ear were measured at.
    pub positions: [usize; 2],
    /// Headphones: the measurements of the left and the right cup.
    pub cups: [Option<String>; 2],
}

/// Measurements that hold an impulse response.
pub fn usable(file: &MeasurementFile) -> impl Iterator<Item = &MeasuredResponse> {
    file.measurements
        .iter()
        .filter(|measurement| measurement.skipped.is_none())
}

fn at(speaker: &str, position: usize) -> String {
    format!("{speaker}@{position}")
}

impl Assigned {
    /// What the service has made of the names in the file.
    pub fn automatic(file: &MeasurementFile) -> Self {
        let dirac = file.format == ExternalFormat::Dirac;
        let first = file.positions.first().copied().unwrap_or(1);
        let second = file.positions.get(1).copied().unwrap_or(first);
        let mut assigned = Self {
            rows: Vec::new(),
            positions: match file.purpose {
                Purpose::Room => [first, first],
                // The two ears stand at two places.
                _ => [first, second],
            },
            cups: [None, None],
        };
        let of = |side: EarSide| {
            let mut mapping = file.mapping.iter();
            mapping.find(move |entry| entry.side == side)
        };
        if file.purpose == Purpose::Headphones {
            assigned.cups =
                [EarSide::Left, EarSide::Right].map(|side| of(side).map(|entry| entry.id.clone()));
            return assigned;
        }
        if dirac {
            for (position, side) in [EarSide::Left, EarSide::Right].into_iter().enumerate() {
                let given = of(side).and_then(|entry| entry.id.split_once('@')?.1.parse().ok());
                assigned.positions[position] = given.unwrap_or(assigned.positions[position]);
            }
            assigned.rows = file
                .speakers
                .iter()
                .map(|speaker| {
                    let id = speaker.index.to_string();
                    let mut mapping = file.mapping.iter();
                    let entry = mapping
                        .find(|entry| entry.id.split_once('@').is_some_and(|(name, _)| name == id));
                    Row {
                        speaker: entry.map(|entry| entry.slot),
                        ears: Ears::Both,
                        id,
                    }
                })
                .collect();
            return assigned;
        }
        assigned.rows = usable(file)
            .map(|measurement| {
                let mut entries = file.mapping.iter().filter(|e| e.id == measurement.id);
                let entry = entries.next();
                let ears = match (entry, entries.next()) {
                    (Some(_), Some(_)) => Ears::Both,
                    (Some(entry), None) if entry.side == EarSide::Right => Ears::Right,
                    (Some(_), None) => Ears::Left,
                    // A room measurement stands for both ears, one in the ear for one.
                    (None, _) if file.purpose == Purpose::Room => Ears::Both,
                    (None, _) => Ears::Left,
                };
                Row {
                    id: measurement.id.clone(),
                    speaker: entry.map(|entry| entry.slot),
                    ears,
                }
            })
            .collect();
        assigned
    }

    /// The assignment as the service reads it.
    pub fn map(&self, file: &MeasurementFile) -> String {
        if file.purpose == Purpose::Headphones {
            let cups = ["left", "right"].into_iter().zip(&self.cups);
            let cups = cups.filter_map(|(side, id)| Some(format!("{side}={}", id.as_ref()?)));
            return cups.collect::<Vec<_>>().join(",");
        }
        let used = self.rows.iter().filter_map(|row| Some((row.speaker?, row)));
        let entries = used.map(|(speaker, row)| {
            if file.format == ExternalFormat::Dirac {
                let [left, right] = self.positions.map(|position| at(&row.id, position));
                return if file.purpose == Purpose::Room && left == right {
                    format!("{speaker}={left}")
                } else {
                    format!("{speaker}.left={left},{speaker}.right={right}")
                };
            }
            let id = &row.id;
            match row.ears {
                Ears::Both => format!("{speaker}={id}"),
                Ears::Left => format!("{speaker}.left={id}"),
                Ears::Right => format!("{speaker}.right={id}"),
            }
        });
        entries.collect::<Vec<_>>().join(",")
    }

    /// The speakers that take part, in the order of the file.
    pub fn speakers(&self) -> Vec<&'static str> {
        let mut speakers = Vec::new();
        for speaker in self.rows.iter().filter_map(|row| row.speaker) {
            if !speakers.contains(&speaker) {
                speakers.push(speaker);
            }
        }
        speakers
    }

    /// What keeps a job from using the file like this.
    pub fn problem(&self, file: &MeasurementFile) -> Option<Sentence> {
        let named = |key, speakers: Vec<&str>| {
            (!speakers.is_empty()).then(|| Sentence::new(key, &[("speakers", speakers.join(", "))]))
        };
        if file.purpose == Purpose::Headphones {
            return match &self.cups {
                [Some(left), Some(right)] if left == right => {
                    Some(Sentence::plain("headphone_file_same"))
                }
                [Some(_), Some(_)] => None,
                _ => Some(Sentence::plain("headphone_file_incomplete")),
            };
        }
        let speakers = self.speakers();
        if speakers.is_empty() {
            return Some(Sentence::plain("room_file_none_assigned"));
        }
        let heard = |speaker: &str, side| {
            let rows = self.rows.iter();
            rows.filter(|row| row.speaker == Some(speaker) && row.ears.has(side))
                .count()
        };
        let with = |wrong: &dyn Fn(usize, usize) -> bool| -> Vec<&str> {
            let ears = |speaker: &&&str| {
                wrong(
                    heard(speaker, EarSide::Left),
                    heard(speaker, EarSide::Right),
                )
            };
            speakers.iter().filter(ears).copied().collect()
        };
        let twice = with(&|left, right| left > 1 || right > 1);
        if let Some(problem) = named("measurement_twice", twice) {
            return Some(problem);
        }
        if file.format == ExternalFormat::Dirac {
            let missing = |row: &&Row| {
                let mut ids = self.positions.iter().map(|&position| at(&row.id, position));
                ids.any(|id| !usable(file).any(|measurement| measurement.id == id))
            };
            let rows = self.rows.iter().filter(|row| row.speaker.is_some());
            let unmeasured = rows.filter(missing).filter_map(|row| row.speaker).collect();
            if let Some(problem) = named("room_file_not_measured", unmeasured) {
                return Some(problem);
            }
        }
        if file.purpose == Purpose::Room {
            return None;
        }
        if file.format == ExternalFormat::Dirac && file.positions.len() < 2 {
            return Some(Sentence::plain("brir_file_one_position"));
        }
        if file.format == ExternalFormat::Dirac && self.positions[0] == self.positions[1] {
            return Some(Sentence::plain("brir_file_same_position"));
        }
        named(
            "brir_file_incomplete",
            with(&|left, right| left + right < 2),
        )
        .or_else(|| (!speakers.contains(&"FL")).then(|| Sentence::plain("brir_file_needs_fl")))
    }
}

// ---- One long recording

/// The entries of the order of playing, as typed.
pub fn entries(list: &str) -> Vec<String> {
    if list.trim().is_empty() {
        return Vec::new();
    }
    list.split(',')
        .map(|entry| entry.trim().to_owned())
        .collect()
}

/// The first thing that is wrong with an order. An empty one is not wrong yet.
pub fn order_problem(entries: &[String]) -> Option<Sentence> {
    let about = |key, entry: &str| Some(Sentence::new(key, &[("entry", entry.to_owned())]));
    for (at, entry) in entries.iter().enumerate() {
        match entry.as_str() {
            "" => return Some(Sentence::plain("brir_recording_error_empty")),
            "X" => {}
            entry if !speaker_codes().any(|code| code == entry) => {
                return about("brir_recording_error_unknown", entry);
            }
            entry if entries[..at].iter().any(|before| before == entry) => {
                return about("brir_recording_error_duplicate", entry);
            }
            _ => {}
        }
    }
    let front = entries.is_empty() || entries.iter().any(|entry| entry == "FL");
    (!front).then(|| Sentence::plain("brir_recording_error_needs_fl"))
}

/// What the order says, in one line.
pub fn order_summary(entries: &[String]) -> Sentence {
    let skipped = entries.iter().filter(|entry| *entry == "X").count();
    let subwoofers = entries
        .iter()
        .filter(|entry| SUBWOOFERS.contains(&entry.as_str()))
        .count();
    let speakers = entries.len() - skipped - subwoofers;
    Sentence::new(
        "brir_recording_status",
        &[
            ("speakers", speakers.to_string()),
            ("lfe", subwoofers.to_string()),
            ("skipped", skipped.to_string()),
        ],
    )
}

/// The sweeps that were found against the entries listed.
pub fn count_problem(found: &SweepLocations, entries: &[String]) -> Option<Sentence> {
    (found.found > 0 && found.found != entries.len()).then(|| {
        Sentence::new(
            "brir_recording_count_mismatch",
            &[
                ("found", found.found.to_string()),
                ("listed", entries.len().to_string()),
            ],
        )
    })
}
