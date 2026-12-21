#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
printf '%s\n' '# Anilang public distribution inventory' > public-files.txt
find . -path './target' -prune -o -path './website/dist' -prune -o \
  -path './.git' -prune -o -type f \
  ! -name 'MIS_NOTAS.md' ! -name 'doc_PRIVADO.md' \
  ! -name '.env' ! -name '.env.*' ! -name '*.log' \
  -print | sort >> public-files.txt
if grep -Eq '(^|/)(MIS_NOTAS\.md|doc_PRIVADO\.md|\.env($|\.)|.*\.(pem|key|secret))' public-files.txt; then
  echo 'private material found in public inventory' >&2
  exit 1
fi
echo "inventory written to public-files.txt"
