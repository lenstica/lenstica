//! Credentials on disk that malware running as you could read and use.
//!
//! File permissions do not help against that: a malicious install script runs
//! as you and reads whatever you can. What helps is having fewer, shorter-lived
//! secrets in fewer places, so every finding says how to shrink the exposure.
//!
//! **No secret value ever leaves this module.** Findings name the file, the
//! setting or variable names and the kind of credential, never the contents.
//! Values are only compared in memory against known token shapes.

use std::time::Duration;

use chrono::{DateTime, Utc};
use lenstica_lens::{Category, Context, Finding, Lens, Report, Result, Severity, home_dir};
use serde_json::Value;

mod projects;
mod rules;
mod sources;
mod util;

use projects::project_files;
use sources::{
    aws, aws_sign_in, cargo_credentials, docker, gcloud, kube, npmrc, shell_history, shell_startup,
    simple_token_files, ssh,
};
use util::env_path;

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
