# Ecosistema de paquetes independiente

Anilang mantiene su propio flujo de paquetes mediante `anilang-package`:

- identidad `vendor/name` y versiones SemVer;
- lockfile determinista con fuente y checksum;
- caché local verificada por SHA-256;
- resolución de dependencias con detección de ciclos;
- comandos CLI locales para checksums, lockfiles e instalación desde caché.

Este diseño no interpreta `composer.json`, no ejecuta Composer y no requiere un
registry externo. La compatibilidad con Composer queda fuera del núcleo y solo
podrá añadirse como adaptador explícito en el futuro.
