# Anilang Official Website

![Anilang primary banner](../assets/branding/anilang-banner-primary.jpg)

The official Anilang website is a documentation site that is itself served by
the Anilang runtime. It is the project's main public presentation layer and
documents installation, language behavior, runtime architecture, server tools,
compatibility, examples and release scope.

## Branding

The website uses the approved Anilang visual system:

- `assets/branding/anilang-trans.png`: transparent wordmark for the homepage.
- `assets/branding/anilang-icon.png`: compact icon for categories and UI.
- `assets/branding/favicon.ico`: browser favicon.
- `assets/branding/anilang-banner-primary.jpg`: primary repository/site banner.
- `assets/branding/anilang-banner-secondary.jpg`: alternate technical banner.
- `assets/branding/anilang-logo.png`: distribution-ready wordmark.

Branding is part of the Anilang identity and is governed by the repository's
[`TRADEMARKS.md`](../TRADEMARKS.md). The Apache-2.0 source license does not
grant a general trademark license.

## Website architecture

```text
website/public/index.php       Documentation shell and navigation
website/public/docs/*.php      Documentation fragments
website/public/examples/*.php  Interactive example pages
website/public/assets/         CSS, JavaScript and branding assets
website/tests/                 HTTP, routing, asset and security checks
website/dist/                  Generated static export, ignored by Git
```

The shell provides the shared layout, dark/light theme, sidebar, search, table
of contents, copy buttons and client-side navigation. Anilang executes the PHP
fragments through its own compiler and VM; it does not use PHP-FPM, Zend, Node
or Docker.

## Run the website as a user

Build the native CLI or install a release artifact first. From the repository:

```bash
cargo build --release -p anilang-cli
./target/release/anilang serve website/public 127.0.0.1:18080 \
  --max-request-body 1048576 \
  --instruction-limit 100000 \
  --memory-slots 10000
```

Open [http://127.0.0.1:18080/](http://127.0.0.1:18080/) and stop the server
with `Ctrl-C`.

The same command works with an installed `anilang` executable:

```bash
anilang serve website/public 127.0.0.1:18080 \
  --max-request-body 1048576 \
  --instruction-limit 100000 \
  --memory-slots 10000
```

## Develop the website

Contributors need Rust and Cargo. PHP 8.4 is only required when running the
differential oracle; it is not used to serve the site.

Check the entry point:

```bash
cargo build --release -p anilang-cli
./target/release/anilang check website/public/index.php
```

The website is intentionally implemented with the project's supported
PHP-style subset. Keep page content compatible with the runtime and avoid
introducing framework, Composer or reflection dependencies.

## Static export

GitHub Pages cannot keep a native Anilang server process running. For static
hosting, export the site locally:

```bash
./scripts/export-website-static.sh
```

The command:

1. builds or locates the release CLI;
2. starts a temporary local Anilang server;
3. renders every PHP route through Anilang;
4. copies CSS, JavaScript, images and favicon files;
5. writes HTML files to `website/dist/`;
6. creates `.nojekyll` for static hosting.

Preview the export without Anilang:

```bash
python3 -m http.server 18082 --directory website/dist
```

The static export is generated output and is intentionally ignored by Git.

## Validation

Run the complete website validation suite:

```bash
bash website/tests/http-smoke.sh
bash website/tests/static-assets.sh
bash website/tests/routing.sh
bash website/tests/security.sh
```

Or run it through the complete project suite:

```bash
./scripts/anilang-suite.sh --server
```

The tests cover route status codes, PHP execution, static MIME types, favicon,
HEAD responses, query strings, traversal rejection, private paths and
directory-listing protection.

## Deployment boundaries

- GitHub Pages: static documentation export only.
- Dynamic demo: a host capable of running `anilang serve` continuously.
- APT: distributes the native Linux `.deb`, not the website server.
- Windows: receives the native CLI ZIP through release artifacts.

The website build workflow validates and exports the site but does not publish
anything automatically. Publication remains a manual release-owner action.
