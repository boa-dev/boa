#![allow(unused_crate_dependencies, missing_docs)]

//! Tests for the inline caches that back global `var` bindings.

use boa_engine::{Context, JsValue, Source};

fn eval(source: &str) -> String {
    let mut context = Context::default();
    context
        .eval(Source::from_bytes(source))
        .unwrap()
        .display()
        .to_string()
}

#[test]
fn write_after_cache_is_warm() {
    assert_eq!(
        eval(
            r"
            var x = 0;
            for (let i = 0; i < 1000; i++) {
                x += 1;
            }
            x;
            "
        ),
        "1000"
    );
}

#[test]
fn non_writable_is_not_overwritten_after_cache_is_warm() {
    assert_eq!(
        eval(
            r#"
            var x = 1;
            x = 2;
            Object.defineProperty(globalThis, "x", { writable: false });
            x = 3;
            x;
            "#
        ),
        "2"
    );
}

#[test]
fn adding_globals_does_not_invalidate_cached_slot() {
    assert_eq!(
        eval(
            r"
            var a = 1;
            a = a + 1;
            var b = 2;
            var c = 3;
            a + b + c;
            "
        ),
        "7"
    );
}

#[test]
fn deleted_global_is_recreated_sloppily() {
    assert_eq!(
        eval(r#"eval("var x = 1"); x = x + 1; delete globalThis.x; x = 7; x;"#),
        "7"
    );
}

#[test]
fn with_environment_still_shadows_global() {
    assert_eq!(
        eval(
            r"
            var x = 1;
            x = x + 1;
            var o = { x: 10 };
            with (o) { x = x + 5; }
            [x, o.x].join();
            "
        ),
        "\"2,15\""
    );
}

#[test]
fn strict_assignment_to_undeclared_global_throws() {
    let mut context = Context::default();
    let error = context
        .eval(Source::from_bytes(br#""use strict"; undeclared = 1;"#))
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("cannot assign to uninitialized global property `undeclared`"),
        "unexpected error: {error}"
    );
}

#[test]
fn global_var_holds_values_of_every_type() {
    let mut context = Context::default();
    let value: JsValue = context
        .eval(Source::from_bytes(
            br#"
            var x = { a: 1 };
            x = [1, 2, 3];
            x = "string";
            x;
            "#,
        ))
        .unwrap();
    assert_eq!(value, JsValue::from(boa_engine::js_string!("string")));
}
