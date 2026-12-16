// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlum dev catalog check|index|resolve`: hidden developer tools for the device
//! catalog in `assets/devices/` and for asset packs (openspec change
//! add-device-catalog-assets, design D8). Pure file processing: no daemon, no Windows-only
//! code.

mod art;
mod check;
mod entry;
mod index;
mod load;
mod resolve;

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use orlum_core::{Error, ErrorCode, Result};
use orlum_proto::types::Warning;
use serde::Serialize;

use crate::output::{Output, SCHEMA_VERSION};

/// Default catalog folder, relative to a repository checkout.
const DEFAULT_DIR: &str = "assets/devices";

#[derive(Debug, Args)]
pub(crate) struct CatalogArgs {
    #[command(subcommand)]
    pub command: CatalogCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum CatalogCommand {
    /// Validate every entry, file and rule of a catalog or asset pack.
    Check {
        /// Catalog or pack folder (default: `assets/devices` in this checkout).
        dir: Option<PathBuf>,
    },
    /// Generate `catalog.index.json` and `ATTRIBUTION.md` (after a clean check).
    Index {
        /// Catalog or pack folder (default: `assets/devices` in this checkout).
        dir: Option<PathBuf>,
        /// Do not write; fail if the files on disk are missing or stale.
        #[arg(long)]
        check: bool,
    },
    /// Show which entry a device resolves to, and its fallback chain.
    Resolve {
        /// Bus name (`hid`, `net`, `os`, `virtual`, ...).
        #[arg(long)]
        bus: String,
        /// USB vendor id, 4 hex digits.
        #[arg(long)]
        vid: String,
        /// USB product id, 4 hex digits.
        #[arg(long)]
        pid: String,
        /// The device record's `model` string, if it has one.
        #[arg(long)]
        model: Option<String>,
        /// The device kind the daemon reports.
        #[arg(long)]
        kind: Option<String>,
        /// Built-in catalog folder (default: `assets/devices` in this checkout).
        #[arg(long, value_name = "DIR")]
        dir: Option<PathBuf>,
        /// Asset pack folder searched before the catalog, highest priority first
        /// (repeatable).
        #[arg(long = "pack", value_name = "DIR")]
        packs: Vec<PathBuf>,
    },
}

/// One problem (or warning) found in a catalog: `{entry, file?, field?, rule, message}`.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Problem {
    pub entry: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    pub rule: &'static str,
    pub message: String,
}

impl Problem {
    fn line(&self) -> String {
        let mut at = self.entry.clone();
        if let Some(file) = &self.file {
            at.push_str(" (");
            at.push_str(file);
            at.push(')');
        }
        if let Some(field) = &self.field {
            at.push(' ');
            at.push_str(field);
        }
        format!("{at}: {} [{}]", self.message, self.rule)
    }
}

/// Problems (fail) and warnings (pass) collected during one run.
#[derive(Debug, Default)]
pub(crate) struct Report {
    pub problems: Vec<Problem>,
    pub warnings: Vec<Problem>,
}

impl Report {
    pub(crate) fn problem(
        &mut self,
        entry: &str,
        file: Option<&str>,
        field: Option<&str>,
        rule: &'static str,
        message: impl Into<String>,
    ) {
        self.problems.push(Problem {
            entry: entry.to_owned(),
            file: file.map(str::to_owned),
            field: field.map(str::to_owned),
            rule,
            message: message.into(),
        });
    }

    pub(crate) fn warn(
        &mut self,
        entry: &str,
        file: Option<&str>,
        field: Option<&str>,
        rule: &'static str,
        message: impl Into<String>,
    ) {
        self.warnings.push(Problem {
            entry: entry.to_owned(),
            file: file.map(str::to_owned),
            field: field.map(str::to_owned),
            rule,
            message: message.into(),
        });
    }

    fn warning_list(&self) -> Vec<Warning> {
        self.warnings
            .iter()
            .map(|w| Warning {
                code: w.rule.to_owned(),
                message: w.line(),
                hint: None,
            })
            .collect()
    }
}

#[derive(Serialize)]
struct CheckResult {
    dir: String,
    pack: bool,
    entries: usize,
    files: usize,
}

#[derive(Serialize)]
struct IndexResult {
    dir: String,
    written: Vec<String>,
    unchanged: Vec<String>,
}

/// Run a `dev catalog` subcommand.
pub(crate) fn run(args: CatalogArgs, out: &Output) -> Result<()> {
    match args.command {
        CatalogCommand::Check { dir } => {
            let dir = catalog_dir(dir)?;
            let mut report = Report::default();
            let catalog = load::load(&dir, &mut report)?;
            check::check(&catalog, &mut report);
            finish_check(out, &report)?;
            let result = CheckResult {
                dir: display(&dir),
                pack: catalog.pack.is_some(),
                entries: catalog.entries.len(),
                files: catalog.files.len(),
            };
            out.emit(&result, &report.warning_list(), || {
                println!(
                    "catalog ok: {} entries, {} files ({} warnings)",
                    result.entries,
                    result.files,
                    report.warnings.len()
                );
            });
            Ok(())
        }
        CatalogCommand::Index { dir, check } => {
            let dir = catalog_dir(dir)?;
            let mut report = Report::default();
            let catalog = load::load(&dir, &mut report)?;
            check::check(&catalog, &mut report);
            finish_check(out, &report)?;
            let files = index::generate(&catalog)?;
            let mut written = Vec::new();
            let mut unchanged = Vec::new();
            let mut stale = Report::default();
            for (name, content) in &files {
                let path = dir.join(name);
                let current = std::fs::read_to_string(&path).ok();
                let same = current.as_deref().map(|c| c.replace('\r', "")) == Some(content.clone());
                if same {
                    unchanged.push((*name).to_owned());
                } else if check {
                    let why = if current.is_some() {
                        "is stale; run `orlum dev catalog index` and commit the result"
                    } else {
                        "is missing; run `orlum dev catalog index` and commit the result"
                    };
                    stale.problem("(catalog)", Some(name), None, "index_stale", why);
                } else {
                    std::fs::write(&path, content).map_err(|e| {
                        Error::internal(format!("cannot write {}", path.display())).with_source(e)
                    })?;
                    written.push((*name).to_owned());
                }
            }
            stale.warnings = report.warnings;
            finish_check(out, &stale)?;
            let result = IndexResult {
                dir: display(&dir),
                written,
                unchanged,
            };
            out.emit(&result, &stale.warning_list(), || {
                for f in &result.written {
                    println!("wrote {f}");
                }
                for f in &result.unchanged {
                    println!("{f} is up to date");
                }
            });
            Ok(())
        }
        CatalogCommand::Resolve {
            bus,
            vid,
            pid,
            model,
            kind,
            dir,
            packs,
        } => {
            let dir = catalog_dir(dir)?;
            let query = resolve::Query {
                bus,
                vid,
                pid,
                model,
                kind,
            };
            let result = resolve::resolve(&dir, &packs, &query)?;
            out.emit(&result, &[], || resolve::render(&result));
            Ok(())
        }
    }
}

/// Print the problems and exit 2 (`invalid_params`) when there are any. With `--json` the
/// failure envelope carries them in `error.problems`.
fn finish_check(out: &Output, report: &Report) -> Result<()> {
    if report.problems.is_empty() {
        return Ok(());
    }
    let n = report.problems.len();
    let message = format!(
        "the catalog has {n} problem{}",
        if n == 1 { "" } else { "s" }
    );
    let hint = "Fix each listed problem; see docs/assets.md for the rules.";
    let mut stderr = io::stderr().lock();
    if out.json {
        #[derive(Serialize)]
        struct Body<'a> {
            code: ErrorCode,
            message: &'a str,
            hint: &'a str,
            problems: &'a [Problem],
        }
        #[derive(Serialize)]
        struct Envelope<'a> {
            schema: &'static str,
            ok: bool,
            error: Body<'a>,
            #[serde(skip_serializing_if = "<[Warning]>::is_empty")]
            warnings: &'a [Warning],
        }
        let warnings = report.warning_list();
        let env = Envelope {
            schema: SCHEMA_VERSION,
            ok: false,
            error: Body {
                code: ErrorCode::InvalidParams,
                message: &message,
                hint,
                problems: &report.problems,
            },
            warnings: &warnings,
        };
        if let Ok(line) = serde_json::to_string(&env) {
            let _ = writeln!(stderr, "{line}");
        }
    } else {
        for p in &report.problems {
            let _ = writeln!(stderr, "problem: {}", p.line());
        }
        for w in &report.warnings {
            let _ = writeln!(stderr, "warning: {}", w.line());
        }
        let _ = writeln!(stderr, "error: {message}");
        let _ = writeln!(stderr, "hint: {hint}");
    }
    let _ = stderr.flush();
    drop(stderr);
    let _ = io::stdout().flush();
    std::process::exit(2);
}

/// The folder to work on: the argument, or `assets/devices` in this directory or the
/// nearest parent that has one.
fn catalog_dir(arg: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(dir) = arg {
        if !dir.is_dir() {
            return Err(
                Error::not_found(format!("{} is not a folder", dir.display()))
                    .with_hint("Pass a catalog or asset pack folder."),
            );
        }
        return Ok(dir);
    }
    let cwd = std::env::current_dir()
        .map_err(|e| Error::internal("cannot read the current folder").with_source(e))?;
    for base in cwd.ancestors() {
        let candidate = base.join(DEFAULT_DIR);
        if candidate.join("catalog.schema.json").is_file() {
            return Ok(candidate);
        }
    }
    Err(
        Error::not_found("no assets/devices folder in this directory or its parents")
            .with_hint("Run from an Orlum checkout, or pass the catalog folder."),
    )
}

/// A path for messages, with forward slashes.
fn display(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}
