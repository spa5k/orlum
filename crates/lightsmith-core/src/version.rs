// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Lightsmith contributors
//! Build-time package and git version metadata.

use std::sync::LazyLock;

/// Semantic version from `Cargo.toml` (`CARGO_PKG_VERSION`).
pub const PKG_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Short git commit hash embedded at build time, or `"unknown"` when unavailable.
pub const GIT_COMMIT: &str = env!("LIGHTSMITH_GIT_COMMIT");

/// Whether tracked files in the git working tree had uncommitted changes at build time.
pub const GIT_DIRTY: bool = matches!(env!("LIGHTSMITH_GIT_DIRTY").as_bytes(), b"true");

/// Human-facing version string, e.g. `0.1.0 (abc123def)`, `0.1.0 (abc123def-dirty)`,
/// or `0.1.0 (unknown)`.
pub static VERSION_STRING: LazyLock<String> =
    LazyLock::new(|| format_version(PKG_VERSION, GIT_COMMIT, GIT_DIRTY));

/// Format a human-facing version string from semver, git short commit, and dirty flag.
///
/// When `commit` is empty or `"unknown"`, the dirty flag is ignored so `"unknown-dirty"` is
/// never produced.
pub fn format_version(semver: &str, commit: &str, dirty: bool) -> String {
    let commit = commit.trim();
    if commit.is_empty() || commit == "unknown" {
        format!("{semver} (unknown)")
    } else if dirty {
        format!("{semver} ({commit}-dirty)")
    } else {
        format!("{semver} ({commit})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_version_cases() {
        assert_eq!(
            format_version("0.1.0", "abc123def", false),
            "0.1.0 (abc123def)"
        );
        assert_eq!(
            format_version("0.1.0", "abc123def", true),
            "0.1.0 (abc123def-dirty)"
        );
        assert_eq!(format_version("0.1.0", "unknown", false), "0.1.0 (unknown)");
        assert_eq!(format_version("0.1.0", "unknown", true), "0.1.0 (unknown)");
    }
}
