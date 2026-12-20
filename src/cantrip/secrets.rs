//! Secret lookup for cloud transcription and post-processing.
//!
//! Only explicit saves persist credentials. Never log a key or include one in an error.

pub(crate) mod setup;

use super::catalog::Provider;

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

fn cache(provider: Provider) -> &'static Mutex<Option<Zeroizing<String>>> {
    match provider {
        Provider::Gemini => &GEMINI_KEY_CACHE,
        Provider::OpenRouter => &OPENROUTER_KEY_CACHE,
    }
    .get_or_init(|| Mutex::new(None))
}

fn shared(provider: Provider) -> Option<Zeroizing<String>> {
    let dir = crate::app_paths::support_dir().ok()?;
    let name = match provider {
        Provider::Gemini => "Gemini",
        Provider::OpenRouter => "OpenRouter",
    };
    cantrip_account::shared_key(&dir, name).map(Zeroizing::new)
}

fn resolve(provider: Provider) -> Result<Zeroizing<String>> {
    if let Some(val) = non_empty_env(setup::env_name(provider)) {
        return Ok(val);
    }
    let cache = cache(provider);
    if let Some(cached) = cache.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return Ok(cached.clone());
    }
    let resolved = match setup::stored(provider)? {
        Some(key) => key,
        None if let Some(key) = shared(provider) => return Ok(key),
        None => match provider {
            Provider::Gemini => resolve_gemini_non_env()?,
            Provider::OpenRouter => resolve_openrouter_non_env()?,
        },
    };
    // A slow helper may have finished after the user replaced the key.
    Ok(cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert(resolved)
        .clone())
}

pub fn gemini_api_key() -> Result<Zeroizing<String>> {
    resolve(Provider::Gemini)
}

pub fn openrouter_api_key() -> Result<Zeroizing<String>> {
    resolve(Provider::OpenRouter)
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

/// Presence only. Keep interactive third-party helpers out of the UI.
fn present(provider: Provider, files: &[&str], _services: &[&str]) -> bool {
    if setup::from_environment(provider) {
        return true;
    }
    let cache = cache(provider);
    if cache.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return true;
    }
    let remember = |key| {
        cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert(key);
        true
    };
    match setup::stored(provider) {
        Ok(Some(key)) => return remember(key),
        Ok(None) if shared(provider).is_some() => return true,
        Ok(None) => {}
        Err(_) => return false,
    }
    if let Some(home) = crate::app_paths::home_dir()
        && files
            .iter()
            .any(|path| read_trimmed_file(home.join(path)).is_some())
    {
        return true;
    }
    #[cfg(target_os = "macos")]
    for service in _services {
        if let Some(key) = keychain_secret(service) {
            return remember(key);
        }
    }
    false
}

pub fn has_gemini_key_fast() -> bool {
    present(
        Provider::Gemini,
        &[".config/cantrip/gemini-key", ".config/gemini/api-key"],
        &[
            "cantrip-gemini-api-key",
            "gemini-api-key",
            "google-ai-api-key",
        ],
    )
}

pub fn has_openrouter_key_fast() -> bool {
    present(
        Provider::OpenRouter,
        &[
            ".config/cantrip/openrouter-key",
            ".config/openrouter-lane/key-mistystep",
        ],
        &["cantrip-openrouter-api-key", "hex-openrouter-api-key"],
    )
}

fn resolve_openrouter_non_env() -> Result<Zeroizing<String>> {
    #[cfg(target_os = "macos")]
    for service in ["cantrip-openrouter-api-key", "hex-openrouter-api-key"] {
        if let Some(val) = keychain_secret(service) {
            return Ok(val);
        }
    }
    // A Cantrip-specific credential takes priority over shared accounts.
    if let Some(key) = crate::app_paths::home_dir()
        .and_then(|dir| read_trimmed_file(dir.join(".config/cantrip/openrouter-key")))
    {
        return Ok(key);
    }
    if let Some(key) = secret_get("openrouter-mistystep").or_else(|| {
        read_trimmed_file(
            crate::app_paths::home_dir()?.join(".config/openrouter-lane/key-mistystep"),
        )
    }) {
        return Ok(key);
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
