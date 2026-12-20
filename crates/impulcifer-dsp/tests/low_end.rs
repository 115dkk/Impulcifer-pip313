#![forbid(unsafe_code)]

use impulcifer_dsp::{
    DspError,
    estimator::SweepEstimator,
    hrir::{Hrir, SpeakerIrs},
    ir::ImpulseResponse,
    pipeline::{LfeInputs, PipelineInputs, StageObserver, StageProgress, run_pipeline},
    stages::low_end::{
        CANDIDATES_MS, HeadMode, LOOKBACK_MS, LowEndReport, THRESHOLD_DB, assess, ear_loss,
    },
    windows,
};
use impulcifer_types::config::ProcessingConfig;
use std::f64::consts::TAU;

const FS: u32 = 48_000;
const PEAK: usize = 4_800;

fn response(burst: f64, lead_ms: usize) -> ImpulseResponse {
    let mut data = vec![0.0; 32_000];
    data[PEAK] = 1.0;
    let mut seed = 1u32;
    for (i, x) in data[PEAK + 1..].iter_mut().enumerate() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        *x = (f64::from(seed) / f64::from(u32::MAX) - 0.5) * 0.0002 * (-(i as f64) / 3000.0).exp();
    }
    // Four cycles at 200 Hz, centred before the broadband impulse.
    let start = PEAK - 48 * lead_ms - 480;
    for (i, w) in windows::hann(960, true).into_iter().enumerate() {
        let phase = (start + i) as f64 - PEAK as f64;
        data[start + i] += burst * w * (TAU * phase / 240.0).cos();
    }
    ImpulseResponse {
        data,
        fs: FS,
        recording: None,
    }
}

fn pair(speaker: &str, left: ImpulseResponse, right: ImpulseResponse) -> SpeakerIrs {
    SpeakerIrs {
        speaker: speaker.into(),
        left: Some(left),
        right: Some(right),
    }
}

fn mixed_phase() -> Hrir {
    Hrir {
        fs: FS,
        speakers: vec![
            pair("FL", response(0.004, 3), response(0.0, 3)),
            pair("FR", response(0.002, 3), response(0.006, 3)),
        ],
    }
}

#[test]
fn head_crop_detects_pre_peak_bass_but_not_a_causal_tail() {
    let ir = response(0.004, 3);
    let loss = ear_loss(&ir.data, FS, PEAK, 0, 48);
    assert!(
        loss.db < -1.0 && (160.0..=250.0).contains(&loss.hz),
        "{loss:?}"
    );
    assert!(ear_loss(&ir.data, FS, PEAK, 0, 1440).db.abs() < THRESHOLD_DB);
    assert!(ear_loss(&response(0.0, 3).data, FS, PEAK, 0, 48).db.abs() < 0.1);
    let silence = ear_loss(&[0.0; 80], FS, 0, 0, 48);
    assert_eq!((silence.db, silence.hz), (0.0, 0.0));
}

#[test]
fn head_mode_uses_the_first_candidate_that_suits_both_ears_of_every_speaker() {
    let mut hrir = mixed_phase();
    hrir.speakers.push(SpeakerIrs {
        speaker: "FC".into(),
        left: None,
        right: Some(response(0.01, 3)),
    });
    let warn = assess(&hrir, 1.0, HeadMode::Warn).unwrap();
    assert_eq!(warn.speakers.len(), 2);
    assert_eq!(warn.speakers[0].speaker, "FL");
    assert_eq!(warn.speakers[1].speaker, "FR");
    assert_eq!(warn.worst_db, warn.speakers[1].right.db.abs());
    assert!(warn.exceeded);
    assert_eq!(warn.effective_head_ms, 1.0);
    assert_eq!(warn.residual_db, warn.worst_db);
    let extend = assess(&hrir, 1.0, HeadMode::Extend).unwrap();
    assert_eq!(extend.speakers, warn.speakers);
    assert_eq!(Some(extend.effective_head_ms), warn.suggested_head_ms);
    assert!(CANDIDATES_MS.contains(&extend.effective_head_ms));
    assert_eq!(extend.effective_head_ms, 25.0);
    assert!(
        ear_loss(&hrir.pair("FR").unwrap().1.data, FS, PEAK, 0, 20 * 48)
            .db
            .abs()
            > THRESHOLD_DB
    );
    assert!(extend.residual_db <= THRESHOLD_DB);
    let enough = assess(&hrir, extend.effective_head_ms, HeadMode::Extend).unwrap();
    assert!(!enough.exceeded);
    assert_eq!(enough.suggested_head_ms, None);
    assert_eq!(enough.effective_head_ms, extend.effective_head_ms);
    assert_eq!(enough.worst_db, extend.residual_db);
}

#[test]
fn head_extension_caps_without_shortening_a_longer_request() {
    let hrir = Hrir {
        fs: FS,
        speakers: vec![pair("FL", response(0.01, 40), response(0.0, 3))],
    };
    let report = assess(&hrir, 40.0, HeadMode::Extend).unwrap();
    assert!(report.exceeded);
    assert_eq!(report.suggested_head_ms, None);
    assert_eq!(report.effective_head_ms, LOOKBACK_MS);
    assert!(report.residual_db > THRESHOLD_DB);
    assert_eq!(
        report.residual_db,
        assess(&hrir, LOOKBACK_MS, HeadMode::Warn).unwrap().worst_db
    );
    let long = assess(&hrir, 60.0, HeadMode::Extend).unwrap();
    assert!(long.exceeded);
    assert_eq!(long.effective_head_ms, 60.0);
    assert_eq!(long.suggested_head_ms, None);
    assert_eq!(long.residual_db, long.worst_db);
}

#[test]
fn crop_heads_preserves_the_original_shared_cut_and_hann_bytes() {
    let mut hrir = mixed_phase();
    hrir.speakers[0].left.as_mut().unwrap().shift(17);
    let before = hrir.clone();
    hrir.crop_heads(1.1).unwrap();
    // The original crop truncates 52.8 samples, and cuts at the earlier ear.
    let window = windows::hann(104, true);
    for (raw, cut) in before.speakers.iter().zip(hrir.speakers) {
        for (ir, cropped) in [
            (raw.left.as_ref(), cut.left),
            (raw.right.as_ref(), cut.right),
        ] {
            let mut expected = ir.unwrap().data[PEAK - 52..].to_vec();
            for (x, w) in expected[..52].iter_mut().zip(&window) {
                *x *= w;
            }
            let actual = cropped.unwrap().data;
            assert_eq!(actual.len(), expected.len());
            assert!(
                actual
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
        }
    }
}

#[derive(Default)]
struct Observer(Option<LowEndReport>);
impl StageObserver for Observer {
    fn on_stage(&mut self, _: StageProgress) {}
    fn check_cancelled(&self) -> Result<(), DspError> {
        Ok(())
    }
    fn on_low_end(&mut self, report: &LowEndReport) -> Result<(), DspError> {
        assert!(self.0.replace(report.clone()).is_none());
        Ok(())
    }
}

#[test]
fn extended_head_matches_an_explicit_crop_for_lfe_and_both_bass_engines() {
    // A quiet precursor below the onset threshold must see the LFE fade,
    // not just the shift to the FL peak.
    let mut sub = response(0.0, 3);
    sub.data[PEAK - 300] = 0.05;
    let inputs = PipelineInputs {
        estimator: SweepEstimator::new(0.1, FS).unwrap(),
        hrir: mixed_phase(),
        lfe: LfeInputs {
            pairs: vec![pair("LFE", sub.clone(), sub)],
            ..Default::default()
        },
        vbass: None,
        room: None,
        headphone: None,
        eq_left: None,
        eq_right: None,
    };
    for mode in ["legacy", "manual"] {
        let config = ProcessingConfig {
            vbass: true,
            vbass_mode: mode.into(),
            head_mode: "extend".into(),
            do_room_correction: false,
            do_headphone_compensation: false,
            do_equalization: false,
            ..Default::default()
        };
        let mut observer = Observer::default();
        let actual = run_pipeline(&config, inputs.clone(), &mut observer).unwrap();
        assert_eq!(actual.low_end, observer.0);
        let head_ms = actual.low_end.unwrap().effective_head_ms;
        assert!(head_ms > config.head_ms);
        let explicit = ProcessingConfig {
            head_ms,
            head_mode: "warn".into(),
            ..config
        };
        let reference = run_pipeline(&explicit, inputs.clone(), &mut Observer::default()).unwrap();
        assert!(
            actual.responses_tracks == reference.responses_tracks,
            "{mode} virtual bass"
        );
        let lfe = &actual.lfe[0].left.as_ref().unwrap().data;
        assert!(lfe.iter().any(|x| x.abs() > 1e-6));
        assert!(
            *lfe == reference.lfe[0].left.as_ref().unwrap().data,
            "{mode} LFE"
        );
    }
}

#[test]
fn a_band_the_crop_silences_reads_the_floor_not_infinity() {
    // An impulse at sample zero sits under the Hann window's first (zero) sample,
    // so the crop removes everything; the change must stay finite for JSON.
    let mut ir = vec![0.0; 48_000];
    ir[0] = 1.0;
    let loss = impulcifer_dsp::stages::low_end::ear_loss(&ir, 48_000, 0, 0, 48);
    assert!(loss.db.is_finite(), "{loss:?}");
    assert_eq!(loss.db, impulcifer_dsp::stages::low_end::MIN_DB);
    assert!(serde_json::to_value(&loss).unwrap()["db"].is_number());
}
