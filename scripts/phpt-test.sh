#!/usr/bin/env bash
set -euo pipefail

command -v php >/dev/null || { echo "PHP CLI is required" >&2; exit 2; }
status=0

section() {
  local file="$1" name="$2"
  awk -v start="--$name--" '
    $0 == start { active=1; next }
    /^--[A-Z]+--$/ { active=0 }
    active { print }
  ' "$file"
}

fixtures=("$@")
[ "$#" -gt 0 ] || fixtures=(tests/phpt/*.phpt)
for fixture in "${fixtures[@]}"; do
  [ -f "$fixture" ] || continue
  test_name="$(section "$fixture" TEST | head -n 1)"
  source_file="$(mktemp --suffix=.php)"
  skip_file="$(mktemp --suffix=.php)"
  ini_file="$(mktemp)"
  expected_file="$(mktemp)"
  actual_file="$(mktemp)"
  section "$fixture" FILE >"$source_file"
  php_args=()
  if grep -q '^--INI--$' "$fixture"; then
    section "$fixture" INI >"$ini_file"
    while IFS= read -r directive; do
      [ -n "$directive" ] && php_args+=("-d" "$directive")
    done <"$ini_file"
  fi
  if grep -q '^--SKIPIF--$' "$fixture"; then
    section "$fixture" SKIPIF >"$skip_file"
    skip_result="$(php "${php_args[@]}" "$skip_file" 2>/dev/null || true)"
    if [[ "$skip_result" == skip* ]]; then
      echo "SKIP ${test_name:-$fixture}: ${skip_result#skip }"
      rm -f "$source_file" "$skip_file" "$ini_file" "$expected_file" "$actual_file"
      continue
    fi
  fi
  expected_section=EXPECT
  grep -q '^--EXPECTF--$' "$fixture" && expected_section=EXPECTF
  grep -q '^--EXPECTREGEX--$' "$fixture" && expected_section=EXPECTREGEX
  section "$fixture" "$expected_section" >"$expected_file"
  php "${php_args[@]}" "$source_file" >"$actual_file"
  perl -pi -e 's/\n\z//' "$expected_file" "$actual_file"
  matches=1
  if [ "$expected_section" = EXPECTREGEX ]; then
    pattern="$(cat "$expected_file")"
    grep -Pzoq "$pattern" "$actual_file" || matches=0
  elif [ "$expected_section" = EXPECTF ]; then
    pattern="$(perl -0777 -pe 's/([\\.^$|()\[\]{}+?])/\\$1/g; s/%s/.*/g; s/%d/[0-9]+/g; s/\n/\\n/g; $_="\\A$_\\z"' "$expected_file")"
    grep -Pzoq "$pattern" "$actual_file" || matches=0
  elif cmp -s "$expected_file" "$actual_file"; then
    matches=1
  else
    matches=0
  fi
  if [ "$matches" -eq 1 ]; then
    echo "PASS ${test_name:-$fixture}"
  else
    echo "FAIL ${test_name:-$fixture}"
    diff -u "$expected_file" "$actual_file" || true
    status=1
  fi
  rm -f "$source_file" "$skip_file" "$ini_file" "$expected_file" "$actual_file"
done
exit "$status"
