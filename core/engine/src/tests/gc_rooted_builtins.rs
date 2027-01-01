//! The typed wrappers held in Rust locals across a collection and collected
//! once dropped, and a safepoint collection under a builtin's frame.

use super::gc::churn;
use super::{allocate_garbage, collect_at_safepoint, small_pages_context};

use crate::{Context, Source, builtins::promise::PromiseState, context::CollectKind, js_string};
use crate::{
    JsArray, JsFunction, JsObject, JsPromise, JsValue,
    object::{WeakJsObject, builtins::JsMap},
};

/// A function created by `source`, rooted at the call.
fn function(source: &str, context: &mut Context) -> JsFunction {
    context
        .eval(Source::from_bytes(source))
        .expect("eval function")
        .as_function()
        .expect("a function")
}

#[test]
fn array_survives_collection() {
    let context = &mut small_pages_context();
    allocate_garbage(context, 200);
    let array = JsArray::from_iter([1, 2, 3].map(JsValue::from), context);
    let weak = WeakJsObject::new(&array, context);
    allocate_garbage(context, 200);

    churn(context);

    array.push(4, context).expect("push");
    assert_eq!(array.length(context).expect("length"), 4);
    assert_eq!(array.at(0, context).expect("at"), JsValue::from(1));
    assert_eq!(
        array.join(None, context).expect("join"),
        js_string!("1,2,3,4")
    );

    drop(array);
    collect_at_safepoint(context);
    assert!(!weak.is_upgradable(context));
}

#[test]
fn function_call_survives_collection() {
    let context = &mut small_pages_context();
    let add = function("(function (a, b) { return a + b; })", context);
    let typed = add.clone().typed::<(i32, i32), i32>();
    let weak = WeakJsObject::new(&add, context);

    churn(context);

    let sum = add
        .call(&JsValue::undefined(), &[2.into(), 3.into()], context)
        .expect("call");
    assert_eq!(sum, JsValue::from(5));
    assert_eq!(typed.call(context, (4, 5)).expect("typed call"), 9);

    drop((add, typed));
    collect_at_safepoint(context);
    assert!(!weak.is_upgradable(context));
}

#[test]
fn promise_resolution_survives_collection() {
    let context = &mut small_pages_context();
    let (promise, resolvers) = JsPromise::new_pending(context);
    let double = function("(x => x * 2)", context);
    let doubled = promise.then(Some(double), None, context).expect("then");
    let weak = WeakJsObject::new(&doubled, context);

    churn(context);

    assert_eq!(promise.state(), PromiseState::Pending);
    resolvers
        .resolve
        .call(&JsValue::undefined(), &[7.into()], context)
        .expect("resolve");
    context.run_jobs().expect("run jobs");

    assert_eq!(doubled.state(), PromiseState::Fulfilled(14.into()));

    drop((promise, resolvers, doubled));
    collect_at_safepoint(context);
    assert!(!weak.is_upgradable(context));
}

#[test]
fn map_survives_collection() {
    let context = &mut small_pages_context();
    let map = JsMap::new(context);
    let weak = WeakJsObject::new(&map, context);
    for i in 0..10 {
        let value = JsObject::with_null_proto(context);
        value.set(js_string!("i"), i, true, context).expect("set i");
        map.set(i, value, context).expect("map set");
        allocate_garbage(context, 50);
    }

    churn(context);

    assert_eq!(map.get_size(context).expect("size"), JsValue::from(10));
    let value = map
        .get(3, context)
        .expect("map get")
        .into_object()
        .expect("an object");
    assert_eq!(
        value.get(js_string!("i"), context).expect("get i"),
        JsValue::from(3)
    );

    let mut keys = Vec::new();
    map.for_each_native(|key, value| {
        assert!(value.is_object());
        keys.push(key);
        Ok(())
    })
    .expect("for each");
    assert_eq!(keys, (0..10).map(JsValue::from).collect::<Vec<_>>());

    let weak_value = WeakJsObject::new(&value, context);
    drop((map, value));
    collect_at_safepoint(context);
    assert!(!weak.is_upgradable(context));
    assert!(!weak_value.is_upgradable(context));
}

/// Registers `gc()`, which asks for a collection through `safepoint` from
/// inside whatever native frame calls it. Under that frame it only defers it
/// to a later safepoint.
fn register_collecting_gc(context: &mut Context) {
    let gc = crate::NativeFunction::from_fn_ptr(|_, _, context| {
        context.request_collect(CollectKind::Full);
        context.safepoint();
        Ok(JsValue::undefined())
    });
    context
        .register_global_callable(js_string!("gc"), 0, gc)
        .expect("register gc");
}

/// `map`'s result array lives only in its Rust local while the callback
/// runs. A `gc()` in the callback must not free it. Run with
/// `OSCARS_POISON_FREED=1 OSCARS_VERIFY_HEAP=1`.
#[test]
fn safepoint_inside_map_callback_keeps_result_array() {
    let context = &mut Context::default();
    register_collecting_gc(context);
    let value = context
        .eval(Source::from_bytes(
            "const r = [1, 2, 3].map((x) => (gc(), { x }));
             r.map((o) => o.x).join()",
        ))
        .expect("map with gc");
    assert_eq!(
        value
            .to_string(context)
            .expect("string")
            .to_std_string_escaped(),
        "1,2,3"
    );
}
