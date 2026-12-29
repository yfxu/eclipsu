#!/bin/bash
# Runs every check: clippy, all tests, the release build and formatting. Independent parts run
# at the same time. Real maps are read if OSU_CORPUS is set. Fails if any part does.
cd "$(dirname "$0")/.." || exit 1
logs=$(mktemp -d); trap 'rm -rf "$logs"' EXIT
fail() { echo "FAILED: $1"; tail -40 "$logs/$1.log"; exit 1; }
cargo clippy --workspace --all-targets -- -D warnings >"$logs/clippy.log" 2>&1 || fail clippy
cargo test --workspace --no-run >"$logs/build.log" 2>&1 || fail build
declare -A jobs
start() { local name=$1; shift; "$@" >"$logs/$name.log" 2>&1 & jobs[$name]=$!; }
start core cargo test -p osu-core --lib
start corpus cargo test -p osu-core --test corpus
start rest cargo test --workspace --exclude osu-core
start release cargo build --release
start fmt cargo fmt --all --check
failed=0
for name in "${!jobs[@]}"; do wait "${jobs[$name]}" || { failed=1; echo "FAILED: $name"; grep -E 'panicked|left:|right:|^error|FAILED|^Diff' -A3 "$logs/$name.log" | head -40; }; done
grep -hoE '[1-9][0-9]* passed' "$logs"/{core,corpus,rest}.log | awk '{n+=$1} END {print n " tests passed"}'
[ $failed = 0 ] && echo "all checks passed"
exit $failed
