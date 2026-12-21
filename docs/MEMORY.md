# Anilang memory status

`anilang-memory` provides the request-owned `RequestHeap` handle store.
`anilang-value` provides scalar values, ordered arrays, Copy-on-Write arrays,
references, basic objects and resource handles. Request teardown and stream
resource ownership are implemented by the engine. Full automatic cycle
collection is not part of the 0.1.0 memory model; circular graphs must not be
treated as a general garbage-collected object system.
