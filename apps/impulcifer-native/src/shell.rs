//! The window: which page and which skin are on it, the strip of the running job,
//! and what changes the look and the language of all of it.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::{Disableable as _, TitleBar, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::confirm::{self, Question};
use crate::desk::{
    Bootstrap, Desk, JobKind, JobStatus, LANGUAGES, Language, Latest, Preferences, Skin,
    ThemeChoice,
};
use crate::jobs::{self, JobNews, Jobs};
use crate::pages::Page;
use crate::pages::info::Info;
use crate::pages::processing::Processing;
use crate::pages::recorder::{Recorder, ShowEnd};
use crate::pages::recovery::Recovery;
use crate::pages::settings::{Chosen, Settings};
use crate::strings::{Strings, t, tf};
use crate::theme::{self, Colors};
use crate::updates::Updates;
use crate::{problem, skins, widgets};

actions!(impulcifer, [Quit]);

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
        let updates = cx.new(|cx| Updates::new(desk.clone(), boot.install_kind, jobs.clone(), cx));
        let recorder =
            cx.new(|cx| Recorder::new(desk.clone(), Rc::clone(&boot), jobs.clone(), window, cx));
        let processing =
            cx.new(|cx| Processing::new(desk.clone(), &boot, jobs.clone(), window, cx));
        let recovery = cx.new(|cx| Recovery::new(desk.clone(), jobs.clone(), window, cx));
        let settings = cx.new(|cx| Settings::new(desk.clone(), &preferences, window, cx));
        let info = cx.new(|cx| Info::new(desk.clone(), &boot, updates.clone(), window, cx));
        let subscriptions = vec![
            cx.observe(&recorder, |_, _, cx| cx.notify()),
            cx.subscribe(&recorder, |shell, _, _: &ShowEnd, _| {
                shell.scroll_of(Page::Recorder).scroll_to_bottom();
            }),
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
        theme::apply(dark, &self.preferences.language, cx);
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
            JobNews::Started(JobKind::Brir) => self.show_progress(window, cx),
            // The state of a recording is the last card of its page.
            JobNews::Playing | JobNews::Ended(JobKind::Recording) => {
                self.scroll_of(Page::Recorder).scroll_to_bottom();
            }
            _ => {}
        }
    }

    /// The progress and the log of a processing job. The dialog only shows them:
    /// the job goes on when it is closed, and the strip below brings it back.
    fn show_progress(&self, window: &mut Window, cx: &mut App) {
        let jobs = self.jobs.clone();
        let desk = self.desk.clone();
        window.defer(cx, move |window, cx| {
            window.open_dialog(cx, move |dialog, window, cx| {
                let running = jobs.read(cx).running().is_some();
                let close = if running {
                    "job_sheet_hide"
                } else {
                    "button_close"
                };
                let close = widgets::button("close-progress", t(cx, close))
                    .on_click(|_, window, cx| window.close_dialog(cx));
                let log = jobs.clone();
                let copy = widgets::button("copy-log", t(cx, "button_copy_log")).on_click(
                    move |_, _, cx| {
                        let text = log.read(cx).log_text(cx);
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    },
                );
                let footer = DialogFooter::new()
                    .child(copy)
                    .children(widgets::open_output(&jobs, &desk, cx))
                    .children(cancel_button(&jobs, cx))
                    .child(close);
                confirm::with_own_buttons(dialog)
                    .width(px(700.0))
                    .title(t(cx, "dialog_processing_title"))
                    .child(jobs::sheet(&jobs, window, cx))
                    .footer(footer)
            });
        });
    }

    fn scroll_of(&self, page: Page) -> &ScrollHandle {
        let at = Page::ALL.iter().position(|known| *known == page);
        &self.scrolls[at.unwrap_or(0)]
    }

    /// The job that is asked for or runs in one line on every page, and how a
    /// processing job ended until that is put away.
    fn strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = Colors::get(cx);
        let jobs = self.jobs.read(cx);
        let job = jobs.job().filter(|job| {
            let stays = job.is_running() || job.view.kind == JobKind::Brir;
            stays && jobs.asked().is_none()
        });
        let kind = jobs.asked().or(job.map(|job| job.view.kind))?;
        let line = match job {
            None => t(cx, "job_starting"),
            Some(_) if self.closing => t(cx, "closing_after_job"),
            Some(job) => jobs::state_line(job, cx),
        };
        let ink = match job.map(|job| job.view.status) {
            _ if self.closing => c.warning,
            Some(JobStatus::Failed) => c.danger,
            Some(JobStatus::Succeeded) => c.success,
            _ => c.muted,
        };
        let details = job.filter(|_| kind == JobKind::Brir).map(|_| {
            widgets::button("show-progress", t(cx, "action_show_progress"))
                .on_click(cx.listener(|shell, _, window, cx| shell.show_progress(window, cx)))
        });
        let dismiss = job.filter(|job| !job.is_running()).map(|_| {
            widgets::icon_button("dismiss-job", IconName::X, t(cx, "button_close")).on_click(
                cx.listener(|shell, _, _, cx| {
                    shell.jobs.update(cx, |jobs, cx| jobs.dismiss(cx));
                }),
            )
        });
        let words = h_flex()
            .flex_1()
            .min_w(px(220.0))
            .gap(theme::SPACE_3)
            .child(
                div()
                    .flex_none()
                    .font_weight(theme::LABEL)
                    .child(jobs::kind_name(kind, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(theme::TEXT_META)
                    .text_color(ink)
                    .child(line),
            );
        let bar = job.map(|job| {
            div()
                .w(px(200.0))
                .child(jobs::progress("strip-progress", job, cx))
        });
        let output = job.and_then(|_| widgets::open_output(&self.jobs, &self.desk, cx));
        Some(
            h_flex()
                .id("job-strip")
                .role(Role::Status)
                .w_full()
                .flex_none()
                .flex_wrap()
                .min_h(px(48.0))
                .px(theme::SPACE_5)
                .py(theme::SPACE_2)
                .gap(theme::SPACE_3)
                .border_t_1()
                .border_color(c.border)
                .bg(c.band)
                .child(words)
                .children(bar)
                .children(output)
                .children(details)
                .children(cancel_button(&self.jobs, cx))
                .children(dismiss)
                .into_any_element(),
        )
    }

    // ---- Closing

    /// Whether the window may close now. While a job runs or is about to, the
    /// person is asked first. A start is then withdrawn and a job cancelled, or
    /// waited for if it cannot be, and the app ends with it. Closing once more
    /// does not wait.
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
        // Outside the update of the shell, which the dialogs below may read.
        window.defer(cx, move |window, cx| {
            window.close_all_dialogs(cx);
            let question = Question {
                title: |cx| t(cx, "close_running_title"),
                about: Rc::new(move |cx| word(cx, "close_running_body", "close_waiting_body")),
                confirm: Rc::new(move |cx| {
                    confirm(cx, "close_running_confirm", "close_waiting_confirm")
                }),
                look,
            };
            confirm::ask(question, window, cx, move |window, cx| {
                let _ = shell.update(cx, |shell, cx| shell.end(window, cx));
            });
        });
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

fn cancel_button(jobs: &Entity<Jobs>, cx: &App) -> Option<AnyElement> {
    let this = jobs.read(cx);
    if this.busy_with().is_none() || !this.can_stop() {
        return None;
    }
    let job = this.running().filter(|_| this.asked().is_none());
    let stopping = job.is_some_and(|job| job.view.status == JobStatus::CancelRequested);
    let jobs = jobs.clone();
    Some(
        widgets::button("cancel-job", t(cx, "button_cancel"))
            .disabled(stopping)
            .on_click(move |_, window, cx| jobs.update(cx, |jobs, cx| jobs.cancel(window, cx)))
            .into_any_element(),
    )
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
        // The skins colour the strip below it, so it has no colour of its own.
        let title_bar = TitleBar::new()
            .bg(transparent_black())
            .border_color(transparent_black())
            .on_close_window(cx.listener(|shell, _, window, cx| shell.close(window, cx)));
        v_flex()
            .relative()
            .size_full()
            .bg(c.sheet)
            .text_color(c.text)
            .text_size(theme::TEXT_UI)
            .child(div().flex_1().min_h_0().w_full().child(body))
            .when_some(self.strip(cx), |column, strip| column.child(strip))
            .child(div().absolute().top_0().left_0().right_0().child(title_bar))
    }
}

#[cfg(test)]
impl Shell {
    pub fn recorder(&self) -> &Entity<Recorder> {
        &self.recorder
    }
    pub fn processing(&self) -> &Entity<Processing> {
        &self.processing
    }
    pub fn recovery(&self) -> &Entity<Recovery> {
        &self.recovery
    }
    pub fn jobs(&self) -> &Entity<Jobs> {
        &self.jobs
    }
    pub fn job<'a>(&self, cx: &'a App) -> Option<&'a jobs::Job> {
        self.jobs.read(cx).job()
    }
    pub fn is_closing(&self) -> bool {
        self.closing
    }
    pub fn preferences(&self) -> &Preferences {
        &self.preferences
    }
}
