#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Orlum contributors
#
# Builds ui/macos/build/Orlum.app: the SwiftUI app, the orlumd and orlum helpers, the icon and Info.plist, signed ad hoc.
#
#   ui/macos/tools/bundle.sh           release builds
#   ui/macos/tools/bundle.sh --debug   debug builds of the app and the helpers (faster; the app keeps its snapshot mode)
#
# Re-runnable: the bundle is rebuilt from scratch every time. Any failure stops the script with a message.

set -euo pipefail

die() { echo "bundle.sh: $*" >&2; exit 1; }
step() { echo "==> $*" >&2; }

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"   # ui/macos
root="$(cd "$here/../.." && pwd)"                         # repository root

config=release
case "${1:-}" in
  "") ;;
  --debug) config=debug ;;
  -h|--help) sed -n '5,10p' "${BASH_SOURCE[0]}"; exit 0 ;;
  *) die "unknown option '$1' (use --debug or nothing)" ;;
esac

[[ "$(uname -s)" == "Darwin" ]] || die "this builds a macOS app; run it on a Mac"
for tool in swift sips iconutil codesign plutil; do
  command -v "$tool" >/dev/null || die "'$tool' was not found (install Xcode or the Command Line Tools)"
done
command -v cargo >/dev/null || die "'cargo' was not found (install Rust)"

# The version is the workspace version in the root Cargo.toml.
version="$(awk '
  /^\[workspace\.package\]/ { inside = 1; next }
  /^\[/ { inside = 0 }
  inside && $1 == "version" { gsub(/"/, "", $3); print $3; exit }
' "$root/Cargo.toml")"
[[ -n "$version" ]] || die "no version under [workspace.package] in $root/Cargo.toml"

# --- The app -----------------------------------------------------------------------------------------------------
step "Building the app ($config)"
(cd "$here" && swift build -c "$config" --product Orlum)
swift_bin="$(cd "$here" && swift build -c "$config" --show-bin-path)"
[[ -x "$swift_bin/Orlum" ]] || die "the app was not built at $swift_bin/Orlum"

# --- The helpers -------------------------------------------------------------------------------------------------
step "Building orlumd and orlum ($config)"
cargo_args=(build -p orlumd -p orlum-cli)
[[ "$config" == release ]] && cargo_args+=(--release)
if command -v cargo-gc >/dev/null; then
  (cd "$root" && cargo gc "${cargo_args[@]}")
else
  echo "cargo-gc not found; using plain cargo build" >&2
  (cd "$root" && cargo "${cargo_args[@]}")
fi
target_dir="$(cd "$root" && cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
[[ -n "$target_dir" ]] || die "cargo metadata did not report a target directory"
rust_bin="$target_dir/$config"
for b in orlumd orlum; do
  [[ -x "$rust_bin/$b" ]] || die "$b was not built at $rust_bin/$b"
done

# --- The bundle --------------------------------------------------------------------------------------------------
build="$here/build"
app="$build/Orlum.app"
staging="$build/.Orlum.app.partial"
step "Assembling $app"
rm -rf "$staging"
mkdir -p "$staging/Contents/MacOS" "$staging/Contents/Helpers" "$staging/Contents/Resources"
cp "$swift_bin/Orlum" "$staging/Contents/MacOS/Orlum"
cp "$rust_bin/orlumd" "$staging/Contents/Helpers/orlumd"
cp "$rust_bin/orlum" "$staging/Contents/Helpers/orlum"

# The icon: every iconset size from the brand PNGs; 512 px is made from the 1024 px file.
icons="$root/assets/brand/orlum/app-icon"
iconset="$build/Orlum.iconset"
rm -rf "$iconset"
mkdir -p "$iconset"
put() { # <source px> <name>
  [[ -f "$icons/orlum-$1.png" ]] || die "missing $icons/orlum-$1.png"
  cp "$icons/orlum-$1.png" "$iconset/$2.png"
}
put 16 icon_16x16
put 32 icon_16x16@2x
put 32 icon_32x32
put 64 icon_32x32@2x
put 128 icon_128x128
put 256 icon_128x128@2x
put 256 icon_256x256
put 1024 icon_512x512@2x
sips -z 512 512 "$icons/orlum-1024.png" --out "$iconset/icon_256x256@2x.png" >/dev/null
cp "$iconset/icon_256x256@2x.png" "$iconset/icon_512x512.png"
iconutil -c icns "$iconset" -o "$staging/Contents/Resources/Orlum.icns"
rm -rf "$iconset"

cat > "$staging/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>Orlum</string>
  <key>CFBundleIconFile</key><string>Orlum</string>
  <key>CFBundleIdentifier</key><string>io.github.spa5k.orlum</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Orlum</string>
  <key>CFBundleDisplayName</key><string>Orlum</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>NSHumanReadableCopyright</key><string>Copyright (C) 2026 Orlum contributors. GPL-3.0-or-later.</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticTermination</key><false/>
</dict>
</plist>
PLIST
plutil -lint "$staging/Contents/Info.plist" >/dev/null || die "Info.plist is not valid"

# Ad hoc signing: the helpers first, then the app that seals them.
step "Signing (ad hoc)"
codesign --force --sign - --timestamp=none "$staging/Contents/Helpers/orlumd"
codesign --force --sign - --timestamp=none "$staging/Contents/Helpers/orlum"
codesign --force --sign - --timestamp=none --identifier io.github.spa5k.orlum "$staging"
codesign --verify --strict --deep "$staging" || die "the signature does not verify"

rm -rf "$app"
mv "$staging" "$app"
step "Built $app (version $version, $config)"
