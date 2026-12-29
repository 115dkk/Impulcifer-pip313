#![allow(clippy::disallowed_methods, reason = "it never runs beside a window")]

//! Audio devices that exist nowhere: what is played comes back as if two ears had
//! heard it from 30° left and right, in its own time or faster. For the recording page without a
//! loudspeaker, by hand (`main.rs`) and in the tests of the crate.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use impulcifer_types::audio::{
    AudioBackend, AudioError, CancelToken, CaptureRead, Direction, Endpoint, InputSession,
    OutputSession, PlaybackReport, ProbeResult, ShareMode, StreamSpec,
};

pub const HEADPHONES: &str = "Stand-in headphones";
pub const INTERFACE: &str = "Stand-in interface";
pub const MICROPHONES: &str = "Stand-in microphones";

struct Playing {
    since: Instant,
    samples: Vec<f32>,
    channels: usize,
    rate: f64,
}

#[derive(Clone)]
pub struct StandIn {
    /// How many seconds of sound pass in one second.
    pub speed: f64,
    /// How long listing the devices takes.
    pub listing: Duration,
    /// How often the devices were listed.
    pub listed: Arc<AtomicUsize>,
    playing: Arc<Mutex<Option<Playing>>>,
}

impl StandIn {
    pub fn new(speed: f64) -> Self {
        Self {
            speed,
            listing: Duration::ZERO,
            listed: Arc::default(),
            playing: Arc::default(),
        }
    }
}

fn endpoint(name: &str, inputs: u16, outputs: u16, default: bool) -> Endpoint {
    Endpoint {
        id: name.into(),
        name: name.into(),
        host_api: "Stand-in".into(),
        max_input_channels: inputs,
        max_output_channels: outputs,
        default_samplerate: 48000.0,
        is_default_input: default && inputs > 0,
        is_default_output: default && outputs > 0,
    }
}

impl AudioBackend for StandIn {
    fn name(&self) -> &'static str {
        "stand-in"
    }

    fn selectable_share_modes(&self) -> &'static [ShareMode] {
        &[ShareMode::Exclusive, ShareMode::SharedAutoConvert]
    }

    fn enumerate(&self) -> Result<Vec<Endpoint>, AudioError> {
        self.listed.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(self.listing);
        Ok(vec![
            endpoint(HEADPHONES, 0, 2, true),
            endpoint(INTERFACE, 0, 8, false),
            endpoint(MICROPHONES, 2, 0, true),
        ])
    }

    fn probe(
        &self,
        _: &Endpoint,
        _: Direction,
        spec: StreamSpec,
        mode: ShareMode,
    ) -> Result<ProbeResult, AudioError> {
        Ok(ProbeResult {
            supported: true,
            mode,
            native_sample_rate: spec.sample_rate,
            native_channels: spec.channels,
            detail: String::new(),
        })
    }

    fn open_output(
        &self,
        _: &Endpoint,
        spec: StreamSpec,
        mode: ShareMode,
    ) -> Result<Box<dyn OutputSession>, AudioError> {
        Ok(Box::new(Output {
            devices: self.clone(),
            spec,
            mode,
        }))
    }

    fn open_input(
        &self,
        _: &Endpoint,
        spec: StreamSpec,
        _: ShareMode,
    ) -> Result<Box<dyn InputSession>, AudioError> {
        *self.playing.lock().unwrap() = None;
        Ok(Box::new(Input {
            devices: self.clone(),
            channels: spec.channels.into(),
            heard: 0,
        }))
    }
}

struct Output {
    devices: StandIn,
    spec: StreamSpec,
    mode: ShareMode,
}

impl OutputSession for Output {
    fn play_to_completion(
        &mut self,
        interleaved: &[f32],
        cancel: &CancelToken,
    ) -> Result<PlaybackReport, AudioError> {
        let channels = usize::from(self.spec.channels);
        let frames = interleaved.len() / channels;
        let rate = f64::from(self.spec.sample_rate);
        let since = Instant::now();
        *self.devices.playing.lock().unwrap() = Some(Playing {
            since,
            samples: interleaved.to_vec(),
            channels,
            rate,
        });
        let long = Duration::from_secs_f64(frames as f64 / rate / self.devices.speed);
        while since.elapsed() < long {
            if cancel.is_cancelled() {
                return Err(AudioError::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(PlaybackReport {
            frames_submitted: frames as u64,
            frames_drained: frames as u64,
            mode: self.mode,
            underruns: 0,
            cancelled: false,
        })
    }
}

struct Input {
    devices: StandIn,
    channels: usize,
    heard: usize,
}

impl InputSession for Input {
    fn start(&mut self) -> Result<(), AudioError> {
        Ok(())
    }

    fn read_into(
        &mut self,
        dst: &mut [f32],
        cancel: &CancelToken,
    ) -> Result<CaptureRead, AudioError> {
        if cancel.is_cancelled() {
            return Err(AudioError::Cancelled);
        }
        let playing = self.devices.playing.lock().unwrap();
        let past = playing.as_ref().map_or(0, |playing| {
            let seconds = playing.since.elapsed().as_secs_f64() * self.devices.speed;
            (seconds * playing.rate) as usize
        });
        let frames = (dst.len() / self.channels).min(past.saturating_sub(self.heard));
        for (at, frame) in dst.chunks_exact_mut(self.channels).take(frames).enumerate() {
            let at = self.heard + at;
            // Uneven, so that the recording is not digital silence between sweeps.
            let hiss = ((at * 7919) % 101) as f32 / 101.0 * 1e-4;
            for (ear, sample) in frame.iter_mut().enumerate() {
                let sound = playing.as_ref().map_or(0.0, |playing| {
                    let heard = |channel: usize| {
                        // The far ear hears it a quarter of a millisecond later.
                        let (gain, late) = match channel % 2 == ear % 2 {
                            true => (0.5, 480),
                            false => (0.25, 480 + 12),
                        };
                        let frame = at.checked_sub(late)?;
                        let played = playing.samples.get(frame * playing.channels + channel)?;
                        Some(gain * played)
                    };
                    (0..playing.channels).filter_map(heard).sum::<f32>()
                });
                *sample = sound + hiss;
            }
        }
        self.heard += frames;
        drop(playing);
        if frames == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(CaptureRead {
            frames,
            discontinuity: false,
            silent: false,
        })
    }

    fn stop(&mut self) -> Result<(), AudioError> {
        Ok(())
    }
}
