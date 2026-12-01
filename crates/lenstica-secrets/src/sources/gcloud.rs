//! Google Cloud's credentials.

use std::path::Path;

use lenstica_lens::{Category, Finding, Severity, tilde, topic};
use serde_json::Value;

use crate::Out;
use crate::util::{at, env_path, read};

pub(crate) fn gcloud(home: &Path, out: &mut Out) {
    let dir = env_path("CLOUDSDK_CONFIG", home.join(".config").join("gcloud"));
    let adc = dir.join("application_default_credentials.json");
    if let Some(doc) = read(&adc).and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
        let held = match doc.get("type").and_then(Value::as_str) {
            Some("service_account") => Some((Severity::Critical, "a service-account private key")),
            Some("authorized_user") => {
                Some((Severity::High, "a refresh token for your Google account"))
            }
            Some("impersonated_service_account") => Some((
                Severity::High,
                "a refresh token used to impersonate a service account",
            )),
            Some("external_account_authorized_user") => {
                Some((Severity::High, "a refresh token for a federated account"))
            }
            // Workload identity federation and unknown types point to a token
            // source rather than holding a secret.
            _ => None,
        };
        match held {
            Some((severity, what)) => out.findings.push(
                Finding::new("gcloud-adc", severity, Category::Secrets, "Google Cloud application-default credentials on disk").topic(topic::EXPOSED)
                    .detail(format!("{} holds {what}.", tilde(&adc)))
                    .remedy("Prefer service-account impersonation and `gcloud auth application-default revoke` when not needed; never keep service-account keys on a laptop.")
                    .at(at(&adc)),
            ),
            None => out.passing.push(format!(
                "Google Cloud: {} holds no stored secret",
                tilde(&adc)
            )),
        }
    }
    let db = dir.join("credentials.db");
    if db.exists() {
        out.findings.push(
            Finding::new(
                "gcloud-db",
                Severity::Medium,
                Category::Secrets,
                "gcloud refresh tokens in credentials.db",
            )
            .topic(topic::EXPOSED)
            .remedy("`gcloud auth revoke` accounts you no longer use.")
            .at(at(&db)),
        );
    }
}

// ---- shell startup files and history ---------------------------------------------------
