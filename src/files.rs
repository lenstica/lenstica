//! Minimal, format-preserving edits of the config files Lenstica writes
//! directly (TOML via `toml_edit`, top-level YAML scalars), plus readers for
//! the formats it only scans (INI-style `.npmrc` / `pip.conf`).

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use toml_edit::{DocumentMut, InlineTable, Item, Table, TableLike, Value};

use crate::duration::unquote;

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

/// Run a read-modify-write of Lenstica's state files with no other writer
/// active: lenses record from parallel threads, and the menu bar app and a
/// CLI run may write at the same moment.
pub fn with_state_lock<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    static THREADS: Mutex<()> = Mutex::new(());
    let _thread = THREADS.lock().unwrap_or_else(PoisonError::into_inner);
    let _process = crate::system::wait_named_lock("state")?;
    f()
}

/// Parse a JSON file; `None` when it is missing, unreadable or malformed.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let text = read_optional(path).ok().flatten()?;
    serde_json::from_str(&text).ok()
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

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".lenstica-backup");
    path.with_file_name(name)
}

/// Write via a temp file and rename. The first time Lenstica touches a file,
/// the original is kept next to it as `<name>.lenstica-backup` (empty when
/// there was no file, so a later write never backs up Lenstica's own text).
/// A symlinked file (dotfile managers) is written through the link, and the
/// file keeps its permissions: some of these files hold registry tokens.
pub fn write_atomic(path: &Path, contents: &str) -> Result<()> {
    let is_link = fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    let target = if is_link {
        fs::canonicalize(path).with_context(|| format!("cannot follow {}", path.display()))?
    } else {
        path.to_path_buf()
    };
    let path = target.as_path();
    let backup = backup_path(path);
    // Before the rename to Lenstica, backups were `<name>.cooldown-backup`;
    // one of those already holds the original.
    let mut old = path.file_name().unwrap_or_default().to_os_string();
    old.push(".cooldown-backup");
    let backed_up = backup.exists() || path.with_file_name(old).exists();
    if !backed_up {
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
    use std::io::Write;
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

// ---- JSON with comments ------------------------------------------------------

/// JSON with comments and trailing commas (`bun.lock`, VS Code and opencode
/// settings) as plain JSON.
pub fn jsonc_to_json(src: &str) -> String {
    strip_trailing_commas(&strip_json_comments(src))
}

fn strip_json_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let (mut in_string, mut escaped) = (false, false);
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => while chars.next_if(|&n| n != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut prev = '\0';
                for n in chars.by_ref() {
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
                out.push(' ');
            }
            _ => {
                in_string = c == '"';
                out.push(c);
            }
        }
    }
    out
}

fn strip_trailing_commas(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let (mut in_string, mut escaped) = (false, false);
    for (i, &c) in chars.iter().enumerate() {
        if in_string {
            out.push(c);
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        if c == '"' {
            in_string = true;
        } else if c == ',' {
            let next = chars[i + 1..].iter().find(|n| !n.is_whitespace());
            if matches!(next, Some('}' | ']')) {
                continue;
            }
        }
        out.push(c);
    }
    out
}

// ---- TOML -------------------------------------------------------------------

pub fn toml_get(src: &str, keys: &[&str]) -> Result<Option<String>> {
    let doc: DocumentMut = src.parse().context("invalid TOML")?;
    let mut item: &Item = doc.as_item();
    for key in keys {
        match item.get(key) {
            Some(next) => item = next,
            None => return Ok(None),
        }
    }
    Ok(match item.as_value() {
        Some(Value::String(s)) => Some(s.value().clone()),
        Some(other) => {
            // Without its decor: `604800 # 7 days` is the number alone.
            let mut bare = other.clone();
            bare.decor_mut().clear();
            Some(bare.to_string())
        }
        None => None,
    })
}

/// Set `keys` to `value`, creating tables as needed. A comment on a replaced
/// value described the old value and goes with it, as in [`yaml_set_top`].
pub fn toml_set(src: &str, keys: &[&str], value: Value) -> Result<String> {
    let (last, tables) = keys.split_last().expect("at least one key");
    let mut doc: DocumentMut = src.parse().context("invalid TOML")?;
    let table = toml_table_at(doc.as_item_mut(), tables)?;
    match table.get_mut(last) {
        // Replacing only the value keeps the key, and the comment lines above it.
        Some(existing) => *existing = Item::Value(value),
        None => {
            table.insert(last, Item::Value(value));
        }
    }
    Ok(doc.to_string())
}

/// The table at `keys` under `item`, created where missing: a `[table]`, or
/// an inline table inside an inline one (`install = { ... }`).
pub fn toml_table_at<'a>(mut item: &'a mut Item, keys: &[&str]) -> Result<&'a mut dyn TableLike> {
    for key in keys {
        let inline = item.as_inline_table().is_some();
        let table = item
            .as_table_like_mut()
            .with_context(|| format!("`{key}`'s parent is not a table; edit it by hand"))?;
        if !table.contains_key(key) {
            let new = if inline {
                Item::Value(Value::InlineTable(InlineTable::new()))
            } else {
                Item::Table(Table::new())
            };
            table.insert(key, new);
        }
        item = table.get_mut(key).expect("just inserted");
    }
    item.as_table_like_mut().with_context(|| {
        format!(
            "`{}` exists but is not a table; edit it by hand",
            keys.join(".")
        )
    })
}

// ---- YAML (top-level scalar keys only) --------------------------------------

fn yaml_key_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(key).or_else(|| {
        ['"', '\''].into_iter().find_map(|q| {
            line.strip_prefix(q)
                .and_then(|l| l.strip_prefix(key))
                .and_then(|l| l.strip_prefix(q))
        })
    })?;
    rest.trim_start().strip_prefix(':')
}

fn strip_yaml_comment(value: &str) -> &str {
    let v = value.trim();
    if v.starts_with('"') || v.starts_with('\'') {
        let quote = v.as_bytes()[0] as char;
        return match v[1..].find(quote) {
            Some(end) => &v[..end + 2],
            None => v,
        };
    }
    match v.find(" #") {
        Some(i) => v[..i].trim_end(),
        None if v.starts_with('#') => "",
        None => v,
    }
}

pub fn yaml_get_top(src: &str, key: &str) -> Option<String> {
    src.lines()
        .filter_map(|line| yaml_key_value(line, key))
        .map(|v| unquote(strip_yaml_comment(v)).to_string())
        .next_back()
        .filter(|v| !v.is_empty() && v != "null" && v != "~")
}

/// Replace (or append) `key: value` at the top level, dropping any indented
/// block that belonged to a previous value of the key. A comment on the
/// replaced line described the old value and goes with it; the file's line
/// endings stay.
pub fn yaml_set_top(src: &str, key: &str, value: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut replaced = false;
    let mut skipping_block = false;
    for line in src.lines() {
        if skipping_block {
            if line.starts_with(' ') || line.starts_with('\t') {
                continue;
            }
            skipping_block = false;
        }
        if yaml_key_value(line, key).is_some() {
            if !replaced {
                out.push(format!("{key}: {value}"));
                replaced = true;
            }
            skipping_block = true;
            continue;
        }
        out.push(line.to_string());
    }
    if !replaced {
        while out.last().is_some_and(|l| l.trim().is_empty()) {
            out.pop();
        }
        out.push(format!("{key}: {value}"));
    }
    let newline = if src.contains("\r\n") { "\r\n" } else { "\n" };
    let mut text = out.join(newline);
    text.push_str(newline);
    text
}

// ---- INI (`.npmrc`, `pip.conf`) ---------------------------------------------

/// Last value of `key` in `section` (`None` = keys outside any section).
pub fn ini_get(src: &str, section: Option<&str>, key: &str) -> Option<String> {
    let mut current: Option<String> = None;
    let mut found = None;
    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = Some(name.trim().to_ascii_lowercase());
            continue;
        }
        if current.as_deref() != section {
            continue;
        }
        let Some((k, v)) = line.split_once(['=', ':']) else {
            continue;
        };
        if k.trim() == key {
            found = Some(unquote(v).to_string());
        }
    }
    found.filter(|v| !v.is_empty())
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

    #[test]
    fn edits_keep_comments_inline_tables_and_line_endings() {
        let src = "[install]\nminimumReleaseAge = 604800 # 7 days\n";
        assert_eq!(
            toml_get(src, &["install", "minimumReleaseAge"]).unwrap(),
            Some("604800".to_string())
        );
        let out = toml_set(
            src,
            &["install", "minimumReleaseAge"],
            Value::from(1_209_600),
        )
        .unwrap();
        assert_eq!(out, "[install]\nminimumReleaseAge = 1209600\n");
        let inline = "install = { registry = \"x\" }\n";
        let out = toml_set(inline, &["install", "minimumReleaseAge"], Value::from(1)).unwrap();
        assert_eq!(
            toml_get(&out, &["install", "minimumReleaseAge"]).unwrap(),
            Some("1".to_string())
        );
        assert_eq!(
            yaml_set_top(
                "a: 1\r\n'enableScripts': true\r\n",
                "enableScripts",
                "false"
            ),
            "a: 1\r\nenableScripts: false\r\n"
        );
    }

    #[test]
    fn jsonc_becomes_json() {
        assert_eq!(jsonc_to_json("{\"a\": \"x,}\",}"), "{\"a\": \"x,}\"}");
        let src = "{\n  // servers\n  \"url\": \"http://x//y\", /* old */\n  \"b\": [1,],\n}";
        let v: serde_json::Value = serde_json::from_str(&jsonc_to_json(src)).unwrap();
        assert_eq!(v["url"], "http://x//y");
        assert_eq!(v["b"], serde_json::json!([1]));
    }

    #[test]
    fn toml_round_trip_keeps_comments() {
        let src = "# mine\n[install]\n# keep\nregistry = \"x\"\n";
        let out = toml_set(src, &["install", "minimumReleaseAge"], Value::from(604800)).unwrap();
        assert!(out.contains("# mine") && out.contains("# keep"));
        assert_eq!(
            toml_get(&out, &["install", "minimumReleaseAge"])
                .unwrap()
                .as_deref(),
            Some("604800")
        );
        let top = toml_set("", &["exclude-newer"], Value::from("7 days")).unwrap();
        assert_eq!(top.trim(), "exclude-newer = \"7 days\"");
        assert_eq!(
            toml_get(&top, &["exclude-newer"]).unwrap().as_deref(),
            Some("7 days")
        );
        assert!(toml_set("install = 3\n", &["install", "x"], Value::from(1)).is_err());
        // Found by `toml_set_is_idempotent_and_reads_back`: the comment lines
        // above a replaced setting are the user's and stay.
        assert_eq!(
            toml_set(
                "# top\n\n[a]\n# note\nx = 1 # old\ny = 2\n",
                &["a", "x"],
                Value::from(5)
            )
            .unwrap(),
            "# top\n\n[a]\n# note\nx = 5\ny = 2\n"
        );
    }

    #[test]
    fn yaml_top_level_scalars() {
        let src = "nodeLinker: node-modules\nnpmMinimalAgeGate: 1440 # one day\nplugins:\n  - a\n";
        assert_eq!(
            yaml_get_top(src, "npmMinimalAgeGate").as_deref(),
            Some("1440")
        );
        let out = yaml_set_top(src, "npmMinimalAgeGate", "10080");
        assert_eq!(
            out,
            "nodeLinker: node-modules\nnpmMinimalAgeGate: 10080\nplugins:\n  - a\n"
        );
        let appended = yaml_set_top("a: 1\n\n", "npmMinimalAgeGate", "10080");
        assert_eq!(appended, "a: 1\nnpmMinimalAgeGate: 10080\n");
        // An indented key belongs to another mapping and is not ours.
        assert_eq!(
            yaml_get_top("x:\n  npmMinimalAgeGate: 1\n", "npmMinimalAgeGate"),
            None
        );
        assert_eq!(
            yaml_get_top("minimumReleaseAge: \"7d\"\n", "minimumReleaseAge").as_deref(),
            Some("7d")
        );
    }

    #[test]
    fn ini_sections() {
        let npmrc = "registry=https://x\nmin-release-age = 3\n";
        assert_eq!(
            ini_get(npmrc, None, "min-release-age").as_deref(),
            Some("3")
        );
        let pip = "[global]\ntimeout = 5\n[install]\nuploaded-prior-to = P2D\n";
        assert_eq!(
            ini_get(pip, Some("install"), "uploaded-prior-to").as_deref(),
            Some("P2D")
        );
        assert_eq!(ini_get(pip, Some("global"), "uploaded-prior-to"), None);
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        /// Lines of a `.yarnrc.yml` or `pnpm-workspace.yaml`: settings, lists,
        /// nested maps, comments, blank lines, Windows line endings.
        fn yaml(key: &'static str) -> impl Strategy<Value = String> {
            let line = prop_oneof![
                "[a-zA-Z]{1,12}: [a-z0-9\"']{0,10}( # [a-z ]{0,10})?",
                "  - [a-z]{1,8}",
                "  [a-zA-Z]{1,8}: [0-9]{1,4}",
                "# [a-z ]{0,20}",
                Just(String::new()),
                "[0-9]{1,6}( # [a-z ]{0,10})?".prop_map(move |v| format!("{key}: {v}")),
                "[0-9]{1,6}".prop_map(move |v| format!("\"{key}\": {v}")),
                Just(format!("{key}:")),
                Just(format!("  {key}: 5")),
            ];
            (
                prop::collection::vec(line, 0..10),
                any::<bool>(),
                any::<bool>(),
            )
                .prop_map(|(lines, crlf, last)| {
                    let newline = if crlf { "\r\n" } else { "\n" };
                    let mut text = lines.join(newline);
                    if last {
                        text.push_str(newline);
                    }
                    text
                })
        }

        proptest! {
            /// Setting a value twice is setting it once, and it reads back.
            #[test]
            fn yaml_set_is_idempotent_and_reads_back(src in yaml("npmMinimalAgeGate"), value in "[0-9]{1,7}") {
                let key = "npmMinimalAgeGate";
                let once = yaml_set_top(&src, key, &value);
                prop_assert_eq!(yaml_set_top(&once, key, &value), once.clone());
                prop_assert_eq!(yaml_get_top(&once, key), Some(value));
                // One top-level line holds it, and the line endings stay.
                prop_assert_eq!(once.lines().filter(|l| yaml_key_value(l, key).is_some()).count(), 1);
                prop_assert_eq!(once.contains("\r\n"), src.contains("\r\n"));
                // Every other top-level setting is kept.
                for line in src.lines() {
                    if !line.starts_with([' ', '\t']) && yaml_key_value(line, key).is_none() && !line.trim().is_empty() {
                        prop_assert!(once.lines().any(|l| l == line), "lost {:?}", line);
                    }
                }
            }

            /// The same for TOML files, and every other value survives.
            #[test]
            fn toml_set_is_idempotent_and_reads_back(
                other in prop::collection::btree_map("[a-z]{1,8}", "[a-z0-9]{0,8}", 0..4),
                section in prop::option::of("[a-z]{1,8}"),
                existing in prop::option::of(0i64..1_000_000),
                value in 0i64..100_000_000,
            ) {
                let mut src = String::from("# kept\n");
                for (k, v) in &other {
                    src.push_str(&format!("{k} = \"{v}\"\n"));
                }
                let keys: Vec<&str> = match &section {
                    Some(s) => vec![s.as_str(), "minimumReleaseAge"],
                    None => vec!["minimumReleaseAge"],
                };
                if let Some(old) = existing {
                    let table = keys[..keys.len() - 1].join(".");
                    if !table.is_empty() {
                        src.push_str(&format!("[{table}]\n"));
                    }
                    src.push_str(&format!("minimumReleaseAge = {old} # old\n"));
                }
                let Ok(once) = toml_set(&src, &keys, Value::from(value)) else {
                    // Only when the section's name is taken by a value.
                    prop_assert!(section.as_ref().is_some_and(|s| other.contains_key(s)));
                    return Ok(());
                };
                prop_assert_eq!(toml_set(&once, &keys, Value::from(value)).unwrap(), once.clone());
                prop_assert_eq!(toml_get(&once, &keys).unwrap(), Some(value.to_string()));
                // The comment stays where it was; in a file with nothing else,
                // toml_edit keeps it as the file's trailing text.
                if other.is_empty() && existing.is_none() {
                    prop_assert!(once.contains("# kept\n"));
                } else {
                    prop_assert!(once.starts_with("# kept\n"));
                }
                for (k, v) in &other {
                    prop_assert_eq!(toml_get(&once, &[k.as_str()]).unwrap(), Some(v.clone()));
                }
            }

            /// The last assignment of a key wins, in its own section only.
            #[test]
            fn ini_reads_the_last_value_in_its_section(
                values in prop::collection::vec(("[a-z]{1,3}", "[A-Za-z0-9]{1,8}", any::<bool>()), 1..12),
            ) {
                let mut src = String::new();
                let mut want: std::collections::BTreeMap<(bool, String), String> = Default::default();
                let mut in_install = false;
                for (key, value, install) in &values {
                    if *install != in_install {
                        src.push_str(if *install { "[install]\n" } else { "[other]\n" });
                        in_install = *install;
                    }
                    src.push_str(&format!("{key} = {value}\n"));
                    want.insert((*install, key.clone()), value.clone());
                }
                for ((install, key), value) in &want {
                    if *install {
                        prop_assert_eq!(ini_get(&src, Some("install"), key), Some(value.clone()));
                    }
                }
                // Keys before any section are top-level; here there are none
                // unless the first value came first.
                let top: Vec<&(String, String, bool)> = values.iter().take_while(|(_, _, i)| !*i).collect();
                for (key, ..) in &values {
                    let last_top = top.iter().rev().find(|(k, ..)| k == key).map(|(_, v, _)| v.clone());
                    prop_assert_eq!(ini_get(&src, None, key), last_top);
                }
            }

            /// Plain JSON is valid JSON with comments: reading it changes nothing,
            /// whatever its strings hold (`//`, `/*`, `,}` and escaped quotes).
            #[test]
            fn plain_json_passes_through_jsonc(value in json_value()) {
                for text in [serde_json::to_string(&value).unwrap(), serde_json::to_string_pretty(&value).unwrap()] {
                    let read: serde_json::Value = serde_json::from_str(&jsonc_to_json(&text)).unwrap();
                    prop_assert_eq!(&read, &value);
                }
            }

            /// Comments and trailing commas around values are dropped.
            #[test]
            fn comments_and_trailing_commas_are_dropped(
                entries in prop::collection::btree_map("[a-z]{1,6}", "[a-z/*, ]{0,8}", 1..5),
                comment in "[a-z ]{0,10}",
            ) {
                let mut text = String::from("{\n");
                for (k, v) in &entries {
                    text.push_str(&format!("  // {comment}\n  \"{k}\": \"{v}\", /* {comment} */\n"));
                }
                text.push('}');
                let read: serde_json::Value = serde_json::from_str(&jsonc_to_json(&text)).unwrap();
                let want: serde_json::Map<String, serde_json::Value> =
                    entries.into_iter().map(|(k, v)| (k, v.into())).collect();
                prop_assert_eq!(read, serde_json::Value::Object(want));
            }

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

        fn json_value() -> impl Strategy<Value = serde_json::Value> {
            let text = prop_oneof![
                any::<String>(),
                r#"[a-z/*,"\\}\] ]{0,12}"#.prop_map(String::from),
            ];
            let leaf = prop_oneof![
                Just(serde_json::Value::Null),
                any::<bool>().prop_map(serde_json::Value::from),
                any::<i64>().prop_map(serde_json::Value::from),
                text.prop_map(serde_json::Value::from),
            ];
            leaf.prop_recursive(3, 24, 4, |inner| {
                prop_oneof![
                    prop::collection::vec(inner.clone(), 0..4).prop_map(serde_json::Value::from),
                    prop::collection::btree_map(r#"[a-z/*,"]{0,6}"#, inner, 0..4)
                        .prop_map(|m| serde_json::Value::Object(m.into_iter().collect())),
                ]
            })
        }
    }
}
