//! Tests for the `Trace` derive macro.

#![allow(unused_crate_dependencies)]

#[test]
fn trace_rejects_user_drop() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/trace/*.rs");
}
