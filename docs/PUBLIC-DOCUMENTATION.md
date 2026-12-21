# Public documentation policy

This document defines which project documentation belongs in the public Anilang
repository.

## Public documentation

The following material is intended for users, contributors and reviewers:

- `README.md`: public project entry point and installation overview.
- `docs/INSTALL.md`: user and contributor installation paths.
- `docs/USER-GUIDE.md`: supported language and runtime behavior.
- `docs/LANGUAGE.md` and `docs/CLI.md`: language and command-line summaries.
- `docs/MVP-REPORT.md`: technical report of the 0.1.0 implementation.
- `docs/COMPATIBILITY.md`: supported and excluded compatibility surface.
- `docs/ARCHITECTURE.md`, `COMPILER.md`, `BYTECODE.md`, `VM.md`,
  `ENGINE.md` and `MEMORY.md`: implementation architecture.
- `docs/SERVER.md`, `SECURITY.md`, `CONCURRENCY.md` and `TESTING.md`:
  operational and validation documentation.
- `docs/MANUAL-TESTING.md`, `docs/differential-testing.md` and
  `docs/security-limits.md`: reproducible test and security procedures.
- `docs/PACKAGE-FORMAT.md`, `PACKAGE-ECOSYSTEM.md` and `PACKAGE-REGISTRY.md`:
  local package behavior and the explicitly future registry contract.
- `docs/memory-cycle-collection.md`: memory ownership and cycle behavior.
- `docs/BENCHMARKS.md`: executable benchmark methodology and recorded results.
- `docs/RELEASE.md` and `docs/PUBLICATION.md`: distribution process.
- `docs/ROADMAP.md`: public, high-level roadmap summary.
- `docs/VISION.md` and `docs/BRANDING.md`: project direction and identity.
- `website/README.md` and `website/TESTING.md`: website development notes.

The public MVP report is professional documentation when it clearly separates
implemented behavior, tested scope and planned work. It must not describe a
future feature as available or imply full PHP/framework compatibility.

## Private documentation

The following files are private working material and must not enter the public
repository:

- `MIS_NOTAS.md`: detailed internal execution checklist.
- `doc_PRIVADO.md`: private audit and release notes.

They are excluded by `.gitignore` and are intentionally not referenced from
the public documentation.

## Generated and local-only content

The following content is generated or local-only and is not part of the source
push:

- `target/` and `website/dist/`;
- release artifacts under `target/release-artifacts/`;
- logs, coverage output, editor metadata and local environment files;
- temporary package files and checksums outside the release directory.

The public file inventory is regenerated with:

```bash
./scripts/public-inventory.sh
./scripts/public-release-check.sh
```
