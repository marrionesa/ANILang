# Diseño de registry de Anilang

El registry futuro será un servicio de solo distribución de artefactos, separado
del runtime. Cada respuesta deberá incluir identidad, versión, URL de artefacto,
checksum SHA-256 y metadatos de licencia.

El cliente verificará el checksum antes de insertar bytes en `LocalCache`; el
lockfile conservará la fuente exacta y el checksum. El registry no ejecutará
scripts ni resolverá dependencias por el cliente: esa resolución seguirá siendo
responsabilidad de `DependencyGraph`.

La implementación de red y publicación queda pendiente; este documento solo
define el contrato para mantener el núcleo independiente del proveedor.
