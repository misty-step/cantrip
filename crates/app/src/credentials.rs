//! Resolve credentials without copying environment values into persistent storage.
use cantrip_core::{
    ports::{SecretError, SecretStore},
    speech::Provider,
    staging::{durable_replace, ensure_private_dir, Staging},
};
use std::{
    collections::BTreeMap,
    fs::OpenOptions,
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::PathBuf,
    sync::Arc,
};

pub struct Credentials {
    os: Arc<dyn SecretStore>,
    path: PathBuf,
}
impl Credentials {
    pub fn new(os: Arc<dyn SecretStore>) -> Self {
        Self {
            os,
            path: Staging::default_root().join("credentials.json"),
        }
    }
    fn file(&self) -> io::Result<BTreeMap<String, String>> {
        let file = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&self.path)
        {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Default::default()),
            other => other?,
        };
        let m = file.metadata()?;
        // SAFETY: geteuid has no arguments or preconditions.
        if !m.is_file() || m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o777 != 0o600 {
            return Err(io::Error::other("credentials must be owner-only"));
        }
        serde_json::from_reader(file).map_err(|_| io::Error::other("invalid credentials file"))
    }
    fn update(&self, p: Provider, value: Option<&str>) -> Result<(), SecretError> {
        let run = || -> io::Result<()> {
            let dir = self.path.parent().unwrap();
            ensure_private_dir(dir)?;
            let lock = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(dir.join("credentials.lock"))?;
            lock.lock()?;
            let mut keys = self.file()?;
            match value {
                Some(key) => {
                    keys.insert(p.name().into(), key.trim().into());
                }
                None => {
                    if keys.remove(p.name()).is_none() {
                        return Ok(());
                    }
                }
            }
            durable_replace(&self.path, &serde_json::to_vec(&keys)?)
        };
        run().map_err(|_| SecretError::Unavailable("Cannot update private credentials file".into()))
    }
}
impl SecretStore for Credentials {
    fn provider_key(&self, p: Provider) -> Result<Option<String>, SecretError> {
        if let Some(key) = p.environment_key() {
            return Ok(Some(key));
        }
        let primary = self.os.provider_key(p);
        if matches!(&primary,Ok(Some(k)) if !k.trim().is_empty()) {
            return primary;
        }
        match self
            .file()
            .map_err(|_| SecretError::Unavailable("Cannot read private credentials file".into()))?
            .remove(p.name())
        {
            Some(k) if !k.trim().is_empty() => Ok(Some(k.trim().to_owned())),
            _ => primary,
        }
    }
    fn get_key(&self) -> Result<Option<String>, SecretError> {
        self.provider_key(Provider::OpenRouter)
    }
    fn set_key(&self, key: &str) -> Result<(), SecretError> {
        self.set_provider_key(Provider::OpenRouter, key)
    }
    fn set_provider_key(&self, p: Provider, key: &str) -> Result<(), SecretError> {
        if key.trim().is_empty() {
            return Err(SecretError::Unavailable("Enter a key".into()));
        }
        if self.os.set_provider_key(p, key.trim()).is_ok() {
            self.update(p, None)
        } else {
            self.update(p, Some(key))
        }
    }
    fn delete_key(&self) -> Result<(), SecretError> {
        let result = self.os.delete_key();
        self.update(Provider::OpenRouter, None)?;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    struct Locked;
    impl SecretStore for Locked {
        fn get_key(&self) -> Result<Option<String>, SecretError> {
            Err(SecretError::Unavailable("locked".into()))
        }
        fn set_key(&self, _: &str) -> Result<(), SecretError> {
            Err(SecretError::Unavailable("locked".into()))
        }
        fn delete_key(&self) -> Result<(), SecretError> {
            Err(SecretError::Unavailable("locked".into()))
        }
    }
    #[test]
    fn locked_store_saves_private_credentials_and_refuses_public_files() {
        let dir = tempfile::tempdir().unwrap();
        let store = Credentials {
            os: Arc::new(Locked),
            path: dir.path().join("v2/credentials.json"),
        };
        for p in Provider::ALL {
            store.set_provider_key(p, "fixture").unwrap();
        }
        assert_eq!(store.file().unwrap().len(), 3);
        assert_eq!(store.path.metadata().unwrap().mode() & 0o777, 0o600);
        std::fs::set_permissions(&store.path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(store.file().is_err());
    }
}
