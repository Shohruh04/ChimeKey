mod wav;
use crate::{
    capture,
    input::{Apartment, Target},
    speech::{Decoder, Language, Text, meeting_text},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

#[derive(Clone, Copy)]
pub enum Mode {
    Dictation { target: Option<usize> },
    Meeting { mic: bool },
    Import,
}
impl Mode {
    pub fn uses_mic(self) -> bool {
        matches!(self, Self::Dictation { .. } | Self::Meeting { mic: true })
    }
    pub fn is_meeting(self) -> bool {
        matches!(self, Self::Meeting { .. })
    }
    pub fn shortcut(self) -> bool {
        matches!(self, Self::Dictation { target: Some(_) })
    }
}

const PAUSE: u8 = 1;
const STOP: u8 = 2;
const CANCEL: u8 = 3;

#[derive(Default)]
pub struct Control(AtomicU8);
impl Control {
    pub fn stop(&self) {
        self.0.fetch_max(STOP, Ordering::AcqRel);
    }
    pub fn cancel(&self) {
        self.0.store(CANCEL, Ordering::Release);
    }
    pub fn stopped(&self) -> bool {
        self.0.load(Ordering::Acquire) >= STOP
    }
    pub fn cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire) == CANCEL
    }
    pub fn paused(&self) -> bool {
        self.0.load(Ordering::Acquire) == PAUSE
    }
    pub fn toggle_pause(&self) {
        let _ = self.0.try_update(Ordering::AcqRel, Ordering::Acquire, |s| {
            if s < STOP { Some(s ^ 1) } else { None }
        });
    }
}

pub enum Event {
    Listening,
    Levels {
        mic: f32,
        output: f32,
        seconds: usize,
        gap: bool,
    },
    Transcript(String),
    End(Result<String, String>),
}

pub struct Recording {
    pub mode: Mode,
    pub control: Arc<Control>,
    pub events: Receiver<Event>,
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

impl Recording {
    pub fn start(mode: Mode, language: Language, words: String) -> Self {
        Self::spawn(mode, move |control, tx| {
            run(mode, language, words, control, tx)
        })
    }

    pub fn import(path: std::path::PathBuf, language: Language, words: String) -> Self {
        Self::spawn(Mode::Import, move |control, tx| {
            wav::run(&path, &language, &words, &control, tx)
        })
    }

    fn spawn(
        mode: Mode,
        job: impl FnOnce(Arc<Control>, &Sender<Event>) -> Result<String, String> + Send + 'static,
    ) -> Self {
        let control = Arc::new(Control::default());
        let worker = control.clone();
        let (tx, events) = mpsc::channel();
        thread::spawn(move || {
            let result = job(worker, &tx);
            let _ = tx.send(Event::End(result));
        });
        Self {
            mode,
            control,
            events,
        }
    }
}

fn vocabulary(words: &str) -> Vec<&str> {
    words
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(64)
        .collect()
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0f32, |v, s| v.max(s.abs()))
}

fn run(
    mode: Mode,
    language: Language,
    words: String,
    control: Arc<Control>,
    ui: &Sender<Event>,
) -> Result<String, String> {
    let _com = Apartment::enter().map_err(|e| e.to_string())?;
    let target = match mode {
        Mode::Dictation { target: Some(hwnd) } => Target::inspect(hwnd)?,
        _ => None,
    };
    let phrases = vocabulary(&words);
    let models = language.load()?;
    let new_decoder = || Decoder::new(&models, &language.code, &phrases);
    let mut mic = mode.uses_mic().then(new_decoder).transpose()?;
    let mut output = mode.is_meeting().then(new_decoder).transpose()?;
    let empty = Text::default();
    let transcript = |mic: &Option<Decoder>, out: &Option<Decoder>| {
        let text = mic.as_ref().map(|d| &d.text).unwrap_or(&empty);
        if let Some(out) = out {
            meeting_text(text, &out.text)
        } else {
            [text.finalized(), text.preview.clone()]
                .join(" ")
                .trim()
                .to_owned()
        }
    };
    let ready = AtomicBool::new(false);
    let mut started = false;
    let mut frames = 0usize;
    let mut gap = false;
    let captured = thread::scope(|scope| {
        let (tx, rx) = mpsc::sync_channel::<capture::Chunk>(40);
        let flag = &ready;
        let ctl = control.clone();
        let recorder = scope.spawn(move || capture::capture(mode, ctl, tx, flag));
        loop {
            if !started && ready.load(Ordering::Acquire) {
                started = true;
                let _ = ui.send(Event::Listening);
            }
            let chunk = match rx.recv_timeout(Duration::from_millis(25)) {
                Ok(chunk) => chunk,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            if control.cancelled() {
                continue;
            }
            gap |= chunk.discontinuity;
            frames += chunk.mic.len().max(chunk.output.len());
            let _ = ui.send(Event::Levels {
                mic: peak(&chunk.mic),
                output: peak(&chunk.output),
                seconds: frames / tinyasr::SAMPLE_RATE as usize,
                gap,
            });
            let mut changed = false;
            if let Some(d) = &mut mic {
                changed |= d.push(&chunk.mic);
            }
            if let Some(d) = &mut output {
                changed |= d.push(&chunk.output);
            }
            if changed {
                let _ = ui.send(Event::Transcript(transcript(&mic, &output)));
            }
        }
        recorder
            .join()
            .unwrap_or_else(|_| Err("Audio capture stopped unexpectedly.".into()))
    });
    if control.cancelled() {
        return Ok("Cancelled.".into());
    }
    for decoder in mic.iter_mut().chain(&mut output) {
        decoder.finish();
    }
    let text = transcript(&mic, &output);
    let _ = ui.send(Event::Transcript(text.clone()));
    captured?;
    let status = if text.is_empty() {
        "No speech detected. Try again when the level meter moves."
    } else if gap {
        "Audio gaps detected. Check the transcript before using it."
    } else if let Some(target) = target {
        target.insert(&text, || control.cancelled())
    } else if mode.shortcut() {
        "No supported field detected. Copy the draft from ChimeKey."
    } else {
        "Done. Select text to copy it or save the transcript."
    };
    Ok(status.into())
}
