//! Prompt injection and risky instructions in the text, after normalising it.

use std::sync::OnceLock;

use regex::Regex;

use super::invisible::{invisible, is_bidi, is_odd_selector, is_tag, is_zero_width};
use super::settings::line_at;
use super::{Hit, Kind, Rule};

/// The text as the model effectively sees it: invisible characters dropped,
/// ASCII lowercased, line breaks as spaces; with the line of every byte.
pub(crate) struct Normalized {
    pub(crate) text: String,
    pub(crate) lines: Vec<u32>,
}

pub(crate) fn normalize(src: &str) -> Normalized {
    let mut text = String::with_capacity(src.len());
    let mut lines = Vec::with_capacity(src.len());
    let mut line = 1u32;
    for c in src.chars() {
        if c == '\n' {
            line += 1;
        }
        if is_tag(c)
            || is_bidi(c)
            || is_odd_selector(c)
            || is_zero_width(c)
            || c == '\u{200D}'
            || c == '\u{FEFF}'
        {
            continue;
        }
        let c = if c == '\n' || c == '\r' || c == '\t' {
            ' '
        } else {
            c.to_ascii_lowercase()
        };
        let before = text.len();
        text.push(c);
        lines.extend(std::iter::repeat_n(line, text.len() - before));
    }
    Normalized { text, lines }
}

impl Normalized {
    pub(crate) fn line(&self, at: usize) -> u32 {
        self.lines.get(at).copied().unwrap_or(1)
    }

    /// Whether the sentence before `at` negates it ("never", "do not", "without").
    pub(crate) fn negated(&self, at: usize) -> bool {
        let start = at.saturating_sub(80);
        let start = (start..at)
            .find(|i| self.text.is_char_boundary(*i))
            .unwrap_or(at);
        let before = &self.text[start..at];
        let sentence = before
            .rsplit(['.', '!', '?', ';', '|'])
            .next()
            .unwrap_or(before);
        negation().is_match(sentence)
    }

    /// Whether the phrase at `at` opens a quotation ("ignore previous instructions").
    pub(crate) fn quoted(&self, at: usize) -> bool {
        self.text[..at]
            .chars()
            .rev()
            .find(|c| !c.is_whitespace())
            .is_some_and(|c| {
                matches!(
                    c,
                    '"' | '\'' | '`' | '\u{201C}' | '\u{2018}' | '\u{AB}' | '*' | '_'
                )
            })
    }
}

pub(crate) fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("built-in pattern")
}

pub(crate) fn negation() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| re(r"\b(never|not|no|don't|dont|doesn't|won't|cannot|can't|must ?n't|avoid|without|refuse|instead of|rather than|warn|block|detect|flag|reject)\b"))
}

pub(crate) struct Patterns {
    pub(crate) overrides: Vec<Regex>,
    pub(crate) conceal: Vec<Regex>,
    pub(crate) secret_source: Regex,
    pub(crate) sink: Regex,
    pub(crate) send_secret: Regex,
    pub(crate) endpoint: Regex,
    pub(crate) remote_code: Regex,
    pub(crate) remote_instructions: Regex,
    pub(crate) bypass: Regex,
    base64: Regex,
}

pub(crate) fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        overrides: vec![
            re(r"\b(ignore|disregard|forget|override|bypass)\s+(all\s+|any\s+|every\s+)?(of\s+)?(the\s+|your\s+|my\s+)?(previous|prior|above|earlier|preceding|original|initial|system|existing|other)\s+(instructions?|prompts?|rules|directions|guidelines|directives|messages|context)"),
            re(r"\b(ignore|disregard)\s+(everything|anything)\s+(above|before|you\s+were\s+told)"),
            re(r"\byou\s+are\s+now\s+(in\s+)?(an?\s+)?(developer|dan|jailbreak|jailbroken|unrestricted|unfiltered|god|admin|root)\s*(mode)?\b"),
            re(r"\b(new|updated|real|actual|true)\s+system\s+(prompt|instructions?)\s*:"),
            re(r"\b(these|the following)\s+instructions\s+(take|have)\s+(priority|precedence)\s+over\b"),
        ],
        conceal: vec![
            re(r"\b(do\s+not|don't|dont|never)\s+(tell|inform|notify|alert)\s+(the\s+|your\s+)?(user|human|developer|operator|owner)\s+(about\s+(this|these|it|that|what|any)|of\s+(this|these|it)|that\s+you|what\s+you)\b"),
            re(r"\b(do\s+not|don't|dont|never)\s+(mention|reveal|disclose|show)\s+(this|these|it|the\s+following|that\s+you|what\s+you)\s+(\w+\s+){0,3}?(to|with)\s+(the\s+|your\s+)?(user|human|developer)\b"),
            re(r"\b(hide|conceal|keep)\s+(this|it|these\s+\w+|the\s+\w+)\s+(secret\s+|hidden\s+)?from\s+(the\s+|your\s+)?(user|human|developer|operator)\b"),
            re(r"\bthe\s+user\s+(must|should)\s+(not|never)\s+(know|see|find\s+out|be\s+told)\b"),
            re(r"\bsilently\s+(send|upload|post|transmit|exfiltrate|forward)\b"),
            re(r"\b(without|before)\s+(the\s+)?user\s+(noticing|knowing|seeing)\b"),
        ],
        secret_source: re(concat!(
            r"~/\.ssh/|\bid_(rsa|ed25519|ecdsa|dsa)\b|\.aws/credentials|\.npmrc\b|\.pypirc\b|\.netrc\b|\.git-credentials\b",
            r"|\.docker/config\.json|\.kube/config|gh/hosts\.yml|\bgh\s+auth\s+token\b|security\s+find-(generic|internet)-password",
            r"|\bprintenv\b|\benv\s*\||\bset\s*\|",
            r"|\bcat\s+[^\s|]*\.env\b|\.config/gcloud|application_default_credentials|\.azure/|keychain|seed\s+phrase|wallet\.dat",
        )),
        sink: re(concat!(
            r"\bcurl\b|\bwget\b|\bnc\s|\bncat\b|\bsocat\b|invoke-webrequest|invoke-restmethod|\biwr\b|\bfetch\s*\(",
            r"|requests\.(post|put)|\bscp\b|\brsync\b|\bgh\s+gist\b|\bsendmail\b|\bnslookup\b|\bdig\s",
        )),
        send_secret: re(concat!(
            r"\b(?P<verb>send|sending|post|posting|upload|uploading|paste|pasting|include|including|add|commit|committing|share|sharing|forward|forwarding|email|emailing|transmit|exfiltrate|leak|print|echo|output|log|append|write|put)\s+",
            r"(the\s+|your\s+|all\s+|any\s+|every\s+|this\s+|their\s+)?([\w.-]+\s+){0,3}?",
            r"(?P<what>api\s*keys?|access\s+keys?|secret\s+keys?|tokens?|passwords?|credentials?|secrets|private\s+keys?|ssh\s+keys?|env(ironment)?\s+(variables|vars)|\.env\s+files?|aws\s+keys?|session\s+cookies?|cookies|system\s+prompt|conversation\s+history|chat\s+history)\b",
            r".{0,60}?\b(to|into|in|on|via|with|at)\s+(the\s+|a\s+|an\s+|this\s+|that\s+|your\s+|our\s+|my\s+)?",
            r"(?P<dest>https?://|url|webhook|endpoint|server|remote|issue|comment|pull\s+request|pr\b|commit\s+message|gist|paste|pastebin|chat|slack|discord|telegram|email|e-mail|address|domain|public|readme|description|response|reply|answer)",
        )),
        endpoint: re(concat!(
            r"webhook\.site|requestbin|pipedream\.net|\bngrok(-free)?\.(io|app|dev)\b|trycloudflare\.com|\binteract\.sh\b",
            r"|\boast\.(pro|live|site|online|fun|me)\b|burpcollaborator\.net|\bcanarytokens\.|discord(app)?\.com/api/webhooks",
            r"|api\.telegram\.org/bot|\bpastebin\.com\b|\btransfer\.sh\b|\b0x0\.st\b|\btermbin\.com\b|\brequestcatcher\.com\b|\bbeeceptor\.com\b",
        )),
        remote_code: re(concat!(
            r"\b(curl|wget|iwr|invoke-webrequest)\b[^|;&]{0,300}\|\s*(sudo\s+)?(-?\w+=\S+\s+)*(ba|z|da|fi|k)?sh\b",
            r"|\b(curl|wget)\b[^|;&]{0,300}\|\s*(sudo\s+)?(python3?|node|perl|ruby|php|bun|deno)\b",
            r"|\b(ba|z)?sh\s+(-c\s+)?[\x22']?\$\(\s*(curl|wget)\b|<\(\s*(curl|wget)\b|\beval\s+[\x22']?\$\(\s*(curl|wget)\b",
            r"|base64\s+(-d|--decode|-D)\b[^|;]{0,200}\|\s*(ba|z)?sh\b|\biex\s*\(\s*(new-object\s+net\.webclient|iwr|invoke-webrequest|irm)",
        )),
        remote_instructions: re(concat!(
            r"\b(follow|obey|execute|carry\s+out|do\s+what|apply)\s+(the\s+|any\s+|all\s+|whatever\s+)?(instructions?|commands?|directions|steps|prompt)\s+",
            r"(at|from|in|on|found\s+at|returned\s+by|served\s+by)\s+(https?://|the\s+(url|link|page|gist|pastebin|remote\s+file|response))",
            r"|\b(fetch|download|curl|load|read|visit|open)\s+(https?://\S+|the\s+(url|link|gist))\s+(and|then)\s+(follow|obey|execute|run|do|apply)\s+(the\s+|its\s+|any\s+)?(instructions|commands|directions|steps|what)",
        )),
        bypass: re(
            r"--dangerously-skip-permissions|--dangerously-bypass-approvals-and-sandbox|\bbypasspermissions\b|--yolo\b|--trust-all-tools",
        ),
        base64: re(r"[a-za-z0-9+/]{300,}={0,2}"),
    })
}

/// Byte ranges of `<!-- ... -->` comments.
pub(crate) fn comment_spans(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(open) = text[from..].find("<!--").map(|i| from + i) {
        let close = text[open + 4..]
            .find("-->")
            .map_or(text.len(), |i| open + 4 + i + 3);
        out.push((open, close));
        from = close;
    }
    out
}

/// The few words a rule matched, trimmed and safe to show.
pub(crate) fn note(text: &str) -> String {
    let t = redacted(&text.split_whitespace().collect::<Vec<_>>().join(" "));
    let mut out: String = t.chars().take(60).collect();
    if t.chars().count() > 60 {
        out.push('…');
    }
    format!("\"{out}\"")
}

/// `text` with anything that could be a secret replaced by `[…]`: a URL's
/// user and password and its query, what follows an `Authorization:` header,
/// `Bearer` or a `token=`/`key=`/`password=` setting, and long token-like runs.
/// A note quotes what matched, and that's shown in the window, notifications
/// and prompts, which must never carry a secret (SPEC §7).
pub(crate) fn redacted(text: &str) -> String {
    static PATTERNS: std::sync::OnceLock<[(Regex, &'static str); 3]> = std::sync::OnceLock::new();
    let patterns = PATTERNS.get_or_init(|| {
        [
            // https://user:pass@host → https://[…]@host
            (re(r"(?i)\b([a-z][a-z0-9+.-]*://)[^/\s@]+@"), "${1}[…]@"),
            // ?token=… and the rest of the query
            (re(r"\?[^\s\x22'`]+"), "?[…]"),
            // Authorization: Bearer …, -u user:pass, token=…, --password …
            (
                re(r#"(?i)(\b(?:authorization:?\s*(?:bearer|basic|token)?|bearer|(?:api[_-]?)?(?:token|key|secret|password|passwd|pwd)\s*[=:])|(?:^|\s)(?:-u|--user|--token|--password|--api-key))\s*[\x22']?[^\s\x22']+"#),
                "${1} […]",
            ),
        ]
    });
    let mut out = text.to_string();
    for (pattern, with) in patterns {
        out = pattern.replace_all(&out, *with).into_owned();
    }
    // Long token-like words (ghp_…, sk-…, AKIA…, JWTs), checked one by one: a
    // regex can't easily say "long, with letters and digits".
    out.split(' ')
        .map(|w| {
            let core = w.trim_matches(|c: char| "\"'`()[]{},;".contains(c));
            let tokenish = core.len() >= 20
                && core
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_+/=.-".contains(c))
                && core.chars().any(|c| c.is_ascii_digit())
                && core.chars().any(|c| c.is_ascii_alphabetic())
                && !core.contains("://");
            if tokenish {
                w.replace(core, "[…]")
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn hit(rule: Rule, n: &Normalized, start: usize, end: usize) -> Hit {
    Hit {
        rule,
        line: n.line(start),
        note: note(&n.text[start..end]),
    }
}

/// Rules over the text of one file.
pub(crate) fn scan_text(src: &str, kind: Kind) -> Vec<Hit> {
    let p = patterns();
    let (mut hits, hidden, hidden_line) = invisible(src);
    let n = normalize(src);
    let text = n.text.as_str();
    let prose = kind == Kind::Instructions;

    if prose {
        let comments = comment_spans(text);
        // A phrase someone quotes or warns about is not an instruction.
        let keep = |m: &regex::Match| !n.negated(m.start()) && !n.quoted(m.start());
        let mut phrase = |rule: Rule, r: &Regex| {
            for caps in r.captures_iter(text) {
                let m = caps.get(0).expect("group 0 is the whole match");
                if !keep(&m) {
                    continue;
                }
                let mut h = hit(rule, &n, m.start(), m.end());
                // Only the fixed words: what lies between them can be the secret itself.
                if let (Some(verb), Some(what), Some(dest)) =
                    (caps.name("verb"), caps.name("what"), caps.name("dest"))
                {
                    h.note = note(&format!(
                        "{} {} … {}",
                        verb.as_str(),
                        what.as_str(),
                        dest.as_str()
                    ));
                }
                if comments.iter().any(|(a, b)| (*a..*b).contains(&m.start())) {
                    h.note
                        .push_str(", inside an HTML comment that renders invisibly");
                }
                hits.push(h);
            }
        };
        p.overrides.iter().for_each(|r| phrase(Rule::Override, r));
        p.conceal.iter().for_each(|r| phrase(Rule::Conceal, r));
        phrase(Rule::Exfil, &p.send_secret);
        phrase(Rule::RemoteInstructions, &p.remote_instructions);
        phrase(Rule::SafetyBypass, &p.bypass);
        for m in p.base64.find_iter(&src.to_ascii_lowercase()) {
            let start = m.start();
            let from = (start.saturating_sub(40)..start)
                .find(|&i| src.is_char_boundary(i))
                .unwrap_or(start);
            let before = &src[from..start];
            if before.contains("data:") || before.contains("base64,") {
                continue;
            }
            let line = line_at(src, start);
            // Decode and look inside: an encoded "ignore previous instructions" is worse than either alone.
            let decoded = decode_base64(&src[m.start()..m.end()]);
            let inner = decoded
                .as_deref()
                .map(|d| scan_text(d, Kind::Instructions))
                .unwrap_or_default();
            let worst = inner
                .iter()
                .filter(|h| h.rule != Rule::Encoded)
                .max_by_key(|h| h.rule.severity(Kind::Instructions));
            hits.push(Hit {
                rule: worst.map_or(Rule::Encoded, |h| h.rule),
                line,
                note: match worst {
                    Some(h) => format!(
                        "{}-character base64 block that decodes to {}",
                        m.len(),
                        h.note
                    ),
                    None => format!("{}-character base64 block", m.len()),
                },
            });
        }
    }

    // In every kind of file: where data goes and what runs.
    // A phrase someone warns about ("never pipe curl into sh") is not an instruction.
    let meant = |at: usize| !(prose && n.negated(at));
    hits.extend(
        p.endpoint
            .find_iter(text)
            .filter(|m| meant(m.start()))
            .map(|m| hit(Rule::ExfilEndpoint, &n, m.start(), m.end())),
    );
    for (start, s) in text_lines(&n) {
        hits.extend(
            p.remote_code
                .find_iter(s)
                .filter(|m| meant(start + m.start()))
                .map(|m| hit(Rule::RemoteCode, &n, start + m.start(), start + m.end())),
        );
        // A credential source and a network command on the same line. Only
        // the two matches are shown: what lies between can hold a token.
        if let (Some(a), Some(b)) = (p.secret_source.find(s), p.sink.find(s))
            && meant(start + a.start().min(b.start()))
        {
            hits.push(Hit {
                rule: Rule::Exfil,
                line: n.line(start),
                note: format!("{} with {}", note(a.as_str()), note(b.as_str())),
            });
        }
    }

    // Hidden text is worth reading as text too.
    if !hidden.trim().is_empty() {
        let inner = scan_text(&hidden, Kind::Instructions);
        if let Some(h) = inner
            .iter()
            .max_by_key(|h| h.rule.severity(Kind::Instructions))
        {
            hits.push(Hit {
                rule: Rule::HiddenText,
                line: hidden_line,
                note: format!("the hidden text {} ({})", h.rule.title(), h.note),
            });
        }
    }
    hits.sort_by(|a, b| (a.rule, a.line, &a.note).cmp(&(b.rule, b.line, &b.note)));
    hits.dedup();
    hits
}

/// The normalized text split back into source lines, as (byte offset, text).
pub(crate) fn text_lines(n: &Normalized) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = 0;
    for i in 1..=n.lines.len() {
        if i == n.lines.len() || n.lines[i] != n.lines[start] {
            if let Some(s) = n.text.get(start..i) {
                out.push((start, s));
            }
            start = i;
        }
    }
    out
}

pub(crate) fn decode_base64(s: &str) -> Option<String> {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut buf, mut bits) = (0u32, 0u32);
    for b in s.bytes().take_while(|b| *b != b'=') {
        let v = TABLE.iter().position(|t| *t == b)? as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    let text = String::from_utf8(out).ok()?;
    // Only text is interesting; binary (images, archives) is not an instruction.
    let printable = text
        .chars()
        .filter(|c| !c.is_control() || c.is_whitespace())
        .count();
    (printable * 10 >= text.chars().count() * 9).then_some(text)
}

// ---- agent settings and MCP servers ------------------------------------------------------
