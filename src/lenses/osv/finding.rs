//! The finding for one package: what its advisories say together.

use lenstica_lens::{Category, Finding, Package, Severity, Source, topic};

use super::advisory::Advisory;
use crate::lenses::shared::MALWARE_REMEDY;

/// An advisory's summary without the package's name in front, which the
/// finding already gives: "Next.js: Server-Side Request Forgery…" and
/// "Next.js has a Middleware bypass…" become "Server-Side Request Forgery…"
/// and "Middleware bypass…".
pub(super) fn about(package: &str, summary: &str) -> String {
    let plain = |s: &str| -> String {
        s.to_lowercase()
            .trim_end_matches(".js")
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect()
    };
    let name = plain(package.rsplit('/').next().unwrap_or(package));
    let Some((first, rest)) = summary.split_once(' ') else {
        return summary.to_string();
    };
    let named = first.trim_end_matches(':');
    if name.is_empty() || plain(named) != name {
        return summary.to_string();
    }
    let mut rest = rest.trim_start();
    if !first.ends_with(':') {
        for lead in [
            "has a ",
            "has an ",
            "has ",
            "is ",
            "vulnerable to ",
            "allows ",
            "contains ",
        ] {
            if let Some(r) = rest.strip_prefix(lead) {
                // "has a  bypass": the summary starts at the word, not the space.
                rest = r.trim_start();
                break;
            }
        }
    }
    let mut chars = rest.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => summary.to_string(),
    }
}

pub(super) fn finding(
    pkg: &Package,
    advisories: &[&Advisory],
    sources: &[&Source],
    (fix, unfixed): (Option<String>, usize),
) -> Finding {
    let worst = advisories
        .iter()
        .map(|a| a.severity)
        .max()
        .unwrap_or(Severity::Medium);
    let malicious = advisories.iter().any(|a| a.malicious);
    let ids: Vec<&str> = advisories.iter().map(|a| a.id.as_str()).collect();
    let mut f = if malicious {
        Finding::new(
            format!(
                "malware|{}|{}|{}",
                pkg.ecosystem.label(),
                pkg.name,
                pkg.version
            ),
            Severity::Critical,
            Category::Malware,
            format!(
                "Malicious package: {} {} ({})",
                pkg.name,
                pkg.version,
                pkg.ecosystem.label()
            ),
        )
        .listed(format!("{} {}", pkg.name, pkg.version), "malicious")
        .remedy(MALWARE_REMEDY)
    } else {
        let remedy = match (&fix, unfixed) {
            (Some(v), 0) => format!("Upgrade {} to {v} or later.", pkg.name),
            (Some(v), n) => format!(
                "Upgrade {} to {v} or later. {n} of the advisories list no fixed version yet: check whether \
                 their code path is used.",
                pkg.name
            ),
            (None, _) => "No fixed version is listed. Check whether the vulnerable code path is used, or replace the package.".to_string(),
        };
        Finding::new(
            format!(
                "vuln|{}|{}|{}|{}",
                pkg.ecosystem.label(),
                pkg.name,
                pkg.version,
                ids.join(",")
            ),
            worst,
            Category::Packages,
            format!(
                "{} {}: {} known {} ({} worst)",
                pkg.name,
                pkg.version,
                advisories.len(),
                if advisories.len() == 1 {
                    "vulnerability"
                } else {
                    "vulnerabilities"
                },
                worst.label()
            ),
        )
        .topic(topic::VULNERABILITIES)
        .listed(
            format!("{} {}", pkg.name, pkg.version),
            if advisories.len() == 1 {
                "1 vulnerability".to_string()
            } else {
                format!("{} vulnerabilities", advisories.len())
            },
        )
        .remedy(remedy)
    };
    // Most severe first; each with its CVE ids, which the references use.
    let mut sorted = advisories.to_vec();
    sorted.sort_by(|a, b| b.severity.cmp(&a.severity).then_with(|| a.id.cmp(&b.id)));
    f.detail = sorted
        .iter()
        .map(|a| {
            let cves: Vec<&str> = a
                .aliases
                .iter()
                .map(String::as_str)
                .filter(|x| x.starts_with("CVE-"))
                .collect();
            match cves.as_slice() {
                [] => format!(
                    "{} ({}): {}",
                    a.id,
                    a.severity.label(),
                    about(&pkg.name, &a.summary)
                ),
                c => format!(
                    "{} ({}, {}): {}",
                    a.id,
                    a.severity.label(),
                    c.join(", "),
                    about(&pkg.name, &a.summary)
                ),
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    for a in sorted.iter().take(5) {
        f = f.link(a.url.clone());
    }
    for s in sources {
        f = f.at(s.location());
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advisory_summaries_drop_the_package_name() {
        assert_eq!(
            about(
                "next",
                "Next.js: Server-Side Request Forgery in Server Actions"
            ),
            "Server-Side Request Forgery in Server Actions"
        );
        assert_eq!(
            about("next", "Next.js has a Middleware / Proxy bypass"),
            "Middleware / Proxy bypass"
        );
        assert_eq!(
            about(
                "@babel/traverse",
                "Babel vulnerable to arbitrary code execution"
            ),
            "Babel vulnerable to arbitrary code execution"
        );
        assert_eq!(
            about("handlebars", "Handlebars.js has JavaScript Injection"),
            "JavaScript Injection"
        );
        assert_eq!(
            about("next", "Next.js vulnerable to server-side request forgery"),
            "Server-side request forgery"
        );
        assert_eq!(
            about("pillow", "Arbitrary code execution in Pillow"),
            "Arbitrary code execution in Pillow"
        );
        // Found by `about_properties`: a doubled space after the verb.
        assert_eq!(
            about("next", "Next.js has a  Middleware bypass"),
            "Middleware bypass"
        );
        assert_eq!(about("next", "Next.js is  "), "Next.js is  ");
    }

    mod about_properties {
        use super::super::about;
        use proptest::prelude::*;

        /// npm, PyPI and crates.io names, sometimes scoped.
        fn package() -> impl Strategy<Value = String> {
            ("(@[a-z]{1,6}/)?", "[a-z][a-z0-9]{0,8}(-[a-z0-9]{1,5})?")
                .prop_map(|(scope, name)| format!("{scope}{name}"))
        }

        /// How advisories write the name: as is, capitalised, with `.js`,
        /// followed by a colon or not.
        fn named(package: &str) -> impl Strategy<Value = String> + use<> {
            let base = package.rsplit('/').next().unwrap_or(package).to_string();
            (prop::bool::ANY, prop::bool::ANY, prop::bool::ANY).prop_map(move |(cap, js, colon)| {
                let mut word = base.clone();
                if cap {
                    word[..1].make_ascii_uppercase();
                }
                if js {
                    word.push_str(".js");
                }
                if colon {
                    word.push(':');
                }
                word
            })
        }

        /// What follows the name: one of the leads `about` strips, or none.
        fn lead() -> impl Strategy<Value = &'static str> {
            prop::sample::select(vec![
                "",
                "has a ",
                "has an ",
                "has ",
                "is ",
                "vulnerable to ",
                "allows ",
                "contains ",
            ])
        }

        /// A few lowercase words, not starting with a space.
        fn words() -> impl Strategy<Value = String> {
            "[a-z][a-z-]{0,9}( [A-Za-z/][a-z-]{0,9}){0,5}"
        }

        proptest! {
            #[test]
            fn never_panics_and_never_blanks_a_summary(package in any::<String>(), summary in any::<String>()) {
                let out = about(&package, &summary);
                prop_assert_eq!(out.is_empty(), summary.is_empty());
                prop_assert_eq!(out.trim().is_empty(), summary.trim().is_empty());
            }

            /// A summary that does not start with the package's name is kept as it is.
            #[test]
            fn other_summaries_are_untouched(package in package(), first in "[A-Z][a-z]{2,9}", rest in words()) {
                let name = package.rsplit('/').next().unwrap().replace('-', "");
                prop_assume!(first.to_lowercase() != name);
                let summary = format!("{first} {rest}");
                prop_assert_eq!(about(&package, &summary), summary);
            }

            /// With the name and its verb dropped, what is left is the rest
            /// of the summary as written, starting with a capital letter.
            #[test]
            fn the_name_and_lead_are_dropped(
                (package, named) in package().prop_flat_map(|p| (Just(p.clone()), named(&p))),
                lead in lead(),
                spaces in " {1,3}",
                gap in " {0,2}",
                rest in words(),
            ) {
                const LEADS: [&str; 7] =
                    ["has a ", "has an ", "has ", "is ", "vulnerable to ", "allows ", "contains "];
                let colon = named.ends_with(':');
                // The lead that `about` meets first is the one written here
                // ("has " + "a fix" reads as "has a " + "fix").
                let after_name = format!("{lead}{gap}{rest}");
                let first_lead = LEADS.iter().find(|l| after_name.trim_start().starts_with(*l)).copied();
                prop_assume!(colon || first_lead.unwrap_or("") == lead);
                let summary = format!("{named}{spaces}{lead}{gap}{rest}");
                let out = about(&package, &summary);
                // After `Name:` the rest is kept whole; otherwise the lead goes,
                // and so does any space around it.
                let kept = if colon {
                    format!("{lead}{gap}{rest}").trim_start().to_string()
                } else {
                    rest.clone()
                };
                let mut want = kept.clone();
                want[..1].make_ascii_uppercase();
                prop_assert_eq!(&out, &want, "{:?}", summary);
                prop_assert!(!out.starts_with(' '));
                // Dropping it again changes nothing when the rest does not
                // itself start with the name.
                let next_word = rest.split(' ').next().unwrap().replace('-', "");
                let name = package.rsplit('/').next().unwrap().replace('-', "");
                if next_word != name && next_word.trim_end_matches(".js") != name {
                    prop_assert_eq!(about(&package, &out), out.clone());
                }
            }
        }
    }
}
