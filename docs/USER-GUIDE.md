# Anilang — Manual de usuario

Manual práctico del estado real de Anilang 0.1.0. Las funciones indicadas como
reservadas no deben interpretarse como disponibles.

## 1. Instalación y compilación

Para usuarios finales, instala el binario mediante APT, el `.deb` o el ZIP de
Windows. Rust y Cargo se reservan para contribuidores; PHP CLI 8.4 se usa
exclusivamente como oráculo de las pruebas diferenciales. No se requiere Docker.

En Debian/Ubuntu:

```bash
sudo apt update
sudo apt install anilang
```

La configuración completa del repositorio APT está en `docs/INSTALL.md`.

Para trabajar en el núcleo desde el código fuente:

```bash
cargo build --workspace
cargo test --workspace
cargo build --release -p anilang-cli
./target/release/anilang --version
```

Para instalar el binario en el usuario:

```bash
install -Dm755 target/release/anilang ~/.local/bin/anilang
```

Errores habituales: Cargo ausente implica instalar Rust; un diferencial sin
`php` falla antes de ejecutar; un script inexistente produce error de lectura.

## 2. Primer programa

Guarda como `hello.php`:

```php
<?php
$name = "Anilang";
echo "Hola $name\n";
```

Comprueba, ejecuta y compila:

```bash
anilang check hello.php
anilang run hello.php
anilang compile hello.php
```

`check` informa ubicación de errores; `run` escribe la salida; `compile` muestra
la versión de bytecode y el número de instrucciones. Los fallos de CLI terminan
con código distinto de cero. La etiqueta PHP de apertura es aceptada; no se
promete compatibilidad con toda la gramática PHP.

## 3. Lenguaje disponible

Están cubiertos en el MVP: escalares, strings, operadores, arrays numéricos y
asociativos, variables, funciones con parámetros/retorno y recursión,
condicionales, bucles, `break`, `continue`, `try/catch/finally`, `throw`,
`include`/`require`, namespaces, `new`, propiedades, métodos, `__construct`,
herencia y overrides. Las clases soportan el subconjunto probado, no todo el
modelo dinámico de PHP.

```php
<?php
function fib($n) {
    if ($n < 2) return $n;
    return fib($n - 1) + fib($n - 2);
}
class User {
    public $name;
    function __construct($name) { $this->name = $name; }
    function greet() { return "Hello " . $this->name; }
}
$u = new User("Ada");
echo $u->greet();
```

## 4. Arrays y memoria

Los arrays mantienen claves enteras/string, coerción de claves compatible con
PHP en los casos implementados, orden de inserción, sobrescritura, eliminación
y siguiente clave entera libre. El almacenamiento usa CoW cuando se comparte y
las referencias explícitas/elementales tienen identidad propia. Handles de
RequestContext gestionan recursos y se liberan al finalizar la petición.

```php
$a = []; $a["1"] = "one"; $a[3] = "three"; $a["x"] = 9;
$a[3] = "updated"; unset($a["x"]);
echo count($a);
```

Los ciclos complejos y la recolección avanzada de referencias siguen pendientes.

## 5. Standard Library

El runtime incluye, entre otras funciones probadas, `strlen`, `strpos`, `substr`,
`strtolower`, `strtoupper`, `trim`, `explode`, `implode`, `str_replace`,
`count`, `array_values`, `array_keys`, `array_merge`, `array_push`, `array_pop`,
`array_shift`, `array_unshift`, `array_reverse`, `array_unique`, `array_sum`,
`array_product`, `in_array`, `array_key_exists`, `array_slice`,
`isset`, `empty`, `is_null`, `is_string`, `is_int`, `is_float`, `is_bool`,
`is_array`, `is_object`, `is_resource`, `gettype`, `sprintf`, `json_encode`,
`json_decode`, `json_last_error`, `json_last_error_msg`, `print_r` y `var_dump`.
Sus conversiones y avisos son los del subconjunto Anilang probado, no una copia
completa de todas las extensiones PHP.

## 6. Streams y filesystem

El crate `anilang-streams` y el engine ofrecen `file://`, `php://memory`,
`php://temp`, `php://input` y `php://output`, con lectura/escritura, rewind,
límite de memoria y restricciones de acceso. La integración de recursos es
operativa desde RequestContext; no se debe asumir que todas las APIs de streams
están expuestas como funciones del lenguaje. ZIP/PHAR y APIs avanzadas están
reservadas.

## 7. Servidor HTTP

Uso comprobado:

```bash
target/release/anilang serve examples 127.0.0.1:8080
curl -i http://127.0.0.1:8080/objects.php
curl -i -X POST -d 'name=Ada' http://127.0.0.1:8080/objects.php
```

Opciones disponibles: `--max-request-body N`, `--instruction-limit N` y
`--memory-slots N`. El servidor implementa HTTP/1.1, GET/POST/HEAD, headers,
cookies, sesiones, multipart uploads, temporales de upload y restricciones de
ruta. El document root y la dirección son los dos argumentos posicionales.
`anilang serve --help` no es una ayuda independiente: el CLI lo interpreta como
document root; consulta `anilang --help`/la línea Usage del binario.

HTTP/2 y HTTPS/Rustls aparecen como extensiones reservadas del modelo de
transporte, pero no están conectados al listener ni al CLI. El único transporte
activo y probado en 0.1.0 es HTTP/1.1.

## 8. Workers e aislamiento

Cada request tiene su `RequestContext`, variables, output, errores, recursos y
límites aislados. `WorkerPool` limita concurrencia. No se presentan como
terminados `LocalSet`, VM no-Send, suspensión/continuaciones ni paralelismo de
bytecode compartiendo valores `Rc`.

## 9. CLI

```text
anilang --version
anilang run script.php
anilang check script.php
anilang compile script.php
anilang test
anilang serve [document-root] [address] [--max-request-body N] [--instruction-limit N] [--memory-slots N]
anilang package checksum file
anilang package manifest-check file
anilang package lock-check file
anilang package cache-put artifact
anilang package install-cache checksum destination
anilang package lock-add lockfile package version source checksum
```

## 10. OPcache y paquetes

OPcache reutiliza `Arc<Unit>` dentro del proceso/worker y permite invalidar por
versión/hash/ruta; no es una caché distribuida entre workers.

El gestor local usa identidad `vendor/name`, SemVer, manifiesto determinista,
lockfile, checksum y caché local (`ANILANG_PACKAGE_CACHE`). No descarga de un
registry remoto; esa capacidad queda para otra versión.

## 11. Seguridad

Usa capacidades, restricciones de filesystem, límites de memoria/instrucciones,
aislamiento por request y limpieza de recursos. Es defensa operacional del
runtime, no un sandbox formal contra código nativo o un atacante con acceso al
proceso.

## 12. Diferencial

Con PHP 8.4 instalado:

```bash
./scripts/differential-test.sh
./scripts/phpt-test.sh tests/phpt/basic.phpt
```

Los fixtures PHPT contienen `--FILE--`, `--EXPECT--` y variantes soportadas.
Para añadir uno, conserva la misma semántica y compara primero PHP 8.4; después
ejecuta el fixture individual y la batería completa.

## 13. Suite interactiva completa

```bash
./scripts/anilang-suite.sh
```

El menú permite seleccionar cada categoría con el teclado. También admite
`--all`, `--release`, `--examples`, `--differential`, `--phpt`, `--server` y
`--package` para ejecuciones directas.

## 14. Sitio oficial

La aplicación de dogfooding está en `website/public` y se ejecuta íntegramente
con Anilang:

```bash
cargo build --release -p anilang-cli
./target/release/anilang check website/public/index.php
./target/release/anilang run website/public/index.php
./target/release/anilang serve website/public 127.0.0.1:18080
```

Los assets estáticos se sirven con MIME types nativos y las páginas PHP se
compilan mediante el runtime. No se usa PHP-FPM, Zend, Node ni Docker.
