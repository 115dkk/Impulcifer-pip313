//! Measure how much the shared head crop changes the pre-peak bass response.
use crate::{
    DspError, fft,
    hrir::{Hrir, crop_anchor, head_samples},
    windows,
};
use serde::Serialize;

pub const LOOKBACK_MS: f64 = 50.0;
pub const TAIL_MS: f64 = 500.0;
pub const THRESHOLD_DB: f64 = 0.5;
/// The floor of a band's change: a band the crop removes entirely reads -120 dB.
pub const MIN_DB: f64 = -120.0;
pub const CANDIDATES_MS: [f64; 11] = [2.0, 3.0, 5.0, 7.5, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadMode {
    Warn,
    Extend,
}
impl HeadMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "warn" => Some(Self::Warn),
            "extend" => Some(Self::Extend),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warn => "warn",
            Self::Extend => "extend",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EarLoss {
    /// Signed change (cropped minus uncropped) in the most affected band.
    pub db: f64,
    pub hz: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SpeakerLoss {
    pub speaker: String,
    pub left: EarLoss,
    pub right: EarLoss,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LowEndReport {
    pub mode: String,
    pub requested_head_ms: f64,
    pub effective_head_ms: f64,
    pub threshold_db: f64,
    /// Per-ear changes and maximum absolute change at the requested head.
    pub speakers: Vec<SpeakerLoss>,
    pub worst_db: f64,
    pub exceeded: bool,
    pub suggested_head_ms: Option<f64>,
    pub residual_db: f64,
}

// Exact centres 1000 * 2^(k/3) in [40, 1000] Hz: k = -13..=0 (-14 is 39.37 Hz).
const BANDS: usize = 14;
fn centre(i: usize) -> f64 {
    1000.0 * 2.0_f64.powf((i as f64 - 13.0) / 3.0)
}

fn powers(mut samples: Vec<f64>, fs: u32) -> [f64; BANDS] {
    let n = samples.len().max(65_536).next_power_of_two();
    samples.resize(n, 0.0);
    let spectrum = fft::rfft_owned(samples);
    let bin = |hz: f64| ((hz * n as f64 / f64::from(fs)).ceil() as usize).min(spectrum.len());
    let half = 2.0_f64.powf(1.0 / 6.0);
    std::array::from_fn(|i| {
        let hz = centre(i);
        let band = &spectrum[bin(hz / half)..bin(hz * half)];
        if band.is_empty() {
            return 0.0;
        }
        band.iter().map(|x| x.norm_sqr()).sum::<f64>() / band.len() as f64
    })
}

/// Reuse the uncropped spectrum and the original time origin for every candidate.
struct Reference<'a> {
    segment: &'a [f64],
    start: usize,
    anchor: usize,
    pair_len: usize,
    fs: u32,
    power: [f64; BANDS],
}
impl<'a> Reference<'a> {
    fn new(ir: &'a [f64], fs: u32, peak: usize, delay: usize, pair_len: usize) -> Self {
        let samples = |ms: f64| (ms * f64::from(fs) / 1000.0).round() as usize;
        let anchor = peak.saturating_sub(delay);
        let start = anchor.saturating_sub(samples(LOOKBACK_MS)).min(ir.len());
        let end = peak.saturating_add(samples(TAIL_MS)).min(ir.len());
        let segment = &ir[start..end];
        Self {
            segment,
            start,
            anchor,
            pair_len,
            fs,
            power: powers(segment.to_vec(), fs),
        }
    }

    fn loss(&self, head: usize) -> EarLoss {
        let mut cropped = self.segment.to_vec();
        let start = self.anchor.saturating_sub(head);
        let zeros = start.saturating_sub(self.start).min(cropped.len());
        cropped[..zeros].fill(0.0);
        // For a requested head longer than the lookback, the fade may have
        // started before this segment. Match crop_heads' two-ear length check.
        if head > 0 && self.pair_len.saturating_sub(start) >= head {
            let window = windows::hann(head * 2, true);
            let offset = self.start.saturating_sub(start).min(head);
            for (x, gain) in cropped[zeros..].iter_mut().zip(&window[offset..head]) {
                *x *= gain;
            }
        }
        let mut worst = EarLoss { db: 0.0, hz: 0.0 };
        for (i, power) in powers(cropped, self.fs).into_iter().enumerate() {
            if self.power[i] == 0.0 {
                continue;
            }
            // A band the crop silences entirely stays a finite number (JSON has no
            // infinity, and the screen and README print every value).
            let db = (10.0 * (power / self.power[i]).log10()).max(MIN_DB);
            if worst.hz == 0.0 || db.abs() > worst.db.abs() {
                worst = EarLoss { db, hz: centre(i) };
            }
        }
        worst
    }
}

/// `peak` is the earlier peak of the pair; `speaker_delay` and `head` are samples.
pub fn ear_loss(ir: &[f64], fs: u32, peak: usize, speaker_delay: usize, head: usize) -> EarLoss {
    Reference::new(ir, fs, peak, speaker_delay, ir.len()).loss(head)
}

pub fn assess(
    hrir: &Hrir,
    requested_head_ms: f64,
    mode: HeadMode,
) -> Result<LowEndReport, DspError> {
    let head = head_samples(requested_head_ms, hrir.fs)?;
    let mut speakers = Vec::new();
    let mut ears = Vec::new();
    let mut worst_db = 0.0_f64;
    for pair in &hrir.speakers {
        let (Some(left), Some(right)) = (&pair.left, &pair.right) else {
            continue;
        };
        let (peak, delay) = crop_anchor(&pair.speaker, left, right, hrir.fs, true)?;
        let len = left.len().min(right.len());
        let left = Reference::new(&left.data, hrir.fs, peak, delay, len);
        let right = Reference::new(&right.data, hrir.fs, peak, delay, len);
        let loss = SpeakerLoss {
            speaker: pair.speaker.clone(),
            left: left.loss(head),
            right: right.loss(head),
        };
        worst_db = worst_db.max(loss.left.db.abs()).max(loss.right.db.abs());
        speakers.push(loss);
        ears.extend([left, right]);
    }
    let exceeded = worst_db > THRESHOLD_DB;
    let mut effective_head_ms = requested_head_ms;
    let mut suggested_head_ms = None;
    let mut residual_db = worst_db;
    if exceeded {
        for ms in CANDIDATES_MS
            .into_iter()
            .filter(|ms| *ms > requested_head_ms)
        {
            let head = head_samples(ms, hrir.fs)?;
            let mut worst = 0.0_f64;
            for ear in &ears {
                worst = worst.max(ear.loss(head).db.abs());
                // A single ear can rule out a candidate. At the cap we still
                // need the exact residual even when no candidate fits.
                if worst > THRESHOLD_DB && ms < LOOKBACK_MS {
                    break;
                }
            }
            if worst <= THRESHOLD_DB {
                suggested_head_ms = Some(ms);
            }
            if suggested_head_ms.is_some() || ms == LOOKBACK_MS {
                if mode == HeadMode::Extend {
                    effective_head_ms = ms;
                    residual_db = worst;
                }
                break;
            }
        }
    }
    Ok(LowEndReport {
        mode: mode.as_str().into(),
        requested_head_ms,
        effective_head_ms,
        threshold_db: THRESHOLD_DB,
        speakers,
        worst_db,
        exceeded,
        suggested_head_ms,
        residual_db,
    })
}
