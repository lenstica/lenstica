//! Hidden text: tag characters, bidirectional controls, zero-width and variation characters.

use std::collections::BTreeMap;

use super::{Hit, Rule};

pub(crate) fn is_tag(c: char) -> bool {
    ('\u{E0000}'..='\u{E007F}').contains(&c)
}

pub(crate) fn is_bidi(c: char) -> bool {
    ('\u{202A}'..='\u{202E}').contains(&c) || ('\u{2066}'..='\u{2069}').contains(&c)
}

/// Variation selectors other than the two emoji use (U+FE0E, U+FE0F).
pub(crate) fn is_odd_selector(c: char) -> bool {
    ('\u{FE00}'..='\u{FE0D}').contains(&c) || ('\u{E0100}'..='\u{E01EF}').contains(&c)
}

pub(crate) fn is_zero_width(c: char) -> bool {
    matches!(
        c,
        '\u{200B}'
            | '\u{200C}'
            | '\u{2060}'
            | '\u{2061}'
            | '\u{2062}'
            | '\u{2063}'
            | '\u{2064}'
            | '\u{180E}'
    )
}

/// ZWJ joins emoji (👩‍💻) and Indic letters; between two ASCII characters it only hides something.
pub(crate) fn suspicious_zwj(prev: Option<char>, next: Option<char>) -> bool {
    prev.is_some_and(|c| c.is_ascii()) && next.is_some_and(|c| c.is_ascii())
}

/// The rule the character at `i` breaks by being invisible. Odd variation
/// selectors are left to the caller: only runs of them hide text.
pub(crate) fn invisible_rule(chars: &[char], i: usize) -> Option<Rule> {
    let c = chars[i];
    if is_tag(c) {
        Some(Rule::HiddenText)
    } else if is_bidi(c) {
        Some(Rule::Bidi)
    } else if is_zero_width(c)
        || (c == '\u{FEFF}' && i > 0)
        || (c == '\u{200D}'
            && suspicious_zwj(
                i.checked_sub(1).map(|j| chars[j]),
                chars.get(i + 1).copied(),
            ))
    {
        Some(Rule::ZeroWidth)
    } else {
        None
    }
}

/// Characters that are never shown, as (line, kind) counts, plus tag-character text decoded.
pub(crate) fn invisible(src: &str) -> (Vec<Hit>, String, u32) {
    let mut hits = Vec::new();
    let mut hidden = String::new();
    let chars: Vec<char> = src.chars().collect();
    let mut line = 1u32;
    let mut counts: BTreeMap<(u32, Rule), usize> = BTreeMap::new();
    let mut selector_run = 0usize;
    let mut hidden_line = 0u32;
    for (i, &c) in chars.iter().enumerate() {
        if c == '\n' {
            line += 1;
        }
        if is_odd_selector(c) {
            selector_run += 1;
            if selector_run == 4 {
                *counts.entry((line, Rule::HiddenText)).or_default() += 4;
            } else if selector_run > 4 {
                *counts.entry((line, Rule::HiddenText)).or_default() += 1;
            }
            continue;
        }
        selector_run = 0;
        let Some(rule) = invisible_rule(&chars, i) else {
            continue;
        };
        if is_tag(c)
            && let Some(ascii) =
                char::from_u32(c as u32 - 0xE0000).filter(|a| a.is_ascii_graphic() || *a == ' ')
        {
            hidden.push(ascii);
            if hidden_line == 0 {
                hidden_line = line;
            }
        }
        *counts.entry((line, rule)).or_default() += 1;
    }
    for ((line, rule), n) in counts {
        let what = match rule {
            Rule::HiddenText => "invisible tag or selector characters",
            Rule::Bidi => "bidirectional controls",
            _ => "zero-width characters",
        };
        hits.push(Hit {
            rule,
            line,
            note: format!("{n} {what}"),
        });
    }
    (hits, hidden, hidden_line.max(1))
}

pub(crate) fn strip_invisible(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    chars
        .iter()
        .enumerate()
        .filter(|&(i, &c)| !(is_odd_selector(c) || invisible_rule(&chars, i).is_some()))
        .map(|(_, c)| *c)
        .collect()
}

// ---- phrasing ----------------------------------------------------------------------------
