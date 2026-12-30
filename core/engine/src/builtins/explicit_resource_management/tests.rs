use super::{DisposableResource, DisposeHint, dispose_resources_async};
use crate::{
    JsValue, Source, TestAction, builtins::promise::PromiseState, object::builtins::JsPromise,
    run_test_actions,
};
use boa_macros::js_str;
use indoc::indoc;

#[test]
fn constructor() {
    run_test_actions([
        TestAction::assert_eq("typeof DisposableStack", js_str!("function")),
        TestAction::assert_eq("DisposableStack.length", 0),
        TestAction::assert_eq("DisposableStack.name", js_str!("DisposableStack")),
        TestAction::assert_eq("typeof AsyncDisposableStack", js_str!("function")),
        TestAction::assert_eq("AsyncDisposableStack.length", 0),
        TestAction::assert_eq("AsyncDisposableStack.name", js_str!("AsyncDisposableStack")),
        TestAction::run(indoc! {r#"
            var disposable = new DisposableStack();
            var asyncDisposable = new AsyncDisposableStack();
        "#}),
        TestAction::assert("Object.getPrototypeOf(disposable) === DisposableStack.prototype"),
        TestAction::assert(
            "Object.getPrototypeOf(asyncDisposable) === AsyncDisposableStack.prototype",
        ),
        TestAction::assert_eq(
            "Object.prototype.toString.call(disposable)",
            js_str!("[object DisposableStack]"),
        ),
        TestAction::assert_eq(
            "Object.prototype.toString.call(asyncDisposable)",
            js_str!("[object AsyncDisposableStack]"),
        ),
        TestAction::assert_eq("disposable.disposed", false),
        TestAction::assert_eq("asyncDisposable.disposed", false),
        TestAction::assert(
            "DisposableStack.prototype[Symbol.dispose] === DisposableStack.prototype.dispose",
        ),
        TestAction::assert(
            "AsyncDisposableStack.prototype[Symbol.asyncDispose] === AsyncDisposableStack.prototype.disposeAsync",
        ),
        TestAction::assert(
            "(() => { try { DisposableStack(); } catch (e) { return e instanceof TypeError; } return false; })()",
        ),
        TestAction::assert(
            "(() => { try { AsyncDisposableStack(); } catch (e) { return e instanceof TypeError; } return false; })()",
        ),
    ]);
}

#[test]
fn dispose_in_reverse_order() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var log = [];
            var stack = new DisposableStack();
            stack.defer(() => log.push('defer'));
            stack.use({ [Symbol.dispose]() { log.push('use'); } });
            stack.adopt('adopt', (value) => log.push(value));
            stack.dispose();
        "#}),
        TestAction::assert_eq("log.join(',')", js_str!("adopt,use,defer")),
        TestAction::assert_eq("stack.disposed", true),
        TestAction::assert_eq("stack.dispose()", JsValue::undefined()),
    ]);
}

#[test]
fn adopt_passes_value_and_calls_with_undefined_this() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var received;
            var thisValue;
            var stack = new DisposableStack();
            stack.adopt(42, function (value) {
                'use strict';
                received = value;
                thisValue = this;
            });
            stack.dispose();
        "#}),
        TestAction::assert_eq("received", 42),
        TestAction::assert_eq("thisValue", JsValue::undefined()),
    ]);
}

#[test]
fn use_returns_value_and_allows_nullish() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var stack = new DisposableStack();
            var resource = { [Symbol.dispose]() {} };
        "#}),
        TestAction::assert("stack.use(resource) === resource"),
        TestAction::assert_eq("stack.use(null)", JsValue::null()),
        TestAction::assert_eq("stack.use(undefined)", JsValue::undefined()),
        TestAction::assert_eq("stack.disposed", false),
    ]);
}

#[test]
fn use_requires_a_dispose_method() {
    run_test_actions([
        TestAction::run("var stack = new DisposableStack();"),
        TestAction::assert(
            "(() => { try { stack.use({}); } catch (e) { return e instanceof TypeError; } return false; })()",
        ),
        TestAction::assert(
            "(() => { try { stack.use(1); } catch (e) { return e instanceof TypeError; } return false; })()",
        ),
        TestAction::assert(
            "(() => { try { stack.defer(1); } catch (e) { return e instanceof TypeError; } return false; })()",
        ),
        TestAction::assert(
            "(() => { try { stack.adopt(1, 1); } catch (e) { return e instanceof TypeError; } return false; })()",
        ),
    ]);
}

#[test]
fn disposal_during_use_does_not_retain_the_resource() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var disposedDuringGetter;
            var stack = new DisposableStack();
            var log = [];
            stack.defer(() => log.push('first'));
            var resource = new WeakRef(stack.use({
                get [Symbol.dispose]() {
                    disposedDuringGetter = stack.disposed;
                    stack.dispose();
                    return () => log.push('second');
                },
            }));
            var asyncStack = new AsyncDisposableStack();
            var asyncResource = new WeakRef(asyncStack.use({
                get [Symbol.asyncDispose]() {
                    asyncStack.disposeAsync();
                    return () => log.push('async');
                },
            }));
        "#}),
        TestAction::inspect_context(|context| {
            context.run_jobs().unwrap();
            context.clear_kept_objects();
            boa_gc::force_collect();
        }),
        TestAction::assert_eq("disposedDuringGetter", false),
        TestAction::assert_eq("stack.disposed", true),
        TestAction::assert_eq("asyncStack.disposed", true),
        TestAction::assert_eq("resource.deref()", JsValue::undefined()),
        TestAction::assert_eq("asyncResource.deref()", JsValue::undefined()),
        TestAction::assert_eq("log.join(',')", js_str!("first")),
    ]);
}

#[test]
fn disposed_stack_rejects_new_resources() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var stack = new DisposableStack();
            stack.dispose();
        "#}),
        TestAction::assert(
            "(() => { try { stack.use({ [Symbol.dispose]() {} }); } catch (e) { return e instanceof ReferenceError; } return false; })()",
        ),
        TestAction::assert(
            "(() => { try { stack.defer(() => {}); } catch (e) { return e instanceof ReferenceError; } return false; })()",
        ),
        TestAction::assert(
            "(() => { try { stack.adopt(1, () => {}); } catch (e) { return e instanceof ReferenceError; } return false; })()",
        ),
        TestAction::assert(
            "(() => { try { stack.move(); } catch (e) { return e instanceof ReferenceError; } return false; })()",
        ),
    ]);
}

#[test]
fn multiple_errors_are_wrapped_in_suppressed_errors() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var first = new Error('first');
            var second = new Error('second');
            var third = new Error('third');
            var stack = new DisposableStack();
            stack.defer(() => { throw first; });
            stack.defer(() => { throw second; });
            stack.defer(() => { throw third; });
            var caught;
            try { stack.dispose(); } catch (e) { caught = e; }
        "#}),
        TestAction::assert("caught instanceof SuppressedError"),
        TestAction::assert("caught.error === first"),
        TestAction::assert("caught.suppressed instanceof SuppressedError"),
        TestAction::assert("caught.suppressed.error === second"),
        TestAction::assert("caught.suppressed.suppressed === third"),
        TestAction::assert_eq("stack.disposed", true),
        TestAction::run(indoc! {r#"
            var single = new Error('only');
            var singleStack = new DisposableStack();
            singleStack.defer(() => { throw single; });
            var singleCaught;
            try { singleStack.dispose(); } catch (e) { singleCaught = e; }
        "#}),
        TestAction::assert("singleCaught === single"),
    ]);
}

#[test]
fn move_during_use_transfers_existing_and_incoming_resources() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var log = [];
            var original = new DisposableStack();
            original.defer(() => log.push(1));
            var moved;
            original.use({
                get [Symbol.dispose]() {
                    moved = original.move();
                    return () => log.push(2);
                },
            });
        "#}),
        TestAction::assert_eq("original.disposed", true),
        TestAction::assert_eq("moved.disposed", false),
        TestAction::assert_eq("log.length", 0),
        TestAction::assert("moved instanceof DisposableStack"),
        TestAction::run("moved.dispose();"),
        TestAction::assert_eq("log.join(',')", js_str!("2,1")),
    ]);
}

fn settle_promise(context: &mut crate::Context) {
    let promise = context
        .eval(Source::from_bytes("disposePromise"))
        .expect("`disposePromise` should be defined")
        .as_promise()
        .expect("`disposePromise` should be a promise");

    context.run_jobs().unwrap();
    let state = promise.state();
    assert!(
        matches!(state, PromiseState::Fulfilled(_)),
        "unexpected disposal state: {state:?}"
    );
}

#[test]
fn nullish_resources_await_before_each_sync_disposer() {
    // Only the internal disposal algorithm can currently receive mixed disposal hints.
    run_test_actions([
        TestAction::run(indoc! {r#"
            var log = [];
            function dispose() {
                log.push('dispose');
                Promise.resolve().then(() => log.push('job'));
            }
        "#}),
        TestAction::inspect_context(|context| {
            let method = context
                .eval(Source::from_bytes("dispose"))
                .unwrap()
                .as_callable()
                .unwrap();
            let sync = || DisposableResource {
                value: JsValue::undefined(),
                hint: DisposeHint::Sync,
                method: Some(method.clone()),
            };
            let nullish = || DisposableResource {
                value: JsValue::undefined(),
                hint: DisposeHint::Async,
                method: None,
            };
            let (promise, resolvers) = JsPromise::new_pending(context);
            dispose_resources_async(
                vec![sync(), nullish(), sync(), nullish()],
                resolvers,
                context,
            )
            .unwrap();
            context.run_jobs().unwrap();
            assert!(matches!(promise.state(), PromiseState::Fulfilled(_)));
        }),
        TestAction::assert_eq("log.join(',')", js_str!("dispose,job,dispose,job")),
    ]);
}

#[test]
fn async_dispose_runs_in_reverse_order() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var log = [];
            var stack = new AsyncDisposableStack();
            stack.defer(async () => { log.push('async defer'); });
            stack.use({ async [Symbol.asyncDispose]() { log.push('async use'); } });
            stack.use({ [Symbol.dispose]() { log.push('sync use'); } });
            stack.adopt('adopt', async (value) => log.push(value));
            var disposedBeforeAwait = stack.disposed;
            var disposePromise = stack.disposeAsync();
        "#}),
        TestAction::assert_eq("disposedBeforeAwait", false),
        TestAction::assert_eq("stack.disposed", true),
        TestAction::inspect_context(settle_promise),
        TestAction::assert_eq(
            "log.join(',')",
            js_str!("adopt,sync use,async use,async defer"),
        ),
        TestAction::assert_eq("stack.disposeAsync() instanceof Promise", true),
    ]);
}

#[test]
fn async_dispose_wraps_errors_in_suppressed_errors() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var first = new Error('first');
            var second = new Error('second');
            var stack = new AsyncDisposableStack();
            stack.defer(async () => { throw first; });
            stack.defer(() => { throw second; });
            var rejection;
            var disposePromise = stack.disposeAsync().then(
                () => { rejection = 'fulfilled'; },
                (error) => { rejection = error; },
            );
        "#}),
        TestAction::inspect_context(settle_promise),
        TestAction::assert("rejection instanceof SuppressedError"),
        TestAction::assert("rejection.error === first"),
        TestAction::assert("rejection.suppressed === second"),
    ]);
}

#[test]
fn async_dispose_of_empty_stack_resolves_synchronously() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var log = [];
            var stack = new AsyncDisposableStack();
            var disposePromise = stack.disposeAsync().then(() => log.push('dispose'));
            Promise.resolve().then(() => log.push('job'));
        "#}),
        TestAction::inspect_context(settle_promise),
        TestAction::run(indoc! {r#"
            var logAfterJobs = log.join(',');
        "#}),
        TestAction::assert_eq("logAfterJobs", js_str!("dispose,job")),
    ]);
}

#[test]
fn async_dispose_requires_internal_slot() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var stack = new AsyncDisposableStack();
            var rejected = false;
            var disposePromise = AsyncDisposableStack.prototype.disposeAsync.call({}).catch((e) => {
                rejected = e instanceof TypeError;
            });
        "#}),
        TestAction::inspect_context(settle_promise),
        TestAction::assert_eq("rejected", true),
    ]);
}

#[test]
fn async_dispose_handles_throwing_promise_constructor_and_ignores_species() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var secondDisposed = false;
            var speciesRead = 0;
            var p1 = Promise.resolve(1);
            Object.defineProperty(p1, 'constructor', {
                get() {
                    throw new RangeError('broken constructor');
                }
            });
            var p2 = Promise.resolve(1);
            var origSpecies = Object.getOwnPropertyDescriptor(Promise, Symbol.species);
            Object.defineProperty(Promise, Symbol.species, {
                configurable: true,
                get() {
                    speciesRead++;
                    return Promise;
                }
            });

            var stack = new AsyncDisposableStack();
            stack.use({
                [Symbol.asyncDispose]() {
                    secondDisposed = true;
                    return p2;
                }
            });
            stack.use({
                [Symbol.asyncDispose]() {
                    return p1;
                }
            });

            var caught;
            var p = stack.disposeAsync();
            Object.defineProperty(Promise, Symbol.species, origSpecies);
            var disposePromise = p.catch((e) => {
                caught = e;
            });
        "#}),
        TestAction::inspect_context(settle_promise),
        TestAction::assert_eq("secondDisposed", true),
        TestAction::assert("caught instanceof RangeError"),
        TestAction::assert_eq("speciesRead", 0),
    ]);
}

#[test]
fn async_dispose_sync_fallback_ignores_returned_promise() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var resolved = false;
            var neverResolves = Promise.withResolvers().promise;
            var stack = new AsyncDisposableStack();
            stack.use({
                [Symbol.dispose]() {
                    return neverResolves;
                }
            });
            var disposePromise = stack.disposeAsync().then(() => {
                resolved = true;
            });
        "#}),
        TestAction::inspect_context(settle_promise),
        TestAction::assert_eq("resolved", true),
    ]);
}
