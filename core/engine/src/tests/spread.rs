use crate::{JsNativeErrorKind, TestAction, run_test_actions, value::internal::JsValue};
use boa_macros::js_str;
use indoc::indoc;

#[test]
fn object_spread() {
    run_test_actions([
        TestAction::run(indoc! {r#"
                var b = {x: -1, z: -3}
                var a = {x: 1, y: 2, ...b};
            "#}),
        TestAction::assert_eq("a.x", -1),
        TestAction::assert_eq("a.y", 2),
        TestAction::assert_eq("a.z", -3),
    ]);
}

#[test]
fn object_rest_excludes_nested_pattern_keys() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            let reads = 0;
            const source = {
                get b() {
                    reads++;
                    return { c: 2 };
                },
                d: 3,
            };
            const { b: { c } = {}, ...rest } = source;
        "#}),
        TestAction::assert_eq("c", 2),
        TestAction::assert_eq("rest.d", 3),
        TestAction::assert_eq(r#"Object.hasOwn(rest, "b")"#, false),
        TestAction::assert_eq("reads", 1),
        TestAction::run(indoc! {r#"
            const symbol = Symbol("nested");
            let conversions = 0;
            const key = {
                [Symbol.toPrimitive]() {
                    conversions++;
                    return symbol;
                },
            };
            let value, computedRest;
            ({ [key]: { value } = { value: 5 }, ...computedRest } = {
                [symbol]: undefined,
                keep: 4,
            });
        "#}),
        TestAction::assert_eq("value", 5),
        TestAction::assert_eq("computedRest.keep", 4),
        TestAction::assert_eq("Object.hasOwn(computedRest, symbol)", false),
        TestAction::assert_eq("conversions", 1),
    ]);
}

#[test]
fn spread_with_arguments() {
    run_test_actions([
        TestAction::run(indoc! {r#"
                const a = [1, "test", 3, 4];
                function foo(...a) {
                    return arguments;
                }

                var result = foo(...a);
            "#}),
        TestAction::assert_eq("result[0]", 1),
        TestAction::assert_eq("result[1]", js_str!("test")),
        TestAction::assert_eq("result[2]", 3),
        TestAction::assert_eq("result[3]", 4),
    ]);
}

#[test]
fn array_rest_with_arguments() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(indoc! {r#"
                var b = [4, 5, 6]
                var a = [1, 2, 3, ...b];
            "#}),
        TestAction::assert("arrayEquals(a, [ 1, 2, 3, 4, 5, 6 ])"),
    ]);
}

#[test]
fn spread_shallow_clone() {
    run_test_actions([TestAction::assert(indoc! {r#"
            var a = { x: {} };
            var aClone = { ...a };

            a.x === aClone.x
        "#})]);
}

#[test]
fn spread_merge() {
    run_test_actions([
        TestAction::run(indoc! {r#"
                var a = { x: 1, y: 2 };
                var b = { x: -1, z: -3, ...a };
            "#}),
        TestAction::assert_eq("b.x", 1),
        TestAction::assert_eq("b.y", 2),
        TestAction::assert_eq("b.z", -3),
    ]);
}

#[test]
fn spread_overriding_properties() {
    run_test_actions([
        TestAction::run(indoc! {r#"
                var a = { x: 0, y: 0 };
                var aWithOverrides = { ...a, ...{ x: 1, y: 2 } };
            "#}),
        TestAction::assert_eq("aWithOverrides.x", 1),
        TestAction::assert_eq("aWithOverrides.y", 2),
    ]);
}

#[test]
fn spread_getters_in_initializer() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
                var a = { x: 42 };
                var aWithXGetter = { ...a, get x() { throw new Error('not thrown yet') } };
            "#},
        JsValue::undefined(),
    )]);
}

#[test]
fn spread_getters_in_object() {
    run_test_actions([TestAction::assert_native_error(
        indoc! {r#"
            var a = { x: 42 };
            var aWithXGetter = { ...a, ... { get x() { throw new Error('not thrown yet') } } };
        "#},
        JsNativeErrorKind::Error,
        "not thrown yet",
    )]);
}

#[test]
fn spread_setters() {
    run_test_actions([TestAction::assert_eq(
        "var z = { set x(nexX) { throw new Error() }, ... { x: 1 } }",
        JsValue::undefined(),
    )]);
}

#[test]
fn spread_null_and_undefined_ignored() {
    run_test_actions([
        TestAction::run("var a = { ...null, ...undefined };"),
        TestAction::assert("!(undefined in a)"),
        TestAction::assert("!(null in a)"),
    ]);
}

#[test]
fn spread_with_new() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            function F(m) {
                this.m = m;
            }
            function f(...args) {
                return new F(...args);
            }
            f('message').m;
        "#},
        js_str!("message"),
    )]);
}

#[test]
fn spread_with_call() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            function f(m) {
                return m;
            }
            function g(...args) {
                return f(...args);
            }
            g('message');
        "#},
        js_str!("message"),
    )]);
}

#[test]
fn spread_ignores_inherited_index_accessor() {
    // https://github.com/boa-dev/boa/issues/5707
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            let out = "";
            function log(s) { out += s + "\n"; }
            Object.defineProperty(Object.prototype, 1, {
              get() { return "inherited"; },
              configurable: true,
            });

            function h(a, b) { return a + "," + b; }

            try { const copy = [...[1, 2]]; log("copy: " + copy[0] + " " + copy[1]); } catch (e) { log("copy: " + e.name + ": " + e.message); }
            try { log("call: " + h(...[1, 2])); } catch (e) { log("call: " + e.name + ": " + e.message); }
            try { new (function C(a, b) {})(...[1, 2]); log("new: ok"); } catch (e) { log("new: " + e.name + ": " + e.message); }
            out;
        "#},
        js_str!("copy: 1 2\ncall: 1,2\nnew: ok\n"),
    )]);
}
