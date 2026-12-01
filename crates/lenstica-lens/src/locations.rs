//! Where developer tools keep their settings and credentials, found the way
//! each tool finds them, so every lens reads the files the tool itself would.
//!
//! One rule throughout: an environment variable that names a place counts
//! when it is set, not empty and an absolute path (a relative one would
//! depend on where Lenstica happened to start).

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use crate::home_dir;

/// The path in `var`, when it is set, not empty and absolute.
pub fn env_path(var: impl AsRef<OsStr>) -> Option<PathBuf> {
    absolute(std::env::var_os(var))
}

fn absolute(value: Option<OsString>) -> Option<PathBuf> {
    value
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// `$XDG_CONFIG_HOME`, where set.
fn xdg_config_home() -> Option<PathBuf> {
    env_path("XDG_CONFIG_HOME")
}

/// Windows' roaming application data: `%APPDATA%`.
fn appdata() -> PathBuf {
    env_path("APPDATA").unwrap_or_else(|| home_dir().join("AppData").join("Roaming"))
}

/// The AWS CLI's settings and profiles: `AWS_CONFIG_FILE`, else `~/.aws/config`.
pub fn aws_config() -> PathBuf {
    env_path("AWS_CONFIG_FILE").unwrap_or_else(|| home_dir().join(".aws").join("config"))
}

/// The AWS CLI's access keys: `AWS_SHARED_CREDENTIALS_FILE`, else `~/.aws/credentials`.
pub fn aws_credentials() -> PathBuf {
    env_path("AWS_SHARED_CREDENTIALS_FILE")
        .unwrap_or_else(|| home_dir().join(".aws").join("credentials"))
}

/// The Google Cloud CLI's folder: `CLOUDSDK_CONFIG`, else `%APPDATA%\gcloud`
/// on Windows and `~/.config/gcloud` elsewhere (gcloud does not read
/// `XDG_CONFIG_HOME`).
pub fn gcloud_dir() -> PathBuf {
    env_path("CLOUDSDK_CONFIG").unwrap_or_else(|| {
        if cfg!(windows) {
            appdata().join("gcloud")
        } else {
            home_dir().join(".config").join("gcloud")
        }
    })
}

/// The GitHub CLI's folder: `GH_CONFIG_DIR`, else `$XDG_CONFIG_HOME/gh`,
/// else `%APPDATA%\GitHub CLI` on Windows and `~/.config/gh` elsewhere.
pub fn gh_dir() -> PathBuf {
    env_path("GH_CONFIG_DIR")
        .or_else(|| xdg_config_home().map(|d| d.join("gh")))
        .unwrap_or_else(|| {
            if cfg!(windows) {
                appdata().join("GitHub CLI")
            } else {
                home_dir().join(".config").join("gh")
            }
        })
}

/// Every kubeconfig kubectl merges: the absolute paths in `KUBECONFIG`,
/// else `~/.kube/config`.
pub fn kube_configs() -> Vec<PathBuf> {
    let listed: Vec<PathBuf> = std::env::var_os("KUBECONFIG")
        .map(|v| {
            std::env::split_paths(&v)
                .filter(|p| p.is_absolute())
                .collect()
        })
        .unwrap_or_default();
    if listed.is_empty() {
        vec![home_dir().join(".kube").join("config")]
    } else {
        listed
    }
}

/// Docker's client folder, holding `config.json`: `DOCKER_CONFIG`, else `~/.docker`.
pub fn docker_dir() -> PathBuf {
    env_path("DOCKER_CONFIG").unwrap_or_else(|| home_dir().join(".docker"))
}

/// npm's per-user settings: `NPM_CONFIG_USERCONFIG`, else `~/.npmrc`.
pub fn npmrc() -> PathBuf {
    env_path("NPM_CONFIG_USERCONFIG").unwrap_or_else(|| home_dir().join(".npmrc"))
}

/// Cargo's home, holding its credentials: `CARGO_HOME`, else `~/.cargo`.
pub fn cargo_home() -> PathBuf {
    env_path("CARGO_HOME").unwrap_or_else(|| home_dir().join(".cargo"))
}

/// rustup's home, holding its toolchains: `RUSTUP_HOME`, else `~/.rustup`.
pub fn rustup_home() -> PathBuf {
    env_path("RUSTUP_HOME").unwrap_or_else(|| home_dir().join(".rustup"))
}

/// Claude Code's main file, holding the account and MCP servers:
/// `$CLAUDE_CONFIG_DIR/.claude.json`, else `~/.claude.json`.
pub fn claude_json() -> PathBuf {
    env_path("CLAUDE_CONFIG_DIR")
        .unwrap_or_else(home_dir)
        .join(".claude.json")
}

/// Homebrew prefixes with a Cellar or Caskroom: `HOMEBREW_PREFIX`, then
/// Apple Silicon, Intel and Linux installs.
pub fn brew_prefixes() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let candidates = env_path("HOMEBREW_PREFIX").into_iter().chain([
        PathBuf::from("/opt/homebrew"),
        PathBuf::from("/usr/local"),
        PathBuf::from("/home/linuxbrew/.linuxbrew"),
        home_dir().join(".linuxbrew"),
    ]);
    for prefix in candidates {
        if (prefix.join("Cellar").is_dir() || prefix.join("Caskroom").is_dir())
            && !out.contains(&prefix)
        {
            out.push(prefix);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a set, absolute path counts; anything else is as if unset.
    #[test]
    fn a_variable_counts_only_as_an_absolute_path() {
        let path = if cfg!(windows) { r"C:\x" } else { "/x" };
        assert_eq!(absolute(Some(path.into())), Some(PathBuf::from(path)));
        assert_eq!(absolute(Some("relative/x".into())), None);
        assert_eq!(absolute(Some("".into())), None);
        assert_eq!(absolute(None), None);
    }
}
