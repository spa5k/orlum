// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlum pack check|show` and `pack list --built-in`, also as the older `orlum dev pack`:
//! validate protocol pack files and run their `[[example]]` vectors (openspec change
//! add-broad-device-support, design D3). Pure file processing: no daemon, no device access.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use orlum_core::{Error, ErrorCode, Result};
use orlum_drivers::hid::pack::{self, PackProblem};
use orlum_proto::types::Warning;
use serde::Serialize;

use crate::output::{Output, SCHEMA_VERSION};

/// Default pack folder, relative to a repository checkout.
const DEFAULT_DIR: &str = "assets/protocols";

#[derive(Debug, Args)]
pub(crate) struct PackArgs {
    #[command(subcommand)]
    pub command: PackCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum PackCommand {
    /// Validate protocol pack files and check their example vectors.
    Check {
        /// A pack file, or a folder searched for `*.toml` (default: `assets/protocols` in
        /// this checkout).
        path: Option<PathBuf>,
    },

    /// List the protocol packs built into this version of Orlum.
    List,

    /// Print a built-in protocol pack, as a starting point for one that speaks the same
    /// protocol.
    Show {
        /// Pack id (the driver name).
        id: String,
    },
}

/// One problem: `{file, field?, message}`.
#[derive(Debug, Serialize)]
struct Problem {
    file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<String>,
    message: String,
}

impl From<PackProblem> for Problem {
    fn from(p: PackProblem) -> Self {
        Self {
            file: p.file,
            field: p.field,
            message: p.message,
        }
    }
}

impl Problem {
    fn line(&self) -> String {
        match &self.field {
            Some(field) => format!("{}: {field}: {}", self.file, self.message),
            None => format!("{}: {}", self.file, self.message),
        }
    }
}

#[derive(Serialize)]
struct PackSummary {
    id: String,
    file: String,
    status: &'static str,
    devices: usize,
    examples: usize,
}

#[derive(Serialize)]
struct CheckResult {
    path: String,
    packs: Vec<PackSummary>,
}

#[derive(Serialize)]
struct BuiltIn {
    id: &'static str,
    name: &'static str,
    vendor: &'static str,
    status: &'static str,
    /// `vid:pid` of every device, in hex.
    devices: Vec<String>,
}

#[derive(Serialize)]
struct ListResult {
    packs: Vec<BuiltIn>,
}

#[derive(Serialize)]
struct ShowResult {
    id: String,
    content: &'static str,
}

fn built_in() -> ListResult {
    ListResult {
        packs: pack::embedded()
            .iter()
            .map(|p| BuiltIn {
                id: &p.id,
                name: &p.name,
                vendor: &p.vendor,
                status: p.status.as_str(),
                devices: p
                    .devices
                    .iter()
                    .map(|d| format!("{:04x}:{:04x}", d.vid, d.pid))
                    .collect(),
            })
            .collect(),
    }
}

/// The text of a built-in pack.
fn built_in_text(id: &str) -> Result<&'static str> {
    let source = pack::embedded().iter().find(|p| p.id == id);
    source
        .and_then(|p| {
            pack::embedded_sources()
                .iter()
                .find(|(path, _)| *path == p.source)
        })
        .map(|(_, text)| *text)
        .ok_or_else(|| {
            Error::not_found(format!("no built-in protocol pack '{id}'"))
                .with_hint("Run `orlum pack list --built-in` to see them.")
        })
}

/// Run a `dev pack` subcommand.
pub(crate) fn run(args: PackArgs, out: &Output) -> Result<()> {
    match args.command {
        PackCommand::Check { path } => {
            let path = pack_path(path)?;
            let files = pack_files(&path)?;
            let (packs, problems) = check(&files);
            finish_check(out, &problems);
            let result = CheckResult {
                path: display(&path),
                packs,
            };
            let warnings: Vec<Warning> = if result.packs.is_empty() {
                vec![Warning {
                    code: "no_packs".to_owned(),
                    message: format!("no protocol pack files under {}", result.path),
                    hint: None,
                }]
            } else {
                Vec::new()
            };
            out.emit(&result, &warnings, || {
                let mut stdout = io::stdout().lock();
                for p in &result.packs {
                    let _ = writeln!(
                        stdout,
                        "{}  {}  {} device(s)  {} example(s)  {}",
                        p.id, p.status, p.devices, p.examples, p.file
                    );
                }
                let _ = writeln!(stdout, "{} pack(s) ok", result.packs.len());
            });
            Ok(())
        }
        PackCommand::List => {
            let result = built_in();
            out.emit(&result, &[], || {
                let width = result.packs.iter().map(|p| p.id.len()).max().unwrap_or(0);
                for p in &result.packs {
                    println!(
                        "{:<width$}  {:<12}  {:>3} device(s)  {}",
                        p.id,
                        p.status,
                        p.devices.len(),
                        p.name
                    );
                }
            });
            Ok(())
        }
        PackCommand::Show { id } => {
            let content = built_in_text(&id)?;
            let result = ShowResult { id, content };
            out.emit(&result, &[], || {
                print!("{content}");
            });
            Ok(())
        }
    }
}

/// Validate each file, reject duplicate ids and run the examples. Returns the clean packs and
/// every problem found.
fn check(files: &[PathBuf]) -> (Vec<PackSummary>, Vec<Problem>) {
    let mut problems = Vec::new();
    let mut packs = Vec::new();
    let mut ids: BTreeMap<String, String> = BTreeMap::new();
    for file in files {
        let label = display(file);
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(e) => {
                problems.push(Problem {
                    file: label,
                    field: None,
                    message: format!("cannot read the file: {e}"),
                });
                continue;
            }
        };
        let p = match pack::parse(&label, &text, false) {
            Ok(p) => p,
            Err(problem) => {
                problems.push(problem.into());
                continue;
            }
        };
        if let Some(first) = ids.get(&p.id) {
            problems.push(Problem {
                file: label,
                field: Some("id".to_owned()),
                message: format!("pack id '{}' is also used by {first}", p.id),
            });
            continue;
        }
        ids.insert(p.id.clone(), label.clone());
        let failed = pack::check_examples(&p);
        if failed.is_empty() {
            packs.push(PackSummary {
                id: p.id.clone(),
                file: label,
                status: p.status.as_str(),
                devices: p.devices.len(),
                examples: p.examples.len(),
            });
        } else {
            problems.extend(failed.into_iter().map(Problem::from));
        }
    }
    (packs, problems)
}

/// Print the problems and exit 2 (`invalid_params`) when there are any. With `--json` the
/// failure envelope carries them in `error.problems`.
fn finish_check(out: &Output, problems: &[Problem]) {
    if problems.is_empty() {
        return;
    }
    let n = problems.len();
    let message = format!(
        "the protocol packs have {n} problem{}",
        if n == 1 { "" } else { "s" }
    );
    let hint = "Fix each listed problem; see docs/protocol-packs.md for the format.";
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
        }
        let env = Envelope {
            schema: SCHEMA_VERSION,
            ok: false,
            error: Body {
                code: ErrorCode::InvalidParams,
                message: &message,
                hint,
                problems,
            },
        };
        if let Ok(line) = serde_json::to_string(&env) {
            let _ = writeln!(stderr, "{line}");
        }
    } else {
        for p in problems {
            let _ = writeln!(stderr, "problem: {}", p.line());
        }
        let _ = writeln!(stderr, "error: {message}");
        let _ = writeln!(stderr, "hint: {hint}");
    }
    let _ = stderr.flush();
    drop(stderr);
    let _ = io::stdout().flush();
    std::process::exit(2);
}

/// The file or folder to check: the argument, or `assets/protocols` in this directory or the
/// nearest parent that has one.
fn pack_path(arg: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(path) = arg {
        if !path.exists() {
            return Err(
                Error::not_found(format!("{} does not exist", path.display()))
                    .with_hint("Pass a protocol pack file or a folder of them."),
            );
        }
        return Ok(path);
    }
    let cwd = std::env::current_dir()
        .map_err(|e| Error::internal("cannot read the current folder").with_source(e))?;
    for base in cwd.ancestors() {
        let candidate = base.join(DEFAULT_DIR);
        if candidate.is_dir() {
            return Ok(candidate);
        }
    }
    Err(
        Error::not_found("no assets/protocols folder in this directory or its parents")
            .with_hint("Run from an Orlum checkout, or pass a pack file or folder."),
    )
}

/// The pack files to check: the file itself, or every `*.toml` under the folder, sorted.
fn pack_files(path: &Path) -> Result<Vec<PathBuf>> {
    if path.is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    let mut files = Vec::new();
    let mut dirs = vec![path.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|e| {
            Error::internal(format!("cannot read {}", dir.display())).with_source(e)
        })?;
        for entry in entries {
            let entry = entry.map_err(|e| {
                Error::internal(format!("cannot read {}", dir.display())).with_source(e)
            })?;
            let p = entry.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
            {
                files.push(p);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// A path for messages, with forward slashes.
fn display(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_packs() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/protocols")
    }

    #[test]
    fn repository_packs_check_clean() {
        let files = pack_files(&repo_packs()).expect("list packs");
        let (packs, problems) = check(&files);
        assert!(
            problems.is_empty(),
            "{:?}",
            problems.iter().map(Problem::line).collect::<Vec<_>>()
        );
        assert_eq!(packs.len(), files.len());
        assert!(packs.iter().all(|p| p.devices > 0));
    }

    #[test]
    fn built_in_packs_can_be_listed_and_shown() {
        let list = built_in();
        assert_eq!(list.packs.len(), pack::embedded_sources().len());
        for p in &list.packs {
            let text = built_in_text(p.id).expect("text");
            assert!(text.contains(&format!("\"{}\"", p.id)), "{}", p.id);
        }
        assert!(built_in_text("nope").is_err());
    }

    #[test]
    fn bad_and_duplicate_files_are_problems() {
        let dir = std::env::temp_dir().join(format!("orlum-dev-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let good = repo_packs().join("nzxt/nzxt_hue2.toml");
        std::fs::copy(&good, dir.join("a.toml")).expect("copy");
        std::fs::copy(&good, dir.join("b.toml")).expect("copy");
        std::fs::write(dir.join("c.toml"), "schema = 1\nbogus = true\n").expect("write");
        std::fs::write(dir.join("notes.txt"), "ignored").expect("write");
        let files = pack_files(&dir).expect("list");
        assert_eq!(files.len(), 3);
        let (packs, problems) = check(&files);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(packs.len(), 1);
        assert_eq!(
            problems.len(),
            2,
            "{:?}",
            problems.iter().map(Problem::line).collect::<Vec<_>>()
        );
        assert!(problems[0].file.ends_with("b.toml"));
        assert_eq!(problems[0].field.as_deref(), Some("id"));
        assert!(problems[1].file.ends_with("c.toml"));
    }
}
