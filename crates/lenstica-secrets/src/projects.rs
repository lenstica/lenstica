//! .env and settings files in projects and their worktrees.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use lenstica_lens::{Category, Exclude, Finding, Severity, tilde, topic};
use serde_json::Value;
use walkdir::WalkDir;

use crate::Out;
use crate::rules::{env_name, is_secret, token_kind};
use crate::util::{at, capitalized, cut, list, read, short};

pub(crate) const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    "coverage",
    "vendor",
    "venv",
    "env",
    "__pycache__",
    "site-packages",
    "bower_components",
    "Pods",
    "DerivedData",
    "Library",
];

pub(crate) fn skip_dir(name: &str) -> bool {
    name.starts_with('.') || SKIP_DIRS.contains(&name)
}

pub(crate) fn env_file(name: &str) -> bool {
    (name == ".env" || name.starts_with(".env."))
        && ![
            ".example",
            ".sample",
            ".template",
            ".defaults",
            ".dist",
            ".schema",
        ]
        .iter()
        .any(|s| name.ends_with(s))
}

/// Secrets are small files; anything bigger is not one of these.
pub(crate) const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// `name` ends with `suffix`, ignoring ASCII case (`KEY.PEM`).
pub(crate) fn ends_with_ci(name: &str, suffix: &str) -> bool {
    name.len()
        .checked_sub(suffix.len())
        .and_then(|start| name.get(start..))
        .is_some_and(|end| end.eq_ignore_ascii_case(suffix))
}

pub(crate) fn interesting(name: &str) -> bool {
    env_file(name)
        || (name.starts_with("appsettings") && ends_with_ci(name, ".json"))
        || name == "secrets.json"
        || [".tfstate", ".pem", ".key", ".p12", ".pfx"]
            .iter()
            .any(|ext| ends_with_ci(name, ext))
        || (ends_with_ci(name, ".json")
            && (name.contains("credential")
                || name.contains("service-account")
                || name.contains("serviceaccount")))
}

/// What a file exposes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Found {
    /// The settings or variables holding secrets.
    Names(BTreeSet<String>),
    /// The file itself is the secret (a key, a certificate bundle, Terraform state).
    WholeFile(&'static str),
}

impl Found {
    fn describe(&self, max: usize) -> String {
        match self {
            Found::Names(names) => list(names, max),
            Found::WholeFile(what) => (*what).to_string(),
        }
    }
}

pub(crate) fn file_secrets(name: &str, src: &str) -> Option<Found> {
    if env_file(name) {
        let mut found = BTreeSet::new();
        for line in src.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
            let line = line.strip_prefix("export ").unwrap_or(line);
            if let Some((k, v)) = line.split_once('=')
                && let k = k.trim()
                && env_name(k)
                && is_secret(k, v)
            {
                found.insert(k.to_string());
            }
        }
        (!found.is_empty()).then_some(Found::Names(found))
    } else if ends_with_ci(name, ".json") {
        let mut found = BTreeSet::new();
        if let Ok(doc) = serde_json::from_str::<Value>(src) {
            json_secrets(&doc, "", &mut found);
        }
        (!found.is_empty()).then_some(Found::Names(found))
    } else if ends_with_ci(name, ".tfstate") {
        (src.contains("\"sensitive_attributes\"")
            || src.contains("\"password\"")
            || src.contains("\"secret"))
        .then_some(Found::WholeFile(
            "Terraform state (holds resource secrets in plain text)",
        ))
    } else if ends_with_ci(name, ".p12") || ends_with_ci(name, ".pfx") {
        Some(Found::WholeFile("certificate bundle with a private key"))
    } else if src.contains("PRIVATE KEY-----") {
        Some(Found::WholeFile("private key"))
    } else {
        None
    }
}

pub(crate) fn json_secrets(v: &Value, path: &str, found: &mut BTreeSet<String>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                // The path is shown, so a key that could itself be a secret
                // (a token used as a key, a URL with a password) is shown as […].
                let k = if env_name(k) && token_kind(k).is_none() {
                    k.as_str()
                } else {
                    "[…]"
                };
                let p = if path.is_empty() {
                    k.to_string()
                } else {
                    format!("{path}.{k}")
                };
                json_secrets(child, &p, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|i| json_secrets(i, path, found)),
        Value::String(s) => {
            let leaf = path.rsplit('.').next().unwrap_or(path);
            let lower = s.to_ascii_lowercase();
            let connection = lower.contains("password=") && !lower.contains("password=;");
            if is_secret(leaf, s) || connection {
                found.insert(path.to_string());
            }
        }
        _ => {}
    }
}

/// Several key files in one folder (`certs/{a,b,c}.key`), or in sibling
/// folders (`vpn-users/<person>/<person>.key`), read better as one finding
/// about that folder.
pub(crate) fn collapse_siblings(
    groups: BTreeMap<(String, Found), Vec<PathBuf>>,
) -> BTreeMap<(String, Found), Vec<PathBuf>> {
    const MIN_FILES: usize = 3;
    // The folder and the one above it, nearest first.
    let folders = |p: &Path| -> Vec<PathBuf> {
        p.ancestors()
            .skip(1)
            .take(2)
            .map(Path::to_path_buf)
            .collect()
    };
    let single = |found: &Found, copies: &[PathBuf]| {
        matches!(found, Found::WholeFile(_)) && copies.len() == 1
    };
    let mut per_folder: BTreeMap<(PathBuf, Found), usize> = BTreeMap::new();
    for ((_, found), copies) in &groups {
        if single(found, copies) {
            for dir in folders(&copies[0]) {
                *per_folder.entry((dir, found.clone())).or_default() += 1;
            }
        }
    }
    let mut out: BTreeMap<(String, Found), Vec<PathBuf>> = BTreeMap::new();
    for ((rel, found), copies) in groups {
        let target = single(&found, &copies)
            .then(|| {
                folders(&copies[0]).into_iter().find(|dir| {
                    per_folder
                        .get(&(dir.clone(), found.clone()))
                        .is_some_and(|n| *n >= MIN_FILES)
                })
            })
            .flatten();
        let rel = target.map_or(rel, |dir| format!("{}/*", tilde(&dir)));
        out.entry((rel, found)).or_default().extend(copies);
    }
    out
}

/// The main checkout a worktree belongs to (its `.git` file points into
/// `<main>/.git/worktrees/<name>`), or `repo` itself.
pub(crate) fn main_checkout(repo: &Path) -> PathBuf {
    std::fs::read_to_string(repo.join(".git"))
        .ok()
        .and_then(|text| {
            let gitdir = repo.join(text.trim().strip_prefix("gitdir:")?.trim());
            let worktrees = gitdir.parent()?;
            (worktrees.file_name()? == "worktrees")
                .then(|| worktrees.parent()?.parent().map(Path::to_path_buf))
                .flatten()
        })
        .unwrap_or_else(|| repo.to_path_buf())
}

/// Whether a path names production (`.env.prod`, `deploy/production/`),
/// by whole words so `product-site` does not count.
/// A file as a person names it: its name, after its folder when it has one
/// (`apis/.env`); long generated folder names (hashes) are shortened.
pub(crate) fn nearby(path: &Path) -> String {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    match parts.as_slice() {
        [] => String::new(),
        [name] => cut(name, 40),
        [.., folder, name] => format!("{}/{}", short(folder), cut(name, 40)),
    }
}

pub(crate) fn production(path: &str) -> bool {
    path.split(['/', '\\', '.', '-', '_'])
        .any(|w| w.eq_ignore_ascii_case("prod") || w.eq_ignore_ascii_case("production"))
}

/// The repository root above `dir` (where `.git` is), to group copies of the
/// same file across worktrees.
pub(crate) fn repo_root(
    dir: &Path,
    cache: &mut HashMap<PathBuf, Option<PathBuf>>,
) -> Option<PathBuf> {
    if let Some(hit) = cache.get(dir) {
        return hit.clone();
    }
    let found = if dir.join(".git").exists() {
        Some(dir.to_path_buf())
    } else {
        dir.parent().and_then(|p| repo_root(p, cache))
    };
    cache.insert(dir.to_path_buf(), found.clone());
    found
}

pub(crate) fn project_files(roots: &[PathBuf], exclude: &Exclude, max_depth: usize, out: &mut Out) {
    let mut seen_files = BTreeSet::new();
    let mut repos = HashMap::new();
    // (path in the main checkout, what is exposed) -> every copy, across worktrees.
    let mut groups: BTreeMap<(String, Found), Vec<PathBuf>> = BTreeMap::new();
    let mut scanned = 0usize;
    for root in roots.iter().filter(|r| r.is_dir() && !exclude.skips(r)) {
        let walker = WalkDir::new(root)
            .max_depth(max_depth)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                e.depth() == 0
                    || !(e.file_type().is_dir()
                        && (skip_dir(&e.file_name().to_string_lossy()) || exclude.skips(e.path())))
            });
        for entry in walker.flatten().filter(|e| e.file_type().is_file()) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !interesting(&name) || !seen_files.insert(entry.path().to_path_buf()) {
                continue;
            }
            if !entry.metadata().is_ok_and(|m| m.len() <= MAX_FILE_BYTES) {
                continue;
            }
            scanned += 1;
            let Some(src) = read(entry.path()) else {
                continue;
            };
            let Some(found) = file_secrets(&name, &src) else {
                continue;
            };
            let path = entry.path().to_path_buf();
            // Copies in worktrees of one repository group under its main checkout;
            // the same file name in an unrelated repository is a separate finding.
            let rel = path
                .parent()
                .and_then(|d| repo_root(d, &mut repos))
                .and_then(|r| {
                    let inside = path.strip_prefix(&r).ok()?;
                    Some(tilde(&main_checkout(&r).join(inside)))
                })
                .unwrap_or_else(|| tilde(&path));
            groups.entry((rel, found)).or_default().push(path);
        }
    }
    for ((rel, found), copies) in collapse_siblings(groups) {
        let whole_file = matches!(found, Found::WholeFile(_));
        let severity = if production(&rel) || whole_file {
            Severity::High
        } else {
            Severity::Medium
        };
        let collapsed = rel.ends_with("/*");
        // The title says what is exposed, then where in plain words: the file
        // (with its folder when not at the top of its project) and the project.
        // Full paths stay in the locations.
        let first = &copies[0];
        let root = first.parent().and_then(|d| repo_root(d, &mut repos));
        let place = if collapsed {
            let dir = rel.trim_end_matches("/*");
            format!("{}/", short(dir.rsplit(['/', '\\']).next().unwrap_or(dir)))
        } else {
            let inside = root
                .as_ref()
                .and_then(|r| first.strip_prefix(r).ok())
                .unwrap_or(first);
            nearby(inside)
        };
        let mut context: Vec<String> = root
            .as_ref()
            .and_then(|r| {
                main_checkout(r)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
            })
            .into_iter()
            .collect();
        match (copies.len(), collapsed) {
            (1, _) => {}
            (n, true) => context.push(format!("{n} files")),
            (n, false) => context.push(format!("{n} copies")),
        }
        let context = if context.is_empty() {
            String::new()
        } else {
            format!(" ({})", context.join(", "))
        };
        let title = match &found {
            Found::WholeFile(what) => format!("{} in {place}{context}", capitalized(what)),
            Found::Names(names) => format!(
                "{} {} in {place}{context}",
                names.len(),
                if names.len() == 1 {
                    "secret"
                } else {
                    "secrets"
                }
            ),
        };
        let remedy = if collapsed {
            "Keys belong in a secret manager or on the machines that use them, not in a working directory. \
             Move or delete them, and revoke any that are no longer needed."
        } else if copies.len() > 1 {
            "Every copy is another file to steal: remove worktrees you no longer use, and load secrets at run time \
             (`op run --env-file`, aws-vault, Doppler) instead of copying them into each checkout."
        } else {
            "Load secrets at run time from a secret manager instead of keeping them in the file, and rotate any that were ever committed."
        };
        let mut f = Finding::new(
            format!("file|{rel}|{}", found.describe(100)),
            severity,
            Category::Secrets,
            title,
        )
        .topic(topic::EXPOSED)
        .detail(match &found {
            Found::WholeFile(what) => (*what).to_string(),
            Found::Names(names) => format!("Names: {}", list(names, 12)),
        })
        .remedy(remedy);
        for p in &copies {
            f = f.at(at(p));
        }
        out.findings.push(f);
    }
    out.passing.push(format!(
        "Looked at {scanned} .env, settings and key files under {} directories",
        roots.len()
    ));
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

    #[test]
    fn production_folders_by_name_not_by_prefix() {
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
