//! Secret lookup for cloud transcription and post-processing.
//!
//! Values are never written to disk, logged, or included in error messages.

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use color_eyre::eyre::{Result, eyre};
use zeroize::Zeroizing;

static GEMINI_KEY_CACHE: OnceLock<Mutex<Option<Zeroizing<String>>>> = OnceLock::new();
static OPENROUTER_KEY_CACHE: OnceLock<Mutex<Option<Zeroizing<String>>>> = OnceLock::new();

/// Let the next request pick up a corrected key without restarting the app.
/// An older in-flight response must never discard a fresher credential.
fn forget_matching(cache: &Mutex<Option<Zeroizing<String>>>, attempted: &str) {
    let mut slot = cache.lock().unwrap_or_else(|e| e.into_inner());
    if slot
        .as_ref()
        .is_some_and(|value| value.as_str() == attempted)
    {
        *slot = None;
    }
}

pub(super) fn forget_gemini(attempted: &str) {
    if let Some(cache) = GEMINI_KEY_CACHE.get() {
        forget_matching(cache, attempted);
    }
}

pub(super) fn forget_openrouter(attempted: &str) {
    if let Some(cache) = OPENROUTER_KEY_CACHE.get() {
        forget_matching(cache, attempted);
    }
}

#[test]
fn rejection_only_evicts_the_attempted_credential() {
    let cache = Mutex::new(Some(Zeroizing::new(String::from("current"))));
    forget_matching(&cache, "prior");
    assert!(cache.lock().unwrap().is_some());
    forget_matching(&cache, "current");
    assert!(cache.lock().unwrap().is_none());
}

/// Resolves the Google Gemini API key without logging or persisting its value.
pub fn gemini_api_key() -> Result<Zeroizing<String>> {
    if let Some(val) = non_empty_env("GEMINI_API_KEY") {
        return Ok(val);
    }
    let cache = GEMINI_KEY_CACHE.get_or_init(|| Mutex::new(None));
    if let Some(cached) = cache.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return Ok(cached.clone());
    }
    let resolved = resolve_gemini_non_env()?;
    *cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(resolved.clone());
    Ok(resolved)
}

fn resolve_gemini_non_env() -> Result<Zeroizing<String>> {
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
    if let Some(val) = op_read(
        "op://Agents/Cantrip Gemini Transcribe/credential",
        Some("my.1password.com"),
    ) {
        return Ok(val);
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
    let cache = OPENROUTER_KEY_CACHE.get_or_init(|| Mutex::new(None));
    if let Some(cached) = cache.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return Ok(cached.clone());
    }
    let resolved = resolve_openrouter_non_env()?;
    *cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(resolved.clone());
    Ok(resolved)
}

/// Fast UI-safe readiness check for the Google Gemini key.
/// Never invokes `op read`; checks env, in-memory cache, config files, and (once) macOS Keychain.
pub fn has_gemini_key_fast() -> bool {
    if non_empty_env("GEMINI_API_KEY").is_some() {
        return true;
    }
    let cache = GEMINI_KEY_CACHE.get_or_init(|| Mutex::new(None));
    if cache.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return true;
    }
    if let Some(home) = crate::app_paths::home_dir() {
        for rel in [".config/cantrip/gemini-key", ".config/gemini/api-key"] {
            if read_trimmed_file(home.join(rel)).is_some() {
                return true;
            }
        }
    }
    #[cfg(target_os = "macos")]
    for service in [
        "cantrip-gemini-api-key",
        "gemini-api-key",
        "google-ai-api-key",
    ] {
        if let Some(val) = keychain_secret(service) {
            *cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(val);
            return true;
        }
    }
    false
}

/// Fast UI-safe readiness check for the OpenRouter key.
/// Never invokes `op read`; checks env, in-memory cache, config files, and (once) macOS Keychain.
pub fn has_openrouter_key_fast() -> bool {
    if non_empty_env("OPENROUTER_API_KEY").is_some() {
        return true;
    }
    let cache = OPENROUTER_KEY_CACHE.get_or_init(|| Mutex::new(None));
    if cache.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return true;
    }
    if let Some(home) = crate::app_paths::home_dir() {
        for rel in [
            ".config/openrouter-lane/key-mistystep",
            ".config/cantrip/openrouter-key",
        ] {
            if read_trimmed_file(home.join(rel)).is_some() {
                return true;
            }
        }
    }
    #[cfg(target_os = "macos")]
    for service in ["cantrip-openrouter-api-key", "hex-openrouter-api-key"] {
        if let Some(val) = keychain_secret(service) {
            *cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(val);
            return true;
        }
    }
    false
}

fn resolve_openrouter_non_env() -> Result<Zeroizing<String>> {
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

fn op_read(reference: &str, account: Option<&str>) -> Option<Zeroizing<String>> {
    let mut cmd = crate::desktop::background_process::command("op");
    cmd.arg("read").arg(reference);
    if let Some(acct) = account {
        cmd.arg("--account").arg(acct);
    }
    let output = cmd.output().ok()?;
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
