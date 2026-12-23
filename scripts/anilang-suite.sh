#!/usr/bin/env bash
set -Eeuo pipefail

# Suite interactiva de validación local. No usa Git, Docker ni publica artefactos.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
BIN="${ANILANG_BIN:-$ROOT/target/debug/anilang}"
PASS=0
FAIL=0

ok() { PASS=$((PASS + 1)); printf '\033[32mPASS\033[0m %s\n' "$1"; }
bad() { FAIL=$((FAIL + 1)); printf '\033[31mFAIL\033[0m %s\n' "$1"; }
run_case() {
  local name="$1"; shift
  printf '\n== %s ==\n' "$name"
  if "$@"; then ok "$name"; else bad "$name"; fi
}

build_debug() {
  cargo build -p anilang-cli
  BIN="$ROOT/target/debug/anilang"
}

build_release() {
  cargo build --release -p anilang-cli
  BIN="$ROOT/target/release/anilang"
}

test_workspace() { cargo test --workspace; }
test_quality() {
  cargo fmt --all -- --check
  cargo clippy --workspace -- -D warnings
}
test_differential() { ./scripts/differential-test.sh; }
test_phpt() { ./scripts/phpt-test.sh; }

test_examples() {
  local total=0 failed=0 file
  while IFS= read -r -d '' file; do
    # This fixture is a static HTML export with a PHP snippet, not an
    # executable Anilang source file. It is validated by the website checks.
    if [[ "$file" == "examples/html.php" ]]; then
      printf '  %s (static HTML fixture; validated by website tests)\n' "${file#$ROOT/}"
      continue
    fi
    total=$((total + 1))
    printf '  %s\n' "${file#$ROOT/}"
    if ! "$BIN" check "$file" >/dev/null; then
      printf '  check failed: %s\n' "$file" >&2
      failed=$((failed + 1))
    elif ! "$BIN" run "$file" >/dev/null; then
      printf '  run failed: %s\n' "$file" >&2
      failed=$((failed + 1))
    fi
  done < <(find examples -maxdepth 1 -type f \( -name '*.php' -o -name '*.ani' \) -print0 | sort -z)
  printf 'Checked %d Anilang examples (.ani/.php)\n' "$total"
  (( failed == 0 ))
}

test_cli_smoke() {
  "$BIN" --version
  "$BIN" check examples/objects.php
  "$BIN" compile examples/objects.php
  "$BIN" run examples/objects.php | grep -q 'Hello Ada'
  "$BIN" check examples/hello.ani
  "$BIN" run examples/hello.ani | grep -q 'Hello from native Anilang!'
}

test_package() {
  local tmp manifest lock artifact checksum
  tmp="$(mktemp -d "${TMPDIR:-/tmp}/anilang-suite.XXXXXX")"
  trap 'rm -rf "$tmp"' RETURN
  manifest="$tmp/package.manifest"
  lock="$tmp/anilang.lock"
  artifact="$tmp/artifact.bin"
  printf '%s\n' \
    'name=vendor/suite-test' 'version=0.1.0' 'entry=src/main.ani' \
    'dependencies=' >"$manifest"
  : >"$lock"
  printf 'suite artifact\n' >"$artifact"
  "$BIN" package manifest-check "$manifest"
  "$BIN" package lock-check "$lock"
  checksum="$($BIN package cache-put "$artifact" | awk '{print $1}')"
  [[ "$checksum" =~ ^[0-9a-f]{64}$ ]]
  ANILANG_PACKAGE_CACHE="$tmp/cache" "$BIN" package cache-put "$artifact" >/dev/null
  rm -rf "$tmp"
  trap - RETURN
}

test_server() {
  local port=18080 pid response
  "$BIN" serve examples "127.0.0.1:$port" \
    --max-request-body 1048576 --instruction-limit 100000 --memory-slots 10000 \
    >"${TMPDIR:-/tmp}/anilang-suite-server.$$.log" 2>&1 &
  pid=$!
  trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true' RETURN
  for _ in {1..30}; do
    response="$(curl -sS -o /tmp/anilang-suite-response.$$ -w '%{http_code}' \
      "http://127.0.0.1:$port/objects.php" 2>/dev/null || true)"
    [[ "$response" == 2* || "$response" == 3* ]] && break
    sleep 0.1
  done
  [[ "$response" == 2* || "$response" == 3* ]]
  grep -q 'Hello Ada' /tmp/anilang-suite-response.$$
  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  rm -f /tmp/anilang-suite-response.$$ "${TMPDIR:-/tmp}/anilang-suite-server.$$.log"
  trap - RETURN
}

run_all() {
  run_case 'Build debug' build_debug
  run_case 'Workspace tests' test_workspace
  run_case 'Formatting and clippy' test_quality
  run_case 'CLI smoke' test_cli_smoke
  run_case 'All examples (check + run)' test_examples
  run_case 'Differential fixtures' test_differential
  run_case 'PHPT fixtures' test_phpt
  run_case 'Local package manager' test_package
  run_case 'HTTP server smoke' test_server
}

menu() {
  while true; do
    printf '\nAnilang test suite\n'
    printf '  1) Workspace tests\n  2) Formatting + clippy\n'
    printf '  3) CLI smoke\n  4) Check and run all examples\n'
    printf '  5) Differential fixtures\n  6) PHPT fixtures\n'
    printf '  7) Local package manager\n  8) HTTP server smoke\n'
    printf '  9) Release build + complete suite\n  a) Ejecutar todo (debug)\n  q) Salir\n'
    read -r -p 'Selecciona una opción: ' choice
    case "$choice" in
      1) run_case 'Workspace tests' test_workspace ;;
      2) run_case 'Formatting and clippy' test_quality ;;
      3) build_debug; run_case 'CLI smoke' test_cli_smoke ;;
      4) build_debug; run_case 'All examples' test_examples ;;
      5) run_case 'Differential fixtures' test_differential ;;
      6) run_case 'PHPT fixtures' test_phpt ;;
      7) build_debug; run_case 'Local package manager' test_package ;;
      8) build_debug; run_case 'HTTP server smoke' test_server ;;
      9) build_release; run_all ;;
      a|A) run_all ;;
      q|Q) break ;;
      *) printf 'Opción no válida.\n' ;;
    esac
  done
}

printf 'Anilang suite — directorio: %s\n' "$ROOT"
case "${1:-menu}" in
  --all) run_all ;;
  --release) build_release; run_all ;;
  --examples) build_debug; run_case 'All examples' test_examples ;;
  --differential) run_case 'Differential fixtures' test_differential ;;
  --phpt) run_case 'PHPT fixtures' test_phpt ;;
  --server) build_debug; run_case 'HTTP server smoke' test_server ;;
  --package) build_debug; run_case 'Local package manager' test_package ;;
  --help|-h)
    printf 'Uso: %s [--all|--release|--examples|--differential|--phpt|--server|--package]\n' "$0"
    printf 'Sin argumentos abre el menú interactivo.\n'
    ;;
  menu) menu ;;
  *) printf 'Argumento no reconocido: %s\n' "$1" >&2; exit 2 ;;
esac

printf '\nResumen: %d PASS, %d FAIL\n' "$PASS" "$FAIL"
(( FAIL == 0 ))
