#![forbid(unsafe_code)]
//! The typed interface of the service, and that JSON callers get the same work.
mod brir_support;
use brir_support::{Temp, root, service};
use impulcifer_audio_io::null_backend::NullBackend;
use impulcifer_jobs::registry::JobRegistry;
use impulcifer_service::operations::*;
use impulcifer_service::update::{UpdateOptions, install_kind::InstallKind};
use impulcifer_service::{HostAdapter, ImpulciferService, NoopHost};
use impulcifer_types::audio::*;
use impulcifer_types::config::{DecaySpec, ProcessingConfig};
use impulcifer_types::ipc::ErrorCode;
use impulcifer_types::job::{JobKind, JobStatus};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, mpsc};
use std::task::{Context, Wake, Waker};
use std::time::Duration;

struct Unpark(std::thread::Thread);
impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}
/// Follow a job as a screen does: wait for the signal, then read on.
fn follow(operations: &Operations, id: &str) -> (JobView, Vec<JobEventView>) {
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut subscription = operations.subscribe_jobs();
    let (mut after, mut events) = (0, Vec::new());
    loop {
        while subscription.poll_changed(&mut cx).is_pending() {
            std::thread::park_timeout(Duration::from_secs(240));
        }
        let update = operations.job_update(id, after).unwrap();
        assert_eq!(update.dropped, 0);
        after = update.next_seq;
        events.extend(update.events);
        if update.job.status.is_terminal() {
            return (update.job, events);
        }
    }
}
fn with_backend(temp: &Temp, backend: impl AudioBackend + 'static) -> ImpulciferService {
    ImpulciferService::with_dependencies(
        Box::new(NoopHost),
        temp.0.join("settings.json"),
        Box::new(backend),
        JobRegistry::new(),
        root().join("data"),
    )
}
fn text(path: &std::path::Path) -> String {
    path.to_str().unwrap().to_owned()
}

#[test]
fn typed_and_json_brir_requests_do_the_same_work() {
    let (typed, wire) = (Temp::demo(), Temp::demo());
    let first = service(&typed, JobRegistry::new());
    let operations = first.operations();
    let job = operations
        .start_brir(
            BrirRequest {
                config: ProcessingConfig {
                    dir_path: Some(format!(" {} ", typed.0.display())),
                    test_signal: Some("  ".into()),
                    channel_balance: Some("-1.5".into()),
                    decay: Some(DecaySpec::Uniform(0.3)),
                    target_level: Some(-12.0),
                    ..ProcessingConfig::default()
                },
                eq: EqChoices {
                    both: EqChoice::Off,
                    ..EqChoices::default()
                },
            },
            &CancelToken::new(),
        )
        .unwrap();
    assert_eq!((job.kind, job.status), (JobKind::Brir, JobStatus::Running));
    let (job, events) = follow(operations, &job.job_id);
    assert_eq!(job.status, JobStatus::Succeeded, "{:?}", job.error);
    let Some(JobResult::Brir(result)) = &job.result else {
        panic!("untyped result: {:?}", job.result);
    };
    assert_eq!(result.output_path, text(&typed.0.join("hesuvi.wav")));
    assert!(!result.alignment.speakers.is_empty());
    assert!(result.low_end.is_some());
    assert_eq!(
        events.last().unwrap().event,
        JobEventData::Status(job.status)
    );
    assert!(events.iter().any(|event| matches!(&event.event,
        JobEventData::Progress(p) if p.key.as_deref() == Some("cli_equalizing") && p.fraction > 0.0 && !p.message.is_empty())));
    assert!(events.iter().any(|event| matches!(&event.event,
        JobEventData::Log(l) if l.level == LogLevel::Progress && l.key.as_deref() == Some("cli_equalizing"))));

    let second = service(&wire, JobRegistry::new());
    let answer = second.call(
        "start_brir",
        vec![json!({"dir_path":wire.0,"test_signal":"  ","channel_balance":-1.5,"decay":0.3,"target_level":-12.0,"eq_file":false})],
    );
    assert_eq!(answer["ok"], true, "{answer}");
    let id = answer["data"]["job"]["job_id"].as_str().unwrap();
    let (job, wire_events) = follow(second.operations(), id);
    assert_eq!(job.status, JobStatus::Succeeded, "{:?}", job.error);
    for file in ["hesuvi.wav", "hrir.wav", "responses.wav"] {
        assert!(
            std::fs::read(typed.0.join(file)).unwrap() == std::fs::read(wire.0.join(file)).unwrap(),
            "{file} differs"
        );
    }
    assert_eq!(events.len(), wire_events.len());

    // The typed recovery reads back what the run wrote.
    std::fs::remove_file(typed.0.join("hrir.wav")).unwrap();
    let dir = text(&typed.0);
    let options = RecoveryOptions::default();
    let plan = operations.plan_output_recovery(&dir, &options).unwrap();
    let job = operations
        .start_output_recovery(&dir, options, &CancelToken::new())
        .unwrap();
    let (job, _) = follow(operations, &job.job_id);
    let Some(JobResult::OutputRecovery(result)) = job.result else {
        panic!("{:?} {:?}", job.result, job.error);
    };
    assert_eq!(result.created_files.len(), plan.planned_files.len());
    assert!(typed.0.join("hrir.wav").is_file());
}

#[test]
fn typed_brir_requests_pass_the_request_rules() {
    let temp = Temp::new();
    let service = service(&temp, JobRegistry::new());
    let operations = service.operations();
    type Change = fn(&mut BrirRequest);
    let cases: [(Change, ErrorCode, &str); 7] = [
        (
            |r| r.config.dir_path = Some("no such folder".into()),
            ErrorCode::FileNotFound,
            r#"{"path":"no such folder"}"#,
        ),
        (
            |r| r.config.fr_combination_method = "median".into(),
            ErrorCode::InvalidRequest,
            "{}",
        ),
        (
            |r| r.config.channel_balance = Some("loud".into()),
            ErrorCode::InvalidRequest,
            "{}",
        ),
        (
            |r| r.config.decay = Some(DecaySpec::Uniform(0.0)),
            ErrorCode::InvalidRequest,
            "{}",
        ),
        (
            |r| r.eq.left = EqChoice::File("absent.csv".into()),
            ErrorCode::FileNotFound,
            r#"{"field":"eq_left_file","path":"absent.csv"}"#,
        ),
        (
            |r| r.config.room_max_boost = 99.0,
            ErrorCode::InvalidRequest,
            r#"{"field":"room_max_boost"}"#,
        ),
        (
            |r| r.config.brir_recording_file = Some("all.wav".into()),
            ErrorCode::InvalidRequest,
            r#"{"field":"brir_recording_speakers"}"#,
        ),
    ];
    for (change, code, details) in cases {
        let mut request = BrirRequest::default();
        request.config.dir_path = Some(text(&temp.0));
        change(&mut request);
        let error = operations
            .start_brir(request, &CancelToken::new())
            .unwrap_err();
        assert!(error.code == code, "{error:?}");
        assert_eq!(
            error.details,
            serde_json::from_str::<Value>(details).unwrap()
        );
    }
    assert!(operations.active_job().is_none());

    let error = operations
        .start_output_recovery(" ", RecoveryOptions::default(), &CancelToken::new())
        .unwrap_err();
    assert!(error.code == ErrorCode::InvalidRequest);
    let error = operations
        .plan_output_recovery(&text(&temp.0), &RecoveryOptions::default())
        .unwrap_err();
    assert_eq!(
        error.code,
        ServiceErrorCode::Recovery(RecoveryErrorCode::NoRecoverySource)
    );
    let error = operations
        .start_update(
            UpdateRequest {
                latest_version: " ".into(),
                download_url: String::new(),
            },
            &CancelToken::new(),
        )
        .unwrap_err();
    assert_eq!(error.message, "latest_version is required.");
}

/// A backend with a stereo output whose device list can be held back.
#[derive(Default)]
struct StereoBackend {
    gate: Option<Gate>,
}
struct Gate {
    entered: Mutex<mpsc::Sender<()>>,
    release: Mutex<mpsc::Receiver<()>>,
}
impl AudioBackend for StereoBackend {
    fn name(&self) -> &'static str {
        "stereo"
    }
    fn enumerate(&self) -> Result<Vec<Endpoint>, AudioError> {
        if let Some(Gate { entered, release }) = &self.gate {
            entered.lock().unwrap().send(()).unwrap();
            release.lock().unwrap().recv().unwrap();
        }
        Ok([(true, "Mic"), (false, "Out")]
            .map(|(input, name)| Endpoint {
                id: name.into(),
                name: name.into(),
                host_api: "API".into(),
                max_input_channels: if input { 2 } else { 0 },
                max_output_channels: if input { 0 } else { 2 },
                default_samplerate: 48000.0,
                is_default_input: input,
                is_default_output: !input,
            })
            .into())
    }
    fn probe(
        &self,
        _: &Endpoint,
        _: Direction,
        _: StreamSpec,
        _: ShareMode,
    ) -> Result<ProbeResult, AudioError> {
        Err(AudioError::Backend("no probe".into()))
    }
    fn open_output(
        &self,
        _: &Endpoint,
        _: StreamSpec,
        _: ShareMode,
    ) -> Result<Box<dyn OutputSession>, AudioError> {
        Err(AudioError::Backend("no output".into()))
    }
    fn open_input(
        &self,
        _: &Endpoint,
        _: StreamSpec,
        _: ShareMode,
    ) -> Result<Box<dyn InputSession>, AudioError> {
        Err(AudioError::Backend("no input".into()))
    }
}
fn sweep(tracks: &str, speakers: &[&str]) -> RecordingSource {
    RecordingSource::Sweep(SweepSpec {
        fs: 8000,
        duration: 0.5,
        speakers: speakers.iter().map(|name| name.to_string()).collect(),
        tracks: tracks.into(),
    })
}

#[test]
fn typed_recording_requests_pass_the_request_rules() {
    let temp = Temp::new();
    let dir = text(&temp.0);
    let service = with_backend(&temp, StereoBackend::default());
    let operations = service.operations();
    let request =
        || RecordingOptions::new(Mode::Speakers, sweep("stereo", &["fl", "FR"]), dir.as_str());
    type Change = fn(&mut RecordingOptions);
    let cases: [(Change, &str); 6] = [
        (|r| r.record_dir = " ".into(), "record_dir is required."),
        (
            |r| r.channels = 65,
            "channels must be an integer from 1 to 64.",
        ),
        (
            |r| r.source = RecordingSource::File("absent.wav".into()),
            "Playback file does not exist.",
        ),
        (
            |r| r.source = sweep("stereo", &["FL", "nobody"]),
            "\"NOBODY\" is not a recognised speaker name.",
        ),
        (
            |r| r.expected_azimuths = Some([("FL".to_owned(), 181.0)].into()),
            "expected_azimuths.FL must be a finite number from -180 to 180.",
        ),
        (
            |r| r.share = SharePreference::Exclusive,
            "This audio backend cannot fix the device access mode; use auto.",
        ),
    ];
    for (change, message) in cases {
        let mut options = request();
        change(&mut options);
        assert_eq!(
            operations
                .start_recording(options, &CancelToken::new())
                .unwrap_err()
                .message,
            message
        );
    }

    let mut wide = request();
    wide.source = sweep("5.1", &["FL", "FR", "FC"]);
    let error = operations
        .start_recording(wide.clone(), &CancelToken::new())
        .unwrap_err();
    assert!(error.code == ErrorCode::ConfirmationRequired);
    assert!(matches!(error.confirmation.as_deref(),
        Some(Confirmation::OutputChannelsShort { available: 2, first: 3, missing, .. }) if missing == &["FC"]));
    assert_eq!(error.details["warning"], "output_channels_short");
    let mut forced = request();
    forced.force_channels = true;
    forced.channels = 2;
    assert_eq!(
        operations
            .start_recording(forced, &CancelToken::new())
            .unwrap_err()
            .confirmation
            .as_deref(),
        Some(&Confirmation::ChannelCountMismatch {
            expected_speakers: vec!["FL".into(), "FR".into()],
            selected_channels: 2,
        })
    );

    // An earlier recording is kept: the run moves to a subfolder.
    std::fs::write(temp.0.join("FL,FR,FC.wav"), b"earlier").unwrap();
    wide.confirm_warnings = true;
    let place = operations
        .resolve_recording_path(&dir, Mode::Speakers, wide.source.clone(), false)
        .unwrap();
    assert_eq!(place, text(&temp.0.join("n").join("FL,FR,FC.wav")));
    let job = operations
        .start_recording(wide, &CancelToken::new())
        .unwrap();
    let (job, events) = follow(operations, &job.job_id);
    let error = job.error.unwrap();
    assert!(
        error.code == ErrorCode::DeviceError && error.retryable,
        "{error:?}"
    );
    assert!(events.iter().any(|event| matches!(&event.event,
        JobEventData::Log(l) if l.key.as_deref() == Some("recording_session_folder") && l.args["folder"] == "n")));
    assert!(events.iter().any(|event| matches!(&event.event,
        JobEventData::Progress(p) if p.recording.as_ref().is_some_and(|r| r.phase == "loading"))));
    assert_eq!(
        std::fs::read(temp.0.join("FL,FR,FC.wav")).unwrap(),
        b"earlier"
    );
}

#[test]
fn quick_operations_answer_while_a_device_list_hangs() {
    let temp = Temp::new();
    let (entered, on_entered) = mpsc::channel();
    let (release, on_release) = mpsc::channel();
    let jobs = JobRegistry::new();
    let service = ImpulciferService::with_dependencies(
        Box::new(NoopHost),
        temp.0.join("settings.json"),
        Box::new(StereoBackend {
            gate: Some(Gate {
                entered: Mutex::new(entered),
                release: Mutex::new(on_release),
            }),
        }),
        jobs.clone(),
        root().join("data"),
    );
    let operations = service.operations();
    let (finish, finished) = mpsc::channel::<()>();
    let job = jobs
        .start(JobKind::Brir, true, move |context| {
            finished.recv().unwrap();
            context.check_cancelled()?;
            Ok(json!({}))
        })
        .unwrap();
    let request = || {
        let source = sweep("stereo", &["FL", "FR"]);
        RecordingOptions::new(Mode::Speakers, source, text(&temp.0))
    };
    std::thread::scope(|scope| {
        let devices = scope.spawn(|| operations.list_audio_devices(None));
        let recording = scope.spawn(|| operations.start_recording(request(), &CancelToken::new()));
        // Both are inside the backend now, waiting to be released.
        on_entered.recv().unwrap();
        on_entered.recv().unwrap();
        assert_eq!(operations.active_job().unwrap().job_id, job.job_id);
        assert_eq!(operations.preferences().frontend, Frontend::Webview);
        operations.set_skin(Skin::Studio);
        assert_eq!(operations.preferences().skin, Skin::Studio);
        assert_eq!(
            operations.cancel_job(&job.job_id).unwrap().status,
            JobStatus::CancelRequested
        );
        assert_eq!(operations.job(&job.job_id).unwrap().next_seq, 2);
        release.send(()).unwrap();
        release.send(()).unwrap();
        assert_eq!(
            devices.join().unwrap().unwrap().default_output_index,
            Some(1)
        );
        // One job at a time holds for typed callers too.
        let error = recording.join().unwrap().unwrap_err();
        assert!(error.code == ErrorCode::JobBusy && error.retryable);
        assert_eq!(error.details["job"]["job_id"], json!(job.job_id));
    });
    finish.send(()).unwrap();
    assert_eq!(
        follow(operations, &job.job_id).0.status,
        JobStatus::Cancelled
    );

    // No job begins once its start has been withdrawn.
    let withdrawn = CancelToken::new();
    std::thread::scope(|scope| {
        let recording = scope.spawn(|| operations.start_recording(request(), &withdrawn));
        on_entered.recv().unwrap();
        withdrawn.cancel();
        release.send(()).unwrap();
        let error = recording.join().unwrap().unwrap_err();
        assert_eq!(error.message, "The start was withdrawn.");
    });
    assert!(operations.active_job().is_none());
    assert!(operations.job("missing").unwrap_err().code == ErrorCode::JobNotFound);
}

#[test]
fn native_frontend_survives_a_settings_round_trip() {
    let temp = Temp::new();
    let first = with_backend(&temp, NullBackend);
    assert_eq!(
        first.call("set_frontend", vec![json!("native")]),
        json!({"ok":true,"data":{"frontend":"native"}})
    );
    let path = temp.0.join("settings.json");
    assert_eq!(
        impulcifer_service::settings::saved_frontend(&path).as_deref(),
        Some("native")
    );
    // Another run reads it, and changing something else keeps it.
    let second = with_backend(&temp, NullBackend);
    let operations = second.operations();
    operations.set_theme(Theme::Light);
    operations.set_language("ko").unwrap();
    let preferences = with_backend(&temp, NullBackend).operations().preferences();
    assert_eq!(preferences.frontend, Frontend::Native);
    assert_eq!(preferences.theme, Theme::Light);
    assert_eq!(
        (preferences.language.as_str(), preferences.first_run),
        ("ko", false)
    );
    assert_eq!(
        second.call("get_ui_settings", vec![])["data"]["frontend"],
        "native"
    );
    assert_eq!(
        operations.catalogue().strings,
        impulcifer_service::settings::catalog("ko").strings
    );
    assert!(operations.set_language("xx").is_err());
    operations.set_frontend(Frontend::Ctk);
    assert_eq!(operations.preferences().frontend, Frontend::Ctk);
}

#[test]
fn typed_reads_agree_with_the_json_surface() {
    let temp = Temp::demo();
    let service = service(&temp, JobRegistry::new());
    let operations = service.operations();
    let dir = text(&temp.0);
    let data = |method: &str, args: Vec<Value>| {
        let answer = service.call(method, args);
        assert_eq!(answer["ok"], true, "{answer}");
        answer["data"].clone()
    };

    let boot = operations.bootstrap();
    let wire = data("bootstrap", vec![]);
    assert_eq!(wire["version"], boot.version);
    assert_eq!(
        wire["sweep"]["layouts"].as_array().unwrap().len(),
        boot.sweep_layouts.len()
    );
    assert_eq!(
        wire["capabilities"]["share_modes"],
        json!(boot.capabilities.share_modes)
    );
    assert_eq!(
        operations.system_info().settings_path,
        data("get_system_info", vec![])["paths"]["settings_path"]
    );

    let detected = operations.detect_sweep(&dir).unwrap();
    assert_eq!(
        detected.detection.unwrap().payload(detected.sidecar),
        data("detect_sweep", vec![json!(dir)])
    );
    let signal = text(&root().join("data/sweep-6.15s-48000Hz-32bit-2.93Hz-24000Hz.wav"));
    let mut check = TestSignalCheck {
        test_signal: signal.clone(),
        speakers: true,
        headphone_file: Some(String::new()),
        headphone_files: None,
    };
    assert!(
        operations
            .check_test_signal(&dir, &check)
            .unwrap()
            .mismatches
            .is_empty()
    );
    check.test_signal.clear();
    assert!(operations.check_test_signal(&dir, &check).is_err());

    std::fs::write(
        temp.0.join("eq.csv"),
        "frequency,raw\n20.0,3.0\n20000.0,3.0\n",
    )
    .unwrap();
    let eq = operations.inspect_eq(&dir, EqChoices::default()).unwrap();
    assert!(!eq.blocked && eq.curves.left.is_some(), "{:?}", eq.slots);
    assert_eq!(json!(eq), data("inspect_eq", vec![json!({"dir_path":dir})]));

    let recording = RecordingInspection {
        recording_file: text(&temp.0.join("FL,FR.wav")),
        test_signal: Some(signal.clone()),
        ..RecordingInspection::default()
    };
    let found = operations.inspect_brir_recording(&recording).unwrap();
    assert_eq!(
        (found.found, found.reference),
        (2, SweepReference::TestSignal)
    );
    assert_eq!(
        json!(found),
        data(
            "inspect_brir_recording",
            vec![json!({"recording_file":recording.recording_file,"test_signal":signal})]
        )
    );

    let file = text(&root().join("crates/impulcifer-io/tests/fixtures/rew_two_irs_and_fr.mdat"));
    let measured = operations
        .inspect_measurement_file(&file, "", Purpose::Room)
        .unwrap();
    let wire = data("inspect_room_measurements", vec![json!({"path":file})]);
    assert_eq!(wire["map"], measured.map);
    assert_eq!(measured.format, ExternalFormat::Rew);
    assert!(
        operations
            .inspect_measurement_file(" ", "", Purpose::Room)
            .is_err()
    );

    let out = temp.0.join("sweeps");
    std::fs::create_dir(&out).unwrap();
    assert_eq!(operations.generate_sweep_set(&text(&out)).unwrap().len(), 5);
}

struct Installer(Arc<Mutex<Vec<String>>>);
impl HostAdapter for Installer {
    fn select_file(&self, _: &str) -> Option<String> {
        None
    }
    fn select_directory(&self) -> Option<String> {
        None
    }
    fn open_path(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn open_url(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn apply_title_theme(&self, _: &str) {}
    fn download_update(&self, version: &str, _: &(dyn Fn(f64, &str) + Sync)) -> Result<(), String> {
        self.0.lock().unwrap().push(version.into());
        Ok(())
    }
    fn apply_staged_update(&self) -> Result<(), String> {
        self.0.lock().unwrap().push("apply".into());
        Ok(())
    }
}

#[test]
fn typed_update_is_staged_and_applied() {
    let temp = Temp::new();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let operations = ImpulciferService::with_dependencies(
        Box::new(Installer(calls.clone())),
        temp.0.join("settings.json"),
        Box::new(NullBackend),
        JobRegistry::new(),
        temp.0.clone(),
    )
    .with_update_options(UpdateOptions {
        install_kind: InstallKind::Tauri,
        latest_endpoint: "http://127.0.0.1:0/latest".into(),
        releases_endpoint: "http://127.0.0.1:0/releases".into(),
        ..UpdateOptions::default()
    })
    .into_operations();
    let error = operations.check_for_updates().unwrap_err();
    assert!(error.code == ErrorCode::UpdateCheckFailed && error.retryable);
    assert!(operations.apply_pending_update().is_err());
    let job = operations
        .start_update(
            UpdateRequest {
                latest_version: " 9.0.0 ".into(),
                download_url: String::new(),
            },
            &CancelToken::new(),
        )
        .unwrap();
    let (job, _) = follow(&operations, &job.job_id);
    assert!(
        matches!(&job.result, Some(JobResult::Update(update)) if update.requires_restart),
        "{:?}",
        job.result
    );
    operations.apply_pending_update().unwrap();
    assert_eq!(*calls.lock().unwrap(), ["9.0.0", "apply"]);
}
