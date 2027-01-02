//! The settings file: created from the documented template on first use,
//! found through `LENSTICA_CONFIG`, `--config` or `$XDG_CONFIG_HOME`, upgraded
//! with settings added since it was written, and refused (with a clear
//! message) when broken, while it can still be shown and opened for repair.

mod common;

use common::{Sandbox, read};

#[test]
fn the_first_run_writes_the_documented_template() {
    let sb = Sandbox::empty("template");
    // Folders the template offers as search roots, when they exist (the
    // sandbox always has ~/code).
    std::fs::create_dir_all(sb.home.join("Developer")).unwrap();
    std::fs::create_dir_all(sb.home.join("repos")).unwrap();
    let run = sb.run(&["config", "path"]);
    run.ok();
    assert_eq!(run.stdout.trim(), sb.config.display().to_string());

    let text = read(&sb.config);
    assert!(text.starts_with("# Lenstica"), "{text}");
    assert!(text.contains("\nmin_days = 7\n"), "{text}");
    assert!(
        text.contains("roots = [\"~/Developer\", \"~/code\", \"~/repos\"]"),
        "{text}"
    );
    // Every section is there, each with its comments.
    for section in [
        "[monitor]",
        "[managers]",
        "[scan]",
        "[audit]",
        "[install_scripts]",
        "[homebrew]",
        "[software]",
        "[prompts]",
        "[window]",
        "[apps]",
        "[lenses]",
    ] {
        assert!(text.contains(&format!("\n{section}\n")), "{section}");
    }

    // `config show` prints the file as it is; `config` alone prints the path.
    let show = sb.run(&["config", "show"]);
    show.ok();
    assert_eq!(show.stdout, text);
    let bare = sb.run(&["config"]);
    bare.ok();
    assert_eq!(bare.stdout, run.stdout);

    // The template is valid settings: commands that load it succeed and leave it alone.
    sb.run(&["lenses"]).ok();
    assert_eq!(read(&sb.config), text);
}

#[test]
fn the_settings_file_is_found_through_xdg_or_the_config_flag() {
    let sb = Sandbox::empty("locations");
    let in_xdg = sb.config_home.join("lenstica").join("lenstica.toml");
    let run = sb
        .command(&["config", "path"])
        .env_remove("LENSTICA_CONFIG")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        in_xdg.display().to_string()
    );
    assert!(in_xdg.is_file());

    // --config wins over LENSTICA_CONFIG, and works after the subcommand too.
    let other = sb.root.join("other.toml");
    common::write(&other, "min_days = 21\n");
    let run = sb.run(&["managers", "--config", other.to_str().unwrap()]);
    run.ok();
    let run = sb.run(&["--config", other.to_str().unwrap(), "status", "--no-run"]);
    run.ok();
    assert!(
        run.stdout.contains("minimum release age 21 days"),
        "{}",
        run.stdout
    );
    assert!(!sb.config.exists(), "LENSTICA_CONFIG was not used");
}

#[test]
fn settings_added_since_the_file_was_written_are_filled_in() {
    let sb = Sandbox::empty("upgrade");
    let mine = "# my settings\nmin_days = 9\n\n[scan]\nroots = []\n";
    sb.write_config(mine);
    sb.run(&["status", "--no-run"]).ok();
    let text = sb.read_config();
    // The user's own lines are untouched and first…
    assert!(text.starts_with(mine), "{text}");
    // …and every missing setting arrives with its documentation.
    assert!(text.contains("[monitor]") && text.contains("# How often the menu bar app"));
    assert!(text.contains("worktrees = true"), "{text}");
    // The file as it was is kept next to it.
    let mut backup = sb.config.clone().into_os_string();
    backup.push(".lenstica-backup");
    assert_eq!(read(std::path::Path::new(&backup)), mine);
    // A second run has nothing left to add.
    sb.run(&["status", "--no-run"]).ok();
    assert_eq!(sb.read_config(), text);
}

#[test]
fn a_broken_settings_file_is_reported_and_left_for_repair() {
    let cases: &[(&str, &str)] = &[
        ("min_days = ", "invalid TOML"),
        (
            "min_days = 0\n",
            "min_days must be between 1 and 365, got 0",
        ),
        (
            "min_days = 400\n",
            "min_days must be between 1 and 365, got 400",
        ),
        ("min_days = \"seven\"\n", "invalid settings in"),
        (
            "[monitor]\nalert_severity = \"urgent\"\n",
            "unknown severity `urgent` (info, low, medium, high or critical)",
        ),
        (
            "[managers]\ndisabled = [\"nmp\"]\n",
            "unknown package manager `nmp`",
        ),
        ("[window]\nappearance = \"sepia\"\n", "invalid settings in"),
        ("[prompts]\nfinding = \"{{nope}}\"\n", "prompts.finding"),
        (
            "[[external]]\nid = \"package-managers\"\ncommand = [\"x\"]\ncategories = [\"secrets\"]\n",
            "taken by a built-in lens",
        ),
        (
            "[[external]]\nid = \"../escape\"\ncommand = [\"x\"]\ncategories = [\"secrets\"]\n",
            "letters, digits, `-` and `_` only",
        ),
        (
            "[[external]]\nid = \"mine\"\ncommand = []\ncategories = [\"secrets\"]\n",
            "has an empty command",
        ),
    ];
    for (i, (text, message)) in cases.iter().enumerate() {
        let sb = Sandbox::empty(&format!("broken-{i}"));
        sb.write_config(text);
        for args in [
            &["lenses"][..],
            &["apply"],
            &["check", "package-managers"],
            &["set", "7"],
        ] {
            let run = sb.run(args);
            run.expect_code(2);
            assert!(
                run.stderr.contains(message),
                "{text:?} with {args:?}: expected {message:?} in\n{}",
                run.stderr
            );
            assert!(
                run.stderr.contains(&sb.config.display().to_string())
                    || !message.starts_with("invalid"),
                "the message names the file: {}",
                run.stderr
            );
        }
        // Still there to be shown and fixed, with the broken value as the
        // user wrote it (settings added since may have been filled in).
        let show = sb.run(&["config", "show"]);
        show.ok();
        assert!(
            text.lines()
                .all(|l| show.stdout.lines().any(|shown| shown == l)),
            "{text:?}: {}",
            show.stdout
        );
        assert_eq!(show.stdout, sb.read_config());
    }
}

/// A tool printing Lenstica's report format, declared under `[[external]]`.
#[cfg(unix)]
#[test]
fn an_external_tool_runs_as_a_lens() {
    use std::os::unix::fs::PermissionsExt;
    let sb = Sandbox::new("external");
    let tool = sb.bin.join("my-check");
    common::write(
        &tool,
        "#!/bin/sh\necho '{\"summary\":\"1 issue\",\"findings\":[{\"key\":\"k1\",\"severity\":\"high\",\"category\":\"network\",\"title\":\"Something is open\"}]}'\n",
    );
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    sb.write_config(&format!(
        "{}\n[[external]]\nid = \"my-check\"\ncommand = [\"{}\"]\ncategories = [\"network\"]\n",
        common::BASE_CONFIG,
        tool.display()
    ));
    let listed = sb.run(&["lenses"]);
    listed.ok();
    assert!(
        listed.stdout.contains("my-check") && listed.stdout.contains("external tool"),
        "{}",
        listed.stdout
    );
    let run = sb.run(&["check", "my-check", "--json"]);
    run.expect_code(1);
    let result = &run.json()["my-check"];
    assert_eq!(result["summary"], "1 issue");
    assert_eq!(result["findings"][0]["title"], "Something is open");
    assert_eq!(result["findings"][0]["lens"], "my-check");
    assert_eq!(result["findings"][0]["category"], "network");
}

/// The app's first screen asks; until then, and from the terminal, a check
/// only looks.
#[test]
fn a_first_check_changes_no_tool() {
    let sb = Sandbox::new("first-check");
    std::fs::remove_file(&sb.config).unwrap();
    let run = sb.run(&[
        "check",
        "package-managers",
        "install-scripts",
        "homebrew-updates",
        "--offline",
        "--json",
    ]);
    for fake in Sandbox::platform_fakes() {
        assert_eq!(sb.setting(fake), None, "{}", fake.id());
        assert!(!sb.manager_file(fake).exists(), "{}", fake.id());
    }
    // It says what is missing instead.
    let found = &run.json()["package-managers"]["findings"];
    assert!(
        found.as_array().is_some_and(|f| !f.is_empty()),
        "{}",
        run.all()
    );
    let config = sb.read_config();
    // Every setting that lets a check write is off in a new file.
    for keys in [
        ["monitor", "auto_apply"],
        ["install_scripts", "block"],
        ["homebrew", "no_auto_update"],
    ] {
        let value = common::toml_at(&config, &keys);
        assert_eq!(value.as_deref(), Some("false"), "{keys:?}");
    }
    assert!(!sb.state_home.join("lenstica").join("changes.json").exists());
    // The app still has to ask.
    assert!(config.contains("\nstarted = false\n"), "{config}");

    // Someone who had settings already is not asked, and keeps what they say.
    let sb = Sandbox::new("had-settings");
    let mine = common::BASE_CONFIG.replace("auto_apply = false", "auto_apply = true");
    sb.write_config(&mine);
    sb.run(&["check", "package-managers", "--offline"]);
    let config = sb.read_config();
    assert!(config.contains("\nstarted = true\n"), "{config}");
    assert!(config.contains("auto_apply = true"), "{config}");
    assert!(config.contains("disabled = []"), "{config}");
    assert!(config.contains("roots = [\"~/code\"]"), "{config}");
}
