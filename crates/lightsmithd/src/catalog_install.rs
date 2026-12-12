// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Device catalog installation (openspec change add-device-catalog-assets, task 5.3): the
//! built-in catalog goes to `<install dir>\ui\assets\devices\` next to the app.

use std::path::{Path, PathBuf};

/// Catalog folder below the app folder.
const CATALOG_REL: &[&str] = &["ui", "assets", "devices"];
/// A file every catalog has; used to recognise a catalog folder.
const INDEX_FILE: &str = "catalog.index.json";

/// What [`install_catalog`] did.
#[derive(Debug, Default)]
pub struct CatalogOutcome {
    /// The `ui\` folder did not exist before and was created for the catalog.
    pub created_ui_dir: bool,
}

/// Copy the catalog to `<install_dir>\ui\assets\devices\`, replacing an older one so removed
/// entries disappear. The source is, in order: `<src_dir>\ui\assets\devices\` (release zip),
/// `<src_dir>\assets\devices\`, or `assets\devices\` in the repository checkout that holds
/// `src_dir` (development builds under `target\`). Missing catalogs and copy failures only
/// warn: the app falls back to its own drawing, and the service does not need the catalog.
pub fn install_catalog(src_dir: &Path, install_dir: &Path) -> CatalogOutcome {
    let mut outcome = CatalogOutcome::default();
    let dst = CATALOG_REL
        .iter()
        .fold(install_dir.to_path_buf(), |p, s| p.join(s));
    let Some(src) = find_source(src_dir) else {
        tracing::info!("no device catalog next to lightsmithd; skipping");
        return outcome;
    };
    if same_dir(&src, &dst) {
        return outcome;
    }
    outcome.created_ui_dir = !install_dir.join(CATALOG_REL[0]).exists();
    if dst.exists()
        && let Err(e) = std::fs::remove_dir_all(&dst)
    {
        tracing::warn!(error = %e, path = %dst.display(), "cannot remove the old device catalog");
    }
    match copy_dir_recursive(&src, &dst) {
        Ok(()) => println!("Installed the device catalog to {}", dst.display()),
        Err(e) => {
            tracing::warn!(error = %e, path = %dst.display(), "cannot copy the device catalog");
            eprintln!(
                "warning: could not copy the device catalog to {}: {e}",
                dst.display()
            );
        }
    }
    outcome
}

fn find_source(src_dir: &Path) -> Option<PathBuf> {
    let direct = [
        CATALOG_REL
            .iter()
            .fold(src_dir.to_path_buf(), |p, s| p.join(s)),
        src_dir.join("assets").join("devices"),
    ];
    if let Some(found) = direct.into_iter().find(|p| p.join(INDEX_FILE).is_file()) {
        return Some(found);
    }
    // Development build: <checkout>\target\<profile>\lightsmithd.exe.
    src_dir
        .ancestors()
        .skip(1)
        .take(4)
        .map(|a| a.join("assets").join("devices"))
        .find(|p| p.join(INDEX_FILE).is_file() && p.join("catalog.schema.json").is_file())
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if file_type.is_file() {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}
