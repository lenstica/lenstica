//! JSON with comments and trailing commas, read as plain JSON.

/// JSON with comments and trailing commas (`bun.lock`, VS Code and opencode
/// settings) as plain JSON.
pub fn jsonc_to_json(src: &str) -> String {
    strip_trailing_commas(&strip_json_comments(src))
}

fn strip_json_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let (mut in_string, mut escaped) = (false, false);
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => while chars.next_if(|&n| n != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut prev = '\0';
                for n in chars.by_ref() {
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
                out.push(' ');
            }
            _ => {
                in_string = c == '"';
                out.push(c);
            }
        }
    }
    out
}

fn strip_trailing_commas(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let (mut in_string, mut escaped) = (false, false);
    for (i, &c) in chars.iter().enumerate() {
        if in_string {
            out.push(c);
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        if c == '"' {
            in_string = true;
        } else if c == ',' {
            let next = chars[i + 1..].iter().find(|n| !n.is_whitespace());
            if matches!(next, Some('}' | ']')) {
                continue;
            }
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn jsonc_becomes_json() {
        assert_eq!(jsonc_to_json("{\"a\": \"x,}\",}"), "{\"a\": \"x,}\"}");
        let src = "{\n  // servers\n  \"url\": \"http://x//y\", /* old */\n  \"b\": [1,],\n}";
        let v: serde_json::Value = serde_json::from_str(&jsonc_to_json(src)).unwrap();
        assert_eq!(v["url"], "http://x//y");
        assert_eq!(v["b"], serde_json::json!([1]));
    }

    fn json_value() -> impl Strategy<Value = serde_json::Value> {
        let text = prop_oneof![
            any::<String>(),
            r#"[a-z/*,"\\}\] ]{0,12}"#.prop_map(String::from),
        ];
        let leaf = prop_oneof![
            Just(serde_json::Value::Null),
            any::<bool>().prop_map(serde_json::Value::from),
            any::<i64>().prop_map(serde_json::Value::from),
            text.prop_map(serde_json::Value::from),
        ];
        leaf.prop_recursive(3, 24, 4, |inner| {
            prop_oneof![
                prop::collection::vec(inner.clone(), 0..4).prop_map(serde_json::Value::from),
                prop::collection::btree_map(r#"[a-z/*,"]{0,6}"#, inner, 0..4)
                    .prop_map(|m| serde_json::Value::Object(m.into_iter().collect())),
            ]
        })
    }

    proptest! {
        /// Plain JSON is valid JSON with comments: reading it changes nothing,
        /// whatever its strings hold (`//`, `/*`, `,}` and escaped quotes).
        #[test]
        fn plain_json_passes_through_jsonc(value in json_value()) {
            for text in [serde_json::to_string(&value).unwrap(), serde_json::to_string_pretty(&value).unwrap()] {
                let read: serde_json::Value = serde_json::from_str(&jsonc_to_json(&text)).unwrap();
                prop_assert_eq!(&read, &value);
            }
        }

        /// Comments and trailing commas around values are dropped.
        #[test]
        fn comments_and_trailing_commas_are_dropped(
            entries in prop::collection::btree_map("[a-z]{1,6}", "[a-z/*, ]{0,8}", 1..5),
            comment in "[a-z ]{0,10}",
        ) {
            let mut text = String::from("{\n");
            for (k, v) in &entries {
                text.push_str(&format!("  // {comment}\n  \"{k}\": \"{v}\", /* {comment} */\n"));
            }
            text.push('}');
            let read: serde_json::Value = serde_json::from_str(&jsonc_to_json(&text)).unwrap();
            let want: serde_json::Map<String, serde_json::Value> =
                entries.into_iter().map(|(k, v)| (k, v.into())).collect();
            prop_assert_eq!(read, serde_json::Value::Object(want));
        }
    }
}
