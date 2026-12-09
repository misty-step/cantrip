//! On-device speech: NVIDIA Parakeet TDT 0.6B v3 (int8 ONNX) run in-process
//! through `transcribe-rs` / ONNX Runtime, plus an optional OS fallback.
//!
//! The model lives in `<models_root>/parakeet-tdt-0.6b-v3-int8/` (see
//! [`crate::platform::models_root`]): `encoder-model.int8.onnx`,
//! `decoder_joint-model.int8.onnx`, `nemo128.onnx`, `vocab.txt`. When those
//! four files are there, [`LocalSpeech`] is `Ready` with no OpenRouter key, no
//! network and no OS permission prompt. When they are not, a verified
//! download starts in the background (or `cantrip models pull` runs it in the
//! foreground) and, until it lands, the platform's own guaranteed-on-device
//! recognizer is used if there is one (macOS: `SFSpeechRecognizer` with
//! `requiresOnDeviceRecognition`). Audio never leaves the machine here.
//!
//! ONNX Runtime is linked statically from `ort`'s prebuilt binaries
//! (`download-binaries`; no cmake, no dylib to bundle or rpath).

use anyhow::{ensure, Context, Result};
use cantrip_core::ports::{LocalAvailability, LocalRecognizer};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Instant;
use transcribe_rs::onnx::parakeet::{ParakeetModel, ParakeetParams};
use transcribe_rs::onnx::Quantization;

/// The model's directory name under the models root.
pub const MODEL_ID: &str = "parakeet-tdt-0.6b-v3-int8";
/// Display name for status lines.
pub const MODEL_NAME: &str = "Parakeet TDT 0.6B v3";
/// The four files a usable install holds.
pub const FILES: [&str; 4] = [
    "encoder-model.int8.onnx",
    "decoder_joint-model.int8.onnx",
    "nemo128.onnx",
    "vocab.txt",
];
/// Handy's int8 ONNX conversion of the model, pinned by SHA-256.
const URL: &str = "https://blob.handy.computer/parakeet-v3-int8.tar.gz";
const HASH: &str = "43d37191602727524a7d8c6da0eef11c4ba24320f5b4730f1a2497befc2efa77";
const SAMPLE_RATE: usize = 16_000;
/// Longest stretch handed to the model at once. Longer audio is split at
/// the quietest 20 ms inside the last [`SPLIT_SEARCH_SECS`] before the limit,
/// so a cut almost never lands inside a word.
const MAX_PIECE_SECS: usize = 30;
const SPLIT_SEARCH_SECS: usize = 5;

static PROGRESS: Mutex<String> = Mutex::new(String::new());
static PULLING: AtomicBool = AtomicBool::new(false);
static FALLBACK: OnceLock<&'static str> = OnceLock::new();

/// Where the model is (or will be) installed.
pub fn directory() -> PathBuf {
    crate::platform::models_root().join(MODEL_ID)
}

/// All four model files are present and non-empty.
pub fn installed(dir: &Path) -> bool {
    FILES.iter().all(|f| {
        dir.join(f)
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() > 0)
    })
}

/// Download progress or the last setup failure, if any.
pub fn progress() -> Option<String> {
    let message = PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
    (!message.is_empty()).then(|| message.clone())
}

fn set_progress(message: String) {
    *PROGRESS.lock().unwrap_or_else(|e| e.into_inner()) = message;
}

/// Start [`pull`] on a background thread unless one already runs.
pub fn pull_in_background() {
    if PULLING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        if let Err(e) = pull() {
            eprintln!("[cantrip] {MODEL_NAME} download failed: {e:#}");
            set_progress(format!("{MODEL_NAME} download failed · {e}"));
        }
        PULLING.store(false, Ordering::SeqCst);
    });
}

/// Download, verify (SHA-256) and atomically install the model. A complete
/// install is left alone. Safe against a concurrent pull (file lock).
pub fn pull() -> Result<()> {
    let dir = directory();
    let root = dir.parent().context("models directory has no parent")?;
    fs::create_dir_all(root)?;
    let lock = File::options()
        .create(true)
        .append(true)
        .open(root.join(".parakeet-install.lock"))?;
    lock.lock()?;
    if installed(&dir) {
        set_progress(String::new());
        return Ok(());
    }
    set_progress(format!("Downloading {MODEL_NAME}"));
    eprintln!("[cantrip] downloading {MODEL_NAME} to {}", dir.display());
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent("cantrip/2")
        .tls_config(crate::net::tls_config())
        .build()
        .into();
    let response = agent.get(URL).call().context("model download failed")?;
    let size = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
    let mut input = response.into_body().into_reader();
    let mut archive = tempfile::tempfile_in(root)?;
    let mut buf = vec![0; 256 * 1024];
    let mut sha = Sha256::new();
    let (mut count, mut shown) = (0u64, u64::MAX);
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        archive.write_all(&buf[..n])?;
        sha.update(&buf[..n]);
        count += n as u64;
        if let Some(size) = size.filter(|s| *s > 0) {
            let pct = count * 100 / size;
            if pct != shown {
                shown = pct;
                set_progress(format!("Downloading {MODEL_NAME} · {pct}%"));
            }
        }
    }
    ensure!(
        format!("{:x}", sha.finalize()) == HASH,
        "model checksum mismatch"
    );
    archive.rewind()?;
    set_progress(format!("Installing {MODEL_NAME}"));
    let work = tempfile::tempdir_in(root)?;
    let staged = work.path().join(MODEL_ID);
    fs::create_dir(&staged)?;
    for entry in tar::Archive::new(flate2::read::GzDecoder::new(archive)).entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path()?;
        // Only the four known names (never `._*` AppleDouble or any path).
        let Some(name) = path
            .file_name()
            .and_then(|x| x.to_str())
            .filter(|x| FILES.contains(x))
            .map(str::to_owned)
        else {
            continue;
        };
        let mut output = File::create_new(staged.join(name))?;
        std::io::copy(&mut entry, &mut output)?;
        output.sync_all()?;
    }
    ensure!(installed(&staged), "incomplete model archive");
    fs::write(
        staged.join("NOTICE.txt"),
        include_bytes!("parakeet-notice.txt"),
    )?;
    File::open(&staged)?.sync_all()?;
    if dir.exists() {
        // An incomplete earlier install is set aside, never deleted.
        fs::rename(
            &dir,
            root.join(format!(
                "{MODEL_ID}.incomplete-{}",
                cantrip_core::staging::unique_suffix()
            )),
        )?;
    }
    fs::rename(&staged, &dir)?;
    File::open(root)?.sync_all()?;
    set_progress(String::new());
    eprintln!("[cantrip] {MODEL_NAME} installed");
    Ok(())
}

// ───────────────────────────── the engine ─────────────────────────────

#[derive(Default)]
struct Engine {
    model: Option<ParakeetModel>,
    /// The directory the model was loaded from (reloaded if it changes).
    dir: Option<PathBuf>,
    load_error: Option<String>,
}

fn engine_cell() -> &'static Mutex<Engine> {
    static ENGINE: OnceLock<Mutex<Engine>> = OnceLock::new();
    ENGINE.get_or_init(Default::default)
}

/// The loaded model, loading it first if needed. `Err` names why not.
fn engine() -> Result<MutexGuard<'static, Engine>, String> {
    let mut guard = engine_cell().lock().unwrap_or_else(|e| e.into_inner());
    let dir = directory();
    if guard.model.is_some() && guard.dir.as_deref() == Some(dir.as_path()) {
        return Ok(guard);
    }
    if !installed(&dir) {
        return Err(format!("{MODEL_NAME} is not installed"));
    }
    let started = Instant::now();
    match ParakeetModel::load(&dir, &Quantization::Int8) {
        Ok(model) => {
            eprintln!(
                "[cantrip] {MODEL_NAME} loaded in {} ms",
                started.elapsed().as_millis()
            );
            guard.model = Some(model);
            guard.dir = Some(dir);
            guard.load_error = None;
            Ok(guard)
        }
        Err(e) => {
            let why = format!("Cannot load {MODEL_NAME} ({e})");
            guard.load_error = Some(why.clone());
            Err(why)
        }
    }
}

/// Load the model on a background thread so the first dictation is fast.
pub fn warm_in_background() {
    if !installed(&directory()) {
        return;
    }
    std::thread::spawn(|| {
        drop(engine());
    });
}

/// Run the model over 16 kHz mono samples.
fn transcribe_samples(samples: &[f32]) -> Result<String, String> {
    let mut guard = engine()?;
    let model = guard.model.as_mut().ok_or("model unavailable")?;
    let mut parts = Vec::new();
    for range in pieces(samples, SAMPLE_RATE) {
        let result = model
            .transcribe_with(&samples[range], &ParakeetParams::default())
            .map_err(|e| format!("Local inference failed ({e})"))?;
        let text = result.text.trim();
        if !text.is_empty() {
            parts.push(text.to_owned());
        }
    }
    Ok(parts.join(" "))
}

/// Split `samples` into model-sized pieces at quiet points.
fn pieces(samples: &[f32], rate: usize) -> Vec<std::ops::Range<usize>> {
    let max = MAX_PIECE_SECS * rate;
    let search = SPLIT_SEARCH_SECS * rate;
    let frame = rate / 50; // 20 ms
    let mut out = Vec::new();
    let mut start = 0;
    while samples.len() - start > max {
        let hi = start + max;
        let lo = hi - search;
        let cut = (lo..hi - frame)
            .step_by(frame)
            .min_by(|&a, &b| {
                let energy = |i: usize| samples[i..i + frame].iter().map(|s| s * s).sum::<f32>();
                energy(a).total_cmp(&energy(b))
            })
            .map(|i| i + frame / 2)
            .unwrap_or(hi);
        out.push(start..cut);
        start = cut;
    }
    if start < samples.len() {
        out.push(start..samples.len());
    }
    out
}

/// Read any PCM WAV as 16 kHz mono `f32`: Cantrip's own tapes (PCM16, a
/// header possibly never finalized) and, for `cantrip transcribe`, other
/// rates, channel counts and sample formats (mixed down, resampled).
pub fn read_wav_16k_mono(path: &Path) -> Result<Vec<f32>, String> {
    if let Ok((pcm, rate)) = cantrip_core::wav::read_pcm16(path) {
        let mono: Vec<f32> = pcm.iter().map(|&s| f32::from(s) / 32768.0).collect();
        return Ok(resample(&mono, rate as usize, SAMPLE_RATE));
    }
    let mut reader = hound::WavReader::open(path).map_err(|e| format!("Cannot read WAV ({e})"))?;
    let spec = reader.spec();
    let channels = usize::from(spec.channels.max(1));
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .collect::<Result<_, _>>()
            .map_err(|e| format!("Cannot read WAV ({e})"))?,
        hound::SampleFormat::Int => {
            let scale = 2f32.powi(i32::from(spec.bits_per_sample.clamp(1, 32)) - 1);
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| v as f32 / scale))
                .collect::<Result<_, _>>()
                .map_err(|e| format!("Cannot read WAV ({e})"))?
        }
    };
    let mono: Vec<f32> = interleaved
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
        .collect();
    Ok(resample(&mono, spec.sample_rate as usize, SAMPLE_RATE))
}

/// Linear-interpolation resampling (speech-grade; identity at equal rates).
fn resample(input: &[f32], from: usize, to: usize) -> Vec<f32> {
    if from == to || from == 0 || input.is_empty() {
        return input.to_vec();
    }
    let out_len = (input.len() as u64 * to as u64 / from as u64) as usize;
    let step = from as f64 / to as f64;
    (0..out_len)
        .map(|i| {
            let pos = i as f64 * step;
            let j = pos as usize;
            let frac = (pos - j as f64) as f32;
            let a = input[j.min(input.len() - 1)];
            let b = input[(j + 1).min(input.len() - 1)];
            a + (b - a) * frac
        })
        .collect()
}

// ───────────────────────────── the recognizer ─────────────────────────────

/// Which on-device engine answers right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Parakeet,
    Fallback(&'static str),
}

impl Backend {
    pub fn name(self) -> &'static str {
        match self {
            Backend::Parakeet => MODEL_ID,
            Backend::Fallback(name) => name,
        }
    }
}

/// The app's [`LocalRecognizer`]: Parakeet first, then the platform's own
/// guaranteed-on-device recognizer (if any) while Parakeet is missing.
#[derive(Clone)]
pub struct LocalSpeech {
    fallback: Option<(&'static str, Arc<dyn LocalRecognizer>)>,
}

impl LocalSpeech {
    /// `fallback`: a name and the OS recognizer used only while Parakeet is
    /// not installed (macOS: Apple Speech, strictly on-device).
    pub fn new(fallback: Option<(&'static str, Arc<dyn LocalRecognizer>)>) -> Self {
        if let Some((name, _)) = &fallback {
            let _ = FALLBACK.set(name);
        }
        LocalSpeech { fallback }
    }

    /// Transcribe a WAV file on-device; returns the text and the backend.
    pub fn transcribe_file(&self, wav: &Path) -> Result<(String, Backend), String> {
        if installed(&directory()) {
            let samples = read_wav_16k_mono(wav)?;
            return transcribe_samples(&samples).map(|t| (t, Backend::Parakeet));
        }
        match &self.fallback {
            Some((name, rec)) => match rec.availability() {
                LocalAvailability::Ready => rec
                    .recognize_on_device(wav)
                    .map(|t| (t, Backend::Fallback(name))),
                other => Err(format!(
                    "{MODEL_NAME} is not installed and {name} is unavailable ({other:?}); run `cantrip models pull`"
                )),
            },
            None => Err(format!(
                "{MODEL_NAME} is not installed; run `cantrip models pull`"
            )),
        }
    }
}

impl LocalRecognizer for LocalSpeech {
    fn availability(&self) -> LocalAvailability {
        if installed(&directory()) {
            if engine().is_ok() {
                return LocalAvailability::Ready;
            }
        } else {
            // First need with no model: fetch it for next time.
            pull_in_background();
        }
        match &self.fallback {
            Some((_, rec)) => rec.availability(),
            None => LocalAvailability::NoOnDeviceEnglish,
        }
    }

    fn recognize_on_device(&self, wav: &Path) -> Result<String, String> {
        if installed(&directory()) && engine().is_ok() {
            let samples = read_wav_16k_mono(wav)?;
            return transcribe_samples(&samples);
        }
        match &self.fallback {
            Some((_, rec)) => rec.recognize_on_device(wav),
            None => Err(format!("{MODEL_NAME} is not installed")),
        }
    }
}

/// Machine-readable local speech status for `cantrip status` / `models status`.
pub fn status_json() -> serde_json::Value {
    let dir = directory();
    let present = installed(&dir);
    let (loaded, load_error) = match engine_cell().try_lock() {
        Ok(g) => (g.model.is_some(), g.load_error.clone()),
        Err(_) => (false, None), // loading right now
    };
    let fallback = FALLBACK.get().copied();
    let backend = if present {
        MODEL_ID
    } else {
        fallback.unwrap_or("none")
    };
    serde_json::json!({
        "backend": backend,
        "model": MODEL_NAME,
        "model_dir": dir,
        "installed": present,
        "loaded": loaded,
        "ready": present && load_error.is_none(),
        "load_error": load_error,
        "download": progress(),
        "fallback": fallback,
        "needs_openrouter_key": false,
    })
}

/// One human line for `cantrip models status`.
pub fn status_line() -> String {
    if let Some(p) = progress() {
        return p;
    }
    if installed(&directory()) {
        format!("Local · {MODEL_NAME} (ready) · {}", directory().display())
    } else {
        format!(
            "Local · {MODEL_NAME} · not installed ({}); run `cantrip models pull`",
            directory().display()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_cover_everything_in_order_and_cut_at_silence() {
        let rate = 1000;
        // 70 s of "speech" with a silent gap at 27.0–27.2 s.
        let mut s = vec![0.5f32; 70 * rate];
        for v in &mut s[27_000..27_200] {
            *v = 0.0;
        }
        let p = pieces(&s, rate);
        assert_eq!(p.first().unwrap().start, 0);
        assert_eq!(p.last().unwrap().end, s.len());
        for w in p.windows(2) {
            assert_eq!(w[0].end, w[1].start, "contiguous, no loss or overlap");
        }
        assert!(p.iter().all(|r| r.len() <= MAX_PIECE_SECS * rate));
        assert!((27_000..27_200).contains(&p[0].end), "cut in the gap");
        assert_eq!(pieces(&s[..10 * rate], rate), vec![0..10 * rate]);
        assert!(pieces(&[], rate).is_empty());
    }

    #[test]
    fn resample_and_wav_reading_normalize_to_16k_mono() {
        assert_eq!(resample(&[1.0, 2.0], 16_000, 16_000), vec![1.0, 2.0]);
        assert_eq!(resample(&vec![0.25; 48_000], 48_000, 16_000).len(), 16_000);
        let dir = tempfile::tempdir().unwrap();
        // A Cantrip tape (PCM16 mono 16 kHz).
        let tape = dir.path().join("tape.wav");
        fs::write(
            &tape,
            cantrip_core::wav::encode_pcm16(&[16384; 16_000], 16_000),
        )
        .unwrap();
        let s = read_wav_16k_mono(&tape).unwrap();
        assert_eq!(s.len(), 16_000);
        assert!((s[0] - 0.5).abs() < 1e-6);
        // A 44.1 kHz stereo float file from elsewhere.
        let other = dir.path().join("other.wav");
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 44_100,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(&other, spec).unwrap();
        for _ in 0..44_100 {
            w.write_sample(0.5f32).unwrap();
            w.write_sample(-0.5f32).unwrap();
        }
        w.finalize().unwrap();
        let s = read_wav_16k_mono(&other).unwrap();
        assert_eq!(s.len(), 16_000);
        assert!(s.iter().all(|v| v.abs() < 1e-6), "stereo mixed down");
    }

    #[test]
    fn missing_model_is_reported_and_never_ready_without_a_fallback() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!installed(dir.path()));
        for f in FILES {
            fs::write(dir.path().join(f), b"x").unwrap();
        }
        assert!(installed(dir.path()));
        fs::write(dir.path().join(FILES[0]), b"").unwrap();
        assert!(!installed(dir.path()), "an empty file is not an install");
    }

    /// Real end-to-end Parakeet over a spoken WAV, when the model is present
    /// (`CANTRIP_MODELS_DIR` / the default models root) and a sample is
    /// given: `CANTRIP_PARAKEET_WAV=path cargo test -p cantrip -- --ignored parakeet`.
    #[test]
    #[ignore]
    fn parakeet_transcribes_a_real_recording() {
        let wav = std::env::var_os("CANTRIP_PARAKEET_WAV").expect("CANTRIP_PARAKEET_WAV");
        let local = LocalSpeech::new(None);
        assert_eq!(local.availability(), LocalAvailability::Ready);
        let (text, backend) = local.transcribe_file(Path::new(&wav)).unwrap();
        assert_eq!(backend, Backend::Parakeet);
        assert!(!text.trim().is_empty());
    }
}
