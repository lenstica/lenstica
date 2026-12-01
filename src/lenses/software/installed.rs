//! What is installed: Homebrew kegs and casks, rustup toolchains, the
//! package managers themselves and Node.js.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::dating::end_of_day;
use super::{Item, Origin};
use crate::audit::lockfiles::{Ecosystem, Package};
use crate::config::Config;
use crate::exec;
use crate::files;
use crate::managers::{self, Ctx};
use crate::paths;
use crate::version::Version;

/// Homebrew prefixes with a Cellar: Apple Silicon, Intel and Linux installs.
pub(crate) fn brew_prefixes() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let candidates = std::env::var_os("HOMEBREW_PREFIX")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .into_iter()
        .chain([
            PathBuf::from("/opt/homebrew"),
            PathBuf::from("/usr/local"),
            PathBuf::from("/home/linuxbrew/.linuxbrew"),
            paths::home().join(".linuxbrew"),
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

fn is_from_homebrew(bin: &Path) -> bool {
    fs::canonicalize(bin)
        .unwrap_or_else(|_| bin.to_path_buf())
        .components()
        .any(|c| c.as_os_str() == "Cellar")
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        // A cask renamed with an alias leaves a symlink to its new name.
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The ghcr.io repository for a formula: `python@3.13` -> `python/3.13`,
/// `libsigc++` -> `libsigcxx`, as `brew` names them.
fn ghcr_repo(formula: &str) -> String {
    formula.replace('@', "/").replace('+', "x")
}

/// Every installed keg from homebrew/core. Kegs from other taps, and HEAD
/// builds, have no bottle to date; they are counted in `skipped`.
pub fn formulae(prefix: &Path, skipped: &mut usize) -> Vec<Item> {
    let mut out = Vec::new();
    for formula in subdirs(&prefix.join("Cellar")) {
        let name = file_name(&formula);
        for keg in subdirs(&formula) {
            let tag = file_name(&keg);
            let receipt: Option<Value> = files::read_json(&keg.join("INSTALL_RECEIPT.json"));
            let tap = receipt
                .as_ref()
                .and_then(|r| r.pointer("/source/tap"))
                .and_then(Value::as_str)
                .unwrap_or("homebrew/core");
            if tap != "homebrew/core" || tag.starts_with("HEAD") {
                *skipped += 1;
                continue;
            }
            // `1.2.3_1` is revision 1 of version 1.2.3; the bottle tag keeps it.
            let version = tag
                .rsplit_once('_')
                .filter(|(_, revision)| revision.parse::<u32>().is_ok())
                .map_or(tag.as_str(), |(v, _)| v)
                .to_string();
            out.push(Item {
                origin: Origin::Formula {
                    repo: ghcr_repo(&name),
                    tag: tag.clone(),
                },
                name: name.clone(),
                version,
                path: keg,
            });
        }
    }
    out
}

/// Installed casks from homebrew/cask; `version :latest` ones and those from
/// other taps are counted in `skipped`.
pub fn casks(prefix: &Path, skipped: &mut usize) -> Vec<Item> {
    let mut out = Vec::new();
    for cask in subdirs(&prefix.join("Caskroom")) {
        let token = file_name(&cask);
        let tap = files::read_json::<Value>(&cask.join(".metadata/INSTALL_RECEIPT.json"))
            .and_then(|r| Some(r.pointer("/source/tap")?.as_str()?.to_string()));
        if tap.as_deref().is_some_and(|t| t != "homebrew/cask") {
            *skipped += 1;
            continue;
        }
        for dir in subdirs(&cask) {
            let version = file_name(&dir);
            if version == "latest" {
                *skipped += 1;
                continue;
            }
            out.push(Item {
                origin: Origin::Cask,
                name: token.clone(),
                version,
                path: dir,
            });
        }
    }
    out
}

pub fn rustup_home() -> PathBuf {
    std::env::var_os("RUSTUP_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| paths::home().join(".rustup"), PathBuf::from)
}

/// Stable toolchains installed with rustup, dated by their local release
/// manifest (no network). Nightly and beta toolchains are new by design and
/// are counted in `skipped`.
pub fn rust_toolchains(skipped: &mut usize) -> Vec<Item> {
    let mut out = Vec::new();
    for dir in subdirs(&rustup_home().join("toolchains")) {
        let manifest = dir.join("lib/rustlib/multirust-channel-manifest.toml");
        let Some(src) = files::read_optional(&manifest).ok().flatten() else {
            continue;
        };
        let (Some(date), Some(version)) = (
            files::ini_get(&src, None, "date").and_then(|d| end_of_day(&d)),
            files::ini_get(&src, Some("pkg.rust"), "version"),
        ) else {
            continue;
        };
        let version = version.split_whitespace().next().unwrap_or("").to_string();
        if version.contains('-') || version.is_empty() {
            *skipped += 1;
            continue;
        }
        out.push(Item {
            origin: Origin::Toolchain(date),
            name: "rust".to_string(),
            version,
            path: dir,
        });
    }
    out
}

/// The npm or PyPI package a package manager is published as.
fn registry_package(id: &str, version: Version) -> Option<(Ecosystem, &'static str)> {
    Some(match id {
        "npm" => (Ecosystem::Npm, "npm"),
        "pnpm" => (Ecosystem::Npm, "pnpm"),
        // Yarn 2+ is published as @yarnpkg/cli-dist; `yarn` on npm is Yarn 1.
        "yarn" if version.major >= 2 => (Ecosystem::Npm, "@yarnpkg/cli-dist"),
        "yarn" => (Ecosystem::Npm, "yarn"),
        "bun" => (Ecosystem::Npm, "bun"),
        "deno" => (Ecosystem::Npm, "deno"),
        "uv" => (Ecosystem::Pypi, "uv"),
        "pip" => (Ecosystem::Pypi, "pip"),
        "poetry" => (Ecosystem::Pypi, "poetry"),
        _ => return None,
    })
}

/// A program found on the PATH.
struct Found {
    id: &'static str,
    name: &'static str,
    bin: PathBuf,
    version: Version,
    /// The version as the tool wrote it (`25.0`, not `25.0.0`).
    text: String,
}

/// The package managers themselves, and Node.js. A binary from Homebrew is
/// left to the Homebrew check, and rustup's `cargo` to the toolchain check.
pub fn tools(cfg: &Config, ctx: &Ctx, by_brew: bool, by_rustup: bool) -> Vec<Item> {
    let mut found: Vec<Found> = Vec::new();
    if cfg.software.package_managers {
        for m in managers::all()
            .into_iter()
            .filter(|m| cfg.is_enabled(m.id()))
        {
            if let Some(tool) = managers::locate(m, ctx)
                && let (Some(version), Some(text)) = (tool.version, tool.version_text)
            {
                found.push(Found {
                    id: m.id(),
                    name: m.name(),
                    bin: tool.bin,
                    version,
                    text,
                });
            }
        }
        if let Some(bin) = exec::find("deno", &ctx.search)
            && let Some((version, text)) = exec::version_text_of(&bin, &ctx.search)
        {
            found.push(Found {
                id: "deno",
                name: "Deno",
                bin,
                version,
                text,
            });
        }
    }
    if cfg.software.node
        && let Some(bin) = exec::find("node", &ctx.search)
        && let Some((version, text)) = exec::version_text_of(&bin, &ctx.search)
    {
        found.push(Found {
            id: "node",
            name: "Node.js",
            bin,
            version,
            text,
        });
    }
    let mut out = Vec::new();
    for f in found {
        if by_brew && is_from_homebrew(&f.bin) {
            continue;
        }
        let origin = match f.id {
            "cargo" => {
                // rustup's proxies are hard links (or symlinks) next to rustup itself.
                let rustup = format!("rustup{}", std::env::consts::EXE_SUFFIX);
                let proxy = f.bin.parent().is_some_and(|d| d.join(&rustup).exists())
                    || fs::canonicalize(&f.bin)
                        .ok()
                        .is_some_and(|p| file_name(&p).starts_with("rustup"));
                if by_rustup && proxy {
                    continue;
                }
                Origin::Cargo
            }
            "node" => Origin::Node,
            id => {
                let Some((ecosystem, package)) = registry_package(id, f.version) else {
                    continue;
                };
                Origin::Published(Package {
                    ecosystem,
                    name: package.to_string(),
                    version: f.text.clone(),
                })
            }
        };
        out.push(Item {
            origin,
            name: f.name.to_string(),
            version: f.text,
            path: f.bin,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_bottles_like_brew() {
        assert_eq!(ghcr_repo("python@3.13"), "python/3.13");
        assert_eq!(ghcr_repo("libsigc++"), "libsigcxx");
        assert_eq!(ghcr_repo("sqlite"), "sqlite");
    }

    #[test]
    fn maps_package_managers_to_their_packages() {
        assert_eq!(
            registry_package("yarn", Version::new(4, 10, 0)),
            Some((Ecosystem::Npm, "@yarnpkg/cli-dist"))
        );
        assert_eq!(
            registry_package("yarn", Version::new(1, 22, 22)),
            Some((Ecosystem::Npm, "yarn"))
        );
        assert_eq!(
            registry_package("uv", Version::new(0, 9, 0)),
            Some((Ecosystem::Pypi, "uv"))
        );
        assert_eq!(registry_package("cargo", Version::new(1, 93, 1)), None);
    }
}
