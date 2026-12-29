//! Tests for the `Trace` derive on the oscars backend.

#![cfg(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))]
#![allow(unused_crate_dependencies)]

#[test]
fn trace_rejects_user_drop() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/trace/*.rs");
}
