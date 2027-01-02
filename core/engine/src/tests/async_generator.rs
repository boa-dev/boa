use crate::{
    Context, JsValue, Source, TestAction, builtins::promise::PromiseState, object::JsPromise,
    run_test_actions,
};
use boa_macros::js_str;
use indoc::indoc;

#[track_caller]
fn assert_promise_iter_value(
    promise: &JsValue,
    target: &JsValue,
    done: bool,
    context: &mut Context,
) {
    let promise = JsPromise::from_object(promise.as_object().unwrap().clone()).unwrap();
    let PromiseState::Fulfilled(v) = promise.state() else {
        panic!("promise was not fulfilled");
    };
    let o = v.as_object().unwrap();
    let value = o.get(js_str!("value"), context).unwrap();
    let d = o
        .get(js_str!("done"), context)
        .unwrap()
        .as_boolean()
        .unwrap();
    assert_eq!(&value, target);
    assert_eq!(d, done);
}

#[test]
fn return_on_then_infinite_loop() {
    // Checks that calling `return` inside `then` only enters an infinite loop without
    // crashing the engine.
    run_test_actions([
        TestAction::run(indoc! {r#"
            async function* f() {}
            const g = f();
            let count = 0;
            Object.defineProperty(Object.prototype, "then", {
                get: function() {
                    if (count < 100) {
                        count++;
                        g.return();
                    }
                    return;
                },
            });
            g.return();
        "#}),
        TestAction::inspect_context(|ctx| ctx.run_jobs().unwrap()),
        TestAction::assert_eq("count", 100),
    ]);
}

#[test]
fn return_on_then_single() {
    // Checks that calling `return` inside `then` once runs without panicking.
    run_test_actions([
        TestAction::run(indoc! {r#"
            async function* f() {}
            const g = f();
            let first = true;
            Object.defineProperty(Object.prototype, "then", {
                get: function() {
                    if (first) {
                        first = false;
                        g.return();
                    }
                    return;
                },
            });
            let ret = g.return()
        "#}),
        TestAction::inspect_context(|ctx| ctx.run_jobs().unwrap()),
        TestAction::assert_eq("first", false),
        TestAction::assert_with_op("ret", |ret, context| {
            assert_promise_iter_value(&ret, &JsValue::undefined(), true, context);
            true
        }),
    ]);
}

#[test]
fn return_on_then_queue() {
    // Checks that calling `return` inside `then` doesn't mess with the request queue.
    run_test_actions([
        TestAction::run(indoc! {r#"
            async function* f() {
                yield 1;
                yield 2;
            }
            const g = f();
            let count = 0;
            Object.defineProperty(Object.prototype, "then", {
                get: function() {
                    if (count < 2) {
                        count++;
                        g.return();
                    }
                    return;
                },
            });
            let first = g.next();
            let second = g.next();
            let ret = g.return();
        "#}),
        TestAction::inspect_context(|ctx| ctx.run_jobs().unwrap()),
        TestAction::assert_with_op("first", |first, context| {
            assert_promise_iter_value(&first, &JsValue::from(1), false, context);
            true
        }),
        TestAction::assert_with_op("second", |second, context| {
            assert_promise_iter_value(&second, &JsValue::from(2), false, context);
            true
        }),
        TestAction::assert_with_op("ret", |ret, context| {
            assert_promise_iter_value(&ret, &JsValue::undefined(), true, context);
            true
        }),
        TestAction::assert_eq("count", JsValue::from(2)),
    ]);
}

#[test]
fn cross_realm_async_generator_yield() {
    // Exercises AsyncGeneratorYield spec steps 6-8 (previousRealm handling)
    // by creating a generator in one realm and consuming it from another.
    // Per spec, previousRealm is the realm of the second-to-top execution
    // context (the `next()` / AwaitFulfilled handler), which has the same
    // realm as the generator. The iter result prototype should match the
    // generator realm's Object.prototype.
    let mut context = Context::default();

    let generator_realm = context.create_realm().unwrap();

    let old_realm = context.enter_realm(generator_realm.clone());
    let generator = context
        .eval(Source::from_bytes(
            b"(async function* g() { yield 42; yield 99; })()",
        ))
        .unwrap();
    context.enter_realm(old_realm);

    // Grab Object.prototype from the generator's realm (previousRealm per spec).
    let gen_realm_object_proto = generator_realm
        .intrinsics()
        .constructors()
        .object()
        .prototype();

    let next_fn = generator
        .as_object()
        .unwrap()
        .get(js_str!("next"), &mut context)
        .unwrap();

    let call_next = |ctx: &mut Context| -> JsValue {
        let result = next_fn
            .as_callable()
            .unwrap()
            .call(&generator, &[], ctx)
            .unwrap();
        ctx.run_jobs().unwrap();
        result
    };

    // First yield: value 42
    let first = call_next(&mut context);
    assert_promise_iter_value(&first, &JsValue::from(42), false, &mut context);

    // Verify the iter result was created in the generator's realm (previousRealm).
    let first_promise = JsPromise::from_object(first.as_object().unwrap().clone()).unwrap();
    let PromiseState::Fulfilled(first_result) = first_promise.state() else {
        panic!("promise was not fulfilled");
    };
    assert_eq!(
        first_result.as_object().unwrap().prototype(),
        Some(gen_realm_object_proto.clone()),
        "iter result prototype should be generator realm's Object.prototype"
    );

    // Second yield: value 99
    let second = call_next(&mut context);
    assert_promise_iter_value(&second, &JsValue::from(99), false, &mut context);

    // Verify the iter result was created in the generator's realm (previousRealm).
    let second_promise = JsPromise::from_object(second.as_object().unwrap().clone()).unwrap();
    let PromiseState::Fulfilled(second_result) = second_promise.state() else {
        panic!("promise was not fulfilled");
    };
    assert_eq!(
        second_result.as_object().unwrap().prototype(),
        Some(gen_realm_object_proto),
        "iter result prototype should be generator realm's Object.prototype"
    );
}

#[test]
fn yield_delegate_return_rejected_value_throws() {
    // `yield*` awaits the value of the inner `return()` result, so a rejected
    // promise has to be thrown inside the generator.
    run_test_actions([
        TestAction::run(indoc! {r#"
            let caught = "pending";
            let outcome = "pending";
            async function* gen() {
                try {
                    yield* {
                        [Symbol.asyncIterator]() { return this; },
                        async next() { return { value: 1, done: false }; },
                        return() { return { value: Promise.reject("boom"), done: true }; },
                    };
                } catch (e) {
                    caught = e;
                    throw e;
                }
            }
            const it = gen();
            it.next()
                .then(() => it.return("x"))
                .then(r => { outcome = "resolved:" + r.value; }, e => { outcome = "rejected:" + e; });
        "#}),
        TestAction::inspect_context(|ctx| ctx.run_jobs().unwrap()),
        TestAction::assert_eq("caught", js_str!("boom")),
        TestAction::assert_eq("outcome", js_str!("rejected:boom")),
    ]);
}

#[test]
fn yield_delegate_without_return_method_throws_rejected_value() {
    // Without a `return` method the received value is awaited a second time.
    // The `then` getter is absent on the first await and rejects on the second.
    run_test_actions([
        TestAction::run(indoc! {r#"
            let outcome = "pending";
            let reads = 0;
            const value = {
                get then() {
                    return reads++ === 0 ? undefined : (_, reject) => reject("again");
                },
            };
            async function* gen() {
                yield* {
                    [Symbol.asyncIterator]() { return this; },
                    async next() { return { value: 1, done: false }; },
                };
            }
            const it = gen();
            it.next()
                .then(() => it.return(value))
                .then(() => { outcome = "resolved"; }, e => { outcome = "rejected:" + e; });
        "#}),
        TestAction::inspect_context(|ctx| ctx.run_jobs().unwrap()),
        TestAction::assert_eq("outcome", js_str!("rejected:again")),
    ]);
}

#[test]
fn yield_delegate_return_fulfilled_value_resolves() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            let outcome = "pending";
            async function* gen() {
                yield* {
                    [Symbol.asyncIterator]() { return this; },
                    async next() { return { value: 1, done: false }; },
                    return() { return { value: Promise.resolve("ok"), done: true }; },
                };
            }
            const it = gen();
            it.next()
                .then(() => it.return("x"))
                .then(r => { outcome = "resolved:" + r.value + ":" + r.done; });
        "#}),
        TestAction::inspect_context(|ctx| ctx.run_jobs().unwrap()),
        TestAction::assert_eq("outcome", js_str!("resolved:ok:true")),
    ]);
}
