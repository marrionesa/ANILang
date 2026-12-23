#!/usr/bin/env bash
set -euo pipefail
php_bin="${PHP_BIN:-php}"
command -v "$php_bin" >/dev/null || { echo "PHP CLI is required: $php_bin" >&2; exit 2; }
anilang_bin="${ANILANG_BIN:-target/release/anilang}"
[ -x "$anilang_bin" ] || {
  echo "Anilang release executable is required: $anilang_bin" >&2
  echo "Build it first with: cargo build --release -p anilang-cli" >&2
  exit 2
}
status=0
strict_stderr="${STRICT_STDERR:-0}"
for fixture in examples/*.php; do
  # html.php is a static HTML fixture, not a PHP/Anilang executable fixture.
  if [ "$fixture" = "examples/html.php" ]; then
    echo "SKIP $fixture (static HTML fixture)"
    continue
  fi
  php_out="$(mktemp)"; php_err="$(mktemp)"
  anilang_out="$(mktemp)"; anilang_err="$(mktemp)"
  set +e
  "$php_bin" "$fixture" >"$php_out" 2>"$php_err"; php_status=$?
  "$anilang_bin" run "$fixture" >"$anilang_out" 2>"$anilang_err"; anilang_status=$?
  set -e
  stderr_match=1
  cmp -s "$php_err" "$anilang_err" || stderr_match=0
  if cmp -s "$php_out" "$anilang_out" && [ "$php_status" -eq "$anilang_status" ] && {
    [ "$strict_stderr" != 1 ] || [ "$stderr_match" -eq 1 ]
  }; then
    echo "PASS $fixture"
  else
    echo "FAIL $fixture (exit php=$php_status anilang=$anilang_status)"
    diff -u "$php_out" "$anilang_out" || true
    diff -u "$php_err" "$anilang_err" || true
    status=1
  fi
  rm -f "$php_out" "$php_err" "$anilang_out" "$anilang_err"
done
exit "$status"
