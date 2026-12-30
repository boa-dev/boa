# V8 Benchmarks

These benchmarks were copied from https://chromium.googlesource.com/v8/v8/+/52ab610bd13/benchmarks/

## Running each suite on its own

The Criterion benchmarks in `benches/` run these files in-process. To run each suite in its
own `boa` process and get the scores, instructions per cycle (`perf stat`, Linux only) and
garbage collector statistics side by side, use the `v8-bench` script:

```shell
cargo build --release --bin boa --features gc-stats
cargo run -p scripts --bin v8-bench -- --runs 5
```

Pass suite names (for example `richards splay`) to run only those, `--boa <PATH>` to test
another binary and `--json <PATH>` to keep every run's raw results. `--help` lists the options.
The GC columns only appear when `boa` was built with the `gc-stats` feature.
