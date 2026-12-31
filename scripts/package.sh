#!/bin/bash
# Builds the editor for one system and packs it into dist/. Usage: scripts/package.sh <target>
# The names of the program are here, in `src/folders.rs` and in the manifests.
set -euo pipefail
cd "$(dirname "$0")/.."
target=$1
name=eclipsu
version=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)

# The packages would otherwise contain the paths of the computer that built them.
flags="--remap-path-prefix=$(rustc --print sysroot)=rust --remap-path-prefix=$PWD=. --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo"
case $target in
    # Without this, Windows needs a separate download from Microsoft.
    *-msvc) flags="-C target-feature=+crt-static" ;;
    aarch64-apple-darwin) export MACOSX_DEPLOYMENT_TARGET=11.0 ;;
    x86_64-apple-darwin) export MACOSX_DEPLOYMENT_TARGET=10.13 ;;
esac
RUSTFLAGS="${RUSTFLAGS:-} $flags" cargo build --locked --profile dist --target "$target"
built=${CARGO_TARGET_DIR:-target}/$target/dist/$name

case $target in
    x86_64-*) arch=x86_64 ;;
    aarch64-*) arch=arm64 ;;
esac
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir -p dist "$work/$name"
cp LICENSE README.md "$work/$name/"
[ ! -f THIRD-PARTY-LICENSES.txt ] || cp THIRD-PARTY-LICENSES.txt "$work/$name/"
case $target in
    *-windows-*)
        cp "$built.exe" "$work/$name/$name.exe"
        out=$PWD/dist/$name-$version-windows-$arch.zip
        rm -f "$out"
        if command -v 7z >/dev/null; then
            (cd "$work" && 7z a -bso0 "$(cygpath -w "$out" 2>/dev/null || echo "$out")" "$name")
        else
            (cd "$work" && python3 -m zipfile -c "$out" "$name")
        fi ;;
    *-apple-*)
        app=$work/$name/$name.app/Contents
        mkdir -p "$app/MacOS"
        cp "$built" "$app/MacOS/$name"
        cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>$name</string>
<key>CFBundleExecutable</key><string>$name</string>
<key>CFBundleIdentifier</key><string>io.github.yfxu.$name</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
        # Signed for no one, which is the least that Apple's own processors ask for.
        codesign --force --sign - "$work/$name/$name.app"
        ditto -c -k --keepParent "$work/$name" "dist/$name-$version-macos-$arch.zip" ;;
    *)
        cp "$built" "$work/$name/$name"
        tar czf "dist/$name-$version-linux-$arch.tar.gz" -C "$work" --owner=0 --group=0 "$name" ;;
esac
ls -l dist
