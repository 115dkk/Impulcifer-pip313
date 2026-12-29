//! Playing the sweep and recording it: the method, devices, files, options, and
//! how each speaker came out.

mod guided;

use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariant};
use gpui_kit::component::input::InputState;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Card, Parts};
use crate::confirm::{self, Question};
use crate::desk::{
    AudioDevice, AudioDevices, Bootstrap, ChannelOrder, CheckResult, Confirmation, Desk, JobKind,
    JobResult, JobStatus, Latest, LogLevel, Measurement, Mode, RecordingOptions, RecordingResult,
    RecordingSource, ReferenceMeasurement, Severity, ShareMode, SharePreference, SweepLayout,
    SweepSpec,
};
use crate::form::{Choice, Say, enter, number, on_typing, text_input, typed, whole};
use crate::jobs::{self, Job, JobNews, Jobs};
use crate::problem::{Sentence, Trouble, problem};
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
    share: Choice,

    /// Whether every speaker stands in its place or the person turns.
    method: Choice,
    /// The layout that the turning measures.
    target: Choice,
    guided: guided::Guided,

    source: Choice,
    speakers: Entity<InputState>,
    layout: Choice,
    channel_order: Choice,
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

    /// What this run of the app has recorded, by folder: the checks compare a new
    /// recording with it.
    heard: HashMap<String, Vec<Measurement>>,

    generating: Latest,
    generated: Option<Result<(usize, String), Trouble>>,
    /// Where the recording would land, for the question before it.
    placing: Latest,
    refused: Option<Trouble>,
    _subscriptions: Vec<Subscription>,
}

/// A recording as the person asked for it, and the step of a plan that it is.
/// What is entered afterwards does not change it.
#[derive(Clone)]
struct Take {
    request: RecordingOptions,
    step: Option<guided::StepKey>,
}

/// The end of the page has something to show, such as the step to turn to.
pub struct ShowEnd;

impl EventEmitter<ShowEnd> for Recorder {}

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

/// What can be played. A file cannot follow a plan that turns the listener.
fn sources(files: bool) -> Vec<(SharedString, Say)> {
    let mut sources = vec![
        ("default".into(), Say::Key("option_sweep_default")),
        ("custom".into(), Say::Key("option_sweep_custom")),
    ];
    if files {
        sources.push(("file".into(), Say::Key("option_sweep_file")));
    }
    sources
}

fn keyed(entries: &[(&'static str, &'static str)]) -> Vec<(SharedString, Say)> {
    let entries = entries.iter();
    entries
        .map(|&(value, key)| (value.into(), Say::Key(key)))
        .collect()
}

fn share_key(preference: SharePreference) -> &'static str {
    match preference {
        SharePreference::Auto => "option_share_auto",
        SharePreference::Exclusive => "option_share_exclusive",
        SharePreference::Shared => "option_share_shared",
    }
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
        let shares = boot.capabilities.share_modes.iter();
        let shares = shares
            .map(|share| (share.as_str().into(), Say::Key(share_key(*share))))
            .collect();
        let methods = keyed(&[
            ("fixed", "option_plan_fixed"),
            ("mono", "option_plan_mono"),
            ("stereo", "option_plan_stereo"),
        ]);
        let orders = keyed(&[
            ("auto", "option_channel_order_auto"),
            ("standard", "option_channel_order_standard"),
            ("hdmi", "option_channel_order_hdmi"),
        ]);
        let any_host = vec![("".into(), Say::Key("option_device_auto"))];

        let mut page = Self {
            host_api: Choice::new(any_host, "", window, cx),
            output: Choice::new(default_device(), "", window, cx),
            input: Choice::new(default_device(), "", window, cx),
            share: Choice::new(shares, "auto", window, cx),
            method: Choice::new(methods, "fixed", window, cx),
            target: Choice::new(Vec::new(), "", window, cx),
            guided: guided::Guided::default(),
            source: Choice::new(sources(true), "default", window, cx),
            channel_order: Choice::new(orders, "auto", window, cx),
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
            heard: HashMap::new(),
            generating: Latest::default(),
            generated: None,
            placing: Latest::default(),
            refused: None,
            _subscriptions: Vec::new(),
        };
        let mut subscriptions = vec![
            cx.observe(&jobs, |_, _, cx| cx.notify()),
            cx.subscribe_in(&jobs, window, Self::on_job),
            page.host_api.on_choice(window, cx, |page, _, window, cx| {
                page.list_devices(window, cx);
            }),
            page.source
                .on_choice(window, cx, |page, _, window, cx| page.look(window, cx)),
            page.layout.on_choice(window, cx, |page, _, window, cx| {
                // Choosing a layout means measuring all of it.
                page.use_layout(window, cx);
                page.look(window, cx);
            }),
            page.method.on_choice(window, cx, |page, _, window, cx| {
                page.method_chosen(window, cx)
            }),
            page.target.on_choice(window, cx, |page, _, window, cx| {
                page.go_to_step(0, window, cx)
            }),
        ];
        for choice in [&page.output, &page.input, &page.share, &page.channel_order] {
            subscriptions.push(choice.on_choice(window, cx, |page, _, _, _| page.refused = None));
        }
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
            &mut self.share,
            &mut self.method,
            &mut self.source,
            &mut self.layout,
            &mut self.channel_order,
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
            let wrong = || Trouble::said("error_test_signal_manual_invalid");
            // The service names the rates it takes.
            sweep.fs = whole(&typed(&self.rate, cx)).ok_or_else(wrong)? as u32;
            sweep.duration = number(&typed(&self.seconds, cx)).ok_or_else(wrong)?;
        }
        Ok(RecordingSource::Sweep(sweep))
    }

    fn request(&self, mode: Mode, cx: &App) -> Result<RecordingOptions, Trouble> {
        let folder = typed(&self.folder, cx);
        if folder.is_empty() {
            return Err(Trouble::said("message_record_folder_required"));
        }
        let device = |choice: &Choice| Some(choice.value(cx).to_string()).filter(|v| !v.is_empty());
        let mut request = RecordingOptions::new(mode, self.source(mode, cx)?, folder);
        request.host_api = device(&self.host_api);
        request.output_device = device(&self.output);
        request.input_device = device(&self.input);
        request.debug_plots = self.debug_plots;
        request.reference_measurements = Some(self.references(cx));
        let shares = &self.boot.capabilities.share_modes;
        let share = SharePreference::parse(&self.share.value(cx));
        request.share = share
            .filter(|share| shares.contains(share))
            .unwrap_or(SharePreference::Auto);
        if self.reordered_layout(cx).is_some() {
            let order = ChannelOrder::parse(&self.channel_order.value(cx));
            request.channel_order = order.unwrap_or_default();
        }
        if mode == Mode::Speakers
            && let Some(take) = self.step(cx)
        {
            return Ok(self.step_request(request, take));
        }
        if mode == Mode::Speakers {
            request.append = self.append;
            request.force_channels = self.force_channels;
            if self.force_channels {
                request.channels = self
                    .forced_channels(cx)
                    .ok_or(Trouble::NotANumber("label_force_channels"))?;
            }
        }
        Ok(request)
    }

    fn forced_channels(&self, cx: &App) -> Option<u16> {
        whole(&typed(&self.channels, cx)).map(|channels| channels as u16)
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

    // ---- What the output plays

    /// The output the recording opens: the chosen one, else the system's.
    fn output_device(&self, cx: &App) -> Option<&AudioDevice> {
        let devices = self.devices.as_ref()?;
        let name = self.output.value(cx);
        let mut outputs = devices.devices.iter();
        outputs.find(|device| match name.as_ref() {
            "" => Some(device.index) == devices.default_output_index,
            name => device.max_output_channels > 0 && device.name == name,
        })
    }

    fn sweep_layout(&self, id: &str) -> Option<&SweepLayout> {
        self.boot.sweep_layouts.iter().find(|known| known.id == id)
    }

    /// The layout whose channels a Mac may send in the order of an HDMI receiver:
    /// that of the sweep, or the one in the name of a sweep file of the app.
    fn reordered_layout(&self, cx: &App) -> Option<&SweepLayout> {
        if self.boot.platform != "darwin" || self.plan(cx).is_some() {
            return None;
        }
        let layout = if self.source.value(cx) == "file" {
            let file = typed(&self.play_file, cx);
            let name = file.rsplit(['/', '\\']).next()?;
            let mut parts = name.strip_prefix("sweep-seg-")?.split('-');
            parts.nth(1)?.to_owned()
        } else {
            self.layout.value(cx).to_string()
        };
        let layout = self.sweep_layout(&layout)?;
        layout.hdmi_order.as_ref().map(|_| layout)
    }

    fn plays_hdmi_order(&self, cx: &App) -> bool {
        match self.channel_order.value(cx).as_ref() {
            "hdmi" => true,
            "standard" => false,
            _ => self.output_device(cx).is_some_and(|device| device.hdmi),
        }
    }

    /// The channels of the chosen layout in the order the device plays them, each
    /// with its name in the format and the speaker it stands for here. None for a
    /// layout that needs no explanation.
    fn device_channels(&self, cx: &App) -> Vec<(&'static str, &'static str)> {
        let id = self.layout.value(cx);
        let mut immersive = self.boot.immersive_layouts.iter();
        let standard: Vec<_> = match immersive.find(|layout| id == layout.id) {
            Some(format) => {
                let channels = format.channels.iter();
                channels
                    .map(|channel| (channel.label, channel.slot))
                    .collect()
            }
            None => {
                let layout = self.sweep_layout(&id);
                let order = layout.and_then(|layout| layout.track_order.as_ref());
                order
                    .into_iter()
                    .flatten()
                    .map(|&slot| (slot, slot))
                    .collect()
            }
        };
        let hdmi = self
            .reordered_layout(cx)
            .filter(|_| self.plays_hdmi_order(cx));
        match hdmi.and_then(|layout| layout.hdmi_order.as_ref()) {
            Some(order) => order
                .iter()
                .map(|&slot| {
                    let channel = standard.iter().find(|(_, known)| *known == slot);
                    channel.copied().unwrap_or((slot, slot))
                })
                .collect(),
            None => standard,
        }
    }

    /// The speakers of the sweep that the output has no channel for. They can be
    /// recorded all the same, only not heard.
    fn shortage(&self, cx: &App) -> Option<Sentence> {
        if self.source.value(cx) == "file" || self.plan(cx).is_some() {
            return None;
        }
        let device = self.output_device(cx)?;
        let available = usize::from(device.max_output_channels);
        let channels = self.device_channels(cx);
        let swept = typed(&self.speakers, cx).to_uppercase();
        let swept: Vec<_> = swept.split(',').map(str::trim).collect();
        let lost: Vec<_> = channels
            .iter()
            .enumerate()
            .skip(available)
            .filter(|(_, (_, slot))| swept.contains(slot))
            .collect();
        let (first, last) = (lost.first()?.0 + 1, lost.last()?.0 + 1);
        let id = self.layout.value(cx);
        let mut immersive = self.boot.immersive_layouts.iter();
        let format = immersive.find(|layout| id == layout.id);
        let layout = format.map_or(id.to_string(), |layout| layout.name.to_owned());
        let missing: Vec<_> = lost.iter().map(|(_, (_, slot))| *slot).collect();
        Some(Sentence::new(
            "warning_output_channels_short",
            &[
                ("device", device.name.clone()),
                ("available", available.to_string()),
                ("required", channels.len().to_string()),
                ("first", first.to_string()),
                ("last", last.to_string()),
                ("missing", missing.join(", ")),
                ("layout", layout),
            ],
        ))
    }

    // ---- What was recorded before

    fn folder_key(&self, cx: &App) -> String {
        let folder = typed(&self.folder, cx);
        folder.trim_end_matches(['/', '\\']).to_owned()
    }

    fn references(&self, cx: &App) -> Vec<ReferenceMeasurement> {
        let heard = self.heard.get(&self.folder_key(cx));
        heard
            .into_iter()
            .flatten()
            .map(|take| ReferenceMeasurement {
                speaker: take.speaker.clone(),
                itd_us: take.itd_us,
                lf_db: take.lf_db,
                lf_ild_db: take.lf_ild_db,
                azimuth: take.azimuth,
                direct: take.direct.clone(),
            })
            .collect()
    }

    fn on_job(
        &mut self,
        _: &Entity<Jobs>,
        news: &JobNews,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(news, JobNews::Ended(JobKind::Recording)) {
            return;
        }
        let result = match self.jobs.read(cx).job().map(|job| &job.view.result) {
            Some(Some(JobResult::Recording(result))) => Some((**result).clone()),
            _ => None,
        };
        if let Some(result) = result
            .as_ref()
            .filter(|result| result.mode == Mode::Speakers)
        {
            let folder = result.record_dir.trim_end_matches(['/', '\\']);
            let heard = self.heard.entry(folder.to_owned()).or_default();
            // A second take of a speaker replaces the first.
            let again = |known: &Measurement| {
                let mut takes = result.measurements.iter();
                takes.any(|take| take.speaker == known.speaker)
            };
            heard.retain(|known| !again(known));
            heard.extend(result.measurements.iter().cloned());
        }
        self.step_ended(result.as_ref(), window, cx);
        // The next recording may land in another file or folder.
        self.look(window, cx);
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
        self.placing.ask(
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
                        ("share_mode", &t(cx, share_key(setup.share))),
                    ],
                )
            }),
            confirm: Rc::new(|cx| t(cx, "studio_record_start")),
            look: ButtonVariant::Primary,
        };
        let page = cx.weak_entity();
        let take = Take {
            request,
            step: None,
        };
        confirm::ask(question, window, cx, move |window, cx| {
            let _ = page.update(cx, |page, cx| page.start(take, window, cx));
        });
    }

    fn start(&mut self, take: Take, window: &mut Window, cx: &mut Context<Self>) {
        let request = take.request.clone();
        jobs::start(
            &self.jobs,
            JobKind::Recording,
            |desk, withdrawn, cx| desk.start_recording(request, withdrawn, cx),
            window,
            cx,
            move |page, answer, window, cx| match answer {
                Ok(()) => page.guided.recorded = take.step,
                Err(error) => match &error.confirmation {
                    Some(warning) => page.confirm_warning(take, (**warning).clone(), window, cx),
                    None => page.refused = Some(error.into()),
                },
            },
        );
    }

    /// Something the person should decide about first, such as an output with
    /// too few channels.
    fn confirm_warning(
        &mut self,
        mut take: Take,
        warning: Confirmation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let question = Question {
            title: |cx| t(cx, "message_warning"),
            about: Rc::new(move |cx| warning_text(&warning, cx)),
            confirm: Rc::new(|cx| t(cx, "action_record_anyway")),
            look: ButtonVariant::Primary,
        };
        let page = cx.weak_entity();
        confirm::ask(question, window, cx, move |window, cx| {
            take.request.confirm_warnings = true;
            let _ = page.update(cx, |page, cx| page.start(take, window, cx));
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
        let mut cards = vec![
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
        ];
        // The end of the page is what the shell shows while a sweep plays.
        if self.plan(cx).is_some() {
            cards.push(Card {
                title: t(cx, "section_guided"),
                aside: None,
                body: self.guided_card(cx),
            });
        }
        Parts {
            title: t(cx, "studio_recorder_title"),
            subtitle: t(cx, "studio_recorder_subtitle"),
            trouble: self.refused.as_ref().map(|trouble| trouble.problem(cx)),
            actions: self.actions(cx),
            cards,
        }
    }

    fn actions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if let Some(countdown) = self.countdown(cx) {
            return vec![countdown];
        }
        // The strip of the job has the button that cancels it.
        let work = self.jobs.read(cx).busy_with();
        let busy = work == Some(JobKind::Recording);
        let ready =
            self.boot.capabilities.recording && work.is_none() && !self.placing.is_waiting();
        let record = |button: Button, mode: Mode, cx: &mut Context<Self>| {
            button
                .disabled(!ready)
                .on_click(cx.listener(move |page, _, window, cx| page.record(mode, window, cx)))
                .into_any_element()
        };
        let headphones = widgets::button("record-headphones", t(cx, "action_record_headphones"));
        let headphones = record(headphones, Mode::Headphones, cx);
        let speakers = if self.plan(cx).is_some() {
            widgets::main_button("record-step", t(cx, "button_guided_record"))
                .loading(busy)
                .disabled(!ready)
                .on_click(cx.listener(|page, _, window, cx| page.record_step(window, cx)))
                .into_any_element()
        } else {
            let start = widgets::main_button("record", t(cx, "studio_record_start"));
            record(start.loading(busy), Mode::Speakers, cx)
        };
        vec![headphones, speakers]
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
        // Only WASAPI can keep to one way of access.
        if self.boot.capabilities.share_modes.len() > 1 {
            choice("share-mode", "label_share_mode", &self.share);
        }
        if let Some(trouble) = &self.no_devices {
            lines.push(widgets::problem_note(&trouble.problem(cx), cx).into_any_element());
        }
        rows(lines, cx).into_any_element()
    }

    fn files_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let source = self.source.value(cx);
        let guided = self.plan(cx).is_some();
        let method = label(cx, "label_recording_method");
        let about = if guided {
            "hint_guided_intro"
        } else {
            "hint_plan_fixed"
        };
        let mut lines = vec![wide_row(
            method.clone(),
            Some(t(cx, about)),
            self.method.select("recording-method", method),
            cx,
        )];
        if guided {
            let target = label(cx, "label_guided_target");
            lines.push(wide_row(
                target.clone(),
                Some(t(cx, "hint_guided_distance")),
                self.target.select("guided-target", target),
                cx,
            ));
        }
        let source_label = label(cx, "label_sweep_source");
        lines.push(wide_row(
            source_label.clone(),
            None,
            self.source.select("sweep-source", source_label),
            cx,
        ));
        if source == "file" {
            let label = label(cx, "label_file_to_play");
            lines.push(wide_row(
                label.clone(),
                None,
                widgets::path_field("play-file", label, &self.play_file, Pick::Audio, cx),
                cx,
            ));
        } else if !guided {
            lines.push(self.layout_row(cx));
            let speakers = label(cx, "label_sweep_speakers");
            lines.push(wide_row(
                speakers.clone(),
                None,
                field("sweep-speakers", speakers, &self.speakers),
                cx,
            ));
        }
        if self.reordered_layout(cx).is_some() {
            lines.push(self.order_row(cx));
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
        if !guided {
            lines.push(self.sweep_set_row(cx));
        }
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
            .children(self.channels_text(cx).map(|text| widgets::muted(text, cx)))
            .children(
                self.shortage(cx)
                    .map(|shortage| note(Severity::Warning, shortage.text(cx), None, cx)),
            )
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

    /// Which channel of the device plays which speaker, where the names of the
    /// format and the order leave room for doubt.
    fn channels_text(&self, cx: &App) -> Option<SharedString> {
        let channels = self.device_channels(cx);
        if channels.len() < 3 {
            return None;
        }
        let names = channels.iter().enumerate().map(|(at, (name, slot))| {
            if name == slot {
                format!("{} {slot}", at + 1)
            } else {
                format!("{} {slot} ({name})", at + 1)
            }
        });
        let names = names.collect::<Vec<_>>().join(", ");
        let mut text = tf(cx, "sweep_channels", &[("channels", &names)]).to_string();
        if channels.iter().any(|(name, slot)| name != slot) {
            text.push(' ');
            text.push_str(&t(cx, "sweep_channels_names"));
        }
        Some(text.into())
    }

    fn order_row(&self, cx: &App) -> AnyElement {
        let label = label(cx, "label_channel_order");
        let mut about = Vec::new();
        if self.channel_order.value(cx) == "auto" {
            about.push(if self.plays_hdmi_order(cx) {
                "hint_channel_order_auto_hdmi"
            } else {
                "hint_channel_order_auto_standard"
            });
        }
        about.push("hint_channel_order");
        let about: Vec<_> = about.into_iter().map(|key| t(cx, key)).collect();
        let select = self.channel_order.select("channel-order", label.clone());
        wide_row(label, Some(about.join(" ").into()), select, cx)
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
        let plots = t(cx, "checkbox_debug_plots");
        let plots = row(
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
        );
        // A step records the two ears into a file of its own.
        if self.plan(cx).is_some() {
            return rows([plots], cx).into_any_element();
        }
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
        lines.push(plots);
        rows(lines, cx).into_any_element()
    }

    fn channel_guidance(&self, cx: &App) -> SharedString {
        if !self.force_channels {
            return t(cx, "message_using_default_recording");
        }
        let channels = self.forced_channels(cx).unwrap_or(0);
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
            .children(self.findings(job, result, cx))
            .into_any_element()
    }

    /// What the checks of the recording found, and what its log tells the person
    /// to act on.
    fn findings(&self, job: &Job, result: Option<&RecordingResult>, cx: &App) -> Vec<AnyElement> {
        let lines = job.lines.iter().filter_map(|line| {
            let key = line.key.as_deref()?;
            // The checks come with the result.
            let severity = match line.level {
                _ if key.starts_with("record_check_") => return None,
                LogLevel::Warning => Severity::Warning,
                _ if key == "recording_session_folder" => Severity::Info,
                _ => return None,
            };
            let text = jobs::filled(key, &line.args, cx);
            Some(note(severity, text, None, cx).into_any_element())
        });
        let mut notes: Vec<_> = lines.collect();
        if let Some(result) = result.filter(|_| !self.shows_recorded_step(cx))
            && (!result.measurements.is_empty() || !result.checks.is_empty())
        {
            notes.extend(check_notes(&result.checks, cx));
        }
        notes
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
    // It may stand in a subfolder, when the folder already held a recording.
    let path = result.record_path.replace('\\', "/");
    let folder = result.record_dir.replace('\\', "/");
    let inside = path.strip_prefix(folder.trim_end_matches('/'));
    let file = match inside.and_then(|rest| rest.strip_prefix('/')) {
        Some(file) => file,
        None => path.rsplit('/').next().unwrap_or(&path),
    };
    let side = |mode: ShareMode| match mode {
        ShareMode::Exclusive => t(cx, "option_share_exclusive"),
        ShareMode::SharedAutoConvert => t(cx, "option_share_auto_convert"),
    };
    let (output, input) = (side(result.share.output), side(result.share.input));
    let values = [("output", &*output), ("input", &*input)];
    let opened = tf(cx, "recording_share_mode_opened", &values);
    let Some(summary) = &result.summary else {
        let text = tf(
            cx,
            "recording_status_summary_unavailable",
            &[("file", file)],
        );
        return format!("{text} {opened}").into();
    };
    let text = tf(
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
    );
    format!("{text} · {opened}").into()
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
                .child(widgets::label_text(name.clone().into()))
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

/// What the checks said, or that they found nothing.
fn check_notes(checks: &[CheckResult], cx: &App) -> Vec<AnyElement> {
    if checks.is_empty() {
        let text = t(cx, "guided_checks_ok");
        return vec![note(Severity::Info, text, None, cx).into_any_element()];
    }
    let notes = checks.iter().map(|check| {
        let text = guided::check_text(check, cx);
        note(check.severity, text, None, cx).into_any_element()
    });
    notes.collect()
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
    /// How many notes stand below the last recording.
    pub fn notes(&self, cx: &App) -> usize {
        let job = self.jobs.read(cx).of(JobKind::Recording).unwrap();
        let result = match &job.view.result {
            Some(JobResult::Recording(result)) => Some(&**result),
            _ => None,
        };
        self.findings(job, result, cx).len()
    }
    pub fn asked_for(&self, mode: Mode, cx: &App) -> RecordingOptions {
        self.request(mode, cx).ok().unwrap()
    }
    /// Another value than the first in every field, on a Mac with an HDMI output.
    pub fn set_everything(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut boot = (*self.boot).clone();
        boot.platform = "darwin";
        self.boot = Rc::new(boot);
        for (choice, value) in [
            (&self.host_api, "Stand-in"),
            (&self.output, "Stand-in interface"),
            (&self.input, "Stand-in microphones"),
            (&self.source, "custom"),
            (&self.layout, "7.1"),
            (&self.channel_order, "hdmi"),
            (&self.share, "exclusive"),
        ] {
            choice.choose(value, window, cx);
        }
        for (field, text) in [
            (&self.speakers, "BL,BR"),
            (&self.rate, "44100.9"),
            (&self.seconds, "3"),
            // Whole numbers lose what stands behind the point, as in the Tauri screen.
            (&self.channels, "4.9"),
        ] {
            enter(field, text, window, cx);
        }
        self.force_channels = true;
        self.append = true;
        self.debug_plots = true;
    }
    pub fn landing(&self) -> Option<&str> {
        self.landing.as_deref()
    }
}
