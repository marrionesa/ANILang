# Anilang VM

The VM is stack-based, owns variables and an output buffer, and executes compiled
units without invoking PHP. It supports arithmetic, comparisons, ordered arrays,
references, objects, properties, constructors, methods, native calls,
conditionals, loops, `break` and `continue`.

Runtime errors from user functions retain diagnostic context. A failing nested
call appends each function frame and, when the unit came from a file, its source
path, for example:

```text
strlen expects a string
  at function inner (/path/script.php)
  at function outer (/path/script.php)
```
