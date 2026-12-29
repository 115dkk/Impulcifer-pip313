//! The window: which page and which skin are on it, the dialog of the job, and
//! what changes the look and the language of all of it.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dialog::{DialogFooter, DialogId};
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::{TitleBar, WindowExt as _, v_flex};
use gpui_kit::*;

use crate::confirm::{self, Question};
use crate::desk::{
    Bootstrap, Desk, JobKind, LANGUAGES, Language, Latest, Preferences, Skin, ThemeChoice,
};
use crate::jobs::{self, JobNews, Jobs};
use crate::pages::Page;
use crate::pages::info::Info;
use crate::pages::processing::Processing;
use crate::pages::recorder::{Counting, Recorder};
use crate::pages::recovery::Recovery;
use crate::pages::settings::{Chosen, Settings};
use crate::strings::{Strings, t, tf};
use crate::theme::{self, Colors};
use crate::updates::Updates;
use crate::{problem, sheet, skins, widgets};

actions!(impulcifer, [Quit]);

/// The Kit draws a dialog at ten and the number of dialogs below it.
const ABOVE_DIALOGS: usize = 100;

pub struct Shell {
    desk: Desk,
    jobs: Entity<Jobs>,
    updates: Entity<Updates>,
    recorder: Entity<Recorder>,
    processing: Entity<Processing>,
    recovery: Entity<Recovery>,
    settings: Entity<Settings>,
    info: Entity<Info>,

    preferences: Preferences,
    version: &'static str,
    page: Page,
    /// How far each page is scrolled.
    scrolls: [ScrollHandle; Page::ALL.len()],
    speaking: Latest,
    /// The dialog of a job, from the press on start until the person closes it.
    sheet: Option<DialogId>,
    /// The question that stands before the app ends during a job.
    question: Option<DialogId>,
    /// The person has said that the app may end with the job.
    closing: bool,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    pub fn new(
        desk: Desk,
        boot: Bootstrap,
        preferences: Preferences,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let boot = Rc::new(boot);
        let jobs = cx.new(|_| Jobs::new(desk.clone()));
        let updates =
            cx.new(|cx| Updates::new(desk.clone(), boot.install_kind, jobs.clone(), window, cx));
        let recorder =
            cx.new(|cx| Recorder::new(desk.clone(), Rc::clone(&boot), jobs.clone(), window, cx));
        let processing =
            cx.new(|cx| Processing::new(desk.clone(), &boot, jobs.clone(), window, cx));
        let recovery = cx.new(|cx| Recovery::new(desk.clone(), jobs.clone(), window, cx));
        let settings = cx.new(|cx| Settings::new(desk.clone(), &preferences, window, cx));
        let info = cx.new(|cx| {
            Info::new(
                desk.clone(),
                &boot,
                updates.clone(),
                jobs.clone(),
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.observe(&recorder, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &recorder,
                window,
                |shell, _, counting, window, cx| match counting {
                    Counting::Begun => shell.show_sheet(JobKind::Recording, window, cx),
                    Counting::CalledOff => shell.close_sheet(window, cx),
                },
            ),
            cx.observe(&processing, |_, _, cx| cx.notify()),
            cx.observe(&recovery, |_, _, cx| cx.notify()),
            cx.observe(&settings, |_, _, cx| cx.notify()),
            cx.observe(&info, |_, _, cx| cx.notify()),
            cx.observe(&jobs, |_, _, cx| cx.notify()),
            cx.subscribe_in(&jobs, window, Self::on_job),
            cx.subscribe_in(&settings, window, Self::on_choice),
            cx.observe_window_appearance(window, |shell, window, cx| {
                if shell.preferences.theme == ThemeChoice::System {
                    shell.apply_theme(window, cx);
                }
            }),
        ];
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            shell
                .update(cx, |shell, cx| shell.may_close(window, cx))
                .unwrap_or(true)
        });
        let (shell, own) = (cx.weak_entity(), window.window_handle());
        // For the whole app: a dialog stands beside the shell in the window, so
        // what is sent while one has the focus never passes through the shell.
        App::on_action(cx, move |_: &Quit, cx| {
            let shell = shell.clone();
            cx.defer(move |cx| {
                let _ = own.update(cx, |_, window, cx| {
                    shell.update(cx, |shell, cx| shell.close(window, cx))
                });
            });
        });
        let shell = Self {
            desk,
            jobs,
            updates,
            recorder,
            processing,
            recovery,
            settings,
            info,
            page: Page::Recorder,
            scrolls: std::array::from_fn(|_| ScrollHandle::new()),
            speaking: Latest::default(),
            sheet: None,
            question: None,
            closing: false,
            version: boot.version,
            _subscriptions: subscriptions,
            preferences,
        };
        if shell.preferences.first_run {
            shell.ask_language(window, cx);
        }
        shell
    }

    /// Looks for a newer version, as the old screen did at each start.
    pub fn look_for_updates(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.updates
            .update(cx, |updates, cx| updates.check(false, window, cx));
    }

    pub fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        cx.notify();
    }

    // ---- Look and language

    fn on_choice(
        &mut self,
        _: &Entity<Settings>,
        chosen: &Chosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *chosen {
            Chosen::Skin(skin) => {
                self.preferences.skin = skin;
                self.desk.save_skin(skin);
                self.apply_theme(window, cx);
            }
            Chosen::Frontend(frontend) => {
                self.preferences.frontend = frontend;
                self.desk.save_frontend(frontend);
            }
            Chosen::Theme(theme) => {
                self.preferences.theme = theme;
                self.desk.save_theme(theme);
                self.apply_theme(window, cx);
            }
            Chosen::Language(code) => self.speak(code, window, cx),
        }
        cx.notify();
    }

    fn apply_theme(&self, window: &Window, cx: &mut App) {
        let dark = theme::is_dark(self.preferences.theme, window.appearance());
        theme::apply(dark, self.preferences.skin, &self.preferences.language, cx);
    }

    fn speak(&mut self, code: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let request = self.desk.set_language(code, cx);
        self.speaking.ask(
            request,
            window,
            cx,
            |shell, answer, window, cx| match answer {
                Ok(language) => shell.put_into_words(language, window, cx),
                Err(error) => widgets::toast(&problem::problem(&error, cx), window, cx),
            },
        );
    }

    /// Everything on the screen in another language. The inputs stay as they are.
    fn put_into_words(&mut self, language: Language, window: &mut Window, cx: &mut Context<Self>) {
        self.preferences.language = language.preferences.language;
        cx.set_global(Strings(Arc::new(language.words)));
        set_menus(cx);
        self.apply_theme(window, cx);
        self.recorder
            .update(cx, |page, cx| page.translate(window, cx));
        self.processing
            .update(cx, |page, cx| page.translate(window, cx));
        let code = self.preferences.language.clone();
        self.settings.update(cx, |page, cx| {
            page.translate(window, cx);
            page.show_language(&code, window, cx);
        });
        cx.notify();
    }

    /// The question of the first start.
    fn ask_language(&self, window: &mut Window, cx: &mut Context<Self>) {
        let language = &self.preferences.language;
        let guessed = LANGUAGES.iter().position(|(code, _)| code == language);
        let picked = Rc::new(Cell::new(guessed.unwrap_or(0)));
        let shell = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let choose = {
                let picked = Rc::clone(&picked);
                Rc::new(move |window: &mut Window, cx: &mut App| {
                    let (code, _) = LANGUAGES[picked.get()];
                    let _ = shell.update(cx, |shell, cx| shell.speak(code, window, cx));
                })
            };
            window.open_dialog(cx, move |dialog, _, cx| {
                let picks = Rc::clone(&picked);
                let languages = RadioGroup::vertical("languages")
                    .selected_index(Some(picked.get()))
                    .children(LANGUAGES.map(|(code, name)| Radio::new(code).label(name)))
                    .on_change(move |at, window, _| {
                        picks.set(*at);
                        window.refresh();
                    });
                let (on_ok, on_enter) = (Rc::clone(&choose), Rc::clone(&choose));
                let on_escape = Rc::clone(&choose);
                let ok = widgets::main_button("choose-language", t(cx, "button_ok")).on_click(
                    move |_, window, cx| {
                        window.close_dialog(cx);
                        on_ok(window, cx);
                    },
                );
                dialog
                    .width(px(400.0))
                    .close_button(false)
                    .overlay_closable(false)
                    .title(t(cx, "dialog_select_language_title"))
                    .child(
                        v_flex()
                            .gap(theme::SPACE_4)
                            .child(widgets::muted(t(cx, "dialog_select_language_message"), cx))
                            .child(languages),
                    )
                    .footer(DialogFooter::new().child(ok))
                    .on_ok(move |_, window, cx| {
                        on_enter(window, cx);
                        true
                    })
                    .on_cancel(move |_, window, cx| {
                        on_escape(window, cx);
                        true
                    })
            });
        });
    }

    // ---- The job

    fn on_job(
        &mut self,
        _: &Entity<Jobs>,
        news: &JobNews,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match news {
            JobNews::Ended(_) if self.closing => cx.quit(),
            // A recording withdrawn earlier may answer while the app waits for
            // another job.
            JobNews::Withdrawn(kind)
                if self.closing && settles(*kind) && self.jobs.read(cx).running().is_none() =>
            {
                cx.quit();
            }
            JobNews::Asked(kind) | JobNews::Started(kind) | JobNews::Wanted(kind) => {
                self.show_sheet(*kind, window, cx);
            }
            JobNews::GivenUp if !self.closing && self.jobs.read(cx).running().is_none() => {
                self.close_sheet(window, cx);
            }
            JobNews::Questioned => self.close_sheet(window, cx),
            _ => {}
        }
    }

    /// Brings up the dialog of a job, which is asked for or runs or has ended. One
    /// that is there already turns to this job.
    fn show_sheet(&mut self, kind: JobKind, window: &mut Window, cx: &mut Context<Self>) {
        self.put_forward(Some(kind), cx);
        if self.sheet.is_some() {
            return;
        }
        let (shell, last) = (cx.entity(), Cell::new(kind));
        self.sheet = Some(window.open_dialog(cx, move |dialog, window, cx| {
            // It keeps what it says while it fades out.
            if let Some(kind) = shell.read(cx).jobs.read(cx).shown {
                last.set(kind);
            }
            sheet::build(dialog, &shell, last.get(), window, cx)
        }));
    }

    pub fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(sheet) = self.sheet.take() {
            window.close_dialog_by_id(sheet, cx);
            self.put_forward(None, cx);
        }
    }

    fn put_forward(&self, kind: Option<JobKind>, cx: &mut Context<Self>) {
        self.jobs.update(cx, |jobs, cx| {
            jobs.shown = kind;
            cx.notify();
        });
    }

    fn scroll_of(&self, page: Page) -> &ScrollHandle {
        let at = Page::ALL.iter().position(|known| *known == page);
        &self.scrolls[at.unwrap_or(0)]
    }

    pub fn recorder(&self) -> &Entity<Recorder> {
        &self.recorder
    }
    pub fn jobs(&self) -> &Entity<Jobs> {
        &self.jobs
    }
    pub fn updates(&self) -> &Entity<Updates> {
        &self.updates
    }
    pub fn desk(&self) -> &Desk {
        &self.desk
    }
    pub fn is_closing(&self) -> bool {
        self.closing
    }

    // ---- Closing

    /// Whether the window may close now. While a job runs or is about to, the
    /// person is asked first, above the dialog of the job. A start is then
    /// withdrawn and a job cancelled, or waited for if it cannot be, and the app
    /// ends with it. Closing once more does not wait.
    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let jobs = self.jobs.read(cx);
        let Some(kind) = jobs.busy_with().filter(|_| !self.closing) else {
            return true;
        };
        let look = if jobs.can_stop() {
            ButtonVariant::Danger
        } else {
            ButtonVariant::Primary
        };
        // A job can begin while the question stands there.
        let jobs = self.jobs.clone();
        let word = move |cx: &App, stops, waits| {
            let key = if jobs.read(cx).can_stop() {
                stops
            } else {
                waits
            };
            tf(cx, key, &[("job", &jobs::kind_name(kind, cx))])
        };
        let confirm = word.clone();
        let shell = cx.weak_entity();
        let question = Question {
            title: |cx| t(cx, "close_running_title"),
            about: Rc::new(move |cx| word(cx, "close_running_body", "close_waiting_body")),
            confirm: Rc::new(move |cx| {
                confirm(cx, "close_running_confirm", "close_waiting_confirm")
            }),
            look,
            over_job: true,
        };
        // One that still stands there from before would be below this one.
        if let Some(before) = self.question.take() {
            window.close_dialog_by_id(before, cx);
        }
        let asked = confirm::ask(question, window, cx, move |window, cx| {
            let _ = shell.update(cx, |shell, cx| shell.end(window, cx));
        });
        self.question = Some(asked);
        false
    }

    fn end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settles = self.jobs.read(cx).asked().is_some_and(settles);
        self.jobs.update(cx, |jobs, cx| jobs.cancel(window, cx));
        self.closing = settles || self.jobs.read(cx).running().is_some();
        if !self.closing {
            return cx.quit();
        }
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_close(window, cx) {
            window.remove_window();
        }
    }
}

/// Whether closing waits for the answer to a start of this kind. It comes quickly,
/// and a job that has begun must not be broken off. A recording may wait for a
/// device list that hangs, and can be broken off.
fn settles(kind: JobKind) -> bool {
    matches!(kind, JobKind::OutputRecovery | JobKind::Update)
}

/// The menu of the app where the system has one (macOS).
pub fn set_menus(cx: &mut App) {
    let quit = MenuItem::action(t(cx, "menu_quit"), Quit);
    cx.set_menus([Menu {
        name: "Impulcifer".into(),
        items: vec![quit],
        disabled: false,
    }]);
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let parts = match self.page {
            Page::Recorder => self.recorder.update(cx, |page, cx| page.parts(window, cx)),
            Page::Processing => self
                .processing
                .update(cx, |page, cx| page.parts(window, cx)),
            Page::Recovery => self.recovery.update(cx, |page, cx| page.parts(window, cx)),
            Page::Settings => self.settings.update(cx, |page, cx| page.parts(window, cx)),
            Page::Info => self.info.update(cx, |page, cx| page.parts(window, cx)),
        };
        let scroll = self.scroll_of(self.page).clone();
        let body = match self.preferences.skin {
            Skin::Stable => skins::stable(parts, self.page, &scroll, window, cx),
            Skin::Studio => skins::studio(parts, self.page, self.version, &scroll, window, cx),
        };
        let c = Colors::get(cx);
        // The skins colour what is below it, so it has no colour of its own.
        let title_bar = TitleBar::new()
            .bg(transparent_black())
            .border_color(transparent_black())
            .on_close_window(cx.listener(|shell, _, window, cx| shell.close(window, cx)));
        // Above every dialog, and nothing below it takes part in a press on it:
        // the window can be moved, put away and closed while a job runs.
        let title_bar = div()
            .id("window-strip")
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .child(title_bar);
        v_flex()
            .relative()
            .size_full()
            .bg(c.window)
            .text_color(c.text)
            .text_size(theme::TEXT_UI)
            .child(div().flex_1().min_h_0().w_full().child(body))
            .child(deferred(title_bar).with_priority(ABOVE_DIALOGS))
    }
}

#[cfg(test)]
impl Shell {
    pub fn processing(&self) -> &Entity<Processing> {
        &self.processing
    }
    pub fn recovery(&self) -> &Entity<Recovery> {
        &self.recovery
    }
    pub fn job<'a>(&self, cx: &'a App) -> Option<&'a jobs::Job> {
        self.jobs.read(cx).job()
    }
    pub fn settings(&self) -> &Entity<Settings> {
        &self.settings
    }
    pub fn preferences(&self) -> &Preferences {
        &self.preferences
    }
}
