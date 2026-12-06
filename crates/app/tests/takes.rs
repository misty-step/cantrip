//! Drive the public CLI with a private data root and real loopback HTTP.
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::Command;

#[test]
fn list_repair_and_retranscribe_a_legacy_interrupted_take() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let app = if cfg!(target_os = "macos") {
        dir.path().join("Library/Application Support/Cantrip")
    } else {
        data.join("cantrip")
    };
    let id = "d-test-legacy";
    let legacy = app.join("v2/dictations").join(id);
    fs::create_dir_all(&legacy).unwrap();
    fs::write(
        legacy.join("item.json"),
        serde_json::json!({"id":id,"started_unix":100,"state":"Processing"}).to_string(),
    )
    .unwrap();
    let mut wav = cantrip_core::wav::encode_pcm16(&vec![5000; 16000], 16000);
    wav[4..8].fill(0);
    wav[40..44].fill(0);
    fs::write(legacy.join("audio.wav"), wav).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_cantrip"))
            .env("HOME", dir.path())
            .env("XDG_DATA_HOME", &data)
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                "unix:path=/nonexistent-cantrip-test-bus",
            )
            .env("CANTRIP_OPENROUTER_BASE", &url)
            .env("OPENROUTER_API_KEY", "test")
            // Isolate every provider lookup from the host's secret store.
            .env("DEEPGRAM_API_KEY", "test")
            .env("ELEVENLABS_API_KEY", "test")
            .env("XDG_CONFIG_HOME", dir.path().join("config"))
            .arg("takes")
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    assert!(run(&["list"]).contains("d-test-legacy\t100\t1s\tinterrupted"));
    let path = app.join("takes/d-test-legacy.wav");
    let original = fs::read(&path).unwrap();
    assert_eq!(original[40..44], 32000u32.to_le_bytes());
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&socket);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("POST /audio/transcriptions "));
        let mut size = None;
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                size = value.trim().parse::<usize>().ok()
            }
        }
        let mut bytes = vec![0; size.unwrap()];
        reader.read_exact(&mut bytes).unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["provider"]["data_collection"], "deny");
        let body = r#"{"text":"words from the recovered take"}"#;
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        )
        .unwrap();
    });
    let report: serde_json::Value =
        serde_json::from_str(&run(&["retranscribe", id, "--provider", "openrouter"])).unwrap();
    assert_eq!(report["transcript"], "words from the recovered take");
    for kind in ["transcripts", "postproc"] {
        assert!(fs::metadata(report[kind].as_str().unwrap()).unwrap().len() > 0);
    }
    server.join().unwrap();
    assert_eq!(fs::read(&path).unwrap(), original);
    assert!(run(&["list"]).contains("delivered"));
    assert!(path.exists());
}
