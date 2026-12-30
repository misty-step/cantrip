//! Cloud transcription for Cantrip: Gemini Transcribe, Gemini multimodal, and OpenRouter audio.

pub(super) mod cloud;
mod local;
mod meeting;
pub(crate) use meeting::transcribe_meeting_chunk;
mod names;
pub(crate) use names::Names;
mod replay;
pub(crate) use local::{LocalBackup, prepare_local_backup};
pub(super) use replay::resume_audio;
pub use replay::transcribe_file;

use std::io::Cursor;
use std::path::Path;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use color_eyre::eyre::{Result, WrapErr, bail, eyre};
use serde::Serialize;

use super::catalog::{self, Provider, Task};
use super::config::{Config, TranscriptionProvider};
use super::secrets;
use super::usage::Request;
pub(crate) use cloud::model_not_found;

const GEMINI_API_BASE: &str = "https://generativelanguage.googleapis.com";
const OPENROUTER_CHAT_URL: &str = "https://openrouter.ai/api/v1/chat/completions";
/// Four minutes is ~9.8 MiB of base64 PCM. File uploads are unnecessary
/// regardless of the total take length.
const WINDOW_SAMPLES: usize = 4 * 60 * SAMPLE_RATE_HZ as usize;
const MIN_TAIL: usize = 30 * SAMPLE_RATE_HZ as usize;
const SAMPLE_RATE_HZ: u32 = 16_000;

/// Encodes normalized 16 kHz mono f32 samples into 16-bit PCM WAV bytes.
pub fn encode_wav_16k_mono(samples: &[f32]) -> Result<Vec<u8>> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE_HZ,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut bytes = Vec::with_capacity(samples.len() * 2 + 44);
    {
        let cursor = Cursor::new(&mut bytes);
        let mut writer =
            hound::WavWriter::new(cursor, spec).wrap_err("failed to initialize WAV encoder")?;
        for &sample in samples {
            let clamped = sample.clamp(-1.0, 1.0);
            let scaled = (clamped * f32::from(i16::MAX)).round() as i16;
            writer.write_sample(scaled)?;
        }
        writer.finalize()?;
    }
    Ok(bytes)
}

/// Result of a Cantrip transcription call, including any provider failover.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, serde::Deserialize)]
pub struct TranscribeOutcome {
    pub text: String,
    pub provider: TranscriptionProvider,
    pub model: String,
    pub fallback_reason: Option<String>,
}

fn window_end(samples: &[f32]) -> usize {
    if samples.len() <= WINDOW_SAMPLES {
        return samples.len();
    }
    // Choose the same quiet point before and after a WAV round trip.
    let end = WINDOW_SAMPLES.min(samples.len() - MIN_TAIL);
    let search = 10 * SAMPLE_RATE_HZ as usize;
    let start = end - search;
    let pcm = samples[start..end]
        .iter()
        .map(|s| (s.clamp(-1., 1.) * 32767.).round())
        .collect::<Vec<_>>();
    start + crate::transcription::gguf_session::quiet_cut(&pcm, search)
}

fn audio_timeout(wav: &[u8], config: &Config) -> Duration {
    // One extra second per four seconds of PCM, for upload and generation.
    let seconds = wav.len() as u64 / (2 * u64::from(SAMPLE_RATE_HZ));
    Duration::from_millis(
        config
            .transcription
            .timeout_ms
            .max(12_000)
            .saturating_add(seconds * 250),
    )
}

/// HTTP workers hand rejected windows back to the owner. Keeping the
/// checkpoint with the failed attempt lets local recovery use the exact
/// same input fingerprint and preserves successful cloud windows.
enum Attempt {
    /// Completed Transcribe 1 meeting response with zero generated tokens.
    NoSpeech,
    Complete(TranscribeOutcome),
    Local {
        checkpoint: Option<super::checkpoints::Window>,
        reason: Option<String>,
    },
}

impl Attempt {
    fn complete(
        self,
        recognize: impl FnOnce() -> Result<(String, String)>,
    ) -> Result<TranscribeOutcome> {
        let (checkpoint, reason) = match self {
            Self::Complete(result) => return Ok(result),
            Self::NoSpeech => bail!("No speech in dictation"),
            Self::Local { checkpoint, reason } => (checkpoint, reason),
        };
        let (text, model) = recognize().wrap_err_with(|| {
            reason
                .clone()
                .unwrap_or_else(|| "Local speech recognition failed".into())
        })?;
        if text.trim().is_empty() {
            bail!("Local speech recognition returned empty text");
        }
        let result = TranscribeOutcome {
            text,
            model,
            provider: TranscriptionProvider::Local,
            fallback_reason: reason,
        };
        if let Some(checkpoint) = checkpoint {
            checkpoint.save(&result);
        }
        Ok(result)
    }
}

pub(crate) fn transcribe_samples_with_fallback(
    samples: &[f32],
    language: Option<&str>,
    config: &Config,
    provider_override: Option<TranscriptionProvider>,
    backup: &mut LocalBackup,
    names: Option<&Names>,
) -> Result<TranscribeOutcome> {
    let dir = super::checkpoints::current();
    let request = |index, window: &[f32], skip| {
        transcribe_window(
            window,
            language,
            config,
            provider_override,
            dir.as_deref(),
            index,
            skip,
        )
    };
    let tag = language.unwrap_or(&config.transcription.language);
    let mut review = names
        .filter(|_| {
            config.allows_cloud_audio()
                && !super::offline::forced()
                && local::can_check_names(tag, backup)
        })
        .map(|_| config.effective_vocabulary())
        .filter(|v| !v.is_empty())
        .map(names::Review::new);
    if samples.is_empty() || (review.is_none() && samples.len() <= WINDOW_SAMPLES) {
        return request(0, samples, false)?.complete(|| backup.recognize(tag, samples));
    }
    let mut windows = Vec::new();
    let mut remaining = samples;
    while !remaining.is_empty() {
        let (window, tail) = remaining.split_at(window_end(remaining));
        windows.push(window);
        remaining = tail;
    }
    let result = join_windows(
        &windows,
        request,
        |window, check| {
            if check {
                backup.check_names(tag, window)
            } else {
                backup.recognize(tag, window)
            }
        },
        review.as_mut(),
    )?;
    if let (Some(review), Some(names)) = (review, names) {
        review.finish(names);
    }
    Ok(result)
}

/// Only deliver a complete transcript. A missing window must surface as
/// a failed take so History can retry and local fallback can use all audio.
fn join_windows(
    windows: &[&[f32]],
    transcribe: impl Fn(usize, &[f32], bool) -> Result<Attempt> + Sync,
    mut recognize: impl FnMut(&[f32], bool) -> Result<(String, String)>,
    mut review: Option<&mut names::Review>,
) -> Result<TranscribeOutcome> {
    let mut parts = Vec::with_capacity(windows.len());
    let mut fallback = None;
    let mut models = Vec::new();
    let mut provider = None;
    let mut skip_cloud = false;
    for batch in windows.chunks(cloud::BATCH) {
        let request = || {
            cloud::in_order(batch, |offset, window| {
                transcribe(parts.len() + offset, window, skip_cloud)
            })
        };
        let attempts = if let Some(active) = review.as_mut().filter(|_| !skip_cloud) {
            active.alongside(batch, request, |audio| {
                recognize(audio, true).ok().map(|r| r.0)
            })
        } else {
            request()
        };
        // A whole failed batch means a likely outage. Subsequent windows
        // still read valid checkpoints before going straight to local.
        skip_cloud |= attempts
            .iter()
            .all(|a| matches!(a, Ok(Attempt::Local { .. })));
        for (attempt, window) in attempts.into_iter().zip(batch) {
            let result = attempt.and_then(|attempt| attempt.complete(|| recognize(window, false)));
            let index = parts.len() + 1;
            let result = result.map_err(|error| {
                eyre!("Audio window {index}/{} failed: {error:#}", windows.len())
            })?;
            if result.text.trim().is_empty() {
                bail!("Audio window {index}/{} returned empty text", windows.len());
            }
            parts.push(result.text);
            if !models.contains(&result.model) {
                models.push(result.model);
            }
            if let Some(reason) = result.fallback_reason {
                provider = Some(result.provider);
                fallback.get_or_insert_with(|| {
                    format!("Audio window {index}/{}: {reason}", windows.len())
                });
            }
            provider.get_or_insert(result.provider);
        }
    }
    Ok(TranscribeOutcome {
        text: parts.join(" "),
        provider: provider.ok_or_else(|| eyre!("Recording contains no audio"))?,
        model: models.join(" + "),
        fallback_reason: fallback,
    })
}

fn transcribe_window(
    samples: &[f32],
    language: Option<&str>,
    config: &Config,
    provider_override: Option<TranscriptionProvider>,
    dir: Option<&Path>,
    index: usize,
    skip_cloud: bool,
) -> Result<Attempt> {
    // Apply the permission before picking a provider or computing its cache
    // identity. A CLI override or a History retry cannot bypass a local choice.
    let primary = if config.allows_cloud_audio() {
        provider_override.unwrap_or(config.transcription.provider)
    } else {
        TranscriptionProvider::Local
    };
    if samples.is_empty() {
        return Ok(Attempt::Complete(TranscribeOutcome {
            text: String::new(),
            provider: primary,
            model: model_name_for_provider(config, primary),
            fallback_reason: None,
        }));
    }
    let wav = encode_wav_16k_mono(samples)?;
    let checkpoint = dir.and_then(|dir| {
        super::checkpoints::Window::new(
            dir,
            "speech",
            index,
            (
                primary,
                normalized_gemini_languages(language, &config.transcription.language),
                &config.transcription,
                config.effective_vocabulary(),
            ),
            &wav,
        )
    });
    if let Some(result) = checkpoint
        .as_ref()
        .and_then(|c| c.read::<TranscribeOutcome>())
        && !result.text.trim().is_empty()
    {
        return Ok(Attempt::Complete(result));
    }
    if primary == TranscriptionProvider::Local || crate::cantrip::offline::forced() || skip_cloud {
        let reason = (primary != TranscriptionProvider::Local).then(|| {
            if crate::cantrip::offline::forced() {
                "Offline mode".to_owned()
            } else {
                "Cloud speech unavailable".to_owned()
            }
        });
        return Ok(Attempt::Local { checkpoint, reason });
    }
    Ok(route_window(
        config,
        primary,
        checkpoint,
        |provider, model| {
            transcribe_wav_for_provider(&wav, language, config, provider, model, Source::Take(dir))
        },
    ))
}

fn route_window(
    config: &Config,
    primary: TranscriptionProvider,
    checkpoint: Option<super::checkpoints::Window>,
    mut request: impl FnMut(TranscriptionProvider, &str) -> Result<Option<String>>,
) -> Attempt {
    let alternate = (primary == TranscriptionProvider::Gemini
        && config.transcription.fallback_openrouter)
        .then_some(TranscriptionProvider::Openrouter);
    let mut failures = Vec::new();
    for provider in std::iter::once(primary).chain(alternate) {
        let service = match provider {
            TranscriptionProvider::Gemini => Provider::Gemini,
            TranscriptionProvider::Openrouter => Provider::OpenRouter,
            TranscriptionProvider::Local => break,
        };
        let saved = model_name_for_provider(config, provider);
        let mut model = catalog::resolve(service, Task::Speech, &saved)
            .map_or_else(|| saved.clone(), |candidate| candidate.id);
        if model.is_empty() || catalog::unavailable(service, Task::Speech, &model) {
            failures.push(format!("{provider:?} speech model unavailable"));
            continue;
        }
        // Retry this exact window once, without changing its checkpoint key,
        // saved choice, or consent to share audio with another provider.
        let mut retried = false;
        let response = loop {
            let response = request(provider, &model);
            if !response.as_ref().is_err_and(model_not_found) {
                break response;
            }
            let next = catalog::retire(service, Task::Speech, &model);
            let Some(next) = next.filter(|m| !retried && m.id != model) else {
                break response;
            };
            model = next.id;
            retried = true;
        };
        if !saved.is_empty() && saved != model {
            failures.push("Saved speech model unavailable".to_owned());
        }
        // Log only safe, predefined categories. Transport errors may contain
        // request URLs and remote errors can quote audio or transcript data.
        let reason = match response {
            Ok(None) => return Attempt::NoSpeech,
            Ok(Some(text)) if !text.trim().is_empty() => {
                let result = TranscribeOutcome {
                    text,
                    provider,
                    model,
                    fallback_reason: (!failures.is_empty()).then(|| failures.join(". ")),
                };
                if let Some(checkpoint) = checkpoint {
                    checkpoint.save(&result);
                }
                return Attempt::Complete(result);
            }
            Ok(_) => format!("{provider:?} returned empty speech"),
            Err(error) if model_not_found(&error) => {
                format!("{provider:?} speech model unavailable")
            }
            Err(error) => super::health::humanize_cloud_error(&format!("{provider:?}: {error}"))
                .unwrap_or_else(|| format!("{provider:?} returned no usable transcript")),
        };
        tracing::warn!(%reason,"trying another speech model");
        failures.push(reason);
    }
    Attempt::Local {
        checkpoint,
        reason: Some(failures.join(". ")),
    }
}

fn model_name_for_provider(config: &Config, provider: TranscriptionProvider) -> String {
    match provider {
        TranscriptionProvider::Gemini => config.transcription.model.trim().to_owned(),
        TranscriptionProvider::Openrouter => {
            config.transcription.openrouter_model.trim().to_owned()
        }
        TranscriptionProvider::Local => "local".to_owned(),
    }
}

#[derive(Clone, Copy)]
enum Source<'a> {
    Take(Option<&'a Path>),
    Meeting,
}

fn transcribe_wav_for_provider(
    wav: &[u8],
    language: Option<&str>,
    config: &Config,
    provider: TranscriptionProvider,
    model: &str,
    source: Source<'_>,
) -> Result<Option<String>> {
    let usage = Request::speech(match source {
        Source::Take(dir) => dir,
        Source::Meeting => None,
    });
    if !Config::current_cloud_access().audio() {
        bail!("Cloud speech permission changed");
    }
    match provider {
        TranscriptionProvider::Gemini => {
            let api_key = secrets::gemini_api_key()?;
            transcribe_gemini_wav(
                wav,
                language,
                config,
                model,
                api_key.as_str(),
                usage,
                source,
            )
        }
        TranscriptionProvider::Openrouter => {
            let api_key = secrets::openrouter_api_key()?;
            transcribe_openrouter_wav(wav, language, config, model, api_key.as_str(), usage)
                .map(Some)
        }
        TranscriptionProvider::Local => {
            bail!("local transcription provider requested on cloud transcription path")
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GeminiGenerateRequest<'a> {
    contents: Vec<GeminiContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    generation_config: Option<GeminiGenerationConfig<'a>>,
}

#[derive(Debug, Serialize)]
struct GeminiContent {
    parts: Vec<GeminiPart>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum GeminiPart {
    Prompt { text: String },
    Audio { inline_data: GeminiBlob },
}

#[derive(Debug, Serialize)]
struct GeminiBlob {
    mime_type: &'static str,
    data: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GeminiGenerationConfig<'a> {
    audio_transcription_config: GeminiAudioTranscriptionConfig<'a>,
}

/// Crucially, `customVocabulary` MUST NOT coexist with `diarization` or
/// `wordTimestamp` (the Gemini API rejects requests that combine them).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GeminiAudioTranscriptionConfig<'a> {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    language_codes: Vec<&'a str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    custom_vocabulary: Vec<String>,
}

fn normalized_gemini_languages<'a>(language: Option<&'a str>, configured: &'a str) -> Vec<&'a str> {
    let raw = language
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| configured.trim());
    if raw.is_empty() || raw.eq_ignore_ascii_case("auto") {
        Vec::new()
    } else if raw.eq_ignore_ascii_case("en") {
        vec!["en-US"]
    } else {
        vec![raw]
    }
}

fn build_gemini_inline_payload<'a>(
    wav: &[u8],
    language: Option<&'a str>,
    config: &'a Config,
    dedicated: bool,
) -> GeminiGenerateRequest<'a> {
    let mut parts = vec![];
    let generation_config = if dedicated {
        Some(GeminiGenerationConfig {
            audio_transcription_config: GeminiAudioTranscriptionConfig {
                language_codes: normalized_gemini_languages(
                    language,
                    &config.transcription.language,
                ),
                custom_vocabulary: config.effective_vocabulary(),
            },
        })
    } else {
        // General Gemini models accept inline audio with a text instruction.
        // audioTranscriptionConfig is specific to the Transcribe family.
        parts.push(GeminiPart::Prompt {
            text: audio_prompt(language, config),
        });
        None
    };
    parts.push(GeminiPart::Audio {
        inline_data: GeminiBlob {
            mime_type: "audio/wav",
            data: BASE64.encode(wav),
        },
    });
    GeminiGenerateRequest {
        contents: vec![GeminiContent { parts }],
        generation_config,
    }
}

fn transcribe_gemini_wav(
    wav: &[u8],
    language: Option<&str>,
    config: &Config,
    model: &str,
    api_key: &str,
    usage: Request,
    source: Source<'_>,
) -> Result<Option<String>> {
    let dedicated = catalog::dedicated_transcription(model);
    let timeout = audio_timeout(wav, config);
    let body = serde_json::to_vec(&build_gemini_inline_payload(
        wav, language, config, dedicated,
    ))?;
    gemini_generate(model, api_key, timeout, &body, usage, |body| {
        if matches!(source, Source::Meeting) && dedicated {
            meeting::decode(body)
        } else {
            parse_gemini_response(body).map(Some)
        }
    })
}

pub(super) fn gemini_generate<T>(
    model: &str,
    api_key: &str,
    timeout: Duration,
    body: &[u8],
    usage: Request,
    decode: impl FnOnce(&str) -> Result<T>,
) -> Result<T> {
    if !super::catalog::valid_id(super::catalog::Provider::Gemini, model) {
        bail!("Invalid Gemini model");
    }
    let url = format!("{GEMINI_API_BASE}/v1beta/models/{model}:generateContent");
    let agent = crate::net::agent(&url, |b| {
        b.max_redirects(0)
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
    });

    let mut resp = agent
        .post(&url)
        .header("x-goog-api-key", api_key)
        .header("Content-Type", "application/json")
        .send(body)
        .map_err(|_| {
            usage.record(Provider::Gemini, model, 0, "", false);
            eyre!("Gemini request failed")
        })?;
    let status = resp.status().as_u16();
    let body = resp.body_mut().read_to_string().map_err(|_| {
        usage.record(Provider::Gemini, model, status, "", false);
        cloud::classify(
            Provider::Gemini,
            status,
            "",
            eyre!("Could not read Gemini response"),
        )
    })?;
    let result = decode_gemini(status, &body, api_key, decode);
    usage.record(Provider::Gemini, model, status, &body, result.is_ok());
    result
}

fn decode_gemini<T>(
    status: u16,
    body: &str,
    api_key: &str,
    decode: impl FnOnce(&str) -> Result<T>,
) -> Result<T> {
    if matches!(status, 401 | 403) || (status == 400 && body.contains("API_KEY_INVALID")) {
        secrets::forget_gemini(api_key);
        if status == 400 {
            bail!("Gemini API key not valid");
        }
    }
    let result = if (200..300).contains(&status) {
        decode(body)
    } else {
        Err(eyre!("Gemini HTTP {status}"))
    };
    result.map_err(|error| cloud::classify(Provider::Gemini, status, body, error))
}

pub fn parse_gemini_response(body: &str) -> Result<String> {
    gemini_text(body, false)
}

pub(super) fn gemini_text(body: &str, require_stop: bool) -> Result<String> {
    let val: serde_json::Value =
        serde_json::from_str(body).map_err(|_| eyre!("Invalid JSON from Gemini"))?;
    candidate_text(&val, require_stop)
}

fn candidate_text(val: &serde_json::Value, require_stop: bool) -> Result<String> {
    if val.get("error").is_some_and(|error| !error.is_null()) {
        bail!("Gemini API error");
    }
    let reason = val.pointer("/candidates/0/finishReason");
    if reason.map_or(require_stop, |reason| reason != "STOP") {
        bail!("Gemini returned an incomplete generation");
    }
    let parts = val
        .pointer("/candidates/0/content/parts")
        .and_then(|v| v.as_array())
        .ok_or_else(|| eyre!("Gemini response missing text"))?;
    let text = parts
        .iter()
        .filter(|p| p["thought"] != true)
        .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
        .collect::<Vec<_>>()
        .join("")
        .trim()
        .to_owned();
    if text.is_empty() {
        bail!("Gemini returned empty text");
    }
    Ok(text)
}

fn audio_prompt(language: Option<&str>, config: &Config) -> String {
    let vocab = config.effective_vocabulary();
    let lang = language
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(config.transcription.language.trim());

    let mut prompt = String::from(
        "Transcribe the spoken audio verbatim. Output ONLY the exact transcript text with \
         standard punctuation and capitalization, zero preamble or timestamps. Write version \
         numbers and product names as spoken, even ones newer than you know.",
    );
    if !lang.is_empty() && !lang.eq_ignore_ascii_case("auto") {
        prompt.push_str(&format!(" Primary spoken language: {lang}."));
    }
    if !vocab.is_empty() {
        let preview = vocab.join(", ");
        prompt.push_str(&format!(" Domain vocabulary spellings: {preview}."));
    }

    prompt
}

pub fn build_openrouter_audio_payload(
    wav: &[u8],
    language: Option<&str>,
    config: &Config,
    model: &str,
) -> serde_json::Value {
    let prompt = audio_prompt(language, config);
    serde_json::json!({
        "model": model,
        "temperature": 0.0,
        "provider": { "data_collection": "deny" },
        "messages": [
            {
                "role": "user",
                "content": [
                    { "type": "text", "text": prompt },
                    {
                        "type": "input_audio",
                        "input_audio": {
                            "data": BASE64.encode(wav),
                            "format": "wav"
                        }
                    }
                ]
            }
        ]
    })
}

fn transcribe_openrouter_wav(
    wav: &[u8],
    language: Option<&str>,
    config: &Config,
    model: &str,
    api_key: &str,
    usage: Request,
) -> Result<String> {
    let timeout = audio_timeout(wav, config);
    let payload = build_openrouter_audio_payload(wav, language, config, model);
    openrouter_generate(model, api_key, timeout, &payload, usage)
}

pub(super) fn openrouter_generate(
    model: &str,
    api_key: &str,
    timeout: Duration,
    payload: &serde_json::Value,
    usage: Request,
) -> Result<String> {
    let agent = crate::net::agent(OPENROUTER_CHAT_URL, |b| {
        b.max_redirects(0)
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
    });
    let payload_bytes = serde_json::to_vec(payload)?;
    let mut resp = agent
        .post(OPENROUTER_CHAT_URL)
        .header("Authorization", &format!("Bearer {api_key}"))
        .header("HTTP-Referer", "https://mistystep.io")
        .header("X-Title", "Cantrip")
        .header("Content-Type", "application/json")
        .send(&payload_bytes)
        .map_err(|_| {
            usage.record(Provider::OpenRouter, model, 0, "", false);
            eyre!("OpenRouter request failed")
        })?;

    let status = resp.status().as_u16();
    let body = resp.body_mut().read_to_string().map_err(|_| {
        usage.record(Provider::OpenRouter, model, status, "", false);
        cloud::classify(
            Provider::OpenRouter,
            status,
            "",
            eyre!("Could not read OpenRouter response"),
        )
    })?;
    if matches!(status, 401 | 403) {
        secrets::forget_openrouter(api_key);
    }
    let result = cloud::openrouter_text(status, &body);
    usage.record(Provider::OpenRouter, model, status, &body, result.is_ok());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn saved_models() -> Config {
        let mut cfg = Config::default();
        cfg.transcription.model = "saved-speech".into();
        cfg.transcription.openrouter_model = "public/voice".into();
        cfg
    }

    #[test]
    fn retired_audio_choice_retries_the_window_and_caches_actual_model_under_original_key() {
        use TranscriptionProvider::Openrouter;
        use serde_json::json;
        let config = saved_models();
        let wav = encode_wav_16k_mono(&[0.2, 0.3]).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let checkpoint = || {
            crate::cantrip::checkpoints::Window::new(
                dir.path(),
                "speech",
                0,
                &config.transcription,
                &wav,
            )
            .unwrap()
        };
        let row = |id, inputs: &[&str]| {
            json!({"id": id, "architecture": {
                "input_modalities": inputs, "output_modalities": ["text"]
            }})
        };
        catalog::seed_fixture(
            Provider::OpenRouter,
            vec![
                row("public/voice", &["text", "audio"]),
                row("public/writing", &["text"]),
                row("future/listener", &["text", "audio"]),
            ],
        );
        let mut calls = Vec::new();
        let result = route_window(&config, Openrouter, Some(checkpoint()), |provider, model| {
            assert_eq!(provider, Openrouter);
            calls.push(build_openrouter_audio_payload(&wav, None, &config, model));
            let (status, body) = if model == "public/voice" {
                (404, "private")
            } else {
                (200, r#"{"choices":[{"finish_reason":"stop","message":{"content":"All words."}}]}"#)
            };
            cloud::openrouter_text(status, body).map(Some)
        }).complete(|| unreachable!()).unwrap();

        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0]["model"], "public/voice");
        assert_eq!(calls[1]["model"], "future/listener");
        assert_eq!(calls[0]["messages"], calls[1]["messages"]);
        assert_eq!(calls[1]["provider"]["data_collection"], "deny");
        assert_eq!(config.transcription.openrouter_model, "public/voice");
        assert_eq!(result.model, "future/listener");
        assert_eq!(result.text, "All words.");
        assert_eq!(
            result.fallback_reason.as_deref(),
            Some("Saved speech model unavailable")
        );
        assert_eq!(checkpoint().read::<TranscribeOutcome>().unwrap(), result);
    }

    #[test]
    fn disappeared_gemini_model_is_replaced_before_uploading_audio() {
        use TranscriptionProvider::Gemini;
        let config = saved_models();
        catalog::seed_fixture(
            Provider::Gemini,
            vec![serde_json::json!({
                "name": "models/new-ear",
                "supportedGenerationMethods":["generateContent"],
                "inputModalities":["AUDIO"],
                "outputModalities":["TEXT"],
                "supportsAudioTranscription":true
            })],
        );
        for cfg in [&config, &Config::default()] {
            let result = route_window(cfg, Gemini, None, |provider, model| {
                assert_eq!(provider, Gemini);
                assert_eq!(model, "new-ear");
                assert!(catalog::dedicated_transcription(model));
                Ok(Some("Words.".into()))
            })
            .complete(|| unreachable!())
            .unwrap();
            assert_eq!(result.model, "new-ear");
            assert_eq!(
                result.fallback_reason.is_some(),
                !cfg.transcription.model.is_empty()
            );
        }
        assert_eq!(config.transcription.model, "saved-speech");
    }

    #[test]
    fn distinguish_cold_catalog_from_absence_without_an_audio_replacement() {
        use TranscriptionProvider::{Local, Openrouter};
        let cfg = saved_models();
        let cold = route_window(&cfg, Openrouter, None, |_, model| {
            assert_eq!(model, "public/voice");
            Ok(Some("Words.".into()))
        })
        .complete(|| unreachable!())
        .unwrap();
        assert_eq!(cold.model, "public/voice");
        assert!(cold.fallback_reason.is_none());

        catalog::seed_fixture(
            Provider::OpenRouter,
            vec![serde_json::json!({
                "id": "public/text",
                "architecture": {"input_modalities": ["text"], "output_modalities": ["text"]}
            })],
        );
        let result = route_window(&cfg, Openrouter, None, |_, _| unreachable!())
            .complete(|| Ok(("Words.".into(), "local".into())))
            .unwrap();
        assert_eq!(result.provider, Local);
        assert!(result.fallback_reason.unwrap().contains("unavailable"));
    }

    #[test]
    fn repeated_model_not_found_is_bounded_and_recovers_locally() {
        use TranscriptionProvider::{Gemini, Local};
        let cfg = saved_models();
        catalog::seed_fixture(
            Provider::Gemini,
            ["saved-speech", "listener-a", "listener-b"]
                .map(|id| {
                    serde_json::json!({
                        "name":format!("models/{id}"),
                        "supportedGenerationMethods":["generateContent"],
                        "inputModalities":["AUDIO", "TEXT"],
                        "outputModalities":["TEXT"]
                    })
                })
                .to_vec(),
        );
        let mut calls = vec![];
        let result = route_window(&cfg, Gemini, None, |provider, model| {
            assert_eq!(provider, Gemini);
            calls.push(model.to_owned());
            decode_gemini(
                400,
                r#"{"error":{"status":"NOT_FOUND","message":"private"}}"#,
                "",
                meeting::decode,
            )
        })
        .complete(|| Ok(("Words.".into(), "local".into())))
        .unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0], "saved-speech");
        assert_ne!(calls[1], calls[0]);
        assert_eq!(result.provider, Local);
        let reason = result.fallback_reason.unwrap();
        assert!(reason.contains("unavailable") && !reason.contains("private"));
    }

    #[test]
    fn audio_permission_precedes_desktop_retry_and_provider_overrides() {
        use crate::cantrip::config::CloudAccess;
        for permission in [CloudAccess::Local, CloudAccess::Text] {
            let cfg = Config {
                cloud_access: Some(permission),
                ..Config::default()
            };
            for requested in [
                None,
                Some(TranscriptionProvider::Gemini),
                Some(TranscriptionProvider::Openrouter),
            ] {
                let attempt =
                    transcribe_window(&[0.7], Some("en"), &cfg, requested, None, 0, false).unwrap();
                assert!(matches!(attempt, Attempt::Local { reason: None, .. }));
            }
        }
    }

    #[test]
    fn exhausted_cloud_routes_use_the_original_audio_and_cache_verified_local_results() {
        use TranscriptionProvider::{Gemini, Local, Openrouter};
        let directory =
            std::env::temp_dir().join(format!("cantrip-local-test-{}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let checkpoint = || {
            crate::cantrip::checkpoints::Window::new(&directory, "speech", 0, "input", b"audio")
                .unwrap()
        };
        let mut config = saved_models();
        config.transcription.fallback_local = false;
        config.transcription.fallback_openrouter = true;
        let mut requests = vec![];
        let attempt = route_window(&config, Gemini, Some(checkpoint()), |provider, _| {
            requests.push(provider);
            if provider == Gemini {
                Ok(Some("  ".into()))
            } else {
                bail!("HTTP 401 private sentinel")
            }
        });
        assert_eq!(requests, [Gemini, Openrouter]);
        let result = attempt
            .complete(|| Ok(("Local sentence.".into(), "Parakeet".into())))
            .unwrap();
        assert_eq!(result.provider, Local);
        let reason = result.fallback_reason.as_ref().unwrap();
        assert!(reason.contains("401") && !reason.contains("sentinel"));
        assert_eq!(checkpoint().read::<TranscribeOutcome>().unwrap(), result);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn requested_cloud_alternate_precedes_local_and_disabled_alternate_is_never_contacted() {
        use TranscriptionProvider::{Gemini, Openrouter};
        let mut config = saved_models();
        config.transcription.fallback_openrouter = true;
        let recovered = route_window(&config, Gemini, None, |provider, _| {
            if provider == Gemini {
                bail!("timeout")
            }
            Ok(Some("alternate result".into()))
        })
        .complete(|| unreachable!())
        .unwrap();
        assert_eq!(recovered.provider, Openrouter);
        config.transcription.fallback_openrouter = false;
        let failed = route_window(&config, Gemini, None, |provider, _| {
            assert_eq!(provider, Gemini);
            bail!("offline")
        })
        .complete(|| Ok(("".into(), "local".into())));
        assert!(failed.is_err());
    }

    #[test]
    fn cloud_limits_explain_the_local_fallback_without_echoing_provider_data() {
        let mut config = saved_models();
        config.transcription.fallback_openrouter = true;
        let result = route_window(
            &config,
            TranscriptionProvider::Gemini,
            None,
            |provider, _| match provider {
                TranscriptionProvider::Gemini => bail!("Gemini HTTP 429: private"),
                TranscriptionProvider::Openrouter => bail!("OpenRouter HTTP 403: private"),
                TranscriptionProvider::Local => unreachable!(),
            },
        )
        .complete(|| Ok(("fixture".into(), "local".into())))
        .unwrap();
        assert_eq!(result.provider, TranscriptionProvider::Local);
        let reason = result.fallback_reason.unwrap();
        assert!(reason.contains("Gemini rate-limited (429)"));
        assert!(reason.contains("OpenRouter denied access (403)"));
        assert!(!reason.contains("private"));
    }

    #[test]
    fn a_batch_outage_yields_to_serial_local_inference_on_the_owner_thread() {
        let samples = (0..8).map(|i| vec![i as f32]).collect::<Vec<_>>();
        let windows = samples.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let owner = std::thread::current().id();
        let mut local = Vec::new();
        let result = join_windows(
            &windows,
            |index, _, skip| {
                assert_eq!(skip, index >= 6);
                if index == 0 || index == 2 || index == 6 {
                    Ok(Attempt::Complete(TranscribeOutcome {
                        text: index.to_string(),
                        model: "cloud".into(),
                        provider: TranscriptionProvider::Gemini,
                        fallback_reason: None,
                    }))
                } else {
                    Ok(Attempt::Local {
                        checkpoint: None,
                        reason: Some("outage".into()),
                    })
                }
            },
            |audio, check| {
                assert!(!check);
                assert_eq!(std::thread::current().id(), owner);
                local.push(audio[0] as usize);
                Ok((audio[0].to_string(), "local".into()))
            },
            None,
        )
        .unwrap();
        assert_eq!(local, [1, 3, 4, 5, 7]);
        assert_eq!(result.text, "0 1 2 3 4 5 6 7");
        assert_eq!(result.model, "cloud + local");
        assert_eq!(result.provider, TranscriptionProvider::Local);
    }

    #[test]
    fn local_provider_skips_all_credentials_and_network_requests() {
        let attempt = transcribe_window(
            &[0.1; 160],
            Some("en"),
            &Config::default(),
            Some(TranscriptionProvider::Local),
            None,
            0,
            false,
        )
        .unwrap();
        let local = attempt
            .complete(|| Ok(("Local.".into(), "local".into())))
            .unwrap();
        assert_eq!(local.provider, TranscriptionProvider::Local);
        assert!(local.fallback_reason.is_none());
    }

    #[test]
    fn avoids_a_tiny_tail_and_sends_each_sample_once() {
        let samples = vec![0.1; WINDOW_SAMPLES + 1];
        let cut = window_end(&samples);
        assert!(cut > WINDOW_SAMPLES / 2 && cut <= WINDOW_SAMPLES);
        assert!(samples.len() - cut >= MIN_TAIL);
        assert_eq!(window_end(&samples[cut..]), samples.len() - cut);
        assert!(audio_timeout(&vec![0; WINDOW_SAMPLES * 2], &Config::default()).as_secs() >= 60);
    }

    #[test]
    fn missing_middle_window_never_delivers_a_partial_take() {
        let audio: Vec<Vec<f32>> = (0..12).map(|i| vec![i as f32]).collect();
        let windows = audio.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let recognize = |chunk: &[f32]| -> Result<TranscribeOutcome> {
            let failed_over = chunk[0] == 4.;
            Ok(TranscribeOutcome {
                text: chunk[0].to_string(),
                provider: if failed_over {
                    TranscriptionProvider::Openrouter
                } else {
                    TranscriptionProvider::Gemini
                },
                model: if failed_over { "backup" } else { "primary" }.into(),
                fallback_reason: failed_over.then(|| "timeout".into()),
            })
        };
        let result = join_windows(
            &windows,
            |_, chunk, _| recognize(chunk).map(Attempt::Complete),
            |_, _| unreachable!(),
            None,
        )
        .unwrap();
        assert_eq!(result.text, "0 1 2 3 4 5 6 7 8 9 10 11");
        assert_eq!(result.model, "primary + backup");
        assert!(result.fallback_reason.unwrap().contains("5/12"));
        let failure = join_windows(
            &windows,
            |_, window, _| {
                if window[0] == 6. {
                    bail!("Transcription failed");
                }
                recognize(window).map(Attempt::Complete)
            },
            |_, _| unreachable!(),
            None,
        )
        .unwrap_err();
        assert!(failure.to_string().contains("7/12"));
    }

    #[test]
    fn gemini_rejects_incomplete_audio_and_redacts_provider_messages() {
        let partial = r#"{"candidates":[{"finishReason":"MAX_TOKENS","content":{"parts":[{"text":"fragment"}]}}]}"#;
        assert!(parse_gemini_response(partial).is_err());
        let error = parse_gemini_response(r#"{"error":{"message":"private"}}"#).unwrap_err();
        assert!(!format!("{error:#}").contains("private"));
    }

    #[test]
    fn encodes_valid_16k_mono_pcm_wav() {
        let samples = vec![0.0_f32, 0.25, -0.25, 0.5, -0.5];
        let wav = encode_wav_16k_mono(&samples).unwrap();
        assert_eq!(&wav[..4], b"RIFF");
        let reader = hound::WavReader::new(Cursor::new(&wav)).unwrap();
        assert_eq!(reader.spec().sample_rate, 16_000);
        assert_eq!(reader.spec().channels, 1);
        assert_eq!(reader.spec().bits_per_sample, 16);
        assert_eq!(reader.duration(), 5);
    }

    #[test]
    fn file_glossary_reaches_both_speech_interfaces() {
        let cfg: Config = toml::from_str(
            r#"[vocabulary]
terms = ["Better Auth", "Omarchy", "better auth"]"#,
        )
        .unwrap();
        let payload =
            serde_json::to_value(build_gemini_inline_payload(b"RIFF", None, &cfg, true)).unwrap();
        assert_eq!(
            payload["generationConfig"]["audioTranscriptionConfig"]["customVocabulary"],
            serde_json::json!(["Better Auth", "Omarchy"])
        );
        assert!(audio_prompt(None, &cfg).contains("Better Auth, Omarchy"));
    }

    #[test]
    fn gemini_payload_never_combines_custom_vocabulary_with_diarization() {
        let mut cfg = Config::default();
        cfg.vocabulary.terms = vec!["Red Kite".into()];
        let payload =
            serde_json::to_value(build_gemini_inline_payload(b"RIFF", None, &cfg, true)).unwrap();
        let audio_cfg = &payload["generationConfig"]["audioTranscriptionConfig"];
        assert_eq!(
            audio_cfg["customVocabulary"],
            serde_json::json!(["Red Kite"])
        );
        assert!(audio_cfg.get("diarization").is_none());
        assert!(audio_cfg.get("wordTimestamp").is_none());
        assert_eq!(audio_cfg["languageCodes"], serde_json::json!(["en-US"]));
    }

    #[test]
    fn gemini_auto_language_omits_language_codes() {
        let cfg = Config::default();
        let payload = serde_json::to_value(build_gemini_inline_payload(
            b"RIFF",
            Some("auto"),
            &cfg,
            true,
        ))
        .unwrap();
        let audio_cfg = &payload["generationConfig"]["audioTranscriptionConfig"];
        assert!(audio_cfg.get("languageCodes").is_none());
        assert!(audio_cfg.get("customVocabulary").is_none());
    }

    #[test]
    fn parses_gemini_response_parts_and_surfaces_errors() {
        let ok_json =
            r#"{"candidates":[{"content":{"parts":[{"text":"Hello "},{"text":"world."}]}}]}"#;
        assert_eq!(parse_gemini_response(ok_json).unwrap(), "Hello world.");

        let err_json = r#"{"error":{"code":400,"message":"Invalid argument"}}"#;
        assert!(parse_gemini_response(err_json).is_err());

        let empty_json = r#"{"candidates":[{"content":{"parts":[{"text":"   "}]}}]}"#;
        assert!(parse_gemini_response(empty_json).is_err());
    }

    #[test]
    fn general_gemini_gets_a_prompt_instead_of_transcribe_only_parameters() {
        let cfg = Config::default();
        let payload = serde_json::to_value(build_gemini_inline_payload(
            b"RIFF",
            Some("fr"),
            &cfg,
            false,
        ))
        .unwrap();
        assert!(payload.get("generationConfig").is_none());
        let parts = &payload["contents"][0]["parts"];
        assert!(parts[0]["text"].as_str().unwrap().contains("language: fr"));
        assert_eq!(parts[1]["inline_data"]["mime_type"], "audio/wav");
        assert_eq!(parts[1]["inline_data"]["data"], BASE64.encode(b"RIFF"));
    }

    #[test]
    fn gemini_edit_requires_stop_and_discards_thoughts() {
        let complete = r#"{"candidates":[{"finishReason":"STOP","content":{"parts":[{"text":"internal", "thought":true},{"text":"result"}]}}]}"#;
        assert_eq!(gemini_text(complete, true).unwrap(), "result");
        assert!(gemini_text(&complete.replace("STOP", "MAX_TOKENS"), true).is_err());
        assert!(
            gemini_text(
                r#"{"candidates":[{"content":{"parts":[{"text":"partial"}]}}]}"#,
                true
            )
            .is_err()
        );
    }

    #[test]
    fn openrouter_audio_payload_denies_data_collection() {
        let cfg = Config::default();
        let payload = build_openrouter_audio_payload(b"wavbytes", None, &cfg, "public/voice");
        assert_eq!(payload["provider"]["data_collection"], "deny");
        assert_eq!(payload["messages"][0]["content"][1]["type"], "input_audio");
        assert_eq!(
            payload["messages"][0]["content"][1]["input_audio"]["format"],
            "wav"
        );
    }
}
