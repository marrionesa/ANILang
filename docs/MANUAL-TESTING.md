# Anilang — Manual de pruebas manuales

Batería reproducible para el equipo. Ejecutar desde la raíz y detener cualquier
servidor al terminar su caso.

## A. Puerta de compilación

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo build --workspace --release
./target/release/anilang --version
```

Esperado: todos los comandos terminan con código 0 y la versión es `0.1.0`.

## B. CLI y compilador

```bash
./target/release/anilang check examples/objects.php
./target/release/anilang compile examples/objects.php
./target/release/anilang run examples/objects.php
```

Esperado: check sin errores, bytecode reportado y salida que contiene `1` y
`Hello Ada`. Probar también un fichero con un error sintáctico: debe devolver
código no cero y ubicación de archivo/línea/columna.

## C. Lenguaje, arrays y objetos

```bash
cargo test -p anilang-value
cargo test -p anilang-memory
cargo test -p anilang-compiler
cargo test -p anilang-vm
./target/release/anilang run examples/objects.php
```

Verificar manualmente: claves enteras/string, sobrescritura, `unset`, orden de
inserción, CoW, referencias, funciones recursivas, constructor, `$this`, método
heredado y override.

## D. Engine y recursos

```bash
cargo test -p anilang-engine
cargo test -p anilang-streams
cargo test -p anilang-stdlib
```

Comprobar que los tests cubren output buffer, límites, `php://memory`,
`php://temp`, `file://`, recursos y liberación al cerrar un RequestContext.

## E. Servidor HTTP

En una terminal:

```bash
./target/release/anilang serve examples 127.0.0.1:18080 \
  --max-request-body 1048576 --instruction-limit 100000 --memory-slots 10000
```

En otra:

```bash
curl -i http://127.0.0.1:18080/objects.php
curl -i -X HEAD http://127.0.0.1:18080/objects.php
curl -i -X POST -d 'name=Ada' http://127.0.0.1:18080/objects.php
```

Esperado: respuesta HTTP válida, GET/HEAD diferenciables, POST limitado y
document root respetado. Probar una ruta fuera del root y un cuerpo superior al
límite: deben rechazarse sin leer archivos arbitrarios.

## F. Diferencial PHP 8.4

```bash
php -v
./scripts/differential-test.sh
./scripts/phpt-test.sh tests/phpt/basic.phpt
```

Esperado: todos los fixtures aplicables pasan. Un nuevo fixture debe pasar en
PHP 8.4 y después en Anilang; registrar cualquier diferencia en vez de ocultarla.

## G. Package Manager local

```bash
./target/release/anilang package checksum examples/objects.php
```

Para probar manifiesto y lockfile, crea dos ficheros temporales siguiendo el
formato de `docs/PACKAGE-FORMAT.md` y ejecuta:

```bash
./target/release/anilang package manifest-check /ruta/al/manifest
./target/release/anilang package lock-check /ruta/al/anilang.lock
```

Si se prueba la caché, usar un directorio temporal explícito:

```bash
ANILANG_PACKAGE_CACHE=/tmp/anilang-test-cache \
  ./target/release/anilang package cache-put examples/objects.php
```

Esperado: checksum determinista y validación de manifiesto/lockfile. No probar
registry remoto: no forma parte del release actual.

## H. Seguridad y regresión final

Repetir la batería A después de cualquier cambio de límites, servidor o memoria.
Confirmar que no se introdujo `unsafe` en el núcleo Rust, que los errores no
exponen rutas fuera de la política configurada y que cada request limpia sus
recursos. La ausencia de crash no demuestra sandbox contra código hostil.

## Criterio de aceptación

La release local es aceptable cuando A–J pasan, no hay diferencias
diferenciales no justificadas, los controles de seguridad y website dogfooding
son correctos y las limitaciones de la documentación interna siguen reflejadas
en la documentación pública.

## I. Suite automatizada interactiva

```bash
./scripts/anilang-suite.sh
```

Opciones directas: `--all`, `--release`, `--examples`, `--differential`,
`--phpt`, `--server` y `--package`. La prueba HTTP levanta un servidor temporal
en `127.0.0.1:18080`, realiza una petición y lo detiene al terminar.

## J. Website dogfooding

La batería `website/tests/` comprueba la homepage, documentación, ejemplos,
assets, routing, HEAD, Content-Length, 404 y límites de seguridad:

```bash
bash website/tests/http-smoke.sh
bash website/tests/static-assets.sh
bash website/tests/routing.sh
bash website/tests/security.sh
```
