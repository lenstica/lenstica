//! `lenstica apply` and `lenstica set`: the cooldown written into each package
//! manager's own user-level setting, and `check` noticing when one is missing
//! or weaker. Every package manager is a fake in the sandbox (see `common`).

mod common;

use common::{Fake, Sandbox, outcome, read};

/// Apply to every fake and return the parsed outcomes.
fn apply_json(sb: &Sandbox, extra: &[&str]) -> serde_json::Value {
    let mut args = vec!["apply", "--json"];
    args.extend_from_slice(extra);
    let run = sb.run(&args);
    run.ok();
    run.json()
}

#[test]
fn apply_writes_the_cooldown_into_every_package_manager() {
    let sb = Sandbox::new("apply-all");
    let outcomes = apply_json(&sb, &[]);
    let fakes = Sandbox::platform_fakes();
    assert_eq!(
        outcomes.as_array().unwrap().len(),
        fakes.len(),
        "{outcomes:#}"
    );
    for fake in fakes {
        let o = outcome(&outcomes, fake.id());
        assert_eq!(o["action"], "changed", "{o:#}");
        assert_eq!(o["to"], fake.target(7), "{o:#}");
        // Poetry reports its default, 0 (off); the others have nothing set.
        let from = if fake == Fake::Poetry {
            serde_json::json!("0")
        } else {
            serde_json::Value::Null
        };
        assert_eq!(o["from"], from, "{o:#}");
        assert_eq!(
            sb.setting(fake).as_deref(),
            Some(fake.target(7).as_str()),
            "{}",
            fake.id()
        );
    }

    // The exact files and syntax each package manager reads.
    assert_eq!(
        read(&sb.manager_file(Fake::Yarn)),
        "npmMinimalAgeGate: 10080\n"
    );
    assert_eq!(
        read(&sb.manager_file(Fake::Bun)),
        "[install]\nminimumReleaseAge = 604800\n"
    );
    assert_eq!(
        read(&sb.manager_file(Fake::Uv)),
        "exclude-newer = \"7 days\"\n"
    );
    assert_eq!(
        read(&sb.manager_file(Fake::Cargo)),
        "[registry]\nglobal-min-publish-age = \"7 days\"\n"
    );
    // The others through their own CLI, at user level.
    if cfg!(unix) {
        assert!(
            sb.fake_log(Fake::Npm)
                .contains("config set min-release-age=7 --location=user\n"),
            "{}",
            sb.fake_log(Fake::Npm)
        );
        assert!(
            sb.fake_log(Fake::Pnpm)
                .contains("config set --global minimumReleaseAge 10080\n")
        );
        assert!(
            sb.fake_log(Fake::Pip)
                .contains("config --user set install.uploaded-prior-to P7D\n")
        );
        assert!(
            sb.fake_log(Fake::Poetry)
                .contains("config solver.min-release-age 7\n")
        );
    }

    // The human-readable form says the same.
    let text = sb.run(&["apply"]);
    text.ok();
    assert!(text.stdout.contains("already set"), "{}", text.stdout);
    assert!(
        text.stdout
            .contains("now refuses versions newer than 7 days"),
        "{}",
        text.stdout
    );
}

/// A fake's logged command line that sets a value rather than reads one:
/// `config set …`, `config --user set …`, Poetry's `config KEY VALUE`.
fn is_write(line: &str) -> bool {
    line.starts_with("config ") && !line.starts_with("config get ") && line.split(' ').count() >= 3
}

#[test]
fn apply_is_idempotent() {
    let sb = Sandbox::new("apply-twice");
    apply_json(&sb, &[]);
    let files: Vec<(Fake, String)> = Fake::FILE_BASED
        .iter()
        .map(|&f| (f, read(&sb.manager_file(f))))
        .collect();
    let logs: Vec<String> = Fake::ALL.iter().map(|&f| sb.fake_log(f)).collect();

    let second = apply_json(&sb, &[]);
    for o in second.as_array().unwrap() {
        assert_eq!(o["action"], "unchanged", "{o:#}");
    }
    for (fake, before) in files {
        assert_eq!(read(&sb.manager_file(fake)), before, "{}", fake.id());
    }
    // Nothing was set the second time, only read.
    for (fake, before) in Fake::ALL.iter().zip(logs) {
        let after = sb.fake_log(*fake);
        let new = &after[before.len()..];
        assert!(
            !new.lines().any(is_write),
            "{} was written again:\n{new}",
            fake.id()
        );
    }
}

#[test]
fn dry_run_changes_nothing() {
    let sb = Sandbox::new("dry-run");
    let outcomes = apply_json(&sb, &["--dry-run"]);
    for fake in Sandbox::platform_fakes() {
        let o = outcome(&outcomes, fake.id());
        assert_eq!(o["action"], "would_change", "{o:#}");
        assert_eq!(o["to"], fake.target(7));
        assert_eq!(sb.setting(fake), None, "{} was written", fake.id());
    }
    for fake in Fake::FILE_BASED {
        let file = sb.manager_file(fake);
        assert!(!file.exists(), "{} exists", file.display());
    }
    let text = sb.run(&["apply", "-n"]);
    text.ok();
    assert!(
        text.stdout.contains("would set not set → 10080"),
        "{}",
        text.stdout
    );
}

#[test]
fn apply_keeps_a_backup_of_files_it_edits_and_their_other_settings() {
    let sb = Sandbox::new("backup");
    let yarnrc = "# my yarn settings\nnodeLinker: node-modules\nnpmMinimalAgeGate: 60 # an hour\n";
    let cargo = "# mine\n[net]\nretry = 3\n\n[registry]\ndefault = \"crates-io\"\n";
    sb.write_home(".yarnrc.yml", yarnrc);
    common::write(&sb.manager_file(Fake::Cargo), cargo);

    let outcomes = apply_json(&sb, &["yarn", "cargo", "bun"]);
    assert_eq!(outcomes.as_array().unwrap().len(), 3, "{outcomes:#}");
    assert_eq!(outcome(&outcomes, "yarn")["from"], "60");

    let backup = |fake: Fake| {
        let file = sb.manager_file(fake);
        let mut name = file.file_name().unwrap().to_os_string();
        name.push(".lenstica-backup");
        file.with_file_name(name)
    };
    // The original, byte for byte, next to each edited file.
    assert_eq!(read(&backup(Fake::Yarn)), yarnrc);
    assert_eq!(read(&backup(Fake::Cargo)), cargo);
    // A file that did not exist gets an empty backup, so restoring removes the setting.
    assert_eq!(read(&backup(Fake::Bun)), "");

    // Everything else in the files is kept; the old value's comment goes with it.
    assert_eq!(
        read(&sb.manager_file(Fake::Yarn)),
        "# my yarn settings\nnodeLinker: node-modules\nnpmMinimalAgeGate: 10080\n"
    );
    let edited = read(&sb.manager_file(Fake::Cargo));
    assert!(edited.starts_with("# mine\n[net]\nretry = 3\n"), "{edited}");
    assert_eq!(
        common::toml_at(&edited, &["registry", "default"]).as_deref(),
        Some("crates-io")
    );
    assert_eq!(sb.setting(Fake::Cargo).as_deref(), Some("7 days"));

    // A later change never replaces the backup of the original.
    sb.run(&["set", "14"]).ok();
    assert_eq!(read(&backup(Fake::Yarn)), yarnrc);
    assert_eq!(read(&backup(Fake::Cargo)), cargo);
    assert_eq!(sb.setting(Fake::Yarn).as_deref(), Some("20160"));
}

#[test]
fn cargo_keeps_a_crates_io_override_in_step() {
    let sb = Sandbox::new("cargo-crates-io");
    common::write(
        &sb.manager_file(Fake::Cargo),
        "[registries.crates-io]\nmin-publish-age = \"1 day\"\n",
    );
    let outcomes = apply_json(&sb, &["cargo"]);
    // The crates.io override is what Cargo uses for crates.io, so it is what was read.
    assert_eq!(outcome(&outcomes, "cargo")["from"], "1 day");
    let text = read(&sb.manager_file(Fake::Cargo));
    for keys in [
        &["registry", "global-min-publish-age"][..],
        &["registries", "crates-io", "min-publish-age"],
    ] {
        assert_eq!(
            common::toml_at(&text, keys).as_deref(),
            Some("7 days"),
            "{keys:?} in\n{text}"
        );
    }
}

#[test]
fn set_changes_the_settings_file_and_every_package_manager() {
    let sb = Sandbox::new("set");
    apply_json(&sb, &[]);
    let run = sb.run(&["set", "14"]);
    run.ok();
    assert!(run.stdout.contains("min_days = 14 in "), "{}", run.stdout);
    let config = sb.read_config();
    assert!(config.contains("min_days = 14\n"), "{config}");
    // The rest of the file, comments included, stays as it was.
    assert!(config.contains("[monitor]\nauto_apply = false"), "{config}");
    for fake in Sandbox::platform_fakes() {
        assert_eq!(
            sb.setting(fake).as_deref(),
            Some(fake.target(14).as_str()),
            "{}",
            fake.id()
        );
    }

    // --no-apply changes only the settings file. A stronger setting than
    // required is fine, so nothing needs attention…
    sb.run(&["set", "3", "--no-apply"]).ok();
    assert!(sb.read_config().contains("min_days = 3\n"));
    assert_eq!(sb.setting(Fake::Bun).as_deref(), Some("1209600"));
    sb.run(&["check", "package-managers", "--offline", "--quiet"])
        .ok();
    // …and `apply` sets exactly the configured age, lowering it too.
    let outcomes = apply_json(&sb, &[]);
    assert_eq!(outcome(&outcomes, "bun")["to"], "259200");
    assert_eq!(sb.setting(Fake::Uv).as_deref(), Some("3 days"));
    assert_eq!(sb.setting(Fake::Cargo).as_deref(), Some("3 days"));
}

#[test]
fn set_refuses_days_out_of_range_and_leaves_everything_alone() {
    let sb = Sandbox::new("set-range");
    let before = sb.read_config();
    for days in ["0", "366", "100000"] {
        let run = sb.run(&["set", days]);
        run.expect_code(2);
        assert!(
            run.stderr.contains("days must be between 1 and 365"),
            "{days}: {}",
            run.stderr
        );
    }
    assert_eq!(sb.read_config(), before);
    for fake in Sandbox::platform_fakes() {
        assert_eq!(sb.setting(fake), None, "{}", fake.id());
    }
    // The edges are allowed.
    sb.run(&["set", "1", "--no-apply"]).ok();
    sb.run(&["set", "365", "--no-apply"]).ok();
    assert!(sb.read_config().contains("min_days = 365\n"));
}

#[test]
fn disabled_and_unselected_managers_are_left_alone() {
    let sb = Sandbox::new("disabled");
    sb.write_config(&format!(
        "{}\n",
        common::BASE_CONFIG.replace("disabled = []", "disabled = [\"bun\"]")
    ));
    let outcomes = apply_json(&sb, &[]);
    assert!(
        outcomes
            .as_array()
            .unwrap()
            .iter()
            .all(|o| o["id"] != "bun"),
        "{outcomes:#}"
    );
    assert_eq!(sb.setting(Fake::Bun), None);

    let only = apply_json(&sb, &["bun"]);
    // Asked for by name, but turned off in the settings: still left alone.
    assert_eq!(only, serde_json::json!([]));
    let run = sb.run(&["apply", "bun"]);
    run.ok();
    assert!(run.stderr.contains("bun is left alone"), "{}", run.all());
    assert_eq!(sb.setting(Fake::Bun), None);

    let sb = Sandbox::new("only-uv");
    let only = apply_json(&sb, &["uv"]);
    assert_eq!(only.as_array().unwrap().len(), 1);
    assert_eq!(sb.setting(Fake::Uv).as_deref(), Some("7 days"));
    assert_eq!(sb.setting(Fake::Yarn), None);
}

/// Their cooldown has a catch (docs/cooldown.md), so a new settings file
/// leaves uv and pip alone; one from before keeps what it says.
#[test]
fn uv_and_pip_are_set_only_when_chosen() {
    let sb = Sandbox::new("by-choice");
    std::fs::remove_file(&sb.config).unwrap();
    sb.run(&["apply"]).ok();
    for fake in Sandbox::platform_fakes() {
        let chosen = !matches!(fake, Fake::Uv | Fake::Pip);
        assert_eq!(sb.setting(fake).is_some(), chosen, "{}", fake.id());
    }
    let config = sb.read_config();
    assert!(config.contains("disabled = [\"uv\", \"pip\"]"), "{config}");
    sb.write_config(&config.replace("disabled = [\"uv\", \"pip\"]", "disabled = []"));
    sb.run(&["apply"]).ok();
    assert_eq!(sb.setting(Fake::Uv), Some(Fake::Uv.target(7)));
}

#[test]
fn a_release_too_old_for_the_setting_is_skipped_not_failed() {
    let sb = Sandbox::new("too-old");
    sb.fake(Fake::Yarn, "4.9.4");
    sb.fake(Fake::Cargo, "cargo 1.95.0 (fake 2026-01-01)");
    let run = sb.run(&["apply", "--json", "yarn", "cargo"]);
    // Skipping is not a failure.
    run.ok();
    let outcomes = run.json();
    for (id, needs) in [
        ("yarn", "needs Yarn 4.10.0 or newer"),
        ("cargo", "needs Cargo 1.100.0 or newer"),
    ] {
        let o = outcome(&outcomes, id);
        assert_eq!(o["action"], "skipped", "{o:#}");
        assert_eq!(o["reason"], needs, "{o:#}");
    }
    assert!(!sb.manager_file(Fake::Yarn).exists());

    // Yarn Classic as the global yarn is noted, and configured anyway for
    // the projects that run Yarn 4.
    sb.fake(Fake::Yarn, "1.22.22");
    let outcomes = apply_json(&sb, &["yarn"]);
    assert_eq!(outcome(&outcomes, "yarn")["action"], "changed");
}

#[test]
fn check_exits_1_when_a_cooldown_is_missing_or_weaker_and_0_once_applied() {
    let sb = Sandbox::new("check");
    let run = sb.run(&["check", "package-managers", "--offline", "--json"]);
    run.expect_code(1);
    let results = run.json();
    let findings = results["package-managers"]["findings"]
        .as_array()
        .expect("findings");
    for fake in Sandbox::platform_fakes() {
        let f = findings
            .iter()
            .find(|f| {
                f["key"]
                    .as_str()
                    .unwrap()
                    .starts_with(&format!("{}|Missing|", fake.id()))
            })
            .unwrap_or_else(|| panic!("no finding for {}: {results:#}", fake.id()));
        assert_eq!(f["severity"], "high");
        assert_eq!(f["category"], "packages");
        assert_eq!(f["topic"], "cooldown");
        assert_eq!(f["fixable"], true);
        assert_eq!(f["lens"], "package-managers");
        assert!(
            f["title"]
                .as_str()
                .unwrap()
                .ends_with("has no minimum release age")
        );
    }

    sb.run(&["apply"]).ok();
    let quiet = sb.run(&["check", "package-managers", "--offline", "-q"]);
    quiet.ok();
    assert_eq!(quiet.stdout, "", "--quiet prints nothing");

    // Something else weakens one again: an hour instead of a week.
    common::write(&sb.manager_file(Fake::Yarn), "npmMinimalAgeGate: 60\n");
    let run = sb.run(&["check", "package-managers", "--offline"]);
    run.expect_code(1);
    assert!(
        run.stdout
            .contains("Yarn allows versions 1 hour old (the cooldown is 7 days)"),
        "{}",
        run.stdout
    );

    // `findings` agrees, and `fix` repairs it through the lens.
    let listed = sb.run(&["findings", "--lens", "package-managers", "--json"]);
    listed.expect_code(1);
    let key = listed.json()[0]["key"].as_str().unwrap().to_string();
    assert_eq!(key, "yarn|Weaker|60");
    let fixed = sb.run(&["fix", "package-managers", &key]);
    fixed.ok();
    assert_eq!(fixed.stdout.trim(), "Set Yarn to 10080");
    assert_eq!(sb.setting(Fake::Yarn).as_deref(), Some("10080"));
    sb.run(&["check", "package-managers", "--offline", "-q"])
        .ok();
    sb.run(&["findings", "--lens", "package-managers"]).ok();
}

#[test]
fn auto_apply_restores_a_weakened_setting_during_a_check() {
    let sb = Sandbox::new("auto-apply");
    sb.write_config(&common::BASE_CONFIG.replace("auto_apply = false", "auto_apply = true"));
    common::write(&sb.manager_file(Fake::Uv), "exclude-newer = \"1 day\"\n");
    let run = sb.run(&["check", "package-managers", "--offline", "--json"]);
    // Everything was fixed before the findings were taken.
    run.ok();
    assert_eq!(sb.setting(Fake::Uv).as_deref(), Some("7 days"));
    assert_eq!(sb.setting(Fake::Bun).as_deref(), Some("604800"));
    let summary = run.json()["package-managers"]["summary"].clone();
    assert!(
        summary
            .as_str()
            .unwrap()
            .ends_with("package managers hold back versions newer than 7 days"),
        "{summary}"
    );
}

#[test]
fn an_old_release_needs_attention_but_cannot_be_fixed_by_lenstica() {
    let sb = Sandbox::new("outdated");
    sb.fake(Fake::Bun, "1.2.21");
    sb.run(&["apply"]).ok();
    let run = sb.run(&["check", "package-managers", "--offline", "--json"]);
    run.expect_code(1);
    let results = run.json();
    let findings = results["package-managers"]["findings"].as_array().unwrap();
    let alerts: Vec<&serde_json::Value> = findings
        .iter()
        .filter(|f| f["severity"] != "info")
        .collect();
    assert_eq!(alerts.len(), 1, "{results:#}");
    assert_eq!(
        alerts[0]["title"],
        "Bun 1.2.21 is too old to enforce a cooldown"
    );
    assert_eq!(alerts[0]["severity"], "medium");
    assert_eq!(alerts[0]["fixable"], false);

    // With the threshold raised to high, a medium finding is listed but does not fail the check.
    sb.write_config(&common::BASE_CONFIG.replace(
        "notify = false",
        "notify = false\nalert_severity = \"high\"",
    ));
    sb.run(&["check", "package-managers", "--offline", "-q"])
        .ok();
}
