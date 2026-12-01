//! Secrets in shell startup files and history.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::OnceLock;

use lenstica_lens::{Category, Finding, Severity, topic};
use regex::Regex;

use crate::Out;
use crate::rules::{is_secret, token_kind, token_patterns};
use crate::util::{at, list, read};

/// `NAME=value`, `export NAME=value`, or fish's `set -x NAME value`.
fn assignment() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"^\s*(?:(?:export\s+)?(?P<sh>[A-Za-z_][A-Za-z0-9_]*)=|set\s+-[a-zA-Z]*x[a-zA-Z]*\s+(?P<fish>[A-Za-z_][A-Za-z0-9_]*)\s+)(?P<value>.+)$",
        )
        .expect("valid pattern")
    })
}

/// What a startup-file line exposes: the variable it sets to a secret, or the
/// kind of token a command carries (`curl -H "Authorization: Bearer ghp_…"`).
fn startup_secret(line: &str) -> Option<String> {
    match assignment().captures(line) {
        Some(c) => {
            let name = c.name("sh").or_else(|| c.name("fish"))?.as_str();
            (name != "PWD" && is_secret(name, &c["value"])).then(|| name.to_string())
        }
        None => token_kind(line).map(|kind| format!("{kind} in a command")),
    }
}

pub(crate) fn shell_startup(home: &Path, out: &mut Out) {
    let files = [
        ".zshrc",
        ".zprofile",
        ".zshenv",
        ".bashrc",
        ".bash_profile",
        ".profile",
        ".config/fish/config.fish",
    ];
    for rel in files {
        let path = home.join(rel);
        let Some(src) = read(&path) else { continue };
        let names: BTreeSet<String> = src
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .filter_map(startup_secret)
            .collect();
        if names.is_empty() {
            continue;
        }
        out.findings.push(
            Finding::new(format!("shell-env|{rel}|{}", list(&names, 30)), Severity::High, Category::Secrets, format!("Secrets in ~/{rel}")).topic(topic::EXPOSED)
                .detail(format!("{}. Every program you start, including package install scripts, inherits them.", list(&names, 8)))
                .remedy("Move them into a secret manager and load them only for the command that needs them (`op run`, aws-vault, direnv with a keychain lookup), then rotate them.")
                .at(at(&path)),
        );
    }
}

pub(crate) fn shell_history(home: &Path, out: &mut Out) {
    let files = [
        ".zsh_history",
        ".bash_history",
        ".local/share/fish/fish_history",
        ".python_history",
        ".node_repl_history",
        ".psql_history",
    ];
    for rel in files {
        let path = home.join(rel);
        let Some(src) = read(&path) else { continue };
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        for (name, re) in token_patterns() {
            let n = re.find_iter(&src).count();
            if n > 0 {
                *kinds.entry(name).or_default() += n;
            }
        }
        if kinds.is_empty() {
            continue;
        }
        let total: usize = kinds.values().sum();
        let described: Vec<String> = kinds.iter().map(|(k, n)| format!("{k} ×{n}")).collect();
        out.findings.push(
            Finding::new(
                format!("history|{rel}|{}", kinds.keys().copied().collect::<Vec<_>>().join(",")),
                Severity::Medium,
                Category::Secrets,
                format!("{total} credentials in ~/{rel}"),
            ).topic(topic::EXPOSED)
            .detail(described.join(", "))
            .remedy("Rotate them, then delete those lines. Start commands that carry a secret with a space and enable HIST_IGNORE_SPACE (zsh) / HISTCONTROL=ignorespace (bash).")
            .at(at(&path)),
        );
    }
}

// ---- project files under the search roots (and every worktree) --------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_files_report_what_the_secret_is_not_its_value() {
        assert_eq!(
            startup_secret("curl -H 'X: Bearer ghp_abcdefghijklmnopqrstuvwxyzABCDEFGHIJ'"),
            Some("GitHub token in a command".to_string())
        );
        assert_eq!(
            startup_secret("set -gx GITHUB_TOKEN ghp_abcdefghijklmnopqrstuvwxyzABCDEFGHIJ"),
            Some("GITHUB_TOKEN".to_string())
        );
    }
}
