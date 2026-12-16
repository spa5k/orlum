// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Typed field readers for the section loaders, and the warnings they give.
//!
//! Each reader returns the value when it has the expected type (and passes any check), and
//! otherwise pushes one `config_invalid` warning that names the key, what was expected and
//! the default used instead, and returns `None`. The caller keeps its default on `None`.

use std::str::FromStr;

use orlum_proto::types::Warning;

/// A warning with `code` and `message`, without a hint.
pub(crate) fn warning(code: &str, message: String) -> Warning {
    Warning {
        code: code.to_owned(),
        message,
        hint: None,
    }
}

/// Attach a hint to a warning.
pub(crate) trait WithHint {
    fn with_hint(self, hint: &str) -> Self;
}

impl WithHint for Warning {
    fn with_hint(mut self, hint: &str) -> Self {
        self.hint = Some(hint.to_owned());
        self
    }
}

/// `config_invalid`: `key` holds `value` where `expected` was wanted; `default` is used.
pub(crate) fn invalid(key: &str, value: &toml::Value, expected: &str, default: &str) -> Warning {
    warning(
        "config_invalid",
        format!(
            "{key}: expected {expected}, got {} {value}; using default {default}",
            value.type_str()
        ),
    )
}

/// `config_unknown_key`: `key` is not a known key and is ignored.
pub(crate) fn unknown(key: &str) -> Warning {
    warning(
        "config_unknown_key",
        format!("unknown config key '{key}' ignored"),
    )
}

/// `value` as a table (a section or a sub-table); otherwise its defaults are kept.
pub(crate) fn table<'a>(
    key: &str,
    value: &'a toml::Value,
    warnings: &mut Vec<Warning>,
) -> Option<&'a toml::Table> {
    match value.as_table() {
        Some(t) => Some(t),
        None => {
            warnings.push(invalid(key, value, "a table", "defaults"));
            None
        }
    }
}

/// `value` as a boolean; `default` is named in the warning.
pub(crate) fn boolean(
    key: &str,
    value: &toml::Value,
    default: bool,
    warnings: &mut Vec<Warning>,
) -> Option<bool> {
    let b = value.as_bool();
    if b.is_none() {
        warnings.push(invalid(key, value, "a boolean", &default.to_string()));
    }
    b
}

/// `value` as an integer that fits `T` and passes `accept`.
pub(crate) fn integer<T: TryFrom<i64>>(
    key: &str,
    value: &toml::Value,
    expected: &str,
    default: &str,
    accept: impl FnOnce(&T) -> bool,
    warnings: &mut Vec<Warning>,
) -> Option<T> {
    let n = value
        .as_integer()
        .and_then(|n| T::try_from(n).ok())
        .filter(accept);
    if n.is_none() {
        warnings.push(invalid(key, value, expected, default));
    }
    n
}

/// `value` as a string, trimmed, that is not empty.
pub(crate) fn string(
    key: &str,
    value: &toml::Value,
    expected: &str,
    default: &str,
    warnings: &mut Vec<Warning>,
) -> Option<String> {
    let s = value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if s.is_none() {
        warnings.push(invalid(key, value, expected, default));
    }
    s
}

/// `value` as a string that parses as `T`.
pub(crate) fn parsed<T: FromStr>(
    key: &str,
    value: &toml::Value,
    expected: &str,
    default: &str,
    warnings: &mut Vec<Warning>,
) -> Option<T> {
    let parsed = value.as_str().and_then(|s| s.parse().ok());
    if parsed.is_none() {
        warnings.push(invalid(key, value, expected, default));
    }
    parsed
}

/// `value` as an array (of anything; the caller checks the entries).
pub(crate) fn array<'a>(
    key: &str,
    value: &'a toml::Value,
    expected: &str,
    default: &str,
    warnings: &mut Vec<Warning>,
) -> Option<&'a [toml::Value]> {
    let a = value.as_array().map(Vec::as_slice);
    if a.is_none() {
        warnings.push(invalid(key, value, expected, default));
    }
    a
}

/// `value` as an array whose entries are all strings, each trimmed. One entry of another
/// type rejects the whole array.
pub(crate) fn string_list(
    key: &str,
    value: &toml::Value,
    expected: &str,
    default: &str,
    warnings: &mut Vec<Warning>,
) -> Option<Vec<String>> {
    let list = value.as_array().and_then(|a| {
        a.iter()
            .map(|x| x.as_str().map(|s| s.trim().to_owned()))
            .collect::<Option<Vec<String>>>()
    });
    if list.is_none() {
        warnings.push(invalid(key, value, expected, default));
    }
    list
}

/// The `host` of the entry table `entry` (key `key`, e.g. `wled.device[0]`), trimmed and
/// not empty. Without one the entry is ignored, with a hint that each `[[array]]` entry
/// (e.g. `wled.device`) needs a host.
pub(crate) fn required_host(
    key: &str,
    array: &str,
    entry: &toml::Table,
    warnings: &mut Vec<Warning>,
) -> Option<String> {
    match entry.get("host").map(|h| h.as_str().map(str::trim)) {
        Some(Some(h)) if !h.is_empty() => Some(h.to_owned()),
        _ => {
            warnings.push(
                warning(
                    "config_invalid",
                    format!("{key}.host: missing or empty host; entry ignored"),
                )
                .with_hint(&format!(
                    "Each [[{array}]] needs host = \"<ip-or-hostname>\"."
                )),
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(toml_value: &str) -> toml::Value {
        let t: toml::Table = toml::from_str(&format!("v = {toml_value}")).unwrap();
        t["v"].clone()
    }

    fn messages(warnings: &[Warning]) -> Vec<&str> {
        warnings.iter().map(|w| w.message.as_str()).collect()
    }

    #[test]
    fn table_accepts_tables_only() {
        let mut w = Vec::new();
        assert!(table("s", &value("{ a = 1 }"), &mut w).is_some());
        assert!(table("s", &value("3"), &mut w).is_none());
        assert_eq!(
            messages(&w),
            ["s: expected a table, got integer 3; using default defaults"]
        );
        assert_eq!(w[0].code, "config_invalid");
    }

    #[test]
    fn boolean_names_its_default() {
        let mut w = Vec::new();
        assert_eq!(boolean("s.on", &value("true"), false, &mut w), Some(true));
        assert!(w.is_empty());
        assert_eq!(boolean("s.on", &value("\"yes\""), false, &mut w), None);
        assert_eq!(boolean("s.on", &value("1"), true, &mut w), None);
        assert_eq!(
            messages(&w),
            [
                "s.on: expected a boolean, got string \"yes\"; using default false",
                "s.on: expected a boolean, got integer 1; using default true",
            ]
        );
    }

    #[test]
    fn integer_checks_range_type_and_accept() {
        let mut w = Vec::new();
        let port = |v: &str, w: &mut Vec<Warning>| {
            integer::<u16>("s.port", &value(v), "a port", "6742", |p| *p > 0, w)
        };
        assert_eq!(port("6743", &mut w), Some(6743));
        assert!(w.is_empty());
        assert_eq!(port("0", &mut w), None);
        assert_eq!(port("70000", &mut w), None);
        assert_eq!(port("-1", &mut w), None);
        assert_eq!(port("1.5", &mut w), None);
        assert_eq!(w.len(), 4);
        assert_eq!(
            w[1].message,
            "s.port: expected a port, got integer 70000; using default 6742"
        );
        assert_eq!(
            integer::<usize>("z", &value("12"), "a count", "none", |_| true, &mut w),
            Some(12)
        );
    }

    #[test]
    fn string_is_trimmed_and_not_empty() {
        let mut w = Vec::new();
        assert_eq!(
            string("s.host", &value("\" h \""), "a host", "localhost", &mut w).as_deref(),
            Some("h")
        );
        assert!(w.is_empty());
        assert_eq!(
            string("s.host", &value("\"  \""), "a host", "x", &mut w),
            None
        );
        assert_eq!(string("s.host", &value("5"), "a host", "x", &mut w), None);
        assert_eq!(
            messages(&w),
            [
                "s.host: expected a host, got string \"  \"; using default x",
                "s.host: expected a host, got integer 5; using default x",
            ]
        );
    }

    #[test]
    fn parsed_uses_from_str() {
        let mut w = Vec::new();
        assert_eq!(
            parsed::<u8>("k", &value("\"7\""), "a byte", "0", &mut w),
            Some(7)
        );
        assert_eq!(
            parsed::<u8>("k", &value("\"300\""), "a byte", "0", &mut w),
            None
        );
        assert_eq!(parsed::<u8>("k", &value("7"), "a byte", "0", &mut w), None);
        assert_eq!(w.len(), 2);
    }

    #[test]
    fn arrays_and_string_lists() {
        let mut w = Vec::new();
        assert_eq!(
            array("k", &value("[1, \"a\"]"), "an array", "[]", &mut w).map(<[_]>::len),
            Some(2)
        );
        assert!(array("k", &value("\"a\""), "an array", "[]", &mut w).is_none());
        assert_eq!(
            string_list("k", &value("[\" a \", \"\"]"), "names", "none", &mut w),
            Some(vec!["a".to_owned(), String::new()])
        );
        assert_eq!(
            string_list("k", &value("[\"a\", 1]"), "names", "none", &mut w),
            None
        );
        assert_eq!(
            messages(&w),
            [
                "k: expected an array, got string \"a\"; using default []",
                "k: expected names, got array [\"a\", 1]; using default none",
            ]
        );
    }

    #[test]
    fn required_host_warns_with_the_array_name() {
        let mut w = Vec::new();
        let entry = |v: &str| value(v).as_table().cloned().unwrap();
        assert_eq!(
            required_host(
                "x.device[0]",
                "x.device",
                &entry("{ host = \" h \" }"),
                &mut w
            )
            .as_deref(),
            Some("h")
        );
        assert!(w.is_empty());
        for bad in ["{ host = \"\" }", "{ host = 1 }", "{ name = \"n\" }"] {
            assert_eq!(
                required_host("x.device[1]", "x.device", &entry(bad), &mut w),
                None
            );
        }
        assert_eq!(w.len(), 3);
        assert_eq!(
            w[0].message,
            "x.device[1].host: missing or empty host; entry ignored"
        );
        assert_eq!(
            w[0].hint.as_deref(),
            Some("Each [[x.device]] needs host = \"<ip-or-hostname>\".")
        );
    }

    #[test]
    fn unknown_key_warning() {
        let w = unknown("s.bogus");
        assert_eq!(w.code, "config_unknown_key");
        assert_eq!(w.message, "unknown config key 's.bogus' ignored");
        assert_eq!(w.hint, None);
    }
}
