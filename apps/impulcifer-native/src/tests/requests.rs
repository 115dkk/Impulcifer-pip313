//! What the pages send: all that the service offers, nothing that does not stand
//! on the page, and the same as the Tauri page for the same choices.

use std::collections::BTreeSet;
use std::time::Duration;

use gpui_kit::{App, AppContext as _, Context, ElementId, TestAppContext, Window};
use impulcifer_jobs::registry::JobRegistry;
use impulcifer_service::{ImpulciferService, NoopHost};
use impulcifer_types::config::{EXTENSION_FIELD_NAMES, FIELD_NAMES, ProcessingConfig};
use serde_json::{Value, json};

use super::{Screen, StandIn};
use crate::desk::{
    BrirRequest, ChannelOrder, JobKind, JobResult, JobStatus, Mode, Purpose, RecordingOptions,
    RecordingSource, SharePreference, SweepSpec, UpdateInfo,
};
use crate::measured::Assigned;
use crate::options::{self, Block, Entry, Fold, Opt};
use crate::pages::Page;
use crate::pages::processing::Processing;
use crate::pages::recorder::Recorder;

#[path = "../../../../crates/impulcifer-service/tests/support/room_measurement.rs"]
mod measurement_file;

/// Fields of the job that the page has no option for, and why.
const NOT_ON_THE_PAGE: &[(&str, &str)] = &[];

impl Screen<'_> {
    /// Changes the processing page without drawing it.
    fn page<R>(
        &mut self,
        act: impl FnOnce(&mut Processing, &mut Window, &mut Context<Processing>) -> R,
    ) -> R {
        let shell = self.shell.clone();
        let page = self.cx.update(|cx| shell.read(cx).processing().clone());
        self.cx
            .update_window(self.window, |_, window, cx| {
                page.update(cx, |page, cx| act(page, window, cx))
            })
            .unwrap()
    }

    pub fn put(&mut self, values: &[(&'static str, &str)]) {
        self.page(|page, window, cx| {
            for (id, value) in values {
                page.put(id, value, window, cx);
            }
        });
    }

    /// Lets what is asked after a pause in typing come back.
    fn answered(&mut self) {
        self.pause();
        assert!(!self.page(|page, _, _| page.is_asking()));
    }
}

/// Every group that the person has to switch on.
fn folds() -> impl Iterator<Item = &'static Fold> {
    options::blocks().flat_map(|block| block.folds)
}

fn fields(request: &BrirRequest) -> serde_json::Map<String, Value> {
    match serde_json::to_value(&request.config).unwrap() {
        Value::Object(fields) => fields,
        _ => unreachable!(),
    }
}

/// Other values than the one an option starts with.
fn others(option: &Opt, start: &str) -> Vec<String> {
    let entries = |values: Vec<&'static str>| {
        let values = values.into_iter().map(str::to_owned);
        values.filter(|value| value != start).collect()
    };
    match &option.entry {
        Entry::Toggle => vec![(start != "true").to_string()],
        Entry::Number(_) => vec!["37".into()],
        Entry::Text => vec!["FL,FR".into()],
        Entry::Choice(choices) | Entry::Segments(choices) => {
            entries(choices().into_iter().map(|(value, _)| value).collect())
        }
        Entry::Several(choices) => {
            entries(choices().into_iter().map(|(value, ..)| value).collect())
        }
        Entry::File(_) => vec!["some file".into()],
        Entry::Takes => vec!["one.wav".into(), "one.wav\ntwo.wav".into()],
        Entry::PerSpeaker => vec!["FL:300,BR:250".into()],
        Entry::Map(_) | Entry::Finding => Vec::new(),
    }
}

/// Every option is tried with other values in every state that offers some of
/// them. A field that no option reaches is missing from the page; one that moves
/// although its option is not offered is sent behind the person's back.
#[gpui_kit::test]
async fn the_page_reaches_every_field_of_a_job_and_sends_only_what_it_offers(
    cx: &mut TestAppContext,
) {
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    let project = screen.home.path().join("room.liveproject");
    std::fs::write(&project, measurement_file::dirac_project(48_000)).unwrap();
    let project = project.to_str().unwrap().to_owned();
    let folder = screen.home.path().to_str().unwrap().to_owned();
    let states: [&[(&str, &str)]; 9] = [
        &[],
        &[("room_range", "legacy"), ("vbass", "true")],
        &[
            ("room_mode", "tuning"),
            ("room_tuning_phase_limit", "schroeder"),
        ],
        &[("room_mode", "tuning2"), ("room_tuning2_mimo", "true")],
        &[
            ("do_headphone_compensation", "false"),
            ("microphone_deviation_correction", "true"),
            ("bass_boost_gain", "3"),
            ("decay_per_channel", "true"),
        ],
        &[
            ("sofa", "true"),
            ("layout_files", "listed"),
            ("resample", "true"),
            ("vbass", "true"),
        ],
        &[("vbass", "true"), ("vbass_mode", "manual")],
        &[
            ("brir_source", "recording"),
            ("brir_recording_file", "long.wav"),
            ("brir_recording_speakers", "FL,FR,X"),
            ("own_sweep", "true"),
        ],
        &[
            ("brir_source", "file"),
            ("brir_measurement_file", &project),
            ("room_source", "file"),
            ("room_measurement_file", &project),
            ("headphone_source", "file"),
            ("headphone_measurement_file", &project),
        ],
    ];
    let start = ProcessingConfig::default();
    let default = fields(&BrirRequest::default());
    let mut reached = BTreeSet::new();
    let here = [("dir_path", folder.as_str())];
    screen.put(&folds().map(|fold| (fold.id, "true")).collect::<Vec<_>>());
    for state in states {
        screen.put(&here);
        screen.put(state);
        screen.answered();
        screen.page(|page, window, cx| {
            let sent = fields(&page.as_entered(cx));
            let moved = |now: &serde_json::Map<String, Value>| -> Vec<String> {
                let names = now.iter().filter(|(name, value)| default[*name] != **value);
                names.map(|(name, _)| name.clone()).collect()
            };
            reached.extend(moved(&sent));
            for option in options::blocks().flat_map(Block::options) {
                let mut given = state.iter().chain(&here);
                let given = given.find(|(id, _)| *id == option.id);
                let now = given.map_or((option.start)(&start), |(_, value)| (*value).into());
                for value in others(option, &now) {
                    let before = page.as_entered(cx);
                    let offered = page.offers(option.id, cx);
                    page.put(option.id, &value, window, cx);
                    let after = page.as_entered(cx);
                    if offered {
                        reached.extend(moved(&fields(&after)));
                    } else if !page.offers(option.id, cx) {
                        assert!(before == after, "{} is sent unseen", option.id);
                    }
                    page.put(option.id, &now, window, cx);
                }
            }
        });
        // Back to the start, the last choice first.
        let back: Vec<_> = options::blocks()
            .flat_map(|block| {
                let switch = block.switch.iter();
                let switch = switch.map(|s| (s.id, (s.start)(&start).to_string()));
                switch.chain(block.options().map(|o| (o.id, (o.start)(&start))))
            })
            .collect();
        let back: Vec<_> = back
            .iter()
            .map(|(id, value)| (*id, value.as_str()))
            .collect();
        screen.put(&back);
    }
    for name in ["do_room_correction", "do_equalization", "plot"] {
        let switches = options::blocks().filter_map(|block| block.switch.as_ref());
        assert!(switches.into_iter().any(|switch| switch.id == name));
        reached.insert(name.to_owned());
    }
    let missing: Vec<_> = FIELD_NAMES
        .iter()
        .chain(&EXTENSION_FIELD_NAMES)
        .filter(|name| !reached.contains(**name))
        .filter(|name| !NOT_ON_THE_PAGE.iter().any(|(known, _)| known == *name))
        .collect();
    assert!(missing.is_empty(), "no option writes {missing:?}");
}

#[gpui_kit::test]
async fn an_untouched_page_asks_for_nothing_but_the_defaults(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    screen.put(&[("dir_path", "somewhere")]);
    let request = screen.page(|page, _, cx| page.request(cx).ok().unwrap());
    let mut default = BrirRequest::default();
    default.config.dir_path = Some("somewhere".into());
    assert_eq!(request, default);
}

/// What is typed in a group that is off stays there and goes nowhere: the job
/// gets the service's defaults until the person switches the group on.
#[gpui_kit::test]
async fn a_group_that_is_off_sends_the_defaults_whatever_was_typed(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    screen.go(Page::Processing);
    let given = [
        ("dir_path", "somewhere"),
        ("do_headphone_compensation", "false"),
        ("vbass", "true"),
    ];
    let start = ProcessingConfig::default();
    for (id, mode) in [
        ("tone", "eq"),
        ("time", "eq"),
        ("output", "eq"),
        ("correction", "eq"),
        ("more_room_eq", "eq"),
        ("more_tuning", "tuning"),
        ("more_tuning2", "tuning2"),
        ("more_vbass", "eq"),
    ] {
        screen.put(&given);
        screen.put(&[("room_mode", mode)]);
        let request = |screen: &mut Screen| screen.page(|page, _, cx| page.as_entered(cx));
        let default = request(&mut screen);
        let fold = folds().find(|fold| fold.id == id).unwrap();
        let typed: Vec<_> = fold
            .options()
            .filter_map(|option| Some((option.id, others(option, &(option.start)(&start)).pop()?)))
            .collect();
        for (option, value) in &typed {
            screen.put(&[(option, value)]);
        }
        assert!(
            request(&mut screen) == default,
            "{id} is sent while it is off"
        );
        for (option, value) in &typed {
            let kept = screen.page(|page, _, cx| page.typed_in(option, cx));
            assert_eq!(kept, *value, "{option} of {id} was not kept");
        }
        screen.put(&[(id, "true")]);
        let sent = request(&mut screen);
        assert!(sent != default, "{id} is not sent while it is on");
        screen.put(&[(id, "false")]);
        assert!(
            request(&mut screen) == default,
            "{id} is sent after it was on"
        );
        screen.put(&[(id, "true")]);
        assert!(request(&mut screen) == sent, "{id} is another than before");
        // Back to how it started.
        screen.put(&[(id, "false")]);
        for option in fold.options() {
            screen.put(&[(option.id, &(option.start)(&start))]);
        }
    }

    // The same with the switch on the page.
    let gain = |screen: &mut Screen| {
        let request = screen.page(|page, _, cx| page.as_entered(cx));
        request.config.bass_boost_gain
    };
    screen.put(&[("do_room_correction", "true"), ("bass_boost_gain", "4")]);
    assert_eq!(gain(&mut screen), 0.0);
    screen.click("tone");
    assert_eq!(gain(&mut screen), 4.0);
    screen.click("tone");
    assert_eq!(gain(&mut screen), 0.0);
}

/// `web-request.json` is what `gatherBrirPayload()` of the Tauri page returned
/// (apps/impulcifer-app/ui, opened as `ui_gallery.py` does) after these choices
/// were made with that page's own controls; only the folder is a stand-in.
#[gpui_kit::test]
async fn the_same_choices_make_the_request_of_the_tauri_page(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    let folder = screen.home.path().to_str().unwrap().to_owned();
    std::fs::write(
        screen.home.path().join("right.csv"),
        "frequency,raw\n100,1\n",
    )
    .unwrap();
    screen.put(&[
        ("dir_path", &folder),
        ("test_signal", "manual"),
        ("test_signal_seconds", "5.5"),
        ("test_signal_rate", "44100.9"),
        ("plot", "true"),
        ("room_mode", "tuning2"),
        ("room_tuning2_mode", "custom"),
        ("room_tuning2_latency", "120"),
        ("room_tuning2_max_boost", "8"),
        ("room_tuning2_low", "25"),
        ("room_tuning2_high_basis", "lenient"),
        ("room_tuning2_high_transition", "2"),
        ("room_volume", "60"),
        ("schroeder_freq", "180"),
        ("room_tuning2_input_hp", "15"),
        ("room_tuning2_bands", "1000-3000"),
        ("room_tuning2_dip_limit", "true"),
        ("room_tuning2_low_protect", "true"),
        ("room_tuning2_mode_decay", "true"),
        ("room_tuning2_lf_align", "true"),
        ("room_tuning2_hf_phase", "true"),
        ("room_tuning_level_match", "false"),
        ("room_tuning2_mimo", "true"),
        ("room_tuning2_fsiso", "120"),
        ("room_tuning2_mimo_low", "30"),
        ("room_tuning2_mimo_early", "40"),
        ("room_tuning2_mimo_ear_guard", "true"),
        ("room_target", "target.csv"),
        ("room_mic_calibration", "mic.txt"),
        ("headphone_files", "\nsecond.wav"),
        ("eq_left", "off"),
        ("eq_right", "file"),
        ("eq_right_file", "right.csv"),
        ("bass_boost_gain", "3"),
        ("bass_boost_fc", "90"),
        ("bass_boost_q", "0.9"),
        ("tilt", "-0.5"),
        ("target_level", "-12"),
        ("channel_balance", "mids"),
        ("head_ms", "2"),
        ("head_mode", "extend"),
        ("itd_mode", "model"),
        ("head_radius", "9"),
        ("decay_per_channel", "true"),
        ("decay_channels", "FL:300,BR:250"),
        ("resample", "true"),
        ("fs", "44100"),
        ("jamesdsp", "true"),
        ("sofa", "true"),
        ("sofa_split_headphone_eq", "true"),
        ("layout_files", "listed"),
        ("layout_formats", "9.1.6,22.2"),
        ("missing_speakers", "neighbor"),
        ("lfe_mode", "all"),
        ("interactive_plots", "true"),
        ("vbass", "true"),
        ("vbass_mode", "manual"),
        ("vbass_freq", "120.9"),
        ("vbass_target", "harman"),
        ("vbass_hp", "20"),
        ("vbass_polarity", "invert"),
    ]);
    // In Studio the page had its four tabs switched on; the details of the steps
    // have no switch there.
    screen.put(&folds().map(|fold| (fold.id, "true")).collect::<Vec<_>>());
    let ours = screen.page(|page, _, cx| page.request(cx).ok().unwrap());
    let mut theirs: Value =
        serde_json::from_str(include_str!("../../tests/web-request.json")).unwrap();
    theirs["dir_path"] = json!(folder);
    let theirs = BrirRequest::from_json(&theirs).unwrap();
    assert_eq!(theirs.config.room_tuning2_mode, "120");
    assert!(theirs.config.room_tuning2_mimo);
    let ours = ours.checked().unwrap();
    let (mine, web) = (fields(&ours), fields(&theirs));
    let other = mine.iter().filter(|(name, value)| web[*name] != **value);
    let other: Vec<_> = other
        .map(|(name, value)| format!("{name}: {value}, and the Tauri page {}", web[name]))
        .collect();
    assert!(other.is_empty(), "{other:#?}");
    assert!(ours == theirs, "{:?} {:?}", ours.eq, theirs.eq);
}

/// What was said about one folder goes as soon as another is named.
#[gpui_kit::test]
async fn an_answer_about_another_folder_is_never_shown(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    let (first, second) = (
        screen.home.path().join("first"),
        screen.home.path().join("second"),
    );
    for folder in [&first, &second] {
        std::fs::create_dir(folder).unwrap();
    }
    std::fs::write(first.join("eq.csv"), "frequency,raw\n100,1\n1000,0\n").unwrap();
    let found = |screen: &mut Screen| {
        let name = |page: &mut Processing| page.eq_found()?.slots[0].name.clone();
        screen.page(|page, _, _| name(page))
    };
    screen.put(&[("dir_path", first.to_str().unwrap())]);
    screen.answered();
    assert_eq!(found(&mut screen).as_deref(), Some("eq.csv"));

    for folder in [&second, &first, &second] {
        screen.put(&[("dir_path", folder.to_str().unwrap())]);
        let short = Duration::from_millis(100);
        screen.cx.executor().advance_clock(short);
        assert!(screen.page(|page, _, _| page.eq_found().is_none()));
    }
    screen.answered();
    assert!(screen.page(|page, _, _| page.eq_found().is_some()));
    assert_eq!(found(&mut screen), None);
}

/// The page writes the assignment itself once the person has changed it. Left
/// alone it has to say what the service made of the names in the file.
#[test]
fn an_unchanged_assignment_is_the_one_of_the_service() {
    let folder = tempfile::tempdir().unwrap();
    let dirac = folder.path().join("room.liveproject");
    std::fs::write(&dirac, measurement_file::dirac_project(48_000)).unwrap();
    let fixtures = super::root().join("crates/impulcifer-io/tests/fixtures");
    let rew = fixtures.join("rew_two_irs_and_fr.mdat");
    let service = ImpulciferService::with_dependencies(
        Box::new(NoopHost),
        folder.path().join("settings.json"),
        Box::new(StandIn::new(1.0)),
        JobRegistry::new(),
        super::root().join("data"),
    );
    for path in [&dirac, &rew] {
        for purpose in [Purpose::Room, Purpose::Brir, Purpose::Headphones] {
            let path = path.to_str().unwrap();
            let read = |map: &str| {
                let service = service.operations();
                service
                    .inspect_measurement_file(path, map, purpose)
                    .unwrap()
            };
            let file = read("");
            let assigned = Assigned::automatic(&file);
            let map = assigned.map(&file);
            assert!(!map.is_empty(), "{path} {purpose:?}");
            let again = read(&map);
            assert!(!again.auto);
            assert_eq!(again.mapping, file.mapping, "{map}");
            assert_eq!(assigned.problem(&file), None, "{path} {purpose:?}");
        }
    }
}

/// Putting a file away for a moment does not undo the work of assigning it.
#[gpui_kit::test]
async fn an_assignment_outlives_its_file_being_put_away(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    let [file, other] = ["first", "second"].map(|name| {
        let path = screen.home.path().join(name).with_extension("liveproject");
        std::fs::write(&path, measurement_file::dirac_project(48_000)).unwrap();
        path.to_str().unwrap().to_owned()
    });
    let folder = screen.home.path().to_str().unwrap().to_owned();
    let map = |screen: &mut Screen| {
        screen.answered();
        let request = screen.page(|page, _, cx| page.request(cx).ok().unwrap());
        request.config.headphone_measurement_map
    };
    screen.put(&[
        ("dir_path", &folder),
        ("headphone_source", "file"),
        ("headphone_measurement_file", &file),
    ]);
    let automatic = map(&mut screen);
    screen.page(|page, window, cx| {
        let (file, mut swapped) = page.assignment(Purpose::Headphones).unwrap();
        swapped.cups.reverse();
        page.assign(file, swapped, window, cx);
    });
    let own = map(&mut screen);
    assert_ne!(own, automatic);

    for [away, back] in [
        [
            ("do_headphone_compensation", "false"),
            ("do_headphone_compensation", "true"),
        ],
        [("headphone_source", "folder"), ("headphone_source", "file")],
    ] {
        screen.put(&[away]);
        screen.answered();
        screen.put(&[back]);
        assert_eq!(map(&mut screen), own, "{back:?}");
    }
    screen.put(&[("headphone_measurement_file", &other)]);
    assert_eq!(map(&mut screen), automatic, "of another file");
}

fn recorder<R>(
    screen: &mut Screen,
    act: impl FnOnce(&mut Recorder, &mut Window, &mut Context<Recorder>) -> R,
) -> R {
    screen.with(|shell, window, cx| {
        let page = shell.read(cx).recorder().clone();
        page.update(cx, |page, cx| act(page, window, cx))
    })
}

/// Takes the request apart without `..`: a field that is new in the service does
/// not compile here until the page can fill it.
#[gpui_kit::test]
async fn the_recording_page_fills_every_field_of_a_recording(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(40.0), "en", cx).await;
    // A first take, which the next request compares itself with.
    screen.ask_to_record();
    screen.click("confirm");
    screen.wait_for_job(JobStatus::Succeeded);
    let folder = screen.home.path().join("recordings");
    let request = recorder(&mut screen, |page, window, cx| {
        page.set_everything(window, cx);
        page.asked_for(Mode::Speakers, cx)
    });
    let RecordingOptions {
        mode,
        share,
        channel_order,
        source,
        record_dir,
        input_device,
        output_device,
        host_api,
        channels,
        force_channels,
        append,
        debug_plots,
        // Set by the answer to a warning (an_output_with_too_few_channels...).
        confirm_warnings: _,
        // Set by a step of a guided plan, below.
        expected_azimuths: _,
        reference_measurements,
    } = request;
    assert_eq!(mode, Mode::Speakers);
    assert_eq!(share, SharePreference::Exclusive);
    assert_eq!(channel_order, ChannelOrder::Hdmi);
    let sweep = SweepSpec {
        speakers: vec!["BL".into(), "BR".into()],
        tracks: "7.1".into(),
        fs: 44_100,
        duration: 3.0,
    };
    assert_eq!(source, RecordingSource::Sweep(sweep));
    assert_eq!(record_dir, folder.to_str().unwrap());
    assert_eq!(input_device.as_deref(), Some(super::stand_in::MICROPHONES));
    assert_eq!(output_device.as_deref(), Some(super::stand_in::INTERFACE));
    assert_eq!(host_api.as_deref(), Some("Stand-in"));
    assert!((channels, force_channels, append, debug_plots) == (4, true, true, true));
    let heard: Vec<_> = reference_measurements
        .unwrap()
        .into_iter()
        .map(|take| take.speaker)
        .collect();
    assert_eq!(heard, ["FL", "FR"]);
    let headphones = recorder(&mut screen, |page, _, cx| {
        page.asked_for(Mode::Headphones, cx)
    });
    assert_eq!(headphones.mode, Mode::Headphones);
}

/// A step of a plan counts down first, can be called off meanwhile, and then
/// records its own speakers with the angles it expects them at.
#[gpui_kit::test]
async fn a_guided_step_counts_down_and_records_its_speakers(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(40.0), "en", cx).await;
    screen.go(Page::Recorder);
    let folder = screen.home.path().join("turning");
    recorder(&mut screen, |page, window, cx| {
        crate::form::enter(
            page.folder(),
            folder.to_str().unwrap().to_owned(),
            window,
            cx,
        );
    });
    screen.choose("recording-method", "down", 2);
    let seconds = |screen: &mut Screen| {
        screen.read(|shell, cx: &App| shell.recorder().read(cx).seconds_left())
    };
    let wait = |screen: &mut Screen, seconds| {
        let executor = screen.cx.executor();
        for _ in 0..seconds {
            executor.advance_clock(Duration::from_secs(1));
            screen.cx.run_until_parked();
        }
    };
    screen.click("record-step");
    wait(&mut screen, 3);
    assert_eq!(seconds(&mut screen), Some(5));
    screen.click("cancel-countdown");
    wait(&mut screen, 20);
    assert_eq!(seconds(&mut screen), None);
    assert_eq!(screen.job(), None);

    screen.with(|_, window, cx| {
        use gpui_kit::test::TestWindowExt as _;
        window.click(ElementId::from(("guided-step", 2_usize)), cx);
    });
    let azimuth = screen.read(|shell, cx| {
        let page = shell.recorder().read(cx);
        assert_eq!(page.guided_step(), 2);
        let request = page.asked_for(Mode::Speakers, cx);
        request.expected_azimuths.unwrap()
    });
    assert_eq!(
        azimuth.into_iter().collect::<Vec<_>>(),
        [("SL".into(), 90.0)]
    );
    screen.click("record-step");
    wait(&mut screen, 8);
    screen.wait_for_job(JobStatus::Succeeded);
    let result = screen.read(|shell, cx| shell.job(cx).unwrap().view.result.clone());
    let Some(JobResult::Recording(result)) = result else {
        panic!("no recording")
    };
    assert!(
        result.record_path.ends_with("SL.wav"),
        "{}",
        result.record_path
    );
    assert_eq!(recorder(&mut screen, |page, _, _| page.steps_heard()), 1);
    // The stand-in ears hear it at 30°, so the step has to be recorded again and
    // stays.
    assert!(!result.checks.is_empty());
    screen.cx.run_until_parked();
    let step = screen.read(|shell, cx| shell.recorder().read(cx).guided_step());
    assert_eq!(step, 2);
}

/// The countdown of a step stands in the dialog of the recording, so no other job
/// begins before that is closed. The news of a version waits for it as well.
#[gpui_kit::test]
async fn an_update_waits_for_the_dialog_of_a_recording(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(40.0), "en", cx).await;
    screen.go(Page::Recorder);
    let folder = screen.home.path().join("turning");
    recorder(&mut screen, |page, window, cx| {
        let folder = folder.to_str().unwrap().to_owned();
        crate::form::enter(page.folder(), folder, window, cx);
    });
    screen.choose("recording-method", "down", 2);
    screen.click("record-step");
    screen.with(|shell, window, cx| {
        let updates = shell.read(cx).updates().clone();
        updates.update(cx, |updates, cx| {
            let newer = UpdateInfo {
                update_available: true,
                current_version: "3.27.0".into(),
                latest_version: Some("3.28.0".into()),
                download_url: Some("https://example.com/setup.exe".into()),
                release_notes: None,
                release_url: None,
            };
            updates.heard(Ok(newer), window, cx);
            updates.download(window, cx);
        });
    });
    screen.cx.run_until_parked();
    assert_eq!(screen.busy(), None);
    assert!(screen.shows("cancel-countdown") && !screen.shows("later"));
    for _ in 0..8 {
        screen.cx.executor().advance_clock(Duration::from_secs(1));
        screen.cx.run_until_parked();
    }
    screen.wait_for_job(JobStatus::Succeeded);
    assert_eq!(screen.job().unwrap().0, JobKind::Recording);
    assert!(screen.shows("close-job") && !screen.shows("later"));
    screen.click("close-job");
    assert!(!screen.shows("job-sheet") && screen.shows("later"));
}

/// The countdown gives time to change things on the page, and a plan can be
/// chosen while a recording runs. Neither is about the recording under way.
#[gpui_kit::test]
async fn a_recording_stays_the_one_it_was_started_as(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(40.0), "en", cx).await;
    screen.go(Page::Recorder);
    screen.ask_to_record();
    screen.click("confirm");
    recorder(&mut screen, |page, window, cx| {
        page.turn("stereo", window, cx)
    });
    screen.wait_for_job(JobStatus::Succeeded);
    screen.cx.run_until_parked();
    let heard = recorder(&mut screen, |page, _, _| page.steps_heard());
    assert_eq!(heard, 0, "its checks went to the plan");
    screen.click("close-job");

    screen.click("record-step");
    let elsewhere = screen.home.path().join("elsewhere");
    recorder(&mut screen, |page, window, cx| {
        let folder = elsewhere.to_str().unwrap().to_owned();
        crate::form::enter(page.folder(), folder, window, cx);
    });
    for _ in 0..8 {
        screen.cx.executor().advance_clock(Duration::from_secs(1));
        screen.cx.run_until_parked();
    }
    screen.wait_for_job(JobStatus::Succeeded);
    let result = screen.read(|shell, cx| shell.job(cx).unwrap().view.result.clone());
    let Some(JobResult::Recording(result)) = result else {
        panic!("no recording")
    };
    let folder = screen.home.path().join("recordings");
    assert_eq!(result.record_dir, folder.to_str().unwrap());
}
