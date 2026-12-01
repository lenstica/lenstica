//! Cloud accounts: AWS profiles, Google Cloud configurations, Azure
//! users and Kubernetes contexts.

use std::path::{Path, PathBuf};

use lenstica_lens::locations;
use serde_json::Value;

use crate::assets::discover::Found;
use crate::assets::model::Asset;
use crate::assets::parse::{file_name, ini_sections, ini_value};
use crate::assets::vocabulary::{FactKey, TagKey};

pub(super) fn aws(found: &mut Found) {
    let (config, credentials) = (locations::aws_config(), locations::aws_credentials());
    let config_text = std::fs::read_to_string(&config).unwrap_or_default();
    let credentials_text = std::fs::read_to_string(&credentials).unwrap_or_default();
    found.assets.extend(aws_profiles(
        &config_text,
        &config,
        &credentials_text,
        &credentials,
    ));
}

/// One asset per profile in either file. Keys are noticed, never kept.
fn aws_profiles(
    config: &str,
    config_path: &Path,
    credentials: &str,
    credentials_path: &Path,
) -> Vec<Asset> {
    struct Profile {
        name: String,
        settings: Vec<(String, String)>,
        key_in_credentials: bool,
        in_config: bool,
    }
    let mut profiles: Vec<Profile> = Vec::new();
    for (section, settings) in ini_sections(config) {
        let name = match section.strip_prefix("profile ") {
            Some(n) => n.trim().to_string(),
            None if section == "default" => section,
            None => continue, // `sso-session …`, `services …`
        };
        profiles.push(Profile {
            name,
            settings,
            key_in_credentials: false,
            in_config: true,
        });
    }
    for (section, pairs) in ini_sections(credentials) {
        if section.is_empty() {
            continue;
        }
        let has_key = ini_value(&pairs, "aws_access_key_id").is_some()
            || ini_value(&pairs, "aws_secret_access_key").is_some();
        match profiles.iter_mut().find(|p| p.name == section) {
            Some(p) => {
                p.settings.extend(pairs);
                p.key_in_credentials |= has_key;
            }
            None => profiles.push(Profile {
                name: section,
                settings: pairs,
                key_in_credentials: has_key,
                in_config: false,
            }),
        }
    }
    profiles
        .into_iter()
        .map(|p| {
            let Profile {
                name,
                settings,
                key_in_credentials,
                in_config,
            } = p;
            let get = |k: &str| ini_value(&settings, k).map(str::to_string);
            let role = get("role_arn");
            let account = get("sso_account_id").or_else(|| {
                role.as_deref()
                    .and_then(|arn| arn.split(':').nth(4))
                    .map(str::to_string)
            });
            // A key in either file (settings hold both files' lines).
            let key_in_file = key_in_credentials || get("aws_access_key_id").is_some();
            let sign_in = if get("sso_session").is_some() || get("sso_start_url").is_some() {
                "SSO"
            } else if role.is_some() {
                "Assumed role"
            } else if get("credential_process").is_some() {
                "Command"
            } else if key_in_file {
                "Access key"
            } else {
                ""
            };
            let path = if key_in_credentials || !in_config {
                credentials_path
            } else {
                config_path
            };
            Asset::new(format!("aws:{name}"), name.clone(), "AWS")
                .path(path)
                .fact_opt(FactKey::Account, account)
                .fact(FactKey::SignIn, sign_in)
                .fact_opt(
                    FactKey::Role,
                    get("sso_role_name")
                        .or_else(|| role.and_then(|r| r.rsplit('/').next().map(str::to_string))),
                )
                .fact_opt(FactKey::Region, get("region"))
                .tag_if(key_in_file, TagKey::CredentialsInFile)
        })
        .collect()
}

pub(super) fn google_cloud(dir: &Path, found: &mut Found) {
    let active = std::fs::read_to_string(dir.join("active_config"))
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "default".to_string());
    let configs = dir.join("configurations");
    if let Ok(entries) = std::fs::read_dir(&configs) {
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for path in files {
            let Some(name) = file_name(&path).strip_prefix("config_").map(str::to_string) else {
                continue;
            };
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some(a) = gcloud_configuration(&name, &text, name == active, &path) {
                found.assets.push(a);
            }
        }
    }
    let adc = dir.join("application_default_credentials.json");
    if let Some(doc) = crate::files::read_json::<Value>(&adc) {
        let kind = doc.get("type").and_then(Value::as_str).unwrap_or_default();
        let who = doc
            .get("client_email")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| "Application Default Credentials".to_string());
        found.assets.push(
            Asset::new("gcloud:adc", who, "Google Cloud")
                .path(&adc)
                .fact(
                    FactKey::SignIn,
                    match kind {
                        "service_account" => "Service account key",
                        "authorized_user" => "Application Default Credentials",
                        "external_account" => "Workload identity",
                        other => other,
                    },
                )
                .tag_if(
                    kind == "service_account" || kind == "authorized_user",
                    TagKey::CredentialsInFile,
                ),
        );
    }
}

fn gcloud_configuration(name: &str, text: &str, active: bool, path: &Path) -> Option<Asset> {
    let sections = ini_sections(text);
    let get = |section: &str, key: &str| {
        sections
            .iter()
            .filter(|(s, _)| s == section)
            .find_map(|(_, p)| ini_value(p, key).map(str::to_string))
    };
    let account = get("core", "account")?;
    Some(
        Asset::new(format!("gcloud:{name}"), account, "Google Cloud")
            .path(path)
            .fact(FactKey::Profile, name)
            .fact_opt(FactKey::Project, get("core", "project"))
            .fact_opt(FactKey::Region, get("compute", "region"))
            .tag_if(active, TagKey::Current),
    )
}

/// `azureProfile.json`: subscriptions, each with the user signed in to it.
pub(super) fn azure(text: &str, path: &Path) -> Vec<Asset> {
    let Ok(doc) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };
    let subs = doc
        .get("subscriptions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut users: Vec<(String, Vec<String>, bool)> = Vec::new();
    for s in &subs {
        let user = s
            .pointer("/user/name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let name = s
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let default = s.get("isDefault").and_then(Value::as_bool).unwrap_or(false);
        match users.iter_mut().find(|(u, _, _)| *u == user) {
            Some(u) => {
                u.1.push(name);
                u.2 |= default;
            }
            None => users.push((user, vec![name], default)),
        }
    }
    users
        .into_iter()
        .filter(|(u, _, _)| !u.is_empty())
        .map(|(user, subs, default)| {
            Asset::new(format!("azure:{user}"), user, "Azure")
                .path(path)
                .fact(FactKey::Subscriptions, subs.join(", "))
                .tag_if(default, TagKey::Current)
        })
        .collect()
}

/// `~/.kube/config`: one asset per context, noting a user whose token, key
/// or password is written into the file.
pub(super) fn kubernetes(text: &str, path: &Path) -> Vec<Asset> {
    let current = crate::files::yaml_get_top(text, "current-context");
    let contexts = yaml_list(text, "contexts");
    let users = yaml_list(text, "users");
    let embedded = |user: &str| {
        users.iter().any(|u| {
            u.iter().any(|(k, v)| k == "name" && v == user)
                && u.iter()
                    .any(|(k, _)| ["token", "client-key-data", "password"].contains(&k.as_str()))
        })
    };
    contexts
        .iter()
        .filter_map(|c| {
            let get = |key: &str| c.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
            let name = get("name")?;
            let user = get("user");
            Some(
                Asset::new(format!("kube:{name}"), name.clone(), "Kubernetes")
                    .path(path)
                    .fact_opt(FactKey::Cluster, get("cluster"))
                    .fact_opt(FactKey::User, user.clone())
                    .fact_opt(FactKey::Namespace, get("namespace"))
                    .tag_if(current.as_deref() == Some(name.as_str()), TagKey::Current)
                    .tag_if(
                        user.as_deref().is_some_and(embedded),
                        TagKey::CredentialsInFile,
                    ),
            )
        })
        .collect()
}

/// The items of a top-level YAML list of mappings (`contexts:`), each as its
/// `key: value` scalars at any depth. Enough for kubeconfig, which tools write
/// in one shape.
fn yaml_list(text: &str, key: &str) -> Vec<Vec<(String, String)>> {
    let mut out: Vec<Vec<(String, String)>> = Vec::new();
    let mut inside = false;
    for raw in text.lines() {
        if raw.trim().is_empty() || raw.trim_start().starts_with('#') {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        if indent == 0 && !raw.starts_with('-') {
            inside = raw.trim_end() == format!("{key}:");
            continue;
        }
        if !inside {
            continue;
        }
        let mut content = raw.trim();
        if let Some(rest) = content
            .strip_prefix("- ")
            .or_else(|| (content == "-").then_some(""))
        {
            if indent <= 2 {
                out.push(Vec::new());
            }
            content = rest.trim();
        }
        if let (Some(item), Some((k, v))) = (out.last_mut(), content.split_once(':')) {
            let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
            if !v.is_empty() {
                item.push((k.trim().to_string(), v.to_string()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::identities::{facts, p, tags};

    #[test]
    fn aws_profiles_from_both_files_without_keys() {
        let config = "[default]\nregion = us-east-1\n[profile prod]\nsso_session = corp\nsso_account_id = 123456789012\nsso_role_name = Admin\n[sso-session corp]\nsso_region = us-east-1\n[profile ci]\nrole_arn = arn:aws:iam::210987654321:role/deploy\nsource_profile = default\n";
        let credentials = "[default]\naws_access_key_id = AKIAEXAMPLE\naws_secret_access_key = SECRETEXAMPLE\n[legacy]\naws_access_key_id = AKIA2\naws_secret_access_key = S2\n";
        let list = aws_profiles(config, Path::new("/c"), credentials, Path::new("/k"));
        let names: Vec<&str> = list.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["default", "prod", "ci", "legacy"]);
        assert_eq!(list[0].fact_value(FactKey::SignIn), Some("Access key"));
        assert_eq!(tags(&list[0]), ["credentialsInFile"]);
        assert_eq!(list[0].path.as_deref(), Some(Path::new("/k")));
        assert_eq!(list[1].fact_value(FactKey::SignIn), Some("SSO"));
        assert_eq!(list[1].fact_value(FactKey::Account), Some("123456789012"));
        assert_eq!(list[1].fact_value(FactKey::Role), Some("Admin"));
        assert_eq!(list[2].fact_value(FactKey::Account), Some("210987654321"));
        assert_eq!(list[2].fact_value(FactKey::Role), Some("deploy"));
        assert_eq!(list[3].path.as_deref(), Some(Path::new("/k")));
        for a in &list {
            let all = format!("{a:?}");
            assert!(!all.contains("SECRET") && !all.contains("AKIA"));
        }
    }

    #[test]
    fn gcloud_configuration_needs_an_account() {
        let a = gcloud_configuration(
            "work",
            "[core]\naccount = ada@corp.com\nproject = p1\n[compute]\nregion = europe-west1\n",
            true,
            &p(),
        )
        .unwrap();
        assert_eq!(a.name, "ada@corp.com");
        assert_eq!(facts(&a)[1], ("project".into(), "p1".into()));
        assert_eq!(tags(&a), ["current"]);
        assert!(gcloud_configuration("x", "[core]\nproject = p\n", false, &p()).is_none());
    }

    #[test]
    fn azure_users_with_their_subscriptions() {
        let text = "\u{feff}{\"subscriptions\":[{\"name\":\"Dev\",\"isDefault\":true,\"user\":{\"name\":\"ada@corp.com\"}},{\"name\":\"Prod\",\"isDefault\":false,\"user\":{\"name\":\"ada@corp.com\"}}]}";
        let list = azure(text, &p());
        assert_eq!(list.len(), 1);
        assert_eq!(
            list[0].fact_value(FactKey::Subscriptions),
            Some("Dev, Prod")
        );
        assert_eq!(tags(&list[0]), ["current"]);
    }

    #[test]
    fn kube_contexts_and_embedded_credentials() {
        let text = "apiVersion: v1\nclusters:\n- cluster:\n    server: https://x\n  name: kind-kind\ncontexts:\n- context:\n    cluster: kind-kind\n    user: kind-kind\n  name: kind-kind\n- context:\n    cluster: eks\n    namespace: web\n    user: eks-user\n  name: prod\ncurrent-context: prod\nkind: Config\nusers:\n- name: kind-kind\n  user:\n    client-certificate-data: AAA\n    client-key-data: BBB\n- name: eks-user\n  user:\n    exec:\n      command: aws\n";
        let list = kubernetes(text, &p());
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "kind-kind");
        assert_eq!(tags(&list[0]), ["credentialsInFile"]);
        assert_eq!(list[1].fact_value(FactKey::Namespace), Some("web"));
        assert_eq!(tags(&list[1]), ["current"]);
    }
}
