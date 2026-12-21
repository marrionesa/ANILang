#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="${ANILANG_BIN:-$ROOT/target/release/anilang}"
ITERATIONS="${BENCH_ITERATIONS:-10}"

[[ -x "$BIN" ]] || { echo "Release executable not found: $BIN" >&2; echo "Build it first with: cargo build --release -p anilang-cli" >&2; exit 2; }
[[ "$ITERATIONS" =~ ^[1-9][0-9]*$ ]] || { echo "BENCH_ITERATIONS must be a positive integer" >&2; exit 2; }

fixtures=(
  "hello.php"
  "arithmetic.php"
  "arrays.php"
  "user-functions.php"
  "objects.php"
)

printf 'Anilang CLI benchmark\n'
printf 'Executable: %s\n' "$BIN"
printf 'Iterations per fixture: %s\n\n' "$ITERATIONS"
"$BIN" --version
printf '\n%-24s %12s %12s %12s\n' 'Fixture' 'mean_ms' 'min_ms' 'max_ms'
printf '%-24s %12s %12s %12s\n' '------------------------' '------------' '------------' '------------'

for fixture in "${fixtures[@]}"; do
  path="$ROOT/examples/$fixture"
  [[ -f "$path" ]] || { echo "Missing fixture: $path" >&2; exit 1; }
  total=0 min=999999999 max=0
  for ((i=0; i<ITERATIONS; i++)); do
    start=$(date +%s%N)
    "$BIN" run "$path" >/dev/null
    end=$(date +%s%N)
    elapsed=$((end-start))
    total=$((total+elapsed))
    if (( elapsed < min )); then min=$elapsed; fi
    if (( elapsed > max )); then max=$elapsed; fi
  done
  mean_ms=$(awk -v n="$total" -v i="$ITERATIONS" 'BEGIN { printf "%.3f", n / i / 1000000 }')
  min_ms=$(awk -v n="$min" 'BEGIN { printf "%.3f", n / 1000000 }')
  max_ms=$(awk -v n="$max" 'BEGIN { printf "%.3f", n / 1000000 }')
  printf '%-24s %12s %12s %12s\n' "$fixture" "$mean_ms" "$min_ms" "$max_ms"
done

printf '\nThis measures complete CLI process startup, compilation and execution.\n'
