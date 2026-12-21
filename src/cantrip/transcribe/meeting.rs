//! A bounded meeting chunk owns neither a dictation checkpoint nor a HUD.
use color_eyre::eyre::{Result, eyre};
use serde_json::Value;

use super::local::LocalTask;
use super::{
    Attempt, Config, LocalBackup, Source, TranscriptionProvider, candidate_text,
    encode_wav_16k_mono, route_window, transcribe_wav_for_provider,
};

/// Transcribe 1 represents silence with a single STOP candidate, no content
/// and usage entirely accounted for by audio input. Missing output alone can
/// also mean a block, an error or a truncated response.
pub(super) fn decode(body: &str) -> Result<Option<String>> {
    let value: Value = serde_json::from_str(body).map_err(|_| eyre!("Invalid JSON from Gemini"))?;
    let usage = &value["usageMetadata"];
    let candidate = &value["candidates"][0];
    if value["error"].is_null()
        && value["promptFeedback"].is_null()
        && value["candidates"].as_array().is_some_and(|v| v.len() == 1)
        && candidate["finishReason"] == "STOP"
        && candidate.get("content").is_none()
        && candidate["error"].is_null()
        && usage["promptTokenCount"].as_u64().is_some_and(|n| n > 0)
        && usage["totalTokenCount"] == usage["promptTokenCount"]
        && (usage["candidatesTokenCount"].is_null() || usage["candidatesTokenCount"] == 0)
    {
        return Ok(None);
    }
    candidate_text(&value, true).map(Some)
}

pub(crate) fn transcribe_meeting_chunk(
    samples: &[f32],
    language: &str,
    config: &Config,
    provider: TranscriptionProvider,
    backup: &mut LocalBackup,
) -> Result<String> {
    if samples.is_empty() {
        return Ok(String::new());
    }
    if !config.allows_cloud_audio()
        || provider == TranscriptionProvider::Local
        || crate::cantrip::offline::forced()
    {
        return backup
            .meeting(language, samples, LocalTask::RecoverWords)
            .map(|(text, _)| text);
    }
    let wav = encode_wav_16k_mono(samples)?;
    let result = route_window(config, provider, None, |route, model| {
        transcribe_wav_for_provider(&wav, Some(language), config, route, model, Source::Meeting)
    });
    finish(result, |task| backup.meeting(language, samples, task))
}

fn finish(
    result: Attempt,
    local: impl FnOnce(LocalTask) -> Result<(String, String)>,
) -> Result<String> {
    match result {
        Attempt::NoSpeech => local(LocalTask::ConfirmSilence).map(|(text, _)| text),
        other => other
            .complete(|| local(LocalTask::RecoverWords))
            .map(|outcome| outcome.text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cantrip::transcribe::{decode_gemini, parse_gemini_response};
    use TranscriptionProvider::{Gemini, Openrouter};
    use serde_json::json;

    fn no_speech() -> Value {
        json!({"candidates":[{"finishReason":"STOP"}],
            "usageMetadata":{"promptTokenCount":200,"totalTokenCount":200}})
    }

    #[test]
    fn only_a_complete_input_only_response_can_mean_no_speech() {
        let mut v = no_speech();
        assert_eq!(decode(&v.to_string()).unwrap(), None);
        assert!(parse_gemini_response(&v.to_string()).is_err());
        assert!(decode_gemini(503, &v.to_string(), "", decode).is_err());
        for (field, invalid) in [
            ("/candidates/0/finishReason", json!("SAFETY")),
            ("/candidates/0/finishReason", json!("MAX_TOKENS")),
            ("/candidates/0/finishReason", Value::Null),
            ("/candidates", json!([])),
            ("/usageMetadata", Value::Null),
            ("/usageMetadata/totalTokenCount", json!(201)),
            ("/usageMetadata/promptTokenCount", json!(0)),
        ] {
            let mut broken = no_speech();
            *broken.pointer_mut(field).unwrap() = invalid;
            assert!(decode(&broken.to_string()).is_err(), "{field}");
        }
        for (field, invalid) in [
            ("promptFeedback", json!({"blockReason":"SAFETY"})),
            ("error", json!({"message":"private"})),
        ] {
            let mut broken = no_speech();
            broken[field] = invalid;
            assert!(decode(&broken.to_string()).is_err());
        }
        v["usageMetadata"]["candidatesTokenCount"] = json!(1);
        assert!(decode(&v.to_string()).is_err());
        v["candidates"][0]["content"] = json!({"parts":[{"text":"quiet word"}]});
        assert_eq!(
            decode(&v.to_string()).unwrap().as_deref(),
            Some("quiet word")
        );
        assert!(decode("bad json").is_err());
    }

    #[test]
    fn a_quiet_chunk_gets_one_local_check_and_never_another_cloud_request() {
        let mut config = super::super::tests::saved_models();
        config.transcription.fallback_openrouter = true;
        for words in [Some(""), Some("Softly spoken"), None] {
            let result = route_window(&config, Gemini, None, |route, _| {
                assert_eq!(route, Gemini);
                decode(&no_speech().to_string())
            });
            let outcome = finish(result, |task| {
                assert!(task == LocalTask::ConfirmSilence);
                words
                    .map(|w| (w.to_owned(), "local".into()))
                    .ok_or_else(|| eyre!("decoder failed"))
            });
            if let Some(expected) = words {
                assert_eq!(outcome.unwrap(), expected);
            } else {
                assert!(outcome.is_err());
            }
        }
    }

    #[test]
    fn real_failures_keep_the_configured_recovery_chain_and_cannot_become_silence() {
        let mut config = super::super::tests::saved_models();
        for alternate in [false, true] {
            config.transcription.fallback_openrouter = alternate;
            let mut visited = Vec::new();
            let attempt = route_window(&config, Gemini, None, |route, _| {
                visited.push(route);
                Err(eyre!("HTTP 503"))
            });
            assert_eq!(
                visited,
                if alternate {
                    vec![Gemini, Openrouter]
                } else {
                    vec![Gemini]
                }
            );
            assert!(
                finish(attempt, |task| {
                    assert!(task == LocalTask::RecoverWords);
                    Ok((String::new(), "local".into()))
                })
                .is_err()
            );
        }
    }
}
