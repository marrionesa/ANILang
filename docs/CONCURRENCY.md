# Anilang concurrency model

The server currently uses a bounded `WorkerPool`. Each accepted connection must
acquire one execution slot before its Hyper handler starts. The slot is released
when the connection finishes, so active and pending handler execution cannot grow
without bound.

Every handler creates a fresh `RequestContext` and VM. Globals, output buffers,
warnings, errors, streams and heaps are therefore request-local. The current VM
contains `Rc<RefCell<...>>` values and is intentionally not transported between
threads.

The following roadmap items remain deliberately separate:

- Tokio `LocalSet` workers and a non-`Send` VM transport require dedicated worker
  runtimes rather than spawning the VM across Tokio tasks.
- Shared bytecode between workers requires an immutable, `Send + Sync` compiled
  representation; current PHP values in constants still use request-local cells.
- Suspension, `PendingOperation`, `ResumePoint` and transparent async I/O require
  a resumable VM instruction boundary and are not implied by HTTP concurrency.
