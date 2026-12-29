//! Desktop host for the shared account library. No provider values are included
//! in command output or passed to History.
#[cfg(target_os = "macos")]
mod mac;
pub(crate) mod phone;
#[cfg(unix)]
mod settings;
#[cfg(target_os = "macos")]
pub(crate) use mac::{open_note, start};
#[cfg(unix)]
mod cli;
#[cfg(unix)]
pub(crate) use cli::cli;
#[cfg(unix)]
use serde_json::{Value, json};

#[cfg(unix)]
fn post(token: &str, data: &[u8]) -> (u16, Vec<u8>) {
    if super::offline::forced() {
        return (0, vec![]);
    }
    let configure = |cfg: crate::net::Config| {
        cfg.max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(std::time::Duration::from_secs(45)))
    };
    // An isolated test profile can use a loopback-only disposable service.
    let port = crate::app_paths::support_override()
        .and_then(|_| std::env::var_os("CANTRIP_TEST_PORT"))
        .and_then(|v| v.to_str()?.parse::<u16>().ok());
    let (agent, url) = if let Some(port) = port {
        (
            crate::net::loopback_agent(configure),
            format!("http://127.0.0.1:{port}/v2"),
        )
    } else {
        let url = "https://cantrip-sync.mistystep.io/v2";
        (crate::net::agent(url, configure), url.to_owned())
    };
    let Ok(mut response) = agent
        .post(url)
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .send(data)
    else {
        return (0, vec![]);
    };
    let status = response.status().as_u16();
    let bytes = response
        .body_mut()
        .with_config()
        .limit(900000)
        .read_to_vec()
        .unwrap_or_default();
    answered(status, bytes)
}

/// A refused device forgets its keys. Only the service answers in JSON, so a
/// page from a network in between is an outage.
#[cfg(unix)]
fn answered(status: u16, body: Vec<u8>) -> (u16, Vec<u8>) {
    if status == 403 && serde_json::from_slice::<serde::de::IgnoredAny>(&body).is_err() {
        return (0, vec![]);
    }
    (status, body)
}

/// The person deleted this recording, so the next sync removes its account
/// copy. Expiry doesn't come here: what expires locally stays in the account.
pub(crate) fn forget(folder: &str) {
    if let Ok(base) = crate::app_paths::support_dir() {
        forget_in(&base, folder);
    }
}

pub(crate) fn forget_in(base: &std::path::Path, folder: &str) {
    // Not `run`, which also publishes the notes it gets back.
    #[cfg(unix)]
    if let Err(error) = cantrip_account::run_with(base, "forget", folder, None, None, &post) {
        tracing::warn!(%error, "could not mark a deleted recording for the account");
    }
    #[cfg(not(unix))]
    let _ = (base, folder);
}

#[cfg(unix)]
pub(crate) fn run(op: &str, arg: &str) -> Result<Value, String> {
    let key = if op == "share" {
        let provider = match arg {
            "Gemini" => super::catalog::Provider::Gemini,
            "OpenRouter" => super::catalog::Provider::OpenRouter,
            _ => return Err("Choose Gemini or OpenRouter.".into()),
        };
        super::secrets::setup::stored(provider).map_err(|_| "Could not read the saved key.")?
    } else {
        None
    };
    execute(op, arg, key.as_ref().map(|k| k.as_str()))
}
#[cfg(unix)]
fn execute(op: &str, arg: &str, key: Option<&str>) -> Result<Value, String> {
    let base = crate::app_paths::support_dir().map_err(|_| "Cannot open the Cantrip folder.")?;
    settings::host();
    let mut result = match cantrip_account::run(&base, op, arg, key, &post) {
        Ok(result) => result,
        Err(e) => {
            if !base.join("Account/vault").exists() {
                phone::publish(&[])
            }
            return Err(e.into());
        }
    };
    if let Some(obj) = result.as_object_mut() {
        obj.remove("credentials");
        let words = obj.remove("settings").unwrap_or_default();
        let words = words.as_object().into_iter().flatten();
        obj.insert(
            "words".into(),
            json!(
                words
                    .filter(|(k, v)| k.starts_with("vocab/") && !v.is_null())
                    .count()
            ),
        );
    }
    let notes = result["notes"].take();
    let projected = project(&notes);
    phone::publish(&serde_json::to_vec(&projected).unwrap_or_default());
    result["received"] = json!(projected.len());
    if op == "local" {
        result["library"] = Value::Array(projected)
    }
    Ok(result)
}
/// Which kind of device recorded a note. The service doesn't know it, but the
/// phone numbers its texts (`raw-00000001.txt`) and a computer never does.
#[cfg(unix)]
fn source(texts: &serde_json::Map<String, Value>) -> &'static str {
    let numbered = |name: &String| {
        ["raw-", "clean-", "elevate-"]
            .iter()
            .any(|mode| name.starts_with(mode))
    };
    if texts.keys().any(numbered) {
        "iPhone"
    } else {
        "Computer"
    }
}
#[cfg(unix)]
fn project(notes: &Value) -> Vec<Value> {
    let mut output = Vec::new();
    for note in notes.as_array().into_iter().flatten() {
        let Some(texts) = note["texts"].as_object() else {
            continue;
        };
        let mut versions = vec![];
        for (name, label) in [
            ("raw", "Raw"),
            ("processed", "Edited"),
            ("final", "Final"),
            ("clean", "Clean"),
            ("elevate", "Elevate"),
        ] {
            for (file, value) in texts.iter().rev() {
                if file == &format!("{name}.txt") || file.starts_with(&format!("{name}-")) {
                    versions.push(json!({"label": label, "text": value}));
                }
            }
        }
        let title = texts
            .get("title.txt")
            .or_else(|| texts.get("final.txt"))
            .and_then(Value::as_str)
            .or_else(|| versions.first()?["text"].as_str())
            .unwrap_or("Voice note")
            .split_whitespace()
            .take(10)
            .collect::<Vec<_>>()
            .join(" ");
        let source = source(texts);
        let timestamp = ((note["date"].as_f64().unwrap_or_default() + 978307200.) * 1000.) as u64;
        output.push(
            json!({"id":note["id"], "title":title, "summary":texts.get("summary.txt"), "source":source, "versions":versions, "timestamp":timestamp}),
        );
    }
    output
}

#[cfg(target_os = "linux")]
pub(crate) fn start(_: bool) {
    let _ = std::thread::Builder::new()
        .name("account-sync".into())
        .spawn(|| {
            let _ = run("local", "");
            loop {
                let _ = run("sync", "");
                std::thread::sleep(std::time::Duration::from_secs(15));
            }
        });
}
#[cfg(target_os = "linux")]
pub(crate) fn open_note(id: &str) {
    let id = id.to_owned();
    let _ = std::thread::Builder::new()
        .name("account-audio".into())
        .spawn(move || {
            if let Ok(result) = run("audio", &id)
                && let Some(path) = result["path"].as_str()
            {
                let _ = crate::desktop::background_process::command("xdg-open")
                    .arg(path)
                    .status();
            }
        });
}
#[cfg(windows)]
pub(crate) fn open_note(_: &str) {}

#[cfg(all(test, unix))]
mod tests {
    use super::{answered, project};
    use serde_json::json;

    #[test]
    fn a_note_says_whether_the_phone_recorded_it() {
        let note = |texts| json!({"id": "a", "date": 0., "texts": texts});
        let notes = json!([
            note(json!({"raw-00000001.txt": "Hello"})),
            note(
                json!({"title.txt": "Hello", "raw-00000001.txt": "Hello", "clean-00000001-00000001.txt": "Hello."})
            ),
            note(json!({"raw.txt": "Hello"})),
            note(json!({"title.txt": "A meeting", "final.txt": "Hello"})),
        ]);
        let sources: Vec<_> = project(&notes)
            .iter()
            .map(|n| n["source"].clone())
            .collect();
        assert_eq!(sources, ["iPhone", "iPhone", "Computer", "Computer"]);
    }

    #[test]
    fn only_the_service_can_refuse_this_device() {
        assert_eq!(answered(403, b"{}".to_vec()), (403, b"{}".to_vec()));
        for page in [&b"<html><title>Blocked</title></html>"[..], b""] {
            assert_eq!(answered(403, page.to_vec()), (0, vec![]));
        }
        assert_eq!(answered(507, vec![]), (507, vec![]));
    }
}
