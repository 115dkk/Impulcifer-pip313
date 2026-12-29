//! The screens' one way to the service (ADR 0024, item 5). Every request works
//! on the background executor, a panic there comes back as an error, and an
//! answer that a newer request has overtaken never arrives.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use gpui_kit::{App, AppContext as _, AsyncApp, Context, Task, Window};
use impulcifer_jobs::registry::panic_message;
use impulcifer_service::operations::Operations;
use impulcifer_service::{HostAdapter, ImpulciferService};
use serde_json::{Map, Value, json};

use crate::strings::Words;

pub use impulcifer_service::operations::{
    Alignment, AudioDevice, AudioDevices, Bootstrap, BrirRequest, ChannelOrder, CheckResult,
    Confirmation, DetectedSweep, EarSide, EqChannels, EqChoice, EqChoices, EqCurves, EqFeed,
    EqFormat, EqInspection, EqSlot, EqSlotReport, EqSource, ExternalFormat, Frontend,
    HeadphoneAverage, JobEventData, JobResult, JobUpdate, JobView, LogLevel, LogLine, LowEnd,
    MeasuredResponse, Measurement, MeasurementFile, Mode, Preferences, ProjectLink, Purpose,
    RecorderProgressEvent, RecordingInspection, RecordingOptions, RecordingResult, RecordingSource,
    RecoveryOptions, RecoveryPlan, RecoveryResult, ReferenceMeasurement, ServiceError,
    ServiceErrorCode, Severity, Skin, SweepLayout, SweepLocations, SweepSpec, SystemInfo,
    TestSignalCheck, TestSignalVerdict, Theme as ThemeChoice, UpdateInfo, UpdateRequest,
};
pub use impulcifer_service::settings::LANGUAGES;
pub use impulcifer_service::update::install_kind::InstallKind;
pub use impulcifer_types::audio::{CancelToken, ShareMode, SharePreference};
pub use impulcifer_types::config::{DecaySpec, ProcessingConfig};
/// The speakers of the common layouts, which a decay of their own is offered for.
pub use impulcifer_types::constants::SPEAKER_NAMES_2X as DECAY_SPEAKERS;
pub use impulcifer_types::guided::GuidedTake;
pub use impulcifer_types::ipc::ErrorCode;
pub use impulcifer_types::job::{JobKind, JobStatus};
pub use impulcifer_types::layouts::{IMMERSIVE_LAYOUTS, SLOTS};

pub type Answer<T> = Result<T, ServiceError>;

/// A language's words, with the preferences they belong to.
pub struct Language {
    pub preferences: Preferences,
    pub words: Words,
}

type Work = Box<dyn FnOnce(&Operations) + Send>;

#[derive(Clone)]
pub struct Desk {
    operations: Arc<Operations>,
    /// Changes of the settings, done one after another in the order they came.
    in_order: Sender<Work>,
}

fn careful<T>(work: impl FnOnce() -> Answer<T>) -> Answer<T> {
    catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|panic| Err(ServiceError::internal(panic_message(&*panic))))
}

impl Desk {
    /// Call beside the window: it looks for the data folder and opens the audio
    /// backend. The second half carries what the service asks of the system; hand
    /// both to [`Desk::attend`].
    pub fn open() -> (Self, Errands) {
        Self::over(|host| {
            ImpulciferService::with_dependencies(
                host,
                impulcifer_service::settings::default_path(),
                impulcifer_audio_io::default_backend(),
                impulcifer_jobs::registry::JobRegistry::new(),
                crate::data_dir::find(),
            )
        })
    }

    pub fn over(
        service: impl FnOnce(Box<dyn HostAdapter>) -> ImpulciferService,
    ) -> (Self, Errands) {
        let (ask, opens) = async_channel::unbounded();
        let (in_order, changes) = async_channel::unbounded();
        let desk = Self {
            operations: Arc::new(service(Box::new(Host(ask))).into_operations()),
            in_order,
        };
        (desk, Errands { opens, changes })
    }

    /// Runs the errands of [`Desk::open`] for as long as the app lives.
    pub fn attend(&self, errands: Errands, cx: &mut App) {
        let Errands { opens, changes } = errands;
        let operations = Arc::clone(&self.operations);
        let saving = cx.background_spawn(async move {
            while let Ok(change) = changes.recv().await {
                let _ = careful(|| {
                    change(&operations);
                    Ok(())
                });
            }
        });
        let in_order = self.in_order.clone();
        let mut saving = Some(saving);
        cx.on_app_quit(move |_| {
            in_order.close();
            let saving = saving.take();
            async move {
                if let Some(saving) = saving {
                    saving.await;
                }
            }
        })
        .detach();
        cx.spawn(async move |cx: &mut AsyncApp| {
            while let Ok(open) = opens.recv().await {
                cx.update(|cx| match open {
                    Open::Path(path) => cx.open_with_system(&path),
                    Open::Page(url) => cx.open_url(&url),
                });
            }
        })
        .detach();
    }

    fn ask<T: Send + 'static>(
        &self,
        cx: &App,
        work: impl FnOnce(&Operations) -> Answer<T> + Send + 'static,
    ) -> Request<T> {
        let operations = Arc::clone(&self.operations);
        Request(cx.background_spawn(async move { careful(|| work(&operations)) }))
    }

    /// Like [`Self::ask`], after every change asked for before, and done even
    /// when nobody waits for the answer any more.
    fn ask_in_order<T: Send + 'static>(
        &self,
        cx: &App,
        work: impl FnOnce(&Operations) -> Answer<T> + Send + 'static,
    ) -> Request<T> {
        let (tell, told) = async_channel::bounded(1);
        // Closed only while the app quits, when no answer is waited for.
        let _ = self.in_order.try_send(Box::new(move |operations| {
            let _ = tell.try_send(careful(|| work(operations)));
        }));
        Request(cx.background_spawn(async move {
            told.recv()
                .await
                .unwrap_or_else(|_| Err(ServiceError::internal("the app is closing")))
        }))
    }

    // ---- What the app offers, and its preferences

    pub fn bootstrap(&self, cx: &App) -> Request<(Bootstrap, Language)> {
        self.ask(cx, |operations| {
            Ok((operations.bootstrap(), language(operations)))
        })
    }

    pub fn set_language(&self, code: &'static str, cx: &App) -> Request<Language> {
        self.ask_in_order(cx, move |operations| {
            operations.set_language(code)?;
            Ok(language(operations))
        })
    }

    pub fn save_theme(&self, theme: ThemeChoice) {
        self.save(move |operations| operations.set_theme(theme));
    }

    pub fn save_skin(&self, skin: Skin) {
        self.save(move |operations| operations.set_skin(skin));
    }

    pub fn save_frontend(&self, frontend: Frontend) {
        self.save(move |operations| operations.set_frontend(frontend));
    }

    fn save(&self, change: impl FnOnce(&Operations) + Send + 'static) {
        let _ = self.in_order.try_send(Box::new(change));
    }

    pub fn system_info(&self, cx: &App) -> Request<SystemInfo> {
        self.ask(cx, |operations| Ok(operations.system_info()))
    }

    // ---- Recording

    pub fn audio_devices(&self, host_api: Option<String>, cx: &App) -> Request<AudioDevices> {
        self.ask(cx, move |operations| {
            operations.list_audio_devices(host_api.as_deref())
        })
    }

    pub fn recording_path(
        &self,
        dir: String,
        mode: Mode,
        source: RecordingSource,
        append: bool,
        cx: &App,
    ) -> Request<String> {
        self.ask(cx, move |operations| {
            operations.resolve_recording_path(&dir, mode, source, append)
        })
    }

    pub fn start_recording(
        &self,
        request: RecordingOptions,
        withdrawn: CancelToken,
        cx: &App,
    ) -> Request<JobView> {
        self.ask(cx, move |operations| {
            operations.start_recording(request, &withdrawn)
        })
    }

    pub fn generate_sweep_set(&self, dir: String, cx: &App) -> Request<Vec<PathBuf>> {
        self.ask(cx, move |operations| operations.generate_sweep_set(&dir))
    }

    // ---- Processing

    pub fn start_brir(
        &self,
        request: BrirRequest,
        withdrawn: CancelToken,
        cx: &App,
    ) -> Request<JobView> {
        self.ask(cx, move |operations| {
            operations.start_brir(request, &withdrawn)
        })
    }

    pub fn detect_sweep(&self, dir: String, cx: &App) -> Request<DetectedSweep> {
        self.ask(cx, move |operations| operations.detect_sweep(&dir))
    }

    /// Reads a REW or Dirac Live file and assigns its responses by their names.
    pub fn inspect_measurement_file(
        &self,
        path: String,
        purpose: Purpose,
        cx: &App,
    ) -> Request<MeasurementFile> {
        self.ask(cx, move |operations| {
            operations.inspect_measurement_file(&path, "", purpose)
        })
    }

    pub fn inspect_brir_recording(
        &self,
        request: RecordingInspection,
        cx: &App,
    ) -> Request<SweepLocations> {
        self.ask(cx, move |operations| {
            operations.inspect_brir_recording(&request)
        })
    }

    pub fn inspect_eq(&self, dir: String, eq: EqChoices, cx: &App) -> Request<EqInspection> {
        self.ask(cx, move |operations| operations.inspect_eq(&dir, eq))
    }

    pub fn check_test_signal(
        &self,
        dir: String,
        check: TestSignalCheck,
        cx: &App,
    ) -> Request<TestSignalVerdict> {
        self.ask(cx, move |operations| {
            operations.check_test_signal(&dir, &check)
        })
    }

    // ---- Output recovery

    pub fn plan_recovery(
        &self,
        dir: String,
        options: RecoveryOptions,
        cx: &App,
    ) -> Request<RecoveryPlan> {
        self.ask(cx, move |operations| {
            operations.plan_output_recovery(&dir, &options)
        })
    }

    pub fn start_recovery(
        &self,
        dir: String,
        options: RecoveryOptions,
        withdrawn: CancelToken,
        cx: &App,
    ) -> Request<JobView> {
        self.ask(cx, move |operations| {
            operations.start_output_recovery(&dir, options, &withdrawn)
        })
    }

    // ---- Jobs

    pub fn cancel_job(&self, id: String, cx: &App) -> Request<JobView> {
        self.ask(cx, move |operations| operations.cancel_job(&id))
    }

    /// Reads a job on each time the service says that something changed, until
    /// it has ended. Changes made while the screen is busy arrive as one update.
    pub fn follow<V: 'static>(
        &self,
        id: String,
        cx: &Context<V>,
        news: impl Fn(&mut V, JobUpdate, &mut Context<V>) + 'static,
    ) -> Task<()> {
        let desk = self.clone();
        let mut changes = self.operations.subscribe_jobs();
        cx.spawn(async move |view, cx| {
            let mut after = 0;
            loop {
                changes.changed().await;
                let id = id.clone();
                let request = cx
                    .update(|cx| desk.ask(cx, move |operations| operations.job_update(&id, after)));
                let Ok(update) = request.0.await else {
                    return;
                };
                after = update.next_seq;
                let ended = update.job.status.is_terminal();
                if view.update(cx, |view, cx| news(view, update, cx)).is_err() || ended {
                    return;
                }
            }
        })
    }

    // ---- Folders and pages in other programs

    /// Shows a folder in the system's file manager, or the data folder.
    pub fn open_folder(&self, path: Option<String>, cx: &App) -> Request<String> {
        self.ask(cx, move |operations| {
            operations.open_folder(path.as_deref())
        })
    }

    pub fn open_link(&self, link: ProjectLink) {
        self.save(move |operations| {
            let _ = operations.open_link(link);
        });
    }

    // ---- Update

    pub fn check_for_updates(&self, cx: &App) -> Request<UpdateInfo> {
        self.ask(cx, Operations::check_for_updates)
    }

    pub fn start_update(
        &self,
        request: UpdateRequest,
        withdrawn: CancelToken,
        cx: &App,
    ) -> Request<JobView> {
        self.ask(cx, move |operations| {
            operations.start_update(request, &withdrawn)
        })
    }

    pub fn apply_update(&self, cx: &App) -> Request<()> {
        self.ask(cx, Operations::apply_pending_update)
    }
}

fn language(operations: &Operations) -> Language {
    let words = operations
        .catalogue()
        .strings
        .into_iter()
        .filter_map(|(key, text)| match text {
            Value::String(text) => Some((key, text.into())),
            _ => None,
        })
        .collect();
    Language {
        preferences: operations.preferences(),
        words,
    }
}

/// A request on its way.
#[must_use = "a request that nobody waits for is given up"]
pub struct Request<T>(Task<Answer<T>>);

impl<T: 'static> Request<T> {
    /// For an answer that matters whatever is asked after it. All others come
    /// through a [`Latest`].
    pub fn answer(self) -> Task<Answer<T>> {
        self.0
    }

    /// For a request that needs no answer: it runs to its end, and only a failure
    /// is heard of.
    pub fn or_tell(
        self,
        window: &Window,
        cx: &mut App,
        failed: impl FnOnce(ServiceError, &mut Window, &mut App) + 'static,
    ) {
        window
            .spawn(cx, async move |cx| {
                if let Err(error) = self.0.await {
                    let _ = cx.update(|window, cx| failed(error, window, cx));
                }
            })
            .detach();
    }
}

/// The newest request of one kind. Asking again gives up the one before: its
/// answer never reaches the screen, whichever comes back first.
#[derive(Default)]
pub struct Latest(Option<Task<()>>);

impl Latest {
    pub fn ask<V: 'static, T: 'static>(
        &mut self,
        request: Request<T>,
        window: &Window,
        cx: &mut Context<V>,
        then: impl FnOnce(&mut V, Answer<T>, &mut Window, &mut Context<V>) + 'static,
    ) {
        self.0 = Some(cx.spawn_in(window, async move |view, cx| {
            let answer = request.0.await;
            let _ = view.update_in(cx, |view, window, cx| {
                then(view, answer, window, cx);
                cx.notify();
            });
        }));
    }

    /// Asks once the person has stopped typing for a moment.
    pub fn ask_soon<V: 'static, T: 'static>(
        &mut self,
        window: &Window,
        cx: &mut Context<V>,
        request: impl FnOnce(&mut V, &mut Context<V>) -> Option<Request<T>> + 'static,
        then: impl FnOnce(&mut V, Answer<T>, &mut Window, &mut Context<V>) + 'static,
    ) {
        self.0 = Some(cx.spawn_in(window, async move |view, cx| {
            let pause = cx.background_executor().timer(Duration::from_millis(250));
            pause.await;
            let Ok(Some(request)) = view.update(cx, request) else {
                return;
            };
            let answer = request.0.await;
            let _ = view.update_in(cx, |view, window, cx| {
                then(view, answer, window, cx);
                cx.notify();
            });
        }));
    }

    pub fn give_up(&mut self) {
        self.0 = None;
    }

    pub fn is_waiting(&self) -> bool {
        self.0.as_ref().is_some_and(|task| !task.is_ready())
    }
}

/// A question about what stands on the page, asked again when that changes. The
/// answer always belongs to the question of now: while a new one is under way
/// there is none.
pub struct Check<Q, A> {
    asked: Option<Q>,
    waiting: Latest,
    pub answer: Option<Answer<A>>,
}

impl<Q, A> Default for Check<Q, A> {
    fn default() -> Self {
        Self {
            asked: None,
            waiting: Latest::default(),
            answer: None,
        }
    }
}

impl<Q: Clone + PartialEq + 'static, A: 'static> Check<Q, A> {
    /// Asks, if the question is another one than before. `None` asks nothing.
    /// `mine` finds this check in the view when the answer comes.
    pub fn follow<V: 'static>(
        &mut self,
        question: Option<Q>,
        window: &Window,
        cx: &mut Context<V>,
        ask: impl FnOnce(&V, Q, &App) -> Request<A> + 'static,
        mine: impl FnOnce(&mut V) -> &mut Self + 'static,
    ) {
        if self.asked == question {
            return;
        }
        self.asked = question.clone();
        self.answer = None;
        let Some(question) = question else {
            self.waiting.give_up();
            return;
        };
        self.waiting.ask_soon(
            window,
            cx,
            move |view, cx| Some(ask(view, question, cx)),
            move |view, answer, _, _| mine(view).answer = Some(answer),
        );
    }

    pub fn is_asked(&self) -> bool {
        self.asked.is_some()
    }

    /// The question with its answer, if that was not a refusal.
    pub fn settled(&self) -> Option<(&Q, &A)> {
        Some((self.asked.as_ref()?, self.found()?))
    }

    /// What the question was about has changed: it is asked again next time.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    #[cfg(test)]
    pub fn is_waiting(&self) -> bool {
        self.waiting.is_waiting()
    }

    /// The answer, if it was not a refusal.
    pub fn found(&self) -> Option<&A> {
        self.answer.as_ref()?.as_ref().ok()
    }
}

/// What the service asks of the system, to be done on the app's own thread.
enum Open {
    Path(PathBuf),
    Page(String),
}

pub struct Errands {
    opens: Receiver<Open>,
    changes: Receiver<Work>,
}

struct Host(Sender<Open>);

impl Host {
    fn hand_over(&self, open: Open) -> Result<(), String> {
        self.0.try_send(open).map_err(|error| error.to_string())
    }
}

/// The dialogs and the title bar belong to the window, so the service is never
/// asked for them here. An update outside Windows opens its page instead of
/// being downloaded (ADR 0024), so those two keep the refusal of the trait.
impl HostAdapter for Host {
    fn select_file(&self, _: &str) -> Option<String> {
        None
    }
    fn select_directory(&self) -> Option<String> {
        None
    }
    fn open_path(&self, path: &str) -> Result<(), String> {
        self.hand_over(Open::Path(path.into()))
    }
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.hand_over(Open::Page(url.into()))
    }
    fn apply_title_theme(&self, _: &str) {}
    fn shell_info(&self) -> Map<String, Value> {
        Map::from_iter([("shell".into(), json!("GPUI"))])
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Empty, IntoElement, Render, TestAppContext, WindowHandle};
    use impulcifer_audio_io::null_backend::NullBackend;
    use impulcifer_jobs::registry::JobRegistry;

    use super::*;

    #[derive(Default)]
    struct Asker {
        newest: Latest,
        answers: Vec<Answer<u32>>,
    }

    impl Render for Asker {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Empty
        }
    }

    impl Asker {
        fn ask(&mut self, request: Request<u32>, window: &Window, cx: &mut Context<Self>) {
            self.newest.ask(request, window, cx, |asker, answer, _, _| {
                asker.answers.push(answer)
            });
        }
    }

    fn asker(cx: &mut TestAppContext) -> (Desk, WindowHandle<Asker>) {
        let (desk, errands) = Desk::over(|host| {
            let nowhere = PathBuf::from("no such folder");
            let settings = nowhere.join("settings.json");
            let jobs = JobRegistry::new();
            ImpulciferService::with_dependencies(
                host,
                settings,
                Box::new(NullBackend),
                jobs,
                nowhere,
            )
        });
        cx.update(|cx| desk.attend(errands, cx));
        (desk, cx.add_window(|_, _| Asker::default()))
    }

    /// The order in which the answers come back differs with each iteration.
    #[gpui_kit::test(iterations = 20)]
    fn an_overtaken_answer_never_arrives(cx: &mut TestAppContext) {
        let (desk, window) = asker(cx);
        window
            .update(cx, |asker, window, cx| {
                for number in 1..=3 {
                    let request = desk.ask(cx, move |_| Ok(number));
                    asker.ask(request, window, cx);
                }
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |asker, _, _| {
                let answers: Vec<_> = asker.answers.drain(..).map(Result::unwrap).collect();
                assert_eq!(answers, [3]);
                assert!(!asker.newest.is_waiting());
            })
            .unwrap();
    }

    #[gpui_kit::test]
    fn a_panic_of_the_service_is_an_error_and_the_desk_works_on(cx: &mut TestAppContext) {
        let (desk, window) = asker(cx);
        window
            .update(cx, |asker, window, cx| {
                asker.ask(desk.ask(cx, |_| panic!("the backend broke")), window, cx);
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |asker, window, cx| {
                let error = asker.answers.remove(0).unwrap_err();
                assert_eq!(error.message, "the backend broke");
                desk.save(|_| panic!("the settings broke"));
                asker.ask(desk.ask_in_order(cx, |_| Ok(7)), window, cx);
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |asker, _, _| {
                assert!(matches!(asker.answers[..], [Ok(7)]))
            })
            .unwrap();
    }
}
