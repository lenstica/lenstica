//! Docker's registry logins.

use std::collections::BTreeSet;
use std::path::Path;

use lenstica_lens::{Category, Finding, Severity, tilde, topic};
use serde_json::Value;

use crate::Out;
use crate::util::{at, env_path, list, read};

pub(crate) fn docker(home: &Path, out: &mut Out) {
    let path = env_path("DOCKER_CONFIG", home.join(".docker")).join("config.json");
    let Some(doc) = read(&path).and_then(|s| serde_json::from_str::<Value>(&s).ok()) else {
        out.passing
            .push(format!("Docker: no readable {}", tilde(&path)));
        return;
    };
    let inline: BTreeSet<String> = doc
        .get("auths")
        .and_then(Value::as_object)
        .map(|auths| {
            auths
                .iter()
                .filter(|(_, v)| {
                    ["auth", "identitytoken", "password"].iter().any(|k| {
                        v.get(k)
                            .and_then(Value::as_str)
                            .is_some_and(|s| !s.is_empty())
                    })
                })
                .map(|(registry, _)| registry.clone())
                .collect()
        })
        .unwrap_or_default();
    if inline.is_empty() {
        out.passing
            .push("Docker: registry logins use a credential helper".to_string());
        return;
    }
    out.findings.push(
        Finding::new(format!("docker-auth|{}", list(&inline, 20)), Severity::High, Category::Secrets, "Docker registry passwords stored in plain text").topic(topic::EXPOSED)
            .detail(format!("Registries: {} (base64 user:password in config.json).", list(&inline, 5)))
            .remedy("Set `\"credsStore\": \"osxkeychain\"` (or desktop / wincred / pass), then `docker logout` and log in again.")
            .at(at(&path)),
    );
}
