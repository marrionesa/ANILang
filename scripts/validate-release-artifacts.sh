#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="${ANILANG_VERSION:-0.1.0}"
OUT="${ANILANG_RELEASE_DIR:-$ROOT/target/release-artifacts}"
DEB="$OUT/anilang_${VERSION}_amd64.deb"
TAR="$OUT/anilang-${VERSION}-linux-x86_64.tar.gz"

test -s "$DEB" && test -s "$TAR" && test -s "$OUT/SHA256SUMS"
(cd "$OUT" && sha256sum --check SHA256SUMS)
dpkg-deb --info "$DEB" | grep -q '^ Package: anilang$'
contents="$(mktemp)"
trap 'rm -f "$contents"' EXIT
dpkg-deb --contents "$DEB" > "$contents"
grep -q '/usr/bin/anilang$' "$contents"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp" "$contents"' EXIT
tar -xzf "$TAR" -C "$tmp"
"$tmp/anilang" --version | grep -q "Anilang ${VERSION}"
echo 'release artifacts: PASS'
