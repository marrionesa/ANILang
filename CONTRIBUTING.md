# Contributing to Anilang

Contributions are welcome after the public repository is opened.

Before proposing a change:

1. Read `README.md`, `docs/ARCHITECTURE.md` and `docs/TESTING.md`.
2. Keep changes scoped to the existing roadmap.
3. Do not add `unsafe` to the Rust core without an explicit design review.
4. Add unit, integration or differential tests when behavior changes.
5. Run formatting, tests, Clippy and the differential suite locally.

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace -- -D warnings
./scripts/differential-test.sh
```

Pull requests should explain the behavior change, compatibility impact and
tests executed. Do not include private planning documents, credentials,
generated build output or unreleased design material.
