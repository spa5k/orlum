// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors
//! Gives the Windows executables of this package the Orlum app icon.
#![forbid(unsafe_code)]

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/brand/orlum/app-icon/orlum.ico");
    embed_resource::compile("icon.rc", embed_resource::NONE)
        .manifest_required()
        .expect("embed the application icon");
}
