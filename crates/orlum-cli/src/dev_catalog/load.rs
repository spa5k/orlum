// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Read a catalog or pack folder: every file, every `device.json`, and `pack.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use orlum_core::{Error, Result};

use super::Report;
use super::entry::{Entry, Pack};

/// Entry file name.
pub(super) const DEVICE_JSON: &str = "device.json";
/// Files allowed at the root of a catalog or pack.
pub(super) const ROOT_FILES: &[&str] = &[
    "catalog.schema.json",
    "catalog.index.json",
    "ATTRIBUTION.md",
    "pack.json",
    "README.md",
];
/// The most files a catalog or pack may hold (parser limit for untrusted packs).
const MAX_FILES: usize = 10_000;
/// Largest `device.json` / `pack.json` accepted.
pub(super) const MAX_JSON_BYTES: u64 = 256 * 1024;

/// One entry folder.
#[derive(Debug)]
pub(super) struct Loaded {
    /// The parsed entry, or `None` if `device.json` could not be parsed.
    pub entry: Option<Entry>,
}

/// A loaded catalog.
#[derive(Debug)]
pub(super) struct Catalog {
    pub root: PathBuf,
    /// `pack.json` when the folder is an asset pack.
    pub pack: Option<Pack>,
    /// Entries by id (`<vendor>/<model>` or `categories/<kind>`): the folder path.
    pub entries: BTreeMap<String, Loaded>,
    /// Every file, relative to the root with `/` separators.
    pub files: Vec<String>,
}

impl Catalog {
    /// The parsed entry with this id.
    pub(super) fn get(&self, id: &str) -> Option<&Entry> {
        self.entries.get(id).and_then(|l| l.entry.as_ref())
    }
}

/// Load the folder, recording parse problems in `report`. Fails only when the folder
/// itself cannot be read.
pub(super) fn load(root: &Path, report: &mut Report) -> Result<Catalog> {
    let mut files = Vec::new();
    walk(root, root, &mut files)?;
    files.sort();

    let pack = if root.join("pack.json").is_file() {
        read_json::<Pack>(&root.join("pack.json"), "(pack)", "pack.json", report)
    } else {
        None
    };

    let mut entries = BTreeMap::new();
    for rel in &files {
        let Some(dir_rel) = rel.strip_suffix(DEVICE_JSON) else {
            continue;
        };
        let Some(id) = dir_rel.strip_suffix('/') else {
            // `device.json` at the root.
            report.problem(
                "(catalog)",
                Some(rel),
                None,
                "layout",
                "device.json belongs in an entry folder (`<vendor>/<model>/` or `categories/<kind>/`)",
            );
            continue;
        };
        let path = root.join(id).join(DEVICE_JSON);
        let entry = read_json::<Entry>(&path, id, DEVICE_JSON, report);
        entries.insert(id.to_owned(), Loaded { entry });
    }

    Ok(Catalog {
        root: root.to_path_buf(),
        pack,
        entries,
        files,
    })
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
    let read = std::fs::read_dir(dir)
        .map_err(|e| Error::internal(format!("cannot read {}", dir.display())).with_source(e))?;
    for item in read {
        let item = item.map_err(|e| {
            Error::internal(format!("cannot read {}", dir.display())).with_source(e)
        })?;
        let path = item.path();
        let ty = item.file_type().map_err(|e| {
            Error::internal(format!("cannot read {}", path.display())).with_source(e)
        })?;
        if ty.is_dir() {
            walk(root, &path, out)?;
        } else {
            // Symbolic links and other non-regular files are listed too; the checker
            // rejects them as unreferenced or unreadable.
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(rel);
            if out.len() > MAX_FILES {
                return Err(Error::invalid_params(format!(
                    "{} holds more than {MAX_FILES} files",
                    root.display()
                )));
            }
        }
    }
    Ok(())
}

/// Parse a JSON file into `T`, reporting the field path of the first error.
fn read_json<T: serde::de::DeserializeOwned>(
    path: &Path,
    entry: &str,
    file: &str,
    report: &mut Report,
) -> Option<T> {
    match std::fs::metadata(path) {
        Ok(m) if m.len() > MAX_JSON_BYTES => {
            report.problem(
                entry,
                Some(file),
                None,
                "size",
                format!("larger than {} KiB", MAX_JSON_BYTES / 1024),
            );
            return None;
        }
        Err(e) => {
            report.problem(entry, Some(file), None, "read", e.to_string());
            return None;
        }
        Ok(_) => {}
    }
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            report.problem(entry, Some(file), None, "read", e.to_string());
            return None;
        }
    };
    let de = &mut serde_json::Deserializer::from_str(&text);
    match serde_path_to_error::deserialize::<_, T>(de) {
        Ok(v) => Some(v),
        Err(e) => {
            let field = e.path().to_string();
            let field = (field != ".").then_some(field);
            report.problem(
                entry,
                Some(file),
                field.as_deref(),
                "schema",
                e.inner().to_string(),
            );
            None
        }
    }
}
