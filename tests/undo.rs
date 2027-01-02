//! `lenstica undo`: every setting Lenstica writes goes back to what it was,
//! and is left alone from then on.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::{BASE_CONFIG, Fake, Sandbox, outcome, read, write};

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
    for linked in [false, true] {
        let sb = Sandbox::new("undo-empty");
        // Linked files have names of their own, as dotfiles often do.
        let target = |fake: Fake| sb.home.join("dotfiles").join(fake.id());
        for fake in Sandbox::platform_fakes() {
            let file = sb.manager_file(fake);
            write(&file, "");
            #[cfg(unix)]
            if linked {
                write(&target(fake), "");
                std::fs::remove_file(&file).unwrap();
                std::os::unix::fs::symlink(target(fake), &file).unwrap();
            }
        }
        let linked = linked && cfg!(unix);
        sb.run(&["apply"]).ok();
        for fake in Sandbox::platform_fakes() {
            assert_eq!(sb.setting(fake), Some(fake.target(7)), "{}", fake.id());
        }
        undo(&sb, &[]);
        for fake in Sandbox::platform_fakes() {
            let file = sb.manager_file(fake);
            assert_eq!(read(&file), "", "{}", fake.id());
            assert_eq!(file.is_symlink(), linked, "{}", fake.id());
            assert!(!linked || target(fake).is_file(), "{}", fake.id());
        }
    }
}

/// Files Lenstica can't be sure to read as their tool does.
#[test]
fn an_unusual_file_is_left_as_it_is() {
    let sb = Sandbox::new("undo-unusual");
    let yarn = "  npmMinimalAgeGate: 60\n  nodeLinker: node-modules\n";
    write(&sb.manager_file(Fake::Yarn), yarn);
    let pip = "[install]\nuploaded-prior-to =\n    P1D\n";
    write(&sb.manager_file(Fake::Pip), pip);
    let outcomes = sb.run(&["apply", "--json"]).json();
    let action = |id| outcome(&outcomes, id)["action"].clone();
    assert_eq!(action("yarn"), "failed", "{outcomes:#}");
    assert_eq!(read(&sb.manager_file(Fake::Yarn)), yarn);
    if !cfg!(windows) {
        assert_eq!(action("pip"), "failed", "{outcomes:#}");
    }
    assert_eq!(read(&sb.manager_file(Fake::Pip)), pip);
    assert_eq!(action("bun"), "changed", "{outcomes:#}");
}

/// What a check does by itself never lowers a stronger setting, even one that
/// something else hides; and a value npm is given another way is left alone.
#[cfg(unix)]
#[test]
fn a_stronger_setting_is_never_lowered_by_itself() {
    let sb = Sandbox::new("undo-stronger");
    sb.write_config(&BASE_CONFIG.replace("auto_apply = false", "auto_apply = true"));
    let npmrc = sb.manager_file(Fake::Npm);
    write(&npmrc, "min-release-age=14\n");
    // An npm that reports 1, as with a project's or an administrator's setting.
    let npm = sb.bin.join("npm");
    let script = read(&npm).replace("echo \"${value:-undefined}\"", "echo 1");
    std::fs::write(&npm, script).unwrap();
    sb.run(&["check", "package-managers", "--offline"]);
    assert_eq!(read(&npmrc), "min-release-age=14\n");
    // Asked for, it is set.
    sb.run(&["apply", "npm"]);
    assert_eq!(read(&npmrc), "min-release-age=7\n");
}

/// Nor is one it can't read, which may be stronger.
#[test]
fn a_value_that_is_not_understood_is_replaced_only_when_asked() {
    let sb = Sandbox::new("undo-expression");
    sb.write_config(&BASE_CONFIG.replace("auto_apply = false", "auto_apply = true"));
    let yarnrc = sb.manager_file(Fake::Yarn);
    let own = "npmMinimalAgeGate: \"${MY_AGE:-20160}\"\n";
    write(&yarnrc, own);
    sb.run(&["check", "package-managers", "--offline"]);
    assert_eq!(read(&yarnrc), own);
    sb.run(&["apply", "yarn"]).ok();
    assert_eq!(sb.setting(Fake::Yarn), Some(Fake::Yarn.target(7)));
    undo(&sb, &["yarn"]);
    assert_eq!(read(&yarnrc), own);
}

/// What the environment says wins over the file, so the file alone is no proof.
#[test]
fn a_setting_the_environment_overrides_does_not_pass() {
    let sb = Sandbox::new("undo-environment");
    sb.run(&["apply", "yarn"]).ok();
    let check = |env: &[(&str, &str)]| {
        let args = [
            "check",
            "package-managers",
            "install-scripts",
            "--offline",
            "--json",
        ];
        let out = sb
            .command(&args)
            .envs(env.iter().copied())
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    };
    assert!(!check(&[]).contains("yarn|"));
    let found = check(&[("YARN_NPM_MINIMAL_AGE_GATE", "1440")]);
    assert!(found.contains("\"yarn|Error"), "{found}");
    assert!(
        found.contains("YARN_NPM_MINIMAL_AGE_GATE is set"),
        "{found}"
    );
    // Nor is the file changed for nothing, or said to be.
    let file = sb.manager_file(Fake::Yarn);
    write(&file, "npmMinimalAgeGate: 60\n");
    let out = sb
        .command(&["apply", "yarn", "--dry-run", "--json"])
        .env("YARN_NPM_MINIMAL_AGE_GATE", "1440")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"failed\""));
    assert_eq!(read(&file), "npmMinimalAgeGate: 60\n");

    write(&file, "enableScripts: false\n");
    assert!(!check(&[]).contains("open|yarn"));
    assert!(check(&[("YARN_ENABLE_SCRIPTS", "true")]).contains("open|yarn"));
}

/// A backup Lenstica did not make is not its to remove.
#[cfg(unix)]
#[test]
fn someone_elses_backup_stays() {
    let sb = Sandbox::new("undo-backup");
    let npmrc = sb.manager_file(Fake::Npm);
    write(&npmrc, "a=1\n");
    write(&backup(&npmrc), "a=1\n");
    sb.run(&["apply", "npm"]).ok();
    undo(&sb, &[]);
    assert_eq!(read(&npmrc), "a=1\n");
    assert!(backup(&npmrc).exists());
}

/// What npm and pip themselves would have dropped.
#[cfg(unix)]
#[test]
fn comments_around_a_setting_stay() {
    let sb = Sandbox::new("undo-comments");
    let npm = "; mine\n//npm.example.com/:_authToken=${TOKEN}\nmin-release-age=1\n# end\n";
    write(&sb.manager_file(Fake::Npm), npm);
    let pip = "# mine\n[install] # policy\nuploaded-prior-to = P1D\n\n[list]\nformat = json\n";
    write(&sb.manager_file(Fake::Pip), pip);
    sb.run(&["apply", "npm", "pip"]).ok();
    assert_eq!(
        read(&sb.manager_file(Fake::Npm)),
        npm.replace("age=1", "age=7")
    );
    assert_eq!(read(&sb.manager_file(Fake::Pip)), pip.replace("P1D", "P7D"));
    // A token is not copied anywhere.
    assert!(!backup(&sb.manager_file(Fake::Npm)).exists());
    assert!(!read(&journal(&sb)).contains("TOKEN"));
    undo(&sb, &[]);
    assert_eq!(read(&sb.manager_file(Fake::Npm)), npm);
    assert_eq!(read(&sb.manager_file(Fake::Pip)), pip);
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
    // As left by a stop while setting another age, before the file was written.
    let mut kept: serde_json::Value = serde_json::from_str(&read(&journal(&sb))).unwrap();
    for change in kept["made"].as_array_mut().unwrap() {
        let after = change["after"].as_array_mut().unwrap();
        after.push(serde_json::json!(["another age"]));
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
    // Told to run nothing, it doesn't look.
    let none = sb.run(&["status", "--no-run"]);
    assert!(!none.stderr.contains("without asking"), "{}", none.stderr);
    assert!(!journal(&sb).exists());
    let first = sb.run(&["status"]);
    first.ok();
    assert!(first.stderr.contains("without asking"), "{}", first.stderr);
    assert!(first.stderr.contains("lenstica undo ") && first.stderr.contains(" uv"));
    if !cfg!(windows) {
        // pip's may be someone's own, so it is not among those to put back.
        let sure = first
            .stderr
            .lines()
            .find(|l| l.starts_with("To put it back"));
        assert!(!sure.unwrap().contains("pip"), "{}", first.stderr);
        assert!(
            first.stderr.contains("set these yourself: npm"),
            "{}",
            first.stderr
        );
    }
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

/// A settings file without the list leaves uv and pip alone, and still does
/// once something else is added to it.
#[test]
fn leaving_one_alone_does_not_take_on_others() {
    let sb = Sandbox::new("undo-inline");
    let config = BASE_CONFIG.replace("[managers]\ndisabled = []\n", "");
    sb.write_config(&format!("managers = {{ extra_path = [] }}\n{config}"));
    sb.run(&["apply", "bun"]).ok();
    undo(&sb, &["bun"]);
    let config = sb.read_config();
    for id in ["uv", "pip", "bun"] {
        assert!(config.contains(&format!("\"{id}\"")), "{config}");
    }
    sb.run(&["apply"]).ok();
    assert_eq!(sb.setting(Fake::Uv), None);
    assert_eq!(sb.setting(Fake::Bun), None);
    assert_eq!(sb.setting(Fake::Yarn), Some(Fake::Yarn.target(7)));
}
