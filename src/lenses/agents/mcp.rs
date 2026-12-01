//! MCP server configurations: unpinned packages, insecure addresses.

use std::path::Path;

use serde_json::Value;

use super::settings::{line_of_key, parse_jsonc};
use super::{Hit, Rule};

/// How a config file lists MCP servers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum McpFormat {
    /// `mcpServers` (Claude Code, Claude Desktop, Cursor, Gemini, Windsurf), also
    /// per project in `~/.claude.json`.
    McpServers,
    /// `servers` (VS Code).
    Servers,
    /// `mcp` with `command` arrays (opencode).
    Opencode,
    /// `[mcp_servers.<name>]` (Codex).
    CodexToml,
}

pub(crate) struct Server {
    pub(crate) name: String,
    pub(crate) command: String,
    pub(crate) args: Vec<String>,
    pub(crate) url: Option<String>,
}

/// The strings in a JSON array; empty for anything else.
pub(crate) fn json_strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The strings in a TOML array; empty for anything else.
pub(crate) fn toml_strings(v: Option<&toml::Value>) -> Vec<String> {
    v.and_then(toml::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(toml::Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn json_servers(map: &serde_json::Map<String, Value>, out: &mut Vec<Server>) {
    for (name, s) in map {
        let (command, mut args) = match s.get("command") {
            Some(Value::String(c)) => (c.clone(), Vec::new()),
            Some(Value::Array(_)) => {
                let mut all = json_strings(s.get("command"));
                if all.is_empty() {
                    continue;
                }
                let c = all.remove(0);
                (c, all)
            }
            _ => (String::new(), Vec::new()),
        };
        args.extend(json_strings(s.get("args")));
        let url = ["url", "serverUrl", "httpUrl"]
            .iter()
            .find_map(|k| s.get(*k).and_then(Value::as_str))
            .map(str::to_string);
        out.push(Server {
            name: name.clone(),
            command,
            args,
            url,
        });
    }
}

pub(crate) fn servers(src: &str, format: McpFormat) -> Vec<Server> {
    let mut out = Vec::new();
    match format {
        McpFormat::CodexToml => {
            let Ok(doc) = toml::from_str::<toml::Table>(src) else {
                return out;
            };
            if let Some(map) = doc.get("mcp_servers").and_then(toml::Value::as_table) {
                for (name, s) in map {
                    out.push(Server {
                        name: name.clone(),
                        command: s
                            .get("command")
                            .and_then(toml::Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        args: toml_strings(s.get("args")),
                        url: s
                            .get("url")
                            .and_then(toml::Value::as_str)
                            .map(str::to_string),
                    });
                }
            }
        }
        _ => {
            let Some(doc) = parse_jsonc(src) else {
                return out;
            };
            let key = match format {
                McpFormat::Servers => "servers",
                McpFormat::Opencode => "mcp",
                _ => "mcpServers",
            };
            if let Some(map) = doc.get(key).and_then(Value::as_object) {
                json_servers(map, &mut out);
            }
            // ~/.claude.json keeps servers added per project, too.
            if let Some(projects) = doc.get("projects").and_then(Value::as_object) {
                for p in projects.values() {
                    if let Some(map) = p.get("mcpServers").and_then(Value::as_object) {
                        json_servers(map, &mut out);
                    }
                }
            }
        }
    }
    out
}

/// The package a launcher fetches, if it is not pinned to one version.
pub(crate) fn unpinned_package(command: &str, args: &[String]) -> Option<String> {
    let base = Path::new(command)
        .file_name()?
        .to_string_lossy()
        .to_ascii_lowercase();
    let base = base.trim_end_matches(".cmd").trim_end_matches(".exe");
    let mut rest: Vec<&str> = args.iter().map(String::as_str).collect();
    let python = match base {
        "npx" | "bunx" | "pnpx" => false,
        "uvx" => true,
        "pnpm" | "yarn" | "bun" if matches!(rest.first(), Some(&("dlx" | "x"))) => {
            rest.remove(0);
            false
        }
        "uv" if rest.starts_with(&["tool", "run"]) => {
            rest.drain(..2);
            true
        }
        "pipx" if rest.first() == Some(&"run") => {
            rest.remove(0);
            true
        }
        _ => return None,
    };
    let mut package = None;
    let mut i = 0;
    while i < rest.len() {
        let a = rest[i];
        if matches!(a, "-p" | "--package" | "--from" | "--spec") {
            package = rest.get(i + 1).copied();
            break;
        }
        if let Some(v) = a
            .strip_prefix("--package=")
            .or_else(|| a.strip_prefix("--from="))
        {
            package = Some(v);
            break;
        }
        if !a.starts_with('-') {
            package = Some(a);
            break;
        }
        i += 1;
    }
    let package = package?;
    if package.starts_with('.')
        || package.starts_with('/')
        || package.contains("://")
        || package.starts_with("git+")
    {
        return None;
    }
    let starts_with_digit = |v: &str| v.starts_with(|c: char| c.is_ascii_digit());
    // npm scopes start with `@`, so the version separator is a later one.
    let at_version = package
        .get(1..)
        .and_then(|s| s.split_once('@'))
        .is_some_and(|(_, v)| starts_with_digit(v));
    // uv takes `pkg==1.2.3` and `pkg@1.2.3`; pipx only `==`.
    let pinned = if python {
        package
            .split_once("==")
            .is_some_and(|(_, v)| starts_with_digit(v))
            || at_version
    } else {
        at_version
    };
    (!pinned).then(|| package.to_string())
}

/// The host of a plain `http://` URL, without credentials, port or path.
pub(crate) fn http_host(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("http://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    match host_port.strip_prefix('[') {
        Some(v6) => v6.split(']').next(),
        None => host_port.split(':').next(),
    }
}

pub(crate) fn insecure_url(url: &str) -> bool {
    http_host(url).is_some_and(|host| {
        !(matches!(host, "localhost" | "::1" | "0.0.0.0")
            || host.starts_with("127.")
            || host.ends_with(".localhost"))
    })
}

pub(crate) fn mcp_hits(src: &str, format: McpFormat) -> Vec<Hit> {
    let mut hits = Vec::new();
    for s in servers(src, format) {
        let line = line_of_key(src, &s.name);
        if let Some(pkg) = unpinned_package(&s.command, &s.args) {
            hits.push(Hit {
                rule: Rule::UnpinnedMcp,
                line,
                note: format!("{}: {pkg}", s.name),
            });
        }
        // Only the host: the URL can carry a password or a token.
        if let Some(url) = s.url.as_deref().filter(|u| insecure_url(u))
            && let Some(host) = http_host(url)
        {
            hits.push(Hit {
                rule: Rule::InsecureMcp,
                line,
                note: format!("{}: http://{host}", s.name),
            });
        }
    }
    hits
}

pub(crate) fn mcp_format(path: &Path) -> Option<McpFormat> {
    let name = path.file_name()?.to_string_lossy();
    let parent = path
        .parent()
        .and_then(Path::file_name)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(match name.as_ref() {
        "config.toml" if parent == ".codex" => McpFormat::CodexToml,
        "mcp.json" if parent == ".vscode" || parent == "User" => McpFormat::Servers,
        "opencode.json" | "opencode.jsonc" => McpFormat::Opencode,
        "settings.json" if parent == ".gemini" => McpFormat::McpServers,
        ".mcp.json"
        | "mcp.json"
        | "mcp_config.json"
        | "mcp-config.json"
        | "claude_desktop_config.json"
        | ".claude.json"
        | "plugin.json"
        | "gemini-extension.json" => McpFormat::McpServers,
        _ => return None,
    })
}

// ---- where to look -----------------------------------------------------------------------
