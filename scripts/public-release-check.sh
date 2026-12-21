#!/usr/bin/env bash
set -euo pipefail

root_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root_dir"

for forbidden in MIS_NOTAS.md doc_PRIVADO.md .env .env.local; do
  if [[ -e "$forbidden" && "$forbidden" != MIS_NOTAS.md && "$forbidden" != doc_PRIVADO.md ]]; then
    echo "forbidden file present: $forbidden" >&2
    exit 1
  fi
done

if find . -path './target' -prune -o -type f \( -name '*.pem' -o -name '*.key' -o -name '*.secret' \) -print | grep -q .; then
  echo "possible secret material found" >&2
  exit 1
fi

test -f LICENSE
test -f LICENSE-DOCS
test -f NOTICE
test -f TRADEMARKS.md
echo "public release boundary: OK"
