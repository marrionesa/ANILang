# Testing

Run `cargo check --workspace` for development checks. Differential testing runs
each fixture with official PHP and the already compiled Anilang release
executable, comparing stdout, stderr, and exit status.

```bash
cargo build --release -p anilang-cli
ANILANG_BIN=target/release/anilang ./scripts/differential-test.sh
```

The differential fixture set is executed with the release executable and covers
the supported fixture categories, including HTML output, variables, expressions,
conditionals, loops, arrays, indexing, functions and native helpers. The script
fails if the release executable is missing, preventing an accidental Cargo-based
measurement. The exact pass count is intentionally reported by the script rather
than hard-coded here.

The website has an independent HTTP battery:

```bash
bash website/tests/http-smoke.sh
bash website/tests/static-assets.sh
bash website/tests/routing.sh
bash website/tests/security.sh
```

These tests verify PHP pages, static MIME types, missing-resource 404s,
directory indexes, query strings, HEAD/GET `Content-Length`, traversal
protection, private-path rejection and the absence of directory listings.
