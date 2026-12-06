//! Verified, atomic installation shared by the tray and command-line recognizer.
use anyhow::{ensure, Context, Result};
use cantrip_core::ports::{LocalAvailability, LocalRecognizer};
use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use transcribe_rs::onnx::parakeet::{ParakeetModel, ParakeetParams};
use transcribe_rs::onnx::Quantization;

use cantrip_core::settings::LOCAL_MODEL as ID;
const FILES: [&str; 4] = [
    "encoder-model.int8.onnx",
    "decoder_joint-model.int8.onnx",
    "nemo128.onnx",
    "vocab.txt",
];
include!("model_asset.rs");
include!(concat!(env!("OUT_DIR"), "/bundled_model.rs"));
const LOCAL_CHUNK_SECS: f32 = 30.0;
static PROGRESS: Mutex<String> = Mutex::new(String::new());

fn directory() -> PathBuf {
    std::env::var_os("CANTRIP_MODELS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(crate::platform::models_root)
        .join(ID)
}
fn installed(dir: &Path) -> bool {
    FILES.iter().all(|f| {
        dir.join(f)
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() > 0)
    })
}
pub fn progress() -> Option<String> {
    let message = PROGRESS.lock().unwrap();
    (!message.is_empty()).then(|| message.clone())
}
pub fn status() -> String {
    if let Some(message) = progress() {
        return message;
    }
    if installed(&directory()) {
        "Local · Parakeet TDT 0.6B v3 (Ready)".into()
    } else {
        "Local · Parakeet TDT 0.6B v3 · download required".into()
    }
}
pub fn launch() {
    std::thread::spawn(|| {
        if let Err(e) = pull().and_then(|_| engine().map(drop).map_err(anyhow::Error::msg)) {
            *PROGRESS.lock().unwrap() = format!("Parakeet setup failed · {e}");
        }
    });
}
pub fn pull() -> Result<()> {
    let dir = directory();
    let root = dir.parent().unwrap();
    fs::create_dir_all(root)?;
    let lock = File::options()
        .create(true)
        .append(true)
        .open(root.join(".parakeet-install.lock"))?;
    lock.lock()?;
    if installed(&dir) && engine().is_ok() {
        return Ok(());
    }
    *PROGRESS.lock().unwrap() = "Downloading Parakeet TDT 0.6B v3".into();
    let work = tempfile::tempdir_in(root)?;
    let mut archive = tempfile::tempfile_in(root)?;
    let (mut input, size, operation): (Box<dyn Read>, Option<u64>, &str) = if BUNDLED.is_empty() {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .tls_config(crate::net::tls_config())
            .build()
            .into();
        let response = agent.get(URL).call().context("model download failed")?;
        let size = response
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
        (
            Box::new(response.into_body().into_reader()),
            size,
            "Downloading",
        )
    } else {
        (Box::new(BUNDLED), Some(BUNDLED.len() as u64), "Installing")
    };
    let mut buf = vec![0; 128 * 1024];
    let mut sha = Sha256::new();
    let mut count = 0u64;
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        archive.write_all(&buf[..n])?;
        sha.update(&buf[..n]);
        count += n as u64;
        if let Some(size) = size.filter(|s| *s > 0) {
            *PROGRESS.lock().unwrap() =
                format!("{operation} Parakeet TDT 0.6B v3 · {}%", count * 100 / size);
        }
    }
    ensure!(
        format!("{:x}", sha.finalize()) == HASH,
        "model checksum mismatch"
    );
    archive.rewind()?;
    let new_dir = work.path().join("model");
    fs::create_dir(&new_dir)?;
    for entry in tar::Archive::new(GzDecoder::new(archive)).entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path()?;
        let Some(name) = path
            .file_name()
            .and_then(|x| x.to_str())
            .filter(|x| FILES.contains(x))
        else {
            continue;
        };
        let mut output = File::create_new(new_dir.join(name))?;
        std::io::copy(&mut entry, &mut output)?;
        output.sync_all()?;
    }
    ensure!(installed(&new_dir), "incomplete model archive");
    let mut notice = File::create_new(new_dir.join("NOTICE.txt"))?;
    notice.write_all(include_bytes!("parakeet-notice.txt"))?;
    notice.sync_all()?;
    File::open(&new_dir)?.sync_all()?;
    if dir.exists() {
        fs::rename(
            &dir,
            root.join(format!(
                "{ID}.incomplete-{}",
                cantrip_core::staging::unique_suffix()
            )),
        )?;
    }
    fs::rename(new_dir, &dir)?;
    File::open(root)?.sync_all()?;
    PROGRESS.lock().unwrap().clear();
    Ok(())
}

pub struct Parakeet;

fn engine() -> Result<std::sync::MutexGuard<'static, Option<ParakeetModel>>, String> {
    static ENGINE: OnceLock<Mutex<Option<ParakeetModel>>> = OnceLock::new();
    let mut guard = ENGINE
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| "Local engine unavailable")?;
    if guard.is_none() {
        *guard = Some(
            ParakeetModel::load(&directory(), &Quantization::Int8)
                .map_err(|_| "Cannot load Parakeet model")?,
        );
    }
    Ok(guard)
}
impl LocalRecognizer for Parakeet {
    fn availability(&self) -> LocalAvailability {
        if installed(&directory()) && engine().is_ok() {
            LocalAvailability::Ready
        } else {
            LocalAvailability::NoOnDeviceEnglish
        }
    }
    fn recognize_on_device(&self, wav: &Path) -> Result<String, String> {
        let mut guard = engine()?;
        let samples = transcribe_rs::audio::read_wav_samples(wav).map_err(|_| "Cannot read WAV")?;
        let mut parts = Vec::new();
        for chunk in samples.chunks((LOCAL_CHUNK_SECS * 16000.0) as usize) {
            let result = guard
                .as_mut()
                .unwrap()
                .transcribe_with(chunk, &ParakeetParams::default())
                .map_err(|_| "Local inference failed")?;
            parts.push(result.text.trim().to_owned());
        }
        Ok(parts.join(" "))
    }
}
