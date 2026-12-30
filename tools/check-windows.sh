#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Orlum contributors
#
# Lints the whole workspace for Windows from a Mac or Linux machine, so that a change made there
# does not break the Windows build unseen:
#
#   tools/check-windows.sh              clippy, all targets, warnings are errors
#   tools/check-windows.sh -p orlumd    extra arguments go to `cargo clippy`
#
# It type-checks only. Nothing is linked and no test runs; the `windows` CI job does that.
#
# Two dependencies compile C or a resource file in their build scripts and need the Windows SDK
# for that. A type-check does not use what they produce, so this script gives them stand-ins
# that write an empty output file. The stand-ins are set for the Windows target only.

set -euo pipefail

target=x86_64-pc-windows-msvc
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if ! rustup target list --installed 2>/dev/null | grep -qx "$target"; then
  echo "check-windows.sh: run \`rustup target add $target\` first" >&2
  exit 1
fi

fake="$(mktemp -d "${TMPDIR:-/tmp}/orlum-check-windows.XXXXXX")"
trap 'rm -rf -- "$fake"' EXIT
mkdir "$fake/cc" "$fake/rc"

# Stands in for the C compiler and the archiver: creates the file named as output.
cat > "$fake/cc/tool" <<'EOF'
#!/bin/sh
out=""; prev=""
for a in "$@"; do
  case "$a" in
    -out:*|/out:*|-OUT:*|/OUT:*) out="${a#*:}" ;;
    *.lib|*.a) [ -z "$out" ] && out="$a" ;;
  esac
  [ "$prev" = "-o" ] && out="$a"
  prev="$a"
done
[ -n "$out" ] && : > "$out"
exit 0
EOF

# Stands in for the resource compiler (the icon of the executables).
cat > "$fake/rc/llvm-rc" <<'EOF'
#!/bin/sh
out=""; prev=""
for a in "$@"; do
  case "$prev" in /fo|-fo|/FO|-FO) out="$a" ;; esac
  prev="$a"
done
[ -n "$out" ] && : > "$out"
exit 0
EOF
chmod +x "$fake/cc/tool" "$fake/rc/llvm-rc"

# Only the resource compiler goes on PATH. A stand-in `cc` there would also be used to link the
# build scripts for this machine, and break them.
cd "$root"
PATH="$fake/rc:$PATH" \
CC_x86_64_pc_windows_msvc="$fake/cc/tool" \
CXX_x86_64_pc_windows_msvc="$fake/cc/tool" \
AR_x86_64_pc_windows_msvc="$fake/cc/tool" \
  cargo clippy --workspace --all-targets --target "$target" --target-dir "$root/target/check-windows" "$@" -- -D warnings
