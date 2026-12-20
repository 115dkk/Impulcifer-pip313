//! Headphone DSP and snapshot-based discovery; core/pipeline_stages.py:353-482.
use crate::{
    DspError,
    fr::{CenterAt, CompensateOptions, FrequencyResponse, magnitude_to_frequency_response},
    hrir::Hrir,
};
use impulcifer_types::constants::HEXADECAGONAL_TRACK_ORDER;
#[derive(Clone, Debug)]
pub struct HeadphoneCompensation {
    pub left: FrequencyResponse,
    pub right: FrequencyResponse,
    pub responses_tracks: Vec<Vec<f64>>,
}
/// Python headphone_compensation, core/pipeline_stages.py:420-438; p10_headphone.
pub fn headphone_compensation(hp: &Hrir) -> Result<HeadphoneCompensation, DspError> {
    let l = hp
        .get("FL")
        .and_then(|s| s.left.as_ref())
        .ok_or_else(|| DspError::InvalidArgument("FL left headphone measurement missing".into()))?;
    let r = hp.get("FR").and_then(|s| s.right.as_ref()).ok_or_else(|| {
        DspError::InvalidArgument("FR right headphone measurement missing".into())
    })?;
    let mut left = magnitude_to_frequency_response("Frequency response", hp.fs, &l.data)?;
    let mut right = magnitude_to_frequency_response("Frequency response", hp.fs, &r.data)?;
    let gain = left.center(CenterAt::Band(100.0, 10000.0))?;
    for v in &mut right.raw {
        *v += gain;
    }
    let zero = FrequencyResponse::constant("zero", Some(left.frequency.clone()), 0.0, 0.0)?;
    left.compensate(&zero, &CompensateOptions::default())?;
    right.compensate(&zero, &CompensateOptions::default())?;
    Ok(HeadphoneCompensation {
        left,
        right,
        responses_tracks: hp.stack_tracks(&HEXADECAGONAL_TRACK_ORDER, false)?,
    })
}
/// Python normpath in headphone_compensation, core/pipeline_stages.py:370; p10_headphone_resolution.
fn normalize(path: &str) -> String {
    let path = path.replace('\\', "/");
    let prefix = if path.starts_with("//") {
        "//"
    } else if path.starts_with('/') {
        "/"
    } else {
        ""
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => (),
            ".." if parts
                .last()
                .is_some_and(|s| *s != ".." && !s.ends_with(':')) =>
            {
                parts.pop();
            }
            ".." if !prefix.is_empty() => (),
            p => parts.push(p),
        }
    }
    let result = format!("{prefix}{}", parts.join("/"));
    if result.is_empty() {
        ".".into()
    } else {
        result
    }
}
/// Python headphone_compensation resolution, core/pipeline_stages.py:369-418;
/// p10_headphone_resolution. The ordered snapshot contains EXISTING entries:
/// files relative to the measurement root or absolute external files; directories
/// explicitly end in '/' and their entries carry that directory prefix. Only
/// directories resolved by the caller's original Python cwd context are marked:
/// Python checks isdir(requested) BEFORE joining the measurement root. The service
/// normalizes this context. No stat/race detection is possible from a snapshot.
/// None/empty selects headphones.wav; directories try four named fallbacks then
/// first case-insensitive .wav in enumeration order. Missing/empty requests fall
/// back to root headphones.wav. Relative results stay relative; external stay absolute.
pub fn resolve_headphone_file(requested: Option<&str>, dir_listing: &[&str]) -> Option<String> {
    let entries: Vec<_> = dir_listing
        .iter()
        .map(|s| (normalize(s), s.ends_with('/') || s.ends_with('\\')))
        .collect();
    let exists = |s: &str| entries.iter().any(|(p, _)| p == s);
    let default = || exists("headphones.wav").then(|| "headphones.wav".into());
    let Some(request) = requested.filter(|s| !s.is_empty()) else {
        return default();
    };
    let request = normalize(request);
    let candidate = if entries.iter().any(|(p, d)| p == &request && *d) {
        let prefix = if request == "." {
            String::new()
        } else {
            format!("{}/", request.trim_end_matches('/'))
        };
        [
            "headphones.wav",
            "headphone.wav",
            "hp.wav",
            "compensation.wav",
        ]
        .iter()
        .map(|n| format!("{prefix}{n}"))
        .find(|p| entries.iter().any(|(e, d)| e == p && !*d))
        .or_else(|| {
            entries
                .iter()
                .find(|(p, _)| {
                    p.strip_prefix(&prefix)
                        .is_some_and(|s| !s.contains('/') && s.to_lowercase().ends_with(".wav"))
                })
                .map(|(p, _)| p.clone())
        })
    } else {
        Some(request)
    };
    candidate.filter(|p| exists(p)).or_else(default)
}

#[derive(Clone, Debug)]
pub struct HeadphoneSpreadBand {
    pub lo_hz: f64,
    pub hi_hz: f64,
    pub left_db: f64,
    pub right_db: f64,
}

#[derive(Clone, Debug)]
pub struct HeadphoneAverage {
    pub compensation: HeadphoneCompensation,
    /// Centred, uncompensated responses on the first recording's grid.
    pub recordings: Vec<(FrequencyResponse, FrequencyResponse)>,
    pub spread: Vec<HeadphoneSpreadBand>,
}

fn centered_recording(hp: &Hrir) -> Result<(FrequencyResponse, FrequencyResponse), DspError> {
    let l = hp
        .get("FL")
        .and_then(|s| s.left.as_ref())
        .ok_or_else(|| DspError::InvalidArgument("FL left headphone measurement missing".into()))?;
    let r = hp.get("FR").and_then(|s| s.right.as_ref()).ok_or_else(|| {
        DspError::InvalidArgument("FR right headphone measurement missing".into())
    })?;
    let mut left = magnitude_to_frequency_response("Frequency response", hp.fs, &l.data)?;
    let mut right = magnitude_to_frequency_response("Frequency response", hp.fs, &r.data)?;
    let gain = left.center(CenterAt::Band(100.0, 10000.0))?;
    for v in &mut right.raw {
        *v += gain;
    }
    Ok((left, right))
}

fn match_grid(fr: &mut FrequencyResponse, grid: &[f64]) -> Result<(), DspError> {
    if fr.frequency != grid {
        fr.interpolate(Some(grid), 1.01, 1, grid[0], grid[grid.len() - 1])?;
    }
    Ok(())
}

/// Average the unsmoothed powers. Only the spread uses fractional-octave smoothing.
fn average_ear<'a>(
    curves: impl ExactSizeIterator<Item = &'a FrequencyResponse>,
    zero: &FrequencyResponse,
) -> Result<(FrequencyResponse, Vec<f64>), DspError> {
    let n = curves.len() as f64;
    let bins = zero.frequency.len();
    let mut power = vec![0.0; bins];
    let mut low = vec![f64::INFINITY; bins];
    let mut high = vec![f64::NEG_INFINITY; bins];
    for fr in curves {
        let mut copy = fr.clone();
        copy.smoothen(1.0 / 24.0, 1.0 / 24.0, 100.0, 10000.0)?;
        for i in 0..bins {
            power[i] += 10.0_f64.powf(fr.raw[i] / 10.0);
            low[i] = low[i].min(copy.smoothed[i]);
            high[i] = high[i].max(copy.smoothed[i]);
        }
    }
    let raw = power.into_iter().map(|p| 10.0 * (p / n).log10()).collect();
    let mut average = FrequencyResponse::new(
        "Frequency response",
        Some(zero.frequency.clone()),
        Some(raw),
    )?;
    average.compensate(zero, &CompensateOptions::default())?;
    let spread = high.into_iter().zip(low).map(|(hi, lo)| hi - lo).collect();
    Ok((average, spread))
}

/// Keep the interaural gain of each wearing while removing its overall volume.
pub fn headphone_compensation_average(hps: &[Hrir]) -> Result<HeadphoneAverage, DspError> {
    if hps.len() < 2 || hps.iter().any(|hp| hp.fs != hps[0].fs) {
        return Err(DspError::InvalidArgument(
            "headphone averaging requires at least two recordings at the same sample rate".into(),
        ));
    }
    let mut recordings = hps
        .iter()
        .map(centered_recording)
        .collect::<Result<Vec<_>, _>>()?;
    let grid = recordings[0].0.frequency.clone();
    for (left, right) in &mut recordings {
        match_grid(left, &grid)?;
        match_grid(right, &grid)?;
    }
    let zero = FrequencyResponse::constant("zero", Some(grid), 0.0, 0.0)?;
    let (left, left_spread) = average_ear(recordings.iter().map(|r| &r.0), &zero)?;
    let (right, right_spread) = average_ear(recordings.iter().map(|r| &r.1), &zero)?;
    let nyquist = f64::from(hps[0].fs) / 2.0;
    let mut spread = Vec::new();
    for &[lo_hz, hi] in [100.0_f64, 3000.0, 5000.0, 8000.0, 12500.0, 20000.0].array_windows() {
        let hi_hz = hi.min(nyquist);
        let start = zero.frequency.partition_point(|f| *f < lo_hz);
        let end = zero.frequency.partition_point(|f| *f < hi_hz);
        if start < end {
            let peak = |values: &[f64]| values[start..end].iter().copied().fold(0.0, f64::max);
            spread.push(HeadphoneSpreadBand {
                lo_hz,
                hi_hz,
                left_db: peak(&left_spread),
                right_db: peak(&right_spread),
            });
        }
    }
    Ok(HeadphoneAverage {
        compensation: HeadphoneCompensation {
            left,
            right,
            responses_tracks: hps[0].stack_tracks(&HEXADECAGONAL_TRACK_ORDER, false)?,
        },
        recordings,
        spread,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{hrir::SpeakerIrs, ir::ImpulseResponse};

    fn take(fs: u32, length: usize, left: f64, right: f64) -> Hrir {
        let impulse = |gain| {
            let mut data = vec![0.0; length];
            data[0] = gain;
            Some(ImpulseResponse {
                data,
                fs,
                recording: None,
            })
        };
        Hrir {
            fs,
            speakers: vec![
                SpeakerIrs {
                    speaker: "FL".into(),
                    left: impulse(left),
                    right: None,
                },
                SpeakerIrs {
                    speaker: "FR".into(),
                    left: None,
                    right: impulse(right),
                },
            ],
        }
    }

    #[test]
    fn headphone_average_removes_volume_and_preserves_ear_balance() {
        let hps = [take(48000, 4096, 1.0, 0.5), take(48000, 4096, 0.1, 0.05)];
        let average = headphone_compensation_average(&hps).unwrap().compensation;
        for hp in &hps {
            let single = headphone_compensation(hp).unwrap();
            for (a, b) in [
                (&average.left, &single.left),
                (&average.right, &single.right),
            ] {
                assert_eq!(a.frequency, b.frequency);
                for (x, y) in a
                    .raw
                    .iter()
                    .chain(&a.error)
                    .zip(b.raw.iter().chain(&b.error))
                {
                    assert!((x - y).abs() < 1e-9);
                }
            }
        }
        assert_eq!(
            average.responses_tracks,
            headphone_compensation(&hps[0]).unwrap().responses_tracks
        );
    }

    #[test]
    fn headphone_average_uses_power_for_a_narrow_dip() {
        let flat = take(48000, 1024, 1.0, 1.0);
        let mut dipped = flat.clone();
        // Subtract a single conjugate pair of FFT bins from the right impulse.
        let data = &mut dipped.speakers[1].right.as_mut().unwrap().data;
        for (i, v) in data.iter_mut().enumerate() {
            *v -= 1.8 / 1024.0 * (std::f64::consts::TAU * i as f64 * 64.0 / 1024.0).cos();
        }
        let single = headphone_compensation(&dipped).unwrap();
        let (bin, &db) = single
            .right
            .raw
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        assert!(db < -5.0);
        let average = headphone_compensation_average(&[flat, dipped]).unwrap();
        let expected = 10.0 * ((1.0 + 10.0_f64.powf(db / 10.0)) / 2.0).log10();
        assert!((average.compensation.right.raw[bin] - expected).abs() < 1e-9);
    }

    #[test]
    fn headphone_average_uses_first_grid_and_log_interpolation() {
        let hps = [take(48000, 1024, 1.0, 1.0), take(48000, 4096, 1.0, 1.0)];
        let average = headphone_compensation_average(&hps).unwrap();
        let grid = headphone_compensation(&hps[0]).unwrap().left.frequency;
        assert_eq!(average.compensation.left.frequency, grid);
        for (left, right) in average.recordings {
            assert_eq!(left.frequency, grid);
            assert_eq!(right.frequency, grid);
        }
        // The magnitude converter currently normalizes both lengths to 1.01 spacing.
        // Exercise a genuinely different grid as well.
        let mut fr =
            FrequencyResponse::new("test", Some(vec![10., 1000.]), Some(vec![0., 20.])).unwrap();
        match_grid(&mut fr, &[10., 100., 1000.]).unwrap();
        assert!((fr.raw[1] - 10.0).abs() < 1e-9);
    }

    #[test]
    fn headphone_spread_keeps_ear_difference_and_clips_at_nyquist() {
        let hps = [take(22050, 1024, 1.0, 1.0), take(22050, 1024, 0.5, 0.25)];
        let average = headphone_compensation_average(&hps).unwrap();
        assert_eq!(average.spread.len(), 4);
        assert_eq!(average.spread[3].hi_hz, 11025.0);
        for band in average.spread {
            assert!(band.left_db < 1e-9);
            assert!((band.right_db - 20.0 * 2.0_f64.log10()).abs() < 1e-9);
        }
    }

    #[test]
    fn headphone_average_rejects_too_few_or_different_rates() {
        let hps = [take(48000, 1024, 1.0, 1.0), take(44100, 1024, 1.0, 1.0)];
        for n in 0..=2 {
            assert!(matches!(
                headphone_compensation_average(&hps[..n]),
                Err(DspError::InvalidArgument(_))
            ));
        }
    }
}
