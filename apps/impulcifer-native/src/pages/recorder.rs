//! Playing the sweep and recording it: devices, files, options, and how each
//! speaker came out.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariant};
use gpui_kit::component::input::InputState;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Card, Parts};
use crate::confirm::{self, Question};
use crate::desk::{
    AudioDevice, AudioDevices, Bootstrap, Confirmation, Desk, JobKind, JobResult, JobStatus,
    Latest, LogLevel, Mode, RecordingOptions, RecordingResult, RecordingSource, Severity,
    SweepSpec,
};
use crate::form::{Choice, Say, enter, number, on_typing, text_input, typed};
use crate::jobs::{self, Job, Jobs};
use crate::problem::{Trouble, problem};
use crate::strings::{label, t, tf};
use crate::theme::{self, Colors};
use crate::widgets::{self, NUMBER_WIDTH, Pick, field, note, row, rows, wide_row};

pub struct Recorder {
    desk: Desk,
    boot: Rc<Bootstrap>,
    jobs: Entity<Jobs>,

    devices: Option<AudioDevices>,
    listing: Latest,
    /// Why the devices could not be listed.
    no_devices: Option<Trouble>,
    host_api: Choice,
    output: Choice,
    input: Choice,

    source: Choice,
    speakers: Entity<InputState>,
    layout: Choice,
    rate: Entity<InputState>,
    seconds: Entity<InputState>,
    play_file: Entity<InputState>,
    folder: Entity<InputState>,
    /// Where the recording would land.
    landing: Option<String>,
    looking: Latest,

    force_channels: bool,
    channels: Entity<InputState>,
    append: bool,
    debug_plots: bool,

    generating: Latest,
    generated: Option<Result<(usize, String), Trouble>>,
    starting: Latest,
    refused: Option<Trouble>,
    _subscriptions: Vec<Subscription>,
}

/// Channel counts that stand for a known set of speakers.
const KNOWN_CHANNELS: [(u16, &str, &str); 3] = [
    (
        14,
        "message_channel_guidance_standard",
        "FL,FR,FC,BL,BR,SL,SR",
    ),
    (
        22,
        "message_channel_guidance_atmos_704",
        "FL,FR,FC,BL,BR,SL,SR,TFL,TFR,TBL,TBR",
    ),
    (
        26,
        "message_channel_guidance_atmos_706",
        "FL,FR,FC,BL,BR,SL,SR,TFL,TFR,TBL,TBR,TSL,TSR",
    ),
];

fn default_device() -> Vec<(SharedString, Say)> {
    vec![("".into(), Say::Key("option_device_default"))]
}

fn device_entries<'a>(devices: impl Iterator<Item = &'a AudioDevice>) -> Vec<(SharedString, Say)> {
    let mut entries = default_device();
    entries.extend(devices.map(|device| {
        let name = SharedString::from(device.name.clone());
        (name.clone(), Say::Text(name))
    }));
    entries
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl Recorder {
    pub fn new(
        desk: Desk,
        boot: Rc<Bootstrap>,
        jobs: Entity<Jobs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let sweep = &boot.sweep_defaults;
        let layouts = boot
            .sweep_layouts
            .iter()
            .map(|layout| {
                let immersive = boot.immersive_layouts.iter().find(|i| i.id == layout.id);
                let name = immersive.map_or(layout.id, |immersive| immersive.name);
                (layout.id.into(), Say::Text(name.into()))
            })
            .collect();
        let sources = [
            ("default", "option_sweep_default"),
            ("custom", "option_sweep_custom"),
            ("file", "option_sweep_file"),
        ];
        let sources = sources
            .map(|(value, key)| (value.into(), Say::Key(key)))
            .to_vec();
        let any_host = vec![("".into(), Say::Key("option_device_auto"))];

        let mut page = Self {
            host_api: Choice::new(any_host, "", window, cx),
            output: Choice::new(default_device(), "", window, cx),
            input: Choice::new(default_device(), "", window, cx),
            source: Choice::new(sources, "default", window, cx),
            speakers: text_input(&sweep.speakers.join(","), window, cx),
            layout: Choice::new(layouts, &sweep.tracks, window, cx),
            rate: text_input(&sweep.fs.to_string(), window, cx),
            seconds: text_input(&sweep.duration.to_string(), window, cx),
            play_file: text_input("", window, cx),
            folder: text_input("", window, cx),
            channels: text_input("14", window, cx),
            desk,
            boot: Rc::clone(&boot),
            jobs: jobs.clone(),
            devices: None,
            listing: Latest::default(),
            no_devices: None,
            landing: None,
            looking: Latest::default(),
            force_channels: false,
            append: false,
            debug_plots: false,
            generating: Latest::default(),
            generated: None,
            starting: Latest::default(),
            refused: None,
            _subscriptions: Vec::new(),
        };
        let mut subscriptions = vec![
            cx.observe(&jobs, |_, _, cx| cx.notify()),
            page.host_api.on_choice(window, cx, |page, _, window, cx| {
                page.list_devices(window, cx);
            }),
            page.source
                .on_choice(window, cx, |page, _, window, cx| page.look(window, cx)),
            page.layout
                .on_choice(window, cx, |page, _, window, cx| page.look(window, cx)),
        ];
        for text in [
            &page.speakers,
            &page.rate,
            &page.seconds,
            &page.play_file,
            &page.folder,
        ] {
            subscriptions.push(on_typing(text, window, cx, |page, window, cx| {
                page.look(window, cx);
            }));
        }
        page._subscriptions = subscriptions;
        page.list_devices(window, cx);
        page
    }

    pub fn translate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for choice in [
            &mut self.host_api,
            &mut self.output,
            &mut self.input,
            &mut self.source,
            &mut self.layout,
        ] {
            choice.translate(window, cx);
        }
    }

    // ---- Devices

    fn list_devices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let api = Some(self.host_api.value(cx).to_string()).filter(|api| !api.is_empty());
        let request = self.desk.audio_devices(api, cx);
        self.listing.ask(
            request,
            window,
            cx,
            |page, answer, window, cx| match answer {
                Ok(devices) => page.offer_devices(devices, window, cx),
                Err(error) => page.no_devices = Some(error.into()),
            },
        );
    }

    fn offer_devices(
        &mut self,
        devices: AudioDevices,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut hosts = vec![("".into(), Say::Key("option_device_auto"))];
        hosts.extend(devices.host_apis.iter().map(|name| {
            let name = SharedString::from(name.clone());
            (name.clone(), Say::Text(name))
        }));
        self.host_api.offer(hosts, window, cx);
        let all = &devices.devices;
        let outputs = device_entries(all.iter().filter(|device| device.max_output_channels > 0));
        let inputs = device_entries(all.iter().filter(|device| device.max_input_channels > 0));
        self.output.offer(outputs, window, cx);
        self.input.offer(inputs, window, cx);
        self.devices = Some(devices);
        self.no_devices = None;
    }

    // ---- What would be recorded

    fn source(&self, mode: Mode, cx: &App) -> Result<RecordingSource, Trouble> {
        let source = self.source.value(cx);
        if source == "file" {
            return Ok(RecordingSource::File(typed(&self.play_file, cx)));
        }
        let mut sweep = SweepSpec::default();
        if mode == Mode::Speakers {
            sweep.speakers = typed(&self.speakers, cx)
                .split(',')
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty())
                .collect();
            sweep.tracks = self.layout.value(cx).to_string();
        }
        if source == "custom" {
            let wrong = || Trouble::Said("error_test_signal_manual_invalid");
            let rate = number(&typed(&self.rate, cx)).ok_or_else(wrong)?;
            // The service names the rates it takes.
            sweep.fs = rate.round().clamp(0.0, f64::from(u32::MAX)) as u32;
            sweep.duration = number(&typed(&self.seconds, cx)).ok_or_else(wrong)?;
        }
        Ok(RecordingSource::Sweep(sweep))
    }

    fn request(&self, mode: Mode, cx: &App) -> Result<RecordingOptions, Trouble> {
        let folder = typed(&self.folder, cx);
        if folder.is_empty() {
            return Err(Trouble::Said("message_record_folder_required"));
        }
        let device = |choice: &Choice| Some(choice.value(cx).to_string()).filter(|v| !v.is_empty());
        let mut request = RecordingOptions::new(mode, self.source(mode, cx)?, folder);
        request.host_api = device(&self.host_api);
        request.output_device = device(&self.output);
        request.input_device = device(&self.input);
        request.debug_plots = self.debug_plots;
        if mode == Mode::Speakers {
            request.append = self.append;
            request.force_channels = self.force_channels;
            if self.force_channels {
                let channels = number(&typed(&self.channels, cx))
                    .ok_or(Trouble::NotANumber("label_force_channels"))?;
                request.channels = channels.round().clamp(0.0, f64::from(u16::MAX)) as u16;
            }
        }
        Ok(request)
    }

    /// Looks up where the recording would land.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refused = None;
        self.looking.ask_soon(
            window,
            cx,
            |page, cx| {
                let request = page.request(Mode::Speakers, cx).ok();
                if request.is_none() {
                    page.landing = None;
                    cx.notify();
                }
                let request = request?;
                let RecordingOptions {
                    record_dir,
                    source,
                    append,
                    ..
                } = request;
                Some(
                    page.desk
                        .recording_path(record_dir, Mode::Speakers, source, append, cx),
                )
            },
            |page, answer, _, _| page.landing = answer.ok(),
        );
    }

    fn use_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let layout = self.layout.value(cx);
        let layouts = &self.boot.sweep_layouts;
        let speakers = layouts
            .iter()
            .find(|known| layout == known.id)
            .and_then(|layout| layout.speakers.as_ref());
        if let Some(speakers) = speakers {
            enter(&self.speakers, speakers.join(","), window, cx);
        }
    }

    // ---- Recording

    /// Checks the request, asks the person, and records.
    pub fn record(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.refused = None;
        cx.notify();
        let request = match self.request(mode, cx) {
            Ok(request) => request,
            Err(trouble) => {
                self.refused = Some(trouble);
                return;
            }
        };
        let landing = self.desk.recording_path(
            request.record_dir.clone(),
            mode,
            request.source.clone(),
            request.append,
            cx,
        );
        self.starting.ask(
            landing,
            window,
            cx,
            move |page, answer, window, cx| match answer {
                Ok(landing) => page.confirm_setup(request, landing, window, cx),
                Err(error) => page.refused = Some(error.into()),
            },
        );
    }

    fn confirm_setup(
        &mut self,
        request: RecordingOptions,
        landing: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (title, about): (fn(&App) -> SharedString, _) = match request.mode {
            Mode::Speakers => (
                |cx| t(cx, "message_start_recording_title"),
                "message_recording_setup_info",
            ),
            Mode::Headphones => (
                |cx| t(cx, "message_record_headphones_title"),
                "message_record_headphones_confirm",
            ),
        };
        let setup = request.clone();
        let question = Question {
            title,
            about: Rc::new(move |cx| {
                let device = |name: &Option<String>| match name {
                    Some(name) => name.clone(),
                    None => t(cx, "option_device_default").to_string(),
                };
                let channels = if setup.force_channels {
                    setup.channels
                } else {
                    2
                };
                tf(
                    cx,
                    about,
                    &[
                        ("play_file", &played(&setup.source, cx)),
                        ("record_file", &landing),
                        ("input_device", &device(&setup.input_device)),
                        ("output_device", &device(&setup.output_device)),
                        ("channels", &channels.to_string()),
                        ("share_mode", &t(cx, "option_share_auto")),
                    ],
                )
            }),
            confirm: |cx| t(cx, "studio_record_start"),
            look: ButtonVariant::Primary,
        };
        let page = cx.weak_entity();
        confirm::ask(question, window, cx, move |window, cx| {
            let _ = page.update(cx, |page, cx| page.start(request, window, cx));
        });
    }

    fn start(&mut self, request: RecordingOptions, window: &mut Window, cx: &mut Context<Self>) {
        let started = self.desk.start_recording(request.clone(), cx);
        jobs::start(
            &mut self.starting,
            &self.jobs,
            started,
            window,
            cx,
            move |page, error, window, cx| match &error.confirmation {
                Some(warning) => page.confirm_warning(request, (**warning).clone(), window, cx),
                None => page.refused = Some(error.into()),
            },
        );
    }

    /// Something the person should decide about first, such as an output with
    /// too few channels.
    fn confirm_warning(
        &mut self,
        mut request: RecordingOptions,
        warning: Confirmation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let question = Question {
            title: |cx| t(cx, "message_warning"),
            about: Rc::new(move |cx| warning_text(&warning, cx)),
            confirm: |cx| t(cx, "action_record_anyway"),
            look: ButtonVariant::Primary,
        };
        let page = cx.weak_entity();
        confirm::ask(question, window, cx, move |window, cx| {
            request.confirm_warnings = true;
            let _ = page.update(cx, |page, cx| page.start(request, window, cx));
        });
    }

    /// Writes the playback files for a surround recording into a folder.
    fn generate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = cx.weak_entity();
        widgets::pick(Pick::Folder, window, cx, move |folder, window, cx| {
            let _ = page.update(cx, |page, cx| {
                page.generated = None;
                let request = page.desk.generate_sweep_set(folder.clone(), cx);
                page.generating
                    .ask(request, window, cx, move |page, answer, window, cx| {
                        let files = match answer {
                            Ok(files) => files,
                            Err(error) => {
                                page.generated = Some(Err(error.into()));
                                return;
                            }
                        };
                        if let Some(first) = files.first() {
                            let first = first.to_string_lossy().into_owned();
                            enter(&page.play_file, first, window, cx);
                        }
                        page.generated = Some(Ok((files.len(), folder)));
                    });
                cx.notify();
            });
        });
    }

    // ---- What stands on the page

    pub fn parts(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Parts {
        Parts {
            title: t(cx, "studio_recorder_title"),
            subtitle: t(cx, "studio_recorder_subtitle"),
            trouble: self.refused.as_ref().map(|trouble| trouble.problem(cx)),
            actions: self.actions(cx),
            cards: vec![
                Card {
                    title: t(cx, "section_audio_devices"),
                    aside: Some(self.refresh_button(cx)),
                    body: self.devices_card(cx),
                },
                Card {
                    title: t(cx, "section_files"),
                    aside: None,
                    body: self.files_card(cx),
                },
                Card {
                    title: t(cx, "section_recording_options"),
                    aside: None,
                    body: self.options_card(cx),
                },
                Card {
                    title: t(cx, "section_recording_status"),
                    aside: None,
                    body: self.status_card(cx),
                },
            ],
        }
    }

    fn actions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let running = self.jobs.read(cx).running();
        // The strip of the job has the button that cancels it.
        let busy = running.is_some_and(|job| job.view.kind == JobKind::Recording);
        let ready =
            self.boot.capabilities.recording && running.is_none() && !self.starting.is_waiting();
        let record = |button: Button, mode: Mode, cx: &mut Context<Self>| {
            button
                .disabled(!ready)
                .on_click(cx.listener(move |page, _, window, cx| page.record(mode, window, cx)))
                .into_any_element()
        };
        let headphones = widgets::button("record-headphones", t(cx, "action_record_headphones"));
        let speakers = widgets::main_button("record", t(cx, "studio_record_start")).loading(busy);
        vec![
            record(headphones, Mode::Headphones, cx),
            record(speakers, Mode::Speakers, cx),
        ]
    }

    fn refresh_button(&self, cx: &mut Context<Self>) -> AnyElement {
        widgets::icon_button(
            "refresh-devices",
            gpui_kit::assets::IconName::RefreshCw,
            t(cx, "button_refresh_devices"),
        )
        .loading(self.listing.is_waiting())
        .on_click(cx.listener(|page, _, window, cx| {
            page.list_devices(window, cx);
            cx.notify();
        }))
        .into_any_element()
    }

    fn devices_card(&self, cx: &App) -> AnyElement {
        let mut lines = Vec::new();
        let mut choice = |id: &'static str, key: &'static str, choice: &Choice| {
            let label = label(cx, key);
            let select = choice.select(id, label.clone());
            lines.push(wide_row(label, None, select, cx));
        };
        if self
            .devices
            .as_ref()
            .is_some_and(|devices| devices.host_apis.len() > 1)
        {
            choice("host-api", "label_host_api", &self.host_api);
        }
        choice("output-device", "label_playback_device", &self.output);
        choice("input-device", "label_recording_device", &self.input);
        if let Some(trouble) = &self.no_devices {
            lines.push(widgets::problem_note(&trouble.problem(cx), cx).into_any_element());
        }
        rows(lines, cx).into_any_element()
    }

    fn files_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let source = self.source.value(cx);
        let source_label = label(cx, "label_sweep_source");
        let mut lines = vec![wide_row(
            source_label.clone(),
            None,
            self.source.select("sweep-source", source_label),
            cx,
        )];
        if source == "file" {
            let label = label(cx, "label_file_to_play");
            lines.push(wide_row(
                label.clone(),
                None,
                widgets::path_field("play-file", label, &self.play_file, Pick::Audio, cx),
                cx,
            ));
        } else {
            let speakers = label(cx, "label_sweep_speakers");
            lines.push(wide_row(
                speakers.clone(),
                None,
                field("sweep-speakers", speakers, &self.speakers),
                cx,
            ));
            lines.push(self.layout_row(cx));
        }
        if source == "custom" {
            for (id, key, state) in [
                ("sweep-rate", "label_sweep_fs", &self.rate),
                ("sweep-seconds", "label_sweep_duration", &self.seconds),
            ] {
                let label = label(cx, key);
                let field = div().w(NUMBER_WIDTH).child(field(id, label.clone(), state));
                lines.push(row(label, None, field, cx));
            }
        }
        let folder = label(cx, "label_record_to_folder");
        let landing = self
            .landing
            .as_ref()
            .map(|path| tf(cx, "label_record_resolved_path", &[("path", path)]));
        lines.push(wide_row(
            folder.clone(),
            landing,
            widgets::path_field("record-folder", folder, &self.folder, Pick::Folder, cx),
            cx,
        ));
        lines.push(self.sweep_set_row(cx));
        rows(lines, cx).into_any_element()
    }

    fn layout_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let label = label(cx, "label_sweep_layout");
        let chosen = self.layout.value(cx);
        let whole = self
            .boot
            .sweep_layouts
            .iter()
            .any(|layout| chosen == layout.id && layout.speakers.is_some());
        let control = v_flex()
            .w_full()
            .gap(theme::SPACE_2)
            .child(self.layout.select("sweep-layout", label.clone()))
            .when(whole, |column| {
                column.child(h_flex().child(
                    widgets::button("use-layout", t(cx, "button_sweep_use_layout")).on_click(
                        cx.listener(|page, _, window, cx| {
                            page.use_layout(window, cx);
                        }),
                    ),
                ))
            });
        wide_row(label, None, control, cx)
    }

    fn sweep_set_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = widgets::button("sweep-set", t(cx, "button_generate_14ch_sweep_set"))
            .loading(self.generating.is_waiting())
            .disabled(self.generating.is_waiting())
            .on_click(cx.listener(|page, _, window, cx| page.generate(window, cx)));
        v_flex()
            .w_full()
            .gap(theme::SPACE_2)
            .child(h_flex().child(button))
            .children(self.generated.as_ref().map(|outcome| match outcome {
                Ok((count, folder)) => {
                    let values = [("count", count.to_string()), ("folder", folder.clone())];
                    let values = values.each_ref().map(|(name, text)| (*name, text.as_str()));
                    note(
                        Severity::Info,
                        tf(cx, "message_sweep_set_complete", &values),
                        None,
                        cx,
                    )
                }
                Err(trouble) => widgets::problem_note(&trouble.problem(cx), cx),
            }))
            .into_any_element()
    }

    fn options_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let force = label(cx, "label_force_channels");
        let mut lines = vec![row(
            force.clone(),
            Some(self.channel_guidance(cx)),
            h_flex()
                .gap(theme::SPACE_3)
                .when(self.force_channels, |line| {
                    line.child(div().w(NUMBER_WIDTH).child(field(
                        "channels",
                        force.clone(),
                        &self.channels,
                    )))
                })
                .child(widgets::switch(
                    "force-channels",
                    force,
                    self.force_channels,
                    cx.listener(|page, on, _, cx| {
                        page.force_channels = *on;
                        cx.notify();
                    }),
                )),
            cx,
        )];
        let append = t(cx, "checkbox_append_to_file");
        lines.push(row(
            append.clone(),
            None,
            widgets::switch(
                "append",
                append,
                self.append,
                cx.listener(|page, on, window, cx| {
                    page.append = *on;
                    page.look(window, cx);
                    cx.notify();
                }),
            ),
            cx,
        ));
        let plots = t(cx, "checkbox_debug_plots");
        lines.push(row(
            plots.clone(),
            None,
            widgets::switch(
                "debug-plots",
                plots,
                self.debug_plots,
                cx.listener(|page, on, _, cx| {
                    page.debug_plots = *on;
                    cx.notify();
                }),
            ),
            cx,
        ));
        rows(lines, cx).into_any_element()
    }

    fn channel_guidance(&self, cx: &App) -> SharedString {
        if !self.force_channels {
            return t(cx, "message_using_default_recording");
        }
        let channels = number(&typed(&self.channels, cx)).unwrap_or(0.0) as u16;
        let (key, list) = KNOWN_CHANNELS
            .iter()
            .find(|(known, _, _)| *known == channels)
            .map(|(_, key, list)| (*key, *list))
            .unwrap_or(match channels {
                0 => ("message_channel_guidance_invalid", ""),
                _ => ("message_channel_guidance_custom", ""),
            });
        tf(
            cx,
            key,
            &[
                ("channels", &channels.to_string()),
                ("speakers", &(channels / 2).to_string()),
                ("speaker_list", list),
            ],
        )
    }

    fn status_card(&self, cx: &App) -> AnyElement {
        let column = v_flex().w_full().py(theme::SPACE_3).gap(theme::SPACE_3);
        let Some(job) = self.jobs.read(cx).of(JobKind::Recording) else {
            return column
                .child(widgets::muted(t(cx, "recording_status_ready"), cx))
                .into_any_element();
        };
        let result = match &job.view.result {
            Some(JobResult::Recording(result)) => Some(&**result),
            _ => None,
        };
        if let (JobStatus::Failed, Some(error)) = (job.view.status, &job.view.error) {
            return column
                .child(widgets::problem_note(&problem(error, cx), cx))
                .into_any_element();
        }
        let event = job.recording.as_ref();
        let timing = event.filter(|_| job.is_running()).and_then(|event| {
            (event.phase == "recording").then(|| {
                tf(
                    cx,
                    "recording_status_recording",
                    &[
                        ("elapsed", &clock(event.elapsed)),
                        ("duration", &clock(event.duration)),
                    ],
                )
            })
        });
        column
            .child(
                v_flex()
                    .gap(px(2.0))
                    .child(
                        div()
                            .font_weight(theme::LABEL)
                            .text_size(theme::TEXT_UI)
                            .line_height(px(20.0))
                            .child(match result {
                                Some(_) => t(cx, "recording_status_complete"),
                                None => jobs::state_line(job, cx),
                            }),
                    )
                    .children(timing.map(|text| widgets::muted(text, cx)))
                    .children(result.map(|result| widgets::muted(summary(result, cx), cx))),
            )
            .child(jobs::progress("recording-progress", job, cx))
            .child(speakers(job, result, cx))
            .children(findings(job, result, cx))
            .into_any_element()
    }
}

/// What a recording plays, in words.
fn played(source: &RecordingSource, cx: &App) -> SharedString {
    match source {
        RecordingSource::File(path) => path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(path)
            .to_owned()
            .into(),
        RecordingSource::Sweep(sweep) => tf(
            cx,
            "label_sweep_generated_summary",
            &[
                ("speakers", &sweep.speakers.join(",")),
                ("tracks", &sweep.tracks),
                ("fs", &sweep.fs.to_string()),
                ("duration", &sweep.duration.to_string()),
            ],
        ),
    }
}

fn warning_text(warning: &Confirmation, cx: &App) -> SharedString {
    match warning {
        Confirmation::OutputChannelsShort {
            device,
            available,
            required,
            first,
            last,
            missing,
            layout,
        } => tf(
            cx,
            "warning_output_channels_short",
            &[
                ("device", device),
                ("available", &available.to_string()),
                ("required", &required.to_string()),
                ("first", &first.to_string()),
                ("last", &last.to_string()),
                ("missing", &missing.join(", ")),
                ("layout", layout),
            ],
        ),
        Confirmation::HeadphonesMono => t(cx, "message_headphones_mono_warning"),
        Confirmation::ChannelCountMismatch {
            expected_speakers,
            selected_channels,
        } => tf(
            cx,
            "message_channel_mismatch_body",
            &[
                ("expected_speakers", &expected_speakers.len().to_string()),
                ("speaker_names", &expected_speakers.join(", ")),
                (
                    "expected_channels",
                    &(expected_speakers.len() * 2).to_string(),
                ),
                ("selected_channels", &selected_channels.to_string()),
            ],
        ),
    }
}

fn summary(result: &RecordingResult, cx: &App) -> SharedString {
    let file = result
        .record_path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(&result.record_path);
    let Some(summary) = &result.summary else {
        return tf(
            cx,
            "recording_status_summary_unavailable",
            &[("file", file)],
        );
    };
    tf(
        cx,
        "recording_status_summary",
        &[
            ("file", file),
            ("channels", &summary.channels.to_string()),
            ("duration", &clock(summary.duration)),
            ("peak_db", &format!("{:.1}", summary.peak_db)),
            ("active", &summary.active_channels.to_string()),
            ("total", &summary.channels.to_string()),
        ],
    )
}

/// One tile for each speaker of the sweep: how far it is, and once the recording
/// is saved how loud it came out.
fn speakers(job: &Job, result: Option<&RecordingResult>, cx: &App) -> Div {
    let c = Colors::get(cx);
    let event = job.recording.as_ref();
    let names = event.map_or(&[][..], |event| &event.speakers);
    let now = event
        .filter(|event| job.is_running() && event.speaker.is_some())
        .and_then(|event| event.segment_progress);
    h_flex()
        .w_full()
        .flex_wrap()
        .gap(theme::SPACE_2)
        .children(names.iter().enumerate().map(|(at, name)| {
            let measured = result.and_then(|result| {
                result
                    .measurements
                    .iter()
                    .find(|measurement| measurement.speaker == *name)
            });
            let active = now.filter(|_| at + 1 == job.sweep);
            let over = result.is_some() || (active.is_none() && at < job.sweep);
            let share = active.unwrap_or(if over { 1.0 } else { 0.0 });
            let state = match measured {
                Some(measured) => tf(
                    cx,
                    "speaker_level",
                    &[
                        ("peak", &format!("{:.1}", measured.peak_db)),
                        ("snr", &format!("{:.0}", measured.snr_db)),
                    ],
                ),
                None if active.is_some() => t(cx, "speaker_state_recording"),
                None if over => t(cx, "speaker_state_done"),
                None => t(cx, "speaker_state_waiting"),
            };
            v_flex()
                .id(("speaker", at))
                .role(Role::Group)
                .aria_label(SharedString::from(format!("{name}: {state}")))
                .w(px(148.0))
                .px(theme::SPACE_3)
                .py(theme::SPACE_2)
                .gap(px(6.0))
                .rounded(theme::RADIUS)
                .border_1()
                .border_color(if active.is_some() {
                    c.accent_ink
                } else {
                    c.border
                })
                .child(widgets::code(name.clone(), cx).font_weight(theme::LABEL))
                .child(
                    div().h(px(4.0)).w_full().rounded_full().bg(c.track).child(
                        div()
                            .h_full()
                            .rounded_full()
                            .w(relative(share as f32))
                            .bg(c.accent_ink),
                    ),
                )
                .child(
                    div()
                        .text_size(theme::TEXT_BADGE)
                        .text_color(c.muted)
                        .child(state),
                )
        }))
}

/// What the checks of the recording found, and warnings of its log.
fn findings(job: &Job, result: Option<&RecordingResult>, cx: &App) -> Vec<Div> {
    let mut notes: Vec<Div> = job
        .lines
        .iter()
        .filter(|line| line.level == LogLevel::Warning)
        .filter_map(|line| {
            let text = jobs::filled(line.key.as_deref()?, &line.args, cx);
            Some(note(Severity::Warning, text, None, cx))
        })
        .collect();
    let checks = result.map_or(&[][..], |result| &result.checks);
    notes.extend(checks.iter().map(|check| {
        let mut values = check.values.clone();
        values
            .entry("speaker")
            .or_insert_with(|| check.speaker.clone().into());
        note(
            check.severity,
            jobs::filled(&check.key, &values, cx),
            None,
            cx,
        )
    }));
    notes
}

#[cfg(test)]
impl Recorder {
    pub fn folder(&self) -> &Entity<InputState> {
        &self.folder
    }
    pub fn speakers(&self) -> &Entity<InputState> {
        &self.speakers
    }
    pub fn layout(&self) -> &Choice {
        &self.layout
    }
    pub fn devices(&self) -> Option<&AudioDevices> {
        self.devices.as_ref()
    }
    pub fn landing(&self) -> Option<&str> {
        self.landing.as_deref()
    }
}
