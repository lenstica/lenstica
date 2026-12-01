//! AWS: credentials files, and SSO and sign-in caches.

use std::collections::BTreeSet;
use std::path::Path;

use chrono::{DateTime, Utc};
use lenstica_lens::{Category, Finding, Severity, tilde, topic};
use serde_json::Value;

use crate::Out;
use crate::util::{at, env_path, ini_sections, json_files, list, parse_expiry, read};

pub(crate) fn aws(home: &Path, out: &mut Out) {
    let path = env_path(
        "AWS_SHARED_CREDENTIALS_FILE",
        home.join(".aws").join("credentials"),
    );
    let Some(src) = read(&path) else {
        out.passing.push(format!("AWS: no {} file", tilde(&path)));
        return;
    };
    let (mut long_lived, mut temporary) = (BTreeSet::new(), BTreeSet::new());
    for (profile, keys) in ini_sections(&src) {
        for (k, v) in keys {
            if k == "aws_access_key_id" {
                if v.starts_with("AKIA") {
                    long_lived.insert(profile.clone());
                } else if v.starts_with("ASIA") {
                    temporary.insert(profile.clone());
                }
            }
        }
    }
    if !long_lived.is_empty() {
        out.findings.push(
            Finding::new(format!("aws-keys|{}", list(&long_lived, 50)), Severity::High, Category::Secrets, "Long-lived AWS access keys on disk").topic(topic::EXPOSED)
                .detail(format!(
                    "Profiles with permanent access keys (AKIA…) in {}: {}. They work from anywhere until someone rotates them.",
                    tilde(&path),
                    list(&long_lived, 10)
                ))
                .remedy("Delete them and deactivate them in IAM; sign in with IAM Identity Center (`aws sso login`) or aws-vault, which keep only short-lived credentials.")
                .at(at(&path)),
        );
    }
    if !temporary.is_empty() {
        out.findings.push(
            Finding::new("aws-temporary", Severity::Low, Category::Secrets, format!("Temporary AWS credentials stored in {}", tilde(&path))).topic(topic::EXPOSED)
                .detail(format!("Profiles: {}. They expire, but anything running as you can use them until then.", list(&temporary, 10)))
                .remedy("Prefer `aws sso login` profiles or aws-vault over writing session keys into the credentials file.")
                .at(at(&path)),
        );
    }
    if long_lived.is_empty() && temporary.is_empty() {
        out.passing
            .push(format!("AWS: no access keys in {}", tilde(&path)));
    }
}

/// SSO is far better than permanent keys, but its cache is still usable by
/// anything running as you until it expires, so it is listed (below the alert line).
pub(crate) fn aws_sign_in(home: &Path, now: DateTime<Utc>, out: &mut Out) {
    let sso_dir = home.join(".aws").join("sso").join("cache");
    let mut sessions = Vec::new();
    for (_, v) in json_files(&sso_dir) {
        let Some(expires) = v
            .get("expiresAt")
            .and_then(Value::as_str)
            .and_then(parse_expiry)
        else {
            continue;
        };
        if expires > now && v.get("accessToken").is_some() {
            sessions.push((expires, v.get("refreshToken").is_some()));
        }
    }
    let cli_dir = home.join(".aws").join("cli").join("cache");
    let roles = json_files(&cli_dir)
        .iter()
        .filter(|(_, v)| {
            v.pointer("/Credentials/Expiration")
                .and_then(Value::as_str)
                .and_then(parse_expiry)
                .is_some_and(|e| e > now)
        })
        .count();
    if sessions.is_empty() && roles == 0 {
        out.passing
            .push("AWS: no active SSO session or cached role credentials".to_string());
        return;
    }
    if sessions.is_empty() {
        out.findings.push(
            Finding::new(
                "aws-sign-in",
                Severity::Info,
                Category::Secrets,
                "Cached AWS role credentials on disk",
            )
            .topic(topic::EXPOSED)
            .detail(format!(
                "{roles} cached role {}. Anything running as you can use them until they expire.",
                if roles == 1 {
                    "credential"
                } else {
                    "credentials"
                }
            ))
            .remedy("They expire on their own; delete ~/.aws/cli/cache to end them sooner.")
            .at(at(&cli_dir)),
        );
        return;
    }
    let renewable = sessions.iter().any(|(_, refresh)| *refresh);
    let latest = sessions.iter().map(|(e, _)| *e).max();
    let hours = latest.map(|e| (e - now).num_minutes() as f64 / 60.0);
    out.findings.push(
        Finding::new("aws-sign-in", if renewable { Severity::Low } else { Severity::Info }, Category::Secrets, "Active AWS sign-in cached on disk").topic(topic::EXPOSED)
            .detail(format!(
                "{} active SSO {}{}{}, and {roles} cached role credentials. Anything running as you can mint credentials \
                 for every account and role this sign-in reaches until it expires{}.",
                sessions.len(),
                if sessions.len() == 1 { "session" } else { "sessions" },
                hours.map(|h| format!(" (expires in {h:.1} h)")).unwrap_or_default(),
                if renewable { ", with a refresh token" } else { "" },
                if renewable { ", and renew it with the refresh token" } else { "" }
            ))
            .remedy(
                "Keep production behind a separate profile with a short session that needs a fresh MFA sign-in; \
                 run `aws sso logout` when you are done; shorten the session duration in IAM Identity Center. \
                 Ending the session there revokes everything derived from it.",
            )
            .at(at(&sso_dir)),
    );
}
