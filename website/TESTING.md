# Website testing and release validation

The website has two validation layers: runtime HTTP tests and static-export
tests. Both use the native Anilang CLI.

## Runtime HTTP tests

Build the release binary and run the complete website battery:

```bash
cargo build --release -p anilang-cli
bash website/tests/http-smoke.sh
bash website/tests/static-assets.sh
bash website/tests/routing.sh
bash website/tests/security.sh
```

The scripts start a local server, use an isolated port, and clean up their
processes on exit. Set `ANILANG_BIN` or `ANILANG_PORT` when an alternate binary
or port is required.

### Coverage

- `http-smoke.sh`: core pages and expected HTTP status codes.
- `static-assets.sh`: CSS, JavaScript, images, favicon and MIME types.
- `routing.sh`: normal navigation, fragment navigation, HEAD and content
  lengths.
- `security.sh`: traversal, symlink/outside-root access and directory listing
  rejection.

## Full project suite

```bash
./scripts/anilang-suite.sh --server
./scripts/anilang-suite.sh --all
```

The full suite also exercises the compiler, VM, examples, differential fixtures,
PHPT fixtures and local package manager.

## Static export tests

```bash
./scripts/export-website-static.sh
python3 -m http.server 18082 --directory website/dist
```

Verify the generated `index.html`, representative documentation pages, CSS,
JavaScript, branding and favicon from the static server. The export must not
require PHP, PHP-FPM, Node or Docker.

## Adding a page

1. Add the PHP fragment under `website/public/docs/` or `website/public/`.
2. Link it from the correct navigation/category page.
3. Use the shared `.code-block` structure for commands and examples.
4. Keep claims within the compatibility documented for 0.1.0.
5. Run `anilang check` on the page.
6. Run the website tests and regenerate the static export.

Do not add generated `website/dist` files manually. Do not place private
roadmap notes, credentials or unreleased design material under the public
website tree.
