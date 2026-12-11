//! Cantrip fork layer on top of upstream Hex:
//! - Single declarative TOML config (`~/.config/cantrip/config.toml`)
//! - Native Google `gemini-transcribe-1` and OpenRouter audio transcription
//! - Deterministic Stage-1 cleanup + OpenRouter post-processing with mangle guard

pub mod config;
pub mod health;
pub mod postproc;
pub mod secrets;
pub mod stage1;
pub mod transcribe;

use std::path::PathBuf;

use clap::Subcommand;
use color_eyre::eyre::{Result, WrapErr};

#[derive(Subcommand, Debug)]
pub enum CantripCli {
    /// Print active Cantrip config path and parsed settings (never secrets).
    Config {
        /// Write a default ~/.config/cantrip/config.toml if absent.
        #[arg(long)]
        init: bool,
    },
    /// Transcribe an audio file via Cantrip's configured cloud provider.
    Transcribe {
        /// Path to a 16 kHz / PCM WAV (or supported audio file).
        file: PathBuf,
        /// Override provider (`gemini` or `openrouter`).
        #[arg(long)]
        provider: Option<String>,
        /// Override language hint (e.g. `en-US`, `auto`).
        #[arg(long)]
        language: Option<String>,
        /// Also run Cantrip post-processing on the transcript.
        #[arg(long)]
        postproc: bool,
    },
    /// Run Cantrip Stage-1 + OpenRouter post-processing on stdin or text.
    Postproc {
        /// Input text (reads stdin if omitted).
        text: Option<String>,
        /// Override mode (`clean`, `elevate`, `raw`).
        #[arg(long)]
        mode: Option<String>,
    },
}

pub fn run_cli(command: CantripCli) -> Result<()> {
    match command {
        CantripCli::Config { init } => {
            let path = config::Config::path()
                .ok_or_else(|| color_eyre::eyre::eyre!("home directory unavailable"))?;
            if init {
                let created = config::Config::ensure_default_at(&path)?;
                eprintln!(
                    "{}: {}",
                    if created { "Created" } else { "Already exists" },
                    path.display()
                );
            }
            let cfg = config::Config::load()?;
            println!("# path: {}", path.display());
            print!("{}", config::render_default_toml(&cfg)?);
            Ok(())
        }
        CantripCli::Transcribe {
            file,
            provider,
            language,
            postproc: do_postproc,
        } => {
            let cfg = config::Config::load()?;
            let provider_override = match provider.as_deref() {
                Some("gemini") => Some(config::TranscriptionProvider::Gemini),
                Some("openrouter") => Some(config::TranscriptionProvider::Openrouter),
                Some("local") => Some(config::TranscriptionProvider::Local),
                Some(other) => {
                    color_eyre::eyre::bail!("unknown provider `{other}` (use gemini or openrouter)")
                }
                None => None,
            };
            let reader = std::fs::File::open(&file)
                .wrap_err_with(|| format!("failed to open {}", file.display()))?;
            let clip =
                crate::transcription::service::AudioClip::decode_wav(reader).map_err(|e| {
                    color_eyre::eyre::eyre!("failed to decode WAV {}: {e:?}", file.display())
                })?;
            let transcript = transcribe::transcribe_samples(
                &clip.samples,
                language.as_deref(),
                &cfg,
                provider_override,
            )?;
            let final_text = if do_postproc {
                postproc::process(&transcript, None, &cfg).text
            } else {
                transcript
            };
            println!("{final_text}");
            Ok(())
        }
        CantripCli::Postproc { text, mode } => {
            let mut cfg = config::Config::load()?;
            if let Some(m) = mode.as_deref() {
                cfg.post_processing.mode = match m {
                    "clean" => config::PostProcMode::Clean,
                    "elevate" => config::PostProcMode::Elevate,
                    "raw" => config::PostProcMode::Raw,
                    other => color_eyre::eyre::bail!("unknown mode `{other}`"),
                };
            }
            let input = match text {
                Some(t) => t,
                None => {
                    use std::io::Read;
                    let mut buf = String::new();
                    std::io::stdin().read_to_string(&mut buf)?;
                    buf
                }
            };
            let outcome = postproc::process(&input, None, &cfg);
            println!("{}", outcome.text);
            Ok(())
        }
    }
}
