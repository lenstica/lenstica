//! One setting in a file of any of the formats Lenstica knows: read, set and
//! removed as its file writes it, so what was there can be put back.

use anyhow::{Context, Result, bail};

use super::{
    ini_get, toml_literal, toml_remove, toml_set, yaml_get_top, yaml_remove_top, yaml_set_top,
};

/// Where a setting is in its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Of an INI file's section (`None`: outside any). Only read.
    Ini(Option<&'static str>, &'static str),
    /// A top-level key of a YAML file.
    Yaml(&'static str),
    /// A TOML key, after its tables.
    Toml(&'static [&'static str]),
    /// A `NAME=value` line, as an environment file has them.
    Env(&'static str),
}

impl Key {
    pub fn get(self, src: &str) -> Result<Option<String>> {
        Ok(match self {
            Self::Ini(section, key) => ini_get(src, section, key),
            Self::Yaml(key) => yaml_get_top(src, key),
            Self::Toml(keys) => toml_literal(src, keys)?,
            Self::Env(name) => src
                .lines()
                .filter_map(|line| env_value(line, name))
                .next_back()
                .map(str::to_string),
        })
    }

    /// `src` with this key set to `value` (as [`Key::get`] gives it), or without it.
    pub fn put(self, src: &str, value: Option<&str>) -> Result<String> {
        Ok(match (self, value) {
            (Self::Ini(..), _) => bail!("INI files are changed by their own tool"),
            (Self::Yaml(key), Some(v)) => yaml_set_top(src, key, v),
            (Self::Yaml(key), None) => yaml_remove_top(src, key),
            (Self::Toml(keys), Some(v)) => {
                let value = v.parse().with_context(|| format!("`{v}` is not TOML"))?;
                toml_set(src, keys, value)?
            }
            (Self::Toml(keys), None) => toml_remove(src, keys)?,
            (Self::Env(name), value) => {
                let mut text: String = src
                    .split_inclusive('\n')
                    .filter(|line| env_value(line, name).is_none())
                    .collect();
                if let Some(v) = value {
                    if !text.is_empty() && !text.ends_with('\n') {
                        text.push('\n');
                    }
                    text.push_str(&format!("{name}={v}\n"));
                }
                text
            }
        })
    }
}

fn env_value<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.trim().strip_prefix(name)?.strip_prefix('=')
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const YAML: Key = Key::Yaml("npmMinimalAgeGate");
    const TOML: Key = Key::Toml(&["install", "minimumReleaseAge"]);
    const ENV: Key = Key::Env("HOMEBREW_NO_AUTO_UPDATE");

    #[test]
    fn a_setting_goes_back_as_its_file_wrote_it() {
        for (key, src, set, back) in [
            (
                YAML,
                "a: 1\nnpmMinimalAgeGate: 60\nb:\n  - c\n",
                "10080",
                "60",
            ),
            (
                TOML,
                "# mine\n[install]\nminimumReleaseAge = 60\n",
                "604800",
                "60",
            ),
            (
                TOML,
                "[install]\nminimumReleaseAge = \"1 day\"\n",
                "604800",
                "\"1 day\"",
            ),
            (ENV, "A=1\nHOMEBREW_NO_AUTO_UPDATE=0\n", "1", "0"),
        ] {
            assert_eq!(key.get(src).unwrap().as_deref(), Some(back));
            let changed = key.put(src, Some(set)).unwrap();
            assert_eq!(key.get(&changed).unwrap().as_deref(), Some(set));
            assert_eq!(key.put(&changed, Some(back)).unwrap(), src);
        }
    }

    #[test]
    fn a_setting_that_was_not_there_goes_with_its_table() {
        for (key, src, set) in [
            (YAML, "nodeLinker: node-modules\n", "10080"),
            (TOML, "", "604800"),
            (TOML, "# mine\n[run]\nshell = \"bun\"\n", "604800"),
            (TOML, "[install]\n# keep\nregistry = \"x\"\n", "604800"),
            (
                Key::Toml(&["exclude-newer"]),
                "[pip]\nx = 1\n",
                "\"7 days\"",
            ),
            (
                Key::Toml(&["exclude-newer"]),
                "offline = true\n",
                "\"7 days\"",
            ),
            (ENV, "A=1\n", "1"),
        ] {
            let changed = key.put(src, Some(set)).unwrap();
            assert_eq!(key.put(&changed, None).unwrap(), src, "{changed}");
        }
        assert!(Key::Ini(None, "x").put("", None).is_err());
    }

    proptest! {
        /// Whatever else a YAML file holds, removing a setting leaves the rest.
        #[test]
        fn removing_keeps_every_other_line(lines in prop::collection::vec("[a-z]{1,6}: [a-z0-9]{1,6}", 0..6)) {
            let src: String = lines.iter().map(|l| format!("{l}\n")).collect();
            let changed = YAML.put(&src, Some("10080")).unwrap();
            prop_assert_eq!(YAML.put(&changed, None).unwrap(), src);
        }
    }
}
