#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="${ANILANG_BIN:-$ROOT/target/release/anilang}"
PORT="${ANILANG_EXPORT_PORT:-18081}"
DIST="${WEBSITE_DIST:-$ROOT/website/dist}"
SERVER_LOG="$(mktemp)"
cleanup() { [[ -n "${pid:-}" ]] && kill "$pid" 2>/dev/null || true; rm -f "$SERVER_LOG"; }
trap cleanup EXIT

[[ -x "$BIN" ]] || { cargo build --release -p anilang-cli; }
rm -rf "$DIST"
mkdir -p "$DIST"
"$BIN" serve "$ROOT/website/public" "127.0.0.1:$PORT" >"$SERVER_LOG" 2>&1 & pid=$!
for _ in {1..30}; do curl -fsS "http://127.0.0.1:$PORT/" >/dev/null 2>&1 && break; sleep .1; done

python3 - "$ROOT" "$DIST" "$PORT" <<'PY'
import os
import pathlib, re, shutil, subprocess, sys

root = pathlib.Path(sys.argv[1])
dist = pathlib.Path(sys.argv[2])
port = sys.argv[3]
base_path = os.environ.get("WEBSITE_BASE_PATH", "").rstrip("/")
public = root / "website" / "public"
dist = pathlib.Path(dist)
for source in public.rglob("*"):
    if source.is_dir() or source.suffix == ".php":
        continue
    target = dist / source.relative_to(public)
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(source, target)

routes = [p.relative_to(public).with_suffix("") for p in public.rglob("*.php")]
for relative in routes:
    route = "/" + relative.as_posix() + ".php"
    if route == "/index.php":
        route = "/"
    fragment = subprocess.check_output([
        "curl", "-fsS", "-H", "X-Anilang-Navigation: fragment",
        f"http://127.0.0.1:{port}{route}",
    ], text=True)
    shell = subprocess.check_output(["curl", "-fsS", f"http://127.0.0.1:{port}/"], text=True)
    start = shell.index('<article class="article">')
    end = shell.index('</article>', start) + len('</article>')
    main_start = fragment.find('<main>')
    main_end = fragment.rfind('</main>') + len('</main>')
    if main_start >= 0:
        article = fragment[main_start + len('<main>'):main_end - len('</main>')]
    else:
        article_start = fragment.find('<article class="article">')
        article_end = fragment.find('</article>', article_start)
        if article_start < 0 or article_end < 0:
            raise RuntimeError(f"Cannot extract article content for {route}")
        article = fragment[article_start + len('<article class="article">'):article_end]
    page = shell[:start] + '<article class="article">' + article + '</article>' + shell[end:]
    if base_path:
        page = re.sub(r'(\b(?:href|src|action)=["\'])/(?!/)', rf'\1{base_path}/', page)
        page = page.replace('url(/assets/', f'url({base_path}/assets/')
    page = re.sub(r"(href=[\"'][^\"']+)\.php([\"'])", r'\1.html\2', page)
    page = page.replace('href="/ANILang/examples/"', 'href="/ANILang/examples/index.html"')
    page = page.replace('href="/examples/"', 'href="/examples/index.html"')
    target = dist / relative
    target = target.with_suffix('.html')
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(page, encoding='utf-8')

(dist / ".nojekyll").write_text("", encoding="utf-8")
print(f"static website exported to {dist}")
PY
