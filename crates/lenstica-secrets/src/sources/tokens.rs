//! Files that hold a token or password in plain text: the GitHub CLI's hosts, git credentials, .netrc, PyPI and Terraform.

use std::path::{Path, PathBuf};

use lenstica_lens::{Category, Finding, Severity, topic};

use crate::Out;
use crate::rules::literal;
use crate::util::{at, ini_sections, read};

/// A file whose content alone means a plaintext credential.
pub(crate) struct TokenFile {
    path: PathBuf,
    key: &'static str,
    title: &'static str,
    remedy: &'static str,
    holds_credential: fn(&str) -> bool,
}

fn has_url_password(src: &str) -> bool {
    src.lines().any(|l| l.contains("://") && l.contains('@'))
}

/// Files whose mere content means a plaintext credential.
/// Those in the home folder, and the GitHub CLI's in its folder, `gh_dir`.
pub(crate) fn simple_token_files(home: &Path, gh_dir: &Path, out: &mut Out) {
    let gh = gh_dir.join("hosts.yml");
    let checks = [
        TokenFile {
            path: gh,
            key: "gh-token",
            title: "GitHub CLI token stored in plain text",
            remedy: "`gh auth logout` and `gh auth login` again: gh keeps the token in the system keychain unless told not to.",
            holds_credential: |s| {
                s.lines().any(|l| {
                    l.trim_start().starts_with("oauth_token:")
                        && literal(l.split_once(':').map_or("", |x| x.1))
                })
            },
        },
        TokenFile {
            path: home.join(".git-credentials"),
            key: "git-credentials",
            title: "Git passwords stored in ~/.git-credentials",
            remedy: "Use the platform credential helper (`git config --global credential.helper osxkeychain` / `manager`) and delete the file.",
            holds_credential: has_url_password,
        },
        TokenFile {
            path: home.join(".config").join("git").join("credentials"),
            key: "git-credentials-xdg",
            title: "Git passwords stored in ~/.config/git/credentials",
            remedy: "Use the platform credential helper and delete the file.",
            holds_credential: has_url_password,
        },
        TokenFile {
            path: home.join(if cfg!(windows) { "_netrc" } else { ".netrc" }),
            key: "netrc",
            title: "Passwords stored in ~/.netrc",
            remedy: "Remove the password entries; use a credential helper or the tool's own login.",
            holds_credential: |s| s.split_whitespace().any(|w| w == "password"),
        },
        TokenFile {
            path: home.join(".pypirc"),
            key: "pypirc",
            title: "PyPI password or token stored in ~/.pypirc",
            remedy: "Use trusted publishing from CI, or keyring, instead of a stored token.",
            holds_credential: |s| {
                ini_sections(s)
                    .iter()
                    .flat_map(|(_, kv)| kv)
                    .any(|(k, v)| k == "password" && literal(v))
            },
        },
        TokenFile {
            path: home.join(".terraform.d").join("credentials.tfrc.json"),
            key: "terraform-token",
            title: "Terraform Cloud token stored in plain text",
            remedy: "Use a credentials helper, or `terraform logout` when not needed.",
            holds_credential: |s| s.contains("\"token\""),
        },
    ];
    for t in checks {
        let Some(src) = read(&t.path) else { continue };
        if (t.holds_credential)(&src) {
            out.findings.push(
                Finding::new(t.key, Severity::High, Category::Secrets, t.title)
                    .topic(topic::EXPOSED)
                    .remedy(t.remedy)
                    .at(at(&t.path)),
            );
        } else if t.key == "gh-token" && !src.contains("oauth_token:") {
            out.passing
                .push("GitHub CLI: token kept in the system keychain".to_string());
        }
    }
}
