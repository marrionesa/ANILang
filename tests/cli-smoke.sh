#!/usr/bin/env bash
set -euo pipefail
test "$(cargo run -q -p anilang-cli -- --version)" = "Anilang 0.1.0"
cargo run -q -p anilang-cli -- check examples/hello.php >/dev/null
cargo run -q -p anilang-cli -- compile examples/hello.php >/dev/null
echo "CLI smoke: PASS"
