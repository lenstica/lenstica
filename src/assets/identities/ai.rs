//! AI coding tools signed in: Claude Code and Codex.

use std::path::Path;

use serde_json::Value;

use crate::assets::model::Asset;
use crate::assets::vocabulary::{FactKey, TagKey};

/// `~/.claude.json`: the account Claude Code is signed in with.
pub(super) fn claude_code(text: &str, path: &Path) -> Vec<Asset> {
    let Ok(doc) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let Some(account) = doc.get("oauthAccount") else {
        return Vec::new();
    };
    let email = account
        .get("emailAddress")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if email.is_empty() {
        return Vec::new();
    }
    vec![
        Asset::new("claude:account", email, "Claude Code")
            .path(path)
            .fact_opt(
                FactKey::Organization,
                account.get("organizationName").and_then(Value::as_str),
            ),
    ]
}

/// `~/.codex/auth.json`: signed in with a ChatGPT account, or an API key in the file.
pub(super) fn codex(text: &str, path: &Path) -> Vec<Asset> {
    let Ok(doc) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let key = doc
        .get("OPENAI_API_KEY")
        .and_then(Value::as_str)
        .is_some_and(|k| !k.is_empty());
    let tokens = doc.get("tokens").is_some_and(|t| !t.is_null());
    if !key && !tokens {
        return Vec::new();
    }
    vec![
        Asset::new(
            "codex:account",
            if tokens {
                "ChatGPT account"
            } else {
                "OpenAI API key"
            },
            "Codex",
        )
        .path(path)
        .fact(FactKey::SignIn, if tokens { "ChatGPT" } else { "API key" })
        .tag_if(true, TagKey::CredentialsInFile),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::identities::p;

    #[test]
    fn ai_tool_accounts() {
        let list = claude_code(
            r#"{"oauthAccount":{"emailAddress":"ada@example.com","organizationName":"Ada's"}}"#,
            &p(),
        );
        assert_eq!(list[0].name, "ada@example.com");
        assert!(claude_code("{}", &p()).is_empty());
        let list = codex(r#"{"OPENAI_API_KEY":"sk-secret","tokens":null}"#, &p());
        assert_eq!(list[0].fact_value(FactKey::SignIn), Some("API key"));
        assert!(!format!("{list:?}").contains("sk-secret"));
    }
}
