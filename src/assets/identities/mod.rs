//! The accounts this machine can act as: git's author, SSH keys, and the
//! signed-in accounts of cloud, registry and AI tools. Only names are read:
//! a token, password or private key is never kept, only whether one is
//! stored in a file (where anything that can read the file can take it).

mod ai;
mod cloud;
mod git;
mod registries;
mod ssh;

use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;

use lenstica_lens::locations;

use super::discover::{Ctx, Found};
use super::model::Asset;
use crate::paths::home;
use ai::{claude_code, codex};
use cloud::{aws, azure, google_cloud, kubernetes};
use git::{git, github};
use registries::{crates, docker, netrc, npm, pypi};
use ssh::ssh;

pub(super) fn discover(ctx: &Ctx, found: &mut Found) {
    let h = home();
    git(ctx, found);
    ssh(&h.join(".ssh"), found);
    read(&locations::gh_dir().join("hosts.yml"), found, github);
    aws(found);
    google_cloud(&locations::gcloud_dir(), found);
    read(&h.join(".azure/azureProfile.json"), found, azure);
    for config in locations::kube_configs() {
        read(&config, found, kubernetes);
    }
    read(&locations::docker_dir().join("config.json"), found, docker);
    read(&locations::npmrc(), found, npm);
    read(&h.join(".pypirc"), found, pypi);
    let cargo = locations::cargo_home();
    for name in ["credentials.toml", "credentials"] {
        read(&cargo.join(name), found, crates);
    }
    read(&h.join(".netrc"), found, netrc);
    read(&locations::claude_json(), found, claude_code);
    read(&h.join(".codex/auth.json"), found, codex);
}

/// Parse a file that may not exist; its parser gets the text and the path.
fn read(path: &Path, found: &mut Found, parse: fn(&str, &Path) -> Vec<Asset>) {
    if let Ok(text) = std::fs::read_to_string(path) {
        found.assets.extend(parse(&text, path));
    }
}

#[cfg(test)]
fn p() -> PathBuf {
    PathBuf::from("/x")
}

#[cfg(test)]
fn facts(a: &Asset) -> Vec<(String, String)> {
    a.facts
        .iter()
        .map(|f| (f.key.id().to_string(), f.value.clone()))
        .collect()
}

#[cfg(test)]
fn tags(a: &Asset) -> Vec<&str> {
    a.tags.iter().map(|t| t.key.id()).collect()
}
