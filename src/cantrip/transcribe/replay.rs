//! Replay file audio in bounded blocks, including interrupted Cantrip WAVs.
use color_eyre::eyre::{Result, bail, eyre};
use std::io::Read;
use std::path::Path;

use super::{MIN_TAIL, WINDOW_SAMPLES, transcribe_window, window_end};
use crate::cantrip::{
    checkpoints,
    config::{Config, TranscriptionProvider},
};

/// Decode bounded blocks instead of applying the local HTTP upload cap to
/// the CLI or History. Do not return a partial transcript on a read error.
pub fn transcribe_file(
    path: &Path,
    language: Option<&str>,
    config: &Config,
    provider_override: Option<TranscriptionProvider>,
) -> Result<String> {
    use crate::transcription::pieces::Pieces;
    let mut source = Pieces::open(path).map_err(|e| eyre!("Cannot open recording: {e:?}"))?;
    source
        .validate()
        .map_err(|e| eyre!("Cannot read recording: {e:?}"))?;
    transcribe_pieces(
        || {
            source
                .next()
                .map_err(|e| eyre!("Cannot decode recording: {e:?}"))
        },
        language,
        config,
        provider_override,
    )
}

/// Read Cantrip's own PCM using the same scale as its encoder. A general
/// decoder uses 32768 rather than 32767 and can shift words or cache keys.
pub(in crate::cantrip) fn resume_audio(
    path: &Path,
    language: Option<&str>,
    config: &Config,
    provider_override: Option<TranscriptionProvider>,
) -> Result<String> {
    let mut source = std::fs::File::open(path)?;
    // Only the archive's exact 44-byte PCM format is eligible. During a
    // crash the PCM can be durable before the WAV length fields are updated.
    // Recover all complete samples without rewriting the original header.
    let mut header = [0; 44];
    source.read_exact(&mut header)?;
    let standard = super::encode_wav_16k_mono(&[])?;
    if header[..4] != standard[..4] || header[8..40] != standard[8..40] {
        bail!("Expected a Cantrip archive WAV");
    }
    let declared = u64::from(u32::from_le_bytes(header[40..44].try_into()?));
    let physical = source.metadata()?.len().saturating_sub(44);
    if path.with_file_name("captured").is_file() {
        if declared != physical || !physical.is_multiple_of(2) {
            bail!("Completed archive WAV has a damaged or incomplete audio payload");
        }
    } else {
        eprintln!("This recording was interrupted. Recovering the available audio.");
    }
    let mut bytes_left = physical & !1;
    transcribe_pieces(
        || {
            if bytes_left == 0 {
                return Ok(None);
            }
            let count = bytes_left.min(2 * MIN_TAIL as u64);
            let mut bytes = vec![0; count as usize];
            source.read_exact(&mut bytes)?;
            bytes_left -= count;
            let samples = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| f32::from(i16::from_le_bytes(*pair)) / 32767.)
                .collect();
            Ok(Some(samples))
        },
        language,
        config,
        provider_override,
    )
}

fn transcribe_pieces(
    next: impl FnMut() -> Result<Option<Vec<f32>>>,
    language: Option<&str>,
    config: &Config,
    provider_override: Option<TranscriptionProvider>,
) -> Result<String> {
    let dir = checkpoints::current();
    let mut backup = super::LocalBackup::default();
    let mut failures = 0;
    let tag = language.unwrap_or(&config.transcription.language);
    stream_windows(next, |index, audio| {
        let attempt = transcribe_window(
            audio,
            language,
            config,
            provider_override,
            dir.as_deref(),
            index,
            failures >= super::cloud::BATCH,
        )?;
        if matches!(attempt, super::Attempt::Local { .. }) {
            failures += 1;
        } else {
            failures = 0;
        }
        let result = attempt.complete(|| backup.replay(tag, audio))?;
        if result.fallback_reason.is_some() {
            tracing::info!(provider = ?result.provider, part = index + 1, "recovered speech section");
        }
        Ok(result.text)
    })
}

fn stream_windows(
    mut next: impl FnMut() -> Result<Option<Vec<f32>>>,
    mut recognize: impl FnMut(usize, &[f32]) -> Result<String>,
) -> Result<String> {
    let mut text = Vec::new();
    let mut window = Vec::new();
    while let Some(piece) = next()? {
        window.extend_from_slice(&piece);
        // Wait for enough look-ahead to avoid a request with only a
        // fraction of a word at EOF.
        while window.len() >= WINDOW_SAMPLES + MIN_TAIL {
            let cut = window_end(&window);
            text.push(recognize(text.len(), &window[..cut])?);
            window.drain(..cut);
        }
    }
    // The last read may leave just over a window of audio. Keep both
    // ranges and cut them identically to a live capture.
    let mut tail = window.as_slice();
    while !tail.is_empty() {
        let (part, rest) = tail.split_at(window_end(tail));
        text.push(recognize(text.len(), part)?);
        tail = rest;
    }
    if text.is_empty() {
        bail!("Recording contains no audio");
    }
    Ok(text.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cantrip::transcribe::{TranscribeOutcome, encode_wav_16k_mono};
    #[test]
    fn forty_five_minutes_and_a_partial_frame_round_trip_with_no_gaps() {
        let total = 45 * 60 * 16_000 + 7;
        let mut remaining = total;
        let mut seen = 0;
        let transcript = stream_windows(
            || {
                if remaining == 0 {
                    return Ok(None);
                }
                let n = MIN_TAIL.min(remaining);
                remaining -= n;
                let mut block = vec![0.1; n];
                if remaining == 0 {
                    block[n - 1] = 0.9;
                }
                Ok(Some(block))
            },
            |index, samples| {
                assert!((MIN_TAIL..=WINDOW_SAMPLES).contains(&samples.len()));
                seen += samples.len();
                if seen == total {
                    assert_eq!(samples.last(), Some(&0.9));
                }
                Ok(index.to_string())
            },
        )
        .unwrap();
        assert_eq!(seen, total);
        assert_eq!(transcript, "0 1 2 3 4 5 6 7 8 9 10 11");
    }

    #[test]
    fn recover_archived_pcm_with_a_matching_window_and_no_network() {
        use crate::cantrip::checkpoints::{Window, with_dir};
        let dir = std::env::temp_dir().join(format!("cantrip-resume-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("audio.wav");
        let audio = encode_wav_16k_mono(&[-1.0, -0.8, 0.0, 0.95, 1.0]).unwrap();
        std::fs::write(&path, &audio).unwrap();

        // Tests disable model setup. Only a matching checkpoint can
        // produce a transcript without a recognizer in this profile.
        let config = Config::default();
        let primary = TranscriptionProvider::Local;
        let window = Window::new(
            &dir,
            "speech",
            0,
            (
                primary,
                vec!["en-US"],
                &config.transcription,
                config.effective_vocabulary(),
            ),
            &audio,
        )
        .unwrap();
        window.save(&TranscribeOutcome {
            text: "A saved window.".into(),
            provider: primary,
            model: "local".into(),
            fallback_reason: None,
        });
        with_dir(Some(&dir), || {
            assert_eq!(
                resume_audio(&path, Some("en"), &config, Some(primary)).unwrap(),
                "A saved window."
            );
            assert!(resume_audio(&path, Some("fr"), &config, Some(primary)).is_err());
        });
        // The last complete PCM sample reached disk, the updated length
        // did not. A torn half-sample can also trail the good payload.
        let mut interrupted = audio.clone();
        interrupted[40..44].copy_from_slice(&8u32.to_le_bytes());
        interrupted.push(0x7f);
        std::fs::write(&path, &interrupted).unwrap();
        with_dir(Some(&dir), || {
            assert_eq!(
                resume_audio(&path, Some("en"), &config, Some(primary)).unwrap(),
                "A saved window."
            );
            assert_eq!(std::fs::read(&path).unwrap(), interrupted);
            std::fs::write(dir.join("captured"), []).unwrap();
            let error = resume_audio(&path, Some("en"), &config, Some(primary)).unwrap_err();
            assert!(error.to_string().contains("damaged"));
        });
        std::fs::remove_dir_all(dir).unwrap();
    }
}
