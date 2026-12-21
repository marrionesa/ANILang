#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="${ANILANG_VERSION:-0.1.0}"
OUT="${ANILANG_RELEASE_DIR:-$ROOT/target/release-artifacts}"
BIN="$ROOT/target/release/anilang"
PKG="$OUT/pkg/anilang_${VERSION}_amd64"

cd "$ROOT"
rm -rf "$OUT"
mkdir -p "$OUT" "$PKG/DEBIAN" "$PKG/usr/bin" "$PKG/usr/share/doc/anilang"

cargo build --release -p anilang-cli
install -Dm755 "$BIN" "$PKG/usr/bin/anilang"
install -Dm644 README.md "$PKG/usr/share/doc/anilang/README.md"
install -Dm644 LICENSE "$PKG/usr/share/doc/anilang/LICENSE"
install -Dm644 NOTICE "$PKG/usr/share/doc/anilang/NOTICE"

cat > "$PKG/DEBIAN/control" <<EOF
Package: anilang
Version: ${VERSION}
Section: devel
Priority: optional
Architecture: amd64
Maintainer: Mario Ramos <marrionesa>
Description: Anilang native language and runtime ecosystem
 An independent compiler, bytecode VM, CLI and HTTP runtime with a tested
 PHP-style compatibility frontend.
EOF

dpkg-deb --build --root-owner-group "$PKG" "$OUT/anilang_${VERSION}_amd64.deb" >/dev/null
tar -C "$ROOT/target/release" -czf "$OUT/anilang-${VERSION}-linux-x86_64.tar.gz" anilang
sha256sum "$OUT"/*.deb "$OUT"/*.tar.gz > "$OUT/SHA256SUMS"
dpkg-deb --info "$OUT/anilang_${VERSION}_amd64.deb" >/dev/null
contents="$(mktemp)"
trap 'rm -f "$contents"' EXIT
dpkg-deb --contents "$OUT/anilang_${VERSION}_amd64.deb" > "$contents"
grep -q '/usr/bin/anilang' "$contents"
printf 'Release artifacts written to %s\n' "$OUT"
