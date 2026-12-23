use boa_macros::js_str;
use indoc::indoc;

use crate::{TestAction, run_test_actions};

const PRELUDE: &str = indoc! {r#"
    var log = [];
    function resource(name, fail) {
        return {
            [Symbol.dispose]() {
                log.push(name);
                if (fail !== undefined) {
                    throw fail;
                }
            },
        };
    }
"#};

#[test]
fn disposes_at_block_end_in_reverse_order() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            {
                using a = resource("a");
                using b = resource("b");
                log.push("body");
            }
            log.push("after");
        "#}),
        TestAction::assert_eq("log.join()", js_str!("body,b,a,after")),
    ]);
}

#[test]
fn binding_is_the_resource() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            var same;
            {
                const r = resource("r");
                using u = r;
                same = u === r;
            }
        "#}),
        TestAction::assert("same"),
        TestAction::assert_eq("log.join()", js_str!("r")),
    ]);
}

#[test]
fn null_and_undefined_are_ignored() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            {
                using a = null;
                using b = undefined;
                using c = resource("c");
            }
        "#}),
        TestAction::assert_eq("log.join()", js_str!("c")),
    ]);
}

#[test]
fn invalid_resources_throw_type_error() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::assert(indoc! {r#"
            const rejects = (f) => {
                try {
                    f();
                    return false;
                } catch (e) {
                    return e instanceof TypeError;
                }
            };
            rejects(() => { using x = 1; })
                && rejects(() => { using x = "str"; })
                && rejects(() => { using x = {}; })
                && rejects(() => { using x = { [Symbol.dispose]: 1 }; });
        "#}),
        // Resources declared before the failing declaration are still disposed, and the failing
        // declaration does not register anything.
        TestAction::run(indoc! {r#"
            try {
                using a = resource("a");
                using b = {};
                log.push("unreachable");
            } catch (e) {
                log.push("caught");
            }
        "#}),
        TestAction::assert_eq("log.join()", js_str!("a,caught")),
    ]);
}

#[test]
fn disposes_when_the_body_throws() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            const boom = new Error("boom");
            var caught;
            try {
                using a = resource("a");
                using b = resource("b");
                throw boom;
            } catch (e) {
                caught = e;
            }
        "#}),
        TestAction::assert("caught === boom"),
        TestAction::assert_eq("log.join()", js_str!("b,a")),
    ]);
}

#[test]
fn resources_after_a_throw_are_not_registered() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            try {
                using a = resource("a");
                throw new Error("boom");
                using b = resource("b");
            } catch (e) {}
        "#}),
        TestAction::assert_eq("log.join()", js_str!("a")),
    ]);
}

#[test]
fn dispose_error_is_propagated() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            const e1 = new Error("e1");
            var caught;
            try {
                using a = resource("a");
                using b = resource("b", e1);
                using c = resource("c");
            } catch (e) {
                caught = e;
            }
        "#}),
        // All resources are disposed, even if one throws.
        TestAction::assert("caught === e1"),
        TestAction::assert_eq("log.join()", js_str!("c,b,a")),
    ]);
}

#[test]
fn dispose_error_suppresses_the_body_error() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            const bodyError = new Error("body");
            const disposeError = new Error("dispose");
            var caught;
            try {
                using a = resource("a", disposeError);
                throw bodyError;
            } catch (e) {
                caught = e;
            }
        "#}),
        TestAction::assert(indoc! {r#"
            caught instanceof SuppressedError
                && caught.error === disposeError
                && caught.suppressed === bodyError;
        "#}),
    ]);
}

#[test]
fn multiple_dispose_errors_are_chained() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            const e1 = new Error("e1");
            const e2 = new Error("e2");
            const e3 = new Error("e3");
            var caught;
            try {
                using a = resource("a", e1);
                using b = resource("b", e2);
                throw e3;
            } catch (e) {
                caught = e;
            }
        "#}),
        // Disposal order is b, a. b throws e2, which suppresses e3; then a throws e1, which
        // suppresses the previous SuppressedError.
        TestAction::assert(indoc! {r#"
            caught instanceof SuppressedError
                && caught.error === e1
                && caught.suppressed instanceof SuppressedError
                && caught.suppressed.error === e2
                && caught.suppressed.suppressed === e3;
        "#}),
    ]);
}

#[test]
fn disposes_on_break_and_continue() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            for (let i = 0; i < 4; i++) {
                using r = resource("r" + i);
                if (i === 0) continue;
                if (i === 2) break;
                log.push("body" + i);
            }
            log.push("after");
        "#}),
        TestAction::assert_eq("log.join()", js_str!("r0,body1,r1,r2,after")),
    ]);
}

#[test]
fn disposes_on_labeled_break_through_nested_scopes() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            outer: {
                using a = resource("a");
                {
                    using b = resource("b");
                    break outer;
                }
            }
            log.push("after");
        "#}),
        TestAction::assert_eq("log.join()", js_str!("b,a,after")),
    ]);
}

#[test]
fn nested_blocks_dispose_inner_first() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            {
                using a = resource("a");
                {
                    using b = resource("b");
                    log.push("inner");
                }
                log.push("outer");
            }
        "#}),
        TestAction::assert_eq("log.join()", js_str!("inner,b,outer,a")),
    ]);
}

#[test]
fn function_body_disposes_and_keeps_return_value() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            function f() {
                using a = resource("a");
                using b = resource("b");
                return "value";
            }
            var result = f();
            log.push("after");
        "#}),
        TestAction::assert_eq("result", js_str!("value")),
        TestAction::assert_eq("log.join()", js_str!("b,a,after")),
    ]);
}

#[test]
fn return_value_is_evaluated_before_disposal() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            function f() {
                using a = resource("a");
                return log.push("return-expression");
            }
            f();
        "#}),
        TestAction::assert_eq("log.join()", js_str!("return-expression,a")),
    ]);
}

#[test]
fn dispose_error_replaces_the_return_value() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            const error = new Error("dispose");
            function f() {
                using a = resource("a", error);
                return "value";
            }
            var caught;
            try {
                f();
            } catch (e) {
                caught = e;
            }
        "#}),
        TestAction::assert("caught === error"),
    ]);
}

#[test]
fn works_with_try_finally() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            function f() {
                try {
                    using a = resource("a");
                    return "try";
                } finally {
                    log.push("finally");
                }
            }
            var result = f();
        "#}),
        TestAction::assert_eq("result", js_str!("try")),
        TestAction::assert_eq("log.join()", js_str!("a,finally")),
    ]);
}

#[test]
fn disposes_when_a_generator_completes_or_returns() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            function* g() {
                using a = resource("a");
                yield 1;
                yield 2;
            }

            // Completes normally.
            for (const _ of g()) {}
            log.push("done");

            // Returns early.
            const it = g();
            it.next();
            log.push("returning");
            const returned = it.return(42);
        "#}),
        TestAction::assert_eq("log.join()", js_str!("a,done,returning,a")),
        TestAction::assert_eq("returned.value", 42),
        TestAction::assert("returned.done"),
    ]);
}

#[test]
fn generator_throw_disposes_and_rethrows() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            function* g() {
                using a = resource("a");
                yield 1;
            }
            const it = g();
            it.next();
            const error = new Error("thrown into the generator");
            var caught;
            try {
                it.throw(error);
            } catch (e) {
                caught = e;
            }
        "#}),
        TestAction::assert("caught === error"),
        TestAction::assert_eq("log.join()", js_str!("a")),
    ]);
}

#[test]
fn works_in_async_functions() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            async function f() {
                using a = resource("a");
                await null;
                log.push("body");
                return "done";
            }
            var result;
            f().then((v) => { result = v; });
        "#}),
        TestAction::inspect_context(|ctx| ctx.run_jobs().unwrap()),
        TestAction::assert_eq("result", js_str!("done")),
        TestAction::assert_eq("log.join()", js_str!("body,a")),
    ]);
}

#[test]
fn loop_creates_a_fresh_stack_per_iteration() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::run(indoc! {r#"
            let i = 0;
            while (i < 3) {
                using r = resource("r" + i);
                i++;
            }
        "#}),
        TestAction::assert_eq("log.join()", js_str!("r0,r1,r2")),
    ]);
}

#[test]
fn binding_is_constant() {
    run_test_actions([
        TestAction::run(PRELUDE),
        TestAction::assert(indoc! {r#"
            try {
                using a = resource("a");
                a = null;
                false;
            } catch (e) {
                e instanceof TypeError;
            }
        "#}),
    ]);
}
