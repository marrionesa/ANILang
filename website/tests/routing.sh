#!/usr/bin/env bash
set -Eeuo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"; BIN="${ANILANG_BIN:-$ROOT/target/release/anilang}"; PORT="${ANILANG_PORT:-18082}"
log="$(mktemp)"; trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; rm -f "$log" /tmp/anilang-route-$$-*' EXIT
"$BIN" serve "$ROOT/website/public" "127.0.0.1:$PORT" >"$log" 2>&1 & pid=$!; sleep .2
base="http://127.0.0.1:$PORT"; [[ "$(curl -sS -o /dev/null -w '%{http_code}' "$base/")" == 200 ]]; [[ "$(curl -sS -o /dev/null -w '%{http_code}' "$base/docs/?section=language")" == 200 ]]; [[ "$(curl -sS -o /dev/null -w '%{http_code}' "$base/no-such-page")" == 404 ]]
curl -sS "$base/" -o /tmp/anilang-route-$$-body -D /tmp/anilang-route-$$-headers
get_length="$(awk 'tolower($1)=="content-length:"{print $2}' /tmp/anilang-route-$$-headers | tr -d '\r')"; head_length="$(curl -sSI "$base/" | awk 'tolower($1)=="content-length:"{print $2}' | tr -d '\r')"; [[ -n "$get_length" && "$get_length" == "$head_length" ]]
echo 'PASS routing and HEAD'
