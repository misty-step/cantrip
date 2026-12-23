//! Lets the owner's agents on other computers use Cantrip's MCP tools, each
//! with its own key. The service listens on this computer only and only while
//! a key exists; the owner chooses how to reach it, such as Tailscale Serve.
//! A key opens the tools and recordings here and nothing in the account.
use std::sync::atomic::AtomicUsize;

use clap::Subcommand;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::*;
use crate::meeting::mcp::MeetingServer;

const PORT: u16 = 47_632;
const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
const MAX_CONNECTIONS: usize = 8;
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Subcommand, Debug)]
pub enum AgentsCommand {
    /// Show which agents have a key. Never shows a key.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Make a key for one agent and print it once.
    Add {
        /// A name to recognise it by.
        name: String,
        /// Also let it change vocabulary and settings.
        #[arg(long)]
        allow_changes: bool,
    },
    /// Stop an agent's key from working, at once.
    Remove { name: String },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Agent {
    name: String,
    key_sha256: String,
    allow_changes: bool,
}

fn file() -> Result<PathBuf> {
    Ok(crate::app_paths::support_dir()?.join("agents.json"))
}

fn load(path: &Path) -> Result<Vec<Agent>> {
    match fs::read(path) {
        Ok(text) => serde_json::from_slice(&text).wrap_err("could not read agents.json"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(error) => Err(error.into()),
    }
}

fn save(path: &Path, agents: &[Agent]) -> Result<()> {
    Ok(crate::durable::write_private(
        path,
        &serde_json::to_vec_pretty(agents)?,
    )?)
}

fn digest(key: &str) -> String {
    let bytes = Sha256::digest(key.as_bytes());
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn add(path: &Path, name: &str, allow_changes: bool) -> Result<String> {
    let name = name.trim();
    let mut agents = load(path)?;
    if name.is_empty() || agents.iter().any(|agent| agent.name == name) {
        bail!("Choose a name no other agent has.");
    }
    let key = generate_token()?.replacen("hex_", "cantrip_agent_", 1);
    agents.push(Agent {
        name: name.to_owned(),
        key_sha256: digest(&key),
        allow_changes,
    });
    save(path, &agents)?;
    Ok(key)
}

fn remove(path: &Path, name: &str) -> Result<()> {
    let mut agents = load(path)?;
    let before = agents.len();
    agents.retain(|agent| agent.name != name.trim());
    if agents.len() == before {
        bail!("No agent has this name. See `cantrip agents list`.");
    }
    save(path, &agents)
}

pub fn run_command(command: AgentsCommand) -> Result<()> {
    let path = file()?;
    match command {
        AgentsCommand::List { json } => {
            let rows: Vec<_> = load(&path)?
                .into_iter()
                .map(|a| serde_json::json!({"name":a.name, "allow_changes":a.allow_changes}))
                .collect();
            if json {
                println!("{}", serde_json::json!({"port":PORT, "agents":rows}));
            } else if rows.is_empty() {
                println!("No agent has a key.");
            }
            for row in rows.iter().filter(|_| !json) {
                let changes = row["allow_changes"] == true;
                let access = if changes {
                    "can make changes"
                } else {
                    "read-only"
                };
                println!("{} · {access}", row["name"].as_str().unwrap_or_default());
            }
        }
        AgentsCommand::Add {
            name,
            allow_changes,
        } => {
            // The key alone on stdout, so it can be piped to where it is kept.
            println!("{}", add(&path, &name, allow_changes)?);
            eprintln!(
                "This key is shown once. While Cantrip is open here, the agent connects to http://127.0.0.1:{PORT}/mcp with it as a bearer token."
            );
        }
        AgentsCommand::Remove { name } => {
            remove(&path, &name)?;
            println!("Removed. Its key no longer works.");
        }
    }
    Ok(())
}

/// Listens once the first key exists.
pub(crate) fn start() {
    let started = thread::Builder::new().name("agents".into()).spawn(|| {
        let Ok(path) = file() else { return };
        while load(&path).map_or(true, |agents| agents.is_empty()) {
            thread::sleep(Duration::from_secs(5));
        }
        match TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(listener) => serve(&listener, &path),
            Err(error) => tracing::warn!(%error, "agents on other computers can't connect"),
        }
    });
    if let Err(error) = started {
        tracing::warn!(%error, "could not start the agent service");
    }
}

fn serve(listener: &TcpListener, keys: &Path) {
    let open = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else {
            thread::sleep(ACCEPT_RETRY);
            continue;
        };
        if open.fetch_add(1, Ordering::AcqRel) >= MAX_CONNECTIONS {
            open.fetch_sub(1, Ordering::AcqRel);
            continue;
        }
        let (held, keys) = (open.clone(), keys.to_owned());
        let spawned = thread::Builder::new().name("agent".into()).spawn(move || {
            if let Err(error) = connection(&mut stream, &keys) {
                tracing::debug!(%error, "an agent disconnected");
            }
            held.fetch_sub(1, Ordering::AcqRel);
        });
        if spawned.is_err() {
            open.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

fn connection(stream: &mut TcpStream, keys: &Path) -> std::io::Result<()> {
    prepare_connection(stream)?;
    stream.set_write_timeout(Some(TRANSFER_TIMEOUT))?;
    let running = AtomicBool::new(false);
    let request = match read_request(stream, &running) {
        Ok(request) => request,
        Err(RequestReadError::TooLarge) => return write_response(stream, HttpResponse::empty(431)),
        Err(RequestReadError::Io(error)) => return Err(error),
        Err(_) => return write_response(stream, HttpResponse::empty(400)),
    };
    // The keys are read each time, so removing one stops it at once.
    let given = request.authorization.as_deref().unwrap_or_default();
    let given = digest(given.strip_prefix("Bearer ").unwrap_or_default());
    let agents = load(keys).unwrap_or_default();
    let known = agents
        .into_iter()
        .find(|agent| constant_time_eq(&agent.key_sha256, &given));
    let Some(agent) = known else {
        return write_response(stream, HttpResponse::code(401, "unauthorized"));
    };
    match (request.method.as_str(), request.path.as_str()) {
        ("POST", "/mcp") => {
            let Some(length) = request.content_length else {
                return write_response(stream, HttpResponse::code(411, "length-required"));
            };
            let mut body = request.body_prefix;
            let limit = MAX_MESSAGE_BYTES;
            if let Err(error) =
                read_body_bounded(stream, length, &mut body, &running, limit, UPLOAD_DEADLINE)
            {
                return write_response(stream, body_read_response(error));
            }
            let server = crate::meeting::root()
                .map(|root| MeetingServer::with_everything(root, !agent.allow_changes).remote());
            let response = match server {
                Ok(server) => answer(server, &body),
                Err(_) => HttpResponse::code(500, "internal"),
            };
            write_response(stream, response)
        }
        ("GET", path) if path.starts_with("/recordings/") => {
            let place = path.trim_start_matches("/recordings/");
            let found = crate::meeting::mcp::recording(place);
            match found.and_then(|path| Ok(fs::File::open(path)?)) {
                Ok(mut file) => {
                    let length = file.metadata()?.len();
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {length}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
                    )?;
                    std::io::copy(&mut file, stream).map(drop)
                }
                Err(_) => write_response(stream, HttpResponse::code(404, "not-found")),
            }
        }
        // MCP clients try GET for a stream this service doesn't offer.
        (_, "/mcp") => write_response(stream, HttpResponse::empty(405)),
        _ => write_response(stream, HttpResponse::code(404, "not-found")),
    }
}

/// One JSON-RPC message in, one out. Nothing is remembered between requests.
fn answer(server: MeetingServer, body: &[u8]) -> HttpResponse {
    let Ok(message) = serde_json::from_slice::<serde_json::Value>(body) else {
        return HttpResponse::code(400, "invalid-json");
    };
    if message["method"].is_null() || message.get("id").is_none() {
        return HttpResponse::empty(202);
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let Ok(runtime) = runtime else {
        return HttpResponse::code(500, "internal");
    };
    let reply = runtime.block_on(async {
        let (mut here, there) = tokio::io::duplex(MAX_MESSAGE_BYTES);
        let service = rmcp::service::serve_directly(server, there, None);
        here.write_all(format!("{message}\n").as_bytes()).await?;
        let mut reply = String::new();
        let mut lines = BufReader::new(&mut here);
        // Longer than a recording takes to come from another device.
        let read = lines.read_line(&mut reply);
        tokio::time::timeout(Duration::from_secs(300), read).await??;
        let _ = service.cancel().await;
        Ok::<_, std::io::Error>(reply)
    });
    match reply {
        Ok(reply) if !reply.is_empty() => HttpResponse {
            status: 200,
            reason: reason(200),
            content_type: Some("application/json"),
            body: reply.into_bytes(),
        },
        _ => HttpResponse::code(500, "internal"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn send(port: u16, key: &str, method: &str, path: &str, body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let length = body.len();
        write!(stream, "{method} {path} HTTP/1.1\r\nHost: desk.example.ts.net\r\nAuthorization: Bearer {key}\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n\r\n{body}").unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        let (head, body) = reply.split_once("\r\n\r\n").unwrap();
        (head[9..12].parse().unwrap(), body.to_owned())
    }

    #[test]
    fn each_agent_gets_only_what_its_key_allows_until_it_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agents.json");
        let reader = add(&path, "reader", false).unwrap();
        let editor = add(&path, "editor", true).unwrap();
        assert!(add(&path, "reader", true).is_err());
        assert!(!fs::read_to_string(&path).unwrap().contains(&reader));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let keys = path.clone();
        thread::spawn(move || serve(&listener, &keys));

        let hello = json!({"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{
            "protocolVersion":"2025-06-18", "capabilities":{},
            "clientInfo":{"name":"test", "version":"1"}}});
        let (status, reply) = send(port, &reader, "POST", "/mcp", &hello.to_string());
        let reply: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!((status, &reply["id"]), (200, &json!(1)));
        assert!(reply["result"]["capabilities"]["tools"].is_object());
        let ready = json!({"jsonrpc":"2.0", "method":"notifications/initialized"}).to_string();
        assert_eq!(send(port, &reader, "POST", "/mcp", &ready).0, 202);

        let list = json!({"jsonrpc":"2.0", "id":2, "method":"tools/list"}).to_string();
        let tools = |key: &str| {
            let reply: Value =
                serde_json::from_str(&send(port, key, "POST", "/mcp", &list).1).unwrap();
            reply["result"]["tools"].as_array().unwrap().len()
        };
        assert_eq!((tools(&reader), tools(&editor)), (10, 13));
        let change = json!({"jsonrpc":"2.0", "id":3, "method":"tools/call", "params":{
            "name":"add_vocabulary", "arguments":{"term":"Teapot"}}});
        let refused = send(port, &reader, "POST", "/mcp", &change.to_string()).1;
        assert!(serde_json::from_str::<Value>(&refused).unwrap()["error"].is_object());

        assert_eq!(send(port, &reader, "GET", "/mcp", "").0, 405);
        assert_eq!(
            send(port, &reader, "GET", "/recordings/../agents.json", "").0,
            404
        );
        assert_eq!(send(port, &reader, "POST", "/control", "{}").0, 404);
        for wrong in ["", "cantrip_agent_00", &digest(&reader)] {
            assert_eq!(send(port, wrong, "POST", "/mcp", &list).0, 401);
            assert_eq!(send(port, wrong, "GET", "/recordings/a/0", "").0, 401);
        }
        remove(&path, "reader").unwrap();
        assert_eq!(send(port, &reader, "POST", "/mcp", &list).0, 401);
        assert_eq!(tools(&editor), 13);
    }
}
