//! INI-style files (`.npmrc`, pnpm's `rc`, `pip.conf`): one value read, set or
//! removed, every other line kept.

use anyhow::{Result, bail};

use crate::duration::unquote;

/// A section's name, when the line is its heading; a comment may follow it.
fn heading(line: &str) -> Option<&str> {
    Some(line.trim().strip_prefix('[')?.rsplit_once(']')?.0)
}

/// The value a line gives `key`, without a comment after it. Keys in a section
/// are read as pip does: in any case, `_` for `-`, and the whole line the
/// value. Those outside one as npm does: exactly, up to a `;` or `#`.
fn assigned<'a>(line: &'a str, sectioned: bool, key: &str) -> Option<&'a str> {
    let line = line.trim();
    if line.starts_with([';', '#']) {
        return None;
    }
    if sectioned {
        let (name, value) = line.split_once(['=', ':'])?;
        let name = name.trim().to_ascii_lowercase().replace('_', "-");
        return (name == key).then(|| value.trim());
    }
    let (name, value) = line.split_once('=')?;
    (name.trim() == key).then(|| without_comment(value.trim()))
}

fn without_comment(value: &str) -> &str {
    if let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\''))
        && let Some(end) = value[1..].find(quote)
    {
        return &value[..end + 2];
    }
    value
        .split_once([';', '#'])
        .map_or(value, |(value, _)| value.trim_end())
}

/// Last value of `key` in `section` (`None` = keys outside any section).
pub fn ini_get(src: &str, section: Option<&str>, key: &str) -> Option<String> {
    ini_literal(src, section, key)
        .map(|v| unquote(&v).to_string())
        .filter(|v| !v.is_empty())
}

/// The same as the file writes it, quotes included, and empty when it is.
pub fn ini_literal(src: &str, section: Option<&str>, key: &str) -> Option<String> {
    let mut current = None;
    let mut found = None;
    for line in src.lines() {
        if let Some(name) = heading(line) {
            current = Some(name);
        } else if current == section
            && let Some(value) = assigned(line, section.is_some(), key)
        {
            found = Some(value.to_string());
        }
    }
    found
}

/// The line `section`'s heading is on.
pub fn ini_section_at(src: &str, section: &str) -> Option<usize> {
    src.lines().position(|line| heading(line) == Some(section))
}

/// An error when `key` is written in a way that is not read or changed safely
/// here: more than once, or over several lines.
pub fn ini_check(src: &str, section: Option<&str>, key: &str) -> Result<()> {
    let (mut headings, mut values) = (0, 0);
    let mut current = None;
    // Whether the last line was the section's heading or the key: what is
    // indented after either belongs to it, or would.
    let mut ours = false;
    for line in src.lines() {
        let content = line.trim();
        if content.is_empty() || content.starts_with([';', '#']) {
            continue;
        }
        let indented = section.is_some() && line.starts_with([' ', '\t']);
        if ours && indented {
            bail!("{key} or the line after it is indented");
        }
        ours = false;
        if indented && heading(line).is_some() {
            bail!("a section's heading is indented");
        }
        if section.is_none() && content.split([';', '#']).next().map(str::trim) == Some(key) {
            bail!("{key} has no value");
        }
        if let Some(name) = heading(line) {
            current = Some(name);
            ours = section.is_some() && current == section;
            headings += usize::from(ours);
        } else if current == section
            && let Some(value) = assigned(line, section.is_some(), key)
        {
            if indented || (section.is_some() && value.is_empty()) {
                bail!("{key} is written over several lines");
            }
            ours = true;
            values += 1;
        }
    }
    if headings > 1 || values > 1 {
        bail!("{key} is set more than once");
    }
    Ok(())
}

/// `src` with `key` set to `value` where it was, or without it; `section` is
/// added when missing and, with `drop_section`, goes once nothing is in it.
pub fn ini_put(
    src: &str,
    section: Option<&str>,
    key: &str,
    value: Option<&str>,
    drop_section: bool,
) -> String {
    let newline = if src.contains("\r\n") { "\r\n" } else { "\n" };
    let equals = if section.is_some() { " = " } else { "=" };
    let mut wanted = value.map(|v| format!("{key}{equals}{v}{newline}"));
    let mut lines: Vec<String> = Vec::new();
    let mut current = None;
    for line in src.split_inclusive('\n') {
        if let Some(name) = heading(line) {
            current = Some(name);
        } else if current == section && assigned(line, section.is_some(), key).is_some() {
            lines.extend(wanted.take());
            continue;
        }
        lines.push(line.to_string());
    }
    if let Some(wanted) = wanted {
        if let Some(last) = lines.last_mut().filter(|l| !l.ends_with('\n')) {
            last.push_str(newline);
        }
        let at = match section {
            // Before the first section: after one, it would be in it.
            None => lines
                .iter()
                .position(|l| heading(l).is_some())
                .unwrap_or(lines.len()),
            Some(name) => match lines.iter().position(|l| heading(l) == section) {
                Some(heading) => heading + 1,
                None => {
                    lines.push(format!("[{name}]{newline}"));
                    lines.len()
                }
            },
        };
        lines.insert(at, wanted);
    } else if drop_section
        && value.is_none()
        && let Some(start) =
            section.and_then(|name| lines.iter().position(|l| heading(l) == Some(name)))
    {
        let end = lines[start + 1..]
            .iter()
            .position(|l| !l.trim().is_empty())
            .map_or(lines.len(), |i| start + 1 + i);
        if lines.get(end).is_none_or(|l| heading(l).is_some()) {
            lines.drain(start..end);
        }
    }
    lines.concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn ini_sections() {
        let npmrc = "registry=https://x\nmin-release-age = 3\n";
        assert_eq!(
            ini_get(npmrc, None, "min-release-age").as_deref(),
            Some("3")
        );
        let pip = "[global]\ntimeout = 5\n[install]\nuploaded-prior-to = P2D\n";
        assert_eq!(
            ini_get(pip, Some("install"), "uploaded-prior-to").as_deref(),
            Some("P2D")
        );
        assert_eq!(ini_get(pip, Some("global"), "uploaded-prior-to"), None);
    }

    /// As npm and pip themselves read them.
    #[test]
    fn ini_values_are_read_as_their_tools_do() {
        let npm = |src| ini_literal(src, None, "min-release-age");
        assert_eq!(npm("min-release-age=2 ; note").as_deref(), Some("2"));
        assert_eq!(npm("min-release-age = 2 # note").as_deref(), Some("2"));
        assert_eq!(
            npm("min-release-age=\"2\" ; note").as_deref(),
            Some("\"2\"")
        );
        assert_eq!(npm("Min-Release-Age=2"), None);
        assert_eq!(npm("; min-release-age=2"), None);
        for src in [
            "[install]\nUploaded-Prior-To = P1D\n",
            "[install]\nuploaded_prior_to: P1D\n",
            "[install] # upgrade policy\nuploaded-prior-to = P1D\n",
        ] {
            let value = ini_literal(src, Some("install"), "uploaded-prior-to");
            assert_eq!(value.as_deref(), Some("P1D"), "{src}");
        }
    }

    #[test]
    fn what_is_not_safe_to_change_is_refused() {
        let pip = |src| ini_check(src, Some("install"), "a").is_ok();
        for src in [
            "",
            "[install]\na = 1\n",
            "[install]\n; note\na = 1\n\n[list]\n",
            // A list of another key's, as pip.conf often has.
            "[install]\nb =\n    x\n    y\n[global]\nc =\n  z\n",
            "[Install]\na = 1\n[install]\na = 1\n",
        ] {
            assert!(pip(src), "{src}");
        }
        for src in [
            "[install]\na =\n    1\n",
            "[install]\na = 1\n    2\n",
            "[install]\n  b = 1\n",
            "[install]\nb =\n  a = 1\n",
            "[install]\na = 1\n[install]\nb = 1\n",
            "[install]\na = 1\nA = 2\n",
            "[global]\nb = 1\n  [install]\na = 1\n",
        ] {
            assert!(!pip(src), "{src}");
        }
        assert!(ini_check("  a=1\nb=2\n", None, "a").is_ok());
        assert!(ini_check("a=1\na=2\n", None, "a").is_err());
        // To npm, on.
        assert!(ini_check("a ; on\n", None, "a").is_err());
    }

    #[test]
    fn a_key_stays_in_its_section() {
        let set = |src, value| ini_put(src, None, "a", value, false);
        assert_eq!(set("[x]\na=1\n", Some("2")), "a=2\n[x]\na=1\n");
        assert_eq!(set("b=1", Some("2")), "b=1\na=2\n");
        assert_eq!(set("a=1\r\nb=1\r\n", Some("2")), "a=2\r\nb=1\r\n");
        // pip leaves a blank line after each section.
        let pip = "[install]\na = 1\n\n[list]\nb = 1\n\n";
        assert_eq!(
            ini_put(pip, Some("install"), "a", None, true),
            "[list]\nb = 1\n\n"
        );
        assert_eq!(ini_put(pip, Some("list"), "a", None, true), pip);
    }

    proptest! {
        /// The last assignment of a key wins, in its own section only.
        #[test]
        fn ini_reads_the_last_value_in_its_section(
            values in prop::collection::vec(("[a-z]{1,3}", "[A-Za-z0-9]{1,8}", any::<bool>()), 1..12),
        ) {
            let mut src = String::new();
            let mut want: std::collections::BTreeMap<(bool, String), String> = Default::default();
            let mut in_install = false;
            for (key, value, install) in &values {
                if *install != in_install {
                    src.push_str(if *install { "[install]\n" } else { "[other]\n" });
                    in_install = *install;
                }
                src.push_str(&format!("{key} = {value}\n"));
                want.insert((*install, key.clone()), value.clone());
            }
            for ((install, key), value) in &want {
                if *install {
                    prop_assert_eq!(ini_get(&src, Some("install"), key), Some(value.clone()));
                }
            }
            // Keys before any section are top-level; here there are none
            // unless the first value came first.
            let top: Vec<&(String, String, bool)> = values.iter().take_while(|(_, _, i)| !*i).collect();
            for (key, ..) in &values {
                let last_top = top.iter().rev().find(|(k, ..)| k == key).map(|(_, v, _)| v.clone());
                prop_assert_eq!(ini_get(&src, None, key), last_top);
            }
        }
    }
}
