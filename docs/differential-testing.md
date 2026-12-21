# Testing diferencial

`scripts/differential-test.sh` ejecuta cada fixture con PHP CLI y el ejecutable
release de Anilang. No compila ni usa `cargo run` durante la comparación.

Primero genera el binario:

```bash
cargo build --release -p anilang-cli
```

Después ejecuta:

```bash
ANILANG_BIN=target/release/anilang ./scripts/differential-test.sh
```

`ANILANG_BIN` permite seleccionar explícitamente otro ejecutable ya compilado.

- `stdout` se compara byte a byte.
- Los códigos de salida se comparan exactamente.
- `stderr` se captura para diagnóstico y se muestra mediante `diff` cuando una
  fixture falla; no se usa todavía como criterio estricto porque PHP puede emitir
  warnings de compatibilidad que Anilang aún no replica.
- `STRICT_STDERR=1 ./scripts/differential-test.sh` activa la comparación estricta
  de `stderr` para fixtures que exijan equivalencia completa.
- No se aplica normalización silenciosa a stdout ni a los códigos de salida.

El harness `.phpt` añade soporte para `--TEST--`, `--FILE--`, `--EXPECT--`,
`--EXPECTF--`, `--EXPECTREGEX--`, `--SKIPIF--` y `--INI--`.

Para medir rendimiento comparativo se usa `scripts/benchmark-compare.sh`, que
ejecuta el binario CLI release y evita incluir el coste de compilación de Cargo.
