use crate::{JsNativeErrorKind, JsValue, TestAction, run_test_actions};
use boa_macros::js_str;
use indoc::indoc;

#[test]
fn generator_function_constructors_inherit_from_function() {
    run_test_actions([
        TestAction::assert(indoc! {r#"
            const GeneratorConstructor = Object.getPrototypeOf(function* () {}).constructor;
            Object.getPrototypeOf(GeneratorConstructor) === Function
        "#}),
        TestAction::assert(indoc! {r#"
            const AsyncGeneratorConstructor = Object.getPrototypeOf(async function* () {}).constructor;
            Object.getPrototypeOf(AsyncGeneratorConstructor) === Function
        "#}),
    ]);
}

#[test]
fn function_declaration_returns_undefined() {
    run_test_actions([TestAction::assert_eq(
        "function abc() {}",
        JsValue::undefined(),
    )]);
}

#[test]
fn empty_function_returns_undefined() {
    run_test_actions([TestAction::assert_eq(
        "(function () {}) ()",
        JsValue::undefined(),
    )]);
}

#[test]
fn implicit_return_does_not_leak_last_evaluated_expression() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            let seen;

            function g(inner) {
                seen = inner;
            }

            function f() {}

            5;
            let outer = g(f());
            seen;
        "#},
        JsValue::undefined(),
    )]);
}

#[test]
fn implicit_constructor_return_uses_constructed_object() {
    run_test_actions([TestAction::assert(indoc! {r#"
        let seen;

        function g(inner) {
            seen = inner;
        }

        function f() {}

        ({});
        let outer = g(new f());
        Object.getPrototypeOf(seen) === f.prototype;
    "#})]);
}

#[test]
fn implicit_return_does_not_leak_from_previous_eval() {
    run_test_actions([
        TestAction::run("function f() {}"),
        TestAction::run("let seen; function g(inner) { seen = inner; }"),
        TestAction::run("5;"),
        TestAction::run("let outer = g(f());"),
        TestAction::assert_eq("seen", JsValue::undefined()),
    ]);
}

#[test]
fn implicit_return_does_not_leak_completion_value_from_same_eval() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            eval(`
                function f() {}
                globalThis.seen = "initial";
                function g(inner) { globalThis.seen = inner; }
                5;
                let outer = g(f());
            `);
        "#}),
        TestAction::assert_eq("globalThis.seen", JsValue::undefined()),
    ]);
}

#[test]
fn implicit_constructor_return_does_not_leak_completion_value_from_same_eval() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            eval(`
                function f() {}
                globalThis.prototype_matches = false;
                function g(inner) {
                    globalThis.prototype_matches = Object.getPrototypeOf(inner) === f.prototype;
                }
                ({});
                let outer = g(new f());
            `);
        "#}),
        TestAction::assert("globalThis.prototype_matches"),
    ]);
}

/// Regression test for issue #4485.
/// Checks that generator resumption via `g.next(f())` is not affected
/// by resetting the accumulator in `push_frame`.
#[test]
fn generator_resumption_not_affected_by_return_value_reset() {
    run_test_actions([TestAction::assert(indoc! {r#"
        let seen;

        function* gen() {
            seen = yield 1;
        }

        function f() {}

        5;
        var g = gen();
        g.next();
        g.next(f());
        seen === undefined;
    "#})]);
}

/// Regression test for issue #4485.
/// Checks that generator resumption via `g.next(new f())` receives
/// the constructed object, not a stale caller expression.
#[test]
fn generator_resumption_with_constructor_not_affected_by_return_value_reset() {
    run_test_actions([TestAction::assert(indoc! {r#"
        let seen;

        function* gen() {
            seen = yield 1;
        }

        function f() {}

        ({});
        var g = gen();
        g.next();
        g.next(new f());
        Object.getPrototypeOf(seen) === f.prototype;
    "#})]);
}

#[test]
fn property_accessor_member_expression_dot_notation_on_function() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            function asd () {};
            asd.name;
        "#},
        js_str!("asd"),
    )]);
}

#[test]
fn property_accessor_member_expression_bracket_notation_on_function() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            function asd () {};
            asd['name'];
        "#},
        js_str!("asd"),
    )]);
}

#[test]
fn early_return() {
    run_test_actions([
        TestAction::assert(indoc! {r#"
                function early_return() {
                    if (true) {
                        return true;
                    }
                    return false;
                }
                early_return()
            "#}),
        TestAction::assert_eq(
            indoc! {r#"
                function nested_fnct() {
                    return "nested";
                }
                function outer_fnct() {
                    nested_fnct();
                    return "outer";
                }
                outer_fnct()
            "#},
            js_str!("outer"),
        ),
    ]);
}

#[test]
fn should_set_this_value() {
    run_test_actions([
        TestAction::run(indoc! {r#"
                function Foo() {
                    this.a = "a";
                    this.b = "b";
                }

                var bar = new Foo();
            "#}),
        TestAction::assert_eq("bar.a", js_str!("a")),
        TestAction::assert_eq("bar.b", js_str!("b")),
    ]);
}

#[test]
fn should_type_error_when_new_is_not_constructor() {
    run_test_actions([TestAction::assert_native_error(
        "new ''()",
        JsNativeErrorKind::Type,
        "string is not a constructor",
    )]);
}

#[test]
fn new_on_non_constructor_reports_the_value_type() {
    run_test_actions([
        TestAction::assert_native_error(
            "new 5()",
            JsNativeErrorKind::Type,
            "number is not a constructor",
        ),
        TestAction::assert_native_error(
            "new undefined()",
            JsNativeErrorKind::Type,
            "undefined is not a constructor",
        ),
        TestAction::assert_native_error(
            "new true()",
            JsNativeErrorKind::Type,
            "boolean is not a constructor",
        ),
        // A callable object without a [[Construct]] slot, such as an arrow function.
        TestAction::assert_native_error(
            "new (() => {})()",
            JsNativeErrorKind::Type,
            "function is not a constructor",
        ),
    ]);
}

#[test]
fn new_instance_should_point_to_prototype() {
    // A new instance should point to a prototype object created with the constructor function
    run_test_actions([
        TestAction::run(indoc! {r#"
                function Foo() {}
                var bar = new Foo();
            "#}),
        TestAction::assert("Object.getPrototypeOf(bar) == Foo.prototype "),
    ]);
}

#[test]
fn calling_function_with_unspecified_arguments() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            function test(a, b) {
                return b;
            }

            test(10)
        "#},
        JsValue::undefined(),
    )]);
}

#[test]
fn not_a_function() {
    run_test_actions([
        TestAction::run(indoc! {r#"
                let a = {};
                let b = true;
            "#}),
        TestAction::assert_native_error("a()", JsNativeErrorKind::Type, "not a callable function"),
        TestAction::assert_native_error(
            "a.a()",
            JsNativeErrorKind::Type,
            "not a callable function",
        ),
        TestAction::assert_native_error("b()", JsNativeErrorKind::Type, "not a callable function"),
    ]);
}

#[test]
fn strict_mode_dup_func_parameters() {
    // Checks that a function cannot contain duplicate parameter
    // names in strict mode code as per https://tc39.es/ecma262/#sec-function-definitions-static-semantics-early-errors.
    run_test_actions([TestAction::assert_native_error(
        indoc! {r#"
            'use strict';
            function f(a, b, b) {}
        "#},
        JsNativeErrorKind::Syntax,
        "Duplicate parameter name not allowed in this context at line 2, col 12",
    )]);
}

#[test]
fn duplicate_function_name() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            function f () {}
            function f () {return 12;}
            f()
        "#},
        12,
    )]);
}

#[test]
fn eval_out_of_scope() {
    run_test_actions([
        TestAction::run(indoc! {
        r#"
            function f() {
                var x = null;
                return (function() {
                    return eval("x");
                })();
            }
        "#
        }),
        TestAction::assert_eq("f()", JsValue::null()),
    ]);
}

/// Regression test for issue #4531.
/// `Function` constructor with nested function containing lexical bindings
/// captured by a closure should not panic with "must be declarative environment".
#[test]
fn function_constructor_nested_lexical_binding() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            var code = "\
                function f() {\
                    const a = 42;\
                    return () => { return a; };\
                }\
                return f()();\
            ";
            Function(code)();
        "#},
        42,
    )]);
}

/// Regression tests for issues #5634,
/// A `var` that redeclares a parameter must be initialized from the parameter
/// environment. Closures created in the parameter list keep seeing that environment.
#[test]
fn var_shadowing_parameter_with_initializer_reads_parameter_env() {
    run_test_actions([
        TestAction::assert_eq(
            indoc! {r#"
                function f(a = () => b, b = 2) { var b = 3; return [a(), b].join(); }
                f()
            "#},
            js_str!("2,3"),
        ),
        TestAction::assert_eq(
            indoc! {r#"
                function g(a = 1, b = () => a) { var a = 2; return [a, b()].join(); }
                g()
            "#},
            js_str!("2,1"),
        ),
        TestAction::assert_eq(
            indoc! {r#"
                function m({ a } = { a: () => z }, z = 4) { var z = 5; return [a(), z].join(); }
                m()
            "#},
            js_str!("4,5"),
        ),
        TestAction::assert_eq(
            indoc! {r#"
                function p(b = 2) { var b = 3; return b; }
                p()
            "#},
            3,
        ),
        TestAction::assert_eq(
            indoc! {r#"
                function p(b = 2) { var b; return b; }
                p()
            "#},
            2,
        ),
        TestAction::assert_eq(
            indoc! {r#"
                function h(a = () => b, b = 2) { return [a(), b].join(); }
                h()
            "#},
            js_str!("2,2"),
        ),
        TestAction::assert_eq(
            indoc! {r#"
                function f(b = 1) { var b = 2; return (function () { return b; })(); }
                f()
            "#},
            2,
        ),
        TestAction::assert_eq(
            indoc! {r#"
                "use strict";
                function f(a = () => b, b = 2) { var b; return [a(), b].join(); }
                f()
            "#},
            js_str!("2,2"),
        ),
        TestAction::assert_eq(
            indoc! {r#"
                function f(b = 2) { function b() { return 9; } return b(); }
                f()
            "#},
            9,
        ),
        TestAction::assert_eq(
            indoc! {r#"
                function f(a = 1) { var c = 4; return c; }
                f()
            "#},
            4,
        ),
        TestAction::assert_eq(
            indoc! {r#"
                ((a = () => b, b = 2) => { var b = 3; return [a(), b].join(); })()
            "#},
            js_str!("2,3"),
        ),
    ]);
}

#[test]
fn nested_arrow_functions_have_the_this_of_their_method() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            const object = {
                method() {
                    return [1].map(() => [2].map(() => this.value));
                },
                inBlock() {
                    return (() => {
                        {
                            return () => () => this.value;
                        }
                    })()()();
                },
                inDefaultParameter() {
                    return (() => (value = (() => this.value)()) => value)()();
                },
                value: 3,
            };
        "#}),
        TestAction::assert_eq("object.method()[0][0]", 3),
        TestAction::assert_eq("object.inBlock()", 3),
        TestAction::assert_eq("object.inDefaultParameter()", 3),
    ]);
}

#[test]
fn assign_to_function_expression_name_in_strict_code() {
    let throws = |source: &'static str| {
        TestAction::assert_native_error(
            source,
            JsNativeErrorKind::Type,
            "cannot mutate an immutable binding 'f'",
        )
    };

    run_test_actions([
        throws("(function f() { 'use strict'; f = 1; })()"),
        // The strictness is inherited from the outer code.
        throws("(function () { 'use strict'; (function f() { f = 1; })(); })()"),
        throws("(function () { 'use strict'; (function* f() { f = 1; })().next(); })()"),
        throws("new (class { m() { (function f() { f = 1; })(); } })().m()"),
        throws("new (class { a = (function f() { f = 1; })(); })()"),
        // Only the assignment is in strict code.
        throws("(function f() { (function () { 'use strict'; f = 1; })(); })()"),
        throws("(function f() { new (class { m() { f = 1; } })().m(); })()"),
        throws("(function f() { class C extends (f = 1, Object) {} })()"),
        throws("(function f() { eval('\"use strict\"; f = 1;'); })()"),
        // Other kinds of assignments.
        throws("(function f() { (() => { 'use strict'; f += 1; })(); })()"),
        throws("(function f() { (() => { 'use strict'; f++; })(); })()"),
        throws("(function f() { (() => { 'use strict'; [f] = [1]; })(); })()"),
        throws("(function f() { (() => { 'use strict'; for (f of [1]); })(); })()"),
        throws("(function f() { (() => { 'use strict'; for (f in { a: 1 }); })(); })()"),
    ]);
}

#[test]
fn assign_to_function_expression_name_in_sloppy_code() {
    run_test_actions([
        TestAction::assert(
            "(function f() { f = 1; f += 1; f++; [f] = [1]; for (f of [1]); return typeof f === 'function'; })()",
        ),
        // The assignment is not in strict code, even if the function contains some.
        TestAction::assert(
            "(function f() { (function () { 'use strict'; })(); f = 1; return typeof f === 'function'; })()",
        ),
        // The code after a class is not strict.
        TestAction::assert(
            "(function f() { class C {} f = 1; return typeof f === 'function'; })()",
        ),
        // Shadowed names can be assigned.
        TestAction::assert_eq("(function f(f) { 'use strict'; f = 1; return f; })()", 1),
        TestAction::assert_eq(
            "(function f() { 'use strict'; var f; f = 1; return f; })()",
            1,
        ),
    ]);
}
