#!/usr/bin/env bash
set -euo pipefail

iterations="${BENCH_ITERATIONS:-10}"

echo "Running benchmarks against the compiled Anilang executable"
echo "No Cargo compilation is performed by this benchmark script."
"$(dirname "$0")/benchmark-cli.sh" \
  2>&1 | tee "${BENCH_OUTPUT:-target/anilang-cli-benchmark.txt}"
