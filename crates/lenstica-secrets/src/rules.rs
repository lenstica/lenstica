//! What looks like a secret: known token shapes, and setting and variable names.

use std::sync::OnceLock;

use regex::Regex;

pub(crate) fn token_patterns() -> &'static [(&'static str, Regex)] {
    static PATTERNS: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            (
                "GitHub token",
                r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{36,}",
            ),
            ("GitHub token", r"\bgithub_pat_[A-Za-z0-9_]{60,}"),
            ("npm token", r"\bnpm_[A-Za-z0-9]{36}\b"),
            ("AWS access key", r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b"),
            ("Anthropic API key", r"\bsk-ant-[A-Za-z0-9_-]{20,}"),
            // Project, service-account and admin keys, or legacy alphanumeric
            // ones; `sk-ant-` (Anthropic) fits neither.
            (
                "OpenAI API key",
                r"\bsk-(?:proj|svcacct|admin)-[A-Za-z0-9_-]{20,}|\bsk-[A-Za-z0-9]{32,}",
            ),
            ("Slack token", r"\bxox[abposr]-[A-Za-z0-9-]{10,}"),
            ("Stripe live key", r"\b(?:sk|rk)_live_[A-Za-z0-9]{20,}"),
            ("Google API key", r"\bAIza[0-9A-Za-z_-]{35}"),
            ("GitLab token", r"\bglpat-[A-Za-z0-9_-]{20,}"),
            ("private key", r"-----BEGIN [A-Z ]*PRIVATE KEY-----"),
            (
                "URL with a password",
                r"\b[a-z][a-z0-9+.-]*://[^\s:/@]+:[^\s@/]{3,}@[^\s/]+",
            ),
        ]
        .into_iter()
        .map(|(name, re)| (name, Regex::new(re).expect("valid pattern")))
        .collect()
    })
}

/// The words of an identifier: `CONDUCTOR_JWT_SecretKey` -> conductor, jwt,
/// secret, key; `DBPassword` -> db, password.
pub(crate) fn words(name: &str) -> Vec<String> {
    let chars: Vec<char> = name.chars().collect();
    let mut out = Vec::new();
    let mut word = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if !c.is_ascii_alphanumeric() {
            if !word.is_empty() {
                out.push(std::mem::take(&mut word));
            }
            continue;
        }
        let prev = i.checked_sub(1).map(|j| chars[j]);
        let next = chars.get(i + 1);
        // camelCase (`jwtSecret`), and the end of an acronym (`JWTSecret`).
        let boundary = c.is_ascii_uppercase()
            && (prev.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit())
                || (prev.is_some_and(|p| p.is_ascii_uppercase())
                    && next.is_some_and(char::is_ascii_lowercase)));
        if boundary && !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
        word.push(c.to_ascii_lowercase());
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// A name that says it holds a secret, by whole words: `DB_PASSWORD`,
/// `ClientSecret`, `API_KEY`, but not `Authority`, `TOKENIZER_PATH` or
/// `AUTH_URL` (a name ending in a word for where or how, not what).
pub(crate) fn secret_name(name: &str) -> bool {
    const WORDS: &[&str] = &[
        "secret",
        "secrets",
        "token",
        "password",
        "passwd",
        "pwd",
        "credential",
        "credentials",
        "dsn",
        "apikey",
        "privatekey",
        "accesskey",
        "secretkey",
        "auth",
        "authtoken",
    ];
    const PAIRS: &[(&str, &str)] = &[
        ("api", "key"),
        ("access", "key"),
        ("private", "key"),
        ("client", "key"),
        ("connection", "string"),
        ("signing", "key"),
    ];
    const NOT_SECRET_LAST: &[&str] = &[
        "url", "uri", "endpoint", "domain", "host", "path", "file", "enabled", "lifetime",
        "expiry", "ttl", "type", "header",
    ];
    let w = words(name);
    if w.last()
        .is_some_and(|l| NOT_SECRET_LAST.contains(&l.as_str()))
    {
        return false;
    }
    w.iter().any(|x| WORDS.contains(&x.as_str()))
        || w.windows(2)
            .any(|p| PAIRS.contains(&(p[0].as_str(), p[1].as_str())))
}

/// A real-looking secret rather than an empty value, a placeholder or a reference
/// to a secret manager (`op://…`, `${VAR}`).
pub(crate) fn literal(value: &str) -> bool {
    let v = value.trim().trim_matches(['"', '\'']);
    let lower = v.to_ascii_lowercase();
    v.len() >= 8
        && !v.starts_with(['$', '`', '<'])
        && !lower.starts_with("op://")
        && !lower.starts_with("your")
        && ![
            "changeme",
            "change_me",
            "xxxxxxxx",
            "password",
            "placeholder",
            "true",
            "false",
        ]
        .contains(&lower.as_str())
        && !v.chars().all(|c| c == 'x' || c == '*' || c == '.')
}

/// The kind of the first known token shape in `text`.
pub(crate) fn token_kind(text: &str) -> Option<&'static str> {
    token_patterns()
        .iter()
        .find(|(_, re)| re.is_match(text))
        .map(|(name, _)| *name)
}

/// Is this `name = value` pair a secret? By the shape of the value, or a
/// secret-sounding name with a literal value.
pub(crate) fn is_secret(name: &str, value: &str) -> bool {
    token_kind(value).is_some() || (secret_name(name) && literal(value))
}

/// A variable name in a `.env` file, not a line that merely contains `=`
/// (a URL with `?token=` must never be shown as a name).
pub(crate) fn env_name(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_values_without_keeping_them() {
        assert!(is_secret(
            "DATABASE_URL",
            "postgres://app:hunter2hunter2@db.internal:5432/app"
        ));
        assert!(is_secret(
            "GITHUB",
            "ghp_abcdefghijklmnopqrstuvwxyzABCDEFGHIJ"
        ));
        assert!(is_secret("STRIPE_SECRET_KEY", "sk_test_51abcdefghijklmnop"));
        assert!(!is_secret("API_KEY", ""));
        assert!(!is_secret("API_KEY", "${API_KEY}"));
        assert!(!is_secret(
            "OPENAI_API_KEY",
            "op://Private/openai/credential"
        ));
        assert!(!is_secret("LOG_LEVEL", "debug-verbose-mode"));
        assert!(!is_secret("AUTH_ENABLED", "true"));
        assert!(!is_secret(
            "Authority",
            "https://login.microsoftonline.com/tenant"
        ));
        assert!(!is_secret("TOKENIZER_PATH", "/models/tokenizer.json"));
        assert!(is_secret("ClientSecret", "abcDEF123456ghiJKL"));
        assert!(is_secret(
            "CONDUCTOR_JWT_SECRET_KEY",
            "abcdefghijklmnop1234"
        ));
        assert_eq!(
            words("CONDUCTOR_JWT_SecretKey"),
            vec!["conductor", "jwt", "secret", "key"]
        );
        assert_eq!(words("DBPassword"), vec!["db", "password"]);
        assert!(is_secret("JWTSecret", "abcdefghijklmnop1234"));
        assert!(!is_secret("AUTH_URL", "https://auth.example.com/login"));
        assert_eq!(
            token_kind("sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789"),
            Some("Anthropic API key")
        );
    }
}
