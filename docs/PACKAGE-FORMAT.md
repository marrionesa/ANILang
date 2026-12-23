# Formato local de paquetes Anilang

## Identidad

Cada paquete usa un identificador estable `vendor/name` y una versión SemVer.
El manifiesto local declara `name`, `version`, `entry` y `dependencies`. El
primer formato serializado de Anilang es deliberadamente sencillo y determinista:

```text
name=vendor/package
version=1.2.3
entry=src/main.ani
dependencies=vendor/core=^1.0.0;vendor/util=>=2.0.0,<3.0.0
```

La API `PackageManifest::encode/decode` valida este formato. El formato de
texto determinista es el formato soportado en 0.1.0; una futura versión podrá
ofrecer `anilang.toml` como representación de usuario sin cambiar el modelo
interno.

La entrada nativa recomendada usa la extensión `.ani`. Los paquetes heredados
pueden seguir declarando una entrada `.anil`, y los paquetes PHP compatibles
pueden usar `.php`.

## Dependencias

Las dependencias se expresan como restricciones SemVer (`^1.2`, `>=1.2,<2.0`)
y el resolver local las procesa transitivamente. Rechaza ciclos y conflictos
sin solución válida; no descarga paquetes de la red.

## Lockfile

`anilang.lock` registra la versión exacta resuelta, la fuente del paquete y su
checksum. Las operaciones locales reproducibles consumen el lockfile sin volver
a seleccionar versiones compatibles.

Este documento define el formato implementado por el gestor local. No define ni
implementa un registry remoto, descarga de red o publicación de paquetes.
