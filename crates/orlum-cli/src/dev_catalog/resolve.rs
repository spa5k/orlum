// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Reference resolver (design D4, D9): the entry a live device resolves to, and the
//! fallback chain a UI walks when an image is missing. UI resolvers are tested against it.

use std::path::{Path, PathBuf};

use orlum_core::{Error, Result};
use serde::Serialize;

use super::Report;
use super::check::{CATEGORIES, is_hex4};
use super::entry::Entry;
use super::load::{self, Catalog};

/// What the daemon reports about a device.
#[derive(Debug)]
pub(super) struct Query {
    pub bus: String,
    pub vid: String,
    pub pid: String,
    pub model: Option<String>,
    pub kind: Option<String>,
}

/// Result of `dev catalog resolve`.
#[derive(Debug, Serialize)]
pub(super) struct Resolution {
    /// The chosen entry id.
    pub entry: String,
    /// `model` (bus+vid+pid+model), `vid_pid` (bus+vid+pid), `kind` (category by kind) or
    /// `other` (`categories/other`).
    pub matched_by: &'static str,
    /// Folder the chosen entry came from (a pack or the built-in catalog).
    pub root: String,
    pub display_name: String,
    /// Entries a UI falls back through, in order, starting with the chosen one.
    pub chain: Vec<ChainStep>,
}

#[derive(Debug, Serialize)]
pub(super) struct ChainStep {
    pub entry: String,
    pub root: String,
    /// `entry`, `inherits`, `category` or `other`.
    pub reason: &'static str,
}

/// Resolve `query` across the packs (highest priority first) and then the catalog.
pub(super) fn resolve(dir: &Path, packs: &[PathBuf], q: &Query) -> Result<Resolution> {
    let vid = q.vid.trim().to_ascii_lowercase();
    let pid = q.pid.trim().to_ascii_lowercase();
    if !is_hex4(&vid) || !is_hex4(&pid) {
        return Err(Error::usage("--vid and --pid are 4 hex digits (e.g. 0db0)"));
    }
    let model = q
        .model
        .as_deref()
        .map(|m| m.trim().to_lowercase())
        .filter(|m| !m.is_empty());

    let mut roots: Vec<Catalog> = Vec::new();
    for p in packs
        .iter()
        .map(PathBuf::as_path)
        .chain(std::iter::once(dir))
    {
        let mut scratch = Report::default();
        match load::load(p, &mut scratch) {
            Ok(c) => roots.push(c),
            // A pack that cannot be read is skipped, never an error (design D9).
            Err(e) if p != dir => {
                tracing::warn!(pack = %p.display(), error = %e, "skipping unreadable asset pack");
            }
            Err(e) => return Err(e),
        }
    }

    let entries = |c: &'_ Catalog| -> Vec<(String, Entry)> {
        c.entries
            .iter()
            .filter_map(|(id, l)| l.entry.clone().map(|e| (id.clone(), e)))
            .collect()
    };

    // 1. Most specific match key, then root priority.
    let mut chosen: Option<(usize, String, &'static str)> = None;
    'levels: for (level, with_model) in [("model", true), ("vid_pid", false)] {
        if with_model && model.is_none() {
            continue;
        }
        for (ri, root) in roots.iter().enumerate() {
            for (id, e) in entries(root) {
                let hit = e.matches.iter().any(|m| {
                    m.bus == q.bus
                        && m.vid.eq_ignore_ascii_case(&vid)
                        && m.pid.eq_ignore_ascii_case(&pid)
                        && match (&m.model, with_model) {
                            (Some(mm), true) => Some(mm.trim().to_lowercase()) == model,
                            (None, false) => true,
                            _ => false,
                        }
                });
                if hit {
                    chosen = Some((ri, id, level));
                    break 'levels;
                }
            }
        }
    }

    let find = |id: &str| -> Option<usize> { roots.iter().position(|r| r.get(id).is_some()) };
    let root_name = |ri: usize| roots[ri].root.display().to_string().replace('\\', "/");

    let mut chain: Vec<ChainStep> = Vec::new();
    let push = |chain: &mut Vec<ChainStep>, ri: usize, id: &str, reason: &'static str| {
        if !chain.iter().any(|s| s.entry == id) {
            chain.push(ChainStep {
                entry: id.to_owned(),
                root: root_name(ri),
                reason,
            });
        }
    };

    let mut category_kind = q.kind.clone();
    if let Some((ri, id, _)) = &chosen {
        push(&mut chain, *ri, id, "entry");
        let e = roots[*ri].get(id).expect("chosen entry is loaded");
        if let Some(t) = &e.inherits
            && let Some(ti) = find(t)
        {
            push(&mut chain, ti, t, "inherits");
        }
        // The daemon's kind wins; the entry's kind is used when the daemon has none.
        if category_kind.is_none() {
            category_kind = Some(e.kind.clone());
        }
    }
    if let Some(kind) = &category_kind {
        let id = format!("{CATEGORIES}/{kind}");
        if let Some(ri) = find(&id) {
            push(&mut chain, ri, &id, "category");
        }
    }
    let other = format!("{CATEGORIES}/other");
    match find(&other) {
        Some(ri) => push(&mut chain, ri, &other, "other"),
        None => {
            return Err(
                Error::not_found(format!("{} has no {other} entry", dir.display()))
                    .with_hint("Run `orlum dev catalog check` on the catalog."),
            );
        }
    }

    let first = &chain[0];
    let matched_by = match (&chosen, first.reason) {
        (Some((_, _, level)), _) => level,
        (None, "category") => "kind",
        _ => "other",
    };
    let ri = match &chosen {
        Some((ri, _, _)) => *ri,
        None => find(&first.entry).unwrap_or(0),
    };
    let display_name = roots[ri]
        .get(&first.entry)
        .map_or_default(|e| e.display_name.clone());
    Ok(Resolution {
        entry: first.entry.clone(),
        matched_by,
        root: first.root.clone(),
        display_name,
        chain,
    })
}

/// Human output.
pub(super) fn render(r: &Resolution) {
    println!(
        "{} ({}) matched by {}",
        r.entry, r.display_name, r.matched_by
    );
    println!("from {}", r.root);
    println!("fallback chain:");
    for (i, s) in r.chain.iter().enumerate() {
        println!("  {}. {} [{}] {}", i + 1, s.entry, s.reason, s.root);
    }
}
