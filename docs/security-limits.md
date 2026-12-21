# Anilang — límites de seguridad actuales

## Límites aplicados

- `filesystem_root`: restringe la apertura de archivos a una raíz configurada y rechaza rutas fuera de ella.
- `max_request_body`: rechaza peticiones HTTP cuyo cuerpo supera el límite configurado.
- `instruction_limit`: detiene la ejecución cuando la VM excede el número de instrucciones permitido.
- `heap_slot_limit`: limita los slots asignables por el heap de una petición.
- `read_limit` y `write_limit`: limitan los bytes acumulados por contexto al leer y escribir streams.
- Los streams y variables pertenecen a su `RequestContext`; no se reutilizan entre peticiones.
- Los descriptores ZIP/PHAR son metadata pasiva: no ejecutan stubs ni deserializan manifiestos implícitamente.
- La resolución del servidor rechaza path traversal fuera del document root.

## Límites todavía pendientes

Los límites de profundidad y tamaño de `unserialize` siguen pendientes porque todavía no
existe esa API en el runtime. La seguridad PHAR pasiva sí está aplicada: abrir o describir
un archivo no implica ejecución ni deserialización.
