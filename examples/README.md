# Examples of usage for `boa_engine`

In this crate you can find examples of the usage of the Boa JavaScript engine. The simplest
example can be found in the [loadstring.rs](./src/bin/loadstring.rs) file. A similar example
that uses JavaScript stored in a file can be found in [loadfile.rs](./src/bin/loadfile.rs).

You can also find examples of specific Rust APIs for arrays, maps, sets, typed arrays and much
more.

## Handles

The handles `boa_engine` gives you (`JsValue`, `JsObject`, `JsFunction`, `Module`, `Realm`, …)
are rooted: each one keeps its JavaScript value alive and follows it when the garbage collector
moves it, so you can keep them in Rust locals and structs across `eval`, `run_jobs` and any other
call. Dropping the last handle lets the value be collected.

A handle stored *inside* a value the collector manages (the data of a `#[boa_class]`, the
captures of a closure, a `JsData` field) must be a `Traced<T>` instead: the collector traces it
through its owner, so a cycle through it can still be collected. Call `traced.root(context)` to
use it. [closures.rs](./src/bin/closures.rs) and [classes.rs](./src/bin/classes.rs) show both.
