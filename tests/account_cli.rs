//! Exercise the actual Linux executable and HTTP Worker contract. No live account.
#![cfg(target_os = "linux")]
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
};

struct Service(Child);
impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn account_cli_three_linux_profiles_share_keys_edits_and_originals() {
    let root = tempfile::tempdir().unwrap();
    let mut service = Service(
        Command::new("node")
            .args(["sync/local.mjs", "0"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let port = BufReader::new(service.0.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap();
    let profile = |name: &str| root.path().join(name);
    let call = |name: &str, args: &[&str], input: &str, success: bool| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_cantrip"))
            .arg("account")
            .args(args)
            .arg("--json")
            .env("CANTRIP_APPLICATION_SUPPORT_DIR", profile(name))
            .env("CANTRIP_TEST_PORT", &port)
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env_remove("CANTRIP_OFFLINE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(
            result.status.success(),
            success,
            "{}: {}",
            args[0],
            String::from_utf8_lossy(&result.stderr)
        );
        if !success {
            return Value::Null;
        }
        assert!(!String::from_utf8_lossy(&result.stdout).contains("synthetic-secret"));
        serde_json::from_slice::<Value>(&result.stdout).unwrap()
    };
    let run = |p: &str, args: &[&str]| call(p, args, "", true);
    let enroll = |a: &str, b: &str| {
        let code = run(a, &["pair"]);
        let claim = call(b, &["pair", "--join"], code["code"].as_str().unwrap(), true);
        call(
            "extra",
            &["pair", "--join"],
            code["code"].as_str().unwrap(),
            false,
        );
        assert_eq!(claim["joining"], true);
        assert_eq!(claim["fingerprint"], run(a, &["status"])["fingerprint"]);
        call(a, &["approve", "mismatch"], "", false);
        run(a, &["approve", claim["fingerprint"].as_str().unwrap()]);
        assert_eq!(run(b, &["status"])["enrolled"], true)
    };
    let creator = run("a", &["create"]);
    enroll("a", "b");
    enroll("b", "c");
    for p in ["a", "b", "c"] {
        assert_eq!(run(p, &["devices"])["devices"].as_array().unwrap().len(), 3);
    }
    let share = |p: &str, k: &str| {
        call(
            p,
            &["keys", "share", k, "--stdin"],
            "synthetic-secret",
            true,
        )
    };
    share("a", "Gemini");
    share("b", "OpenRouter");
    assert_eq!(run("c", &["keys"])["keys"].as_array().unwrap().len(), 2);
    run("c", &["keys", "revoke", "Gemini"]);
    assert_eq!(
        run("a", &["keys"])["keys"],
        serde_json::json!(["OpenRouter"])
    );
    let take = profile("b").join("archive/1700000000000-1-2");
    fs::create_dir_all(&take).unwrap();
    let mut wav = vec![0u8; 540000];
    wav[..4].copy_from_slice(b"RIFF");
    wav[8..12].copy_from_slice(b"WAVE");
    fs::write(take.join("audio.wav"), &wav).unwrap();
    fs::write(take.join("raw.txt"), "synthetic transcript").unwrap();
    fs::write(take.join("final.txt"), "synthetic edit").unwrap();
    run("b", &["send", "all"]);
    run("b", &["sync"]);
    assert_eq!(run("c", &["sync"])["received"], 0);
    fs::write(take.join("captured"), []).unwrap();
    run("b", &["sync"]);
    run("c", &["sync"]);
    let library = run("c", &["library", "edit"]);
    let id = library["library"][0]["id"].as_str().unwrap();
    assert_eq!(run("c", &["library", "transcript"])["library"][0]["id"], id);
    assert!(!profile("c").join("archive").exists());
    let audio = run("c", &["audio", id]);
    assert!(fs::read(Path::new(audio["path"].as_str().unwrap())).unwrap() == wav);
    run("c", &["revoke", creator["device"].as_str().unwrap()]);
    call("a", &["status"], "", false);
    share("b", "Gemini");
    fs::write(take.join("final.txt"), "changed copy").unwrap();
    run("b", &["sync"]);
    run("c", &["sync"]);
    assert_eq!(run("c", &["library", "changed"])["library"][0]["id"], id);
    assert_eq!(run("c", &["keys"])["keys"].as_array().unwrap().len(), 2);
    use std::os::unix::fs::PermissionsExt;
    for f in ["vault", "vault.key"] {
        let path = profile("c").join("Account").join(f);
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert!(!String::from_utf8_lossy(&fs::read(path).unwrap()).contains("synthetic-secret"));
    }
    service.0.kill().unwrap();
    assert_eq!(run("b", &["leave"])["enrolled"], false);
    assert!(take.join("audio.wav").exists());
}
