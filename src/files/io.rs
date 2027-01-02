//! Reading and writing files safely: a missing file is not an error, and a
//! write goes to a temp file renamed into place, keeping the original as a
//! backup the first time Lenstica changes someone else's file.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;

/// A file's text; `None` when there is no file.
pub fn read_optional(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

/// A suffix no other thread or process uses at the same time, for temp names.
pub fn unique_suffix() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// Parse a JSON file; `None` when it is missing, unreadable or malformed.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let text = read_optional(path).ok().flatten()?;
    serde_json::from_str(&text).ok()
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".lenstica-backup");
    path.with_file_name(name)
}

/// Before the rename to Lenstica, backups were `<name>.cooldown-backup`; one
/// of those already holds the original.
fn old_backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".cooldown-backup");
    path.with_file_name(name)
}

/// The file `path` is, when it is a link to one.
fn follow(path: &Path) -> Result<PathBuf> {
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        fs::canonicalize(path).with_context(|| format!("cannot follow {}", path.display()))
    } else {
        Ok(path.to_path_buf())
    }
}

/// Where `path` really is, every link on the way followed, so that it can be
/// told later whether it is still the same file.
pub fn resolve(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() {
        bail!("{} is not a full path", path.display());
    }
    // A file that isn't there yet is in the nearest folder that is.
    let mut missing = Vec::new();
    let mut at = path;
    let mut real = loop {
        match fs::canonicalize(at) {
            Ok(real) => break plain(real),
            Err(e) if e.kind() == ErrorKind::NotFound && fs::symlink_metadata(at).is_err() => {
                let (Some(name), Some(parent)) = (at.file_name(), at.parent()) else {
                    return Err(e).with_context(|| format!("cannot find {}", path.display()));
                };
                missing.push(name);
                at = parent;
            }
            Err(e) => {
                return Err(e).with_context(|| format!("cannot follow {}", path.display()));
            }
        }
    };
    real.extend(missing.into_iter().rev());
    Ok(real)
}

/// `C:\x` for the `\\?\C:\x` Windows gives, as people write it.
fn plain(path: PathBuf) -> PathBuf {
    let short = path
        .to_str()
        .and_then(|p| p.strip_prefix(r"\\?\"))
        .filter(|p| p.as_bytes().get(1) == Some(&b':'))
        .map(PathBuf::from);
    short.unwrap_or(path)
}

/// What a file held before Lenstica first wrote it, empty when there was none;
/// `None` when it has no backup.
pub fn read_backup(path: &Path) -> Result<Option<String>> {
    read_optional(&backup_path(&follow(path)?))
}

/// Write `path` with Lenstica's changes taken out, as it is now: no backup is
/// made, and the one there is goes once it is the same as the file.
pub fn replace(path: &Path, contents: &str) -> Result<()> {
    rewrite(path, contents)?;
    drop_backup(path, contents);
    Ok(())
}

/// Write `path` without keeping a backup: it may hold a token, and a copy next
/// to it could end up somewhere it is not expected.
pub fn rewrite(path: &Path, contents: &str) -> Result<()> {
    let permissions = fs::metadata(path).ok().map(|m| m.permissions());
    write_with(path, contents, permissions)
}

/// Remove a file that was not there before Lenstica made it.
pub fn remove(path: &Path) -> Result<()> {
    fs::remove_file(path).with_context(|| format!("cannot remove {}", path.display()))?;
    drop_backup(path, "");
    Ok(())
}

fn drop_backup(path: &Path, contents: &str) {
    let backup = backup_path(path);
    if read_optional(&backup).is_ok_and(|b| b.as_deref() == Some(contents)) {
        // Left behind, it is only a copy of the file.
        let _ = fs::remove_file(backup);
    }
}

/// Write via a temp file and rename. The first time Lenstica touches a file,
/// the original is kept next to it as `<name>.lenstica-backup` (empty when
/// there was no file, so a later write never backs up Lenstica's own text).
/// A symlinked file (dotfile managers) is written through the link, and the
/// file keeps its permissions: some of these files hold registry tokens.
pub fn write_atomic(path: &Path, contents: &str) -> Result<()> {
    let target = follow(path)?;
    let path = target.as_path();
    let backup = backup_path(path);
    if !backup.exists() && !old_backup_path(path).exists() {
        if path.exists() {
            fs::copy(path, &backup)
                .with_context(|| format!("cannot back up {}", path.display()))?;
        } else {
            write_state(&backup, "")?;
        }
    }
    let permissions = fs::metadata(path).ok().map(|m| m.permissions());
    write_with(path, contents, permissions)
}

/// Write via a temp file and rename, without a backup: for Lenstica's own state.
pub fn write_state(path: &Path, contents: &str) -> Result<()> {
    write_with(path, contents, None)
}

fn write_with(path: &Path, contents: &str, permissions: Option<fs::Permissions>) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    // Unique per writer, so two threads or processes writing the same file
    // never truncate each other's temp file mid-rename.
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(format!(".{}.lenstica-tmp", unique_suffix()));
    let tmp = path.with_file_name(tmp_name);
    let written = write_temp(&tmp, contents, permissions).and_then(|()| {
        fs::rename(&tmp, path).with_context(|| format!("cannot replace {}", path.display()))
    });
    // A temp file left behind could hold a token (an .npmrc's): never leave one.
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// The new contents in `tmp`: readable only by you from the start (the file
/// may hold a token, and the original's permissions are set only once it's
/// written), then flushed to disk, so a crash can't leave an empty file.
fn write_temp(tmp: &Path, contents: &str, permissions: Option<fs::Permissions>) -> Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(tmp)
        .with_context(|| format!("cannot write {}", tmp.display()))?;
    file.write_all(contents.as_bytes())
        .and_then(|()| file.sync_all())
        .with_context(|| format!("cannot write {}", tmp.display()))?;
    if let Some(p) = permissions {
        fs::set_permissions(tmp, p)
            .with_context(|| format!("cannot set permissions on {}", tmp.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// Lenstica's own writes keep a backup of the original exactly once.
        #[test]
        fn the_first_write_backs_up_the_original(original in any::<String>(), edits in prop::collection::vec(any::<String>(), 1..4)) {
            let dir = std::env::temp_dir().join(format!("lenstica-files-prop-{}", unique_suffix()));
            let path = dir.join("config.toml");
            fs::create_dir_all(&dir).unwrap();
            fs::write(&path, &original).unwrap();
            for edit in &edits {
                write_atomic(&path, edit).unwrap();
            }
            let backup = fs::read_to_string(backup_path(&path)).unwrap();
            let now = fs::read_to_string(&path).unwrap();
            let leftovers = fs::read_dir(&dir).unwrap().count();
            fs::remove_dir_all(&dir).unwrap();
            prop_assert_eq!(backup, original);
            prop_assert_eq!(&now, edits.last().unwrap());
            // No temp file is left behind.
            prop_assert_eq!(leftovers, 2);
        }
    }
}
