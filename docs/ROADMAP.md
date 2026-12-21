# Roadmap

The MVP roadmap items for compiler, values, VM, engine, HTTP/1.1 server,
differential testing and baseline performance are implemented and tracked in
the internal engineering roadmap. Remaining work is advanced runtime architecture, resource APIs,
continuations, concurrent bytecode sharing and security features not yet exposed
by the language.

The 0.1.0 release work prioritizes native Linux and Windows artifacts, Debian
packaging, APT distribution, checksums, installation tests and user-facing
documentation. crates.io publication is intentionally deferred until the
library APIs stabilize.

The package manager MVP is implemented with local cache, checksums, lockfiles and
dependency graph resolution. Remote registry integration remains future work.

HTTP/2 and TLS/Rustls are currently architectural placeholders only. The
release server exposes and tests HTTP/1.1; enabling encrypted or HTTP/2
listeners requires separate implementation, configuration and integration
tests.
