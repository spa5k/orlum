// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! `orlum-bridge.exe`: starts `orlum.exe bridge run` (next to this file) without a
//! console window and waits for it (add-sdk-bridges D7). The per-user Run value names this
//! launcher. Extra arguments are passed on.
#![windows_subsystem = "windows"]
#![forbid(unsafe_code)]

use std::process::{Command, ExitCode, Stdio};

/// `CREATE_NO_WINDOW`: the console program runs without a console window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn main() -> ExitCode {
    let Ok(exe) = std::env::current_exe() else {
        return ExitCode::from(1);
    };
    let cli = exe.with_file_name(if cfg!(windows) { "orlum.exe" } else { "orlum" });
    let mut cmd = Command::new(cli);
    cmd.args(["bridge", "run"])
        .args(std::env::args_os().skip(1))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.status() {
        Ok(status) => ExitCode::from(u8::try_from(status.code().unwrap_or(1)).unwrap_or(1)),
        Err(_) => ExitCode::from(1),
    }
}
