#![forbid(unsafe_code)]

mod brir_support;
use brir_support::*;
use impulcifer_io::{read_wav, write_wav};
use impulcifer_jobs::registry::{JobRegistry, PollResult};
use impulcifer_types::{constants::SPEAKER_NAMES, job::JobStatus};
use serde_json::{Value, json};
use std::{path::Path, process::Command};

fn run(temp: &Temp, request: Value) -> PollResult {
    let jobs = JobRegistry::new();
    let service = service(temp, jobs.clone());
    let started = service.call("start_brir", vec![request]);
    assert_eq!(started["ok"], true, "{started}");
    let poll = wait(&jobs, started["data"]["job"]["job_id"].as_str().unwrap());
    assert_eq!(
        poll.job.status,
        JobStatus::Succeeded,
        "{:?}",
        poll.job.error
    );
    poll
}

fn alignment(poll: &PollResult) -> &Value {
    &poll.job.result.as_ref().unwrap()["alignment"]
}

fn has_log(poll: &PollResult, key: &str) -> bool {
    poll.events.iter().any(|event| event.payload["key"] == key)
}

/// The cut warning has one key per ear (`cli_low_end_cut_warning_left`/`_right`).
fn has_log_prefix(poll: &PollResult, prefix: &str) -> bool {
    poll.events.iter().any(|event| {
        event.payload["key"]
            .as_str()
            .is_some_and(|key| key.starts_with(prefix))
    })
}

#[test]
fn brir_result_carries_the_alignment_report() {
    let temp = Temp::demo();
    let poll = run(&temp, json!({"dir_path":temp.0}));
    let result = poll.job.result.as_ref().unwrap();
    eprintln!(
        "DEMO_RESULT_JSON={}",
        serde_json::to_string(result).unwrap()
    );
    let report = &result["alignment"];
    assert_eq!(report["mode"], "off");
    let speakers = report["speakers"].as_array().unwrap();
    assert_eq!(speakers.len(), 7);
    assert_eq!(
        speakers
            .iter()
            .map(|speaker| speaker["speaker"].as_str().unwrap())
            .collect::<Vec<_>>(),
        SPEAKER_NAMES[..7]
    );
    for speaker in speakers {
        assert!(speaker["measured_us"].is_number(), "{speaker}");
        assert!(speaker["after_us"].is_number(), "{speaker}");
        assert!(speaker["target_us"].is_null(), "{speaker}");
    }
    for key in [
        "input_balance_db",
        "headphone_balance_db",
        "predicted_balance_db",
    ] {
        assert!(report[key].is_number(), "{key}: {report}");
    }
    // The head of the demo is turned to the right, which is negative.
    let yaw = report["yaw_deg"].as_f64().unwrap();
    assert!(yaw <= -3.0, "{report}");
    let turned = format!("{:.1}° to the right", -yaw);
    for key in ["cli_itd_report_right", "cli_itd_head_turned_right"] {
        let event = poll.events.iter().find(|event| event.payload["key"] == key);
        let event = event.unwrap_or_else(|| panic!("no {key}"));
        let message = event.payload["message"].as_str().unwrap();
        assert!(message.contains(&format!(" {turned}")), "{message}");
    }
    assert!(has_log(&poll, "cli_itd_pairing") || has_log(&poll, "cli_itd_pairing_warning"));
    let readme = std::fs::read_to_string(temp.0.join("README.md")).unwrap();
    assert!(readme.contains("## Interaural time differences"));
    assert!(
        readme.contains(&format!("Head turned {turned}")),
        "{readme}"
    );
}

#[test]
fn brir_reports_head_loss_and_logs_only_when_exceeded() {
    for mode in ["warn", "extend"] {
        let temp = Temp::demo();
        let poll = run(&temp, json!({"dir_path":temp.0, "head_mode":mode}));
        let report = &poll.job.result.as_ref().unwrap()["low_end"];
        eprintln!("DEMO_LOW_END={report}");
        assert_eq!(report["mode"], mode);
        assert_eq!(report["speakers"].as_array().unwrap().len(), 7);
        assert_eq!(report["requested_head_ms"], 1.0);
        assert_eq!(report["effective_head_ms"], 1.0);
        assert_eq!(report["exceeded"], false);
        assert!(!has_log_prefix(&poll, "cli_low_end_cut_warning"));
        assert!(!has_log(&poll, "cli_low_end_head_extended"));
        let readme = std::fs::read_to_string(temp.0.join("README.md")).unwrap();
        assert!(!readme.contains("## Low end cut by the pre-response you set"));
    }
}

#[test]
fn mixed_phase_recording_reports_the_requested_loss_in_both_modes() {
    use impulcifer_dsp::{conv, estimator::SweepEstimator, windows};
    let fs = 48_000;
    let sweep = SweepEstimator::new(0.1, fs).unwrap().test_signal;
    let mut ir = vec![0.0; 6000];
    ir[4800] = 0.25;
    for (i, w) in windows::hann(960, true).into_iter().enumerate() {
        ir[4176 + i] += 0.001 * w * (std::f64::consts::TAU * (i as f64 - 624.0) / 240.0).cos();
    }
    let mut recording = vec![0.0; 96_000];
    recording.extend(conv::convolve(&sweep, &ir, conv::Mode::Full));
    recording.resize(sweep.len() + 192_000, 0.0);
    for (mode, level, key) in [
        ("warn", "WARNING", "cli_low_end_cut_warning_left"),
        ("extend", "INFO", "cli_low_end_head_extended"),
    ] {
        let temp = Temp::new();
        write_wav(
            &temp.0.join("test.wav"),
            fs,
            std::slice::from_ref(&sweep),
            32,
        )
        .unwrap();
        write_wav(
            &temp.0.join("FL.wav"),
            fs,
            &[recording.clone(), recording.clone()],
            32,
        )
        .unwrap();
        let poll = run(
            &temp,
            json!({"dir_path":temp.0,"head_mode":mode,"do_room_correction":false,"do_headphone_compensation":false}),
        );
        let report = &poll.job.result.as_ref().unwrap()["low_end"];
        assert_eq!(report["exceeded"], true, "{report}");
        assert!(report["speakers"][0]["left"]["db"].as_f64().unwrap() < -1.0);
        assert_eq!(report["suggested_head_ms"], 20.0);
        let log = poll
            .events
            .iter()
            .find(|e| e.payload["key"] == key)
            .unwrap();
        assert_eq!(log.payload["level"], level);
        let message = log.payload["message"].as_str().unwrap();
        assert!(message.contains("19.0 ms"), "{message}");
        let readme = std::fs::read_to_string(temp.0.join("README.md")).unwrap();
        assert!(
            readme.contains("## Low end cut by the pre-response you set")
                && readme.contains("- FL: left")
        );
        assert!(readme.contains("19.0 ms"));
        if mode == "warn" {
            assert_eq!(report["effective_head_ms"], 1.0);
            assert!(message.contains("198 Hz"));
        } else {
            assert_eq!(report["effective_head_ms"], 20.0);
            assert!(report["residual_db"].as_f64().unwrap() <= 0.5);
        }
    }
}

#[test]
fn itd_symmetric_on_the_demo_makes_the_pairs_symmetric() {
    let off = Temp::demo();
    let off_poll = run(&off, json!({"dir_path":off.0}));
    assert_eq!(alignment(&off_poll)["mode"], "off");
    let off_wav = std::fs::read(off.0.join("hesuvi.wav")).unwrap();

    let corrected = Temp::demo();
    let poll = run(
        &corrected,
        json!({"dir_path":corrected.0,"itd_mode":"symmetric"}),
    );
    assert_eq!(alignment(&poll)["mode"], "symmetric");
    let speakers = alignment(&poll)["speakers"].as_array().unwrap();
    let after = |code: &str| {
        speakers
            .iter()
            .find(|speaker| speaker["speaker"] == code)
            .unwrap()["after_us"]
            .as_i64()
            .unwrap()
    };
    for (left, right) in [("FL", "FR"), ("SL", "SR"), ("BL", "BR")] {
        assert!((after(left) + after(right)).abs() <= 3, "{left}/{right}");
    }
    assert!(after("FC").abs() <= 3);
    assert!(has_log(&poll, "cli_itd_corrected"));
    assert_ne!(
        std::fs::read(corrected.0.join("hesuvi.wav")).unwrap(),
        off_wav
    );
}

#[test]
fn itd_off_output_is_byte_identical_to_today() {
    let root = root().canonicalize().unwrap();
    // A checkout directly under the drive root has no grandparent. Allow a
    // saved pre-change binary instead of assuming a nested worktree layout.
    let baseline = std::env::var_os("IMPULCIFER_BASELINE_CLI")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            root.ancestors()
                .nth(2)
                .unwrap_or(&root)
                .join("target/release/impulcifer.exe")
        });
    if !baseline.is_file() {
        eprintln!("SKIP baseline CLI is absent: {}", baseline.display());
        return;
    }
    let current = Temp::demo();
    run(&current, json!({"dir_path":current.0,"itd_mode":"off"}));
    let reference = Temp::demo();
    let status = Command::new(&baseline)
        .arg("--dir_path")
        .arg(&reference.0)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(
        std::fs::read(current.0.join("hesuvi.wav")).unwrap(),
        std::fs::read(reference.0.join("hesuvi.wav")).unwrap()
    );
}

fn scale_track(path: &Path, track: usize, gain_db: f64) {
    let mut wav = read_wav(path).unwrap();
    let gain = 10_f64.powf(gain_db / 20.0);
    for sample in &mut wav.tracks[track] {
        *sample *= gain;
    }
    write_wav(path, wav.sample_rate, &wav.tracks, 32).unwrap();
}

#[test]
fn pairing_warning_when_the_inputs_were_swapped_between_the_recordings() {
    let control = Temp::demo();
    let control_poll = run(&control, json!({"dir_path":control.0}));
    let before = alignment(&control_poll)["predicted_balance_db"]
        .as_f64()
        .unwrap();

    let temp = Temp::demo();
    for name in ["FL,FR.wav", "FC.wav", "BL,SL.wav", "SR,BR.wav"] {
        scale_track(&temp.0.join(name), 0, -6.5);
    }
    scale_track(&temp.0.join("headphones.wav"), 1, -7.0);
    let poll = run(&temp, json!({"dir_path":temp.0}));
    let report = alignment(&poll);
    let predicted = report["predicted_balance_db"].as_f64().unwrap();
    // The demo itself is not perfectly balanced. The injected input swap adds
    // -6.5 - 7.0 = -13.5 dB to whatever the unmodified demo predicts.
    assert!((predicted - before + 13.5).abs() <= 0.5, "{report}");
    assert!(has_log(&poll, "cli_itd_pairing_warning"));
}

#[test]
fn predicted_balance_includes_the_configured_channel_balance() {
    let control = Temp::demo();
    let before = alignment(&run(&control, json!({"dir_path":control.0})))["predicted_balance_db"]
        .as_f64()
        .unwrap();
    assert!(
        before.abs() < 2.0,
        "the demo control is not balanced: {before}"
    );
    let swapped = || {
        let temp = Temp::demo();
        for name in ["FL,FR.wav", "FC.wav", "BL,SL.wav", "SR,BR.wav"] {
            scale_track(&temp.0.join(name), 0, -6.5);
        }
        scale_track(&temp.0.join("headphones.wav"), 1, -7.0);
        temp
    };

    // A number (the service takes it as a JSON number) raises the right ear by
    // that many dB, so -13.5 undoes the injected swap and the warning that
    // recommended it goes away.
    let temp = swapped();
    let poll = run(&temp, json!({"dir_path":temp.0, "channel_balance":-13.5}));
    let report = alignment(&poll);
    let predicted = report["predicted_balance_db"].as_f64().unwrap();
    assert!((predicted - before).abs() <= 0.5, "{report}");
    assert!(has_log(&poll, "cli_itd_pairing"), "{report}");
    assert!(!has_log(&poll, "cli_itd_pairing_warning"), "{report}");

    // A method name equalises the ears from the data, so the prediction is 0.
    let temp = swapped();
    let poll = run(&temp, json!({"dir_path":temp.0, "channel_balance":"mids"}));
    let report = alignment(&poll);
    assert_eq!(report["predicted_balance_db"], 0.0, "{report}");
    assert!(!has_log(&poll, "cli_itd_pairing_warning"), "{report}");
}
