//! Secret lookup for cloud transcription and post-processing.
//!
//! Values are never written to disk, logged, or included in error messages.

use std::fs;
use std::path::PathBuf;

use color_eyre::eyre::{Result, eyre};
use zeroize::Zeroizing;

/// Resolves the Google Gemini API key without logging or persisting its value.
pub fn gemini_api_key() -> Result<Zeroizing<String>> {
    if let Some(val) = non_empty_env("GEMINI_API_KEY") {
        return Ok(val);
    }
    #[cfg(target_os = "macos")]
    for service in [
        "cantrip-gemini-api-key",
        "gemini-api-key",
        "google-ai-api-key",
    ] {
        if let Some(val) = keychain_secret(service) {
            return Ok(val);
        }
    }
    if let Some(val) = secret_get("gemini-api-key") {
        return Ok(val);
    }
    if let Some(home) = crate::app_paths::home_dir() {
        for rel in [".config/cantrip/gemini-key", ".config/gemini/api-key"] {
            if let Some(val) = read_trimmed_file(home.join(rel)) {
                return Ok(val);
            }
        }
    }
    Err(eyre!(
        "Gemini API key not configured. Set GEMINI_API_KEY, add Keychain service \
         `cantrip-gemini-api-key`, or write ~/.config/cantrip/gemini-key"
    ))
}

/// Resolves the OpenRouter API key without logging or persisting its value.
pub fn openrouter_api_key() -> Result<Zeroizing<String>> {
    if let Some(val) = non_empty_env("OPENROUTER_API_KEY") {
        return Ok(val);
    }
    #[cfg(target_os = "macos")]
    for service in ["cantrip-openrouter-api-key", "hex-openrouter-api-key"] {
        if let Some(val) = keychain_secret(service) {
            return Ok(val);
        }
    }
    if let Some(val) = secret_get("openrouter-mistystep") {
        return Ok(val);
    }
    if let Some(home) = crate::app_paths::home_dir() {
        for rel in [
            ".config/openrouter-lane/key-mistystep",
            ".config/cantrip/openrouter-key",
        ] {
            if let Some(val) = read_trimmed_file(home.join(rel)) {
                return Ok(val);
            }
        }
    }
    Err(eyre!(
        "OpenRouter API key not configured. Set OPENROUTER_API_KEY or configure \
         `secret-get openrouter-mistystep`"
    ))
}

fn non_empty_env(name: &str) -> Option<Zeroizing<String>> {
    let val = std::env::var(name).ok()?;
    let trimmed = val.trim();
    (!trimmed.is_empty()).then(|| Zeroizing::new(trimmed.to_owned()))
}

fn read_trimmed_file(path: PathBuf) -> Option<Zeroizing<String>> {
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| Zeroizing::new(trimmed.to_owned()))
}

#[cfg(target_os = "macos")]
fn keychain_secret(service: &str) -> Option<Zeroizing<String>> {
    let output = crate::desktop::background_process::command("/usr/bin/security")
        .args(["find-generic-password", "-s", service, "-w"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let val = String::from_utf8(output.stdout).ok()?;
    let trimmed = val.trim();
    (!trimmed.is_empty()).then(|| Zeroizing::new(trimmed.to_owned()))
}

fn secret_get(name: &str) -> Option<Zeroizing<String>> {
    let output = crate::desktop::background_process::command("secret-get")
        .arg(name)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let val = String::from_utf8(output.stdout).ok()?;
    let trimmed = val.trim();
    (!trimmed.is_empty()).then(|| Zeroizing::new(trimmed.to_owned()))
}
