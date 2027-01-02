//! The settings file as Lenstica first writes it: every setting at its
//! default, each with a comment saying what it does (`lenstica.toml` here).
//! Settings added in a later version are copied from it into the user's file.

use std::path::PathBuf;

use anyhow::{Context, Result};
use toml_edit::DocumentMut;

use super::{Config, path};
use crate::{files, paths};

/// The template; `__ROOTS__` becomes the search roots found on this machine.
pub(super) const TEMPLATE: &str = include_str!("lenstica.toml");

/// Folder names people keep code in.
pub const USUAL_FOLDERS: [&str; 8] = [
    "Developer",
    "Projects",
    "src",
    "code",
    "dev",
    "repos",
    "source",
    "workspace",
];

/// Those that exist here, as `~/...`.
pub fn usual_folders() -> Vec<String> {
    USUAL_FOLDERS
        .iter()
        .filter(|name| paths::home().join(name).is_dir())
        .map(|name| format!("~/{name}"))
        .collect()
}

/// The template for this machine.
pub(super) fn render() -> String {
    let roots: Vec<String> = usual_folders().iter().map(|f| format!("\"{f}\"")).collect();
    TEMPLATE.replace("__ROOTS__", &roots.join(", "))
}

/// A new settings file, for which the app's first screen is still to be
/// answered. One from before there was such a screen is added `started = true`.
pub(super) fn fresh() -> String {
    render().replace("\nstarted = true\n", "\nstarted = false\n")
}

fn create() -> Result<()> {
    files::write_atomic(&path(), &fresh())
}

/// Make sure the settings file exists (from the documented template), without
/// reading it: opening a broken file to repair it must still work.
pub fn ensure_exists() -> Result<PathBuf> {
    let path = path();
    if !path.exists() {
        create()?;
    }
    Ok(path)
}

/// Create the settings file on first run, and add the settings introduced
/// since it was written. Done once at start-up; a file that does not read is
/// left alone, for [`Config::load`] to report.
pub fn prepare_file() -> Result<()> {
    let path = path();
    let Some(src) = files::read_optional(&path)? else {
        return create();
    };
    match add_missing_settings(&src) {
        // Written only when the result still reads: a new key must never
        // be what breaks the user's file.
        Ok(Some(upgraded)) if toml::from_str::<Config>(&upgraded).is_ok() => {
            files::write_atomic(&path, &upgraded)
        }
        _ => Ok(()),
    }
}

/// Settings added to Lenstica after the file was written, taken from the
/// template with their comments, so every option stays documented in the
/// user's own file. Existing values are never touched. `None` if nothing is missing.
pub(super) fn add_missing_settings(src: &str) -> Result<Option<String>> {
    // Older names for a template table: a file that still uses one has the table.
    const ALIASES: &[(&str, &str)] = &[("lenses", "checkers")];
    let template: DocumentMut = render().parse().expect("the template is valid TOML");
    let mut doc: DocumentMut = src
        .parse()
        .with_context(|| format!("invalid TOML in {}", path().display()))?;
    let mut changed = false;
    for (name, item) in template.as_table() {
        if ALIASES
            .iter()
            .any(|(new, old)| *new == name && doc.contains_key(old))
        {
            continue;
        }
        let (key, _) = template
            .as_table()
            .get_key_value(name)
            .expect("iterating its own keys");
        let Some(existing) = doc.as_table_mut().get_mut(name) else {
            let mut item = item.clone();
            if let Some(table) = item.as_table_mut() {
                // Append after the user's own tables rather than at the template's position.
                table.set_position(None);
            }
            doc.as_table_mut().insert_formatted(key, item);
            changed = true;
            continue;
        };
        let (Some(wanted), Some(have)) = (item.as_table(), existing.as_table_mut()) else {
            continue;
        };
        for (sub, value) in wanted {
            if !have.contains_key(sub) {
                let (sub_key, _) = wanted.get_key_value(sub).expect("iterating its own keys");
                have.insert_formatted(sub_key, value.clone());
                changed = true;
            }
        }
    }
    Ok(changed.then(|| doc.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Appearance;

    #[test]
    fn template_parses_to_the_defaults() {
        let cfg: Config =
            toml::from_str(&TEMPLATE.replace("__ROOTS__", "\"~/Developer\"")).unwrap();
        assert_eq!(cfg.min_days, 7);
        assert_eq!(cfg.monitor.interval_minutes, 15);
        assert!(!cfg.monitor.auto_apply && cfg.monitor.notify);
        assert_eq!(cfg.scan.roots, vec!["~/Developer"]);
        assert_eq!(cfg.window.appearance, Appearance::System);
        assert_eq!(cfg.apps.editor, "system");
        cfg.validate().unwrap();
    }

    #[test]
    fn adds_missing_settings_without_touching_existing_ones() {
        let old = "# mine\nmin_days = 3\n\n[scan]\nroots = [\"~/code\"]\nmax_depth = 2\n";
        let new = add_missing_settings(old)
            .unwrap()
            .expect("[audit] and scan.worktrees are missing");
        assert!(new.starts_with("# mine\nmin_days = 3\n"), "{new}");
        let cfg: Config = toml::from_str(&new).unwrap();
        assert_eq!((cfg.min_days, cfg.scan.max_depth), (3, 2));
        assert_eq!(cfg.scan.roots, vec!["~/code"]);
        assert!(
            new.contains("# Also search every git worktree") && new.contains("worktrees = true")
        );
        assert!(new.contains("[audit]") && new.contains("[monitor]"));
        assert_eq!(
            add_missing_settings(&new).unwrap(),
            None,
            "second pass adds nothing"
        );
    }

    /// The template documents every setting, each at its default, and
    /// nothing else: a misspelt key in it would be silently ignored, and a
    /// setting missing from it would never be added to users' files.
    #[test]
    fn the_template_is_exactly_the_defaults() {
        let template: toml::Table = toml::from_str(&TEMPLATE.replace("__ROOTS__", "")).unwrap();
        let mut defaults = toml::Table::try_from(Config::default()).unwrap();
        // `[[external]]` is only an example in comments: there is none by default.
        assert_eq!(
            defaults.remove("external"),
            Some(toml::Value::Array(Vec::new()))
        );
        for (key, value) in &template {
            let Some(default) = defaults.get(key) else {
                panic!("the template's `{key}` is not a setting");
            };
            if let (Some(t), Some(d)) = (value.as_table(), default.as_table()) {
                for sub in t.keys() {
                    assert!(
                        d.contains_key(sub),
                        "the template's `{key}.{sub}` is not a setting"
                    );
                }
                for sub in d.keys() {
                    assert!(
                        t.contains_key(sub),
                        "`{key}.{sub}` is missing from the template"
                    );
                }
            }
            assert_eq!(value, default, "the template's `{key}` is not the default");
        }
        for key in defaults.keys() {
            assert!(
                template.contains_key(key),
                "`{key}` is missing from the template"
            );
        }
    }
}
