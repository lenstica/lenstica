//! npm's tokens in .npmrc.

use std::collections::BTreeSet;
use std::path::Path;

use lenstica_lens::{Category, Finding, Severity, tilde, topic};

use crate::Out;
use crate::rules::literal;
use crate::util::{at, env_path, list, read};

pub(crate) fn npmrc(home: &Path, out: &mut Out) {
    let path = env_path("NPM_CONFIG_USERCONFIG", home.join(".npmrc"));
    let Some(src) = read(&path) else {
        out.passing.push(format!("npm: no {} file", tilde(&path)));
        return;
    };
    let registries: BTreeSet<String> = src
        .lines()
        .filter_map(|l| l.split_once('='))
        // A commented-out token is still a token on disk; drop only the marker.
        .map(|(k, v)| (k.trim().trim_start_matches([';', '#']).trim(), v))
        .filter(|(k, v)| {
            (k.ends_with("_authToken") || k.ends_with("_auth") || k.ends_with("_password"))
                && literal(v)
        })
        .map(|(k, _)| {
            k.rsplit_once(':')
                .map_or("default registry", |(r, _)| r)
                .trim_start_matches("//")
                .to_string()
        })
        .collect();
    if registries.is_empty() {
        out.passing
            .push(format!("npm: no tokens in {}", tilde(&path)));
        return;
    }
    out.findings.push(
        Finding::new(format!("npm-token|{}", list(&registries, 20)), Severity::High, Category::Secrets, format!("npm token stored in {}", tilde(&path))).topic(topic::EXPOSED)
            .detail(format!(
                "Registries: {}. With a publish token, malware can push poisoned versions of your packages, which is how \
                 the Shai-Hulud worm spread.",
                list(&registries, 5)
            ))
            .remedy("Log in only when publishing (`npm login`, then `npm logout`), use granular tokens limited to the packages you publish, and require 2FA for publishing.")
            .at(at(&path)),
    );
}
