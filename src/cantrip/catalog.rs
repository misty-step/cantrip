//! Authenticated, read-only discovery for the two model pickers. Keep request
//! errors and bodies here. Only model metadata and fixed statuses reach the UI.
mod capabilities;
mod live;
pub(crate) use capabilities::Snapshot;
pub(crate) use live::*;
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
    super::health::short_model_name(display_id(model))
}

// A direct Gemini model is a single path segment on a fixed host. An
// OpenRouter model is sent in JSON and can include an author and variant.
pub(super) fn valid_id(provider: Provider, id: &str) -> bool {
    (1..=192).contains(&id.len())
        && (id.as_bytes()[0].is_ascii_alphanumeric()
            || (provider == Provider::OpenRouter && id.starts_with('~')))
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

fn get_json(
    url: &str,
    timeout: Duration,
    auth: Option<(Provider, &str)>,
) -> Result<Value, Failure> {
    let agent = crate::net::agent(url, |b| {
        b.max_redirects(0)
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
    });
    let request = agent.get(url);
    let request = match auth {
        Some((Provider::Gemini, key)) => request.header("x-goog-api-key", key),
        Some((Provider::OpenRouter, key)) => {
            request.header("Authorization", &format!("Bearer {key}"))
        }
        None => request,
    };
    let mut resp = request.call().map_err(|_| Failure::Offline)?;
    let status = resp.status().as_u16();
    let body = resp
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_string()
        .map_err(|_| Failure::Unavailable)?;
    decode(status, &body)
}

fn request(provider: Provider, key: &str, url: &str, timeout: Duration) -> Result<Value, Failure> {
    let result = get_json(url, timeout, Some((provider, key)));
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
    let mut rows = pages(provider, |url| {
        let timeout = deadline
            .checked_duration_since(Instant::now())
            .ok_or(Failure::Offline)?;
        request(provider, key.as_str(), url, timeout)
    })?;
    // Google lists generation methods and a thinking bit, but may omit
    // modalities. Cross-reference only exact Google IDs in the public index.
    // The URL is constant: no key, selection, query, audio or text is sent.
    if provider == Provider::Gemini
        && rows.iter().any(|r| r["inputModalities"].is_null())
        && !super::offline::forced()
        && let Some(left) = deadline.checked_duration_since(Instant::now())
        && let Ok(index) = get_json(
            "https://openrouter.ai/api/v1/models",
            left.min(Duration::from_secs(3)),
            None,
        )
    {
        supplement(&mut rows, &index);
    }
    Ok(rows)
}

fn supplement(rows: &mut [Value], index: &Value) {
    let google: std::collections::HashMap<_, _> = index["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row["id"].as_str()?.strip_prefix("google/")?;
            Some((id, &row["architecture"]))
        })
        .collect();
    for row in rows {
        let Some(id) = row["name"].as_str().and_then(|n| n.strip_prefix("models/")) else {
            continue;
        };
        let Some(arch) = google.get(id) else {
            continue;
        };
        for (src, dst) in [
            ("input_modalities", "inputModalities"),
            ("output_modalities", "outputModalities"),
        ] {
            if row[dst].is_null() && row[src].is_null() && arch[src].is_array() {
                row[dst] = arch[src].clone();
            }
        }
    }
}

/// Opt-in diagnostic. No user content,
/// prices, credential material, provider errors or model names printed.
pub(super) fn summary() {
    for provider in [Provider::Gemini, Provider::OpenRouter] {
        match fetch(provider) {
            Ok(rows) => {
                let snapshot = Snapshot::new(provider, rows);
                println!(
                    "{provider:?} · {} speech · {} cleanup",
                    snapshot.eligible(Task::Speech).len(),
                    snapshot.eligible(Task::Cleanup).len()
                )
            }
            Err(status) => println!("{provider:?} · {status:?}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn google_modalities_and_thinking_do_not_depend_on_names() {
        let data = Snapshot::new(
            Provider::Gemini,
            vec![
                json!({"name":"models/unseen","inputModalities":["TEXT","AUDIO"],"outputModalities":["TEXT"],"supportedGenerationMethods":["generateContent"],"thinking":true,"supportedThinkingLevels":["HIGH","LOW"]}),
                json!({"name":"models/text","inputModalities":["TEXT"],"thinking":false,"supportedGenerationMethods":["generateContent"]}),
                json!({"name":"models/unlisted","supportedGenerationMethods":["generateContent"],"thinking":true}),
                json!({"name":"models/untrusted/../../elsewhere","inputModalities":["TEXT","AUDIO"],"supportedGenerationMethods":["generateContent"]}),
                json!({"name":"models/not-chat","supportedGenerationMethods":["countTokens"]}),
            ],
        );
        assert_eq!(data.eligible(Task::Speech).len(), 1);
        assert_eq!(data.eligible(Task::Cleanup).len(), 3);
        assert_eq!(data.levels("unseen"), ["default", "low", "high"]);
        assert!(data.levels("text").is_empty());
        assert!(!data.unavailable(Task::Speech, "unlisted"));
        assert_eq!(
            data.replacement(Task::Speech, "gone").unwrap().selection(),
            "gemini:unseen"
        );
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
        let data = Snapshot::new(Provider::OpenRouter, rows);
        let speech = data.eligible(Task::Speech);
        assert_eq!(speech.len(), 1);
        assert_eq!(speech[0].id, "test/speech");
        let cleanup = data.eligible(Task::Cleanup);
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

#[cfg(test)]
#[test]
fn effort_limits_and_ranking_follow_the_provider_not_the_identifier() {
    use serde_json::json;
    let arch = json!({"input_modalities":["audio","text"],"output_modalities":["text"]});
    let catalog = Snapshot::new(
        Provider::OpenRouter,
        vec![
            json!({"id":"new/listener","architecture":arch,"supported_parameters":["include_reasoning"],"context_length":4096}),
            json!({"id":"new/writer","architecture":arch,"supported_parameters":["reasoning"],"reasoning":{"supported_efforts":["high","low"],"mandatory":true},"context_length":65536}),
            json!({"id":"new/plain","architecture":arch}),
        ],
    );
    assert!(catalog.levels("new/listener").contains(&"medium"));
    assert_eq!(catalog.levels("new/writer"), ["default", "low", "high"]);
    assert!(catalog.levels("new/plain").is_empty());
    assert_eq!(
        catalog.replacement(Task::Speech, "").unwrap().id,
        "new/writer"
    );
}

#[test]
fn public_modalities_only_fill_gaps_for_exact_direct_ids() {
    use serde_json::json;
    let mut rows = vec![
        json!({"name":"models/future","supportedGenerationMethods":["generateContent"],"thinking":true}),
        json!({"name":"models/plain","supportedGenerationMethods":["generateContent"],"inputModalities":["TEXT"]}),
        json!({"name":"models/other","supportedGenerationMethods":["generateContent"]}),
    ];
    let audio = json!({"input_modalities":["audio","text"],"output_modalities":["text"]});
    supplement(
        &mut rows,
        &json!({"data":[
            {"id":"google/future","architecture":audio},
            {"id":"google/plain","architecture":audio},
            {"id":"another/other","architecture":audio},
            {"id":"google/not-listed","architecture":audio}
        ]}),
    );
    let catalog = Snapshot::new(Provider::Gemini, rows);
    let speech = catalog.eligible(Task::Speech);
    assert_eq!(speech.len(), 1);
    assert_eq!(speech[0].selection(), "gemini:future");
    assert_eq!(catalog.levels("future"), ["default", "low", "high"]);
}
