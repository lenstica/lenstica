//! INI-style files Lenstica only reads (`.npmrc`, `pip.conf`).

use crate::duration::unquote;

/// Last value of `key` in `section` (`None` = keys outside any section).
pub fn ini_get(src: &str, section: Option<&str>, key: &str) -> Option<String> {
    let mut current: Option<String> = None;
    let mut found = None;
    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = Some(name.trim().to_ascii_lowercase());
            continue;
        }
        if current.as_deref() != section {
            continue;
        }
        let Some((k, v)) = line.split_once(['=', ':']) else {
            continue;
        };
        if k.trim() == key {
            found = Some(unquote(v).to_string());
        }
    }
    found.filter(|v| !v.is_empty())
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
