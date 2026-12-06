//! Keychain-held OpenRouter key and the SMAppService login item.
//!
//! Not run on a Mac yet; type-checked only (see `platform::macos` docs).

use cantrip_core::ports::{LoginItem, SecretError, SecretStore};
use cantrip_core::speech::Provider;
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use security_framework::passwords;

const SERVICE: &str = "io.mistystep.cantrip";
const ACCOUNT: &str = "openrouter";
/// errSecItemNotFound.
const ITEM_NOT_FOUND: i32 = -25300;

/// Generic password in the login keychain. A read failure other than "not
/// found" is an error, never "no key".
pub struct KeychainSecrets;

impl KeychainSecrets {
    fn noninteractive() -> Result<(), SecretError> {
        // This is a tray process. Keychain access must never put an unlock dialog over dictation.
        static LOCK: std::sync::OnceLock<
            Result<security_framework::os::macos::keychain::KeychainUserInteractionLock, i32>,
        > = std::sync::OnceLock::new();
        LOCK.get_or_init(|| {
            security_framework::os::macos::keychain::SecKeychain::disable_user_interaction()
                .map_err(|e| e.code())
        })
        .as_ref()
        .map(|_| ())
        .map_err(|code| SecretError::Unavailable(format!("Keychain error {code}")))
    }
    fn read_account(&self, account: &str) -> Result<Option<String>, SecretError> {
        Self::noninteractive()?;
        match passwords::get_generic_password(SERVICE, account) {
            Ok(bytes) => String::from_utf8(bytes)
                .map(Some)
                .map_err(|_| SecretError::Unavailable("stored key is not text".into())),
            Err(e) if e.code() == ITEM_NOT_FOUND => Ok(None),
            Err(e) => Err(SecretError::Unavailable(format!(
                "Keychain error {}",
                e.code()
            ))),
        }
    }
}

impl SecretStore for KeychainSecrets {
    fn provider_key(&self, provider: Provider) -> Result<Option<String>, SecretError> {
        if let Some(key) = provider.environment_key() {
            return Ok(Some(key));
        }
        self.read_account(provider.name())
    }
    fn get_key(&self) -> Result<Option<String>, SecretError> {
        self.read_account("openrouter")
    }
    fn set_key(&self, key: &str) -> Result<(), SecretError> {
        self.set_provider_key(Provider::OpenRouter, key)
    }
    fn set_provider_key(&self, p: Provider, key: &str) -> Result<(), SecretError> {
        Self::noninteractive()?;
        passwords::set_generic_password(SERVICE, p.name(), key.as_bytes())
            .map_err(|e| SecretError::Unavailable(format!("Keychain error {}", e.code())))
    }

    fn delete_key(&self) -> Result<(), SecretError> {
        Self::noninteractive()?;
        match passwords::delete_generic_password(SERVICE, ACCOUNT) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == ITEM_NOT_FOUND => Ok(()),
            Err(e) => Err(SecretError::Unavailable(format!(
                "Keychain error {}",
                e.code()
            ))),
        }
    }
}

/// `SMAppService.mainAppService`; the OS is the authority on its state.
pub struct MacLoginItem;

impl LoginItem for MacLoginItem {
    fn enabled(&self) -> bool {
        let service = unsafe { SMAppService::mainAppService() };
        unsafe { service.status() == SMAppServiceStatus::Enabled }
    }

    fn set_enabled(&self, on: bool) -> Result<(), String> {
        let service = unsafe { SMAppService::mainAppService() };
        let result = unsafe {
            if on {
                service.registerAndReturnError()
            } else {
                service.unregisterAndReturnError()
            }
        };
        result.map_err(|e| {
            if on && unsafe { service.status() } == SMAppServiceStatus::RequiresApproval {
                "Approve Cantrip in System Settings › General › Login Items".to_string()
            } else {
                format!("Login item error {}", e.code())
            }
        })
    }
}
