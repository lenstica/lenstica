//! Lenstica's own state files (`~/.local/state/lenstica/`): JSON, written
//! whole, never backed up, and set aside rather than overwritten when broken.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{read_optional, write_state};
use crate::system;

/// Run a read-modify-write of Lenstica's state files with no other writer
/// active: lenses record from parallel threads, and the menu bar app and a
/// CLI run may write at the same moment.
pub fn with_state_lock<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    system::exclusive("state", f)
}

/// One of Lenstica's own state files: `Ok(None)` when there is none yet.
/// One that can't be read or parsed (a hand edit, a disk error) is an `Err`,
/// and is moved aside to `<name>.corrupt` first, so the next save can't
/// silently replace what may still be recovered from it.
pub fn read_state<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let Some(text) = read_optional(path)? else {
        return Ok(None);
    };
    match serde_json::from_str(&text) {
        Ok(value) => Ok(Some(value)),
        Err(e) => {
            let mut aside = path.as_os_str().to_os_string();
            aside.push(".corrupt");
            let _ = fs::rename(path, &aside);
            Err(e).with_context(|| format!("cannot parse {}", path.display()))
        }
    }
}

/// [`read_state`], starting over (and saying why) when the file is broken.
pub fn read_state_or_default<T: DeserializeOwned + Default>(path: &Path) -> T {
    read_state(path)
        .unwrap_or_else(|e| {
            eprintln!("lenstica: {e:#}; starting over");
            None
        })
        .unwrap_or_default()
}

/// Save `value` as one of Lenstica's state files.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    write_state(path, &serde_json::to_string(value)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_state_file_is_set_aside_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("lenstica-state-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("seen.json");
        assert!(read_state::<Vec<String>>(&path).unwrap().is_none());

        fs::write(&path, r#"["a"]"#).unwrap();
        assert_eq!(
            read_state::<Vec<String>>(&path).unwrap(),
            Some(vec!["a".to_string()])
        );

        fs::write(&path, "{ not json").unwrap();
        assert!(read_state::<Vec<String>>(&path).is_err());
        assert!(!path.exists());
        assert_eq!(
            fs::read_to_string(dir.join("seen.json.corrupt")).unwrap(),
            "{ not json"
        );
        assert!(read_state_or_default::<Vec<String>>(&path).is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }
}
