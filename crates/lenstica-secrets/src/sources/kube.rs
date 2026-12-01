//! Kubernetes configs: tokens and client keys.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use lenstica_lens::{Category, Finding, Severity, tilde, topic};

use crate::Out;
use crate::rules::literal;
use crate::util::{at, read};

/// Every file in `KUBECONFIG` (kubectl merges them all), else `~/.kube/config`.
fn kubeconfigs(home: &Path) -> Vec<PathBuf> {
    let listed: Vec<PathBuf> = std::env::var_os("KUBECONFIG")
        .map(|v| {
            std::env::split_paths(&v)
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        })
        .unwrap_or_default();
    if listed.is_empty() {
        vec![home.join(".kube").join("config")]
    } else {
        listed
    }
}

pub(crate) fn kube(home: &Path, out: &mut Out) {
    let mut clean = Vec::new();
    for path in kubeconfigs(home) {
        let Some(src) = read(&path) else { continue };
        let kinds: BTreeSet<&str> = src
            .lines()
            .map(str::trim_start)
            .filter_map(|l| {
                ["token:", "client-key-data:", "password:"]
                    .into_iter()
                    .find(|k| l.strip_prefix(k).is_some_and(literal))
            })
            .collect();
        if kinds.is_empty() {
            clean.push(tilde(&path));
            continue;
        }
        out.findings.push(
            Finding::new(format!("kube-static|{}", tilde(&path)), Severity::High, Category::Secrets, "Static Kubernetes credentials in kubeconfig").topic(topic::EXPOSED)
                .detail(format!(
                    "{} stores {} directly.",
                    tilde(&path),
                    kinds.iter().map(|k| k.trim_end_matches(':')).collect::<Vec<_>>().join(", ")
                ))
                .remedy("Use an `exec` credential plugin (aws eks get-token, gke-gcloud-auth-plugin, kubelogin) that issues short-lived tokens.")
                .at(at(&path)),
        );
    }
    if !clean.is_empty() {
        out.passing.push(format!(
            "Kubernetes: no static credentials in {}",
            clean.join(", ")
        ));
    }
}

// ---- SSH keys ---------------------------------------------------------------------
