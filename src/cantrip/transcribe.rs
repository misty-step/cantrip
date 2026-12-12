//! Cloud transcription for Cantrip: native Google `gemini-transcribe-1` and OpenRouter audio.

use std::io::Cursor;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use color_eyre::eyre::{Result, WrapErr, bail, eyre};
use serde::Serialize;

use super::config::{Config, MAX_GEMINI_VOCAB_TERMS, TranscriptionProvider};
use super::secrets;

const GEMINI_API_BASE: &str = "https://generativelanguage.googleapis.com";
const OPENROUTER_CHAT_URL: &str = "https://openrouter.ai/api/v1/chat/completions";
/// Gemini unary `inline_data` stays safely under the ~20 MiB request ceiling.
pub const GEMINI_INLINE_LIMIT_BYTES: usize = 18 * 1024 * 1024;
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
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TranscribeOutcome {
    pub text: String,
    pub provider: TranscriptionProvider,
    pub model: String,
    pub fallback_reason: Option<String>,
}

/// Transcribes 16 kHz mono audio samples using the configured cloud provider.
pub fn transcribe_samples(
    samples: &[f32],
    language: Option<&str>,
    config: &Config,
    provider_override: Option<TranscriptionProvider>,
) -> Result<String> {
    transcribe_samples_with_fallback(samples, language, config, provider_override)
        .map(|outcome| outcome.text)
}

/// Transcribes 16 kHz mono audio samples with automatic cloud failover
/// (`Gemini` → `Openrouter` when `config.transcription.fallback_openrouter` is enabled).
pub fn transcribe_samples_with_fallback(
    samples: &[f32],
    language: Option<&str>,
    config: &Config,
    provider_override: Option<TranscriptionProvider>,
) -> Result<TranscribeOutcome> {
    if samples.is_empty() {
        let primary = provider_override.unwrap_or(config.transcription.provider);
        return Ok(TranscribeOutcome {
            text: String::new(),
            provider: primary,
            model: model_name_for_provider(config, primary),
            fallback_reason: None,
        });
    }
    let wav = encode_wav_16k_mono(samples)?;
    let primary = provider_override.unwrap_or(config.transcription.provider);
    match transcribe_wav_for_provider(&wav, language, config, primary) {
        Ok(text) => Ok(TranscribeOutcome {
            text,
            provider: primary,
            model: model_name_for_provider(config, primary),
            fallback_reason: None,
        }),
        Err(primary_err)
            if primary == TranscriptionProvider::Gemini
                && config.transcription.fallback_openrouter =>
        {
            let short_primary = super::health::humanize_cloud_error(&primary_err.to_string())
                .unwrap_or_else(|| primary_err.to_string());
            tracing::warn!(error = %primary_err, "Gemini Transcribe failed; failing over to OpenRouter Audio");
            match transcribe_wav_for_provider(
                &wav,
                language,
                config,
                TranscriptionProvider::Openrouter,
            ) {
                Ok(text) => Ok(TranscribeOutcome {
                    text,
                    provider: TranscriptionProvider::Openrouter,
                    model: config.transcription.openrouter_model.trim().to_owned(),
                    fallback_reason: Some(short_primary),
                }),
                Err(fallback_err) => {
                    let short_fb = super::health::humanize_cloud_error(&fallback_err.to_string())
                        .unwrap_or_else(|| fallback_err.to_string());
                    Err(eyre!(
                        "Cloud transcription failed (Gemini: {short_primary}; OpenRouter: {short_fb})"
                    ))
                }
            }
        }
        Err(err) => Err(err),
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

fn transcribe_wav_for_provider(
    wav: &[u8],
    language: Option<&str>,
    config: &Config,
    provider: TranscriptionProvider,
) -> Result<String> {
    match provider {
        TranscriptionProvider::Gemini => {
            let api_key = secrets::gemini_api_key()?;
            transcribe_gemini_wav(wav, language, config, api_key.as_str())
        }
        TranscriptionProvider::Openrouter => {
            let api_key = secrets::openrouter_api_key()?;
            transcribe_openrouter_wav(wav, language, config, api_key.as_str())
        }
        TranscriptionProvider::Local => {
            bail!("local transcription provider requested on cloud transcription path")
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GeminiGenerateRequest<'a> {
    contents: Vec<GeminiContent<'a>>,
    generation_config: GeminiGenerationConfig<'a>,
}

#[derive(Debug, Serialize)]
struct GeminiContent<'a> {
    parts: Vec<GeminiPart<'a>>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum GeminiPart<'a> {
    InlineData { inline_data: GeminiBlob<'a> },
    FileData { file_data: GeminiFileRef<'a> },
}

#[derive(Debug, Serialize)]
struct GeminiBlob<'a> {
    mime_type: &'a str,
    data: String,
}

#[derive(Debug, Serialize)]
struct GeminiFileRef<'a> {
    mime_type: &'a str,
    file_uri: &'a str,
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
) -> GeminiGenerateRequest<'a> {
    let vocab = config
        .effective_vocabulary()
        .into_iter()
        .take(MAX_GEMINI_VOCAB_TERMS)
        .collect();
    GeminiGenerateRequest {
        contents: vec![GeminiContent {
            parts: vec![GeminiPart::InlineData {
                inline_data: GeminiBlob {
                    mime_type: "audio/wav",
                    data: BASE64.encode(wav),
                },
            }],
        }],
        generation_config: GeminiGenerationConfig {
            audio_transcription_config: GeminiAudioTranscriptionConfig {
                language_codes: normalized_gemini_languages(
                    language,
                    &config.transcription.language,
                ),
                custom_vocabulary: vocab,
            },
        },
    }
}

fn build_gemini_file_payload<'a>(
    file_uri: &'a str,
    language: Option<&'a str>,
    config: &'a Config,
) -> GeminiGenerateRequest<'a> {
    let vocab = config
        .effective_vocabulary()
        .into_iter()
        .take(MAX_GEMINI_VOCAB_TERMS)
        .collect();
    GeminiGenerateRequest {
        contents: vec![GeminiContent {
            parts: vec![GeminiPart::FileData {
                file_data: GeminiFileRef {
                    mime_type: "audio/wav",
                    file_uri,
                },
            }],
        }],
        generation_config: GeminiGenerationConfig {
            audio_transcription_config: GeminiAudioTranscriptionConfig {
                language_codes: normalized_gemini_languages(
                    language,
                    &config.transcription.language,
                ),
                custom_vocabulary: vocab,
            },
        },
    }
}

pub fn transcribe_gemini_wav(
    wav: &[u8],
    language: Option<&str>,
    config: &Config,
    api_key: &str,
) -> Result<String> {
    let model = config.transcription.model.trim();
    if model.is_empty() {
        bail!("cantrip config [transcription].model is empty");
    }
    let timeout = Duration::from_millis(config.transcription.timeout_ms.max(5_000));
    let url = format!("{GEMINI_API_BASE}/v1beta/models/{model}:generateContent");
    let agent = crate::net::agent(&url, |b| {
        b.timeout_global(Some(timeout)).http_status_as_error(false)
    });

    let (payload_json, uploaded_name) = if wav.len() <= GEMINI_INLINE_LIMIT_BYTES {
        (
            serde_json::to_value(build_gemini_inline_payload(wav, language, config))?,
            None,
        )
    } else {
        let (file_uri, file_name) = upload_gemini_file(&agent, wav, api_key)?;
        (
            serde_json::to_value(build_gemini_file_payload(&file_uri, language, config))?,
            Some(file_name),
        )
    };

    let body_bytes = serde_json::to_vec(&payload_json)?;
    let response = agent
        .post(&url)
        .header("x-goog-api-key", api_key)
        .header("Content-Type", "application/json")
        .send(&body_bytes);

    if let Some(name) = uploaded_name {
        best_effort_delete_gemini_file(&agent, &name, api_key);
    }

    let mut resp =
        response.map_err(|err| eyre!("Gemini Transcribe request failed ({model}): {err}"))?;
    let status = resp.status().as_u16();
    let body = resp
        .body_mut()
        .read_to_string()
        .wrap_err("failed to read Gemini Transcribe response")?;
    if status >= 400 {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&body)
            && let Some(msg) = val.pointer("/error/message").and_then(|v| v.as_str())
        {
            bail!("Gemini Transcribe error ({model}, HTTP {status}): {msg}");
        }
        bail!("Gemini Transcribe HTTP {status} ({model}): {body}");
    }
    parse_gemini_response(&body)
}

fn upload_gemini_file(agent: &ureq::Agent, wav: &[u8], api_key: &str) -> Result<(String, String)> {
    let start_url = format!("{GEMINI_API_BASE}/upload/v1beta/files");
    let start_meta = serde_json::json!({
        "file": { "display_name": "cantrip-dictation.wav" }
    });
    let start_meta_bytes = serde_json::to_vec(&start_meta)?;
    let start_resp = agent
        .post(&start_url)
        .header("x-goog-api-key", api_key)
        .header("X-Goog-Upload-Protocol", "resumable")
        .header("X-Goog-Upload-Command", "start")
        .header(
            "X-Goog-Upload-Header-Content-Length",
            &wav.len().to_string(),
        )
        .header("X-Goog-Upload-Header-Content-Type", "audio/wav")
        .header("Content-Type", "application/json")
        .send(&start_meta_bytes)
        .wrap_err("Gemini Files API upload start failed")?;
    let upload_url = start_resp
        .headers()
        .get("x-goog-upload-url")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| eyre!("Gemini Files API missing x-goog-upload-url header"))?
        .to_owned();

    let mut finish_resp = agent
        .post(&upload_url)
        .header("X-Goog-Upload-Offset", "0")
        .header("X-Goog-Upload-Command", "upload, finalize")
        .header("Content-Type", "audio/wav")
        .send(wav)
        .wrap_err("Gemini Files API upload finalize failed")?;
    let body = finish_resp.body_mut().read_to_string()?;
    let json: serde_json::Value = serde_json::from_str(&body)?;
    let uri = json
        .pointer("/file/uri")
        .and_then(|v| v.as_str())
        .ok_or_else(|| eyre!("Gemini Files API response missing file.uri"))?
        .to_owned();
    let name = json
        .pointer("/file/name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned();
    Ok((uri, name))
}

fn best_effort_delete_gemini_file(agent: &ureq::Agent, name: &str, api_key: &str) {
    if name.is_empty() {
        return;
    }
    let delete_url = format!("{GEMINI_API_BASE}/v1beta/{name}");
    let _ = agent
        .delete(&delete_url)
        .header("x-goog-api-key", api_key)
        .call();
}

pub fn parse_gemini_response(body: &str) -> Result<String> {
    let val: serde_json::Value =
        serde_json::from_str(body).wrap_err("invalid JSON from Gemini Transcribe")?;
    if let Some(msg) = val.pointer("/error/message").and_then(|v| v.as_str()) {
        bail!("Gemini Transcribe API error: {msg}");
    }
    let Some(parts) = val
        .pointer("/candidates/0/content/parts")
        .and_then(|v| v.as_array())
    else {
        if let Some(reason) = val
            .pointer("/candidates/0/finishReason")
            .and_then(|v| v.as_str())
        {
            bail!("Gemini Transcribe returned no content (finishReason={reason})");
        }
        bail!("Gemini Transcribe response missing candidates[0].content.parts");
    };
    let text = parts
        .iter()
        .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
        .collect::<Vec<_>>()
        .join("")
        .trim()
        .to_owned();
    if text.is_empty() {
        bail!("Gemini Transcribe returned an empty transcript");
    }
    Ok(text)
}

pub fn build_openrouter_audio_payload(
    wav: &[u8],
    language: Option<&str>,
    config: &Config,
) -> serde_json::Value {
    let model = config.transcription.openrouter_model.trim();
    let vocab = config.effective_vocabulary();
    let lang = language
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
        .unwrap_or(config.transcription.language.trim());

    let mut prompt = String::from(
        "Transcribe the spoken audio verbatim. Output ONLY the exact transcript text with \
         standard punctuation and capitalization, zero preamble or timestamps.",
    );
    if !lang.is_empty() && !lang.eq_ignore_ascii_case("auto") {
        prompt.push_str(&format!(" Primary spoken language: {lang}."));
    }
    if !vocab.is_empty() {
        let preview = vocab
            .iter()
            .take(80)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        prompt.push_str(&format!(" Domain vocabulary spellings: {preview}."));
    }

    let payload = serde_json::json!({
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
    });
    payload
}

pub fn transcribe_openrouter_wav(
    wav: &[u8],
    language: Option<&str>,
    config: &Config,
    api_key: &str,
) -> Result<String> {
    let model = config.transcription.openrouter_model.trim();
    if model.is_empty() {
        bail!("cantrip config [transcription].openrouter_model is empty");
    }
    let timeout = Duration::from_millis(config.transcription.timeout_ms.max(5_000));
    let agent = crate::net::agent(OPENROUTER_CHAT_URL, |b| {
        b.timeout_global(Some(timeout)).http_status_as_error(false)
    });
    let payload = build_openrouter_audio_payload(wav, language, config);

    let payload_bytes = serde_json::to_vec(&payload)?;
    let mut resp = agent
        .post(OPENROUTER_CHAT_URL)
        .header("Authorization", &format!("Bearer {api_key}"))
        .header("HTTP-Referer", "https://mistystep.io")
        .header("X-Title", "Cantrip")
        .header("Content-Type", "application/json")
        .send(&payload_bytes)
        .map_err(|err| eyre!("OpenRouter audio request failed ({model}): {err}"))?;

    let status = resp.status().as_u16();
    let body = resp
        .body_mut()
        .read_to_string()
        .wrap_err("failed to read OpenRouter audio response")?;
    let val: serde_json::Value = serde_json::from_str(&body)
        .wrap_err_with(|| format!("OpenRouter HTTP {status}: {body}"))?;
    if let Some(msg) = val.pointer("/error/message").and_then(|v| v.as_str()) {
        bail!("OpenRouter audio error ({model}, HTTP {status}): {msg}");
    }
    if status >= 400 {
        bail!("OpenRouter audio HTTP {status} ({model}): {body}");
    }
    let text = val
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if text.is_empty() {
        bail!("OpenRouter audio returned an empty transcript");
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn gemini_payload_never_combines_custom_vocabulary_with_diarization() {
        let cfg = Config::default();
        let payload =
            serde_json::to_value(build_gemini_inline_payload(b"RIFF", None, &cfg)).unwrap();
        let audio_cfg = &payload["generationConfig"]["audioTranscriptionConfig"];
        assert!(
            audio_cfg["customVocabulary"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
        );
        assert!(audio_cfg.get("diarization").is_none());
        assert!(audio_cfg.get("wordTimestamp").is_none());
        assert_eq!(audio_cfg["languageCodes"], serde_json::json!(["en-US"]));
    }

    #[test]
    fn gemini_auto_language_omits_language_codes() {
        let cfg = Config::default();
        let payload =
            serde_json::to_value(build_gemini_inline_payload(b"RIFF", Some("auto"), &cfg)).unwrap();
        let audio_cfg = &payload["generationConfig"]["audioTranscriptionConfig"];
        assert!(audio_cfg.get("languageCodes").is_none());
    }

    #[test]
    fn gemini_file_payload_uses_file_data_for_large_audio() {
        let cfg = Config::default();
        let payload = serde_json::to_value(build_gemini_file_payload(
            "https://generativelanguage.googleapis.com/v1beta/files/abc123",
            Some("en"),
            &cfg,
        ))
        .unwrap();
        assert_eq!(
            payload["contents"][0]["parts"][0]["file_data"]["file_uri"],
            "https://generativelanguage.googleapis.com/v1beta/files/abc123"
        );
        assert_eq!(
            payload["generationConfig"]["audioTranscriptionConfig"]["languageCodes"],
            serde_json::json!(["en-US"])
        );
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
    fn openrouter_audio_payload_denies_data_collection() {
        let cfg = Config::default();
        let payload = build_openrouter_audio_payload(b"wavbytes", None, &cfg);
        assert_eq!(payload["provider"]["data_collection"], "deny");
        assert_eq!(payload["messages"][0]["content"][1]["type"], "input_audio");
        assert_eq!(
            payload["messages"][0]["content"][1]["input_audio"]["format"],
            "wav"
        );
    }
}
