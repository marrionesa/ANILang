#!/usr/bin/env bash
set -Eeuo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"; BIN="${ANILANG_BIN:-$ROOT/target/release/anilang}"; PORT="${ANILANG_PORT:-18080}"
log="$(mktemp)"; trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; rm -f "$log"' EXIT
"$BIN" serve "$ROOT/website/public" "127.0.0.1:$PORT" >"$log" 2>&1 & pid=$!; sleep .2
for path in / /features.php /architecture.php /roadmap.php /docs/ /docs/getting-started.php /docs/language.php /docs/compiler.php /docs/server.php /docs/cli.php /docs/compatibility.php /examples/; do
  code="$(curl -sS -o /dev/null -w '%{http_code}' "http://127.0.0.1:$PORT$path")"; [[ "$code" == 200 ]] || { echo "FAIL $path ($code)"; exit 1; }
done
echo 'PASS website HTTP smoke'
