//! Agents' settings files, and finding a line in a file.

use std::path::Path;

use serde_json::Value;

use super::{Hit, Rule};
use crate::files;

/// Permission settings that let an injected instruction run unchallenged.
pub(crate) fn settings_hits(path: &Path, src: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if name.starts_with("settings") && path.parent().is_some_and(|p| p.ends_with(".claude")) {
        let Some(doc) = parse_jsonc(src) else {
            return hits;
        };
        if doc
            .pointer("/permissions/defaultMode")
            .and_then(Value::as_str)
            == Some("bypassPermissions")
        {
            hits.push(Hit {
                rule: Rule::PermissionsOff,
                line: line_of(src, "defaultMode"),
                note: "permissions.defaultMode = bypassPermissions".to_string(),
            });
        }
        let allow: Vec<&str> = doc
            .pointer("/permissions/allow")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if let Some(any) = allow
            .iter()
            .find(|a| matches!(**a, "Bash" | "Bash(*)" | "Bash(*:*)"))
        {
            hits.push(Hit {
                rule: Rule::PermissionsOff,
                line: line_of_key(src, any),
                note: format!("permissions.allow includes {any}"),
            });
        }
        if doc
            .get("enableAllProjectMcpServers")
            .and_then(Value::as_bool)
            == Some(true)
        {
            hits.push(Hit {
                rule: Rule::AutoApproveMcp,
                line: line_of(src, "enableAllProjectMcpServers"),
                note: "enableAllProjectMcpServers = true".to_string(),
            });
        }
    }
    if name == "config.toml" && path.parent().is_some_and(|p| p.ends_with(".codex")) {
        let Ok(doc) = toml::from_str::<toml::Table>(src) else {
            return hits;
        };
        let get = |k: &str| doc.get(k).and_then(toml::Value::as_str).unwrap_or_default();
        if get("approval_policy") == "never" && get("sandbox_mode") == "danger-full-access" {
            hits.push(Hit {
                rule: Rule::PermissionsOff,
                line: line_of(src, "approval_policy"),
                note: "approval_policy = never, sandbox_mode = danger-full-access".to_string(),
            });
        }
    }
    hits
}

/// The 1-based line of byte offset `at`.
pub(crate) fn line_at(src: &str, at: usize) -> u32 {
    src[..at].matches('\n').count() as u32 + 1
}

pub(crate) fn line_of(src: &str, needle: &str) -> u32 {
    src.find(needle).map_or(1, |i| line_at(src, i))
}

/// The line of a JSON key or string value: its quoted form, so a bare word
/// elsewhere ("github" in a URL) does not match first.
pub(crate) fn line_of_key(src: &str, key: &str) -> u32 {
    src.find(&format!("\"{key}\""))
        .or_else(|| src.find(key))
        .map_or(1, |i| line_at(src, i))
}

/// Config JSON, which agents often write with comments and trailing commas.
pub(crate) fn parse_jsonc(src: &str) -> Option<Value> {
    serde_json::from_str(src)
        .or_else(|_| serde_json::from_str(&files::jsonc_to_json(src)))
        .ok()
}
