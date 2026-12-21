# Public distribution plan

![Anilang release distribution](../assets/branding/anilang-banner-primary_2.jpg)

Anilang uses a monorepo. The public source distribution contains the Rust
workspace, examples, tests, public documentation, website and approved
branding assets. Private planning files are deliberately excluded.

The source code is Apache-2.0, documentation is CC BY 4.0, and Anilang
branding is governed by `TRADEMARKS.md`.

## Publication boundaries

The first release is prepared locally and is not published automatically by
CI. GitHub and crates.io actions require an explicit manual release decision.
CI only validates the repository, packages and website.

## User distribution

The first release is distributed as a native executable, Linux Debian package,
Linux tarball and Windows ZIP. Debian users install through the AnimaOS APT
repository after the package is manually added to its catalog.

## Crates.io later

crates.io is not part of the 0.1.0 user installation path. It may be used in a
later release when the library APIs are stable. If enabled later, crates must
be packaged in dependency order. Internal path dependencies also
declare version `0.1.0` so Cargo can replace them with registry dependencies
after their versions exist. A dry run is required before each publication.

```bash
cargo package -p anilang-value --list
cargo publish --dry-run -p anilang-value
```

Publishing is intentionally not performed by this repository's workflows.

## Website

GitHub Pages is suitable for the static documentation export only. It cannot
keep the `anilang serve` process running. The real runtime demo must therefore
run on infrastructure that supports a native long-running process.
