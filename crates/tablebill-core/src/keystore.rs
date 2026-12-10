//! Where the database encryption key lives.
//!
//! The key is a random 256-bit value. It is kept in the operating system's
//! secure store (Windows Credential Manager, macOS Keychain, Linux Secret
//! Service) so copying the data folder alone does not reveal any data.
//! If no secure store is available (some Linux set-ups), it falls back to a
//! key file readable only by the current user, and the app shows a warning.
//!
//! The same key is shown to the owner once as the **recovery key**. It is
//! needed to open backups on a new computer.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{security, Error, Result};

const SERVICE: &str = "TableBill";

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KeyLocation {
    /// Operating-system secure store.
    Keychain,
    /// Fallback key file in the data folder.
    File,
}

fn account(data_dir: &Path) -> String {
    let canon = data_dir
        .canonicalize()
        .unwrap_or_else(|_| data_dir.to_path_buf());
    format!(
        "database-key-{}",
        &security::sha256_hex(&canon.to_string_lossy())[..16]
    )
}

fn key_file(data_dir: &Path) -> PathBuf {
    data_dir.join("database.key")
}

fn keychain_get(data_dir: &Path) -> Option<String> {
    if std::env::var_os("TABLEBILL_NO_KEYCHAIN").is_some() {
        return None;
    }
    keyring::Entry::new(SERVICE, &account(data_dir))
        .ok()?
        .get_password()
        .ok()
}

fn keychain_set(data_dir: &Path, key: &str) -> bool {
    if std::env::var_os("TABLEBILL_NO_KEYCHAIN").is_some() {
        return false;
    }
    let Ok(entry) = keyring::Entry::new(SERVICE, &account(data_dir)) else {
        return false;
    };
    if entry.set_password(key).is_err() {
        return false;
    }
    // Read back to be sure the store really works.
    entry.get_password().ok().as_deref() == Some(key)
}

fn write_private(path: &Path, contents: &str) -> Result<()> {
    fs::write(path, contents)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// Find the existing key. `None` means it must be created or recovered.
pub fn load(data_dir: &Path) -> Option<(String, KeyLocation)> {
    if let Some(k) = keychain_get(data_dir) {
        return Some((k, KeyLocation::Keychain));
    }
    let f = key_file(data_dir);
    fs::read_to_string(&f)
        .ok()
        .map(|k| (k.trim().to_string(), KeyLocation::File))
}

/// Save a key (new, or typed in from a recovery key).
pub fn store(data_dir: &Path, key: &str) -> Result<KeyLocation> {
    if keychain_set(data_dir, key) {
        // Remove any old fallback file now that the secure store has it.
        let _ = fs::remove_file(key_file(data_dir));
        return Ok(KeyLocation::Keychain);
    }
    write_private(&key_file(data_dir), key)?;
    Ok(KeyLocation::File)
}

/// Forget the key kept for a data folder (after the data moved elsewhere).
pub fn forget(data_dir: &Path) {
    if std::env::var_os("TABLEBILL_NO_KEYCHAIN").is_none() {
        if let Ok(e) = keyring::Entry::new(SERVICE, &account(data_dir)) {
            let _ = e.delete_credential();
        }
    }
    let _ = fs::remove_file(key_file(data_dir));
}

pub fn generate() -> String {
    security::random_hex(32)
}

/// Format a key for people: 8 groups of 8 characters.
pub fn to_recovery_key(key: &str) -> String {
    key.as_bytes()
        .chunks(8)
        .map(|c| std::str::from_utf8(c).unwrap_or("").to_uppercase())
        .collect::<Vec<_>>()
        .join("-")
}

/// Accepts a recovery key typed with or without dashes / spaces.
pub fn from_recovery_key(s: &str) -> Result<String> {
    let k: String = s
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect::<String>()
        .to_lowercase();
    if k.len() != 64 {
        return Err(Error::invalid(
            "A recovery key has 64 letters and numbers (0-9, A-F)",
        ));
    }
    Ok(k)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_round_trip() {
        let k = generate();
        let r = to_recovery_key(&k);
        assert_eq!(r.len(), 64 + 7);
        assert_eq!(from_recovery_key(&r).unwrap(), k);
        assert!(from_recovery_key("abc").is_err());
    }
}
