//! One setting in a file of any of the formats Lenstica knows: read, set and
//! removed in the file's text, so what was there can be put back without
//! touching the rest of it.

use anyhow::{Context, Result, bail};

use super::{
    ini_check, ini_literal, ini_put, ini_section_at, toml_check, toml_has_table, toml_literal,
    toml_remove, toml_set, yaml_check, yaml_literal_top, yaml_remove_top, yaml_set_top,
};

/// Where a setting is in its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Of an INI file: outside any section, as npm and pnpm have them, or in
    /// one, as pip does.
    Ini(Option<&'static str>, &'static str),
    /// A top-level key of a YAML file.
    Yaml(&'static str),
    /// A TOML key, after its tables.
    Toml(&'static [&'static str]),
    /// A `NAME=value` line, as an environment file has them.
    Env(&'static str),
}

impl Key {
    /// An error when the key is not read or changed safely in `src`, as it is
    /// written there.
    pub fn check(self, src: &str) -> Result<()> {
        if src.starts_with('\u{feff}') {
            bail!("the file starts with a byte order mark");
        }
        match self {
            Self::Ini(section, key) => ini_check(src, section, key),
            Self::Yaml(key) => yaml_check(src, key),
            Self::Toml(keys) => toml_check(src, keys),
            Self::Env(name) => {
                if src.lines().filter(|l| env_value(l, name).is_some()).count() > 1 {
                    bail!("{name} is set more than once");
                }
                Ok(())
            }
        }
    }

    /// The value as the file writes it, quotes included, without a comment after it.
    pub fn get(self, src: &str) -> Result<Option<String>> {
        Ok(match self {
            Self::Ini(section, key) => ini_literal(src, section, key),
            Self::Yaml(key) => yaml_literal_top(src, key),
            Self::Toml(keys) => toml_literal(src, keys)?,
            Self::Env(name) => src
                .lines()
                .filter_map(|line| env_value(line, name))
                .next_back()
                .map(str::to_string),
        })
    }

    /// Whether the section or table the key belongs in is there.
    pub fn has_table(self, src: &str) -> Result<bool> {
        Ok(match self {
            Self::Ini(Some(section), _) => ini_section_at(src, section).is_some(),
            Self::Toml([tables @ .., _]) => toml_has_table(src, tables)?,
            Self::Ini(None, _) | Self::Toml([]) | Self::Yaml(_) | Self::Env(_) => true,
        })
    }

    /// `src` with this key set to `value` (as [`Key::get`] gives it), or
    /// without it. `table`: also without its section or table, once empty.
    pub fn put(self, src: &str, value: Option<&str>, table: bool) -> Result<String> {
        Ok(match (self, value) {
            (Self::Ini(section, key), value) => ini_put(src, section, key, value, table),
            (Self::Yaml(key), Some(v)) => yaml_set_top(src, key, v),
            (Self::Yaml(key), None) => yaml_remove_top(src, key),
            (Self::Toml(keys), Some(v)) => {
                let value = v.parse().with_context(|| format!("`{v}` is not TOML"))?;
                toml_set(src, keys, value)?
            }
            (Self::Toml(keys), None) => toml_remove(src, keys, table)?,
            (Self::Env(name), value) => env_put(src, name, value),
        })
    }
}

fn env_value<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.trim().strip_prefix(name)?.strip_prefix('=')
}

fn env_put(src: &str, name: &str, value: Option<&str>) -> String {
    let newline = if src.contains("\r\n") { "\r\n" } else { "\n" };
    let mut wanted = value.map(|v| format!("{name}={v}{newline}"));
    let mut text = String::new();
    for line in src.split_inclusive('\n') {
        if env_value(line, name).is_none() {
            text.push_str(line);
        } else if let Some(wanted) = wanted.take() {
            text.push_str(&wanted);
        }
    }
    if let Some(wanted) = wanted {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push_str(newline);
        }
        text.push_str(&wanted);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const NPM: Key = Key::Ini(None, "min-release-age");
    const PIP: Key = Key::Ini(Some("install"), "uploaded-prior-to");
    const YAML: Key = Key::Yaml("npmMinimalAgeGate");
    const TOML: Key = Key::Toml(&["install", "minimumReleaseAge"]);
    const TOP: Key = Key::Toml(&["exclude-newer"]);
    const ENV: Key = Key::Env("HOMEBREW_NO_AUTO_UPDATE");

    #[test]
    fn a_value_goes_back_as_its_file_wrote_it() {
        for (key, src, set, back) in [
            (NPM, "a=1\nmin-release-age=1\nb=2\n", "7", "1"),
            (
                PIP,
                "[install]\nuploaded-prior-to = P1D\n\n[list]\nformat = columns\n",
                "P7D",
                "P1D",
            ),
            (
                YAML,
                "a: 1\nnpmMinimalAgeGate: \"60\"\nb:\n  - c\n",
                "10080",
                "\"60\"",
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
            (ENV, "A=1\nHOMEBREW_NO_AUTO_UPDATE=0\nB=2\n", "1", "0"),
            (ENV, "A=1\r\nHOMEBREW_NO_AUTO_UPDATE=0\r\n", "1", "0"),
            // Empty is not the same as absent: to npm, `ignore-scripts=` is on.
            (NPM, "a=1\nmin-release-age=\nb=2\n", "7", ""),
        ] {
            assert_eq!(key.get(src).unwrap().as_deref(), Some(back));
            let changed = key.put(src, Some(set), false).unwrap();
            assert_eq!(
                key.get(&changed).unwrap().as_deref(),
                Some(set),
                "{changed}"
            );
            assert_eq!(key.put(&changed, Some(back), false).unwrap(), src);
        }
    }

    #[test]
    fn a_value_that_was_not_there_goes_and_nothing_else() {
        for (key, src, set) in [
            (NPM, "; mine\nregistry=https://npm.example.com/\n", "7"),
            (PIP, "", "P7D"),
            (PIP, "[global]\ntimeout = 5\n", "P7D"),
            (PIP, "[install]\n# mine\n", "P7D"),
            (YAML, "nodeLinker: node-modules\n", "10080"),
            (TOML, "", "604800"),
            (TOML, "# mine\n[run]\nshell = \"bun\"\n", "604800"),
            (TOML, "[install]\n# keep\nregistry = \"x\"\n", "604800"),
            // A table of the user's own stays, empty as it was.
            (TOML, "# mine\n[install]\n", "604800"),
            (TOP, "[pip]\nx = 1\n", "\"7 days\""),
            (TOP, "offline = true\n", "\"7 days\""),
            (ENV, "A=1\n", "1"),
        ] {
            let made = !key.has_table(src).unwrap();
            let changed = key.put(src, Some(set), false).unwrap();
            assert_eq!(
                key.get(&changed).unwrap().as_deref(),
                Some(set),
                "{changed}"
            );
            assert_eq!(key.put(&changed, None, made).unwrap(), src, "{changed}");
        }
    }

    proptest! {
        /// Whatever else a file holds, setting and removing leaves the rest.
        #[test]
        fn removing_keeps_every_other_line(lines in prop::collection::vec("[a-z]{1,6}", 0..6)) {
            for (key, between) in [(NPM, "="), (YAML, ": "), (ENV, "=")] {
                let src: String = lines.iter().map(|l| format!("{l}{between}{l}\n")).collect();
                let changed = key.put(&src, Some("1"), false).unwrap();
                prop_assert_eq!(key.put(&changed, None, false).unwrap(), src);
            }
        }
    }
}
