use crate::error::RuntimeLimitError;
use crate::vm::CallFrame;
use crate::vm::call_frame::CallFrameLocation;
use crate::vm::source_info::SourcePath;
use crate::{
    Context, JsNativeErrorKind, NativeFunction, TestAction,
    context::{CollectKind, Collected},
    js_string,
    property::Attribute,
    run_test_actions, run_test_actions_with,
    value::internal::JsValue,
};
use boa_ast::Position;
use boa_macros::js_str;
use boa_parser::Source;
use indoc::indoc;

#[test]
fn typeof_string() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            const a = "hello";
            typeof a;
        "#},
        js_str!("string"),
    )]);
}

#[test]
fn typeof_number() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            let a = 1234;
            typeof a;
        "#},
        js_str!("number"),
    )]);
}

#[test]
fn basic_op() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            const a = 1;
            const b = 2;
            a + b
        "#},
        3,
    )]);
}

#[test]
fn position() {
    let context = &mut Context::default();
    context
        .internal_register_global_callable(
            js_string!("check_stack"),
            2,
            NativeFunction::internal_from_copy_closure(context.mc(), |_, _, context| {
                let frame = context.stack_trace().collect::<Vec<&CallFrame>>();

                assert_eq!(frame.len(), 4);
                assert_eq!(
                    frame[0].position(),
                    CallFrameLocation {
                        function_name: js_string!("myOtherFunction"),
                        path: SourcePath::None,
                        position: Some(Position::new(2, 16))
                    }
                );
                assert_eq!(
                    frame[1].position(),
                    CallFrameLocation {
                        function_name: js_string!("<eval>"),
                        path: SourcePath::Eval,
                        position: Some(Position::new(1, 16))
                    }
                );
                assert_eq!(
                    frame[2].position(),
                    CallFrameLocation {
                        function_name: js_string!("myFunction"),
                        path: SourcePath::None,
                        position: Some(Position::new(5, 9))
                    }
                );
                assert_eq!(
                    frame[3].position(),
                    CallFrameLocation {
                        function_name: js_string!("<main>"),
                        path: SourcePath::None,
                        position: Some(Position::new(8, 11))
                    }
                );
                Ok(JsValue::undefined())
            }),
        )
        .expect("Could not register function");
    run_test_actions_with(
        [TestAction::run(indoc! {r#"
            const myOtherFunction = () => {
                check_stack();
            };
            function myFunction() {
                eval("myOtherFunction()");
            }

            myFunction();
        "#})],
        context,
    );
}

#[test]
fn try_catch_finally_from_init() {
    // the initialisation of the array here emits a PopOnReturnAdd op
    //
    // here we test that the stack is not popped more than intended due to multiple catches in the
    // same function, which could lead to VM stack corruption
    run_test_actions([TestAction::assert_opaque_error(
        indoc! {r#"
            try {
                [(() => {throw "h";})()];
            } catch (x) {
                throw "h";
            } finally {
            }
        "#},
        js_str!("h"),
    )]);
}

#[test]
fn multiple_catches() {
    // see explanation on `try_catch_finally_from_init`
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            try {
                try {
                    [(() => {throw "h";})()];
                } catch (x) {
                    throw "h";
                }
            } catch (y) {
            }
        "#},
        JsValue::undefined(),
    )]);
}

#[test]
fn use_last_expr_try_block() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            try {
                19;
                7.5;
                "Hello!";
            } catch (y) {
                14;
                "Bye!"
            }
        "#},
        js_str!("Hello!"),
    )]);
}

#[test]
fn use_last_expr_catch_block() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            try {
                throw Error("generic error");
                19;
                7.5;
            } catch (y) {
                14;
                "Hello!";
            }
        "#},
        js_str!("Hello!"),
    )]);
}

#[test]
fn no_use_last_expr_finally_block() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            try {
            } catch (y) {
            } finally {
                "Unused";
            }
        "#},
        JsValue::undefined(),
    )]);
}

#[test]
fn finally_block_binding_env() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            let buf = "Hey hey";
            try {
            } catch (y) {
            } finally {
                let x = " people";
                buf += x;
            }
            buf
        "#},
        js_str!("Hey hey people"),
    )]);
}

#[test]
fn run_super_method_in_object() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            let proto = {
                m() { return "super"; }
            };
            let obj = {
                v() { return super.m(); }
            };
            Object.setPrototypeOf(obj, proto);
            obj.v();
        "#},
        js_str!("super"),
    )]);
}

#[test]
fn get_reference_by_super() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            var fromA, fromB;
            var A = { fromA: 'a', fromB: 'a' };
            var B = { fromB: 'b' };
            Object.setPrototypeOf(B, A);
            var obj = {
                fromA: 'c',
                fromB: 'c',
                method() {
                    fromA = (() => { return super.fromA; })();
                    fromB = (() => { return super.fromB; })();
                }
            };
            Object.setPrototypeOf(obj, B);
            obj.method();
            fromA + fromB
        "#},
        js_str!("ab"),
    )]);
}

#[test]
fn super_call_constructor_null() {
    run_test_actions([TestAction::assert_native_error(
        indoc! {r#"
            class A extends Object {
                constructor() {
                    Object.setPrototypeOf(A, null);
                    super(A);
                }
            }
            new A();
        "#},
        JsNativeErrorKind::Type,
        "super constructor object must be constructor",
    )]);
}

#[test]
fn super_call_get_constructor_before_arguments_execution() {
    run_test_actions([TestAction::assert(indoc! {r#"
        class A extends Object {
            constructor() {
                super(Object.setPrototypeOf(A, null));
            }
        }
        new A() instanceof A;
    "#})]);
}

#[test]
fn order_of_execution_in_assignment() {
    run_test_actions([
        TestAction::run(indoc! {r#"
                let i = 0;
                let array = [[]];

                array[i++][i++] = i++;
            "#}),
        TestAction::assert_eq("i", 3),
        TestAction::assert_eq("array.length", 1),
        TestAction::assert_eq("array[0].length", 2),
    ]);
}

#[test]
fn order_of_execution_in_assignment_with_comma_expressions() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            let result = "";
            function f(i) {
                result += i;
            }
            let a = [[]];
            (f(1), a)[(f(2), 0)][(f(3), 0)] = (f(4), 123);
            result
        "#},
        js_str!("1234"),
    )]);
}

#[test]
fn loop_runtime_limit() {
    run_test_actions([
        TestAction::assert_eq(
            indoc! {r#"
                for (let i = 0; i < 20; ++i) { }
            "#},
            JsValue::undefined(),
        ),
        TestAction::inspect_context(|context| {
            context.runtime_limits_mut().set_loop_iteration_limit(10);
        }),
        TestAction::assert_runtime_limit_error(
            indoc! {r#"
                for (let i = 0; i < 20; ++i) { }
            "#},
            RuntimeLimitError::LoopIteration,
        ),
        TestAction::assert_eq(
            indoc! {r#"
                for (let i = 0; i < 10; ++i) { }
            "#},
            JsValue::undefined(),
        ),
        TestAction::assert_runtime_limit_error(
            indoc! {r#"
                while (1) { }
            "#},
            RuntimeLimitError::LoopIteration,
        ),
    ]);
}

/// Test that the loop iteration limit allows exactly `limit` body executions
/// and that all loop kinds agree on the count.
///
/// See: <https://github.com/boa-dev/boa/issues/5461>
#[test]
fn loop_iteration_limit_counts_body_executions() {
    run_test_actions([
        TestAction::inspect_context(|context| {
            context.runtime_limits_mut().set_loop_iteration_limit(10);
        }),
        // Loops that run exactly `limit` iterations must complete without error.
        TestAction::assert_eq("var a = 0; for (let i = 0; i < 10; ++i) { a++; } a", 10),
        TestAction::assert_eq("var b = 0; while (b < 10) { b++; } b", 10),
        TestAction::assert_eq("var c = 0; do { c++; } while (c < 10); c", 10),
        TestAction::assert_eq(
            "var d = 0; for (const x of [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]) { d++; } d",
            10,
        ),
        TestAction::assert_eq(
            indoc! {r#"
                var e = 0;
                var o = { k0: 0, k1: 0, k2: 0, k3: 0, k4: 0, k5: 0, k6: 0, k7: 0, k8: 0, k9: 0 };
                for (const k in o) { e++; }
                e
            "#},
            10,
        ),
        // Loops that would exceed the limit must error after exactly `limit`
        // body executions, and `for` and `while` loops must agree.
        TestAction::assert_runtime_limit_error(
            "var forCount = 0; for (let i = 0; i < 1000; ++i) { forCount++; }",
            RuntimeLimitError::LoopIteration,
        ),
        TestAction::assert_eq("forCount", 10),
        TestAction::assert_runtime_limit_error(
            "var whileCount = 0; while (true) { whileCount++; }",
            RuntimeLimitError::LoopIteration,
        ),
        TestAction::assert_eq("whileCount", 10),
        TestAction::assert_runtime_limit_error(
            "var doWhileCount = 0; do { doWhileCount++; } while (true);",
            RuntimeLimitError::LoopIteration,
        ),
        TestAction::assert_eq("doWhileCount", 10),
        TestAction::assert_runtime_limit_error(
            indoc! {r#"
                var forOfCount = 0;
                var infinite = {
                    [Symbol.iterator]() {
                        return { next() { return { done: false, value: 1 }; } };
                    }
                };
                for (const x of infinite) { forOfCount++; }
            "#},
            RuntimeLimitError::LoopIteration,
        ),
        TestAction::assert_eq("forOfCount", 10),
    ]);
}

#[test]
fn recursion_runtime_limit() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            function factorial(n) {
                if (n == 0) {
                    return 1;
                }

                return n * factorial(n - 1);
            }
        "#}),
        TestAction::assert_eq("factorial(8)", JsValue::new(40_320)),
        TestAction::assert_eq("factorial(11)", JsValue::new(39_916_800)),
        TestAction::inspect_context(|context| {
            context.runtime_limits_mut().set_recursion_limit(10);
        }),
        TestAction::assert_runtime_limit_error("factorial(11)", RuntimeLimitError::Recursion),
        TestAction::assert_eq("factorial(8)", JsValue::new(40_320)),
        TestAction::assert_runtime_limit_error(
            indoc! {r#"
                function x() {
                    x()
                }

                x()
            "#},
            RuntimeLimitError::Recursion,
        ),
    ]);
}

#[test]
fn arguments_object_constructor_valid_index() {
    run_test_actions([TestAction::assert_eq(
        indoc! {r#"
            let args;
            function F(a = 1) {
                args = arguments;
            }
            new F();
            typeof args
        "#},
        js_str!("object"),
    )]);
}

#[test]
fn empty_return_values() {
    run_test_actions([
        TestAction::run(indoc! {r#"do {{}} while (false);"#}),
        TestAction::run(indoc! {r#"do try {{}} catch {} while (false);"#}),
        TestAction::run(indoc! {r#"do {} while (false);"#}),
        TestAction::run(indoc! {r#"do try {{}{}} catch {} while (false);"#}),
        TestAction::run(indoc! {r#"do {{}{}} while (false);"#}),
        TestAction::run(indoc! {r#"do {;{}} while (false);"#}),
        TestAction::run(indoc! {r#"do {e: {}} while (false);"#}),
        TestAction::run(indoc! {r#"do {e: ;} while (false);"#}),
        TestAction::run(indoc! {r#"do { break } while (false);"#}),
        TestAction::run(indoc! {r#"while (true) a: break"#}),
        TestAction::run(indoc! {r#"while (true) a: {"a"; break};"#}),
        TestAction::run(indoc! {r#"do {"a";{}} while (false);"#}),
        TestAction::run(indoc! {r#"
            switch (false) {
                default: {}
            }
        "#}),
        TestAction::run(indoc! {r#"
            switch (false) {
                default: {}{}
            }
        "#}),
        TestAction::run(indoc! {r#"
            switch (false) {
                default: ;{}{}
            }
        "#}),
    ]);
}

#[test]
fn truncate_environments_on_non_caught_native_error() {
    let source = "with (new Proxy({}, {has: p => false})) {a}";
    run_test_actions([
        TestAction::assert_native_error(source, JsNativeErrorKind::Reference, "a is not defined"),
        TestAction::assert_native_error(source, JsNativeErrorKind::Reference, "a is not defined"),
    ]);
}

#[test]
fn super_construction_with_parameter_expression() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            class Person {
                constructor(name) {
                    this.name = name;
                }
            }

            class Student extends Person {
                constructor(name = 'unknown') {
                    super(name);
                }
            }
        "#}),
        TestAction::assert_eq("new Student().name", js_str!("unknown")),
        TestAction::assert_eq("new Student('Jack').name", js_str!("Jack")),
    ]);
}

#[test]
fn binary_operands_preserve_left_to_right_evaluation() {
    run_test_actions([
        TestAction::assert_eq("(function() { let x = 1; return x + (x = 2); })()", 3),
        TestAction::assert_eq("(function() { let x = 1; return x | (x = 2); })()", 3),
        TestAction::assert_eq("(function() { let x = 1; return x === (x = 2); })()", false),
        TestAction::assert_eq(
            "(function() { let x = 1; return x < (x = 2) ? 1 : 0; })()",
            1,
        ),
        TestAction::assert_eq(
            "(function() { const x = 1; let y = 0; return x + (y = 2); })()",
            3,
        ),
    ]);
}

/// A function from one context cannot be installed in another: each context
/// owns its heap, so the public boundary refuses the foreign handle.
#[test]
#[should_panic(expected = "root used in a different GcContext")]
fn registering_another_contexts_function_panics() {
    let context1 = &mut Context::default();
    let function = context1
        .eval(Source::from_bytes(indoc! {r"
            var global = 100;

            (function x() {
                return global;
            })
        "}))
        .unwrap();
    assert!(function.is_callable());

    let context2 = &mut Context::default();
    drop(context2.register_global_property(js_string!("func"), function, Attribute::all()));
}

// See: https://github.com/boa-dev/boa/issues/1848
#[test]
fn long_object_chain_gc_trace_stack_overflow() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            let old = {};
            for (let i = 0; i < 100000; i++) {
                old = { old };
            }
        "#}),
        TestAction::inspect_context(|context| {
            assert_eq!(context.collect(), Collected::Ran);
        }),
        TestAction::assert("typeof old.old.old === 'object'"),
    ]);
}

// See: https://github.com/boa-dev/boa/issues/4515
#[test]
fn recursion_in_async_gen_throws_uncatchable_error() {
    run_test_actions([
        TestAction::inspect_context(|context| {
            context.runtime_limits_mut().set_recursion_limit(128);
        }),
        TestAction::assert_runtime_limit_error(
            indoc! {r#"
                async function* f() {}
                f().return({
                  get then() {
                    this.then;
                  },
                });
            "#},
            RuntimeLimitError::Recursion,
        ),
    ]);
}

#[test]
fn recursion_in_setter_throws_uncatchable_error() {
    run_test_actions([
        TestAction::inspect_context(|context| {
            context.runtime_limits_mut().set_recursion_limit(128);
        }),
        TestAction::assert_runtime_limit_error(
            indoc! {r#"
                const obj = {
                  set x(value) {
                    this.x = value;
                  },
                };
                obj.x = 1;
            "#},
            RuntimeLimitError::Recursion,
        ),
    ]);
}

/// A context for frame stress tests: safepoint collections over 4096-byte
/// slabs, so a register the collector misses is left pointing at a freed
/// object. `gc()` requests a full collection at the next safepoint, and
/// the recursion and stack limits allow 10 000 frames.
fn frame_stress_context() -> Context {
    let mut context = crate::tests::small_pages_context();
    context
        .internal_register_global_callable(
            js_string!("gc"),
            0,
            NativeFunction::internal_from_copy_closure(context.mc(), |_, _, context| {
                context.request_collect(CollectKind::Full);
                Ok(JsValue::undefined())
            }),
        )
        .expect("register gc");
    let limits = context.runtime_limits_mut();
    limits.set_recursion_limit(20_000);
    limits.set_stack_size_limit(1 << 20);
    context
}

#[test]
fn deep_recursion_keeps_registers_across_collections() {
    let context = &mut frame_stress_context();
    let collections = context.gc.collection_count();
    run_test_actions_with(
        [
            TestAction::run(indoc! {r#"
                function down(n) {
                    const box = { n, tag: "frame" + n };
                    let pair = [n, n + 1];
                    if (n % 1000 === 0) gc();
                    const below = n === 0 ? 0 : down(n - 1);
                    if (box.n !== n || box.tag !== "frame" + n || pair[1] !== n + 1) {
                        throw new Error("frame " + n + " was corrupted");
                    }
                    return below + 1;
                }
            "#}),
            TestAction::assert_eq("down(10000)", 10_001),
            TestAction::inspect_context(assert_vm_unwound),
            // A second descent reuses the stack slots the first one left behind.
            TestAction::assert_eq("down(10000)", 10_001),
            TestAction::inspect_context(assert_vm_unwound),
        ],
        context,
    );
    assert!(
        context.gc.collection_count() >= collections + 20,
        "collections ran at depth"
    );
}

#[test]
fn generators_resumed_many_times_keep_their_frame() {
    run_test_actions_with(
        [
            TestAction::run_harness(),
            TestAction::run(indoc! {r#"
                function* counter(limit, ...extra) {
                    let total = 0;
                    const keep = { values: [] };
                    for (let i = 0; i < limit; i++) {
                        const got = yield i;
                        total += got;
                        if (i % 500 === 0) {
                            keep.values.push({ i });
                            gc();
                        }
                    }
                    return [total, keep.values.length, extra.length, arguments.length];
                }

                function drive(limit) {
                    const it = counter(limit, "a", "b");
                    let r = it.next();
                    while (!r.done) r = it.next(r.value * 2);
                    return r.value;
                }

                // Two generators resumed alternately, each calling deeper
                // functions from inside its frame.
                function depth(n) { return n === 0 ? 0 : 1 + depth(n - 1); }
                function* walker(tag) {
                    for (let i = 0; i < 2000; i++) yield tag + depth(i % 50);
                }
                function interleave() {
                    const a = walker(1000), b = walker(2000);
                    let sum = 0;
                    for (let i = 0; i < 2000; i++) sum += a.next().value + b.next().value;
                    return sum;
                }

                function* inner() { const o = { v: 1 }; yield o.v; yield o.v + 1; return o.v + 2; }
                function* outer() { let s = 0; for (let i = 0; i < 1000; i++) s += yield* inner(); return s; }
                function delegate() {
                    const it = outer();
                    let r = it.next(), seen = 0;
                    while (!r.done) { seen += r.value; r = it.next(); }
                    return seen + r.value;
                }
            "#}),
            TestAction::assert("equals(drive(5000), [24995000, 10, 2, 3])"),
            TestAction::inspect_context(assert_vm_unwound),
            // sum over i of (1000 + d) + (2000 + d) with d = i % 50.
            TestAction::assert_eq("interleave()", 6_098_000),
            TestAction::assert_eq("delegate()", 6000),
            TestAction::inspect_context(assert_vm_unwound),
        ],
        &mut frame_stress_context(),
    );
}

#[test]
fn exceptions_unwind_many_frames() {
    run_test_actions_with(
        [
            TestAction::run_harness(),
            TestAction::run(indoc! {r#"
                function thrower(n) {
                    const o = { n };
                    if (n === 0) throw new RangeError("bottom");
                    return thrower(n - 1) + o.n;
                }
                function catcher(depth) {
                    if (depth === 0) {
                        try { return thrower(1000); } catch (e) { return "caught:" + e.message; }
                    }
                    const mine = { depth };
                    const r = catcher(depth - 1);
                    if (mine.depth !== depth) throw new Error("catcher frame corrupted");
                    return r;
                }
                let cleanups = 0;
                function guarded(n) {
                    try { return n === 0 ? thrower(500) : guarded(n - 1); } finally { cleanups++; }
                }
            "#}),
            TestAction::assert(indoc! {r#"
                let caught;
                try { thrower(5000); } catch (e) { caught = e; }
                caught instanceof RangeError && caught.message === "bottom"
            "#}),
            TestAction::inspect_context(assert_vm_unwound),
            TestAction::assert_eq("catcher(1000)", js_str!("caught:bottom")),
            TestAction::assert(indoc! {r#"
                let message;
                try { guarded(1000); } catch (e) { message = e.message; }
                message === "bottom" && cleanups === 1001
            "#}),
            // An uncatchable runtime limit error unwinds every frame.
            TestAction::inspect_context(|context| {
                context.runtime_limits_mut().set_recursion_limit(2000);
            }),
            TestAction::assert_runtime_limit_error("thrower(5000)", RuntimeLimitError::Recursion),
            TestAction::inspect_context(assert_vm_unwound),
            TestAction::assert_eq("catcher(100)", js_str!("caught:bottom")),
        ],
        &mut frame_stress_context(),
    );
}

#[test]
fn native_callbacks_reenter_the_vm() {
    run_test_actions_with(
        [
            TestAction::run_harness(),
            TestAction::run(indoc! {r#"
                function leaf(z) { const o = { z }; return o.z * 2; }
                const getterObj = { get value() { return [1, 2].map(leaf).reduce((a, b) => a + b, 0); } };
                function nested() {
                    return [1, 2, 3].map((x) =>
                        [x, x + 1]
                            .map((y) => [y].map((z) => leaf(z) + getterObj.value - 6).reduce((a, b) => a + b, 0))
                            .reduce((a, b) => a + b, 0),
                    );
                }
                function viaCallApply(n) {
                    if (n === 0) return Reflect.apply(leaf, null, [21]);
                    const bound = viaCallApply.bind(null);
                    return n % 2 ? bound.call(null, n - 1) : viaCallApply.apply(null, [n - 1]);
                }
                function throwsFromCallback() {
                    return [1, 2, 3].map((x) => [x].map((y) => {
                        if (y === 3) throw new TypeError("from callback " + y);
                        return y;
                    }));
                }
            "#}),
            TestAction::assert("equals(nested(), [6, 10, 14])"),
            TestAction::assert_eq("viaCallApply(200)", 42),
            TestAction::inspect_context(assert_vm_unwound),
            TestAction::assert(indoc! {r#"
                let message;
                try { throwsFromCallback(); } catch (e) { message = e.message; }
                message === "from callback 3"
            "#}),
            TestAction::inspect_context(assert_vm_unwound),
            TestAction::assert("equals([3, 1, 2].sort((a, b) => leaf(a) - leaf(b)), [1, 2, 3])"),
            TestAction::assert("equals(nested(), [6, 10, 14])"),
            TestAction::inspect_context(assert_vm_unwound),
        ],
        &mut frame_stress_context(),
    );
}

#[test]
fn registers_start_undefined_in_every_frame() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(indoc! {r#"
            function tdz() {
                try { return x; } catch (e) { return e instanceof ReferenceError; }
                let x = 1;
            }
            function hoisted() { var r = v; var v = 1; return r; }
            function locals() { let a; var b; const c = undefined; return [a, b, c]; }
            // Leaves objects and strings in the stack slots the next frame's
            // registers occupy.
            function filler() {
                let a = {}, b = { b: 1 }, c = [1], d = "str" + a, e = function () {};
                return [a, b, c, d, e].length;
            }
        "#}),
        TestAction::assert("filler() === 5 && tdz()"),
        TestAction::assert("filler() === 5 && hoisted() === undefined"),
        TestAction::assert("filler() === 5 && equals(locals(), [undefined, undefined, undefined])"),
        TestAction::inspect_context(assert_vm_unwound),
    ]);
}

/// `Error.prototype.stack` lists the bytecode and native frames that were live
/// when the error was created or thrown, with each caller at its call site.
#[test]
fn error_stack_lists_live_frames() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            function inner() { return new Error("boom").stack; }
            function viaMap() { return [1].map(function mapper() { return inner(); })[0]; }
            function* gen() { yield inner(); }
            function viaGen() { return gen().next().value; }
            function outer() { return viaMap(); }
            function deepMap(n) {
                if (n === 0) throw new TypeError("x");
                return [n].map(function cb(v) { return deepMap(v - 1); });
            }
            function stackOf(f) { try { f(); } catch (e) { return e.stack; } }
            const native = (s) => s.replace(/\(native[^)]*\)/g, "(native)");
        "#}),
        TestAction::assert_eq(
            "native(outer())",
            js_str!(
                "    at inner (unknown at :1:27)\n    at mapper (unknown at :2:68)\n    at map (native)\n    at viaMap (unknown at :2:35)\n    at outer (unknown at :5:33)\n    at <main> (unknown at :1:13)\n"
            ),
        ),
        // A native calling a native that calls back into JS.
        TestAction::assert_eq(
            "native(Reflect.apply(Array.prototype.map, [1], [inner])[0])",
            js_str!(
                "    at inner (unknown at :1:27)\n    at map (native)\n    at apply (native)\n    at <main> (unknown at :1:21)\n"
            ),
        ),
        // A resumed generator frame sits above the native `next`.
        TestAction::assert_eq(
            "native(viaGen())",
            js_str!(
                "    at inner (unknown at :1:27)\n    at gen (unknown at :3:30)\n    at next (native)\n    at viaGen (unknown at :4:38)\n    at <main> (unknown at :1:14)\n"
            ),
        ),
        // Thrown errors record the frames they were thrown through.
        TestAction::assert_eq(
            "native(stackOf(() => deepMap(2)))",
            js_str!(
                "    at deepMap (unknown at :7:24)\n    at cb (unknown at :8:51)\n    at map (native)\n    at deepMap (unknown at :8:19)\n    at cb (unknown at :8:51)\n    at map (native)\n    at deepMap (unknown at :8:19)\n    at <main> (unknown at :1:29)\n    at stackOf (unknown at :10:30)\n    at <main> (unknown at :1:15)\n"
            ),
        ),
    ]);
}

#[test]
fn with_object_environment_call_single_lookup_and_this() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            let emptyHasCount = 0;
            const emptyProxy = new Proxy({}, {
                has(t, p) {
                    if (p === "Object") {
                        emptyHasCount++;
                    }
                    return Reflect.has(t, p);
                }
            });
            with (emptyProxy) {
                Object();
            }

            let hasCount = 0;
            let callThis = null;
            const target = {
                fn() {
                    callThis = this;
                }
            };
            const proxy = new Proxy(target, {
                has(t, p) {
                    if (p === "fn") {
                        hasCount++;
                    }
                    return Reflect.has(t, p);
                }
            });
            with (proxy) {
                fn();
            }
        "#}),
        TestAction::assert_eq("emptyHasCount", 1),
        TestAction::assert_eq("hasCount", 2),
        TestAction::assert("callThis === proxy"),
    ]);
}

#[test]
fn with_object_environment_binding_deleted_in_unscopables() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            let unscopablesCalled = 0;
            const env = {
                binding: 42,
                get [Symbol.unscopables]() {
                    unscopablesCalled++;
                    delete env.binding;
                    return null;
                }
            };
            let sloppyResult = null;
            with (env) {
                sloppyResult = binding;
            }

            let strictThrew = false;
            const envStrict = {
                binding: 42,
                get [Symbol.unscopables]() {
                    delete envStrict.binding;
                    return null;
                }
            };
            with (envStrict) {
                try {
                    (function() {
                        "use strict";
                        return binding;
                    })();
                } catch (e) {
                    if (e instanceof ReferenceError) {
                        strictThrew = true;
                    }
                }
            }
        "#}),
        TestAction::assert_eq("unscopablesCalled", 1),
        TestAction::assert("sloppyResult === undefined"),
        TestAction::assert("strictThrew === true"),
    ]);
}

#[test_case::test_case("++", "2", "1"; "increment")]
#[test_case::test_case("--", "0", "-1"; "decrement")]
fn local_postfix_update_returns_numeric_value(op: &str, updated_one: &str, updated_zero: &str) {
    for (initial, old, updated) in [
        ("'1'", "1", updated_one),
        ("true", "1", updated_one),
        ("null", "0", updated_zero),
        ("1", "1", updated_one),
        ("1n", "1n", if op == "++" { "2n" } else { "0n" }),
        ("undefined", "NaN", "NaN"),
        ("-0", "-0", if op == "++" { "1" } else { "-1" }),
        ("({ valueOf() { return 1; } })", "1", updated_one),
    ] {
        let body =
            format!("const old = n{op}; return Object.is(old, {old}) && Object.is(n, {updated});");
        for source in [
            format!("(() => {{ var n = {initial}; {body} }})()"),
            format!("(() => {{ let n = {initial}; {body} }})()"),
            format!("(function(n) {{ {body} }})({initial})"),
            format!("(function(n) {{ 'use strict'; {body} }})({initial})"),
        ] {
            run_test_actions([TestAction::assert(source)]);
        }
    }
}

#[test_case::test_case("++"; "increment")]
#[test_case::test_case("--"; "decrement")]
fn local_postfix_update_converts_once(op: &str) {
    run_test_actions([TestAction::assert(format!(
        "(() => {{
            let calls = 0;
            let n = {{ [Symbol.toPrimitive]() {{ calls++; return 1n; }} }};
            const old = n{op};
            return old === 1n && n === {}n && calls === 1;
        }})()",
        if op == "++" { 2 } else { 0 },
    ))]);
}

#[test_case::test_case("++"; "increment")]
#[test_case::test_case("--"; "decrement")]
fn local_postfix_update_preserves_binding_on_conversion_error(op: &str) {
    for stmt in [
        format!("const old = n{op};"),
        format!("n{op};"),
        format!("const next = {op}n;"),
        format!("{op}n;"),
    ] {
        run_test_actions([TestAction::assert(format!(
            "(() => {{
                let n = {{ [Symbol.toPrimitive]() {{ throw 42; }} }};
                const original = n;
                try {{ {stmt} }} catch (error) {{
                    return error === 42 && n === original;
                }}
                return false;
            }})()"
        ))]);
    }
}

fn assert_vm_unwound(context: &mut Context) {
    assert_eq!(context.vm.frames.len(), 1, "only the dummy frame remains");
    assert_eq!(context.vm.stack.stack.len(), 0, "the VM stack is empty");
}

#[test]
fn uncaught_throws_truncate_the_stack() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            function thrower(n) {
                const a = 1, b = 2, c = 3;
                if (n === 0) throw new RangeError("bottom");
                return thrower(n - 1) + a + b + c;
            }
            function depth(n) { return n === 0 ? 0 : 1 + depth(n - 1); }
        "#}),
        TestAction::assert_native_error("thrower(400)", JsNativeErrorKind::Range, "bottom"),
        TestAction::inspect_context(assert_vm_unwound),
        TestAction::assert_native_error("thrower(400)", JsNativeErrorKind::Range, "bottom"),
        TestAction::assert_native_error("thrower(400)", JsNativeErrorKind::Range, "bottom"),
        TestAction::assert_native_error("thrower(400)", JsNativeErrorKind::Range, "bottom"),
        TestAction::assert_native_error(
            "[1].map(() => thrower(300))",
            JsNativeErrorKind::Range,
            "bottom",
        ),
        TestAction::inspect_context(assert_vm_unwound),
        TestAction::assert_eq("depth(400)", 400),
    ]);
}

fn panicking_native_context() -> Context {
    let mut context = crate::tests::small_pages_context();
    context
        .internal_register_global_callable(
            js_string!("boom"),
            0,
            NativeFunction::internal_from_fn_ptr(|_, _, _| panic!("native panic")),
        )
        .expect("register boom");
    context
}

fn assert_panic_unwinds_vm<R>(context: &mut Context, evaluate: impl FnOnce(&mut Context) -> R) {
    let stack = context.vm.stack.stack.len();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| evaluate(context)));
    assert!(result.is_err(), "the native panic propagates");
    assert_eq!(context.vm.frames.len(), 1, "only the dummy frame remains");
    assert_eq!(
        context.vm.stack.stack.len(),
        stack,
        "values left on the stack"
    );
    assert!(
        context.vm.native_frames.is_empty(),
        "a native frame entry outlived its call"
    );
    assert_eq!(
        (context.vm.run_depth, context.vm.host_call_depth),
        (0, 0),
        "a run or host call outlived its unwind"
    );
}

fn push_caller_stand_in_values(context: &mut Context) {
    for _ in 0..8 {
        context.vm.stack.push(JsValue::from(7));
    }
}

#[test]
fn native_panic_leaves_vm_balanced() {
    let context = &mut panicking_native_context();
    assert_panic_unwinds_vm(context, |context| {
        context.eval(Source::from_bytes("[1].map((x) => boom(x))"))
    });
}

#[test]
fn native_panic_in_module_leaves_vm_balanced() {
    let context = &mut panicking_native_context();
    let module = crate::Module::parse(Source::from_bytes("boom();"), None, context).expect("parse");
    let _loaded = module.load(context);
    context.run_jobs().expect("load");
    module.link(context).expect("link");
    assert_panic_unwinds_vm(context, |context| module.evaluate(context));
}

#[test]
fn dropped_async_script_future_leaves_vm_balanced() {
    use std::{future::Future, pin::pin, task};

    let context = &mut Context::default();
    let script = crate::Script::parse(
        Source::from_bytes("let n = 0; for (let i = 0; i < 1e6; i++) { n += i; } n"),
        None,
        context,
    )
    .expect("parse");
    {
        let mut future = pin!(script.evaluate_async_with_budget(context, 1));
        let mut cx = task::Context::from_waker(task::Waker::noop());
        assert!(
            future.as_mut().poll(&mut cx).is_pending(),
            "the budget yields"
        );
    }
    assert_vm_unwound(context);
    assert!(
        !context.vm.in_engine_code(),
        "the dropped run is still counted"
    );
}

#[test]
fn native_panic_in_generator_restores_caller_stack() {
    let context = &mut panicking_native_context();
    push_caller_stand_in_values(context);
    assert_panic_unwinds_vm(context, |context| {
        context.eval(Source::from_bytes(
            "function* g() { yield 1; boom(); } const it = g(); it.next(); it.next();",
        ))
    });
    assert!(
        context
            .vm
            .stack
            .stack
            .iter()
            .all(|v| *v == JsValue::from(7)),
        "the caller's stack was replaced"
    );
}

#[test]
fn native_panic_in_generator_caught_by_native_keeps_caller_registers() {
    let context = &mut panicking_native_context();
    context
        .internal_register_global_callable(
            js_string!("trap"),
            1,
            NativeFunction::internal_from_fn_ptr(|_, args, context| {
                let f = args[0].as_object().expect("a function");
                let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    f.call(&JsValue::undefined(), &[], context)
                }))
                .is_err();
                Ok(caught.into())
            }),
        )
        .expect("register trap");
    let result = context.eval(Source::from_bytes(indoc! {r#"
        function* g() { yield 1; boom(); }
        const it = g();
        it.next();
        function caller(a, b, c) {
            const x = a + 1, y = b + 2, z = c + 3;
            const caught = trap(() => it.next());
            return `${caught}:${x}:${y}:${z}`;
        }
        caller(10, 20, 30)
    "#}));
    assert_eq!(
        result.map_err(|e| e.to_string()),
        Ok(js_string!("true:11:22:33").into())
    );
}

#[cfg(feature = "experimental")]
#[test]
fn from_async_uncatchable_error_restores_caller_stack() {
    let context = &mut Context::default();
    context.runtime_limits_mut().set_loop_iteration_limit(100);
    context
        .internal_eval(Source::from_bytes(indoc! {r#"
            async function* items() { yield 1; yield 2; }
            Array.fromAsync(items(), (x) => { while (true) {} });
        "#}))
        .expect("the call itself returns a promise");
    push_caller_stand_in_values(context);
    let err = context
        .internal_run_jobs()
        .expect_err("the loop limit surfaces");
    assert_eq!(
        err.as_engine(),
        Some(RuntimeLimitError::LoopIteration.into()),
        "unexpected error: {err}"
    );
    assert_eq!(context.vm.frames.len(), 1, "only the dummy frame remains");
    assert_eq!(context.vm.stack.stack.len(), 8, "values left on the stack");
    assert!(
        context
            .vm
            .stack
            .stack
            .iter()
            .all(|v| *v == JsValue::from(7)),
        "the caller's stack was replaced"
    );
}
