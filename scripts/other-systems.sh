#!/usr/bin/env bash
# Checks the Windows and macOS versions from Linux: clippy for both, and the Windows tests in Wine.
# Run it before a push, not after each change.
#
#     WINE=path/to/wine64 scripts/other-systems.sh
#
# Needs, once:
#   rustup target add x86_64-pc-windows-gnullvm aarch64-apple-darwin
#   llvm-mingw, unpacked so that $FOLDER/mingw/bin exists. Used so far:
#   https://github.com/mstorsjo/llvm-mingw/releases/download/20261215/llvm-mingw-20261215-ucrt-ubuntu-22.04-x86_64.tar.xz
#   (sha256 7f4e94c4c3a22644d55d161c15c3c0cb4aae2373a83af87e460bb8c0af7058be)
# Wine gets a home of its own in $FOLDER, so the one with osu! is not touched.
set -euo pipefail
cd "$(dirname "$0")/.."
FOLDER="${FOLDER:-$HOME/.cache/eclipsu-other-systems}"
WINE="${WINE:-wine64}"
WINDOWS=x86_64-pc-windows-gnullvm
MINGW="$FOLDER/mingw"
[ -d "$MINGW/bin" ] || { echo "llvm-mingw is missing in $MINGW, see the top of this script."; exit 1; }
# Few at once, because the laptop has frozen before.
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}" CARGO_INCREMENTAL=0

echo "macOS: clippy"
CARGO_TARGET_DIR="$FOLDER/target-mac" cargo clippy -q --workspace --all-targets --target aarch64-apple-darwin -- -D warnings

export CARGO_TARGET_DIR="$FOLDER/target-other" CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang
echo "Windows: clippy"
PATH="$MINGW/bin:$PATH" cargo clippy -q --workspace --all-targets --target $WINDOWS -- -D warnings
echo "Windows: tests"
built=$(PATH="$MINGW/bin:$PATH" cargo test --workspace --no-run --target $WINDOWS 2>&1) || { echo "$built"; exit 1; }

home="$FOLDER/winehome"
mkdir -p "$home"
# Left over from earlier runs. Process numbers repeat in Wine, so tests would find old files.
rm -rf "$home"/prefix/drive_c/users/*/AppData/Local/Temp/osu-*
libraries="$MINGW/x86_64-w64-mingw32/bin"
failed=0
while read -r exe; do
    env -u DISPLAY -u WAYLAND_DISPLAY -u XDG_RUNTIME_DIR -u XDG_CONFIG_HOME -u XDG_DATA_HOME -u XDG_STATE_HOME \
        HOME="$home" WINEPREFIX="$home/prefix" WINEPATH="Z:$libraries" WINEDEBUG=-all \
        WINEDLLOVERRIDES="winemenubuilder.exe=d;mscoree=d;mshtml=d" "$WINE" "$exe" < /dev/null > "$FOLDER/test.log" 2>&1 \
        || { failed=1; grep -E 'FAILED|panicked' -A3 "$FOLDER/test.log" || tail -5 "$FOLDER/test.log"; }
    grep 'test result' "$FOLDER/test.log" || true
done < <(grep -oE '\(/[^)]*\.exe' <<< "$built" | tr -d '(')
exit $failed
