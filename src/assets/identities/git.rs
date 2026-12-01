//! Who commits: git's author, globally and in each repository's own
//! config, and the accounts the GitHub CLI is signed in to.

use std::path::{Path, PathBuf};

use crate::assets::discover::{Ctx, Found};
use crate::assets::model::Asset;
use crate::assets::parse::{file_name, ini_sections, ini_value};
use crate::assets::vocabulary::{FactKey, TagKey};
use crate::paths::home;

pub(super) fn git(ctx: &Ctx, found: &mut Found) {
    let Some(git) = ctx.find("git") else { return };
    let Ok(out) = ctx.run(
        &git,
        &[
            "config",
            "--global",
            "--includes",
            "--get-regexp",
            r"^(user\.|commit\.gpgsign|gpg\.format)",
        ],
    ) else {
        return;
    };
    let path = home().join(".gitconfig");
    let global = git_identity(&out.stdout, &path);
    let global_email = global
        .as_ref()
        .and_then(|a| a.fact_value(FactKey::Email).map(str::to_lowercase));
    if let Some(a) = global {
        found.assets.push(a);
    }
    // A repository can commit as someone else: its own `[user]` in .git/config.
    let cfg = ctx.cfg;
    let repos = crate::scan::repositories(&cfg.scan_roots(), cfg.scan.max_depth, &ctx.search);
    let configs: Vec<(PathBuf, String)> = repos
        .iter()
        .filter(|r| r.worktree_of.is_none())
        .filter_map(|r| {
            let config = r.path.join(".git").join("config");
            Some((r.path.clone(), std::fs::read_to_string(config).ok()?))
        })
        .collect();
    found
        .assets
        .extend(repo_identities(&configs, global_email.as_deref()));
}

/// The authors set in repositories' own configs, one per person, each saying
/// which repositories use it; none that is the global author again.
fn repo_identities(configs: &[(PathBuf, String)], global_email: Option<&str>) -> Vec<Asset> {
    let mut people: Vec<(Option<String>, Option<String>, Vec<&Path>)> = Vec::new();
    for (repo, text) in configs {
        let mut name = None;
        let mut email = None;
        for (section, pairs) in ini_sections(text) {
            if section.trim().eq_ignore_ascii_case("user") {
                name = ini_value(&pairs, "name").map(str::to_string).or(name);
                email = ini_value(&pairs, "email").map(str::to_string).or(email);
            }
        }
        if name.is_none() && email.is_none() {
            continue;
        }
        let same = |e: &Option<String>| e.as_deref().map(str::to_lowercase);
        if email.is_some() && same(&email).as_deref() == global_email {
            continue;
        }
        match people
            .iter_mut()
            .find(|p| same(&p.1) == same(&email) && p.0 == name)
        {
            Some(p) => p.2.push(repo),
            None => people.push((name, email, vec![repo.as_path()])),
        }
    }
    people
        .into_iter()
        .map(|(name, email, repos)| {
            let id = format!(
                "git|{}",
                email.clone().or_else(|| name.clone()).unwrap_or_default()
            );
            let shown = name.or_else(|| email.clone()).unwrap_or_default();
            let names: Vec<String> = repos.iter().map(|r| file_name(r)).collect();
            Asset::new(id, shown, "Git")
                .path(repos[0].join(".git").join("config"))
                .fact_opt(FactKey::Email, email)
                .fact(FactKey::SetIn, names.join(", "))
        })
        .collect()
}

fn git_identity(listing: &str, path: &Path) -> Option<Asset> {
    let get = |key: &str| {
        listing
            .lines()
            .filter_map(|l| l.split_once(' '))
            .filter(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.trim().to_string())
            .next_back()
    };
    let name = get("user.name");
    let email = get("user.email");
    if name.is_none() && email.is_none() {
        return None;
    }
    let signs = get("commit.gpgsign").is_some_and(|v| v == "true");
    let signing = match (signs, get("gpg.format").as_deref()) {
        (false, _) => "off",
        (true, Some("ssh")) => "SSH key",
        (true, Some("x509")) => "X.509 certificate",
        (true, _) => "GPG key",
    };
    let shown = name.or_else(|| email.clone()).unwrap_or_default();
    Some(
        Asset::new("git", shown, "Git")
            .path(path)
            .fact_opt(FactKey::Email, email)
            .fact(FactKey::Signing, signing),
    )
}
/// `hosts.yml`: each host, its accounts (`users:`), the active one (`user:`),
/// and an `oauth_token:` when the token is in the file rather than the keychain.
pub(super) fn github(text: &str, path: &Path) -> Vec<Asset> {
    struct Host {
        name: String,
        active: Option<String>,
        users: Vec<(String, bool)>,
        token_in_file: bool,
    }
    let mut hosts: Vec<Host> = Vec::new();
    let mut in_users = false;
    for raw in text.lines() {
        let line = raw.trim_end();
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let content = line.trim();
        if indent == 0 {
            if let Some(name) = content.strip_suffix(':') {
                hosts.push(Host {
                    name: name.trim_matches(|c| c == '"' || c == '\'').to_string(),
                    active: None,
                    users: Vec::new(),
                    token_in_file: false,
                });
            }
            in_users = false;
            continue;
        }
        let Some(host) = hosts.last_mut() else {
            continue;
        };
        let (key, value) = content
            .split_once(':')
            .map_or((content, ""), |(k, v)| (k.trim(), v.trim()));
        if in_users && indent > 4 {
            if indent <= 8 && value.is_empty() {
                host.users.push((key.to_string(), false));
            } else if key == "oauth_token"
                && !value.is_empty()
                && let Some(u) = host.users.last_mut()
            {
                u.1 = true;
            }
            continue;
        }
        in_users = key == "users" && value.is_empty();
        match key {
            "user" if !value.is_empty() => host.active = Some(value.to_string()),
            "oauth_token" if !value.is_empty() => host.token_in_file = true,
            _ => {}
        }
    }
    let mut out = Vec::new();
    for host in hosts {
        let mut users = host.users.clone();
        if let Some(active) = &host.active
            && !users.iter().any(|(u, _)| u == active)
        {
            users.push((active.clone(), false));
        }
        for (user, own_token) in users {
            let current = host.active.as_deref() == Some(user.as_str());
            out.push(
                Asset::new(
                    format!("gh:{}:{user}", host.name),
                    user.clone(),
                    "GitHub CLI",
                )
                .path(path)
                .fact(FactKey::Host, &host.name)
                .tag_if(current, TagKey::Current)
                .tag_if(
                    own_token || (current && host.token_in_file),
                    TagKey::CredentialsInFile,
                ),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::identities::{p, tags};

    #[test]
    fn authors_set_in_repositories() {
        let configs = vec![
            (
                PathBuf::from("/code/work"),
                "[core]\n\tbare = false\n[user]\n\tname = Ada Work\n\temail = ada@work.example\n"
                    .to_string(),
            ),
            (
                PathBuf::from("/code/api"),
                "[user]\n\tname = Ada Work\n\temail = ADA@work.example\n".to_string(),
            ),
            (
                PathBuf::from("/code/home"),
                "[user]\n\temail = ada@example.com\n".to_string(),
            ),
            (
                PathBuf::from("/code/plain"),
                "[core]\n\tbare = false\n".to_string(),
            ),
        ];
        let list = repo_identities(&configs, Some("ada@example.com"));
        assert_eq!(list.len(), 1, "the global author is not listed again");
        assert_eq!(list[0].name, "Ada Work");
        assert_eq!(list[0].fact_value(FactKey::SetIn), Some("work, api"));
    }

    #[test]
    fn git_author_and_signing() {
        let a = git_identity(
            "user.name Ada\nuser.email ada@example.com\ncommit.gpgsign true\ngpg.format ssh\n",
            &p(),
        )
        .unwrap();
        assert_eq!(a.name, "Ada");
        assert_eq!(a.fact_value(FactKey::Email), Some("ada@example.com"));
        assert_eq!(a.fact_value(FactKey::Signing), Some("SSH key"));
        assert!(git_identity("", &p()).is_none());
    }

    #[test]
    fn github_accounts_and_tokens_in_the_file() {
        let text = "github.com:\n    users:\n        ada:\n            oauth_token: gho_secret\n        bob:\n    git_protocol: https\n    user: bob\nghe.example.com:\n    user: carol\n    oauth_token: x\n";
        let list = github(text, &p());
        let names: Vec<&str> = list.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["ada", "bob", "carol"]);
        assert_eq!(tags(&list[0]), ["credentialsInFile"]);
        assert_eq!(tags(&list[1]), ["current"]);
        assert_eq!(tags(&list[2]), ["current", "credentialsInFile"]);
        for a in &list {
            assert!(!format!("{a:?}").contains("gho_secret"));
        }
    }
}
