#![allow(clippy::disallowed_methods, reason = "a test may wait")]

//! The whole screen over a real service, with devices that exist nowhere. GPUI's
//! test dispatcher runs the background work on the test's own thread and only
//! when told to; the jobs of the service run on theirs.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use gpui_kit::base::Root;
use gpui_kit::component::input::InputState;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, ElementId, Entity, TestAppContext, VisualTestContext,
    Window, px, size,
};
use impulcifer_jobs::registry::JobRegistry;
use impulcifer_service::ImpulciferService;
use impulcifer_service::settings::{LANGUAGES, catalog, default_path, saved_language};
use tempfile::TempDir;

use crate::desk::{Desk, JobKind, JobResult, JobStatus, Skin, ThemeChoice};
use crate::options;
use crate::pages::Page;
use crate::pages::settings::Chosen;
use crate::shell::Shell;

mod requests;
#[path = "../examples/stand_in/backend.rs"]
mod stand_in;
use stand_in::StandIn;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Screen<'a> {
    cx: &'a mut TestAppContext,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    /// The jobs of the service.
    registry: JobRegistry,
    /// Settings and recordings of this screen.
    home: TempDir,
}

impl<'a> Screen<'a> {
    async fn open(devices: StandIn, language: &str, cx: &'a mut TestAppContext) -> Self {
        // Jobs run on threads of their own and wake this one.
        cx.executor().allow_parking();
        let home = tempfile::tempdir().unwrap();
        let settings = home.path().join("settings.json");
        let saved = serde_json::json!({"language": language, "language_selected": true});
        std::fs::write(&settings, saved.to_string()).unwrap();
        cx.update(|cx| {
            crate::set_up(cx);
            cx.set_reduce_motion(true);
        });
        let registry = JobRegistry::new();
        let jobs = registry.clone();
        let (desk, errands) = Desk::over(|host| {
            ImpulciferService::with_dependencies(
                host,
                settings,
                Box::new(devices),
                jobs,
                root().join("data"),
            )
        });
        let (boot, preferences) = crate::get_ready(&desk, errands, &mut cx.to_async())
            .await
            .unwrap();
        let mut shell = None;
        // So tall that no control has to be scrolled to.
        let window = cx.open_window(size(px(1000.0), px(4000.0)), |window, cx| {
            let view = cx.new(|cx| Shell::new(desk, boot, preferences, window, cx));
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        Self {
            cx,
            window: window.into(),
            shell: shell.unwrap(),
            registry,
            home,
        }
    }

    fn with<R>(&mut self, act: impl FnOnce(&Entity<Shell>, &mut Window, &mut App) -> R) -> R {
        let shell = self.shell.clone();
        self.cx
            .update_window(self.window, |_, window, cx| {
                let result = act(&shell, window, cx);
                window.render_frame(cx);
                result
            })
            .unwrap()
    }

    fn read<R>(&mut self, look: impl FnOnce(&Shell, &App) -> R) -> R {
        self.with(|shell, _, cx| look(shell.read(cx), cx))
    }

    fn go(&mut self, page: Page) {
        self.with(|shell, _, cx| shell.update(cx, |shell, cx| shell.go(page, cx)));
    }

    /// Presses a control, and lets what it asks for come back.
    fn click(&mut self, id: &'static str) {
        self.press(id);
        self.cx.run_until_parked();
    }

    /// Presses a control. What it asks for stays under way, as if the service
    /// took its time.
    fn press(&mut self, id: &'static str) {
        self.with(|_, window, cx| window.click(id, cx));
    }

    /// Closes the window as its button does; false when it stays open.
    fn close(&mut self) -> bool {
        let mut window = VisualTestContext::from_window(self.window, self.cx);
        window.simulate_close()
    }

    fn busy(&mut self) -> Option<JobKind> {
        self.read(|shell, cx| shell.jobs().read(cx).busy_with())
    }

    /// Lets what is asked after a pause in typing come back.
    fn pause(&mut self) {
        let pause = Duration::from_millis(300);
        self.cx.executor().advance_clock(pause);
        self.cx.run_until_parked();
    }

    /// Chooses another entry of a list with the keyboard.
    fn choose(&mut self, id: &'static str, key: &str, times: usize) {
        self.click(id);
        self.with(|_, window, cx| {
            for _ in 0..times {
                window.press(key, cx);
            }
            window.press("enter", cx);
        });
        self.cx.run_until_parked();
    }

    fn type_into(&mut self, state: &Entity<InputState>, text: &str) {
        self.with(|_, window, cx| {
            crate::form::enter(state, text.to_owned(), window, cx);
        });
        self.cx.run_until_parked();
    }

    fn shows(&mut self, id: &'static str) -> bool {
        self.with(|_, window, _| window.try_find(id).is_some())
    }

    fn wait(&mut self, what: &str, until: impl Fn(&Shell, &App) -> bool) {
        let started = Instant::now();
        loop {
            self.cx.run_until_parked();
            if self.read(&until) {
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(240),
                "waited in vain: {what}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn job(&mut self) -> Option<(JobKind, JobStatus)> {
        self.read(|shell, cx| shell.job(cx).map(|job| (job.view.kind, job.view.status)))
    }

    fn wait_for_job(&mut self, status: JobStatus) {
        self.wait(&format!("a job that is {status:?}"), |shell, cx| {
            shell
                .job(cx)
                .is_some_and(|job| job.view.status == status || job.view.status.is_terminal())
        });
        assert_eq!(self.job().map(|(_, status)| status), Some(status));
    }

    /// Fills in a folder and starts to record, up to the question that stands
    /// before every recording.
    fn ask_to_record(&mut self) {
        let folder = self.home.path().join("recordings");
        let field = self.read(|shell, cx| shell.recorder().read(cx).folder().clone());
        self.type_into(&field, folder.to_str().unwrap());
        self.click("record");
        assert!(self.shows("confirm"));
    }
}

#[gpui_kit::test]
async fn a_recording_and_every_input_outlive_skin_theme_and_language(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    screen.go(Page::Processing);
    screen.put(&[("dir_path", "D:/measurement")]);
    screen.click("do_room_correction");
    let request = |shell: &Shell, cx: &App| {
        let page = shell.processing().read(cx);
        format!("{:?}", page.request(cx).ok().unwrap())
    };
    let before = screen.read(request);
    assert!(before.contains("do_room_correction: false"), "{before}");

    screen.go(Page::Recorder);
    screen.ask_to_record();
    screen.click("confirm");
    screen.wait("the first speaker", |shell, cx| {
        shell.job(cx).is_some_and(|job| job.sweep == 1)
    });
    let id = screen.read(|shell, cx| shell.job(cx).unwrap().view.job_id.clone());

    // The dialog of the recording is above the page, so not with the pointer.
    screen.with(|shell, _, cx| {
        let settings = shell.read(cx).settings().clone();
        settings.update(cx, |_, cx| {
            cx.emit(Chosen::Skin(Skin::Studio));
            cx.emit(Chosen::Theme(ThemeChoice::Light));
            cx.emit(Chosen::Language("ko"));
        });
    });
    screen.cx.run_until_parked();
    let looks = screen.read(|shell, _| {
        let now = shell.preferences();
        (now.skin, now.theme, now.language.clone())
    });
    assert_eq!(looks, (Skin::Studio, ThemeChoice::Light, "ko".to_owned()));
    let text = screen.with(|_, _, cx| crate::strings::t(cx, "sidebar_settings"));
    assert_eq!(
        text,
        catalog("ko").translate("sidebar_settings", &serde_json::json!({}))
    );

    assert_eq!(screen.read(request), before);
    let folder = screen.home.path().join("recordings");
    let kept = screen.read(|shell, cx| {
        let field = shell.recorder().read(cx).folder();
        field.read(cx).value().to_string()
    });
    assert_eq!(kept, folder.to_str().unwrap());

    // Still the same recording, which goes on and is cancelled from here.
    let at = screen.read(|shell, cx| shell.job(cx).unwrap().view.progress);
    screen.wait("the recording going on", |shell, cx| {
        shell.job(cx).unwrap().view.progress > at
    });
    assert!(screen.shows("job-sheet"));
    screen.click("cancel-job");
    screen.wait_for_job(JobStatus::Cancelled);
    let last = screen.read(|shell, cx| shell.job(cx).unwrap().view.job_id.clone());
    assert_eq!(last, id);
}

/// Nothing is run between the frames here, as if the audio system took its time:
/// the devices are asked for beside the window, never by drawing or by a click.
#[gpui_kit::test]
async fn pages_change_while_the_devices_are_still_being_listed(cx: &mut TestAppContext) {
    let devices = StandIn::new(1.0);
    let listed = devices.listed.clone();
    let mut screen = Screen::open(devices, "en", cx).await;
    for page in Page::ALL {
        screen.go(page);
    }
    screen.go(Page::Recorder);
    screen.with(|_, window, cx| window.click("refresh-devices", cx));
    screen.go(Page::Settings);
    assert_eq!(listed.load(Ordering::SeqCst), 0);
    screen.wait("the devices", |shell, cx| {
        shell.recorder().read(cx).devices().is_some()
    });
    assert_eq!(listed.load(Ordering::SeqCst), 1);
}

#[gpui_kit::test]
async fn an_output_with_too_few_channels_is_asked_about(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    let speakers = screen.read(|shell, cx| shell.recorder().read(cx).speakers().clone());
    screen.type_into(&speakers, "BL,BR");
    screen.with(|shell, window, cx| {
        shell.update(cx, |shell, cx| {
            let page = shell.recorder().clone();
            page.update(cx, |page, cx| page.layout().choose("7.1", window, cx));
        });
    });
    screen.ask_to_record();
    screen.click("confirm");
    assert_eq!(screen.job(), None);
    screen.click("cancel");
    assert!(!screen.shows("confirm"));
    assert_eq!(screen.job(), None);

    screen.click("record");
    screen.click("confirm");
    screen.click("confirm");
    screen.wait_for_job(JobStatus::Running);
    screen.click("cancel-job");
    screen.wait_for_job(JobStatus::Cancelled);
}

#[gpui_kit::test]
async fn closing_the_window_during_a_job_asks_first(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    screen.ask_to_record();
    screen.click("confirm");
    screen.wait_for_job(JobStatus::Running);

    assert!(!screen.close());
    screen.cx.run_until_parked();
    assert!(screen.shows("confirm") && screen.shows("job-sheet"));
    screen.click("cancel");
    assert_eq!(screen.job(), Some((JobKind::Recording, JobStatus::Running)));
    assert!(screen.shows("job-sheet"), "the dialog of the job is gone");

    // The menu of macOS asks too, whatever has the focus.
    screen.with(|_, window, cx| {
        use gpui_kit::component::WindowExt as _;
        window.open_dialog(cx, |dialog, _, _| dialog.title("Another dialog"));
    });
    screen.cx.run_until_parked();
    assert!(!screen.shows("confirm"));
    screen.cx.dispatch_action(screen.window, crate::shell::Quit);
    screen.cx.run_until_parked();
    screen.click("confirm");
    screen.wait_for_job(JobStatus::Cancelled);
}

/// It comes with the press on start and stays: nothing puts it away while the
/// job runs, and the person closes it after the end. The page brings it back.
#[gpui_kit::test]
async fn the_dialog_of_a_job_stays_until_it_is_closed_after_the_end(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(8.0), "en", cx).await;
    screen.ask_to_record();
    screen.press("confirm");
    assert_eq!(screen.job(), None);
    assert!(screen.shows("job-sheet") && screen.shows("cancel-job"));
    screen.wait_for_job(JobStatus::Running);
    let escape = |screen: &mut Screen| {
        screen.with(|_, window, cx| window.press("escape", cx));
        screen.cx.run_until_parked();
        screen.shows("job-sheet")
    };
    assert!(escape(&mut screen), "Escape put a running job away");
    assert!(!screen.shows("close-job"));
    screen.wait_for_job(JobStatus::Succeeded);
    assert!(screen.shows("close-job"));
    assert!(!escape(&mut screen));

    screen.click("show-result");
    screen.click("close-job");
    assert!(!screen.shows("job-sheet"));

    // A start that the service refuses says so there as well.
    screen.go(Page::Processing);
    screen.put(&[("dir_path", "no such folder")]);
    screen.click("generate-brir");
    screen.wait("the refusal", |shell, cx| {
        let jobs = shell.jobs().read(cx);
        jobs.refused(JobKind::Brir).is_some()
    });
    assert!(screen.shows("close-job"));
}

/// The mark after a label shows what there is to know under the pointer and when
/// the keyboard reaches it.
#[gpui_kit::test]
async fn an_explanation_opens_for_the_pointer_and_the_keyboard(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    let mark = ElementId::from((ElementId::from("recording-method"), "help"));
    let tip = ElementId::from((mark.clone(), "tip"));
    let shown = |window: &mut Window| window.try_find(tip.clone()).is_some();
    screen.with(|_, window, cx| {
        assert!(!shown(window));
        window.hover(mark.clone(), cx);
        window.render_frame(cx);
        assert!(shown(window), "not under the pointer");
        window.hover("record-folder", cx);
        window.render_frame(cx);
        assert!(!shown(window), "still there");
    });
    let reached = (0..60).any(|_| {
        screen.with(|_, window, cx| {
            window.press("tab", cx);
            window.render_frame(cx);
            shown(window)
        })
    });
    assert!(reached, "the keyboard does not reach it");
}

/// Listing the devices can take long, and a start waits for it. Here nothing of
/// the service runs until the test lets it.
#[gpui_kit::test]
async fn a_start_can_be_withdrawn_from_the_press_on(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    screen.ask_to_record();
    screen.press("confirm");
    assert_eq!(screen.busy(), Some(JobKind::Recording));
    assert!(!screen.close(), "closed without asking");
    screen.press("cancel");
    screen.press("cancel-job");
    assert_eq!(screen.busy(), None);
    screen.cx.run_until_parked();
    assert_eq!(screen.job(), None);
    assert!(screen.registry.active().is_none());

    // One that had begun when it was withdrawn is stopped at once.
    screen.click("record");
    screen.press("confirm");
    while screen.registry.active().is_none() {
        assert!(screen.cx.executor().tick());
    }
    assert_eq!(screen.job(), None);
    screen.press("cancel-job");
    screen.wait_for_job(JobStatus::Cancelled);
}

/// Neither an update nor a recovery can be cancelled. The app says so, waits for
/// it to end, and does not when it is closed once more.
#[gpui_kit::test]
async fn closing_waits_for_a_job_that_cannot_be_stopped(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    let (finish, finished) = std::sync::mpsc::channel::<()>();
    let job = screen.registry.start(JobKind::Update, false, move |_| {
        let _ = finished.recv();
        Ok(serde_json::Value::Null)
    });
    let job = job.unwrap();
    screen.with(|shell, _, cx| {
        let jobs = shell.read(cx).jobs().clone();
        jobs.update(cx, |jobs, cx| jobs.follow(job.into(), cx));
    });
    assert!(!screen.shows("cancel-job"));
    assert!(!screen.close());
    screen.cx.run_until_parked();
    assert!(!screen.read(|shell, _| shell.is_closing()));
    screen.click("confirm");
    assert!(screen.read(|shell, _| shell.is_closing()));
    assert_eq!(screen.job(), Some((JobKind::Update, JobStatus::Running)));
    assert!(screen.close(), "waits although it was closed once more");
    finish.send(()).unwrap();
    screen.wait_for_job(JobStatus::Succeeded);
}

/// What is restored is what stands on the page as missing, never what was missing
/// for another folder or with other options.
#[gpui_kit::test]
async fn only_the_plan_of_now_can_be_restored(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let tracks = impulcifer_types::constants::HEXADECAGONAL_TRACK_ORDER;
    let tracks = tracks.iter().map(|name| {
        let mut response = vec![0.0; 4800];
        response[100] = if name.starts_with("F") { 0.5 } else { 0.0 };
        response
    });
    let tracks: Vec<_> = tracks.collect();
    impulcifer_io::write_wav(&folder.path().join("hrir.wav"), 48_000, &tracks, 32).unwrap();
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    screen.go(Page::Recovery);
    let field = screen.read(|shell, cx| shell.recovery().read(cx).folder().clone());
    screen.type_into(&field, folder.path().to_str().unwrap());
    screen.pause();
    screen.press("include-hangloose");
    screen.press("restore");
    assert_eq!(screen.busy(), None);
    screen.pause();
    // Closed when it has begun and the service has not said so yet: the app waits
    // for the files.
    screen.press("restore");
    let begun = folder.path().join("Hangloose");
    while screen.registry.active().is_none() && !begun.exists() {
        assert!(screen.cx.executor().tick());
    }
    assert!(!screen.close());
    screen.press("confirm");
    assert!(screen.read(|shell, _| shell.is_closing()));
    screen.wait_for_job(JobStatus::Succeeded);
    let result = screen.read(|shell, cx| shell.job(cx).unwrap().view.result.clone());
    let Some(JobResult::OutputRecovery(result)) = result else {
        panic!("no recovery")
    };
    let created = result.created_files;
    assert!(
        created.iter().any(|file| file.contains("Hangloose")),
        "{created:?}"
    );
}

fn demo() -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    for entry in std::fs::read_dir(root().join("data/demo")).unwrap() {
        let path = entry.unwrap().path();
        std::fs::copy(&path, folder.path().join(path.file_name().unwrap())).unwrap();
    }
    folder
}

/// Every file below `folder`, without the time that the README names.
fn files(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let time = regex::Regex::new(r"\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}").unwrap();
    let mut files = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in std::fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let mut bytes = std::fs::read(&path).unwrap();
            if path.ends_with("README.md") {
                let text = String::from_utf8(bytes).unwrap();
                assert!(time.is_match(&text));
                bytes = time.replace(&text, "now").into_owned().into_bytes();
            }
            let name = path.strip_prefix(folder).unwrap();
            files.push((name.to_string_lossy().into_owned(), bytes));
        }
    }
    files.sort();
    files
}

#[gpui_kit::test]
async fn an_untouched_brir_page_writes_the_files_of_the_cli(cx: &mut TestAppContext) {
    let (here, there) = (demo(), demo());
    let before = files(here.path()).len();
    // The CLI speaks the language of the person's own settings.
    let language = saved_language(&default_path());
    let mut screen = Screen::open(StandIn::new(1.0), &language, cx).await;
    screen.go(Page::Processing);
    screen.put(&[("dir_path", here.path().to_str().unwrap())]);
    screen.click("generate-brir");
    screen.wait_for_job(JobStatus::Succeeded);
    // Its report comes first, the log is one press away.
    assert!(screen.shows("job-report"));
    let lines = screen.read(|shell, cx| shell.job(cx).unwrap().lines.len());
    screen.click("copy-log");
    let log = screen.cx.read_from_clipboard().unwrap().text().unwrap();
    assert!(lines > 10 && log.lines().count() >= lines, "{log}");

    let command = ["impulcifer", "--dir_path", there.path().to_str().unwrap()];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = impulcifer_cli::run(&command.map(str::to_owned), &mut out, &mut err);
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));

    let (ours, theirs) = (files(here.path()), files(there.path()));
    assert!(ours.len() > before);
    let names = |files: &[(String, Vec<u8>)]| -> Vec<String> {
        files.iter().map(|(name, _)| name.clone()).collect()
    };
    assert_eq!(names(&ours), names(&theirs));
    for ((name, ours), (_, theirs)) in ours.iter().zip(&theirs) {
        assert!(ours == theirs, "{name} is not the same");
    }
}

/// A path from the system's dialog is looked up like a typed one, and what was
/// asked about the folder before it is forgotten.
#[gpui_kit::test]
async fn the_target_of_a_recording_follows_the_folder_that_was_picked(cx: &mut TestAppContext) {
    let mut screen = Screen::open(StandIn::new(1.0), "en", cx).await;
    let field = screen.read(|shell, cx| shell.recorder().read(cx).folder().clone());
    let (first, second) = (
        screen.home.path().join("first"),
        screen.home.path().join("second"),
    );
    screen.type_into(&field, first.to_str().unwrap());
    screen.with(|_, window, cx| {
        window.click((ElementId::from("record-folder"), "browse"), cx);
    });
    screen
        .cx
        .simulate_path_prompt_response(|_| Some(vec![second]));
    screen.cx.run_until_parked();
    screen.pause();
    let landing = screen.read(|shell, cx| {
        let page = shell.recorder().read(cx);
        page.landing().map(str::to_owned)
    });
    let landing = landing.unwrap();
    assert!(landing.contains("second"), "{landing}");
}

fn sources() -> Vec<(String, String)> {
    let mut sources = Vec::new();
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.ends_with("tests") || path.ends_with("tests.rs") {
                continue;
            } else if path.is_dir() {
                folders.push(path);
            } else {
                let source = std::fs::read_to_string(&path).unwrap();
                sources.push((path.to_string_lossy().into_owned(), source));
            }
        }
    }
    sources
}

/// Explanations go through `Help`, which only a tooltip can show. A text that is
/// looked up by itself would stand on the page.
#[test]
fn no_page_draws_an_explanation_outside_a_tooltip() {
    // What a choice of the person does to it: they warn, and only then.
    let warnings = [
        "hint_room_tuning2_high_needs_facts",
        "tooltip_remove_silent_channels",
    ];
    let drawn =
        r#"\bt\(\s*cx,\s*"((?:hint|tooltip|about)_[a-z0-9_]+|[a-z_]+_(?:hint|desc|tooltip))""#;
    let drawn = regex::Regex::new(drawn).unwrap();
    let mut found = Vec::new();
    for (path, source) in sources() {
        let keys = drawn.captures_iter(&source).map(|key| key[1].to_owned());
        let keys = keys.filter(|key| !warnings.contains(&key.as_str()));
        found.extend(keys.map(|key| format!("{path}: {key}")));
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// A key that is missing would stand on the screen as it is.
#[test]
fn every_text_of_the_screen_is_in_the_catalogue_of_every_language() {
    // A name in one of these calls is one of the service's.
    let shape = r#"(\b(?:text|seconds|get)\()?"([a-z][a-z0-9]*(?:_[a-z0-9]+)+)""#;
    let shape = regex::Regex::new(shape).unwrap();
    let placeholder = regex::Regex::new(r"\{([a-z_]+)\}").unwrap();
    let mut named = BTreeSet::new();
    for (_, source) in sources() {
        let found = shape.captures_iter(&source);
        let found = found.filter(|found| found.get(1).is_none());
        named.extend(found.map(|found| found[2].to_owned()));
    }
    let english = catalog("en").strings;
    // The other names in the code: options of the job and gaps in a text.
    let ids: BTreeSet<&str> = options::blocks()
        .flat_map(|block| {
            let switch = block.switch.iter().map(|switch| switch.id);
            let folds = block.folds.iter().map(|fold| fold.id);
            let options = block.options().map(|option| option.id);
            switch.chain(folds).chain(options)
        })
        .chain(options::CARDS.iter().map(|card| card.id))
        // Kinds of an error of the service.
        .chain(["share_mode_refused", "share_mode_unavailable"])
        .collect();
    let gaps: BTreeSet<String> = english
        .values()
        .filter_map(|text| text.as_str())
        .flat_map(|text| {
            placeholder
                .captures_iter(text)
                .map(|found| found[1].to_owned())
        })
        .collect();
    named.retain(|name| {
        english.contains_key(name) || !(ids.contains(name.as_str()) || gaps.contains(name))
    });
    assert!(named.len() > 250, "found only {}", named.len());
    for (language, _) in LANGUAGES {
        let catalog = catalog(language);
        let missing: Vec<_> = named
            .iter()
            .filter(|name| !catalog.strings.contains_key(name.as_str()))
            .collect();
        assert!(missing.is_empty(), "{language}: {missing:?}");
    }
}

/// `problem.rs` translates an error of the service by its English message. One
/// that has been reworded would be shown in English again.
#[test]
fn translated_errors_are_still_worded_so_by_the_service() {
    let quoted = regex::Regex::new(r#""([A-Z][^"]+\.)""#).unwrap();
    let source = include_str!("problem.rs");
    let messages: Vec<&str> = quoted
        .captures_iter(source)
        .map(|found| found.get(1).unwrap().as_str())
        .collect();
    assert!(messages.len() > 8, "found only {messages:?}");
    let mut service = String::new();
    let mut folders = vec![root().join("crates/impulcifer-service/src")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                service.push_str(&std::fs::read_to_string(path).unwrap());
            }
        }
    }
    let gone: Vec<_> = messages
        .iter()
        .filter(|message| !service.contains(&format!("\"{message}\"")))
        .collect();
    assert!(gone.is_empty(), "{gone:?}");
}
