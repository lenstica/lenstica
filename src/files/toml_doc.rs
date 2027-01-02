//! Reading and changing one value in a TOML file, keeping its comments
//! and layout (`toml_edit`).

use anyhow::{Context, Result, bail};
use toml_edit::{DocumentMut, InlineTable, Item, Table, TableLike, Value};

pub fn toml_get(src: &str, keys: &[&str]) -> Result<Option<String>> {
    Ok(toml_value(src, keys)?.map(|value| match value {
        Value::String(s) => s.into_value(),
        other => other.to_string(),
    }))
}

/// The value at `keys` as TOML writes it: `"7 days"` with its quotes, `604800`.
pub fn toml_literal(src: &str, keys: &[&str]) -> Result<Option<String>> {
    Ok(toml_value(src, keys)?.map(|value| value.to_string()))
}

fn toml_value(src: &str, keys: &[&str]) -> Result<Option<Value>> {
    let doc: DocumentMut = src.parse().context("invalid TOML")?;
    let mut item: &Item = doc.as_item();
    for key in keys {
        match item.get(key) {
            Some(next) => item = next,
            None => return Ok(None),
        }
    }
    Ok(item.as_value().cloned().map(|mut value| {
        // Without its decor: `604800 # 7 days` is the number alone.
        value.decor_mut().clear();
        value
    }))
}

/// Whether the table at `keys` is there.
pub fn toml_has_table(src: &str, keys: &[&str]) -> Result<bool> {
    let doc: DocumentMut = src.parse().context("invalid TOML")?;
    let mut item = Some(doc.as_item());
    for key in keys {
        item = item.and_then(|i| i.get(key));
    }
    Ok(item.is_some())
}

/// An error when what is at `keys` is a table, which a value would replace.
pub fn toml_check(src: &str, keys: &[&str]) -> Result<()> {
    if toml_has_table(src, keys)? && toml_value(src, keys)?.is_none() {
        bail!("{} is a table there", keys.join("."));
    }
    Ok(())
}

/// `src` without the value at `keys`, nor, with `tables`, the tables that held
/// nothing else.
pub fn toml_remove(src: &str, keys: &[&str], tables: bool) -> Result<String> {
    let mut doc: DocumentMut = src.parse().context("invalid TOML")?;
    remove(doc.as_table_mut(), keys, tables);
    Ok(doc.to_string())
}

fn remove(table: &mut dyn TableLike, keys: &[&str], tables: bool) {
    match keys {
        [] => {}
        [last] => {
            table.remove(last);
        }
        [key, rest @ ..] => {
            let Some(inner) = table.get_mut(key).and_then(Item::as_table_like_mut) else {
                return;
            };
            remove(inner, rest, tables);
            if tables && inner.is_empty() {
                table.remove(key);
            }
        }
    }
}

/// Set `keys` to `value`, creating tables as needed. A comment on a replaced
/// value described the old value and goes with it, as in [`yaml_set_top`].
pub fn toml_set(src: &str, keys: &[&str], value: Value) -> Result<String> {
    let (last, tables) = keys.split_last().expect("at least one key");
    let mut doc: DocumentMut = src.parse().context("invalid TOML")?;
    let table = toml_table_at(doc.as_item_mut(), tables)?;
    match table.get_mut(last) {
        // Replacing only the value keeps the key, and the comment lines above it.
        Some(existing) => *existing = Item::Value(value),
        None => {
            table.insert(last, Item::Value(value));
        }
    }
    Ok(doc.to_string())
}

/// The table at `keys` under `item`, created where missing: a `[table]`, or
/// an inline table inside an inline one (`install = { ... }`).
pub fn toml_table_at<'a>(mut item: &'a mut Item, keys: &[&str]) -> Result<&'a mut dyn TableLike> {
    for key in keys {
        let inline = item.as_inline_table().is_some();
        let table = item
            .as_table_like_mut()
            .with_context(|| format!("`{key}`'s parent is not a table; edit it by hand"))?;
        if !table.contains_key(key) {
            let new = if inline {
                Item::Value(Value::InlineTable(InlineTable::new()))
            } else {
                Item::Table(Table::new())
            };
            table.insert(key, new);
        }
        item = table.get_mut(key).expect("just inserted");
    }
    item.as_table_like_mut().with_context(|| {
        format!(
            "`{}` exists but is not a table; edit it by hand",
            keys.join(".")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn edits_keep_comments_and_inline_tables() {
        let src = "[install]\nminimumReleaseAge = 604800 # 7 days\n";
        assert_eq!(
            toml_get(src, &["install", "minimumReleaseAge"]).unwrap(),
            Some("604800".to_string())
        );
        let out = toml_set(
            src,
            &["install", "minimumReleaseAge"],
            Value::from(1_209_600),
        )
        .unwrap();
        assert_eq!(out, "[install]\nminimumReleaseAge = 1209600\n");
        let inline = "install = { registry = \"x\" }\n";
        let out = toml_set(inline, &["install", "minimumReleaseAge"], Value::from(1)).unwrap();
        assert_eq!(
            toml_get(&out, &["install", "minimumReleaseAge"]).unwrap(),
            Some("1".to_string())
        );
    }

    #[test]
    fn toml_round_trip_keeps_comments() {
        let src = "# mine\n[install]\n# keep\nregistry = \"x\"\n";
        let out = toml_set(src, &["install", "minimumReleaseAge"], Value::from(604800)).unwrap();
        assert!(out.contains("# mine") && out.contains("# keep"));
        assert_eq!(
            toml_get(&out, &["install", "minimumReleaseAge"])
                .unwrap()
                .as_deref(),
            Some("604800")
        );
        let top = toml_set("", &["exclude-newer"], Value::from("7 days")).unwrap();
        assert_eq!(top.trim(), "exclude-newer = \"7 days\"");
        assert_eq!(
            toml_get(&top, &["exclude-newer"]).unwrap().as_deref(),
            Some("7 days")
        );
        assert!(toml_set("install = 3\n", &["install", "x"], Value::from(1)).is_err());
        // Found by `toml_set_is_idempotent_and_reads_back`: the comment lines
        // above a replaced setting are the user's and stay.
        assert_eq!(
            toml_set(
                "# top\n\n[a]\n# note\nx = 1 # old\ny = 2\n",
                &["a", "x"],
                Value::from(5)
            )
            .unwrap(),
            "# top\n\n[a]\n# note\nx = 5\ny = 2\n"
        );
    }

    proptest! {
        /// The same for TOML files, and every other value survives.
        #[test]
        fn toml_set_is_idempotent_and_reads_back(
            other in prop::collection::btree_map("[a-z]{1,8}", "[a-z0-9]{0,8}", 0..4),
            section in prop::option::of("[a-z]{1,8}"),
            existing in prop::option::of(0i64..1_000_000),
            value in 0i64..100_000_000,
        ) {
            let mut src = String::from("# kept\n");
            for (k, v) in &other {
                src.push_str(&format!("{k} = \"{v}\"\n"));
            }
            let keys: Vec<&str> = match &section {
                Some(s) => vec![s.as_str(), "minimumReleaseAge"],
                None => vec!["minimumReleaseAge"],
            };
            if let Some(old) = existing {
                let table = keys[..keys.len() - 1].join(".");
                if !table.is_empty() {
                    src.push_str(&format!("[{table}]\n"));
                }
                src.push_str(&format!("minimumReleaseAge = {old} # old\n"));
            }
            let Ok(once) = toml_set(&src, &keys, Value::from(value)) else {
                // Only when the section's name is taken by a value.
                prop_assert!(section.as_ref().is_some_and(|s| other.contains_key(s)));
                return Ok(());
            };
            prop_assert_eq!(toml_set(&once, &keys, Value::from(value)).unwrap(), once.clone());
            prop_assert_eq!(toml_get(&once, &keys).unwrap(), Some(value.to_string()));
            // The comment stays where it was; in a file with nothing else,
            // toml_edit keeps it as the file's trailing text.
            if other.is_empty() && existing.is_none() {
                prop_assert!(once.contains("# kept\n"));
            } else {
                prop_assert!(once.starts_with("# kept\n"));
            }
            for (k, v) in &other {
                prop_assert_eq!(toml_get(&once, &[k.as_str()]).unwrap(), Some(v.clone()));
            }
        }
    }
}
