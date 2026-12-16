// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlum skill ...` (openspec change agent-ready): the agent skills built into this binary,
//! so that they always match its version and need no download. No daemon, no device access.

use std::io;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand, ValueEnum};
use orlum_core::{Error, Result};
use serde::Serialize;

use crate::output::Output;

/// A skill: its folder name, one line about it, its `SKILL.md` and the files that names.
struct Skill {
    name: &'static str,
    summary: &'static str,
    text: &'static str,
    references: &'static [(&'static str, &'static str)],
}

impl Skill {
    /// Every file of the skill, as a path inside its folder and its contents.
    fn files(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        std::iter::once(("SKILL.md", self.text)).chain(self.references.iter().copied())
    }
}

static SKILLS: &[Skill] = &[
    Skill {
        name: "orlum",
        summary: "Control lights, profiles and device settings",
        text: include_str!("../../../skills/orlum/SKILL.md"),
        references: &[],
    },
    Skill {
        name: "orlum-add-device",
        summary: "Get a device working that Orlum does not light yet",
        text: include_str!("../../../skills/orlum-add-device/SKILL.md"),
        references: &[
            (
                "references/protocol-packs.md",
                include_str!("../../../docs/protocol-packs.md"),
            ),
            (
                "references/device-support.md",
                include_str!("../../../docs/agents/device-support.md"),
            ),
        ],
    },
];

#[derive(Debug, Args)]
pub(crate) struct SkillArgs {
    #[command(subcommand)]
    pub command: SkillCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum SkillCommand {
    /// List the agent skills built into this version of Orlum.
    List,

    /// Print a skill.
    Show {
        /// Skill name (see `orlum skill list`).
        name: String,
    },

    /// Copy the skills to where your AI agent looks for them.
    Install {
        /// Skill name (default: every skill).
        name: Option<String>,
        /// Your agent: `claude` writes to `~/.claude/skills`, `codex` to `~/.agents/skills`.
        #[arg(long, value_enum)]
        agent: Option<Agent>,
        /// Any other skills folder; each skill gets its own folder in it.
        #[arg(long, value_name = "DIR", conflicts_with = "agent")]
        dir: Option<PathBuf>,
        /// Replace files that are already there and differ.
        #[arg(long)]
        force: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Agent {
    Claude,
    Codex,
}

impl Agent {
    /// The agent's per-user skills folder.
    fn skills_dir(self) -> Result<PathBuf> {
        let home = std::env::home_dir()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| {
                Error::internal("cannot find your user folder")
                    .with_hint("Name the skills folder with `--dir <folder>`.")
            })?;
        Ok(home
            .join(match self {
                Self::Claude => ".claude",
                Self::Codex => ".agents",
            })
            .join("skills"))
    }
}

#[derive(Serialize)]
struct SkillSummary {
    name: &'static str,
    summary: &'static str,
}

#[derive(Serialize)]
struct ListResult {
    skills: Vec<SkillSummary>,
}

#[derive(Serialize)]
struct ShowResult {
    name: &'static str,
    content: &'static str,
}

#[derive(Serialize)]
struct Installed {
    name: &'static str,
    path: String,
    /// `false` when the same version was already there.
    changed: bool,
}

#[derive(Serialize)]
struct InstallResult {
    installed: Vec<Installed>,
}

pub(crate) fn run(args: SkillArgs, out: Output) -> Result<()> {
    match args.command {
        SkillCommand::List => {
            let result = ListResult {
                skills: SKILLS
                    .iter()
                    .map(|s| SkillSummary {
                        name: s.name,
                        summary: s.summary,
                    })
                    .collect(),
            };
            out.emit(&result, &[], || {
                let width = SKILLS.iter().map(|s| s.name.len()).max().unwrap_or(0);
                for s in &result.skills {
                    println!("{:<width$}  {}", s.name, s.summary);
                }
            });
        }
        SkillCommand::Show { name } => {
            let skill = find(&name)?;
            let result = ShowResult {
                name: skill.name,
                content: skill.text,
            };
            out.emit(&result, &[], || {
                print!("{}", result.content);
            });
        }
        SkillCommand::Install {
            name,
            agent,
            dir,
            force,
        } => {
            let root = match (dir, agent) {
                (Some(dir), _) => dir,
                (None, Some(agent)) => agent.skills_dir()?,
                (None, None) => {
                    return Err(Error::usage("say which agent the skills are for").with_hint(
                        "Use `--agent claude`, `--agent codex`, or `--dir <skills folder>` for another agent.",
                    ));
                }
            };
            let skills: Vec<&Skill> = match name {
                Some(name) => vec![find(&name)?],
                None => SKILLS.iter().collect(),
            };
            let result = InstallResult {
                installed: install(&skills, &root, force)?,
            };
            out.emit(&result, &[], || {
                for s in &result.installed {
                    let verb = if s.changed {
                        "Installed"
                    } else {
                        "Up to date:"
                    };
                    println!("{verb} {}", s.path);
                }
                println!("Start a new agent session to use them.");
            });
        }
    }
    Ok(())
}

fn find(name: &str) -> Result<&'static Skill> {
    SKILLS.iter().find(|s| s.name == name).ok_or_else(|| {
        let names: Vec<&str> = SKILLS.iter().map(|s| s.name).collect();
        Error::not_found(format!("no skill named '{name}'"))
            .with_hint(format!("Skills: {}.", names.join(", ")))
    })
}

/// Write `skills` below `root`. Without `force`, a file that differs stops everything before
/// the first write, so nothing is left half replaced.
fn install(skills: &[&'static Skill], root: &Path, force: bool) -> Result<Vec<Installed>> {
    let mut plan = Vec::new();
    for skill in skills {
        let dir = root.join(skill.name);
        let mut todo = Vec::new();
        for (file, text) in skill.files() {
            let path = dir.join(file);
            match std::fs::read(&path) {
                Ok(old) if old == text.as_bytes() => {}
                Ok(_) if !force => {
                    return Err(Error::already_exists(format!(
                        "{} is there already and differs",
                        path.display()
                    ))
                    .with_hint(
                        "It is another version, or someone changed it. Add `--force` to replace it.",
                    ));
                }
                Ok(_) => todo.push((path, text)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => todo.push((path, text)),
                Err(e) => return Err(io_error("read", &path, e)),
            }
        }
        plan.push((skill.name, dir, todo));
    }
    let mut installed = Vec::new();
    for (name, dir, todo) in plan {
        for (path, text) in &todo {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| io_error("create", parent, e))?;
            }
            std::fs::write(path, text).map_err(|e| io_error("write", path, e))?;
        }
        installed.push(Installed {
            name,
            path: dir.display().to_string(),
            changed: !todo.is_empty(),
        });
    }
    Ok(installed)
}

fn io_error(verb: &str, path: &Path, e: io::Error) -> Error {
    let message = format!("cannot {verb} {}", path.display());
    if e.kind() == io::ErrorKind::PermissionDenied {
        Error::permission_denied(message).with_source(e)
    } else {
        Error::internal(message).with_source(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orlum_core::ErrorCode;

    /// Agents read `name` and `description` from the front matter, and the name must be the
    /// folder's.
    #[test]
    fn every_skill_has_valid_front_matter() {
        for s in SKILLS {
            let text = s.text.replace("\r\n", "\n");
            let head = text
                .strip_prefix("---\n")
                .and_then(|t| t.split_once("\n---\n"))
                .map(|(head, _)| head)
                .expect("front matter");
            assert!(
                head.lines().any(|l| l == format!("name: {}", s.name)),
                "{}",
                s.name
            );
            let description = head
                .lines()
                .find_map(|l| l.strip_prefix("description: "))
                .expect("description");
            assert!(description.len() <= 1024, "{}: too long", s.name);
        }
    }

    /// Every `references/...` file a skill names is installed with it.
    #[test]
    fn named_references_are_shipped() {
        for s in SKILLS {
            for part in s.text.split("references/").skip(1) {
                let file: String = part
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
                    .collect();
                let file = format!("references/{}", file.trim_end_matches('.'));
                assert!(s.files().any(|(f, _)| f == file), "{} names {file}", s.name);
            }
        }
    }

    #[test]
    fn install_keeps_changed_files_unless_forced() {
        let root = std::env::temp_dir().join(format!("orlum-skill-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let all: Vec<&'static Skill> = SKILLS.iter().collect();

        let first = install(&all, &root, false).expect("install");
        assert!(first.iter().all(|s| s.changed));
        let again = install(&all, &root, false).expect("again");
        assert!(again.iter().all(|s| !s.changed));

        let mine = root.join("orlum").join("SKILL.md");
        std::fs::write(&mine, "mine").expect("write");
        let err = install(&all, &root, false).err().expect("differs");
        assert_eq!(err.code(), ErrorCode::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&mine).expect("read"), "mine");
        install(&all, &root, true).expect("force");
        assert_ne!(std::fs::read_to_string(&mine).expect("read"), "mine");
        std::fs::remove_dir_all(&root).ok();
    }
}
