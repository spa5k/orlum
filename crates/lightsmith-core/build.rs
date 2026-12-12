// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Build script that embeds the git short commit hash and dirty state into `lightsmith-core`.
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_default();

    if let Some(git_dir) =
        git_output(&manifest_dir, &["rev-parse", "--git-dir"]).filter(|s| !s.is_empty())
    {
        let git_dir_path = resolve_path(&manifest_dir, &git_dir);
        emit_rerun_if_exists(&git_dir_path.join("HEAD"));
        emit_rerun_if_exists(&git_dir_path.join("index"));

        if let Ok(head_contents) = std::fs::read_to_string(git_dir_path.join("HEAD"))
            && let Some(ref_rel) = head_contents.trim().strip_prefix("ref:")
        {
            let ref_rel = ref_rel.trim();
            if !ref_rel.is_empty() {
                let common_dir = git_output(&manifest_dir, &["rev-parse", "--git-common-dir"])
                    .filter(|s| !s.is_empty())
                    .map(|raw| resolve_path(&manifest_dir, &raw))
                    .unwrap_or_else(|| git_dir_path.clone());
                emit_rerun_if_exists(&common_dir.join(ref_rel));
            }
        }
    }

    let commit = git_output(&manifest_dir, &["rev-parse", "--short=9", "HEAD"])
        .filter(|s| !s.is_empty() && !s.contains(['\r', '\n']))
        .unwrap_or_else(|| "unknown".to_owned());

    let dirty = if commit == "unknown" {
        false
    } else {
        git_output(
            &manifest_dir,
            &["status", "--porcelain", "--untracked-files=no"],
        )
        .is_some_and(|s| !s.trim().is_empty())
    };

    println!("cargo:rustc-env=LIGHTSMITH_GIT_COMMIT={commit}");
    println!("cargo:rustc-env=LIGHTSMITH_GIT_DIRTY={dirty}");
}

fn git_output(manifest_dir: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    if !manifest_dir.as_os_str().is_empty() {
        cmd.current_dir(manifest_dir);
    }
    let output = cmd.args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn resolve_path(base: &Path, raw: &str) -> PathBuf {
    let path = PathBuf::from(raw);
    if path.is_absolute() || base.as_os_str().is_empty() {
        path
    } else {
        base.join(path)
    }
}

fn emit_rerun_if_exists(path: &Path) {
    if path.exists()
        && let Some(s) = path.to_str()
        && !s.contains(['\r', '\n'])
    {
        println!("cargo:rerun-if-changed={s}");
    }
}
