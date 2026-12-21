# Informe técnico del MVP 0.1.0

El MVP 0.1.0 es una distribución experimental orientada a ejecutar programas
mediante un binario nativo. Incluye compilador propio, lexer, parser, HIR,
bytecode versionado, VM, valores PHP híbridos, heap por petición, funciones de
usuario, objetos básicos, standard library inicial, streams, servidor HTTP/1.1
y CLI.

## Qué está demostrado

- El código fuente se transforma en bytecode propio y no se delega a Zend.
- La VM ejecuta variables, funciones, recursión, arrays, excepciones y control
  de flujo con frames y diagnósticos.
- Los arrays ordenados implementan claves integer/string, coerción compatible
  en los casos probados, Copy-on-Write y referencias.
- Cada petición tiene un `RequestContext` aislado con output, recursos,
  superglobales, límites de memoria e instrucciones.
- El servidor HTTP sirve scripts y assets con límites, canonicalización de
  rutas, MIME types y protección contra traversal.
- La CLI permite comprobar, compilar y ejecutar ejemplos reales.
- Las pruebas diferenciales comparan el subconjunto soportado con PHP 8.4.

## Qué no afirma este informe

Este MVP no es un reemplazo completo de PHP, no es un sandbox formal contra
código hostil y no ofrece compatibilidad general con extensiones o frameworks.
Composer, Reflection, Symfony, Laravel, WordPress, HTTP/2, TLS/Rustls,
continuations y registry remoto de paquetes quedan fuera de 0.1.0.

## Validación reproducible

La validación se ejecuta con `cargo test --workspace`, Clippy, rustfmt,
`scripts/differential-test.sh`, `scripts/anilang-suite.sh --all` y las pruebas
HTTP de `website/tests/`. Las capacidades pendientes permanecen marcadas en el
roadmap interno y no se presentan como terminadas en este informe.

El informe describe el estado técnico de la implementación; no constituye una
garantía de compatibilidad, seguridad o rendimiento para producción.
