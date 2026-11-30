//! The command line itself: help, version, argument errors, the commands
//! that only print, and the overview commands on a fresh machine.

mod common;

use common::Sandbox;

/// Every subcommand `lenstica --help` should offer.
const COMMANDS: &[&str] = &[
    "status",
    "check",
    "findings",
    "lenses",
    "fix",
    "apply",
    "set",
    "audit",
    "scan",
    "config",
    "managers",
    "network",
    "assets",
    "watch",
    "tray",
    "window",
    "autostart",
    "prompt",
    "test-notification",
    "mcp",
    "skill",
];

#[test]
fn help_lists_every_command() {
    let sb = Sandbox::empty("help");
    let run = sb.run(&["--help"]);
    run.ok();
    for command in COMMANDS {
        assert!(
            run.stdout
                .lines()
                .any(|l| l.trim_start().starts_with(&format!("{command} "))),
            "`{command}` missing from --help:\n{}",
            run.stdout
        );
    }
    assert!(run.stdout.contains("--config <FILE>"), "{}", run.stdout);
    // Each subcommand has its own help too.
    let apply = sb.run(&["apply", "--help"]);
    apply.ok();
    assert!(apply.stdout.contains("--dry-run"), "{}", apply.stdout);
    // Printing help reads no settings, so it creates none.
    assert!(!sb.config.exists());
}

#[test]
fn version_is_the_crate_version() {
    let sb = Sandbox::empty("version");
    let run = sb.run(&["--version"]);
    run.ok();
    assert_eq!(
        run.stdout.trim(),
        format!("lenstica {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn bad_arguments_exit_2_with_usage() {
    let sb = Sandbox::new("bad-args");
    for args in [
        &["frobnicate"][..],
        &["set", "seven"],
        &["set", "-3"],
        &["apply", "--nope"],
        &["skill", "--dir", "x"], // --dir needs --install
        &["findings", "--category", "weather"],
        &["assets", "planets"],
    ] {
        let run = sb.run(args);
        run.expect_code(2);
        assert!(
            run.stderr.contains("error:"),
            "{args:?} should explain itself:\n{}",
            run.stderr
        );
    }
}

#[test]
fn unknown_ids_are_named_with_the_known_ones() {
    let sb = Sandbox::new("unknown-ids");
    let run = sb.run(&["apply", "nmp"]);
    run.expect_code(2);
    assert!(
        run.stderr.contains("unknown package manager `nmp`")
            && run
                .stderr
                .contains("npm, pnpm, yarn, bun, uv, pip, poetry, cargo"),
        "{}",
        run.stderr
    );

    for args in [
        &["check", "nope"][..],
        &["findings", "--lens", "nope"],
        &["prompt", "nope"],
    ] {
        let run = sb.run(args);
        run.expect_code(2);
        assert!(
            run.stderr.contains("unknown lens `nope`") && run.stderr.contains("package-managers"),
            "{args:?}: {}",
            run.stderr
        );
    }

    let run = sb.run(&["findings", "--severity", "urgent"]);
    run.expect_code(2);
    assert!(
        run.stderr.contains("unknown severity `urgent`"),
        "{}",
        run.stderr
    );

    // A lens that is off by default cannot be checked until it is turned on.
    let run = sb.run(&["check", "vulnerabilities"]);
    run.expect_code(2);
    assert!(
        run.stderr.contains("turned off") && run.stderr.contains("[lenses.vulnerabilities]"),
        "{}",
        run.stderr
    );

    let run = sb.run(&["fix", "package-managers", "npm|Missing|"]);
    run.expect_code(2);
    assert!(run.stderr.contains("no current finding"), "{}", run.stderr);
}

#[test]
fn managers_lists_each_setting_and_what_it_cannot_configure() {
    let sb = Sandbox::new("managers");
    let run = sb.run(&["managers"]);
    run.ok();
    for (id, setting, seven_days) in [
        ("npm", "min-release-age", "7"),
        ("pnpm", "minimumReleaseAge", "10080"),
        ("yarn", "npmMinimalAgeGate", "10080"),
        ("bun", "install.minimumReleaseAge", "604800"),
        ("uv", "exclude-newer", "7 days"),
        ("pip", "install.uploaded-prior-to", "P7D"),
        ("poetry", "solver.min-release-age", "7"),
        ("cargo", "registry.global-min-publish-age", "7 days"),
    ] {
        let line = run
            .stdout
            .lines()
            .find(|l| l.trim_start().starts_with(&format!("{id} ")))
            .unwrap_or_else(|| panic!("no line for {id}:\n{}", run.stdout));
        assert!(
            line.contains(setting) && line.ends_with(&format!("7 days = {seven_days}")),
            "{line}"
        );
    }
    assert!(run.stdout.contains("Detected, but not configurable:"));
    assert!(run.stdout.contains("deno") && run.stdout.contains("minimumDependencyAge"));
}

/// The lens ids in the README's table of lenses.
fn readme_lens_ids() -> Vec<String> {
    let readme = include_str!("../README.md");
    let table = readme
        .split("## Lenses")
        .nth(1)
        .expect("README has a Lenses section");
    table
        .lines()
        .skip_while(|l| !l.starts_with('|'))
        .take_while(|l| l.starts_with('|'))
        .filter_map(|l| l.split('|').nth(2))
        .filter_map(|cell| cell.split('`').nth(1))
        .map(str::to_string)
        .collect()
}

#[test]
fn lenses_lists_every_lens_in_the_readme() {
    let ids = readme_lens_ids();
    assert!(ids.len() >= 10, "README table not found: {ids:?}");
    let sb = Sandbox::new("lenses");
    let run = sb.run(&["lenses"]);
    run.ok();
    let listed: Vec<(&str, &str)> = run
        .stdout
        .lines()
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            let state = words.next()?;
            let id = words.next()?;
            matches!(state, "on" | "off").then_some((state, id))
        })
        .collect();
    for id in &ids {
        if id == "secrets" && !cfg!(feature = "secrets") {
            continue;
        }
        assert!(
            listed.iter().any(|(_, l)| l == id),
            "`{id}` missing from `lenstica lenses`:\n{}",
            run.stdout
        );
    }
    // Third-party lenses (marked * in the README) are off until turned on,
    // and so are the ones the sandbox's settings turn off.
    for (id, state) in [
        ("vulnerabilities", "off"),
        ("aikido-malware", "off"),
        ("safe-chain", "off"),
        ("software", "off"),
        ("package-managers", "on"),
        ("project-settings", "on"),
    ] {
        assert!(
            listed.contains(&(state, id)),
            "{id} should be {state}:\n{}",
            run.stdout
        );
    }
}

#[test]
fn a_fresh_machine_has_nothing_stored() {
    let sb = Sandbox::new("fresh");
    let run = sb.run(&["status", "--no-run"]);
    run.ok();
    assert!(
        run.stdout.contains("minimum release age 7 days"),
        "{}",
        run.stdout
    );
    assert!(run.stdout.contains("not run yet"), "{}", run.stdout);
    assert!(
        run.stdout
            .contains("Nothing at medium or above needs attention.")
    );

    let json = sb.run(&["status", "--no-run", "--json"]);
    json.ok();
    assert_eq!(json.json(), serde_json::json!({}));

    let findings = sb.run(&["findings", "--json"]);
    findings.ok();
    assert_eq!(findings.json(), serde_json::json!([]));
    let findings = sb.run(&["findings"]);
    findings.ok();
    assert!(findings.stdout.contains("No findings at low or above"));

    let prompt = sb.run(&["prompt"]);
    prompt.ok();
    assert_eq!(
        prompt.stdout,
        "Lenstica reports nothing that needs attention.\n"
    );
    let missing = sb.run(&["prompt", "package-managers", "npm|Missing|"]);
    missing.expect_code(2);
    assert!(missing.stderr.contains("no current finding with that key"));
}

#[test]
fn status_runs_the_local_lenses_and_exits_0() {
    let sb = Sandbox::new("status");
    let run = sb.run(&["status"]);
    run.ok();
    // Every package manager is a fake with no cooldown set yet.
    assert!(
        run.stdout
            .contains("8 of 8 package managers below the 7-day cooldown")
            || (cfg!(windows) && run.stdout.contains("4 of 4 package managers")),
        "{}",
        run.stdout
    );
    assert!(run.stdout.contains("need attention"), "{}", run.stdout);
    // Lenses turned off in the settings did not run.
    let stored = sb.run(&["status", "--no-run", "--json"]);
    let stored = stored.json();
    for off in [
        "software",
        "listening-ports",
        "package-age",
        "vulnerabilities",
    ] {
        assert!(stored.get(off).is_none(), "{off} ran: {stored:#}");
    }
    for on in ["package-managers", "project-settings", "agent-instructions"] {
        assert_eq!(stored[on]["id"], on, "{stored:#}");
        assert!(
            stored[on]["error"].is_null(),
            "{on}: {}",
            stored[on]["error"]
        );
    }
    // A second status finds everything up to date and runs nothing again.
    let ran_at = stored["package-managers"]["ran_at"].clone();
    sb.run(&["status"]).ok();
    let again = sb.run(&["status", "--no-run", "--json"]).json();
    assert_eq!(again["package-managers"]["ran_at"], ran_at);
}

#[test]
fn skill_prints_and_installs_into_home() {
    let sb = Sandbox::new("skill");
    let printed = sb.run(&["skill"]);
    printed.ok();
    assert!(
        printed.stdout.starts_with("---\nname: lenstica\n"),
        "{}",
        printed.stdout
    );

    sb.run(&["skill", "--install"]).ok();
    let installed = sb.home.join(".claude/skills/lenstica/SKILL.md");
    assert_eq!(common::read(&installed), printed.stdout);

    let dir = sb.root.join("elsewhere");
    let run = sb.run(&["skill", "--install", "--dir", dir.to_str().unwrap()]);
    run.ok();
    assert_eq!(common::read(&dir.join("SKILL.md")), printed.stdout);
}

#[test]
fn mcp_setup_prints_how_to_register_the_server() {
    let sb = Sandbox::new("mcp-setup");
    let run = sb.run(&["mcp", "--setup"]);
    run.ok();
    assert!(run.stdout.contains("claude mcp add"), "{}", run.stdout);
    let json = run
        .stdout
        .split_once("mcpServers settings:\n")
        .expect("a JSON snippet follows")
        .1;
    let value: serde_json::Value = serde_json::from_str(json.trim()).expect("valid JSON snippet");
    assert!(value.to_string().contains("\"mcp\""), "{value}");
}

#[cfg(not(feature = "tray"))]
#[test]
fn a_headless_build_says_it_has_no_window() {
    let sb = Sandbox::new("headless");
    for args in [&["tray"][..], &["window"]] {
        let run = sb.run(args);
        run.expect_code(2);
        assert!(run.stderr.contains("`tray` feature"), "{}", run.stderr);
    }
}

#[cfg(feature = "tray")]
#[test]
fn an_unknown_window_page_is_refused_before_anything_opens() {
    let sb = Sandbox::new("window-page");
    let run = sb.run(&["window", "nowhere"]);
    run.expect_code(2);
    assert!(
        run.stderr.contains("unknown page `nowhere`") && run.stderr.contains("overview"),
        "{}",
        run.stderr
    );
}
