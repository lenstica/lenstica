//! Project files that lower the cooldown for one repository: found under the
//! search roots by `lenstica scan` and the `project-settings` lens, reported,
//! and never edited.

mod common;

use common::Sandbox;

#[test]
fn scan_reports_project_files_that_weaken_the_cooldown() {
    let sb = Sandbox::new("scan");
    let weak = [
        (
            "code/web/pnpm-workspace.yaml",
            "packages:\n  - app\nminimumReleaseAge: 60\n",
            "pnpm",
            "1 hour",
        ),
        ("code/api/.npmrc", "min-release-age=0\n", "npm", "disabled"),
        (
            "code/py/pyproject.toml",
            "[tool.uv]\nexclude-newer = \"2 days\"\n",
            "uv",
            "2 days",
        ),
        (
            "code/rs/.cargo/config.toml",
            "[registry]\nglobal-min-publish-age = \"1 day\"\n",
            "cargo",
            "1 day",
        ),
        (
            "code/bun/bunfig.toml",
            "[install]\nminimumReleaseAge = 3600\n",
            "bun",
            "1 hour",
        ),
        (
            "code/yarn/.yarnrc.yml",
            "npmMinimalAgeGate: 1440\n",
            "yarn",
            "1 day",
        ),
        (
            "code/poetry/poetry.toml",
            "[solver]\nmin-release-age = 3\n",
            "poetry",
            "3 days",
        ),
    ];
    // Strong enough, or not where a package manager reads it.
    let fine = [
        (
            "code/strong/pnpm-workspace.yaml",
            "minimumReleaseAge: 20160\n",
        ),
        ("code/exact/.npmrc", "min-release-age=7\n"),
        ("code/web/node_modules/dep/.npmrc", "min-release-age=0\n"),
        ("code/.hidden/.yarnrc.yml", "npmMinimalAgeGate: 0\n"),
        ("elsewhere/.npmrc", "min-release-age=0\n"),
        ("code/notes/uv.toml.txt", "exclude-newer = \"1 day\"\n"),
    ];
    let mut originals = Vec::new();
    for (rel, text, ..) in weak {
        originals.push((sb.write_home(rel, text), text));
    }
    for (rel, text) in fine {
        originals.push((sb.write_home(rel, text), text));
    }

    let run = sb.run(&["scan", "--json"]);
    run.expect_code(1);
    let results = run.json();
    let result = &results.as_array().expect("a list of lens results")[0];
    assert_eq!(result["id"], "project-settings");
    assert!(result["error"].is_null(), "{result:#}");
    let findings = result["findings"].as_array().unwrap();
    assert_eq!(findings.len(), weak.len(), "{result:#}");
    for (rel, _, manager, age) in weak {
        let label = format!(
            "~{}{}",
            std::path::MAIN_SEPARATOR,
            rel.replace('/', std::path::MAIN_SEPARATOR_STR)
        );
        let f = findings
            .iter()
            .find(|f| f["locations"][0]["label"] == label)
            .unwrap_or_else(|| panic!("{rel} not reported: {result:#}"));
        assert_eq!(
            f["title"],
            format!("{label} lowers the {manager} cooldown to {age}"),
            "{f:#}"
        );
        assert_eq!(f["severity"], "medium");
        assert_eq!(f["fixable"], false, "project files are never edited");
    }
    assert!(
        result["summary"].as_str().unwrap().starts_with(&format!(
            "{} project files weaken the cooldown under ~",
            weak.len()
        )),
        "{}",
        result["summary"]
    );

    // The text form lists the same files, with the remedy.
    let text = sb.run(&["scan"]);
    text.expect_code(1);
    assert!(
        text.stdout.contains("Lenstica never edits project files"),
        "{}",
        text.stdout
    );

    // Nothing was edited, and nothing was backed up.
    for (path, text) in originals {
        assert_eq!(common::read(&path), text, "{}", path.display());
    }
    let backups: Vec<_> = walk(&sb.home.join("code"))
        .into_iter()
        .filter(|p| p.to_string_lossy().ends_with(".lenstica-backup"))
        .collect();
    assert!(backups.is_empty(), "{backups:?}");
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path);
        }
    }
    out
}

#[test]
fn a_clean_tree_passes_and_excluded_folders_are_skipped() {
    let sb = Sandbox::new("scan-clean");
    sb.write_home("code/app/pnpm-workspace.yaml", "minimumReleaseAge: 10080\n");
    let run = sb.run(&["check", "project-settings", "--offline", "--json"]);
    run.ok();
    let summary = run.json()["project-settings"]["summary"].clone();
    assert!(
        summary
            .as_str()
            .unwrap()
            .starts_with("No project setting weakens the cooldown under ~"),
        "{summary}"
    );

    // A weak file in a folder the settings leave out is not reported.
    sb.write_home("code/old/fixtures/.npmrc", "min-release-age=0\n");
    sb.write_config(&common::BASE_CONFIG.replace(
        "worktrees = false",
        "worktrees = false\nexclude = [\"fixtures\"]",
    ));
    sb.run(&["check", "project-settings", "--offline", "-q"])
        .ok();
    sb.write_config(common::BASE_CONFIG);
    sb.run(&["check", "project-settings", "--offline", "-q"])
        .expect_code(1);

    // With a higher cooldown, the 7-day file is now the weak one.
    sb.write_config(&common::BASE_CONFIG.replace("min_days = 7", "min_days = 30"));
    let run = sb.run(&["check", "project-settings", "--offline", "--json"]);
    run.expect_code(1);
    let titles: Vec<String> = run.json()["project-settings"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["title"].as_str().unwrap().to_string())
        .collect();
    assert!(
        titles
            .iter()
            .any(|t| t.ends_with("lowers the pnpm cooldown to 7 days")),
        "{titles:?}"
    );
}

#[test]
fn scan_with_the_lens_turned_off_says_so() {
    let sb = Sandbox::new("scan-off");
    sb.write_config(&format!(
        "{}\n[lenses.project-settings]\nenabled = false\n",
        common::BASE_CONFIG
    ));
    let run = sb.run(&["scan"]);
    run.expect_code(2);
    assert!(
        run.stderr
            .contains("the project-settings lens is turned off"),
        "{}",
        run.stderr
    );
}
