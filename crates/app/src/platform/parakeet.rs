//! Optional offline sherpa-onnx runtime. Both model and executable must already exist.
use cantrip_core::staging::Staging;
use std::{
    env,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

pub fn model_dir() -> PathBuf {
    Staging::default_root()
        .with_file_name("models")
        .join("parakeet-tdt-0.6b-v3-int8")
}
pub fn command() -> Option<Command> {
    let root = model_dir();
    let mut args = Vec::new();
    for role in ["encoder", "decoder", "joiner"] {
        let path = [format!("{role}.int8.onnx"), format!("{role}.onnx")]
            .into_iter()
            .map(|name| root.join(name))
            .find(|p| p.metadata().is_ok_and(|m| m.is_file() && m.len() > 0))?;
        args.push(format!("--{role}={}", path.display()));
    }
    let tokens = root.join("tokens.txt");
    if !tokens.is_file() {
        return None;
    }
    let bin = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .chain(["/opt/homebrew/bin".into(), "/usr/local/bin".into()])
        .filter(|p| p.is_absolute())
        .map(|p| p.join("sherpa-onnx-offline"))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })?;
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .arg(format!("--tokens={}", tokens.display()))
        .args(["--model-type=nemo_transducer", "--num-threads=2"]);
    Some(cmd)
}
pub fn recognize(wav: &Path) -> Option<String> {
    let result = command()?.arg(wav).output().ok()?;
    if !result.status.success() {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(&result.stdout).ok()?;
    json["text"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
}

pub fn preflight() -> bool {
    if command().is_none() {
        return false;
    }
    let Ok(mut wav) = tempfile::Builder::new().suffix(".wav").tempfile() else {
        return false;
    };
    use std::io::Write;
    wav.write_all(include_bytes!("../../assets/engine-check.wav"))
        .is_ok()
        && recognize(wav.path()).is_some()
}
