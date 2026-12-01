//! Small helpers: reading files, locations, lists, INI and JSON, dates.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use chrono::{DateTime, NaiveDateTime, Utc};
use lenstica_lens::{Location, tilde};
use serde_json::Value;

/// The most read of one file: credential files are small, and a history file
/// bigger than this is read from its end, where the recent commands are.
const MAX_READ: u64 = 4 * 1024 * 1024;

/// A regular file's text, at most its last [`MAX_READ`] bytes; none for a
/// FIFO, a device or a folder, which could block or be endless.
pub(crate) fn read(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    if meta.len() > MAX_READ {
        file.seek(SeekFrom::End(-(MAX_READ as i64))).ok()?;
    }
    let mut bytes = Vec::new();
    file.take(MAX_READ).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub(crate) fn at(path: &Path) -> Location {
    Location::file(tilde(path), path)
}

pub(crate) fn env_path(var: &str, default: PathBuf) -> PathBuf {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map_or(default, PathBuf::from)
}

// ---- value classification (in memory only) -------------------------------------

pub(crate) fn list(names: &BTreeSet<String>, max: usize) -> String {
    let shown: Vec<&str> = names.iter().take(max).map(String::as_str).collect();
    match names.len().saturating_sub(max) {
        0 => shown.join(", "),
        more => format!("{}, and {more} more", shown.join(", ")),
    }
}

// ---- credential stores in the home directory ------------------------------------

pub(crate) fn ini_sections(src: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut sections: Vec<(String, Vec<(String, String)>)> = vec![(String::new(), Vec::new())];
    for line in src.lines().map(str::trim) {
        if line.starts_with('#') || line.starts_with(';') || line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            sections.push((name.trim().to_string(), Vec::new()));
        } else if let Some((k, v)) = line.split_once('=') {
            sections
                .last_mut()
                .expect("never empty")
                .1
                .push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    sections
}

pub(crate) fn parse_expiry(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|t| t.with_timezone(&Utc))
        .ok()
        .or_else(|| {
            NaiveDateTime::parse_from_str(raw.trim_end_matches("UTC"), "%Y-%m-%dT%H:%M:%S")
                .ok()
                .map(|n| n.and_utc())
        })
}

pub(crate) fn json_files(dir: &Path) -> Vec<(PathBuf, Value)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| Some((p.clone(), serde_json::from_str(&read(&p)?).ok()?)))
        .collect()
}

pub(crate) fn base64_decode(input: &str) -> Option<Vec<u8>> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for c in input
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
    {
        buf = (buf << 6) | ALPHABET.iter().position(|&a| a == c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}

/// A folder name, cut to 24 characters.
pub(crate) fn short(part: &str) -> String {
    cut(part, 24)
}

pub(crate) fn cut(part: &str, max: usize) -> String {
    if part.chars().count() <= max {
        part.to_string()
    } else {
        format!("{}…", part.chars().take(max - 4).collect::<String>())
    }
}

/// "private key" -> "Private key".
pub(crate) fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only regular files are read, and at most their last few megabytes.
    #[test]
    fn reads_are_bounded() {
        let dir = std::env::temp_dir().join(format!("lenstica-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read(&dir), None, "a folder isn't read");
        let big = dir.join("history");
        let mut text = "x".repeat(5 * 1024 * 1024);
        text.push_str("\nexport TOKEN=last");
        std::fs::write(&big, &text).unwrap();
        let got = read(&big).unwrap();
        assert!(got.len() <= 4 * 1024 * 1024 && got.ends_with("export TOKEN=last"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
