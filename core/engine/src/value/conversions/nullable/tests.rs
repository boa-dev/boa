use crate::value::TryIntoJs;
use boa_engine::value::Nullable;
use boa_engine::{Context, RawResult, RawValue};

#[test]
fn not_null() {
    let context = &mut Context::default();
    let v: Nullable<i32> = RawValue::new(42)
        .try_js_into(context)
        .expect("Failed to convert value from js");

    assert!(!v.is_null());
    assert!(v.is_not_null());
    assert_eq!(v, Nullable::NonNull(42));

    assert_eq!(v.try_into_js(context).unwrap(), RawValue::new(42));
}

#[test]
fn null() {
    let context = &mut Context::default();
    let v: Nullable<i32> = RawValue::null()
        .try_js_into(context)
        .expect("Failed to convert value from js");

    assert!(v.is_null());
    assert!(!v.is_not_null());
    assert_eq!(v, Nullable::Null);

    assert_eq!(v.try_into_js(context).unwrap(), RawValue::null());
}

#[test]
fn invalid() {
    let context = &mut Context::default();
    let v: RawResult<Nullable<i32>> = RawValue::undefined().try_js_into(context);

    assert!(v.is_err());
}
