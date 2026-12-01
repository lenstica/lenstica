//! Cargo's registry tokens.

use std::collections::BTreeSet;
use std::path::Path;

use lenstica_lens::{Category, Finding, Severity, tilde, topic};

use crate::Out;
use crate::rules::literal;
use crate::util::{at, ini_sections, list, read};

/// `cargo login` without a credential provider stores the token in plain text.
/// `dir` is `$CARGO_HOME` (default `~/.cargo`).
pub(crate) fn cargo_credentials(dir: &Path, out: &mut Out) {
    for name in ["credentials.toml", "credentials"] {
        let path = dir.join(name);
        let Some(src) = read(&path) else { continue };
        let registries: BTreeSet<String> = ini_sections(&src)
            .into_iter()
            .filter(|(_, keys)| keys.iter().any(|(k, v)| k == "token" && literal(v)))
            .map(|(section, _)| {
                section
                    .strip_prefix("registries.")
                    .unwrap_or("crates.io")
                    .to_string()
            })
            .collect();
        if registries.is_empty() {
            continue;
        }
        out.findings.push(
            Finding::new(
                format!("cargo-token|{name}|{}", list(&registries, 20)),
                Severity::High,
                Category::Secrets,
                format!("Cargo registry token stored in plain text in {}", tilde(&path)),
            ).topic(topic::EXPOSED)
            .detail(format!(
                "Registries: {}. Anyone with it can publish new versions of your crates, which is how a supply-chain worm spreads.",
                list(&registries, 5)
            ))
            .remedy(
                "Keep it in the system keychain instead: set `[registry] global-credential-providers = [\"cargo:macos-keychain\"]` \
                 (`cargo:wincred` on Windows, `cargo:libsecret` on Linux) in ~/.cargo/config.toml, then `cargo logout` and `cargo login` again. \
                 Create the token with only the publish-update scope, limited to your crates.",
            )
            .at(at(&path)),
        );
        return;
    }
    out.passing
        .push("Cargo: no registry token in plain text".to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_cargo_tokens_by_registry() {
        let base = std::env::temp_dir().join(format!("lenstica-cargo-{}", std::process::id()));
        let cargo = base.join(".cargo");
        std::fs::create_dir_all(&cargo).unwrap();
        std::fs::write(
            cargo.join("credentials.toml"),
            "[registry]\ntoken = \"cio_abcdefghijklmnopqrstuvwxyz\"\n\n[registries.corp]\ntoken = \"corp-0123456789abcdef\"\n",
        )
        .unwrap();
        let mut out = Out::default();
        cargo_credentials(&cargo, &mut out);
        let f = &out.findings[0];
        assert_eq!(f.severity, Severity::High);
        assert!(f.detail.contains("corp, crates.io"), "{}", f.detail);
        assert!(!serde_json::to_string(f).unwrap().contains("cio_abcdef"));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
