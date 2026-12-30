#!/bin/bash
# Times each part of a frame at the size of the user's screen, offscreen on the graphics chip:
#     scripts/measure.sh copy-of-a-map.osu
# Results of 2026-12-29 are in docs/V2.md. Set NOBG=1 to leave out the background image,
# PANEL=1 to open the lower panel, and SKIN to the folder of a skin.
# Works on a copy of the last commit, so nothing measured here ends up in the editor. If the
# patch no longer applies, its marks have to be moved in `App::window` and `src/app/panels.rs`.
set -e
map=$(realpath "$1"); root=$(realpath "$(dirname "$0")/..")
work=${MEASURE_DIR:-/tmp/osu-editor-measure}
rm -rf "$work/source"; mkdir -p "$work/target/release"
git clone -q "$root" "$work/source"; cd "$work/source"
git apply "$root/scripts/measure.patch"
# Finished dependencies save minutes.
for d in deps build .fingerprint; do
    [ -e "$work/target/release/$d" ] || cp -a "$root/target/release/$d" "$work/target/release/"
done
CARGO_TARGET_DIR="$work/target" cargo build --release 2>&1 | grep -E '^error|Finished' -A6
MEASURE="$map" "$work/target/release/osu-stable-editor"
echo "$work has the build, about 3 GB. Delete it when done."
