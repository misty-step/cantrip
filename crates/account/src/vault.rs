//! Atomic, authenticated device state. Never downgrade an existing OS-backed vault.
use crate::{BAD, Login, Result, crypto::*};
use std::{fs, io::Write, path::Path};
pub const STORAGE: &str =
    "Could not open private account storage. Unlock this device and try again.";
pub fn prepare(dir: &Path) -> Result<()> {
    if dir.is_symlink() {
        return Err(STORAGE);
    }
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(dir).map_err(|_| STORAGE)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|_| STORAGE)?;
    }
    Ok(())
}
pub fn write(path: &Path, data: &[u8]) -> Result<()> {
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().ok_or(STORAGE)?).map_err(|_| STORAGE)?;
    file.write_all(data)
        .and_then(|_| file.as_file().sync_all())
        .map_err(|_| STORAGE)?;
    file.persist(path).map_err(|_| STORAGE)?;
    Ok(())
}

#[cfg(all(target_os = "linux", not(feature = "test-vault")))]
fn os_key(id: &str, new: bool) -> Result<Key> {
    use dbus_secret_service::{EncryptionType, SecretService};
    let service = SecretService::connect(EncryptionType::Dh).map_err(|_| STORAGE)?;
    let attrs =
        std::collections::HashMap::from([("application", "io.mistystep.cantrip"), ("vault", id)]);
    if new {
        let k = random()?;
        service
            .get_default_collection()
            .and_then(|c| {
                c.create_item(
                    "Cantrip Account",
                    attrs,
                    &k,
                    false,
                    "application/octet-stream",
                )
                .map(|_| ())
            })
            .map_err(|_| STORAGE)?;
        Ok(k)
    } else {
        let items = service.search_items(attrs).map_err(|_| STORAGE)?;
        items
            .unlocked
            .first()
            .ok_or(STORAGE)?
            .get_secret()
            .map_err(|_| STORAGE)?
            .try_into()
            .map_err(|_| STORAGE)
    }
}
#[cfg(all(target_vendor = "apple", not(feature = "test-vault")))]
fn os_key(id: &str, new: bool) -> Result<Key> {
    use security_framework::passwords::*;
    const SERVICE: &str = "io.mistystep.cantrip.account.v2";
    if new {
        let k = random()?;
        let mut options = PasswordOptions::new_generic_password(SERVICE, id);
        #[cfg(target_os = "ios")]
        {
            use security_framework::access_control::{ProtectionMode, SecAccessControl};
            // A note leaves while the phone is locked in a pocket. The key never
            // leaves the phone and stays closed from a restart to the first unlock.
            options.set_access_control(
                SecAccessControl::create_with_protection(
                    Some(ProtectionMode::AccessibleAfterFirstUnlockThisDeviceOnly),
                    0,
                )
                .map_err(|_| STORAGE)?,
            );
        }
        options.set_label("Cantrip Account");
        set_generic_password_options(&k, options).map_err(|_| STORAGE)?;
        Ok(k)
    } else {
        get_generic_password(SERVICE, id)
            .map_err(|_| STORAGE)?
            .try_into()
            .map_err(|_| STORAGE)
    }
}
#[cfg(any(
    feature = "test-vault",
    not(any(target_vendor = "apple", target_os = "linux"))
))]
fn os_key(_: &str, _: bool) -> Result<Key> {
    Err(STORAGE)
}

fn master(dir: &Path, create: bool) -> Result<Key> {
    let path = dir.join("vault.key");
    if path.is_symlink() {
        return Err(STORAGE);
    }
    if path.exists() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if path.metadata().map_err(|_| STORAGE)?.permissions().mode() & 0o077 != 0 {
                return Err(STORAGE);
            }
        }
        let raw = fs::read_to_string(path).map_err(|_| STORAGE)?;
        return match raw.strip_prefix("os:") {
            Some(id) => os_key(id, false),
            None => parse(&raw),
        };
    }
    if !create {
        return Err(STORAGE);
    }
    let id = hex::encode(random()?);
    match os_key(&id, true) {
        Ok(k) => {
            write(&path, format!("os:{id}").as_bytes())?;
            Ok(k)
        }
        Err(_) if cfg!(any(target_os = "linux", feature = "test-vault")) => {
            let k = random()?;
            write(&path, hex::encode(k).as_bytes())?;
            Ok(k)
        }
        Err(e) => Err(e),
    }
}
pub fn save(dir: &Path, login: &Login) -> Result<()> {
    let key = master(dir, true)?;
    let sealed = Seal("cantrip-local-v2", &key)
        .encrypt("login", &serde_json::to_vec(login).map_err(|_| BAD)?)?;
    write(&dir.join("vault"), &sealed)
}
pub fn read(dir: &Path) -> Result<Option<Login>> {
    let path = dir.join("vault");
    if path.is_symlink() {
        return Err(STORAGE);
    }
    if !path.try_exists().map_err(|_| STORAGE)? {
        return Ok(None);
    }
    let data = Seal("cantrip-local-v2", &master(dir, false)?)
        .decrypt("login", &fs::read(path).map_err(|_| STORAGE)?)?;
    serde_json::from_slice(&data).map(Some).map_err(|_| BAD)
}
pub fn retire_legacy(dir: &Path) -> Result<()> {
    let marker = dir.join("linked");
    if marker.exists() {
        #[cfg(all(target_vendor = "apple", not(feature = "test-vault")))]
        if let Err(e) = security_framework::passwords::delete_generic_password(
            "io.mistystep.cantrip.account.v1",
            "device",
        ) && e.code() != -25300
        {
            return Err(STORAGE);
        }
        fs::remove_file(marker).map_err(|_| STORAGE)?;
    }
    Ok(())
}

pub fn clear(dir: &Path) -> Result<()> {
    retire_legacy(dir)?;
    for file in ["vault", "vault.key"] {
        let path = dir.join(file);
        if path.try_exists().map_err(|_| STORAGE)? {
            fs::remove_file(path).map_err(|_| STORAGE)?
        }
    }
    Ok(())
}
pub fn legacy(_dir: &Path) -> Result<Option<Login>> {
    #[cfg(all(target_vendor = "apple", not(feature = "test-vault")))]
    if _dir.join("linked").exists() {
        let bytes = security_framework::passwords::get_generic_password(
            "io.mistystep.cantrip.account.v1",
            "device",
        )
        .map_err(|_| STORAGE)?;
        let old: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
        let mut l = Login::new(crate::string(&old["id"])?.into())?;
        l.token = crate::string(&old["token"])?.into();
        parse(&l.token)?;
        l.roots.push(
            decode(crate::string(&old["root"])?)?
                .try_into()
                .map_err(|_| BAD)?,
        );
        l.migrating = true;
        return Ok(Some(l));
    }
    Ok(None)
}
