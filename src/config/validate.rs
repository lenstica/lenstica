//! Settings that read as TOML but make no sense: out of range, unknown names,
//! templates that do not render, external lenses that cannot run.

use std::collections::BTreeSet;

use anyhow::{Result, bail};
use lenstica_lens::Category;

use super::{Config, MAX_DAYS};
use crate::{lenses, managers, prompt};

impl Config {
    /// Whether these settings make sense, and which one does not.
    pub fn validate(&self) -> Result<()> {
        if !(1..=MAX_DAYS).contains(&self.min_days) {
            bail!(
                "min_days must be between 1 and {MAX_DAYS}, got {}",
                self.min_days
            );
        }
        prompt::Templates::from_config(self).check()?;
        let builtin = lenses::registry(&Config::default());
        let mut ids = BTreeSet::new();
        for e in &self.external {
            // The id names the lens's state directory, so it must be a plain name.
            if e.id.is_empty()
                || !e
                    .id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            {
                bail!(
                    "external lens id `{}` must be letters, digits, `-` and `_` only",
                    e.id
                );
            }
            if e.command.is_empty() {
                bail!("external lens `{}` has an empty command", e.id);
            }
            if e.categories.is_empty() && e.format.default_categories().is_empty() {
                let ids: Vec<&str> = Category::ALL.iter().map(|c| c.id()).collect();
                bail!(
                    "external lens `{}`: say where it belongs with `categories = [...]`, one or more of {}",
                    e.id,
                    ids.join(", ")
                );
            }
            if e.interval_minutes == Some(0) {
                bail!(
                    "external lens `{}`: interval_minutes must be at least 1",
                    e.id
                );
            }
            if e.timeout_seconds == 0 {
                bail!(
                    "external lens `{}`: timeout_seconds must be at least 1",
                    e.id
                );
            }
            if builtin.iter().any(|r| r.id() == e.id) {
                bail!("external lens id `{}` is taken by a built-in lens", e.id);
            }
            if !ids.insert(e.id.as_str()) {
                bail!("external lens id `{}` is used twice", e.id);
            }
        }
        if self.audit.interval_minutes == 0 {
            bail!("audit.interval_minutes must be at least 1");
        }
        if self.monitor.interval_minutes == 0 {
            bail!("monitor.interval_minutes must be at least 1");
        }
        let known = managers::ids();
        for id in &self.managers.disabled {
            if !known.contains(&id.as_str()) {
                bail!(
                    "managers.disabled: unknown package manager `{id}` (known: {})",
                    known.join(", ")
                );
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_prompt_template_makes_the_settings_invalid() {
        let cfg: Config = toml::from_str("[prompts]\nfinding = \"{{nope}}\"").unwrap();
        assert!(
            cfg.validate()
                .unwrap_err()
                .to_string()
                .contains("prompts.finding")
        );
    }

    #[test]
    fn an_external_report_tool_says_where_it_belongs() {
        let tool = "[[external]]\nid = \"mine\"\ncommand = [\"mine\"]\n";
        let cfg: Config = toml::from_str(tool).unwrap();
        let err = cfg.validate().unwrap_err().to_string();
        assert!(err.contains("categories = [...]"), "{err}");
        let cfg: Config = toml::from_str(&format!("{tool}categories = [\"network\"]")).unwrap();
        cfg.validate().unwrap();
        let cfg: Config = toml::from_str(
            "[[external]]\nid = \"gl\"\ncommand = [\"gitleaks\"]\nformat = \"gitleaks\"",
        )
        .unwrap();
        cfg.validate().unwrap();
    }

    #[test]
    fn rejects_bad_values() {
        let cfg: Config = toml::from_str("min_days = 0").unwrap();
        assert!(cfg.validate().is_err());
        let cfg: Config = toml::from_str("[managers]\ndisabled = [\"nmp\"]").unwrap();
        assert!(cfg.validate().is_err());
    }
}
