#![allow(unused_crate_dependencies)]
//! Tearing down a context whose heap holds a Map and a live Map iterator in
//! a cycle (through the realm) must finalize the iterator before the Map is
//! dropped: the iterator's finalizer unlocks the Map, so the other order
//! writes into freed memory.

mod common;

use boa_engine::Source;
use common::new_context;

#[test]
fn map_iterator_outlives_map_at_teardown() {
    for _ in 0..20 {
        let mut context = new_context();
        let result = context.eval(Source::from_bytes(
            "var it = new Map([[1, 11], [2, 22]])[Symbol.iterator](); it.next.call({});",
        ));
        assert!(result.is_err(), "`next` on a non-iterator must throw");
    }
}
