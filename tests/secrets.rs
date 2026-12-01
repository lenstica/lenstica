//! Principle 2: a secret value never leaves the secrets lens. Fake
//! credentials are planted where the lens looks; every way of reading its
//! results (CLI text and JSON, prompts, the MCP server, the monitor's log,
//! the stored state) must name them without ever containing a value.
//!
//! Assertion messages here never include command output, so a regression
//! cannot print a value either.
#![cfg(feature = "secrets")]

mod common;

use common::{Run, Sandbox};
use serde_json::{Value, json};
use std::path::MAIN_SEPARATOR;

/// Obviously fake values with the shapes the lens recognises, built at run
/// time so no token-shaped literal sits in the source.
struct Planted {
    github: String,
    npm: String,
    password: String,
}

impl Planted {
    fn new() -> Self {
        Self {
            github: format!("ghp_{}", "FAKE".repeat(9)),
            npm: format!("npm_{}", "FAKE".repeat(9)),
            password: format!("not-a-real-password-{}", "FAKE".repeat(3)),
        }
    }

    fn values(&self) -> [&str; 3] {
        [&self.github, &self.npm, &self.password]
    }

    /// Fail, naming only `what`, if `text` holds any planted value.
    #[track_caller]
    fn assert_absent(&self, what: &str, text: &str) {
        for (i, value) in self.values().into_iter().enumerate() {
            assert!(
                !text.contains(value),
                "planted secret #{i} appears in {what}"
            );
        }
    }

    fn plant(&self, sb: &Sandbox) {
        sb.write_home(
            ".zshrc",
            &format!(
                "export PATH=\"$HOME/bin:$PATH\"\nexport GITHUB_TOKEN={}\n",
                self.github
            ),
        );
        sb.write_home(
            ".zsh_history",
            &format!(
                ": 1700000000:0;curl -H \"Authorization: token {}\" https://api.github.com/user\n",
                self.github
            ),
        );
        // The GitHub CLI reads XDG_CONFIG_HOME, which the sandbox sets.
        sb.write_config_home(
            "gh/hosts.yml",
            &format!(
                "github.com:\n    oauth_token: {}\n    user: someone\n",
                self.github
            ),
        );
        sb.write_home(
            ".npmrc",
            &format!("//registry.npmjs.org/:_authToken={}\n", self.npm),
        );
        sb.write_home(
            ".git-credentials",
            &format!("https://someone:{}@github.com\n", self.password),
        );
        sb.write_home(
            "code/app/.env",
            &format!(
                "GITHUB_TOKEN={}\nDB_PASSWORD={}\nDEBUG=true\n",
                self.github, self.password
            ),
        );
    }
}

/// Run and check the output, without ever printing it.
fn quiet_run(sb: &Sandbox, planted: &Planted, args: &[&str]) -> Run {
    let run = sb.run(args);
    planted.assert_absent(&format!("the output of {args:?}"), &run.all());
    assert!(
        matches!(run.code, Some(0 | 1)),
        "{args:?} exited with {:?}",
        run.code
    );
    run
}

#[test]
fn secret_values_never_leave_the_lens() {
    let planted = Planted::new();
    let sb = Sandbox::new("secrets");
    planted.plant(&sb);

    let check = quiet_run(&sb, &planted, &["check", "secrets", "--offline", "--json"]);
    assert_eq!(check.code, Some(1), "exposed secrets need attention");
    let results: Value = serde_json::from_str(&check.stdout).expect("JSON results");
    let findings = results["secrets"]["findings"].as_array().expect("findings");
    let titles: Vec<&str> = findings
        .iter()
        .map(|f| f["title"].as_str().unwrap())
        .collect();
    // The lens did see every planted credential, by file and name.
    for expected in [
        "Secrets in ~/.zshrc",
        "GitHub CLI token stored in plain text",
        // A path is written the system's way: ~\.npmrc on Windows.
        &format!("npm token stored in ~{MAIN_SEPARATOR}.npmrc"),
        "Git passwords stored in ~/.git-credentials",
        "credentials in ~/.zsh_history",
        ".env",
    ] {
        assert!(
            titles.iter().any(|t| t.contains(expected)),
            "no finding mentions {expected:?}; titles: {titles:?}"
        );
    }
    let shell = findings
        .iter()
        .find(|f| f["title"] == "Secrets in ~/.zshrc")
        .unwrap();
    assert!(
        shell["detail"]
            .as_str()
            .unwrap()
            .starts_with("GITHUB_TOKEN."),
        "the variable is named"
    );
    let keys: Vec<String> = findings
        .iter()
        .map(|f| f["key"].as_str().unwrap().to_string())
        .collect();

    // Every way of reading the results.
    let mut commands: Vec<Vec<&str>> = vec![
        vec!["check", "secrets", "--offline"],
        vec!["findings"],
        vec!["findings", "--json"],
        vec!["findings", "--severity", "info", "--json"],
        vec!["findings", "--lens", "secrets"],
        vec!["findings", "--category", "secrets", "--json"],
        vec!["prompt"],
        vec!["prompt", "secrets"],
        vec!["status", "--no-run"],
        vec!["status", "--no-run", "--json"],
        vec!["status"],
        vec!["watch", "--once"],
    ];
    for key in &keys {
        commands.push(vec!["prompt", "secrets", key]);
    }
    for args in &commands {
        quiet_run(&sb, &planted, args);
    }
    let prompt = quiet_run(&sb, &planted, &["prompt", "secrets"]);
    assert!(
        prompt
            .stdout
            .contains("Do not print, copy or commit any secret values")
    );

    // The MCP server, as an agent would use it.
    let mut messages = vec![
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"lenstica_status","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"lenstica_findings","arguments":{"severity":"info","limit":500}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"lenstica_prompt","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"lenstica_run","arguments":{"lenses":["secrets"],"offline":true}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"lenstica_findings","arguments":{"query":"token"}}}),
    ];
    for (i, key) in keys.iter().enumerate() {
        messages.push(json!({"jsonrpc":"2.0","id":100 + i,"method":"tools/call",
            "params":{"name":"lenstica_finding","arguments":{"lens":"secrets","key":key}}}));
    }
    let input: String = messages.iter().map(|m| format!("{m}\n")).collect();
    let mcp = sb.run_with_input(&["mcp"], &input);
    planted.assert_absent("the MCP server's replies", &mcp.all());
    assert_eq!(mcp.code, Some(0), "the MCP server failed");
    assert_eq!(
        mcp.stdout.lines().count(),
        messages.len(),
        "every request was answered"
    );
    for line in mcp.stdout.lines() {
        let reply: Value = serde_json::from_str(line).expect("JSON-RPC");
        assert!(reply["error"].is_null(), "request {} failed", reply["id"]);
        assert!(
            reply["result"]["isError"].is_null(),
            "tool call {} failed",
            reply["id"]
        );
    }

    // Nothing Lenstica stored holds a value: only the planted files do.
    let planted_files: Vec<std::path::PathBuf> = [
        ".zshrc",
        ".zsh_history",
        ".npmrc",
        ".git-credentials",
        "code/app/.env",
    ]
    .iter()
    .map(|rel| sb.home.join(rel))
    .chain([sb.config_home.join("gh/hosts.yml")])
    .collect();
    for value in planted.values() {
        let holding = sb.files_containing(value);
        assert!(!holding.is_empty(), "the search finds the planted files");
        for path in holding {
            assert!(
                planted_files.contains(&path),
                "a planted secret was written to {}",
                path.display()
            );
        }
    }
}

#[test]
fn placeholders_and_references_are_not_secrets() {
    let planted = Planted::new();
    let sb = Sandbox::new("secrets-placeholders");
    sb.write_home(
        ".zshrc",
        "export API_TOKEN=changeme\nexport DB_PASSWORD=\"${DB_PASSWORD_FROM_VAULT}\"\nexport OPENAI_API_KEY=op://vault/openai/key\n# export GITHUB_TOKEN=ghp_commented_out\n",
    );
    sb.write_home(
        "code/app/.env.example",
        &format!("GITHUB_TOKEN={}\n", planted.github),
    );
    sb.write_home(".npmrc", "registry=https://registry.npmjs.org/\n");
    let run = quiet_run(&sb, &planted, &["check", "secrets", "--offline", "--json"]);
    assert_eq!(run.code, Some(0), "nothing to report");
    let results: Value = serde_json::from_str(&run.stdout).unwrap();
    assert_eq!(
        results["secrets"]["summary"], "No exposed long-lived secrets found",
        "only placeholders were planted"
    );
}
