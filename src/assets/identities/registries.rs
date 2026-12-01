//! Package and container registries signed in to: Docker, npm, PyPI,
//! crates.io, and the hosts in `.netrc`.

use std::path::Path;

use serde_json::Value;

use crate::assets::model::Asset;
use crate::assets::parse::{ini_sections, ini_value, without_credentials};
use crate::assets::vocabulary::{FactKey, TagKey};

/// `~/.docker/config.json`: the registries signed in to, and where each keeps
/// its credentials (a helper such as the keychain, or the file itself).
pub(super) fn docker(text: &str, path: &Path) -> Vec<Asset> {
    let Ok(doc) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let store = doc
        .get("credsStore")
        .and_then(Value::as_str)
        .map(str::to_string);
    let helpers = doc.get("credHelpers").and_then(Value::as_object);
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let auths = doc.get("auths").and_then(Value::as_object);
    let names = auths
        .into_iter()
        .flat_map(|a| a.keys().cloned())
        .chain(helpers.into_iter().flat_map(|h| h.keys().cloned()));
    for registry in names {
        let host = registry_host(&registry);
        if !seen.insert(host.clone()) {
            continue;
        }
        let in_file = auths
            .and_then(|a| a.get(&registry))
            .and_then(|e| e.get("auth").or_else(|| e.get("identitytoken")))
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        let helper = helpers
            .and_then(|h| h.get(&registry))
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| store.clone());
        out.push(
            Asset::new(format!("docker:{host}"), docker_name(&host), "Docker")
                .path(path)
                .fact(FactKey::Host, &host)
                .fact(
                    FactKey::KeptIn,
                    if in_file {
                        "this file".to_string()
                    } else {
                        helper.unwrap_or_default()
                    },
                )
                .tag_if(in_file, TagKey::CredentialsInFile),
        );
    }
    out
}

fn registry_host(registry: &str) -> String {
    let r = registry
        .split_once("://")
        .map_or(registry, |(_, rest)| rest);
    r.split('/').next().unwrap_or(r).to_string()
}

fn docker_name(host: &str) -> String {
    match host {
        "index.docker.io" | "registry-1.docker.io" | "docker.io" => "Docker Hub".to_string(),
        other => other.to_string(),
    }
}

/// `~/.npmrc`: registries with a token, password or user. A value read from an
/// environment variable (`${NPM_TOKEN}`) is not in the file.
pub(super) fn npm(text: &str, path: &Path) -> Vec<Asset> {
    let mut out: Vec<Asset> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        let Some(rest) = line.strip_prefix("//") else {
            continue;
        };
        let Some((left, value)) = rest.split_once('=') else {
            continue;
        };
        let Some((host, key)) = left.rsplit_once(":") else {
            continue;
        };
        if !["_authToken", "_auth", "_password", "username"].contains(&key.trim()) {
            continue;
        }
        let host = host.trim_end_matches('/').to_string();
        let in_file = key.trim() != "username" && !value.trim().starts_with("${");
        let id = format!("npm:{host}");
        if let Some(a) = out.iter_mut().find(|a| a.id == id) {
            *a = a.clone().tag_if(in_file, TagKey::CredentialsInFile);
            continue;
        }
        let name = host.split('/').next().unwrap_or(&host).to_string();
        out.push(
            Asset::new(id, name, "npm")
                .path(path)
                .fact(FactKey::Host, &host)
                .tag_if(in_file, TagKey::CredentialsInFile),
        );
    }
    out
}

/// `~/.pypirc`: each index with a user or password.
pub(super) fn pypi(text: &str, path: &Path) -> Vec<Asset> {
    ini_sections(text)
        .into_iter()
        .filter(|(s, _)| !s.is_empty() && s != "distutils")
        .filter_map(|(section, pairs)| {
            let user = ini_value(&pairs, "username").map(str::to_string);
            let password = ini_value(&pairs, "password").is_some();
            (user.is_some() || password).then(|| {
                let shown = match user.as_deref() {
                    Some("__token__") => "API token".to_string(),
                    Some(u) => u.to_string(),
                    None => String::new(),
                };
                Asset::new(format!("pypi:{section}"), section.clone(), "PyPI")
                    .path(path)
                    .fact(FactKey::User, shown)
                    .fact_opt(
                        FactKey::Host,
                        ini_value(&pairs, "repository").map(without_credentials),
                    )
                    .tag_if(password, TagKey::CredentialsInFile)
            })
        })
        .collect()
}

/// `~/.cargo/credentials.toml`: crates.io and other registries with a token.
pub(super) fn crates(text: &str, path: &Path) -> Vec<Asset> {
    let Ok(doc) = text.parse::<toml::Table>() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if doc.get("registry").and_then(|r| r.get("token")).is_some() {
        out.push(
            Asset::new("cargo:crates.io", "crates.io", "Cargo")
                .path(path)
                .tag_if(true, TagKey::CredentialsInFile),
        );
    }
    if let Some(regs) = doc.get("registries").and_then(toml::Value::as_table) {
        for (name, r) in regs {
            if r.get("token").is_some() {
                out.push(
                    Asset::new(format!("cargo:{name}"), name.clone(), "Cargo")
                        .path(path)
                        .tag_if(true, TagKey::CredentialsInFile),
                );
            }
        }
    }
    out
}

/// `~/.netrc`: `machine host login user password …` entries.
pub(super) fn netrc(text: &str, path: &Path) -> Vec<Asset> {
    let words: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .flat_map(str::split_whitespace)
        .collect();
    let mut out: Vec<Asset> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        match words[i] {
            "machine" | "default" => {
                let host = if words[i] == "machine" {
                    i += 1;
                    words.get(i).copied().unwrap_or_default().to_string()
                } else {
                    "default".to_string()
                };
                out.push(
                    Asset::new(format!("netrc:{host}"), host.clone(), "netrc")
                        .path(path)
                        .fact(FactKey::Host, &host),
                );
            }
            "login" => {
                i += 1;
                if let (Some(a), Some(user)) = (out.pop(), words.get(i)) {
                    out.push(a.fact(FactKey::User, *user));
                }
            }
            "password" | "account" => {
                i += 1;
                if let Some(a) = out.pop() {
                    out.push(a.tag_if(true, TagKey::CredentialsInFile));
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::identities::{p, tags};

    #[test]
    fn docker_registries_and_where_their_keys_are() {
        let text = r#"{"auths":{"https://index.docker.io/v1/":{},"ghcr.io":{"auth":"dXNlcjpwYXNz"}},"credsStore":"desktop","credHelpers":{"gcr.io":"gcloud"}}"#;
        let list = docker(text, &p());
        let names: Vec<&str> = list.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["ghcr.io", "Docker Hub", "gcr.io"]);
        assert_eq!(list[0].fact_value(FactKey::KeptIn), Some("this file"));
        assert_eq!(tags(&list[0]), ["credentialsInFile"]);
        assert_eq!(list[1].fact_value(FactKey::KeptIn), Some("desktop"));
        assert_eq!(list[2].fact_value(FactKey::KeptIn), Some("gcloud"));
        assert!(!format!("{list:?}").contains("dXNlcjpwYXNz"));
    }

    #[test]
    fn npm_registries_with_tokens() {
        let text = "registry=https://registry.npmjs.org/\n//registry.npmjs.org/:_authToken=npm_secret\n//npm.pkg.github.com/:_authToken=${GITHUB_TOKEN}\n";
        let list = npm(text, &p());
        assert_eq!(list.len(), 2);
        assert_eq!(tags(&list[0]), ["credentialsInFile"]);
        assert!(list[1].tags.is_empty());
        assert!(!format!("{list:?}").contains("npm_secret"));
    }

    #[test]
    fn pypi_cargo_and_netrc() {
        let pypirc = "[distutils]\nindex-servers = pypi\n[pypi]\nusername = __token__\npassword = pypi-secret\n";
        let list = pypi(pypirc, &p());
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].fact_value(FactKey::User), Some("API token"));
        assert!(!format!("{list:?}").contains("pypi-secret"));

        let list = crates(
            "[registry]\ntoken = \"cio_secret\"\n[registries.corp]\ntoken = \"x\"\n",
            &p(),
        );
        assert_eq!(list.len(), 2);
        assert!(!format!("{list:?}").contains("cio_secret"));

        let list = netrc(
            "machine api.heroku.com\n  login ada@example.com\n  password hsecret\nmachine github.com login ada\n",
            &p(),
        );
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].fact_value(FactKey::User), Some("ada@example.com"));
        assert_eq!(tags(&list[0]), ["credentialsInFile"]);
        assert!(list[1].tags.is_empty());
        assert!(!format!("{list:?}").contains("hsecret"));
    }
}
