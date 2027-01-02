//! `lenstica undo`: every setting Lenstica writes goes back to what it was,
//! and is left alone from then on.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::{BASE_CONFIG, Fake, Sandbox, read, write};

/// What each tool's file holds now.
fn files(sb: &Sandbox) -> BTreeMap<PathBuf, Option<String>> {
    Sandbox::platform_fakes()
        .into_iter()
        .map(|fake| sb.manager_file(fake))
        .map(|file| (file.clone(), std::fs::read_to_string(file).ok()))
        .collect()
}

fn backup(file: &Path) -> PathBuf {
    let mut name = file.file_name().unwrap().to_os_string();
    name.push(".lenstica-backup");
    file.with_file_name(name)
}

fn undo(sb: &Sandbox, settings: &[&str]) -> serde_json::Value {
    let run = sb.run(&[&["undo", "--json"][..], settings].concat());
    run.ok();
    run.json()
}

fn of<'a>(undone: &'a serde_json::Value, setting: &str) -> &'a serde_json::Value {
    undone
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["setting"] == setting)
        .unwrap_or_else(|| panic!("no {setting} in {undone:#}"))
}

/// Settings as people have them: another value, other settings, comments.
fn write_own_settings(sb: &Sandbox) {
    write(
        &sb.manager_file(Fake::Yarn),
        "# mine\nnodeLinker: node-modules\nnpmMinimalAgeGate: 60\n",
    );
    write(
        &sb.manager_file(Fake::Bun),
        "# mine\n[install]\nregistry = \"https://npm.example.com\"\n",
    );
    write(&sb.manager_file(Fake::Uv), "exclude-newer = \"1 day\"\n");
    write(
        &sb.manager_file(Fake::Cargo),
        "[registries.crates-io]\nmin-publish-age = \"1 day\"\n\n[net]\nretry = 3\n",
    );
    if !cfg!(windows) {
        write(
            &sb.manager_file(Fake::Npm),
            "registry=https://npm.example.com/\nmin-release-age=1\n",
        );
        write(&sb.manager_file(Fake::Pnpm), "storeDir: /tmp/store\n");
        write(
            &sb.manager_file(Fake::Pip),
            "[install]\nuploaded-prior-to = P1D\n",
        );
        write(
            &sb.manager_file(Fake::Poetry),
            "[solver]\nmin-release-age = 2\n",
        );
    }
}

#[test]
fn undo_puts_every_file_back_as_it_was() {
    let sb = Sandbox::new("undo-all");
    write_own_settings(&sb);
    let before = files(&sb);
    sb.run(&["apply"]).ok();
    // Another age later keeps what was there first.
    sb.run(&["set", "14"]).ok();
    for fake in Sandbox::platform_fakes() {
        assert_eq!(sb.setting(fake), Some(fake.target(14)), "{}", fake.id());
    }

    let preview = sb.run(&["undo", "--dry-run", "--json"]);
    preview.ok();
    assert_eq!(of(&preview.json(), "uv")["action"], "would_undo");
    assert_eq!(sb.setting(Fake::Uv), Some(Fake::Uv.target(14)));

    let undone = undo(&sb, &[]);
    assert_eq!(of(&undone, "yarn")["action"], "undone");
    assert_eq!(of(&undone, "yarn")["to"], "60");
    assert_eq!(files(&sb), before);
    for file in before.keys() {
        assert!(!backup(file).exists(), "{}", file.display());
    }

    // Left alone from then on, and nothing more to undo.
    let config = sb.read_config();
    assert!(config.contains("auto_apply = false"), "{config}");
    for fake in Sandbox::platform_fakes() {
        assert!(config.contains(&format!("\"{}\"", fake.id())), "{config}");
    }
    sb.run(&["apply"]).ok();
    assert_eq!(files(&sb), before);
    assert_eq!(undo(&sb, &[]), serde_json::json!([]));
}

#[test]
fn a_file_lenstica_made_goes_again() {
    let sb = Sandbox::new("undo-new");
    sb.run(&["apply"]).ok();
    let undone = undo(&sb, &[]);
    for fake in Sandbox::platform_fakes() {
        assert_eq!(of(&undone, fake.id())["to"], serde_json::Value::Null);
        assert_eq!(sb.setting(fake), None, "{}", fake.id());
    }
    for fake in Sandbox::platform_fakes() {
        let file = sb.manager_file(fake);
        assert!(
            !file.exists() && !backup(&file).exists(),
            "{}",
            file.display()
        );
    }
}

#[test]
fn only_what_is_named_is_undone() {
    let sb = Sandbox::new("undo-one");
    sb.write_config(&BASE_CONFIG.replace("auto_apply = false", "auto_apply = true"));
    sb.run(&["apply"]).ok();
    undo(&sb, &["uv"]);
    assert_eq!(sb.setting(Fake::Uv), None);
    // The rest is still kept in place, and uv is not set again.
    sb.run(&["check", "package-managers", "--offline"]).ok();
    assert_eq!(sb.setting(Fake::Uv), None);
    assert_eq!(sb.setting(Fake::Bun), Some(Fake::Bun.target(7)));
    let again = sb.run(&["undo", "uv"]);
    again.expect_code(2);
    assert!(again.stderr.contains("has not changed uv's exclude-newer"));
    assert!(sb.run(&["undo", "brew"]).stderr.contains("npm-scripts"));
}

#[test]
fn a_setting_changed_since_is_its_owners() {
    let sb = Sandbox::new("undo-since");
    sb.run(&["apply"]).ok();
    let file = sb.manager_file(Fake::Yarn);
    write(&file, "npmMinimalAgeGate: 20160\n");
    let undone = undo(&sb, &[]);
    assert_eq!(of(&undone, "yarn")["action"], "changed_since");
    assert_eq!(read(&file), "npmMinimalAgeGate: 20160\n");
}

#[test]
fn install_scripts_and_homebrew_go_back_too() {
    let sb = Sandbox::new("undo-scripts");
    sb.write_config(&format!(
        "{}\n[install_scripts]\nblock = true\n\n[homebrew]\nno_auto_update = true\n",
        BASE_CONFIG.replace(
            "[lenses.homebrew-updates]\nenabled = false",
            "[lenses.homebrew-updates]\nenabled = true"
        )
    ));
    let brew = sb.config_home.join("homebrew").join("brew.env");
    write(&brew, "HOMEBREW_NO_ANALYTICS=1\n");
    write(&sb.manager_file(Fake::Yarn), "enableScripts: true\n");
    let before = files(&sb);
    // A Homebrew of the sandbox's own.
    let name = if cfg!(windows) { "brew.cmd" } else { "brew" };
    write(&sb.bin.join(name), "#!/bin/sh\nexit 0\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(sb.bin.join(name), mode).unwrap();
    }
    sb.run(&["check", "install-scripts", "homebrew-updates", "--offline"]);
    assert!(read(&sb.manager_file(Fake::Yarn)).contains("enableScripts: false"));
    assert!(read(&brew).contains("HOMEBREW_NO_AUTO_UPDATE=1"));
    let undone = undo(&sb, &[]);
    assert_eq!(of(&undone, "yarn-scripts")["to"], "true");
    assert_eq!(of(&undone, "homebrew")["to"], serde_json::Value::Null);
    if !cfg!(windows) {
        assert_eq!(of(&undone, "npm-scripts")["to"], serde_json::Value::Null);
    }
    assert_eq!(read(&brew), "HOMEBREW_NO_ANALYTICS=1\n");
    // npm's file was not there before.
    assert!(!sb.manager_file(Fake::Npm).exists());
    assert_eq!(
        read(&sb.manager_file(Fake::Yarn)),
        before[&sb.manager_file(Fake::Yarn)].clone().unwrap()
    );
    let config = sb.read_config();
    assert!(
        config.contains("block = false") && config.contains("no_auto_update = false"),
        "{config}"
    );
}

/// What changes.json keeps, to look into or to change as a crash would.
fn journal(sb: &Sandbox) -> PathBuf {
    sb.state_home.join("lenstica").join("changes.json")
}

/// A machine where an earlier version set the cooldown and kept no note of it.
fn set_by_an_earlier_version(name: &str) -> Sandbox {
    let sb = Sandbox::new(name);
    sb.write_config(&BASE_CONFIG.replace("auto_apply = false", "auto_apply = true"));
    write(&sb.manager_file(Fake::Uv), "exclude-newer = \"1 day\"\n");
    // Set by hand: there is no backup, so Lenstica did not write it.
    write(
        &sb.manager_file(Fake::Yarn),
        "npmMinimalAgeGate: 10080\nenableScripts: false\n",
    );
    sb.run(&["check", "package-managers", "--offline"]).ok();
    std::fs::remove_file(journal(&sb)).unwrap();
    sb
}

#[test]
fn what_an_earlier_version_set_can_be_undone() {
    let sb = set_by_an_earlier_version("undo-earlier");
    let undone = undo(&sb, &[]);
    assert_eq!(of(&undone, "uv")["to"], "1 day");
    assert_eq!(
        read(&sb.manager_file(Fake::Uv)),
        "exclude-newer = \"1 day\"\n"
    );
    assert!(
        undone
            .as_array()
            .unwrap()
            .iter()
            .all(|u| u["setting"] != "yarn" && u["setting"] != "yarn-scripts"),
        "{undone:#}"
    );
    assert_eq!(sb.setting(Fake::Yarn), Some(Fake::Yarn.target(7)));
    if !cfg!(windows) {
        // npm was changed with its own command, so there is no proof that it
        // was Lenstica: only asked for by name.
        assert_eq!(of(&undone, "npm")["action"], "unsure");
        assert_eq!(sb.setting(Fake::Npm), Some(Fake::Npm.target(7)));
        assert_eq!(of(&undo(&sb, &["npm"]), "npm")["action"], "undone");
        assert_eq!(sb.setting(Fake::Npm), None);
    }

    // On a machine Lenstica has not run on, a setting is its owner's.
    let sb = Sandbox::new("undo-fresh");
    sb.write_config(&BASE_CONFIG.replace("auto_apply = false", "auto_apply = true"));
    write(&sb.manager_file(Fake::Uv), "exclude-newer = \"7 days\"\n");
    sb.run(&["check", "install-scripts", "--offline"]);
    assert_eq!(undo(&sb, &[]), serde_json::json!([]));
}

#[test]
fn a_dry_run_writes_nothing_and_says_what_undo_would_do() {
    let sb = set_by_an_earlier_version("undo-dry");
    let (before, config) = (files(&sb), sb.read_config());
    let run = sb.run(&["undo", "--dry-run", "--json"]);
    run.ok();
    assert_eq!(of(&run.json(), "uv")["action"], "would_undo");
    assert!(!journal(&sb).exists());
    assert_eq!((files(&sb), sb.read_config()), (before, config));

    write(&sb.manager_file(Fake::Uv), "exclude-newer = \"30 days\"\n");
    std::fs::remove_file(sb.manager_file(Fake::Bun)).unwrap();
    sb.run(&["apply", "bun"]).ok();
    write(
        &sb.manager_file(Fake::Bun),
        "[install]\nminimumReleaseAge = 1\n",
    );
    let run = sb.run(&["undo", "--dry-run", "--json"]);
    assert_eq!(of(&run.json(), "bun")["action"], "changed_since");
}

#[test]
fn an_empty_file_stays_and_a_link_stays_a_link() {
    let sb = Sandbox::new("undo-empty");
    #[cfg(unix)]
    let dotfiles = sb.home.join("dotfiles");
    for fake in Sandbox::platform_fakes() {
        let file = sb.manager_file(fake);
        write(&file, "");
        #[cfg(unix)]
        if matches!(fake, Fake::Npm | Fake::Uv) {
            let target = dotfiles.join(fake.id());
            write(&target, "");
            std::fs::remove_file(&file).unwrap();
            std::os::unix::fs::symlink(&target, &file).unwrap();
        }
    }
    sb.run(&["apply"]).ok();
    undo(&sb, &[]);
    for fake in Sandbox::platform_fakes() {
        let file = sb.manager_file(fake);
        assert_eq!(read(&file).trim(), "", "{}", fake.id());
        let link = cfg!(unix) && matches!(fake, Fake::Npm | Fake::Uv);
        assert_eq!(file.is_symlink(), link, "{}", fake.id());
    }
    #[cfg(unix)]
    assert_eq!(read(&dotfiles.join("npm")), "");
}

/// Cargo reads `config` over `config.toml` once there is one.
#[test]
fn only_the_file_lenstica_changed_is_put_back() {
    let sb = Sandbox::new("undo-moved");
    sb.run(&["apply", "cargo"]).ok();
    let changed = sb.manager_file(Fake::Cargo);
    let other = changed.with_file_name("config");
    let own = "[registry]\nglobal-min-publish-age = \"7 days\"\n";
    write(&other, own);
    assert_eq!(of(&undo(&sb, &[]), "cargo")["action"], "undone");
    assert!(!changed.exists());
    assert_eq!(read(&other), own);
}

#[test]
fn a_change_interrupted_half_way_can_be_undone() {
    let sb = Sandbox::new("undo-crash");
    let uv = sb.manager_file(Fake::Uv);
    write(&uv, "exclude-newer = \"1 day\"\n");
    sb.run(&["apply", "uv", "bun"]).ok();
    // As left by a crash before the write was confirmed, and before it was made.
    let mut kept: serde_json::Value = serde_json::from_str(&read(&journal(&sb))).unwrap();
    for change in kept["made"].as_array_mut().unwrap() {
        change["after"] = serde_json::Value::Null;
    }
    write(&journal(&sb), &kept.to_string());
    std::fs::remove_file(sb.manager_file(Fake::Bun)).unwrap();
    let undone = undo(&sb, &[]);
    assert_eq!(of(&undone, "uv")["to"], "1 day");
    assert_eq!(read(&uv), "exclude-newer = \"1 day\"\n");
    assert_eq!(of(&undone, "bun")["action"], "changed_since");
    assert!(!sb.manager_file(Fake::Bun).exists());
}

/// The same is said once in the terminal too; what was set stays.
#[test]
fn what_was_set_without_asking_is_said_once() {
    let sb = set_by_an_earlier_version("undo-unasked");
    let first = sb.run(&["status"]);
    first.ok();
    assert!(first.stderr.contains("without asking"), "{}", first.stderr);
    assert!(first.stderr.contains("lenstica undo ") && first.stderr.contains(" uv"));
    let second = sb.run(&["status"]);
    assert!(
        !second.stderr.contains("without asking"),
        "{}",
        second.stderr
    );
    assert_eq!(sb.setting(Fake::Uv), Some(Fake::Uv.target(7)));

    // Nothing to say where nothing was set that way.
    let sb = Sandbox::new("undo-asked");
    sb.run(&["apply"]).ok();
    assert!(!sb.run(&["status"]).stderr.contains("without asking"));
}
