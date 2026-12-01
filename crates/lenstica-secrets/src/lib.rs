//! Credentials on disk that malware running as you could read and use.
//!
//! File permissions do not help against that: a malicious install script runs
//! as you and reads whatever you can. What helps is having fewer, shorter-lived
//! secrets in fewer places, so every finding says how to shrink the exposure.
//!
//! **No secret value ever leaves this module.** Findings name the file, the
//! setting or variable names and the kind of credential, never the contents.
//! Values are only compared in memory against known token shapes.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use chrono::{DateTime, NaiveDateTime, Utc};
use lenstica_lens::{
    Category, Context, Exclude, Finding, Lens, Location, Report, Result, Severity, home_dir, tilde,
    topic,
};
use regex::Regex;
use serde_json::Value;
use walkdir::WalkDir;

mod projects;
mod rules;
mod sources;
mod util;

use projects::*;
use rules::*;
use sources::*;
use util::*;

pub struct Secrets;

impl Lens for Secrets {
    fn id(&self) -> &str {
        "secrets"
    }
    fn title(&self) -> &str {
        "Exposed secrets"
    }
    fn description(&self) -> &str {
        "Credentials stored in files a malicious package running as you could read: cloud keys and sign-in caches, \
         registry and GitHub tokens, SSH keys without a passphrase, secrets in shell startup files and history, and \
         .env and settings files in your projects and every worktree."
    }
    fn categories(&self) -> &[Category] {
        &[Category::Secrets]
    }
    fn default_interval(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }

    fn run(&self, cx: &Context) -> Result<Report> {
        let home = home_dir();
        let now = DateTime::<Utc>::from(cx.now);
        let mut out = Out::default();
        aws(&home, &mut out);
        aws_sign_in(&home, now, &mut out);
        npmrc(&home, &mut out);
        cargo_credentials(&env_path("CARGO_HOME", home.join(".cargo")), &mut out);
        simple_token_files(&home, &mut out);
        docker(&home, &mut out);
        kube(&home, &mut out);
        ssh(&home, &mut out);
        gcloud(&home, &mut out);
        shell_startup(&home, &mut out);
        shell_history(&home, &mut out);
        let depth = cx
            .settings
            .get("max_depth")
            .and_then(Value::as_u64)
            .unwrap_or(6) as usize;
        project_files(cx.roots, cx.exclude, depth, &mut out);

        let count = |s: Severity| out.findings.iter().filter(|f| f.severity == s).count();
        let problems = out
            .findings
            .iter()
            .filter(|f| f.severity.is_problem())
            .count();
        let summary = if problems == 0 {
            "No exposed long-lived secrets found".to_string()
        } else {
            let breakdown: Vec<String> = [
                Severity::Critical,
                Severity::High,
                Severity::Medium,
                Severity::Low,
            ]
            .into_iter()
            .map(|s| (s, count(s)))
            .filter(|(_, n)| *n > 0)
            .map(|(s, n)| format!("{n} {}", s.label()))
            .collect();
            format!(
                "{problems} {} ({})",
                if problems == 1 {
                    "exposure"
                } else {
                    "exposures"
                },
                breakdown.join(", ")
            )
        };
        Ok(Report {
            findings: out.findings,
            summary,
            passing: out.passing,
            ..Default::default()
        })
    }
}

#[derive(Default)]
struct Out {
    findings: Vec<Finding>,
    passing: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A JSON key that is itself a secret is never shown, while ordinary key paths are.
    #[test]
    fn json_keys_that_look_secret_are_hidden() {
        let v: Value = serde_json::from_str(
            r#"{"registries": {"ghp_abcdefghijklmnopqrstuvwxyz0123456789": {"token": "ghp_abcdefghijklmnopqrstuvwxyz0123456789"}},
                "https://bob:hunter2@x.io": {"password": "hunter2xyz"},
                "db": {"password": "s3cret-pass-word"}}"#,
        )
        .unwrap();
        let mut found = BTreeSet::new();
        json_secrets(&v, "", &mut found);
        let all = found.iter().cloned().collect::<Vec<_>>().join(" ");
        assert!(!all.contains("ghp_") && !all.contains("hunter2"), "{all}");
        assert!(found.contains("db.password"), "{all}");
    }

    /// Only regular files are read, and at most their last few megabytes.
    #[test]
    fn reads_are_bounded() {
        let dir = std::env::temp_dir().join(format!("lenstica-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read(&dir), None, "a folder isn't read");
        let big = dir.join("history");
        let mut text = "x".repeat(5 * 1024 * 1024);
        text.push_str("\nexport TOKEN=last");
        std::fs::write(&big, &text).unwrap();
        let got = read(&big).unwrap();
        assert!(got.len() <= 4 * 1024 * 1024 && got.ends_with("export TOKEN=last"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn classifies_values_without_keeping_them() {
        assert!(is_secret(
            "DATABASE_URL",
            "postgres://app:hunter2hunter2@db.internal:5432/app"
        ));
        assert!(is_secret(
            "GITHUB",
            "ghp_abcdefghijklmnopqrstuvwxyzABCDEFGHIJ"
        ));
        assert!(is_secret("STRIPE_SECRET_KEY", "sk_test_51abcdefghijklmnop"));
        assert!(!is_secret("API_KEY", ""));
        assert!(!is_secret("API_KEY", "${API_KEY}"));
        assert!(!is_secret(
            "OPENAI_API_KEY",
            "op://Private/openai/credential"
        ));
        assert!(!is_secret("LOG_LEVEL", "debug-verbose-mode"));
        assert!(!is_secret("AUTH_ENABLED", "true"));
        assert!(!is_secret(
            "Authority",
            "https://login.microsoftonline.com/tenant"
        ));
        assert!(!is_secret("TOKENIZER_PATH", "/models/tokenizer.json"));
        assert!(is_secret("ClientSecret", "abcDEF123456ghiJKL"));
        assert!(is_secret(
            "CONDUCTOR_JWT_SECRET_KEY",
            "abcdefghijklmnop1234"
        ));
        assert_eq!(
            words("CONDUCTOR_JWT_SecretKey"),
            vec!["conductor", "jwt", "secret", "key"]
        );
        assert_eq!(words("DBPassword"), vec!["db", "password"]);
        assert!(is_secret("JWTSecret", "abcdefghijklmnop1234"));
        assert!(!is_secret("AUTH_URL", "https://auth.example.com/login"));
        assert_eq!(
            token_kind("sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789"),
            Some("Anthropic API key")
        );
        assert_eq!(
            startup_secret("curl -H 'X: Bearer ghp_abcdefghijklmnopqrstuvwxyzABCDEFGHIJ'"),
            Some("GitHub token in a command".to_string())
        );
        assert_eq!(
            startup_secret("set -gx GITHUB_TOKEN ghp_abcdefghijklmnopqrstuvwxyzABCDEFGHIJ"),
            Some("GITHUB_TOKEN".to_string())
        );
        assert!(production("~/deploy/prod/.env") && !production("~/code/product-site/.env"));
    }

    #[test]
    fn env_and_settings_files_report_names_only() {
        let env = "# comment\nexport AWS_SECRET_ACCESS_KEY=abcd1234efgh5678\nPORT=8080\nDATABASE_URL=postgres://u:pa55word99@h/db\nEMPTY_TOKEN=\n";
        let names = |found| match found {
            Some(Found::Names(n)) => n.into_iter().collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            names(file_secrets(".env.production", env)),
            vec!["AWS_SECRET_ACCESS_KEY", "DATABASE_URL"]
        );
        // A line that is not an assignment never becomes a "name".
        let url = "https://deploy:S3cretPass@ci.example.com/hook?token=abc12345\n";
        assert_eq!(file_secrets(".env", url), None);
        let settings = r#"{"ConnectionStrings":{"Main":"Host=db;Username=app;Password=s3cretpass"},"Logging":{"Level":"Info"},"Jwt":{"Secret":"abcdefghijklmnopqrstuvwxyz"}}"#;
        assert_eq!(
            names(file_secrets("appsettings.Production.json", settings)),
            vec!["ConnectionStrings.Main", "Jwt.Secret"]
        );
        assert!(!env_file(".env.example") && env_file(".env.local"));
    }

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

    #[test]
    fn detects_unencrypted_openssh_keys() {
        // Header of an ed25519 key with cipher "none" / "aes256-ctr" (key material omitted).
        let encode = |cipher: &str| {
            let mut bytes = b"openssh-key-v1\0".to_vec();
            bytes.extend((cipher.len() as u32).to_be_bytes());
            bytes.extend(cipher.as_bytes());
            const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut s = String::new();
            for chunk in bytes.chunks(3) {
                let n = chunk.iter().fold(0u32, |acc, &b| (acc << 8) | b as u32)
                    << (8 * (3 - chunk.len()));
                for i in 0..=chunk.len() {
                    s.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
                }
            }
            format!("-----BEGIN OPENSSH PRIVATE KEY-----\n{s}\n-----END OPENSSH PRIVATE KEY-----\n")
        };
        assert_eq!(key_is_encrypted(&encode("none")), Some(false));
        assert_eq!(key_is_encrypted(&encode("aes256-ctr")), Some(true));
        assert_eq!(key_is_encrypted("ssh-ed25519 AAAA... user@host"), None);
        assert_eq!(
            key_is_encrypted("-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\n"),
            Some(true)
        );
    }

    #[test]
    fn copies_across_worktrees_group_into_one_finding() {
        let base = std::env::temp_dir().join(format!("lenstica-secrets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        // A main checkout, two worktrees of it, and an unrelated repository.
        for wt in ["main", "wt-a", "wt-b", "other"] {
            let dir = base.join(wt);
            std::fs::create_dir_all(&dir).unwrap();
            match wt {
                "main" | "other" => std::fs::create_dir_all(dir.join(".git")).unwrap(),
                _ => {
                    let gitdir = base.join("main/.git/worktrees").join(wt);
                    std::fs::create_dir_all(&gitdir).unwrap();
                    std::fs::write(dir.join(".git"), format!("gitdir: {}\n", gitdir.display()))
                        .unwrap();
                }
            }
            std::fs::write(
                dir.join(".env.production"),
                "DB_PASSWORD=correcthorsebattery\n",
            )
            .unwrap();
        }
        let roots: Vec<PathBuf> = ["main", "wt-a", "wt-b", "other"]
            .iter()
            .map(|w| base.join(w))
            .collect();
        let mut out = Out::default();
        project_files(&roots, &Exclude::default(), 4, &mut out);
        let titles: Vec<&str> = out.findings.iter().map(|f| f.title.as_str()).collect();
        assert_eq!(out.findings.len(), 2, "{titles:?}");
        let f = out
            .findings
            .iter()
            .find(|f| f.locations.len() == 3)
            .expect("the worktrees grouped");
        assert_eq!(f.title, "1 secret in .env.production (main, 3 copies)");
        assert_eq!(f.severity, Severity::High);
        assert!(
            titles.contains(&"1 secret in .env.production (other)"),
            "{titles:?}"
        );
        assert!(!serde_json::to_string(f).unwrap().contains("correcthorse"));

        // Sibling folders with one key each collapse into their parent.
        let keys = base.join("vpn-users");
        for person in ["ann", "bob", "cy"] {
            std::fs::create_dir_all(keys.join(person)).unwrap();
            std::fs::write(
                keys.join(person).join(format!("{person}.key")),
                "-----BEGIN PRIVATE KEY-----\nx\n",
            )
            .unwrap();
        }
        let mut out = Out::default();
        project_files(
            std::slice::from_ref(&keys),
            &Exclude::default(),
            4,
            &mut out,
        );
        assert_eq!(out.findings.len(), 1);
        assert_eq!(out.findings[0].title, "Private key in vpn-users/ (3 files)");
        std::fs::remove_dir_all(&base).unwrap();
    }
}
