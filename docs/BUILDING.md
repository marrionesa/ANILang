# Compilar Anilang desde cero

![Anilang development](../assets/branding/anilang-icon.png)

Esta guía es para contribuidores y mantenedores. Los usuarios finales deben
preferir los artefactos de release descritos en `docs/INSTALL.md`.

Requisitos:

- Rust estable con `cargo`.
- PHP CLI 8.4 para las pruebas diferenciales.
- En Linux, `dpkg-deb` y `sha256sum` si se van a generar artefactos `.deb`.

Desde la raíz del repositorio:

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo fmt --all -- --check
```

Para generar el binario optimizado:

```bash
cargo build --release -p anilang-cli
./target/release/anilang --version
```

Para generar los artefactos Linux locales:

```bash
./scripts/build-release-artifacts.sh
./scripts/validate-release-artifacts.sh
```

El script local genera el `.deb` y el tarball Linux. El ZIP de Windows se
construye en el workflow de release sobre `windows-latest`; no se debe asumir
que el binario Windows puede producirse desde este script Linux.
