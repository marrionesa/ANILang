# Architecture

Source flows through `anilang-syntax`, compiler-owned HIR, immutable versioned
bytecode, `anilang-vm`, and `anilang-engine`. Request state is owned by an
execution instance; it is not global runtime state. CLI and native HTTP/1.1
server are frontends over the same engine. Values, memory, streams, PHP
compatibility, package management and differential testing are independent
workspace crates with request isolation where stateful resources are involved.
