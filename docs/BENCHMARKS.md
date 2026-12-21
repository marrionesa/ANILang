# Anilang — benchmark del ejecutable CLI

Estos resultados miden el comportamiento que experimenta un usuario al
ejecutar el binario release de Anilang. No son benchmarks internos de crates ni
deben interpretarse como una comparación universal entre máquinas.

## Metodología

El benchmark oficial se ejecuta después de compilar el binario optimizado:

```bash
cargo build --release -p anilang-cli
BENCH_ITERATIONS=10 ./scripts/benchmark-cli.sh
```

También puede ejecutarse mediante:

```bash
BENCH_ITERATIONS=10 ./scripts/benchmark.sh
```

El script usa directamente `target/release/anilang` (o `ANILANG_BIN` si se
indica otra ruta). No compila durante la medición. Cada muestra incluye el
arranque completo del proceso CLI, la compilación del script y su ejecución.

## Resultado local reproducible

Última ejecución local con `BENCH_ITERATIONS=10`, sobre el binario release
actual. Los tiempos están expresados en milisegundos por ejecución completa:

| Fixture | Media | Mínimo | Máximo |
|---|---:|---:|---:|
| `hello.php` | 3.523 ms | 1.415 ms | 7.136 ms |
| `arithmetic.php` | 3.852 ms | 1.693 ms | 7.466 ms |
| `arrays.php` | 7.143 ms | 5.675 ms | 8.306 ms |
| `user-functions.php` | 7.641 ms | 6.816 ms | 8.436 ms |
| `objects.php` | 7.469 ms | 6.476 ms | 8.690 ms |

Los valores deben actualizarse ejecutando el comando anterior en la máquina
que genera la release. No se deben copiar resultados de otra arquitectura o
de otra versión del binario.

## Comparación con PHP 8.4

Para comparar el mismo fixture usando el binario release ya compilado:

```bash
cargo build --release -p anilang-cli
ANILANG_BIN=target/release/anilang \
  ./scripts/benchmark-compare.sh examples/arithmetic.php
```

El script usa `/usr/bin/time` para mostrar tiempo real, usuario, sistema y
memoria máxima. PHP 8.4 es únicamente el oráculo diferencial; Anilang se
ejecuta con su propio compilador y VM.

## Interpretación

- Estas cifras incluyen el coste de iniciar el CLI y compilar cada archivo.
- No representan el rendimiento de una VM persistente o de OPcache.
- El servidor HTTP y la concurrencia deben medirse con pruebas separadas.
- Las comparaciones solo son válidas si se usan el mismo fixture, límites,
  arquitectura y versión del binario.
- Una optimización no se considera demostrada sin repetir la medición y
  conservar el comando y el entorno utilizados.

Los benchmarks Criterion internos pueden seguir utilizándose para perfilar
componentes concretos, pero no sustituyen a esta medición del ejecutable y no
son los números oficiales de experiencia de usuario.
