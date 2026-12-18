//! Cantrip fork layer on top of upstream Hex:
//! - Single declarative TOML config (`~/.config/cantrip/config.toml`)
//! - Native Google `gemini-transcribe-1` and OpenRouter audio transcription
//! - Deterministic cleanup, cloud editing and on-device recovery

#[cfg(target_os = "macos")]
pub(crate) mod account;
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
pub(crate) mod usage;
mod vocabulary;

use std::path::PathBuf;

use clap::Subcommand;
use color_eyre::eyre::Result;

#[derive(Subcommand, Debug)]
pub enum CantripCli {
    /// Allow cloud speech (including meetings) or dictation editing without changing models.
    Access {
        /// No argument reads the current permission.
        #[arg(value_enum)]
        choice: Option<config::CloudAccess>,
        /// Preview this change without writing.
        #[arg(long, requires = "choice")]
        dry_run: bool,
        /// Output a versioned JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Inspect or change one model ID. An editor must be active to change it.
    Model {
        #[arg(value_enum)]
        slot: config::ModelSlot,
        /// Omit to read. For editors, prefix direct Google IDs with `gemini:`.
        id: Option<String>,
        /// Check a model preference without saving or contacting providers.
        #[arg(long, requires = "id")]
        dry_run: bool,
        /// Output a versioned JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Inspect merged provider hints and omissions. Use `cantrip vocabulary` to edit.
    Vocabulary {
        /// Output a versioned JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Summarize local cloud usage receipts and provider-reported costs.
    Costs {
        /// Include all days and individual take totals as versioned JSON.
        #[arg(long)]
        json: bool,
        /// Write a standalone offline report to stdout.
        #[arg(long, conflicts_with = "json")]
        html: bool,
    },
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
        /// Include a versioned delivery receipt with the edited text.
        #[arg(long)]
        json: bool,
    },
}

pub fn run_cli(command: CantripCli) -> Result<()> {
    if matches!(
        &command,
        CantripCli::Transcribe { .. } | CantripCli::Postproc { .. }
    ) {
        usage::start_cli();
    }
    let failure = match &command {
        CantripCli::Access { json: true, .. } => Some((
            "cloud_access",
            "Check the configuration file, its permissions and the top-level cloud_access field.",
        )),
        CantripCli::Model { json: true, .. } => Some((
            "cloud_model",
            "Check the configuration and model ID. Select an editor style before changing its model.",
        )),
        CantripCli::Vocabulary { json: true } => Some((
            "cloud_vocabulary",
            "Check the configuration and desktop settings.",
        )),
        CantripCli::Costs { json: true, .. } => Some((
            "cloud_costs",
            "Could not read local usage receipts. Check archive permissions.",
        )),
        CantripCli::Postproc { json: true, .. } => {
            Some(("cloud_postproc", "Check the input and editor settings."))
        }
        _ => None,
    };
    let result = execute(command);
    if result.is_err()
        && let Some((code, message)) = failure
    {
        // Parser and filesystem errors can contain verbatim configuration or private paths.
        println!(
            "{}",
            serde_json::json!({"version":1,"error":{"code":code,"message":message}})
        );
        crate::control::cli::finish(1)
    }
    result
}

fn execute(command: CantripCli) -> Result<()> {
    match command {
        CantripCli::Access {
            choice,
            dry_run,
            json,
        } => config::access_command(choice, dry_run, json),
        CantripCli::Model {
            slot,
            id,
            dry_run,
            json,
        } => config::model_command(slot, id.as_deref(), dry_run, json),
        CantripCli::Vocabulary { json } => vocabulary::command(json),
        CantripCli::Costs { json, html } => usage::command(json, html),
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
        CantripCli::Postproc { text, mode, json } => {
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
            if json {
                // Do not include upstream diagnostics or echo the original request.
                let fallback = outcome
                    .fallback_reason
                    .as_deref()
                    .map(|reason| health::cleanup_message(reason, outcome.basic_windows).0);
                let denied = outcome
                    .fallback_reason
                    .as_deref()
                    .is_some_and(|reason| reason.contains("HTTP 403"));
                println!(
                    "{}",
                    serde_json::json!({
                        "version": 1,
                        "text": outcome.text,
                        "access_denied": denied,
                        "used_model": outcome.used_model,
                        "basic_windows": outcome.basic_windows,
                        "fallback": fallback,
                        "latency_ms": outcome.latency_ms,
                    })
                );
                return Ok(());
            }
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
