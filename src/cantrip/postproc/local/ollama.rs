//! Cantrip owns only its own loopback child. Never inherit a remote
//! OLLAMA_HOST, point an editor at an existing listener, or pass speech in argv.
use crate::desktop::background_process::ProcessTree;
use serde_json::{Value, json};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

const DEFAULT: &str = "qwen3:1.7b";
const MAX_BYTES: u64 = 8_500_000_000;

fn executable() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let paths =
        [PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs/Ollama/ollama.exe")];
    #[cfg(not(target_os = "windows"))]
    let paths = [
        "/opt/homebrew/bin/ollama",
        "/Applications/Ollama.app/Contents/Resources/ollama",
        "/usr/local/bin/ollama",
        "/usr/bin/ollama",
    ]
    .map(PathBuf::from);
    paths.into_iter().find(|p| p.is_file())
}

fn accepts(name: &str, bytes: u64) -> bool {
    let Some((family, tag)) = name.split_once(':') else {
        return false;
    };
    matches!(
        family,
        "qwen3"
            | "qwen3.5"
            | "qwen2.5"
            | "llama3.2"
            | "gemma3"
            | "gemma4"
            | "llama3.1"
            | "mistral"
            | "phi4-mini"
    ) && tag
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
        && !tag.is_empty()
        && !tag.to_ascii_lowercase().contains("cloud")
        && (400_000_000..=MAX_BYTES).contains(&bytes)
}

fn choose(tags: &Value) -> Option<String> {
    tags["models"]
        .as_array()?
        .iter()
        .filter_map(|entry| {
            let name = entry["name"].as_str()?;
            let bytes = entry["size"].as_u64()?;
            (accepts(name, bytes)
                && entry["remote_host"].is_null()
                && entry["remote_model"].is_null())
            .then_some((bytes, name))
        })
        .min()
        .map(|(_, name)| name.to_owned())
}

// The desktop can terminate via _exit while a generation is in flight.
// Retain weak references only, never stop the user's own Ollama service.
static CHILDREN: Mutex<Vec<Weak<ProcessTree>>> = Mutex::new(Vec::new());

pub(crate) fn stop_children() {
    for child in CHILDREN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter_map(Weak::upgrade)
    {
        child.kill();
    }
}

pub(super) struct Server {
    child: Child,
    tree: Arc<ProcessTree>,
    base: String,
    pub(super) model: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.tree.kill();
        let _ = self.child.wait();
    }
}

impl Server {
    pub(super) fn start(provision: bool) -> Option<Self> {
        if cfg!(test) {
            return None;
        }
        let path = executable()?;
        let address = TcpListener::bind(("127.0.0.1", 0))
            .ok()?
            .local_addr()
            .ok()?;
        let mut command = crate::desktop::background_process::command(path);
        command.env_clear();
        for var in [
            "HOME",
            "USER",
            "USERPROFILE",
            "LOCALAPPDATA",
            "SYSTEMROOT",
            "TMPDIR",
            "TEMP",
            "TMP",
            "PATH",
            "OLLAMA_MODELS",
            "LD_LIBRARY_PATH",
        ] {
            if let Some(value) = std::env::var_os(var) {
                command.env(var, value);
            }
        }
        command
            .arg("serve")
            .env("OLLAMA_HOST", address.to_string())
            .env("OLLAMA_NO_CLOUD", "1")
            .env("OLLAMA_MAX_LOADED_MODELS", "1")
            .env("OLLAMA_NUM_PARALLEL", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let (child, tree) = ProcessTree::spawn(&mut command).ok()?;
        let tree = Arc::new(tree);
        {
            let mut children = CHILDREN.lock().unwrap_or_else(|e| e.into_inner());
            children.retain(|entry| entry.strong_count() > 0);
            children.push(Arc::downgrade(&tree));
        }
        let mut server = Self {
            child,
            tree,
            base: format!("http://{address}/api/"),
            model: String::new(),
        };
        let start = Instant::now();
        let tags = loop {
            if server.stopped() || start.elapsed() > Duration::from_secs(10) {
                return None;
            }
            if let Some(tags) = server.tags() {
                break tags;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        server.model = match choose(&tags) {
            Some(model) => model,
            None if provision && !crate::cantrip::offline::forced() => {
                let body = server.post(
                    "pull",
                    json!({"model":DEFAULT,"stream":false}),
                    Duration::from_secs(1800),
                )?;
                if body["status"] != "success" {
                    return None;
                }
                choose(&server.tags()?)?
            }
            None => return None,
        };
        let info = server.post(
            "show",
            json!({"model":server.model}),
            Duration::from_secs(10),
        )?;
        if !info["remote_model"].is_null()
            || !info["remote_host"].is_null()
            || !info["capabilities"]
                .as_array()?
                .iter()
                .any(|x| x == "completion")
        {
            return None;
        }
        Some(server)
    }

    pub(super) fn stopped(&mut self) -> bool {
        crate::desktop::process_exit::quitting() || !matches!(self.child.try_wait(), Ok(None))
    }

    fn tags(&self) -> Option<Value> {
        let mut res = agent(Duration::from_secs(2))
            .get(format!("{}tags", self.base))
            .call()
            .ok()?;
        serde_json::from_str(&res.body_mut().read_to_string().ok()?).ok()
    }
    fn post(&mut self, endpoint: &str, body: Value, timeout: Duration) -> Option<Value> {
        if self.stopped() {
            return None;
        }
        let mut res = agent(timeout)
            .post(format!("{}{endpoint}", self.base))
            .header("Content-Type", "application/json")
            .send(&serde_json::to_vec(&body).ok()?)
            .ok()?;
        serde_json::from_str(&res.body_mut().read_to_string().ok()?).ok()
    }

    pub(super) fn generate(
        &mut self,
        instructions: &str,
        input: &str,
        timeout: Duration,
    ) -> Option<String> {
        let body = self.post(
            "generate",
            json!({
                "model":self.model,"system":instructions,"prompt":input,"stream":false,
                "think":false,"keep_alive":"1m",
                "options":{"temperature":0.0,"num_ctx":12288,
                    "num_predict":super::super::long_form::output_tokens(input)}
            }),
            timeout,
        )?;
        response(&body)
    }
}

fn agent(deadline: Duration) -> ureq::Agent {
    crate::net::loopback_agent(|b| b.max_redirects(0).timeout_global(Some(deadline)))
}

fn response(body: &Value) -> Option<String> {
    if body["done"] != true || body["done_reason"] != "stop" || !body["error"].is_null() {
        return None;
    }
    body["response"].as_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_remote_models_or_large_unrelated_weights() {
        let tags = json!({"models":[
            {"name":"qwen3:cloud","size":1_200_000_000u64},
            {"name":"qwen3:8b","size":5_500_000_000u64,"remote_model":"qwen3"},
            {"name":"mistral:latest","size":9_000_000_000u64},
            {"name":"other.example/qwen3:1b","size":1_000_000_000u64},
            {"name":"qwen3:1b","size":350},
        ]});
        assert!(choose(&tags).is_none());
        assert_eq!(choose(&json!({"models":[{"name":"gemma3:4b","size":2_800_000_000u64},{"name":DEFAULT,"size":1_200_000_000u64}]})).as_deref(),Some(DEFAULT));
    }
    #[test]
    fn requires_a_complete_generation() {
        for stop in ["length", "error", ""] {
            assert!(
                response(&json!({"done":true,"done_reason":stop,"response":"partial"})).is_none()
            );
        }
        for malformed in [
            json!({"done":false,"done_reason":"stop","response":"partial"}),
            json!({"done":true,"done_reason":"stop","response":"partial","error":"failed"}),
            json!({"done":true,"done_reason":"stop"}),
            json!({"done":true,"done_reason":"stop","response":42}),
        ] {
            assert!(response(&malformed).is_none());
        }
        assert_eq!(
            response(&json!({"done":true,"done_reason":"stop","response":"done"})).as_deref(),
            Some("done")
        );
    }
}
