//! SSH private keys without a passphrase.

use crate::*;

/// `Some(true)` when the key needs a passphrase, `None` when it is not a private key.
pub(crate) fn key_is_encrypted(src: &str) -> Option<bool> {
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
