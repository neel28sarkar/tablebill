//! Where the live data is kept.
//!
//! By default TableBill keeps its data in the standard place for each system
//! (`%APPDATA%\TableBill`, `~/Library/Application Support/TableBill`,
//! `~/.local/share/TableBill`). The owner can choose another folder (a D:
//! drive, an external disk). The choice is written to a small file in the
//! standard place, `data-location.json`, so TableBill finds the data on the
//! next start.
//!
//! If the chosen folder is missing (an external drive not plugged in),
//! TableBill does NOT quietly start with empty data: it says where it looked
//! and waits.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// The database file inside a data folder.
pub const DB_FILE: &str = "tablebill.db";
const POINTER_FILE: &str = "data-location.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Pointer {
    /// The chosen data folder.
    #[serde(default)]
    data_dir: Option<PathBuf>,
    /// Old copies to remove on the next start (files that were still open
    /// when the data moved).
    #[serde(default)]
    clean_up: Vec<PathBuf>,
}

/// The standard data folder for this system.
pub fn standard_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("TableBill")
}

fn pointer_path() -> PathBuf {
    standard_dir().join(POINTER_FILE)
}

fn read_pointer() -> Pointer {
    fs::read_to_string(pointer_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn write_pointer(p: &Pointer) -> Result<()> {
    let path = pointer_path();
    if p.data_dir.is_none() && p.clean_up.is_empty() {
        let _ = fs::remove_file(&path);
        return Ok(());
    }
    fs::create_dir_all(standard_dir())?;
    let tmp = path.with_extension("json.partial");
    fs::write(&tmp, serde_json::to_string_pretty(p)?)?;
    fs::rename(&tmp, &path)?;
    Ok(())
}

/// The folder the owner chose, if any.
pub fn chosen_dir() -> Option<PathBuf> {
    read_pointer().data_dir
}

/// The folder to open: the chosen one, or the standard one.
pub fn resolve() -> PathBuf {
    chosen_dir().unwrap_or_else(standard_dir)
}

/// Remember the chosen folder (`None` or the standard folder = standard).
pub fn set_chosen(dir: Option<&Path>) -> Result<()> {
    let mut p = read_pointer();
    p.data_dir = dir
        .filter(|d| !same_dir(d, &standard_dir()))
        .map(Path::to_path_buf);
    write_pointer(&p)
}

/// The data folder exists and has TableBill data in it.
pub fn has_data(dir: &Path) -> bool {
    dir.join(DB_FILE).is_file()
}

pub fn same_dir(a: &Path, b: &Path) -> bool {
    canonical(a) == canonical(b)
}

/// The real path, even for a folder that doesn't exist yet: the nearest
/// existing folder is resolved (/tmp → /private/tmp on a Mac, short 8.3
/// names on Windows) and the rest is added back.
pub fn canonical(p: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(c) = cur.canonicalize() {
            let mut out = c;
            for part in rest.iter().rev() {
                out.push(part);
            }
            return out;
        }
        match (cur.file_name().map(|n| n.to_os_string()), cur.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                cur = parent.to_path_buf();
            }
            _ => return p.to_path_buf(),
        }
    }
}

/// The database files of a data folder (with SQLite's side files).
pub fn data_files(dir: &Path) -> Vec<PathBuf> {
    ["", "-wal", "-shm", "-journal"]
        .iter()
        .map(|s| dir.join(format!("{DB_FILE}{s}")))
        .chain(std::iter::once(dir.join("database.key")))
        .collect()
}

/// Remove an old copy of the data after a move. Files still in use are
/// remembered and removed on the next start.
pub fn remove_old_copy(dir: &Path) {
    let mut left = Vec::new();
    for f in data_files(dir) {
        if f.exists() && fs::remove_file(&f).is_err() {
            left.push(f);
        }
    }
    let _ = fs::remove_dir_all(dir.join("practice"));
    if !left.is_empty() {
        let mut p = read_pointer();
        p.clean_up.extend(left);
        let _ = write_pointer(&p);
    }
}

/// On start: finish removing old copies left from a move.
pub fn finish_clean_up() {
    let mut p = read_pointer();
    if p.clean_up.is_empty() {
        return;
    }
    p.clean_up
        .retain(|f| f.exists() && fs::remove_file(f).is_err());
    let _ = write_pointer(&p);
}

/// Check a folder chosen for the live data.
pub fn check_new_dir(new_dir: &Path, current: &Path) -> Result<()> {
    if !new_dir.is_absolute() {
        return Err(Error::invalid("Choose a folder on this computer"));
    }
    if same_dir(new_dir, current) {
        return Err(Error::invalid("TableBill already keeps its data there"));
    }
    if canonical(new_dir).starts_with(canonical(current)) {
        return Err(Error::invalid(
            "Choose a folder outside the current data folder",
        ));
    }
    if has_data(new_dir) {
        return Err(Error::Conflict(
            "That folder already has TableBill data in it. Choose an empty folder, or restore from a backup instead"
                .into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_new_folder() {
        let base = std::env::temp_dir().join(format!("tb-loc-{}", std::process::id()));
        let cur = base.join("current");
        let new = base.join("new");
        fs::create_dir_all(&cur).unwrap();
        fs::create_dir_all(&new).unwrap();
        assert!(check_new_dir(&new, &cur).is_ok());
        assert!(check_new_dir(&cur, &cur).is_err());
        assert!(check_new_dir(&cur.join("inside"), &cur).is_err());
        assert!(check_new_dir(Path::new("relative/dir"), &cur).is_err());
        fs::write(new.join(DB_FILE), b"x").unwrap();
        assert!(check_new_dir(&new, &cur).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    /// A folder reached through a link (like /tmp → /private/tmp on a Mac)
    /// is still recognised as inside the current data folder.
    #[cfg(unix)]
    #[test]
    fn sees_through_links() {
        let base = std::env::temp_dir().join(format!("tb-link-{}", std::process::id()));
        let real = base.join("real");
        let cur = real.join("current");
        fs::create_dir_all(&cur).unwrap();
        std::os::unix::fs::symlink(&real, base.join("alias")).unwrap();
        let via_link = base.join("alias").join("current");
        assert!(check_new_dir(&via_link.join("inside"), &cur).is_err());
        assert!(check_new_dir(&cur.join("inside"), &via_link).is_err());
        assert!(same_dir(&via_link, &cur));
        assert!(check_new_dir(&base.join("alias").join("other"), &cur).is_ok());
        let _ = fs::remove_dir_all(&base);
    }
}
