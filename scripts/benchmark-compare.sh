#!/usr/bin/env bash
set -euo pipefail

fixture="${1:-examples/arithmetic.php}"
[ -f "$fixture" ] || { echo "Fixture not found: $fixture" >&2; exit 2; }
command -v php >/dev/null || { echo "PHP CLI is required" >&2; exit 2; }
command -v /usr/bin/time >/dev/null || { echo "/usr/bin/time is required" >&2; exit 2; }
BIN="${ANILANG_BIN:-target/release/anilang}"
[[ -x "$BIN" ]] || { echo "Anilang release executable not found: $BIN" >&2; echo "Build it first with: cargo build --release -p anilang-cli" >&2; exit 2; }

echo "Benchmark comparison for $fixture"
echo "PHP 8.4 oracle:"
/usr/bin/time -f '  real=%e user=%U sys=%S maxrss=%MKB' php "$fixture" >/dev/null
echo "Anilang:"
/usr/bin/time -f '  real=%e user=%U sys=%S maxrss=%MKB' \
  "$BIN" run "$fixture" >/dev/null
