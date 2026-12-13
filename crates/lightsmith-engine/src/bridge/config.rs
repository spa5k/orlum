// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! `[bridges.<name>]` in config.toml (sdk-bridge-ownership spec): `prefer`, `skip`,
//! `include` and, for the bridges of [`spec::LIBRARY_BRIDGES`] only, `library`. Bad values
//! warn and fall back to defaults.

use std::collections::BTreeMap;
use std::path::PathBuf;

use lightsmith_core::NameGlob;
use lightsmith_drivers::sdk::loader::check_library_path;
use lightsmith_drivers::sdk::spec;
use lightsmith_proto::types::Warning;

/// Which writer wins when a native driver and a bridge reach the same brand (design D4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Prefer {
    #[default]
    Native,
    Bridge,
}

impl Prefer {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Bridge => "bridge",
        }
    }
}

/// One `[bridges.<name>]` table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BridgePrefs {
    pub prefer: Prefer,
    /// Device-name globs never published (rule R4).
    pub skip: Vec<NameGlob>,
    /// Device-name globs always published (rule R4).
    pub include: Vec<NameGlob>,
    /// `[bridges.<name>] library`: absolute path of the vendor SDK DLL (only the bridges of
    /// [`spec::LIBRARY_BRIDGES`]).
    pub library: Option<PathBuf>,
}

/// Every `[bridges.<name>]` table, by bridge name. Absent names use the defaults.
pub type BridgesConfig = BTreeMap<String, BridgePrefs>;

fn warn(code: &str, message: String) -> Warning {
    Warning {
        code: code.to_owned(),
        message,
        hint: None,
    }
}

fn invalid(key: &str, value: &toml::Value, expected: &str, default: &str) -> Warning {
    warn(
        "config_invalid",
        format!(
            "{key}: expected {expected}, got {} {value}; using default {default}",
            value.type_str()
        ),
    )
}

fn unknown(key: &str) -> Warning {
    warn(
        "config_unknown_key",
        format!("unknown config key '{key}' ignored"),
    )
}

fn globs(key: &str, v: &toml::Value, warnings: &mut Vec<Warning>) -> Vec<NameGlob> {
    let parsed = v.as_array().and_then(|a| {
        a.iter()
            .map(|x| x.as_str().and_then(|s| NameGlob::new(s.trim()).ok()))
            .collect::<Option<Vec<_>>>()
    });
    match parsed {
        Some(list) => list,
        None => {
            warnings.push(invalid(key, v, "an array of device-name globs", "none"));
            Vec::new()
        }
    }
}

/// Load the `[bridges]` table into `out`.
pub fn load(value: &toml::Value, out: &mut BridgesConfig, warnings: &mut Vec<Warning>) {
    let Some(t) = value.as_table() else {
        warnings.push(invalid("bridges", value, "a table", "defaults"));
        return;
    };
    for (name, section) in t {
        let base = format!("bridges.{name}");
        // The loopback bridge exists only in test instances, but its table is accepted.
        if spec::spec(name, true).is_none() {
            warnings.push(warn(
                "config_unknown_key",
                format!("unknown bridge '{name}' in [bridges] ignored"),
            ));
            continue;
        }
        let Some(section) = section.as_table() else {
            warnings.push(invalid(&base, section, "a table", "defaults"));
            continue;
        };
        let mut prefs = BridgePrefs::default();
        for (k, v) in section {
            let key = format!("{base}.{k}");
            match k.as_str() {
                "prefer" => match v.as_str() {
                    Some("native") => prefs.prefer = Prefer::Native,
                    Some("bridge") => prefs.prefer = Prefer::Bridge,
                    _ => warnings.push(invalid(&key, v, "\"native\" or \"bridge\"", "native")),
                },
                "skip" => prefs.skip = globs(&key, v, warnings),
                "include" => prefs.include = globs(&key, v, warnings),
                "library" if spec::takes_library(name) => match v.as_str().map(str::trim) {
                    Some(p) if check_library_path(std::path::Path::new(p)).is_ok() => {
                        prefs.library = Some(PathBuf::from(p));
                    }
                    _ => warnings.push(invalid(
                        &key,
                        v,
                        "the absolute path of a .dll file on a local drive",
                        "none",
                    )),
                },
                _ => warnings.push(unknown(&key)),
            }
        }
        out.insert(name.clone(), prefs);
    }
}

#[cfg(test)]
mod tests {
    use crate::config::load_str;

    use super::*;

    #[test]
    fn defaults_and_values() {
        let (cfg, warnings) = load_str("");
        assert!(warnings.is_empty());
        assert!(cfg.bridges.is_empty());
        let (cfg, warnings) = load_str(
            "[bridges.icue]\nprefer = \"bridge\"\nskip = [\"*Vengeance*\"]\ninclude = [\"*K100*\"]\n[bridges.mysticlight]\nlibrary = 'C:\\MSI\\MysticLight_SDK_x64.dll'\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        let icue = &cfg.bridges["icue"];
        assert_eq!(icue.prefer, Prefer::Bridge);
        assert!(icue.skip[0].matches("Vengeance RGB PRO"));
        assert!(icue.include[0].matches("K100 RGB"));
        assert!(cfg.bridges["mysticlight"].library.is_some());
    }

    #[test]
    fn bad_values_warn_and_fall_back() {
        let (cfg, warnings) = load_str("[bridges.icue]\nprefer = \"both\"\n");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(warnings[0].code, "config_invalid");
        assert_eq!(cfg.bridges["icue"].prefer, Prefer::Native);
        let (cfg, warnings) = load_str(
            "[bridges.nope]\nprefer = \"bridge\"\n[bridges.chroma]\nskip = \"x\"\nlibrary = 'C:\\x.dll'\nbogus = 1\n[bridges.icue]\nlibrary = 'relative.dll'\n",
        );
        assert_eq!(warnings.len(), 5, "{warnings:?}");
        assert!(!cfg.bridges.contains_key("nope"));
        assert!(cfg.bridges["chroma"].skip.is_empty());
        assert_eq!(cfg.bridges["icue"].library, None);
        let (_, warnings) = load_str("bridges = 1\n");
        assert_eq!(warnings.len(), 1);
    }
}
