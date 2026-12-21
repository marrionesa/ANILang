# Anilang

![Anilang](assets/branding/anilang-banner-primary.jpg)

Anilang is an independent native language and runtime ecosystem. It includes
its own compiler, bytecode format, virtual machine, memory model, execution
engine, CLI and HTTP server.

The 0.1.0 compatibility frontend accepts a tested subset of PHP-style source
files. Anilang does not execute programs through Zend Engine or delegate
execution to the official PHP runtime. PHP 8.4 is used only as a differential
testing oracle where compatibility is intentionally measured.

> Anilang 0.1.0 is experimental software. The compatibility surface is a
> documented subset, not a drop-in replacement for PHP or a framework runtime.

## Install for users

The recommended installation method for Debian-family Linux is the official
AnimaOS APT repository.

The example below targets the currently configured Debian `trixie` channel. Do
not replace an Ubuntu codename with `trixie`; use a matching published package
or the standalone archive for systems outside that channel.

### 1. Add the AnimaOS APT repository

This step installs the repository signing key and registers the AnimaOS package
source. It does not install Anilang yet.

```bash
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://anima-oss.github.io/apt/anima-archive-keyring.gpg \
  -o /etc/apt/keyrings/anima-archive-keyring.gpg
sudo chmod 0644 /etc/apt/keyrings/anima-archive-keyring.gpg
echo "deb [arch=amd64 signed-by=/etc/apt/keyrings/anima-archive-keyring.gpg] https://anima-oss.github.io/apt trixie main" \
  | sudo tee /etc/apt/sources.list.d/anima-oss.list
```

The key allows APT to verify repository metadata, while the `.list` file tells
APT where AnimaOS packages are hosted.

### 2. Install Anilang

After the repository has been added, refresh the package index and install the
Anilang package:

```bash
sudo apt update
sudo apt install anilang
```

`apt update` downloads the current package catalog. `apt install anilang`
installs the native `anilang` executable and registers it in the system PATH.

The first release will also provide a Debian package and a standalone archive
through GitHub Releases. Windows users will receive a ZIP containing the
native `anilang.exe` binary. macOS is not part of the 0.1.0 target.

After installation:

```bash
anilang --version
```

## First program

Create `hello.php`:

```php
<?php echo "Hello from Anilang\n"; ?>
```

Check and run it:

```bash
anilang check hello.php
anilang run hello.php
```

Compile it to inspect the generated unit:

```bash
anilang compile hello.php
```

Run the native HTTP server against a directory:

```bash
anilang serve public 127.0.0.1:8080
```

## What is included in 0.1.0

- Native lexer, parser, AST, HIR and versioned bytecode.
- Deterministic virtual machine with execution frames and recursion.
- PHP-style scalar values and ordered hybrid arrays.
- Copy-on-Write arrays, references, handles and request-owned memory.
- User functions, parameters, return values, exceptions and control flow.
- Objects with properties, constructors, methods and basic inheritance.
- Native string, array, type, JSON and diagnostic functions.
- Isolated `RequestContext` execution with memory and instruction limits.
- Native HTTP/1.1 server with static assets, routing and security boundaries.
- CLI tools for checking, compiling, running, serving and local packages.
- Differential and integration tests against PHP 8.4 where applicable.

## Compatibility boundaries

Anilang is intentionally a compatible subset. Advanced Reflection, Composer,
Symfony, Laravel, WordPress integration, remote package registries and broad
framework compatibility are not part of 0.1.0.

See [`docs/COMPATIBILITY.md`](docs/COMPATIBILITY.md) for implemented behavior
and explicit exclusions.

The public documentation policy is described in
[`docs/PUBLIC-DOCUMENTATION.md`](docs/PUBLIC-DOCUMENTATION.md).

## Development

Cargo is the development path for contributors and runtime developers. End
users should install a release artifact instead of compiling the workspace.

Requirements:

- Rust toolchain declared in [`rust-toolchain.toml`](rust-toolchain.toml).
- PHP 8.4 CLI only when running differential tests.

```bash
cargo build --workspace
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace -- -D warnings
./scripts/differential-test.sh
./scripts/anilang-suite.sh --all
```

Build local release artifacts:

```bash
./scripts/build-release-artifacts.sh
./scripts/validate-release-artifacts.sh
```

The resulting `.deb`, Linux tarball and checksums are written to
`target/release-artifacts/`. Windows artifacts are built by the release CI
workflow on a native Windows runner.

## Official website

The repository includes Anilang's documentation website under [`website/`](website/).
It is itself served by Anilang:

```bash
cargo build --release -p anilang-cli
./target/release/anilang serve website/public 127.0.0.1:18080 \
  --max-request-body 1048576 \
  --instruction-limit 100000 \
  --memory-slots 10000
```

GitHub Pages is used for a static documentation export. It does not execute
the long-running `anilang serve` process; the dynamic demo requires a server
environment.

## Project layout

```text
crates/       compiler, values, VM, engine, server, CLI and support crates
examples/     executable language examples
docs/         architecture, language, runtime and release documentation
website/      official documentation website and website tests
scripts/      differential, integration, release and packaging tools
assets/       approved Anilang branding assets
```

## License and attribution

Source code is licensed under [Apache License 2.0](LICENSE). Documentation is
licensed under [CC BY 4.0](LICENSE-DOCS). Anilang names, logos, icons, banners
and visual identity are governed by [`TRADEMARKS.md`](TRADEMARKS.md).

Created by Mario Ramos (`marrionesa`).

## Status

Anilang 0.1.0 is being prepared for its first public distribution. The release
will be published manually after the binary, Debian package, Windows archive,
documentation and installation procedures have passed their final review.
