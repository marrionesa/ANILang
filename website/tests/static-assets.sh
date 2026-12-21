#!/usr/bin/env bash
set -Eeuo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"; BIN="${ANILANG_BIN:-$ROOT/target/release/anilang}"; PORT="${ANILANG_PORT:-18081}"
log="$(mktemp)"; trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; rm -f "$log"' EXIT
"$BIN" serve "$ROOT/website/public" "127.0.0.1:$PORT" >"$log" 2>&1 & pid=$!; sleep .2
curl -fsSI "http://127.0.0.1:$PORT/assets/css/main.css" | grep -iq 'content-type: text/css; charset=utf-8'
curl -fsSI "http://127.0.0.1:$PORT/assets/js/main.js" | grep -iq 'content-type: application/javascript; charset=utf-8'
[[ "$(curl -sS -o /dev/null -w '%{http_code}' "http://127.0.0.1:$PORT/assets/missing.css")" == 404 ]]
echo 'PASS static assets'
