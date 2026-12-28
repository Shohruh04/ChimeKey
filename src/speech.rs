use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    time::Instant,
};
use tinyasr::{Event, Models, Options, Session, Word};

#[derive(Deserialize)]
struct Pack {
    file: String,
    sha256: String,
    languages: BTreeMap<String, String>,
}

#[derive(Clone)]
pub struct Language {
    pub code: String,
    pub name: String,
    file: PathBuf,
    digest: String,
    vad_digest: String,
}

pub fn model_dir() -> PathBuf {
    if cfg!(test) {
        return PathBuf::from("models");
    }
    let exe = std::env::current_exe().expect("executable path");
    let local = exe.parent().unwrap().join("models");
    if local.is_dir() {
        return local;
    }
    // cargo run creates target/{debug,release}/chimekey.exe.
    if let Some(target) = exe.parent().and_then(Path::parent)
        && target.ends_with("target")
        && let Some(root) = target.parent()
    {
        return root.join("models");
    }
    local
}

pub fn installed(dir: &Path) -> Vec<Language> {
    let packs: Vec<Pack> = serde_json::from_str(include_str!("../scripts/models.json"))
        .expect("bundled model catalogue");
    let mut choices = Vec::new();
    if let Some(vad) = packs
        .iter()
        .find(|p| p.file == "silero_vad.onnx.gz" && dir.join(&p.file).is_file())
    {
        let vad_digest = vad.sha256.clone();
        for pack in packs {
            let file = dir.join(pack.file);
            if file.is_file() {
                for (code, name) in pack.languages {
                    choices.push(Language {
                        code,
                        name,
                        file: file.clone(),
                        digest: pack.sha256.clone(),
                        vad_digest: vad_digest.clone(),
                    });
                }
            }
        }
    }
    choices.sort_by_key(|language| {
        (
            match language.code.as_str() {
                "en" => 0,
                "ru" => 1,
                "uz-Latn" => 2,
                "uz-Cyrl" => 3,
                "uz-Latin-Russian" => 4,
                _ => 5,
            },
            language.name.clone(),
        )
    });
    choices
}

fn unpack(path: &Path, digest: &str, limit: u64) -> Result<Vec<u8>, String> {
    // Read once. Only verified, size-limited bytes reach the gzip and model parsers.
    let mut blob = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut blob))
        .map_err(|_| "Language pack unavailable. Reinstall the pack.")?;
    if blob.len() as u64 > limit || Sha256::digest(&blob)[..] != crate::updates::hex::<32>(digest)?
    {
        return Err(
            "Language pack verification failed. Reinstall it from a trusted source.".into(),
        );
    }
    let mut output = Vec::new();
    flate2::read::GzDecoder::new(blob.as_slice())
        .take(limit + 1)
        .read_to_end(&mut output)
        .map_err(|_| "Could not unpack the language model.")?;
    if output.len() as u64 > limit {
        return Err("Language pack exceeded the size limit.".into());
    }
    Ok(output)
}

impl Language {
    pub fn load(&self) -> Result<Models, String> {
        let mut models = {
            let asr = unpack(&self.file, &self.digest, 64 * 1024 * 1024)?;
            let vad = unpack(
                &self.file.with_file_name("silero_vad.onnx.gz"),
                &self.vad_digest,
                4 * 1024 * 1024,
            )?;
            Models::load(tinyasr::Files {
                asr: &asr,
                vad: &vad,
            })?
        };
        if !models.langs().contains(&self.code.as_str()) {
            return Err(format!("This pack does not support {}.", self.code));
        }
        models.set_threads(2);
        Ok(models)
    }
}

#[derive(Default, Debug)]
pub struct Text {
    pub final_segments: Vec<(f32, String)>,
    pub preview: String,
}

impl Text {
    fn receive(&mut self, event: Event) {
        match event {
            Event::Commit(words) => {
                self.preview.clear();
                if let Some(first) = words.first() {
                    self.final_segments
                        .push((first.start, format_words(&words)));
                }
            }
            Event::Replace(words) => {
                self.final_segments.clear();
                self.receive(Event::Commit(words));
            }
            Event::Partial { mut open, tail } => {
                open.extend(tail);
                self.preview = format_words(&open);
            }
            Event::Eou { .. } => {}
        }
    }

    pub fn finalized(&self) -> String {
        self.final_segments
            .iter()
            .map(|(_, s)| s.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn format_words(words: &[Word]) -> String {
    let mut out = String::new();
    for word in words {
        if !out.is_empty() && !word.join {
            out.push(' ');
        }
        out.push_str(&word.text);
    }
    out
}

pub struct Decoder<'a> {
    session: Session<'a>,
    pub text: Text,
}

impl<'a> Decoder<'a> {
    pub fn new(models: &'a Models, language: &str, phrases: &[&str]) -> Result<Self, String> {
        let start = Instant::now();
        let options = Options {
            clock: Some(Box::new(move || start.elapsed().as_secs_f64())),
            ..Default::default()
        };
        let mut session = Session::new(models, language, options)?;
        if !phrases.is_empty() {
            session.set_context_phrases(phrases, tinyasr::DEFAULT_CONTEXT_SCORE);
        }
        Ok(Self {
            session,
            text: Text::default(),
        })
    }

    pub fn push(&mut self, samples: &[f32]) -> bool {
        let events = self.session.push(samples);
        let changed = !events.is_empty();
        for event in events {
            self.text.receive(event);
        }
        changed
    }

    pub fn finish(&mut self) {
        for event in self.session.finish() {
            self.text.receive(event);
        }
        self.text.preview.clear();
    }
}

pub fn meeting_text(mic: &Text, output: &Text) -> String {
    let mut segments = Vec::new();
    for (label, text) in [("Mic", mic), ("System", output)] {
        for (seconds, phrase) in &text.final_segments {
            segments.push((*seconds, label, phrase));
        }
    }
    segments.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut lines = Vec::new();
    for (seconds, source, phrase) in segments {
        let sec = seconds as u64;
        lines.push(format!(
            "{:02}:{:02}   {source}    {phrase}",
            sec / 60,
            sec % 60
        ));
    }
    for (source, text) in [("Mic", mic), ("System", output)] {
        if !text.preview.is_empty() {
            lines.push(format!("…   {source}    {}", text.preview));
        }
    }
    lines.join("\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_unverified_model_data() {
        let digest = "0".repeat(64);
        assert!(
            unpack(Path::new("Cargo.toml"), &digest, 8192)
                .unwrap_err()
                .contains("verification failed")
        );
    }

    #[test]
    fn finalized_once_with_joins() {
        let word = |text: &str, join| Word {
            text: text.into(),
            start: 0.0,
            end: 0.3,
            join,
        };
        let mut result = Text::default();
        result.receive(Event::Partial {
            open: vec![],
            tail: vec![word("One", false)],
        });
        result.receive(Event::Commit(vec![word("Two", false), word("!", true)]));
        assert_eq!(result.finalized(), "Two!");
        assert!(result.preview.is_empty());
    }

    #[test]
    fn meeting_sorts_sources_without_losing_overlaps() {
        let mic = Text {
            final_segments: vec![(1.0, "one".into()), (62.0, "three".into())],
            ..Default::default()
        };
        let output = Text {
            final_segments: vec![(1.0, "two".into())],
            ..Default::default()
        };
        assert_eq!(
            meeting_text(&mic, &output),
            "00:01   Mic    one\r\n00:01   System    two\r\n01:02   Mic    three"
        );
    }

    #[test]
    #[ignore = "uses locally installed models"]
    fn load_installed_languages() {
        let packs = installed(Path::new("models"));
        assert!(!packs.is_empty());
        for lang in packs {
            eprintln!("Loading {}", lang.name);
            let model = lang.load().unwrap();
            let mut session = Decoder::new(&model, &lang.code, &[]).unwrap();
            session.push(&[0.0; 16000]);
            session.finish();
            assert!(session.text.finalized().is_empty());
        }
    }

    #[test]
    #[ignore = "uses synthetic 16 kHz English PCM from scripts/Check-Speech.ps1"]
    fn speech_fixture() {
        let en = installed(Path::new("models"))
            .into_iter()
            .find(|p| p.code == "en")
            .unwrap();
        let model = en.load().unwrap();
        let mut mic = Decoder::new(&model, "en", &[]).unwrap();
        let mut output = Decoder::new(&model, "en", &[]).unwrap();
        let pcm = std::fs::read("target/check.pcm").unwrap();
        let samples: Vec<_> = pcm
            .as_chunks::<2>()
            .0
            .iter()
            .map(|x| i16::from_le_bytes(*x) as f32 / 32768.0)
            .collect();
        let start = Instant::now();
        output.push(&[0.0; 16000]);
        for chunk in samples.chunks(1600) {
            mic.push(chunk);
            output.push(chunk);
        }
        mic.finish();
        output.finish();
        let transcript = meeting_text(&mic.text, &output.text);
        eprintln!(
            "{transcript}\nTwo decoders, {:.2}s of speech each, elapsed {:.2}s",
            samples.len() as f64 / 16000.,
            start.elapsed().as_secs_f64()
        );
        for source in [&mic, &output] {
            let text = source.text.finalized().to_lowercase();
            assert!(
                text.contains("meeting") && text.contains("tomorrow"),
                "{text}"
            );
        }
    }
}
