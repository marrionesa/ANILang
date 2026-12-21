# Diseño de ciclos y ownership en Anilang

## Modelo actual

Cada petición posee un `RequestHeap`. Las variables y los frames guardan
`HeapHandle`, y cada handle contiene un índice de slot y una generación. Al
liberar un slot, la generación aumenta; por eso un handle antiguo no puede
acceder por accidente a un valor reutilizado.

`Value::Array` usa almacenamiento compartido con copia al escribir. Las
referencias explícitas usan `ReferenceCell`, cuya identidad procede de un
`Rc<RefCell<Value>>`. Un array puede contener una referencia a sí mismo o a
otro array, formando un ciclo de ownership indirecto.

## Final de petición actual

`RequestHeap::Drop` recorre los valores que siguen en slots y los valores
retirados. Mantiene un conjunto de identidades visitadas y sustituye por
`Null` el contenido de cada `ReferenceCell` visitada. Esto rompe los ciclos
antes de liberar las referencias Rust y evita que una petición retenga su
grafo de valores después de terminar.

El recorrido es idempotente: una celda compartida se procesa una sola vez.
Los handles de heaps distintos no son intercambiables y los handles liberados
siguen siendo inválidos aunque su slot se reutilice.

## Evolución prevista

El recolector futuro puede conservar el mismo API de handles y añadir un
contador de referencias externas por slot. En cada petición se construiría un
grafo de aristas entre arrays, referencias y recursos; los nodos sin raíces
externas se marcarían como candidatos y se recogerían por componentes
fuertemente conexas. Las raíces serían variables globales, locales activas,
temporales de la VM y recursos registrados por el contexto de petición.

La implementación deberá mantener estas reglas:

1. ningún handle liberado vuelve a ser válido;
2. un `ReferenceCell` conserva identidad mientras exista una raíz o una arista
   viva hacia ella;
3. el límite de memoria cuenta slots, almacenamiento compartido y recursos;
4. la destrucción de una petición debe ser determinista y aislar todos sus
   valores de la siguiente petición;
5. el recolector no dependerá de `unsafe` ni de memoria global compartida.

Hasta que exista `RequestContext` y el registro completo de recursos, el
recorrido de `Drop` seguirá siendo el mecanismo de cierre de ciclos.
