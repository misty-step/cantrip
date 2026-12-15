//! Authenticated, read-only discovery for the two model pickers. Keep request
//! errors and bodies here. Only model metadata and fixed statuses reach the UI.
use std::collections::HashSet;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::secrets;

const GEMINI_LIST: &str = "https://generativelanguage.googleapis.com/v1beta/models";
const OPENROUTER_LIST: &str = "https://openrouter.ai/api/v1/models/user";
const GEMINI_PREFIX: &str = "gemini:";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Provider {
    Gemini,
    OpenRouter,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Task {
    Speech,
    Cleanup,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Failure {
    MissingKey,
    Rejected,
    Offline,
    RateLimited,
    Unavailable,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Model {
    pub provider: Provider,
    pub id: String,
    pub name: String,
}

impl Model {
    /// Keep existing OpenRouter ids intact, including google/gemini-… routes.
    pub fn selection(&self) -> String {
        match self.provider {
            Provider::Gemini => format!("{GEMINI_PREFIX}{}", self.id),
            Provider::OpenRouter => self.id.clone(),
        }
    }
}

pub fn cleanup_provider(model: &str) -> Provider {
    if model.starts_with(GEMINI_PREFIX) {
        Provider::Gemini
    } else {
        Provider::OpenRouter
    }
}

pub fn display_id(model: &str) -> &str {
    model.strip_prefix(GEMINI_PREFIX).unwrap_or(model)
}

pub(crate) fn display_name(model: &str) -> &str {
    match display_id(model) {
        "gemini-transcribe-1" => "Gemini Transcribe 1",
        "openai/gpt-6.1-terra" => "GPT-6.1 Terra",
        "thinkingmachines/inkling-2-small" => "Inkling 2 Small",
        id => super::health::short_model_name(id),
    }
}

// A direct Gemini model is a single path segment on a fixed host. An
// OpenRouter model is sent in JSON and can include an author and variant.
pub(super) fn valid_id(provider: Provider, id: &str) -> bool {
    (1..=192).contains(&id.len())
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || b"-._".contains(&b)
                || (provider == Provider::OpenRouter && b"/:~".contains(&b))
        })
        && !id.starts_with(GEMINI_PREFIX)
}

fn contains(array: &Value, tag: &str) -> bool {
    array
        .as_array()
        .is_some_and(|values| values.iter().any(|v| v == tag))
}

fn gemini_supports(model: &Value, id: &str, task: Task) -> bool {
    if !contains(&model["supportedGenerationMethods"], "generateContent")
        || !id.starts_with("gemini-")
    {
        return false;
    }
    // models.list supplies methods but no input/output modalities. Limit
    // discovery to documented transcription and general multimodal families.
    if id.contains("transcribe") {
        return task == Task::Speech;
    }
    if [
        "audio",
        "tts",
        "image",
        "robotics",
        "computer-use",
        "live",
        "research",
        "agent",
        "embedding",
    ]
    .iter()
    .any(|suffix| id.contains(suffix))
    {
        return false;
    }
    id.split('-')
        .any(|part| matches!(part, "flash" | "pro" | "hydrogen"))
}

fn openrouter_supports(model: &Value, task: Task) -> bool {
    let arch = &model["architecture"];
    // Both routes use chat completions and send an instruction. A dedicated
    // STT endpoint or audio-only response cannot satisfy that contract.
    contains(&arch["input_modalities"], "text")
        && (task == Task::Cleanup || contains(&arch["input_modalities"], "audio"))
        && contains(&arch["output_modalities"], "text")
        && !contains(&arch["output_modalities"], "image")
        && !contains(&arch["output_modalities"], "audio")
}

fn parse_model(provider: Provider, task: Task, item: &Value) -> Option<Model> {
    let (id, name) = match provider {
        Provider::Gemini => {
            let id = item["name"].as_str()?.strip_prefix("models/")?;
            if !gemini_supports(item, id, task) {
                return None;
            }
            (id, &item["displayName"])
        }
        Provider::OpenRouter => {
            if !openrouter_supports(item, task) {
                return None;
            }
            (item["id"].as_str()?, &item["name"])
        }
    };
    if !valid_id(provider, id) {
        return None;
    }
    let name = name
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty() && name.len() <= 192 && !name.chars().any(char::is_control))
        .unwrap_or(id);
    Some(Model {
        provider,
        id: id.into(),
        name: name.into(),
    })
}

fn page_url(provider: Provider, token: Option<&str>) -> Result<String, Failure> {
    if provider == Provider::OpenRouter {
        return Ok(OPENROUTER_LIST.to_owned());
    }
    let mut url = url::Url::parse(GEMINI_LIST).map_err(|_| Failure::Unavailable)?;
    url.query_pairs_mut().append_pair("pageSize", "1000");
    if let Some(token) = token {
        url.query_pairs_mut().append_pair("pageToken", token);
    }
    Ok(url.into())
}

fn decode(status: u16, body: &str) -> Result<Value, Failure> {
    match status {
        401 | 403 => Err(Failure::Rejected),
        400 if body.contains("API_KEY_INVALID") => Err(Failure::Rejected),
        429 => Err(Failure::RateLimited),
        200 => serde_json::from_str(body).map_err(|_| Failure::Unavailable),
        _ => Err(Failure::Unavailable),
    }
}

fn request(provider: Provider, key: &str, url: &str, timeout: Duration) -> Result<Value, Failure> {
    let agent = crate::net::agent(url, |b| {
        b.max_redirects(0)
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
    });
    let request = agent.get(url);
    let request = match provider {
        Provider::Gemini => request.header("x-goog-api-key", key),
        Provider::OpenRouter => request.header("Authorization", &format!("Bearer {key}")),
    };
    let mut resp = request.call().map_err(|_| Failure::Offline)?;
    let status = resp.status().as_u16();
    let body = resp
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_string()
        .map_err(|_| Failure::Unavailable)?;
    let result = decode(status, &body);
    if matches!(result, Err(Failure::Rejected)) {
        match provider {
            Provider::Gemini => secrets::forget_gemini(key),
            Provider::OpenRouter => secrets::forget_openrouter(key),
        }
    }
    result
}

fn pages(
    provider: Provider,
    mut get: impl FnMut(&str) -> Result<Value, Failure>,
) -> Result<Vec<Value>, Failure> {
    let mut rows = vec![];
    let mut url = page_url(provider, None)?;
    for _ in 0..8 {
        let mut page = get(&url)?;
        let field = match provider {
            Provider::Gemini => "models",
            Provider::OpenRouter => "data",
        };
        let values = page
            .get_mut(field)
            .and_then(Value::as_array_mut)
            .ok_or(Failure::Unavailable)?;
        rows.append(values);
        let token = page["nextPageToken"].as_str().filter(|s| !s.is_empty());
        if provider == Provider::OpenRouter || token.is_none() {
            return Ok(rows);
        }
        url = page_url(provider, token)?;
    }
    Err(Failure::Unavailable)
}

fn fetch(provider: Provider) -> Result<Vec<Value>, Failure> {
    if super::offline::forced() {
        return Err(Failure::Offline);
    }
    let key = match provider {
        Provider::Gemini => secrets::gemini_api_key(),
        Provider::OpenRouter => secrets::openrouter_api_key(),
    }
    .map_err(|_| Failure::MissingKey)?;
    let deadline = Instant::now() + Duration::from_secs(12);
    pages(provider, |url| {
        let timeout = deadline
            .checked_duration_since(Instant::now())
            .ok_or(Failure::Offline)?;
        request(provider, key.as_str(), url, timeout)
    })
}

fn eligible(provider: Provider, task: Task, rows: &[Value]) -> Vec<Model> {
    let mut seen = HashSet::new();
    rows.iter()
        .filter_map(|item| parse_model(provider, task, item))
        .filter(|model| seen.insert(model.id.clone()))
        .collect()
}

/// Blocking. Run each provider on its own worker to isolate slow providers.
pub fn discover(provider: Provider, task: Task) -> Result<Vec<Model>, Failure> {
    fetch(provider).map(|rows| eligible(provider, task, &rows))
}

/// Opt-in diagnostic. One metadata lookup per provider, no user content,
/// prices, credential material, provider errors or model names printed.
pub(super) fn summary() {
    for provider in [Provider::Gemini, Provider::OpenRouter] {
        match fetch(provider) {
            Ok(rows) => println!(
                "{provider:?} · {} speech · {} cleanup",
                eligible(provider, Task::Speech, &rows).len(),
                eligible(provider, Task::Cleanup, &rows).len()
            ),
            Err(status) => println!("{provider:?} · {status:?}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn gemini_method_and_family_gate_each_task() {
        let mut rows = vec![];
        for id in [
            "gemini-transcribe-1",
            "gemini-3-flash",
            "gemini-3-flash-preview-tts",
            "gemini-3-pro-image",
            "gemini-3-flash-live",
            "gemini-3-pro-native-audio",
            "gemini-3-flash/../../elsewhere",
            "unrelated",
        ] {
            rows.push(json!({"name": format!("models/{id}"), "supportedGenerationMethods": ["generateContent"]}));
        }
        rows.push(
            json!({"name":"models/gemini-3-pro", "supportedGenerationMethods":["countTokens"]}),
        );
        let speech = eligible(Provider::Gemini, Task::Speech, &rows);
        assert_eq!(speech.len(), 2);
        assert_eq!(speech[0].id, "gemini-transcribe-1");
        let cleanup = eligible(Provider::Gemini, Task::Cleanup, &rows);
        assert_eq!(cleanup.len(), 1);
        let selected = cleanup[0].selection();
        assert_eq!(cleanup_provider(&selected), Provider::Gemini);
        assert_eq!(display_id(&selected), "gemini-3-flash");
    }

    #[test]
    fn openrouter_requires_a_text_response_and_an_instruction_channel() {
        let mut rows = vec![];
        for (id, inputs, outputs) in [
            ("test/text:free", vec!["text"], vec!["text"]),
            ("test/speech", vec!["audio", "text"], vec!["text"]),
            ("test/speech", vec!["audio", "text"], vec!["text"]),
            ("test/stt", vec!["audio"], vec!["text"]),
            ("test/tts", vec!["text"], vec!["audio"]),
            ("test/image", vec!["text"], vec!["text", "image"]),
            ("test/embed", vec!["text"], vec!["embeddings"]),
            ("gemini:injected", vec!["text"], vec!["text"]),
        ] {
            rows.push(json!({"id":id, "name":"sample", "architecture":{
                "input_modalities":inputs,"output_modalities":outputs,
            }}));
        }
        let speech = eligible(Provider::OpenRouter, Task::Speech, &rows);
        assert_eq!(speech.len(), 1);
        assert_eq!(speech[0].id, "test/speech");
        let cleanup = eligible(Provider::OpenRouter, Task::Cleanup, &rows);
        assert_eq!(cleanup.len(), 2);
        assert_eq!(cleanup[0].selection(), "test/text:free");
        assert_eq!(
            cleanup_provider("google/gemini-3-flash"),
            Provider::OpenRouter
        );
    }

    #[test]
    fn pagination_stays_on_the_original_host_and_ends() {
        let mut calls = 0;
        let rows = pages(Provider::Gemini, |url| {
            calls += 1;
            assert!(url.starts_with(GEMINI_LIST));
            if calls == 1 {
                Ok(json!({"models":[1], "nextPageToken":"x&key=evil"}))
            } else {
                assert!(url.ends_with("pageToken=x%26key%3Devil"));
                Ok(json!({"models":[2]}))
            }
        })
        .unwrap();
        assert_eq!(rows, vec![json!(1), json!(2)]);
        assert_eq!(
            pages(Provider::Gemini, |_| Ok(
                json!({"models":[],"nextPageToken":"loop"})
            )),
            Err(Failure::Unavailable)
        );
        assert_eq!(
            pages(Provider::OpenRouter, |url| {
                assert_eq!(url, "https://openrouter.ai/api/v1/models/user");
                Ok(json!({"data":[]}))
            }),
            Ok(vec![])
        );
    }

    #[test]
    fn provider_errors_only_return_closed_statuses() {
        assert_eq!(decode(401, "private"), Err(Failure::Rejected));
        assert_eq!(decode(400, "API_KEY_INVALID"), Err(Failure::Rejected));
        assert_eq!(decode(429, "private"), Err(Failure::RateLimited));
        assert_eq!(decode(503, "private"), Err(Failure::Unavailable));
        assert_eq!(decode(200, "<html>"), Err(Failure::Unavailable));
        assert_eq!(
            pages(Provider::OpenRouter, |_| Ok(json!({"error":"private"}))),
            Err(Failure::Unavailable)
        );
    }
}
