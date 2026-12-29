//! Custom EQ slots of a BRIR request and the read-only `inspect_eq` preview.
//!
//! There are three slots, the file for both ears (`eq`), the left-ear file
//! (`eq-left`) and the right-ear file (`eq-right`). Each slot follows the
//! measurement folder (`<base>.csv`, else `<base>.txt`), names a file anywhere,
//! or is off. A named file is read where it is; nothing is copied into the
//! measurement folder.
use super::discovery::EqDiscovery;
use super::inputs::{EqFileLoader, decode_text};
use crate::args::invalid;
use impulcifer_dsp::fr::{FrequencyResponse, generate_frequencies};
use impulcifer_dsp::stages::eq_files::{
    EqApoLogReport, finalize_eq, looks_like_eqapo_config, read_eq_settings, select_eq_pair,
};
use impulcifer_types::{error::ServiceError, ipc::ErrorCode};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EqSlot {
    Both,
    Left,
    Right,
}

/// Request field, folder base name and slot, in UI order.
pub(crate) const SLOTS: [(&str, &str, EqSlot); 3] = [
    ("eq_file", "eq", EqSlot::Both),
    ("eq_left_file", "eq-left", EqSlot::Left),
    ("eq_right_file", "eq-right", EqSlot::Right),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub enum EqChoice {
    /// `<base>.csv`, else `<base>.txt`, in the measurement folder.
    #[default]
    Folder,
    File(PathBuf),
    Off,
}

impl EqChoice {
    /// A blank path follows the folder; any other must name a file, looked up
    /// from the measurement folder when relative.
    fn resolved(self, field: &str, dir: &Path) -> Result<Self, ServiceError> {
        let Self::File(file) = self else {
            return Ok(self);
        };
        let text = file.to_string_lossy();
        let text = text.trim();
        if text.is_empty() {
            return Ok(Self::Folder);
        }
        let path = dir.join(text);
        if !path.is_file() {
            return Err(ServiceError::new(
                ErrorCode::FileNotFound,
                "Custom EQ file does not exist.",
                json!({"field":field,"path":text}),
                false,
            ));
        }
        Ok(Self::File(std::path::absolute(&path).unwrap_or(path)))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EqChoices {
    pub both: EqChoice,
    pub left: EqChoice,
    pub right: EqChoice,
}

impl EqChoices {
    /// `eq_file`, `eq_left_file` and `eq_right_file` of a request. Absent, null
    /// or an empty string follows the folder, `false` turns the slot off, and a
    /// path (absolute, or relative to the measurement folder) must name a file.
    pub(crate) fn from_request(
        object: &Map<String, Value>,
        dir: &Path,
    ) -> Result<Self, ServiceError> {
        let mut choices = [EqChoice::Folder, EqChoice::Folder, EqChoice::Folder];
        for ((field, _, _), choice) in SLOTS.iter().zip(&mut choices) {
            *choice = match object.get(*field) {
                None | Some(Value::Null) => EqChoice::Folder,
                Some(Value::Bool(false)) => EqChoice::Off,
                Some(Value::String(text)) => {
                    EqChoice::File(PathBuf::from(text)).resolved(field, dir)?
                }
                Some(_) => {
                    return Err(invalid(format!(
                        "{field} must be a file path, null (use the folder) or false (off)."
                    )));
                }
            };
        }
        let [both, left, right] = choices;
        Ok(Self { both, left, right })
    }

    /// The same rules for choices made in Rust.
    pub(crate) fn resolved(self, dir: &Path) -> Result<Self, ServiceError> {
        Ok(Self {
            both: self.both.resolved(SLOTS[0].0, dir)?,
            left: self.left.resolved(SLOTS[1].0, dir)?,
            right: self.right.resolved(SLOTS[2].0, dir)?,
        })
    }

    fn slots(&self) -> [&EqChoice; 3] {
        [&self.both, &self.left, &self.right]
    }

    /// Replace the folder discovery of every slot that is not `Folder`.
    pub fn apply(&self, found: &mut EqDiscovery) {
        for (choice, slot) in
            self.slots()
                .into_iter()
                .zip([&mut found.common, &mut found.left, &mut found.right])
        {
            match choice {
                EqChoice::Folder => {}
                EqChoice::File(path) => *slot = Some(path.clone()),
                EqChoice::Off => *slot = None,
            }
        }
    }
}

/// Folder candidates in priority order; the pipeline takes the first that exists.
fn folder_candidates(dir: &Path, base: &str) -> Vec<PathBuf> {
    [format!("{base}.csv"), format!("{base}.txt")]
        .into_iter()
        .map(|name| dir.join(name))
        .filter(|path| path.is_file())
        .collect()
}

struct Parsed {
    left: FrequencyResponse,
    right: Option<FrequencyResponse>,
    report: Option<EqApoLogReport>,
    format: EqFormat,
}

fn parse(path: &Path, fs: u32) -> Result<Parsed, String> {
    let text = decode_text(&std::fs::read(path).map_err(|e| e.to_string())?);
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let eqapo = looks_like_eqapo_config(&text);
    let frequency = generate_frequencies(10.0, f64::from(fs) / 2.0, 1.01);
    let (left, right, report) = read_eq_settings(
        name,
        &text,
        fs,
        &frequency,
        path.parent(),
        &mut EqFileLoader,
    )
    .map_err(|e| e.to_string())?;
    let format = if eqapo {
        EqFormat::EqApo
    } else if left.error.is_empty() && left.raw.is_empty() {
        return Err("no gain or error column".into());
    } else {
        EqFormat::Csv
    };
    Ok(Parsed {
        left,
        right,
        report,
        format,
    })
}

/// Gain the equalize stage applies before smoothing: the negated error.
fn preview(fr: &FrequencyResponse, grid: &[f64]) -> Option<Vec<f64>> {
    if fr.error.is_empty() || fr.error.len() != fr.frequency.len() {
        return None;
    }
    let (f, e) = (&fr.frequency, &fr.error);
    let points = grid
        .iter()
        .map(|&x| {
            let i = f.partition_point(|&v| v < x);
            let gain = if i == 0 {
                -e[0]
            } else if i >= f.len() {
                -e[f.len() - 1]
            } else {
                let t = (x.ln() - f[i - 1].ln()) / (f[i].ln() - f[i - 1].ln());
                -(e[i - 1] + t * (e[i] - e[i - 1]))
            };
            (gain * 100.0).round() / 100.0
        })
        .collect();
    Some(points)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EqSource {
    Folder,
    File,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EqFormat {
    EqApo,
    Csv,
}

/// Whether a file holds one curve for both ears or one per ear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EqChannels {
    Split,
    Both,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EqApoSummary {
    pub preamp_db: [f64; 2],
    pub applied: usize,
    pub bypassed: usize,
    pub skipped: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EqSlotReport {
    pub slot: EqSlot,
    pub source: EqSource,
    pub path: Option<String>,
    pub name: Option<String>,
    pub folder_default: String,
    /// Folder files the found one takes precedence over.
    pub ignored: Vec<String>,
    pub format: Option<EqFormat>,
    pub channels: Option<EqChannels>,
    /// Why the file cannot be used, in English.
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eqapo: Option<EqApoSummary>,
}

/// The slot that feeds an ear and which channel of its file (`Both` for a file
/// that holds one curve).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct EqFeed {
    pub slot: EqSlot,
    pub channel: EqSlot,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EqEars {
    pub left: Option<EqFeed>,
    pub right: Option<EqFeed>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EqCurves {
    pub frequency: Vec<f64>,
    pub left: Option<Vec<f64>>,
    pub right: Option<Vec<f64>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EqInspection {
    pub slots: Vec<EqSlotReport>,
    pub blocked: bool,
    pub ears: EqEars,
    pub curves: EqCurves,
}

pub(crate) fn inspect_request(request: &Value) -> Result<EqInspection, ServiceError> {
    let object = request
        .as_object()
        .ok_or_else(|| invalid("EQ request must be an object."))?;
    let dir = super::validation::measurement_dir(
        object.get("dir_path").and_then(Value::as_str).unwrap_or(""),
    )?;
    let choices = EqChoices::from_request(object, Path::new(dir))?;
    Ok(inspect(Path::new(dir), &choices))
}

/// `inspect_eq`: what each slot resolves to, which file feeds which ear, and
/// the resulting per-ear curves on a 1/12-octave grid (20 Hz to 20 kHz) for a
/// 48 kHz project. Unreadable files are reported per slot, never as a failure;
/// `blocked` is then true and the per-ear result is left empty. The choices are
/// already resolved.
pub(crate) fn inspect(dir: &Path, choices: &EqChoices) -> EqInspection {
    let fs = 48_000;
    let mut slots = Vec::new();
    let mut parsed: [Option<Parsed>; 3] = [None, None, None];
    for (((_, base, slot), choice), slot_parsed) in
        SLOTS.iter().zip(choices.slots()).zip(&mut parsed)
    {
        let candidates = folder_candidates(dir, base);
        let (source, path) = match choice {
            EqChoice::Folder => (EqSource::Folder, candidates.first().cloned()),
            EqChoice::File(path) => (EqSource::File, Some(path.clone())),
            EqChoice::Off => (EqSource::Off, None),
        };
        let ignored: Vec<_> = match choice {
            EqChoice::Folder => candidates
                .iter()
                .skip(1)
                .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .collect(),
            _ => Vec::new(),
        };
        let mut entry = EqSlotReport {
            slot: *slot,
            source,
            path: path
                .as_ref()
                .map(|p| crate::plain_path(p).to_string_lossy().into_owned()),
            name: path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned()),
            folder_default: format!("{base}.csv"),
            ignored,
            format: None,
            channels: None,
            error: None,
            eqapo: None,
        };
        if let Some(path) = &path {
            match parse(path, fs) {
                Ok(p) => {
                    entry.format = Some(p.format);
                    entry.channels = Some(if p.right.is_some() {
                        EqChannels::Split
                    } else {
                        EqChannels::Both
                    });
                    entry.eqapo = p.report.as_ref().map(|report| EqApoSummary {
                        preamp_db: [report.preamp_left, report.preamp_right],
                        applied: report.applied.len(),
                        bypassed: report.bypassed.len(),
                        skipped: report.skipped_count,
                    });
                    *slot_parsed = Some(p);
                }
                Err(message) => entry.error = Some(message),
            }
        }
        slots.push(entry);
    }
    // A slot whose file cannot be read stops the BRIR job, so there is no
    // honest per-ear result to show until it is fixed or switched off.
    let blocked = slots.iter().any(|slot| slot.error.is_some());
    let [both, left, right] = parsed;
    // Which slot (and which channel of a split file) feeds each ear; mirrors
    // inputs.rs: eq-left takes a file's left curve, eq-right a split file's
    // right curve or its only one, and eq covers whatever is left.
    let feed = |slot, p: &Parsed, split| EqFeed {
        slot,
        channel: if p.right.is_some() {
            split
        } else {
            EqSlot::Both
        },
    };
    let left_source = if left.is_some() {
        Some(EqFeed {
            slot: EqSlot::Left,
            channel: EqSlot::Left,
        })
    } else {
        both.as_ref().map(|p| feed(EqSlot::Both, p, EqSlot::Left))
    };
    let right_source = right
        .as_ref()
        .map(|p| feed(EqSlot::Right, p, EqSlot::Right))
        .or_else(|| both.as_ref().map(|p| feed(EqSlot::Both, p, EqSlot::Right)));
    let (both_left, both_right) = match both {
        Some(p) => (Some(p.left), p.right),
        None => (None, None),
    };
    let (eq_left, eq_right) = select_eq_pair(
        both_left,
        both_right,
        left.map(|p| p.left),
        right.map(|p| p.right.unwrap_or(p.left)),
    );
    let grid: Vec<f64> = (0..=120)
        .map(|i| 20.0 * 2f64.powf(f64::from(i) / 12.0))
        .take_while(|f| *f <= 20_000.0 * 1.0001)
        .collect();
    let (curve_left, curve_right) = match finalize_eq(eq_left, eq_right, fs) {
        Ok((l, r)) => (
            l.as_ref().and_then(|fr| preview(fr, &grid)),
            r.as_ref().and_then(|fr| preview(fr, &grid)),
        ),
        Err(_) => (None, None),
    };
    let (left_source, right_source, curve_left, curve_right) = if blocked {
        (None, None, None, None)
    } else {
        (left_source, right_source, curve_left, curve_right)
    };
    EqInspection {
        slots,
        blocked,
        ears: EqEars {
            left: left_source,
            right: right_source,
        },
        curves: EqCurves {
            frequency: grid,
            left: curve_left,
            right: curve_right,
        },
    }
}
