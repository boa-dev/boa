//! Tests for optional values in `TryFromJs` derive.

#![allow(unused_crate_dependencies)]

mod common;

use boa_engine::Source;
use boa_engine::value::TryFromJs;
use common::new_context;

#[derive(PartialEq, Eq, TryFromJs)]
struct Deserialize {
    required: String,
    optional: Option<String>,
}

#[test]
fn optional_missing_try_from_js() {
    let mut context = new_context();
    let value = context
        .eval(Source::from_bytes(
            r#"
            let empty = {
                "required":"foo",
            };
            empty
        "#,
        ))
        .unwrap();

    let deserialized: Deserialize = value.try_js_into::<Deserialize>(&mut context).unwrap();
    assert_eq!(deserialized.required, "foo");
    assert_eq!(deserialized.optional, None);
}

#[test]
fn optional_try_from_js() {
    let mut context = new_context();
    let value = context
        .eval(Source::from_bytes(
            r#"
            let empty = {
                "required": "foo",
                "optional": "bar",
            };
            empty
        "#,
        ))
        .unwrap();

    let deserialized: Deserialize = value.try_js_into::<Deserialize>(&mut context).unwrap();
    assert_eq!(deserialized.required, "foo");
    assert_eq!(deserialized.optional, Some("bar".to_string()));
}

#[test]
fn required_missing_try_from_js() {
    let mut context = new_context();
    let value = context
        .eval(Source::from_bytes(
            r"
            let value = {};
            value
        ",
        ))
        .unwrap();

    assert!(
        value.try_js_into::<Deserialize>(&mut context).is_err(),
        "foo"
    );
}
