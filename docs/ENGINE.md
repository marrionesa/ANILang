# Anilang Engine status

The engine coordinates compilation and VM execution for CLI and HTTP requests.
`RequestContext` owns superglobals, limits, streams, resource handles, warnings,
errors, output and request lifecycle. CLI and server execution use the same
engine primitives; each request receives an isolated VM and heap.
