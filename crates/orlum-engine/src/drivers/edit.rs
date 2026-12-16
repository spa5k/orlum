// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Edits of `[drivers]` in `config.toml`. The rest of the file, comments included, stays as
//! it is, and the file is replaced atomically.

use std::path::Path;

use orlum_core::{Error, Result};

use crate::config::DriversSection;
use crate::persist::atomic_write;

const TABLE: &str = "drivers";

/// One change of the `[drivers]` lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct DriversEdit {
    pub enable_add: Option<String>,
    pub enable_remove: Option<String>,
    pub disable_add: Option<String>,
    pub disable_remove: Option<String>,
    /// Set `user_packs = true`.
    pub user_packs: bool,
}

impl DriversEdit {
    /// Apply the change to the section in memory.
    pub(super) fn apply(&self, s: &mut DriversSection) {
        let change = |list: &mut Vec<String>, add: Option<&String>, remove: Option<&String>| {
            if let Some(name) = remove {
                list.retain(|n| n != name);
            }
            if let Some(name) = add
                && !list.contains(name)
            {
                list.push(name.clone());
            }
        };
        change(
            &mut s.enable,
            self.enable_add.as_ref(),
            self.enable_remove.as_ref(),
        );
        change(
            &mut s.disable,
            self.disable_add.as_ref(),
            self.disable_remove.as_ref(),
        );
        s.user_packs |= self.user_packs;
    }
}

/// Apply `edit` to the file at `path` (a missing file is an empty one).
pub(super) fn write_drivers(path: &Path, edit: &DriversEdit) -> Result<()> {
    let fail = |msg: String| {
        Error::internal(msg).with_hint(format!(
            "Check that {} is a valid TOML file the daemon can replace.",
            path.display()
        ))
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(fail(format!("cannot read {}: {e}", path.display()))),
    };
    let updated = edit_drivers(&text, edit)
        .map_err(|e| fail(format!("cannot update {}: {}", path.display(), e.message())))?;
    if updated == text {
        return Ok(());
    }
    atomic_write(path, updated.as_bytes()).map_err(|e| fail(e.message().to_owned()))
}

/// Apply `edit` to `config.toml` text.
pub(super) fn edit_drivers(text: &str, edit: &DriversEdit) -> Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| {
        Error::internal(format!("not valid TOML: {}", e.message().trim()))
    })?;
    if doc.get(TABLE).is_none() {
        if edit.enable_add.is_none() && edit.disable_add.is_none() && !edit.user_packs {
            return Ok(doc.to_string());
        }
        doc.insert(TABLE, toml_edit::Item::Table(toml_edit::Table::new()));
    }
    let table = doc
        .get_mut(TABLE)
        .and_then(toml_edit::Item::as_table_like_mut)
        .ok_or_else(|| Error::internal("[drivers] in config.toml is not a table"))?;
    edit_list(
        table,
        "enable",
        edit.enable_add.as_deref(),
        edit.enable_remove.as_deref(),
    )?;
    edit_list(
        table,
        "disable",
        edit.disable_add.as_deref(),
        edit.disable_remove.as_deref(),
    )?;
    if edit.user_packs && table.get("user_packs").and_then(toml_edit::Item::as_bool) != Some(true) {
        match table
            .get_mut("user_packs")
            .and_then(toml_edit::Item::as_value_mut)
        {
            Some(v) => {
                let decor = v.decor().clone();
                *v = toml_edit::Value::from(true);
                *v.decor_mut() = decor;
            }
            None => {
                table.insert("user_packs", toml_edit::value(true));
            }
        }
    }
    Ok(doc.to_string())
}

fn edit_list(
    table: &mut dyn toml_edit::TableLike,
    key: &str,
    add: Option<&str>,
    remove: Option<&str>,
) -> Result<()> {
    if table.get(key).is_none() {
        let Some(name) = add else {
            return Ok(());
        };
        let mut list = toml_edit::Array::new();
        list.push(name);
        table.insert(key, toml_edit::value(list));
        return Ok(());
    }
    let list = table
        .get_mut(key)
        .and_then(toml_edit::Item::as_array_mut)
        .ok_or_else(|| {
            Error::internal(format!(
                "`{key}` under [drivers] in config.toml is not an array"
            ))
        })?;
    let is = |v: &toml_edit::Value, name: &str| v.as_str().is_some_and(|s| s.trim() == name);
    if let Some(name) = remove {
        list.retain(|v| !is(v, name));
    }
    if let Some(name) = add
        && !list.iter().any(|v| is(v, name))
    {
        // Keep a one-name-per-line list that way.
        let prefix = list
            .iter()
            .last()
            .and_then(|v| v.decor().prefix())
            .and_then(|p| p.as_str())
            .filter(|p| p.contains('\n'))
            .map(|p| format!("\n{}", p.rsplit('\n').next().unwrap_or_default()));
        match prefix {
            Some(prefix) => {
                list.push_formatted(toml_edit::Value::from(name).decorated(prefix, ""));
            }
            None => list.push(name),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enable(name: &str) -> DriversEdit {
        DriversEdit {
            enable_add: Some(name.to_owned()),
            disable_remove: Some(name.to_owned()),
            ..DriversEdit::default()
        }
    }

    #[test]
    fn comments_and_other_sections_survive() {
        let text = "# mine\n[hid]\ndebounce_ms = 300 # slow hub\n\n[drivers]\n# tested by me\nenable = [\"a\"] # more later\ndisable = [\"b\", \"c\"]\n\n[zones.\"x\"]\n\"JARGB 1\" = 30\n";
        let out = edit_drivers(text, &enable("b")).expect("edit");
        assert_eq!(
            out,
            text.replace("[\"a\"]", "[\"a\", \"b\"]")
                .replace("[\"b\", \"c\"]", "[ \"c\"]")
        );
        // The same edit again changes nothing.
        assert_eq!(edit_drivers(&out, &enable("b")).expect("edit"), out);
    }

    #[test]
    fn a_missing_section_is_created_only_when_needed() {
        let out = edit_drivers("", &enable("a")).expect("edit");
        assert_eq!(out, "[drivers]\nenable = [\"a\"]\n");
        let remove = DriversEdit {
            enable_remove: Some("a".to_owned()),
            ..DriversEdit::default()
        };
        assert_eq!(edit_drivers("x = 1\n", &remove).expect("edit"), "x = 1\n");
    }

    #[test]
    fn a_list_with_one_name_per_line_stays_one() {
        let text = "[drivers]\nenable = [\n    \"a\", # why\n    \"b\",\n]\n";
        let out = edit_drivers(text, &enable("c")).expect("edit");
        assert!(out.contains("# why"), "{out}");
        assert!(out.contains("\n    \"c\""), "{out}");
        let parsed: toml::Table = out.parse().expect("valid");
        assert_eq!(
            parsed["drivers"]["enable"].as_array().map(Vec::len),
            Some(3)
        );
    }

    #[test]
    fn user_packs_is_switched_on() {
        let edit = DriversEdit {
            user_packs: true,
            ..DriversEdit::default()
        };
        let out = edit_drivers("[drivers]\nuser_packs = false # no packs\n", &edit).expect("edit");
        assert_eq!(out, "[drivers]\nuser_packs = true # no packs\n");
        let out = edit_drivers("", &edit).expect("edit");
        assert_eq!(out, "[drivers]\nuser_packs = true\n");
    }

    #[test]
    fn a_section_of_another_shape_is_an_error() {
        assert!(edit_drivers("drivers = 1\n", &enable("a")).is_err());
        assert!(edit_drivers("[drivers]\nenable = \"a\"\n", &enable("b")).is_err());
        assert!(edit_drivers("[drivers\n", &enable("b")).is_err());
    }
}
