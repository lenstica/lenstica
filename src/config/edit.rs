//! Changing the settings file in place: comments and layout kept, one edit at
//! a time, and never an edit that would leave the file invalid.

use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, bail};
use toml_edit::{Array, DocumentMut, Item, TableLike, Value};

use super::{Config, MAX_DAYS, path, template};
use crate::managers::ManagerId;
use crate::{files, system};

/// Edits made by this process, so a reader can tell the file changed even
/// within the resolution of its modification time.
static EDITS: AtomicU64 = AtomicU64::new(0);

/// How many edits this process has made to the settings file.
#[cfg(feature = "tray")]
pub fn edits() -> u64 {
    EDITS.load(Ordering::SeqCst)
}

/// Edit the settings file in place (comments and layout kept), refusing any
/// edit that would leave it invalid.
pub fn update(edit: impl FnOnce(&mut DocumentMut) -> Result<()>) -> Result<()> {
    // One edit at a time, across the app's threads and any CLI command, so
    // two changes made together can't both start from the same file.
    system::exclusive("settings", || {
        // Edited as it would be read: created on first use, with any settings
        // added since it was written; and one that is already broken is
        // repaired by hand, not edited further.
        template::prepare_file()?;
        Config::load()?;
        let path = path();
        let src = files::read_optional(&path)?.unwrap_or_default();
        let mut doc: DocumentMut = src
            .parse()
            .with_context(|| format!("invalid TOML in {}", path.display()))?;
        edit(&mut doc)?;
        let text = doc.to_string();
        let cfg: Config =
            toml::from_str(&text).context("the change would make the settings invalid")?;
        cfg.validate()?;
        files::write_atomic(&path, &text)?;
        EDITS.fetch_add(1, Ordering::SeqCst);
        Ok(())
    })
}

/// The table at `keys`, created (as a normal `[table]`) where missing.
fn table_at<'a>(doc: &'a mut DocumentMut, keys: &[&str]) -> Result<&'a mut dyn TableLike> {
    files::toml_table_at(doc.as_item_mut(), keys)
}

/// Set one value: `set_value(&["monitor", "notify"], false.into())`.
pub fn set_value(keys: &[&str], value: Value) -> Result<()> {
    update(|doc| put(doc, keys, value))
}

/// Set several values in one edit: all of them, or none.
#[cfg(feature = "tray")]
pub fn set_values(values: Vec<(Vec<&str>, Value)>) -> Result<()> {
    update(|doc| {
        values
            .into_iter()
            .try_for_each(|(keys, value)| put(doc, &keys, value))
    })
}

fn put(doc: &mut DocumentMut, keys: &[&str], value: Value) -> Result<()> {
    let (last, tables) = keys.split_last().context("empty settings path")?;
    let table = table_at(doc, tables)?;
    match table.get_mut(last).and_then(Item::as_value_mut) {
        // Replace the value but keep its spacing and trailing comment; the key
        // (and the comment lines above it) stays untouched.
        Some(existing) => {
            let decor = existing.decor().clone();
            *existing = value;
            *existing.decor_mut() = decor;
        }
        None => {
            table.insert(last, Item::Value(value));
        }
    }
    Ok(())
}

/// The list settings the window adds to and removes from.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(feature = "tray"), allow(dead_code))] // only the window uses the others
pub enum ListSetting {
    /// `audit.ignore`: packages never to flag.
    AuditIgnore,
    /// `lenses.vulnerabilities.ignore_advisories`: advisories assessed and accepted.
    IgnoredAdvisories,
    /// `lenses.listening-ports.ignore`: programs and ports accepted on the network.
    PortsIgnore,
    /// `managers.disabled`: package managers left alone.
    DisabledManagers,
    /// `scan.exclude`: folders left out of every search.
    ScanExclude,
}

impl ListSetting {
    /// Where the list is in the file.
    pub fn keys(self) -> &'static [&'static str] {
        match self {
            Self::AuditIgnore => &["audit", "ignore"],
            Self::IgnoredAdvisories => &["lenses", "vulnerabilities", "ignore_advisories"],
            Self::PortsIgnore => &["lenses", crate::lenses::ports::ID, "ignore"],
            Self::DisabledManagers => &["managers", "disabled"],
            Self::ScanExclude => &["scan", "exclude"],
        }
    }

    /// Where the file doesn't have the list, write the one that counts then, so
    /// that changing one item changes only that.
    fn start(self, table: &mut dyn TableLike, key: &str) {
        if !table.contains_key(key) {
            let list: Array = match self {
                Self::DisabledManagers => Config::default()
                    .managers
                    .disabled
                    .into_iter()
                    .map(ManagerId::as_str)
                    .collect(),
                _ => Array::new(),
            };
            table.insert(key, toml_edit::value(list));
        }
    }
}

/// Add a string to a list setting unless it is already there; true if added.
pub fn add_to_list(list: ListSetting, item: &str) -> Result<bool> {
    let keys = list.keys();
    let (last, tables) = keys.split_last().context("empty settings path")?;
    let mut added = false;
    update(|doc| {
        let table = table_at(doc, tables)?;
        list.start(table, last);
        let array = table
            .get_mut(last)
            .and_then(Item::as_array_mut)
            .with_context(|| format!("`{}` is not a list", keys.join(".")))?;
        if !array.iter().any(|v| v.as_str() == Some(item)) {
            array.push(item);
            added = true;
        }
        Ok(())
    })?;
    Ok(added)
}

/// Remove every copy of a string from a list setting; true if any was there.
#[cfg(feature = "tray")]
pub fn remove_from_list(list: ListSetting, item: &str) -> Result<bool> {
    let (last, tables) = list.keys().split_last().context("empty settings path")?;
    let mut removed = false;
    update(|doc| {
        let table = table_at(doc, tables)?;
        list.start(table, last);
        if let Some(array) = table.get_mut(last).and_then(Item::as_array_mut) {
            let before = array.len();
            array.retain(|v| v.as_str() != Some(item));
            removed = array.len() != before;
        }
        Ok(())
    })?;
    Ok(removed)
}

/// Change `min_days` in place, keeping the file's comments and layout.
pub fn set_min_days(days: u32) -> Result<()> {
    if !(1..=MAX_DAYS).contains(&days) {
        bail!("days must be between 1 and {MAX_DAYS}");
    }
    set_value(&["min_days"], i64::from(days).into())
}

#[cfg(test)]
mod tests {
    use lenstica_lens::Severity;

    use super::*;
    use crate::config::path::set_path_override_for_test;
    use crate::config::prepare_file;

    #[test]
    fn edits_keep_comments_and_refuse_invalid_values() {
        let dir = std::env::temp_dir().join(format!("lenstica-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("lenstica.toml");
        set_path_override_for_test(&file);
        // No file yet, or none any more: still to be answered.
        assert!(!Config::load().unwrap().monitor.started);
        prepare_file().unwrap();
        assert!(!Config::load().unwrap().monitor.started);
        set_value(&["monitor", "alert_severity"], "high".into()).unwrap();
        #[cfg(feature = "tray")]
        lists();
        assert!(
            set_value(&["min_days"], 0.into()).is_err(),
            "min_days 0 must be refused"
        );
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("# Lowest severity that counts as a problem"));
        let cfg = Config::load().unwrap();
        assert_eq!(
            (cfg.monitor.alert_severity, cfg.min_days),
            (Severity::High, 7)
        );
        #[cfg(feature = "tray")]
        assert_eq!(
            cfg.lenses["vulnerabilities"]["ignore_advisories"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Lists grow and shrink by one entry, and refuse what the settings would.
    #[cfg(feature = "tray")]
    fn lists() {
        assert!(add_to_list(ListSetting::IgnoredAdvisories, "GHSA-x").unwrap());
        assert!(!add_to_list(ListSetting::IgnoredAdvisories, "GHSA-x").unwrap());
        assert!(add_to_list(ListSetting::DisabledManagers, "poetry").unwrap());
        assert!(remove_from_list(ListSetting::DisabledManagers, "poetry").unwrap());
        assert!(!remove_from_list(ListSetting::DisabledManagers, "poetry").unwrap());
        assert!(
            add_to_list(ListSetting::DisabledManagers, "nmp").is_err(),
            "an unknown package manager must be refused"
        );
    }
}
