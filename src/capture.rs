//! WASAPI clients are created, polled and dropped on one MTA thread.
use std::{
    error::Error,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::SyncSender,
    },
    thread,
    time::{Duration, Instant},
};
use wasapi::{
    AudioCaptureClient, AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode,
    WasapiError, WaveFormat,
};

use crate::engine::{Control, Mode};
use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};

const RATE: usize = tinyasr::SAMPLE_RATE as usize;
const STEP: usize = RATE / 10;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Negotiate exactly the same endpoints as a meeting without calling Start
/// or reading a single audio packet. Bits 0 and 1 indicate failed sources.
pub fn check_endpoints() -> u8 {
    let Ok(_com) = crate::input::Apartment::enter() else {
        eprintln!("Audio check: COM initialization failed.");
        return 4;
    };
    let mut failed = 0;
    for (direction, source, flag) in [
        (Direction::Capture, "Microphone", 1),
        (Direction::Render, "Computer audio", 2),
    ] {
        match Track::open(direction) {
            Ok(_) => eprintln!("{source}: ready"),
            Err(e) => {
                eprintln!("{source}: {e}");
                failed |= flag;
            }
        }
    }
    failed
}

#[test]
#[ignore = "requires Windows input and playback devices"]
fn check_endpoint_formats() {
    assert_eq!(check_endpoints(), 0);
}

pub struct Chunk {
    pub mic: Vec<f32>,
    pub output: Vec<f32>,
    pub discontinuity: bool,
}

// Windows mixes each endpoint at its own channel count and sample rate.
// Preserve filter history between packets and downsample before synchronizing.
pub(crate) struct Converter {
    resampler: SincFixedIn<f32>,
    input: Vec<f32>,
    output: Vec<Vec<f32>>,
}

impl Converter {
    pub(crate) fn new(rate: usize) -> Result<Self> {
        if !(8000..=384000).contains(&rate) {
            return Err("Unsupported sample rate".into());
        }
        let params = SincInterpolationParameters {
            sinc_len: 96,
            f_cutoff: 0.92,
            interpolation: SincInterpolationType::Linear,
            oversampling_factor: 128,
            window: WindowFunction::BlackmanHarris2,
        };
        let resampler = SincFixedIn::new(RATE as f64 / rate as f64, 1., params, rate / 100, 1)?;
        let output = resampler.output_buffer_allocate(true);
        Ok(Self {
            resampler,
            input: Vec::with_capacity(rate / 100),
            output,
        })
    }
    pub(crate) fn push(&mut self, value: f32, samples: &mut Vec<f32>) -> Result<()> {
        self.input.push(value);
        if self.input.len() == self.resampler.input_frames_next() {
            let (_, n) = self.resampler.process_into_buffer(
                std::slice::from_ref(&self.input),
                &mut self.output,
                None,
            )?;
            samples.extend(self.output[0][..n].iter().map(|s| s.clamp(-1., 1.)));
            self.input.clear();
        }
        Ok(())
    }
    pub(crate) fn flush(&mut self, samples: &mut Vec<f32>) -> Result<()> {
        let frames = self.resampler.input_frames_next() * 2 - self.input.len();
        for _ in 0..frames {
            self.push(0., samples)?;
        }
        self.resampler.reset();
        Ok(())
    }
}

#[test]
fn resample_streams_to_the_same_clock() {
    for rate in [44100, 48000, 96000] {
        let mut converter = Converter::new(rate).unwrap();
        let mut output = Vec::new();
        for t in 0..rate {
            let sample = (std::f32::consts::TAU * 440.0 * t as f32 / rate as f32).sin();
            converter.push(sample, &mut output).unwrap();
        }
        assert!(output.len().abs_diff(RATE) < 64);
        assert!(output[200..].iter().any(|x| *x > 0.85));
    }
}

struct Track {
    source: &'static str,
    device: AudioClient,
    input: AudioCaptureClient,
    bytes: Vec<u8>,
    samples: Vec<f32>,
    channels: usize,
    converter: Converter,
    seen: bool,
    gap: bool,
}

impl Track {
    fn open(dir: Direction) -> Result<Self> {
        let device = DeviceEnumerator::new()
            .map_err(|e| format!("Audio service: {e}"))?
            .get_default_device(dir)
            .map_err(|e| format!("Default device: {e}"))?;
        let mut client = device
            .get_iaudioclient()
            .map_err(|e| format!("Audio client: {e}"))?;
        // A capture stream on a render endpoint is shared-mode loopback.
        let mut format = client.get_mixformat()?;
        let native = format.get_nchannels() > 0
            && format.get_bitspersample() == 32
            && format.get_subformat().ok() == Some(SampleType::Float)
            && format.get_blockalign() as usize == 4 * format.get_nchannels() as usize;
        // Keep the normal polling buffer where supported. On invalid arguments,
        // let Windows size the buffer for the endpoint's own mix before changing
        // formats. Never move to another device or retry a permission failure.
        let shared = |duration, autoconvert| StreamMode::PollingShared {
            autoconvert,
            buffer_duration_hns: duration,
        };
        let mut convert = !native;
        if native {
            for duration in [1_500_000, 0] {
                match client.initialize_client(
                    &format,
                    Direction::Capture,
                    shared(duration, false),
                    None,
                ) {
                    Ok(()) => {
                        convert = false;
                        break;
                    }
                    Err(WasapiError::Windows(e)) if retry_format(e.code().0 as u32) => {
                        drop(client);
                        client = device.get_iaudioclient()?;
                        convert = true;
                        if e.code().0 as u32 != 0x80070057 {
                            break;
                        }
                    }
                    Err(e) => return Err(e.into()),
                }
            }
        }
        if convert {
            let (count, mask) = if dir == Direction::Capture {
                (1, Some(0x4))
            } else {
                (2, None)
            };
            let original = (format.get_samplespersec(), format.get_nchannels());
            format = WaveFormat::new(32, 32, SampleType::Float, RATE, count, mask);
            client
                .initialize_client(&format, Direction::Capture, shared(0, true), None)
                .map_err(|e| format!("IAudioClient::Initialize (mix {} Hz / {} ch, shared fallback {RATE} Hz): {e}",original.0,original.1))?;
        }
        let channels = format.get_nchannels() as usize;
        let converter = Converter::new(format.get_samplespersec() as usize)?;
        let size = client
            .get_buffer_size()
            .map_err(|e| format!("Buffer: {e}"))? as usize;
        let input = client
            .get_audiocaptureclient()
            .map_err(|e| format!("Audio access: {e}"))?;
        Ok(Self {
            source: if dir == Direction::Capture {
                "Mic"
            } else {
                "Computer audio"
            },
            device: client,
            input,
            bytes: vec![0; size * 4 * channels],
            channels,
            converter,
            samples: Vec::with_capacity(STEP * 3),
            seen: false,
            gap: false,
        })
    }

    fn poll(&mut self) -> Result<()> {
        while self.input.get_next_packet_size()?.unwrap_or_default() > 0 {
            let (count, info) = self.input.read_from_device(&mut self.bytes)?;
            if count == 0 {
                break;
            }
            self.gap |= self.seen && info.flags.data_discontinuity;
            self.seen = true;
            let bytes = &self.bytes[..count as usize * 4 * self.channels];
            for frame in bytes.as_chunks::<4>().0.chunks_exact(self.channels) {
                let mono = frame.iter().map(|b| f32::from_le_bytes(*b)).sum::<f32>()
                    / self.channels as f32;
                self.converter.push(
                    if mono.is_finite() {
                        mono.clamp(-1., 1.)
                    } else {
                        0.
                    },
                    &mut self.samples,
                )?;
            }
            if self.samples.len() > RATE {
                return Err("Audio device stopped keeping time.".into());
            }
        }
        Ok(())
    }

    fn take(&mut self, frames: usize) -> Vec<f32> {
        let mut data = self
            .samples
            .drain(..frames.min(self.samples.len()))
            .collect::<Vec<_>>();
        // Loopback can deliver no packets when nothing is playing.
        data.resize(frames, 0.);
        data
    }
}

fn send(
    tx: &SyncSender<Chunk>,
    mic: &mut Option<Track>,
    output: &mut Option<Track>,
    frames: usize,
) -> Result<()> {
    let mut gap = false;
    let mut take = |track: &mut Option<Track>| match track {
        Some(t) => {
            gap |= std::mem::take(&mut t.gap);
            t.take(frames)
        }
        None => vec![],
    };
    let chunk = Chunk {
        mic: take(mic),
        output: take(output),
        discontinuity: gap,
    };
    tx.try_send(chunk)
        .map_err(|_| "Recognition fell behind. Capture stopped to avoid losing more audio.".into())
}

fn retry_format(code: u32) -> bool {
    matches!(code, 0x80070057 | 0x88890008)
}

#[test]
fn format_retry_never_retries_denial() {
    assert!(retry_format(0x80070057));
    assert!(retry_format(0x88890008));
    assert!(!retry_format(0x80070005));
    assert!(!retry_format(0x88890004));
}

fn unavailable(source: &str, error: Box<dyn Error>) -> String {
    let details = error.to_string();
    if details.contains("0x80070057") {
        format!("{source} unavailable (0x80070057). Windows could not open the audio stream.")
    } else if source == "Mic" && details.contains("0x80070005") {
        format!("{source} access denied. Check Windows microphone privacy settings.")
    } else {
        format!("{source} unavailable. {details}")
    }
}

/// Open just the source the user wants to check, without starting a stream.
pub fn test_source(mic: bool) -> std::result::Result<(), String> {
    let _com = crate::input::Apartment::enter().map_err(|e| e.to_string())?;
    let (source, direction) = if mic {
        ("Mic", Direction::Capture)
    } else {
        ("Computer audio", Direction::Render)
    };
    Track::open(direction)
        .map(drop)
        .map_err(|e| unavailable(source, e))
}

pub fn capture(
    mode: Mode,
    control: Arc<Control>,
    tx: SyncSender<Chunk>,
    ready: &AtomicBool,
) -> std::result::Result<(), String> {
    let run = || -> Result<()> {
        let _com = crate::input::Apartment::enter()?;
        let mut mic = mode
            .uses_mic()
            .then(|| Track::open(Direction::Capture))
            .transpose()
            .map_err(|e| unavailable("Mic", e))?;
        let mut output = mode
            .is_meeting()
            .then(|| Track::open(Direction::Render))
            .transpose()
            .map_err(|e| unavailable("Computer audio", e))?;
        if control.stopped() {
            return Ok(());
        }
        let mut running = false;
        let mut clock = Instant::now();
        let mut sent = 0;
        while !control.stopped() {
            if mode.shortcut()
                && !crate::input::down(windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_SPACE)
            {
                control.stop();
                break;
            }
            let paused = control.paused();
            if running && paused {
                for t in mic.iter_mut().chain(&mut output) {
                    t.device.stop_stream()?;
                    t.poll().map_err(|e| unavailable(t.source, e))?;
                    t.converter.flush(&mut t.samples)?;
                    t.device.reset_stream()?;
                    t.seen = false;
                }
                let frames = mic
                    .iter()
                    .chain(&output)
                    .map(|t| t.samples.len())
                    .max()
                    .unwrap_or(0);
                if frames > 0 {
                    send(&tx, &mut mic, &mut output, frames)?;
                }
                running = false;
            }
            if paused {
                thread::sleep(Duration::from_millis(15));
                continue;
            }
            if !running {
                for t in mic.iter_mut().chain(&mut output) {
                    t.device
                        .start_stream()
                        .map_err(|e| unavailable(t.source, Box::new(e)))?;
                }
                running = true;
                clock = Instant::now();
                sent = 0;
                ready.store(true, Ordering::Release);
            }
            for t in mic.iter_mut().chain(&mut output) {
                t.poll().map_err(|e| unavailable(t.source, e))?;
            }
            let elapsed = (clock.elapsed().as_secs_f64() * RATE as f64) as usize;
            // Leave enough slack for WASAPI's shared-mode engine period.
            while sent + STEP + RATE / 25 <= elapsed {
                send(&tx, &mut mic, &mut output, STEP)?;
                sent += STEP;
            }
            thread::sleep(Duration::from_millis(8));
        }
        if running {
            for t in mic.iter_mut().chain(&mut output) {
                t.device.stop_stream()?;
                t.poll().map_err(|e| unavailable(t.source, e))?;
                t.converter.flush(&mut t.samples)?;
            }
            let frames = mic
                .iter()
                .chain(&output)
                .map(|t| t.samples.len())
                .max()
                .unwrap_or(0);
            if frames > 0 && !control.cancelled() {
                send(&tx, &mut mic, &mut output, frames)?;
            }
        }
        Ok(())
    };
    run().map_err(|e| e.to_string())
}
