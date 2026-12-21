# Instalación de Anilang

La instalación recomendada para usuarios finales será mediante el repositorio
APT oficial de AnimaOS. No requiere Rust, Cargo, Docker ni PHP para ejecutar
programas.

## Debian-family Linux mediante APT

El canal mostrado usa actualmente la distribución Debian `trixie`. Comprueba
que tu sistema sea compatible con ese canal antes de añadirlo; no sustituyas
automáticamente el codename de Ubuntu por `trixie`.

### 1. Añadir el repositorio

```bash
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://anima-oss.github.io/apt/anima-archive-keyring.gpg \
  -o /etc/apt/keyrings/anima-archive-keyring.gpg
sudo chmod 0644 /etc/apt/keyrings/anima-archive-keyring.gpg
echo "deb [arch=amd64 signed-by=/etc/apt/keyrings/anima-archive-keyring.gpg] https://anima-oss.github.io/apt trixie main" \
  | sudo tee /etc/apt/sources.list.d/anima-oss.list
```

### 2. Instalar Anilang

```bash
sudo apt update
sudo apt install anilang
```

Para otras versiones de Debian o Ubuntu, usa el `.deb` o el tarball compatible
con tu sistema cuando esté disponible.

## Instalación manual

Las releases también incluyen un `.deb` y un tarball Linux con checksums.
Windows recibe un ZIP con `anilang.exe`.

## Contribuidores

Para trabajar en el núcleo sí se utiliza Cargo:

```bash
git clone <repositorio-de-anilang>
cd Anilang
cargo build --workspace
cargo test --workspace
cargo build --release -p anilang-cli
install -Dm755 target/release/anilang ~/.local/bin/anilang
```

Comandos principales:

```bash
anilang run script.php
anilang check script.php
anilang serve public 127.0.0.1:8080
```

PHP CLI 8.4 es necesario únicamente para el oráculo diferencial:
`./scripts/differential-test.sh`.
