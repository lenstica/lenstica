//! Top-level scalar keys of a YAML file (`.yarnrc.yml`,
//! `pnpm-workspace.yaml`), read and replaced line by line.

use anyhow::{Result, bail};

use crate::duration::unquote;

fn yaml_key_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(key).or_else(|| {
        ['"', '\''].into_iter().find_map(|q| {
            line.strip_prefix(q)
                .and_then(|l| l.strip_prefix(key))
                .and_then(|l| l.strip_prefix(q))
        })
    })?;
    rest.trim_start().strip_prefix(':')
}

fn strip_yaml_comment(value: &str) -> &str {
    let v = value.trim();
    if v.starts_with('"') || v.starts_with('\'') {
        let quote = v.as_bytes()[0] as char;
        return match v[1..].find(quote) {
            Some(end) => &v[..end + 2],
            None => v,
        };
    }
    match v.find(" #") {
        Some(i) => v[..i].trim_end(),
        None if v.starts_with('#') => "",
        None => v,
    }
}

pub fn yaml_get_top(src: &str, key: &str) -> Option<String> {
    yaml_literal_top(src, key)
        .map(|v| unquote(&v).to_string())
        .filter(|v| !v.is_empty())
}

/// The same as the file writes it: `"60"` is text, and `60` a number.
pub fn yaml_literal_top(src: &str, key: &str) -> Option<String> {
    src.lines()
        .filter_map(|line| yaml_key_value(line, key))
        .map(|v| strip_yaml_comment(v).to_string())
        .next_back()
        .filter(|v| !v.is_empty() && v != "null" && v != "~")
}

/// Replace (or append) `key: value` at the top level, in a file [`yaml_check`]
/// accepts. A comment on the replaced line described the old value and goes
/// with it; the file's line endings stay.
pub fn yaml_set_top(src: &str, key: &str, value: &str) -> String {
    let mut wanted = Some(format!("{key}: {value}"));
    let mut out: Vec<String> = Vec::new();
    for line in src.lines() {
        if yaml_key_value(line, key).is_some() {
            out.extend(wanted.take());
        } else {
            out.push(line.to_string());
        }
    }
    if wanted.is_some() {
        while out.last().is_some_and(|l| l.trim().is_empty()) {
            out.pop();
        }
        out.extend(wanted);
    }
    let newline = if src.contains("\r\n") { "\r\n" } else { "\n" };
    let mut text = out.join(newline);
    text.push_str(newline);
    text
}

/// `src` without the line of a top-level `key`, which [`yaml_check`] says is
/// all of it.
pub fn yaml_remove_top(src: &str, key: &str) -> String {
    src.split_inclusive('\n')
        .filter(|line| yaml_key_value(line, key).is_none())
        .collect()
}

/// An error when the file or `key` is written in a way that is not read or
/// changed safely here: anything but plain `name: value` lines at the top, or
/// the key more than once, over several lines or not a plain value.
pub fn yaml_check(src: &str, key: &str) -> Result<()> {
    let (mut started, mut values, mut ours) = (false, 0, false);
    for line in src.lines() {
        let content = line.trim();
        if content.is_empty() || content.starts_with('#') || (!started && content == "---") {
            continue;
        }
        let indented = line.starts_with([' ', '\t']);
        let in_list = content == "-" || content.starts_with("- ");
        if ours && (indented || in_list) {
            bail!("{key} is written over several lines");
        }
        let plain = if indented || in_list {
            started
        } else {
            plain_entry(content)
        };
        if !plain {
            bail!("the file is not a plain list of settings");
        }
        started = true;
        let value = yaml_key_value(line, key).map(strip_yaml_comment);
        ours = value.is_some();
        values += usize::from(ours);
        if value.is_some_and(|v| v.starts_with(['|', '>', '&', '*', '!', '{', '['])) {
            bail!("{key} is not a plain value");
        }
    }
    if values > 1 {
        bail!("{key} is set more than once");
    }
    Ok(())
}

/// Whether a line is `name: value`, its name written out: no marker, tag,
/// anchor, merge or escape, which could stand for another name.
fn plain_entry(line: &str) -> bool {
    let (quoted, name) = match line.strip_prefix(['"', '\'']) {
        Some(rest) => (true, rest),
        None => (false, line),
    };
    let end = name
        .find(|c: char| !(c.is_ascii_alphanumeric() || "_-./@".contains(c) || (quoted && c == ':')))
        .unwrap_or(name.len());
    let rest = &name[end..];
    let rest = if quoted {
        rest.strip_prefix(['"', '\'']).unwrap_or_default()
    } else {
        rest
    };
    let value = rest.trim_start().strip_prefix(':');
    end > 0
        && !line.starts_with("---")
        && value.is_some_and(|v| v.is_empty() || v.starts_with([' ', '\t']))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn line_endings_stay() {
        assert_eq!(
            yaml_set_top(
                "a: 1\r\n'enableScripts': true\r\n",
                "enableScripts",
                "false"
            ),
            "a: 1\r\nenableScripts: false\r\n"
        );
    }

    #[test]
    fn what_is_not_safe_to_change_is_refused() {
        for src in [
            "",
            "# mine\n---\na: 1\nb:\n  - c\nd: |\n  a: 2\n",
            "b:\n- c\na: \"1\" # one\n",
            "'@x/y': 1\n'@x:registry': z\n\"b\": 2\na: 1\n# end\n",
        ] {
            assert!(yaml_check(src, "a").is_ok(), "{src}");
        }
        for src in [
            "  a: 1\n  b: 2\n",
            "{a: 1, b: 2}\n",
            "a: 1\n  b: 2\n",
            "a:\n- 1\n",
            "a: 1\na: 2\n",
            "a: |\n  1\n",
            "a: &x 1\n",
            "b: 1\n---\na: 1\n",
            "b: 1\n... # end\n",
            "--- {a: 1}\n",
            "\"\\u0061\": 1\n",
            "!!str a: 1\n",
            "<<: *x\n",
            "? a\n: 1\n",
            "b: {\n}\n",
        ] {
            assert!(yaml_check(src, "a").is_err(), "{src}");
        }
    }

    #[test]
    fn yaml_top_level_scalars() {
        let src = "nodeLinker: node-modules\nnpmMinimalAgeGate: 1440 # one day\nplugins:\n  - a\n";
        assert_eq!(
            yaml_get_top(src, "npmMinimalAgeGate").as_deref(),
            Some("1440")
        );
        let out = yaml_set_top(src, "npmMinimalAgeGate", "10080");
        assert_eq!(
            out,
            "nodeLinker: node-modules\nnpmMinimalAgeGate: 10080\nplugins:\n  - a\n"
        );
        let appended = yaml_set_top("a: 1\n\n", "npmMinimalAgeGate", "10080");
        assert_eq!(appended, "a: 1\nnpmMinimalAgeGate: 10080\n");
        // An indented key belongs to another mapping and is not ours.
        assert_eq!(
            yaml_get_top("x:\n  npmMinimalAgeGate: 1\n", "npmMinimalAgeGate"),
            None
        );
        assert_eq!(
            yaml_get_top("minimumReleaseAge: \"7d\"\n", "minimumReleaseAge").as_deref(),
            Some("7d")
        );
    }

    /// Lines of a `.yarnrc.yml` or `pnpm-workspace.yaml`: settings, lists,
    /// nested maps, comments, blank lines, Windows line endings.
    fn yaml(key: &'static str) -> impl Strategy<Value = String> {
        let line = prop_oneof![
            "[a-zA-Z]{1,12}: [a-z0-9\"']{0,10}( # [a-z ]{0,10})?",
            "  - [a-z]{1,8}",
            "  [a-zA-Z]{1,8}: [0-9]{1,4}",
            "# [a-z ]{0,20}",
            Just(String::new()),
            "[0-9]{1,6}( # [a-z ]{0,10})?".prop_map(move |v| format!("{key}: {v}")),
            "[0-9]{1,6}".prop_map(move |v| format!("\"{key}\": {v}")),
            Just(format!("{key}:")),
            Just(format!("  {key}: 5")),
        ];
        (
            prop::collection::vec(line, 0..10),
            any::<bool>(),
            any::<bool>(),
        )
            .prop_map(|(lines, crlf, last)| {
                let newline = if crlf { "\r\n" } else { "\n" };
                let mut text = lines.join(newline);
                if last {
                    text.push_str(newline);
                }
                text
            })
    }

    proptest! {
        /// Setting a value twice is setting it once, and it reads back.
        #[test]
        fn yaml_set_is_idempotent_and_reads_back(src in yaml("npmMinimalAgeGate"), value in "[0-9]{1,7}") {
            let key = "npmMinimalAgeGate";
            let once = yaml_set_top(&src, key, &value);
            prop_assert_eq!(yaml_set_top(&once, key, &value), once.clone());
            prop_assert_eq!(yaml_get_top(&once, key), Some(value));
            // One top-level line holds it, and the line endings stay.
            prop_assert_eq!(once.lines().filter(|l| yaml_key_value(l, key).is_some()).count(), 1);
            prop_assert_eq!(once.contains("\r\n"), src.contains("\r\n"));
            // Every other top-level setting is kept.
            for line in src.lines() {
                if !line.starts_with([' ', '\t']) && yaml_key_value(line, key).is_none() && !line.trim().is_empty() {
                    prop_assert!(once.lines().any(|l| l == line), "lost {:?}", line);
                }
            }
        }
    }
}
