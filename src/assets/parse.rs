//! Small readers the kinds share: days, sizes, folders, INI and JSON.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use serde_json::Value;

/// `2026-10-01`, the day a file or folder last changed. Archives often keep
/// a placeholder time (1980, 1970): that says nothing, so it is left out.
pub(super) fn modified_day(path: &Path) -> Option<String> {
    let time = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    let since_2001 = time.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs() > 978_307_200;
    since_2001.then(|| day(time))
}

fn day(time: SystemTime) -> String {
    DateTime::<Utc>::from(time).format("%Y-%m-%d").to_string()
}

/// `2026-10-01` from milliseconds or seconds since 1970.
pub(super) fn day_from_epoch(n: i64) -> Option<String> {
    let secs = if n > 100_000_000_000 { n / 1000 } else { n };
    DateTime::<Utc>::from_timestamp(secs, 0).map(|t| t.format("%Y-%m-%d").to_string())
}

/// `4 GB`, `512 MB`.
pub(super) fn bytes(n: u64) -> String {
    const GB: u64 = 1 << 30;
    const MB: u64 = 1 << 20;
    if n >= GB {
        let g = n as f64 / GB as f64;
        if (g - g.round()).abs() < 0.05 {
            format!("{} GB", g.round() as u64)
        } else {
            format!("{g:.1} GB")
        }
    } else {
        format!("{} MB", n / MB)
    }
}

/// The folders directly inside `dir`, sorted; hidden ones left out.
pub(super) fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter(|e| e.path().is_dir())
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

pub(super) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The sections of an INI file (`~/.aws/config`, `.pypirc`, gcloud
/// configurations), in order, each with its `key = value` pairs. Keys outside
/// any section go in a section named "".
pub(super) fn ini_sections(src: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut out: Vec<(String, Vec<(String, String)>)> = vec![(String::new(), Vec::new())];
    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            out.push((name.trim().to_string(), Vec::new()));
            continue;
        }
        if let Some((k, v)) = line.split_once(['=', ':']) {
            let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
            out.last_mut()
                .expect("starts with one section")
                .1
                .push((k.trim().to_string(), v.to_string()));
        }
    }
    out.retain(|(name, pairs)| !name.is_empty() || !pairs.is_empty());
    out
}

pub(super) fn ini_value<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .rev()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
        .filter(|v| !v.is_empty())
}

/// A URL without a user name or password in it: `https://tok@host/x` -> `https://host/x`.
pub(super) fn without_credentials(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let end = rest.find('/').unwrap_or(rest.len());
    match rest[..end].rfind('@') {
        Some(at) => format!("{scheme}://{}", &rest[at + 1..]),
        None => url.to_string(),
    }
}

/// Each line of output that is a JSON object (`docker ps --format '{{json .}}'`,
/// `limactl list --format json`), or the items of one JSON array.
pub(super) fn json_items(text: &str) -> Vec<Value> {
    let trimmed = text.trim();
    if trimmed.starts_with('[') {
        return serde_json::from_str::<Vec<Value>>(trimmed).unwrap_or_default();
    }
    trimmed
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
        .filter(Value::is_object)
        .collect()
}

/// A JSON value as text: strings as they are, numbers written out.
fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// The first of several keys a tool may use for the same thing (`Name`, `name`).
pub(super) fn field(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| v.get(*k).and_then(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_never_stay_in_a_url() {
        assert_eq!(
            without_credentials("https://x-access-token:ghp_abc@github.com/o/r.git"),
            "https://github.com/o/r.git"
        );
        assert_eq!(
            without_credentials("git@github.com:o/r.git"),
            "git@github.com:o/r.git"
        );
        assert_eq!(
            without_credentials("https://github.com/o/r@v1"),
            "https://github.com/o/r@v1"
        );
    }

    #[test]
    fn ini_sections_in_order() {
        let s = ini_sections(
            "top = 1\n[default]\nregion = eu-west-1\n# c\n[profile prod]\nsso_account_id = \"123\"\n",
        );
        assert_eq!(s[0].0, "");
        assert_eq!(s[1].0, "default");
        assert_eq!(ini_value(&s[2].1, "sso_account_id"), Some("123"));
    }

    #[test]
    fn sizes_and_days() {
        assert_eq!(bytes(4 * (1 << 30)), "4 GB");
        assert_eq!(bytes(3 * (1 << 29)), "1.5 GB");
        assert_eq!(bytes(512 * (1 << 20)), "512 MB");
        assert_eq!(day_from_epoch(1_792_610_529).as_deref(), Some("2026-10-21"));
        assert_eq!(
            day_from_epoch(1_792_610_529_000).as_deref(),
            Some("2026-10-21")
        );
    }

    #[test]
    fn json_lines_or_array() {
        assert_eq!(json_items("{\"a\":1}\n{\"a\":2}\nnot json\n").len(), 2);
        assert_eq!(json_items("[{\"a\":1},{\"a\":2}]").len(), 2);
        assert!(json_items("").is_empty());
    }
}
