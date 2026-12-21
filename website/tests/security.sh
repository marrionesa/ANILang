#!/usr/bin/env bash
set -Eeuo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"; BIN="${ANILANG_BIN:-$ROOT/target/release/anilang}"; PORT="${ANILANG_PORT:-18083}"
log="$(mktemp)"; trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; rm -f "$log"' EXIT
"$BIN" serve "$ROOT/website/public" "127.0.0.1:$PORT" >"$log" 2>&1 & pid=$!; sleep .2
base="http://127.0.0.1:$PORT"; for path in '/../README.md' '/%2e%2e/README.md' '/.git/config' '/.env'; do [[ "$(curl -sS -o /dev/null -w '%{http_code}' "$base$path")" == 404 ]]; done
[[ "$(curl -sS -o /dev/null -w '%{http_code}' "$base/assets/css/")" == 404 ]]
echo 'PASS security boundaries'
