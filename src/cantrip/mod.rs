//! Cantrip fork layer on top of upstream Hex:
//! - Single declarative TOML config (`~/.config/cantrip/config.toml`)
//! - Native Google `gemini-transcribe-1` and OpenRouter audio transcription
//! - Deterministic Stage-1 cleanup + OpenRouter post-processing with mangle guard

pub mod archive;
pub(crate) mod audio_file;
pub(crate) mod catalog;
pub mod checkpoints;
pub mod config;
pub mod health;
pub(crate) mod offline;
pub mod postproc;
pub mod secrets;
pub mod stage1;
pub mod transcribe;

use std::path::PathBuf;

use clap::Subcommand;
use color_eyre::eyre::Result;

#[derive(Subcommand, Debug)]
pub enum CantripCli {
    /// Count compatible models using configured credentials (metadata only).
    Catalog,
    /// Prepare local speech and editing without changing the selected providers.
    PrepareOffline {
        /// Spoken language. Uses the configured default when omitted.
        #[arg(long)]
        language: Option<String>,
    },
    /// Print active Cantrip config path and parsed settings (never secrets).
    Config {
        /// Write a default ~/.config/cantrip/config.toml if absent.
        #[arg(long)]
        init: bool,
    },
    /// Transcribe a file with the chosen provider and automatic local recovery.
    Transcribe {
        /// Path to a 16 kHz / PCM WAV (or supported audio file).
        file: PathBuf,
        /// Override provider (`gemini`, `openrouter` or `local`).
        #[arg(long)]
        provider: Option<String>,
        /// Override language hint (e.g. `en-US`, `auto`).
        #[arg(long)]
        language: Option<String>,
        /// Also run Cantrip post-processing on the transcript.
        #[arg(long)]
        postproc: bool,
        /// Resume an archived audio.wav, reusing matching successful windows.
        #[arg(long)]
        resume: bool,
    },
    /// Clean or rewrite text from stdin or an argument with local recovery.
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
        CantripCli::Catalog => {
            catalog::summary();
            Ok(())
        }
        CantripCli::PrepareOffline { language } => {
            let cfg = config::Config::load()?;
            let language = language.as_deref().unwrap_or(&cfg.transcription.language);
            offline::prepare_cli(language, &cfg)
        }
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
            resume,
        } => {
            let mut cfg = config::Config::load()?;
            let provider_override = match provider.as_deref() {
                Some("gemini") => Some(config::TranscriptionProvider::Gemini),
                Some("openrouter") => Some(config::TranscriptionProvider::Openrouter),
                Some("local") => Some(config::TranscriptionProvider::Local),
                Some(other) => {
                    color_eyre::eyre::bail!(
                        "unknown provider `{other}` (use gemini, openrouter or local)"
                    )
                }
                None => None,
            };
            if resume {
                let result = checkpoints::resume(
                    &file,
                    language.as_deref(),
                    cfg,
                    provider_override,
                    do_postproc,
                )?;
                println!("{result}");
                return Ok(());
            }
            let transcript =
                transcribe::transcribe_file(&file, language.as_deref(), &cfg, provider_override)?;
            let final_text = if do_postproc {
                if let Some(language) = language {
                    cfg.transcription.language = language;
                }
                let output = postproc::process(&transcript, None, &cfg);
                if let Some(reason) = &output.fallback_reason {
                    eprintln!(
                        "{} — {reason}",
                        health::cleanup_message(reason, output.basic_windows).0
                    );
                }
                output.text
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
            if let Some(reason) = &outcome.fallback_reason {
                eprintln!(
                    "{} — {reason}",
                    health::cleanup_message(reason, outcome.basic_windows).0
                );
            }
            println!("{}", outcome.text);
            Ok(())
        }
    }
}

/// Reprocess the saved raw text only. No implicit network access for disabled
/// configurations and no replacing a good version with deterministic fallback.
pub fn retry_cleanup(
    id: u64,
    raw: &str,
    language: Option<&str>,
) -> Result<(String, crate::history::HistoryProcessing), String> {
    let mut cfg = config::Config::load_for_runtime_hook()
        .ok_or("Configure Cantrip cleanup before retrying.")?;
    if let Some(language) = language {
        cfg.transcription.language = language.to_owned();
    }
    if !cfg.post_processing.enabled
        || cfg.post_processing.mode == config::PostProcMode::Raw
        || cfg.post_processing.provider == config::PostProcProvider::None
    {
        return Err("Choose Clean or Elevate before retrying.".into());
    }
    if raw.trim().is_empty() {
        return Err("Transcribe the recording first.".into());
    }
    let result = postproc::process(raw, None, &cfg);
    if !result.used_model || result.basic_windows != 0 {
        return Err(match &result.fallback_reason {
            Some(reason) => {
                let (summary, detail) = health::cleanup_message(reason, result.basic_windows);
                format!("{summary}. {detail}")
            }
            None => "Too short for cleanup.".into(),
        });
    }
    let receipt = crate::history::HistoryProcessing {
        profile: format!("{:?}", cfg.post_processing.mode),
        model: result.model,
        latency_ms: result.latency_ms as u64,
        fallback: result.fallback_reason,
    };
    archive::save_retry(id, &result.text, Some(&receipt));
    health::clear_cleanup_warning();
    Ok((result.text, receipt))
}

#[cfg(target_os = "macos")]
pub fn cleanup_enabled() -> bool {
    config::Config::load_for_runtime_hook().is_some_and(|cfg| cfg.post_processing.enabled)
}

fn active_transformations(ids: &[String]) -> Vec<String> {
    // Earlier installations imported these two profile steps from Hex,
    // without importing their scripts. Never load another app's scripts.
    if ids.is_empty() || crate::personal_commands::workspace_configured() {
        return ids.to_vec();
    }
    ids.iter()
        .filter(|id| !matches!(id.as_str(), "agent-format" | "cantrip-clean"))
        .cloned()
        .collect()
}
