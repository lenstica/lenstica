//! SSH private keys without a passphrase.

use std::path::Path;

use lenstica_lens::{Category, Finding, Severity, tilde, topic};

use crate::Out;
use crate::util::{at, base64_decode, read};

/// `Some(true)` when the key needs a passphrase, `None` when it is not a private key.
fn key_is_encrypted(src: &str) -> Option<bool> {
    if !src.contains("PRIVATE KEY-----") {
        return None;
    }
    if src.contains("BEGIN OPENSSH PRIVATE KEY") {
        let body: String = src.lines().filter(|l| !l.starts_with("-----")).collect();
        let bytes = base64_decode(&body)?;
        let rest = bytes.strip_prefix(b"openssh-key-v1\0")?;
        let len = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let cipher = rest.get(4..4 + len)?;
        return Some(cipher != b"none");
    }
    Some(src.contains("ENCRYPTED"))
}

pub(crate) fn ssh(home: &Path, out: &mut Out) {
    let dir = home.join(".ssh");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        out.passing.push("SSH: no ~/.ssh folder".to_string());
        return;
    };
    let mut bare = Vec::new();
    let mut protected = 0;
    for path in entries.flatten().map(|e| e.path()).filter(|p| p.is_file()) {
        let Some(src) = read(&path) else { continue };
        match key_is_encrypted(&src) {
            Some(false) => bare.push(path),
            Some(true) => protected += 1,
            None => {}
        }
    }
    for path in &bare {
        out.findings.push(
            Finding::new(format!("ssh-key|{}", tilde(path)), Severity::High, Category::Secrets, format!("SSH key without a passphrase: {}", tilde(path))).topic(topic::EXPOSED)
                .detail("Anything running as you can copy it and use it anywhere until you remove it from every server and Git host.")
                .remedy(format!(
                    "Add a passphrase (`ssh-keygen -p -f {}`) and keep it in the agent/keychain, or move to a key that cannot leave the machine: \
                     a Secure Enclave key (e.g. Secretive) or a hardware key (`ssh-keygen -t ed25519-sk`).",
                    tilde(path)
                ))
                .at(at(path)),
        );
    }
    match (bare.is_empty(), protected) {
        (false, _) => {}
        (true, 0) => out
            .passing
            .push("SSH: no private keys in ~/.ssh".to_string()),
        (true, 1) => out
            .passing
            .push("SSH: 1 private key, passphrase-protected".to_string()),
        (true, n) => out
            .passing
            .push(format!("SSH: {n} private keys, all passphrase-protected")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
