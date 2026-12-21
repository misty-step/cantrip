//! Desktop credential changes. Only an explicit button press can start an
//! import. Clipboard data stays on the worker, including on every error path.

use super::Provider;
use color_eyre::eyre::{Result, eyre};
use zeroize::Zeroizing;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImportError {
    Environment,
    Clipboard,
    Storage,
}

pub(crate) fn env_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Gemini => "GEMINI_API_KEY",
        Provider::OpenRouter => "OPENROUTER_API_KEY",
    }
}

pub(crate) fn from_environment(provider: Provider) -> bool {
    super::non_empty_env(env_name(provider)).is_some()
}

/// This is a guard against pasting unrelated clipboard content or a token
/// intended for another host. It says nothing about account or model access.
fn key_text(provider: Provider, input: &str) -> Result<&str, ImportError> {
    let key = input.trim();
    let valid = match provider {
        Provider::Gemini => {
            (key.starts_with("AIza") || key.starts_with("AQ."))
                && (32..=4096).contains(&key.len())
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_./+=".contains(&b))
        }
        Provider::OpenRouter => key
            .strip_prefix("sk-or-v1-")
            .is_some_and(|tail| tail.len() == 64 && tail.bytes().all(|b| b.is_ascii_hexdigit())),
    };
    valid.then_some(key).ok_or(ImportError::Clipboard)
}

pub(crate) fn import(provider: Provider) -> Result<(), ImportError> {
    if from_environment(provider) {
        return Err(ImportError::Environment);
    }
    let clipboard = arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.get_text())
        .map(Zeroizing::new)
        .map_err(|_| ImportError::Clipboard)?;
    let key = key_text(provider, &clipboard)?;
    persist(provider, key)?;
    *super::cache(provider)
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(Zeroizing::new(key.to_owned()));
    if provider == Provider::OpenRouter {
        super::super::health::set_openrouter_limit_reached(false);
    }
    super::super::catalog::invalidate(provider);
    super::super::health::invalidate_key_readiness();
    Ok(())
}

// Use a distinct service from the historical, user-managed Keychain items.
// A replacement must never overwrite an unrelated account in the same service.
#[cfg(target_os = "macos")]
const SERVICE: &str = "io.mistystep.cantrip.api-keys";

#[cfg(target_os = "macos")]
fn persist(provider: Provider, key: &str) -> Result<(), ImportError> {
    security_framework::passwords::set_generic_password(SERVICE, env_name(provider), key.as_bytes())
        .map_err(|_| ImportError::Storage)
}

#[cfg(target_os = "macos")]
pub(in crate::cantrip) fn stored(provider: Provider) -> Result<Option<Zeroizing<String>>> {
    match security_framework::passwords::get_generic_password(SERVICE, env_name(provider)) {
        Ok(bytes) => {
            let bytes = Zeroizing::new(bytes);
            let key = std::str::from_utf8(&bytes).map_err(|_| eyre!("Unreadable API key"))?;
            Ok(Some(Zeroizing::new(key.to_owned())))
        }
        Err(e) if e.code() == security_framework_sys::base::errSecItemNotFound => Ok(None),
        Err(_) => Err(eyre!("Could not read the API key from Keychain")),
    }
}

#[cfg(not(target_os = "macos"))]
fn path(provider: Provider) -> Result<std::path::PathBuf> {
    Ok(crate::app_paths::support_dir()?
        .join("keys")
        .join(env_name(provider)))
}

#[cfg(not(target_os = "macos"))]
fn persist(provider: Provider, key: &str) -> Result<(), ImportError> {
    let path = path(provider).map_err(|_| ImportError::Storage)?;
    let dir = path.parent().ok_or(ImportError::Storage)?;
    // The shared durable writer intentionally follows settings symlinks.
    // This store is dedicated to credentials and cannot be redirected.
    if path.is_symlink() || dir.is_symlink() {
        return Err(ImportError::Storage);
    }
    crate::app_paths::create_private_dir(dir)
        .and_then(|()| crate::durable::write_private(&path, key.as_bytes()))
        .map_err(|_| ImportError::Storage)
}

#[cfg(not(target_os = "macos"))]
pub(in crate::cantrip) fn stored(provider: Provider) -> Result<Option<Zeroizing<String>>> {
    let path = path(provider)?;
    if path.is_symlink() || path.parent().is_some_and(std::path::Path::is_symlink) {
        return Err(eyre!("Invalid API key location"));
    }
    match std::fs::read_to_string(path) {
        Ok(key) => Ok(Some(Zeroizing::new(key))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(eyre!("Could not read the API key file")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_key_import_rejects_wrong_providers_and_non_keys_before_saving() {
        use Provider::{Gemini, OpenRouter};
        let router = format!("sk-or-v1-{}", "a".repeat(64));
        let old = format!("AIza{}", "a".repeat(35));
        let new = format!("AQ.{}", "a".repeat(52));
        assert_eq!(
            key_text(OpenRouter, &format!(" {router}\n")),
            Ok(router.as_str())
        );
        assert_eq!(key_text(Gemini, &router), Err(ImportError::Clipboard));
        for gemini in [&old, &new] {
            assert_eq!(key_text(Gemini, gemini), Ok(gemini.as_str()));
            assert_eq!(key_text(OpenRouter, gemini), Err(ImportError::Clipboard));
        }
        for text in [
            "",
            "text",
            "sk-or-v1-123",
            "AIza",
            "AQ.",
            &format!("{old}\n{new}"),
            &format!("Bearer {router}"),
            &format!("{router}abc"),
        ] {
            for provider in [Gemini, OpenRouter] {
                assert_eq!(key_text(provider, text), Err(ImportError::Clipboard));
            }
        }
    }
}
