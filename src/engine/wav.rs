//! Import only the file chosen in the dialog. The file worker never opens an
//! audio device or inserts text. Keep a single resampling block in memory.
use super::{Control, Decoder, Event, Language, Sender, vocabulary};
use crate::capture::Converter;
use hound::{SampleFormat, WavReader};
use std::path::Path;

const INVALID: &str = "Could not read this WAV. Use mono or stereo PCM or 32-bit float audio.";
const RATE: usize = tinyasr::SAMPLE_RATE as usize;

pub(super) fn run(
    path: &Path,
    language: &Language,
    words: &str,
    control: &Control,
    ui: &Sender<Event>,
) -> Result<String, String> {
    if !path.is_file() {
        return Err("Select a local WAV file.".into());
    }
    let reader = WavReader::open(path).map_err(|_| INVALID)?;
    let spec = reader.spec();
    if !(1..=2).contains(&spec.channels)
        || reader.duration() == 0
        || !matches!(
            (spec.sample_format, spec.bits_per_sample),
            (SampleFormat::Int, 8 | 16 | 24 | 32) | (SampleFormat::Float, 32)
        )
    {
        return Err(INVALID.into());
    }
    if reader.duration() as u64 > spec.sample_rate as u64 * 4 * 3600 {
        return Err("Choose a WAV file up to four hours long.".into());
    }
    let mut converter = Converter::new(spec.sample_rate as usize).map_err(|_| INVALID)?;
    let model = language.load()?;
    let mut decoder = Decoder::new(&model, &language.code, &vocabulary(words))?;
    let mut samples: Box<dyn Iterator<Item = hound::Result<f32>>> = match spec.sample_format {
        SampleFormat::Float => Box::new(reader.into_samples::<f32>()),
        SampleFormat::Int => {
            let scale = (1u32 << (spec.bits_per_sample - 1)) as f32;
            Box::new(
                reader
                    .into_samples::<i32>()
                    .map(move |sample| sample.map(|v| v as f32 / scale)),
            )
        }
    };
    let mut block = Vec::with_capacity(RATE / 4);
    let mut processed = 0;
    while let Some(first) = samples.next() {
        let mut value = first.map_err(|_| INVALID)?;
        if spec.channels == 2 {
            value = (value + samples.next().ok_or(INVALID)?.map_err(|_| INVALID)?) * 0.5;
        }
        if !value.is_finite() {
            return Err(INVALID.into());
        }
        converter
            .push(value.clamp(-1., 1.), &mut block)
            .map_err(|_| INVALID)?;
        if block.len() >= RATE / 5 {
            if control.stopped() {
                return Ok("Import cancelled.".into());
            }
            decoder.push(&block);
            processed += block.len();
            block.clear();
            let _ = ui.send(Event::Levels {
                mic: 0.,
                output: 0.,
                seconds: processed / RATE,
                gap: false,
            });
        }
    }
    converter.flush(&mut block).map_err(|_| INVALID)?;
    if control.stopped() {
        return Ok("Import cancelled.".into());
    }
    decoder.push(&block);
    decoder.finish();
    let text = decoder.text.finalized();
    if text.is_empty() {
        return Err("No speech detected in this file.".into());
    }
    let _ = ui.send(Event::Transcript(text));
    Ok("WAV transcribed on this PC. Copy or save your text.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine::Recording, speech::installed};
    #[test]
    #[ignore = "uses local English pack and synthetic speech from scripts/Check-Speech.ps1"]
    fn import_stereo_wav() {
        let lang = installed(Path::new("models"))
            .into_iter()
            .find(|l| l.code == "en")
            .unwrap();
        let pcm = std::fs::read("target/check.pcm").unwrap();
        let path = std::path::PathBuf::from(format!("target/speech-{}.wav", std::process::id()));
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for sample in pcm.as_chunks::<2>().0 {
            for _ in 0..6 {
                writer.write_sample(i16::from_le_bytes(*sample)).unwrap();
            }
        }
        writer.finalize().unwrap();
        let input = Recording::import(path.clone(), lang, String::new());
        let mut result = String::new();
        loop {
            match input
                .events
                .recv_timeout(std::time::Duration::from_secs(30))
                .unwrap()
            {
                Event::Transcript(text) => result = text,
                Event::Listening => panic!("Import should never start recording"),
                Event::End(r) => {
                    r.unwrap();
                    break;
                }
                _ => {}
            }
        }
        std::fs::remove_file(path).unwrap();
        assert!(
            result.to_lowercase().contains("meeting starts tomorrow"),
            "{result}"
        );
    }
}
