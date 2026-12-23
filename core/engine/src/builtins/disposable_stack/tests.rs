use crate::{TestAction, run_test_actions};
use boa_macros::js_str;
use indoc::indoc;

#[test]
fn construct() {
    run_test_actions([
        TestAction::assert_eq("typeof DisposableStack", js_str!("function")),
        TestAction::assert_eq("DisposableStack.length", 0),
        TestAction::assert_eq("DisposableStack.name", js_str!("DisposableStack")),
        TestAction::assert("new DisposableStack() instanceof DisposableStack"),
        TestAction::assert_eq("new DisposableStack().disposed", false),
        TestAction::assert_eq(
            "Object.prototype.toString.call(new DisposableStack())",
            js_str!("[object DisposableStack]"),
        ),
        // Calling the constructor without `new` throws.
        TestAction::assert(indoc! {r#"
            try {
                DisposableStack();
                false;
            } catch (e) {
                e instanceof TypeError;
            }
        "#}),
    ]);
}

#[test]
fn prototype_shape() {
    run_test_actions([
        TestAction::assert_eq("DisposableStack.prototype.use.length", 1),
        TestAction::assert_eq("DisposableStack.prototype.adopt.length", 2),
        TestAction::assert_eq("DisposableStack.prototype.defer.length", 1),
        TestAction::assert_eq("DisposableStack.prototype.move.length", 0),
        TestAction::assert_eq("DisposableStack.prototype.dispose.length", 0),
        // `@@dispose` is the same function object as `dispose`.
        TestAction::assert(
            "DisposableStack.prototype[Symbol.dispose] === DisposableStack.prototype.dispose",
        ),
        TestAction::assert_eq("DisposableStack.prototype.dispose.name", js_str!("dispose")),
        TestAction::assert(indoc! {r#"
            const desc = Object.getOwnPropertyDescriptor(DisposableStack.prototype, "disposed");
            desc.get !== undefined && desc.set === undefined && !desc.enumerable && desc.configurable;
        "#}),
    ]);
}

#[test]
fn methods_require_a_disposable_stack() {
    run_test_actions([TestAction::assert(indoc! {r#"
        const methods = ["use", "adopt", "defer", "move", "dispose"];
        methods.every((name) => {
            try {
                DisposableStack.prototype[name].call({});
                return false;
            } catch (e) {
                return e instanceof TypeError;
            }
        });
    "#})]);
}

#[test]
fn use_disposes_in_reverse_order() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            const log = [];
            const resource = (name) => ({
                [Symbol.dispose]() {
                    log.push(name);
                },
            });
            const stack = new DisposableStack();
            const a = resource("a");
            const b = resource("b");
            const returned = stack.use(a);
            stack.use(b);
            stack.use(null);
            stack.use(undefined);
        "#}),
        TestAction::assert("returned === a"),
        TestAction::assert_eq("log.length", 0),
        TestAction::assert_eq("stack.dispose()", crate::JsValue::undefined()),
        TestAction::assert("stack.disposed"),
        TestAction::assert_eq("log.join()", js_str!("b,a")),
    ]);
}

#[test]
fn use_validates_the_resource() {
    run_test_actions([TestAction::assert(indoc! {r#"
        const stack = new DisposableStack();
        const rejects = (value) => {
            try {
                stack.use(value);
                return false;
            } catch (e) {
                return e instanceof TypeError;
            }
        };
        // Primitives, and objects without a callable `@@dispose` are rejected.
        rejects(1) && rejects("a") && rejects(true) && rejects({}) && rejects({ [Symbol.dispose]: 1 });
    "#})]);
}

#[test]
fn adopt_and_defer() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            const log = [];
            const stack = new DisposableStack();
            const value = {};
            const adopted = stack.adopt(value, function () {
                "use strict";
                log.push(["adopt", this === undefined, arguments.length, arguments[0] === value]);
            });
            const deferred = stack.defer(function () {
                "use strict";
                log.push(["defer", this === undefined, arguments.length]);
            });
            stack.dispose();
        "#}),
        TestAction::assert("adopted === value"),
        TestAction::assert_eq("deferred", crate::JsValue::undefined()),
        // Reverse order, `this` is undefined, `adopt` passes the value, `defer` passes nothing.
        TestAction::assert_eq("log.length", 2),
        TestAction::assert_eq("log[0].join()", js_str!("defer,true,0")),
        TestAction::assert_eq("log[1].join()", js_str!("adopt,true,1,true")),
        TestAction::assert(indoc! {r#"
            const s = new DisposableStack();
            const rejects = (f) => {
                try {
                    f();
                    return false;
                } catch (e) {
                    return e instanceof TypeError;
                }
            };
            rejects(() => s.adopt({}, 1)) && rejects(() => s.adopt({})) && rejects(() => s.defer()) && rejects(() => s.defer({}));
        "#}),
    ]);
}

#[test]
fn dispose_is_idempotent() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            let count = 0;
            const stack = new DisposableStack();
            stack.defer(() => { count++; });
            stack.dispose();
            stack.dispose();
            stack[Symbol.dispose]();
        "#}),
        TestAction::assert_eq("count", 1),
        TestAction::assert("stack.disposed"),
    ]);
}

#[test]
fn disposed_stack_throws_reference_error() {
    run_test_actions([TestAction::assert(indoc! {r#"
        const stack = new DisposableStack();
        stack.dispose();
        const throwsReferenceError = (f) => {
            try {
                f();
                return false;
            } catch (e) {
                return e instanceof ReferenceError;
            }
        };
        throwsReferenceError(() => stack.use({ [Symbol.dispose]() {} }))
            && throwsReferenceError(() => stack.adopt({}, () => {}))
            && throwsReferenceError(() => stack.defer(() => {}))
            && throwsReferenceError(() => stack.move());
    "#})]);
}

#[test]
fn move_transfers_the_resources() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            const log = [];
            const stack = new DisposableStack();
            stack.defer(() => log.push("a"));
            stack.defer(() => log.push("b"));
            const moved = stack.move();
            const disposedAfterMove = stack.disposed;
            // Disposing the original does nothing, since its resources were moved.
            stack.dispose();
            const logAfterOriginal = log.length;
            moved.dispose();
        "#}),
        TestAction::assert("moved !== stack && moved instanceof DisposableStack"),
        TestAction::assert("disposedAfterMove"),
        TestAction::assert_eq("logAfterOriginal", 0),
        TestAction::assert_eq("log.join()", js_str!("b,a")),
    ]);
}

#[test]
fn errors_are_suppressed() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            const stack = new DisposableStack();
            const e1 = new Error("first");
            const e2 = new Error("second");
            const e3 = new Error("third");
            stack.defer(() => { throw e1; });
            stack.defer(() => { throw e2; });
            stack.defer(() => { throw e3; });
            let thrown;
            try {
                stack.dispose();
            } catch (e) {
                thrown = e;
            }
        "#}),
        // Resources are disposed in reverse order: e3, e2, e1. Each new error
        // suppresses the previous one.
        TestAction::assert(indoc! {r#"
            thrown instanceof SuppressedError
                && thrown.error === e1
                && thrown.suppressed instanceof SuppressedError
                && thrown.suppressed.error === e2
                && thrown.suppressed.suppressed === e3;
        "#}),
    ]);
}

#[test]
fn single_error_is_rethrown_as_is() {
    run_test_actions([TestAction::assert(indoc! {r#"
        const stack = new DisposableStack();
        const error = new Error("boom");
        let disposedBoth = 0;
        stack.defer(() => { disposedBoth++; });
        stack.defer(() => { throw error; });
        stack.defer(() => { disposedBoth++; });
        let thrown;
        try {
            stack.dispose();
        } catch (e) {
            thrown = e;
        }
        // All the resources are disposed, even if one of them throws.
        thrown === error && disposedBoth === 2 && stack.disposed;
    "#})]);
}
