# Anilang Compiler

The compiler performs lexing, recursive descent/Pratt parsing, compiler-owned
HIR lowering and generation of immutable versioned bytecode. `compile_with_diagnostics`
exposes source-aware diagnostics and source maps retain instruction byte ranges
with associated source paths. Advanced language features remain tracked in the
roadmap.
