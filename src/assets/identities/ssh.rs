//! SSH keys: which there are, their type and comment, and whether one
//! is unprotected. The key itself is never read past its header.

use std::path::{Path, PathBuf};

use crate::assets::discover::Found;
use crate::assets::model::Asset;
use crate::assets::parse::file_name;
use crate::assets::vocabulary::FactKey;

/// Every key pair in `~/.ssh`: public keys, and private keys without one.
pub(super) fn ssh(dir: &Path, found: &mut Found) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    for path in &files {
        let name = file_name(path);
        if let Some(stem) = name.strip_suffix(".pub") {
            let Ok(text) = std::fs::read_to_string(path) else {
                continue;
            };
            let private = dir.join(stem);
            let mut words = text.split_whitespace();
            let kind = words.next().unwrap_or_default();
            let _key = words.next();
            let comment: Vec<&str> = words.collect();
            found.assets.push(
                Asset::new(format!("ssh:{stem}"), stem, "SSH")
                    .path(if private.is_file() {
                        private
                    } else {
                        path.clone()
                    })
                    .fact(FactKey::KeyType, key_type(kind))
                    .fact(FactKey::Comment, comment.join(" ")),
            );
        } else if !files.iter().any(|p| file_name(p) == format!("{name}.pub"))
            && is_private_key(path)
        {
            found
                .assets
                .push(Asset::new(format!("ssh:{name}"), name.clone(), "SSH").path(path.clone()));
        }
    }
}

/// `ssh-ed25519` -> `Ed25519`; a security key (`sk-…`) says so.
fn key_type(kind: &str) -> String {
    let hardware = kind.starts_with("sk-");
    let base = match kind.trim_start_matches("sk-") {
        k if k.starts_with("ssh-ed25519") => "Ed25519",
        k if k.starts_with("ssh-rsa") => "RSA",
        k if k.starts_with("ecdsa-") => "ECDSA",
        k if k.starts_with("ssh-dss") => "DSA",
        other => other,
    };
    if hardware {
        format!("{base} (security key)")
    } else {
        base.to_string()
    }
}

/// Only the start of the file is read: `-----BEGIN … PRIVATE KEY-----`.
fn is_private_key(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 100];
    let Ok(n) = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)) else {
        return false;
    };
    let first = String::from_utf8_lossy(&head[..n]);
    let first = first.lines().next().unwrap_or_default();
    first.starts_with("-----BEGIN") && first.contains("PRIVATE KEY")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_key_types() {
        assert_eq!(key_type("ssh-ed25519"), "Ed25519");
        assert_eq!(
            key_type("sk-ssh-ed25519@openssh.com"),
            "Ed25519 (security key)"
        );
        assert_eq!(key_type("ecdsa-sha2-nistp256"), "ECDSA");
    }
}
