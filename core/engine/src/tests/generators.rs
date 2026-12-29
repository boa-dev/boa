use crate::{JsValue, TestAction, run_test_actions};
use boa_macros::js_str;
use indoc::indoc;

#[test]
fn basic_yield() {
    // Checks that yield produces the correct value with done: false,
    // and that exhausting the generator returns undefined with done: true.
    run_test_actions([
        TestAction::run(indoc! {r#"
            function* gen() {
                yield 1;
                yield 2;
                yield 3;
            }
            const g = gen();
            let r1 = g.next();
            let r2 = g.next();
            let r3 = g.next();
            let r4 = g.next();
        "#}),
        TestAction::assert_eq("r1.value", 1),
        TestAction::assert_eq("r1.done", false),
        TestAction::assert_eq("r2.value", 2),
        TestAction::assert_eq("r2.done", false),
        TestAction::assert_eq("r3.value", 3),
        TestAction::assert_eq("r3.done", false),
        TestAction::assert_eq("r4.value", JsValue::undefined()),
        TestAction::assert_eq("r4.done", true),
    ]);
}

#[test]
fn explicit_return() {
    // Checks that `return <value>` inside a generator produces {value, done: true}
    // and that subsequent .next() calls return {undefined, true}.
    run_test_actions([
        TestAction::run(indoc! {r#"
            function* gen() {
                yield 1;
                return 42;
            }
            const g = gen();
            let r1 = g.next();
            let r2 = g.next();
            let r3 = g.next();
        "#}),
        TestAction::assert_eq("r1.value", 1),
        TestAction::assert_eq("r1.done", false),
        TestAction::assert_eq("r2.value", 42),
        TestAction::assert_eq("r2.done", true),
        TestAction::assert_eq("r3.value", JsValue::undefined()),
        TestAction::assert_eq("r3.done", true),
    ]);
}

#[test]
fn next_with_value() {
    // Checks that the argument to .next(value) becomes the result of the
    // yield expression inside the generator.
    run_test_actions([
        TestAction::run(indoc! {r#"
            function* gen() {
                let a = yield 1;
                let b = yield a + 10;
                return a + b;
            }
            const g = gen();
            let r1 = g.next();
            let r2 = g.next(5);
            let r3 = g.next(20);
        "#}),
        TestAction::assert_eq("r1.value", 1),
        TestAction::assert_eq("r1.done", false),
        TestAction::assert_eq("r2.value", 15),
        TestAction::assert_eq("r2.done", false),
        TestAction::assert_eq("r3.value", 25),
        TestAction::assert_eq("r3.done", true),
    ]);
}

#[test]
fn return_method() {
    // Checks that calling .return(value) terminates the generator early
    // and produces {value, done: true}.
    run_test_actions([
        TestAction::run(indoc! {r#"
            function* gen() {
                yield 1;
                yield 2;
                yield 3;
            }
            const g = gen();
            let r1 = g.next();
            let r2 = g.return(99);
            let r3 = g.next();
        "#}),
        TestAction::assert_eq("r1.value", 1),
        TestAction::assert_eq("r1.done", false),
        TestAction::assert_eq("r2.value", 99),
        TestAction::assert_eq("r2.done", true),
        TestAction::assert_eq("r3.value", JsValue::undefined()),
        TestAction::assert_eq("r3.done", true),
    ]);
}

#[test]
fn throw_method_uncaught() {
    // Checks that calling .throw(error) propagates the error to the caller
    // when the generator doesn't catch it, and marks the generator as completed.
    run_test_actions([
        TestAction::run(indoc! {r#"
            function* gen() {
                yield 1;
                yield 2;
            }
            const g = gen();
            let r1 = g.next();
            let threw = false;
            try {
                g.throw(new Error("boom"));
            } catch (e) {
                threw = true;
                var errMsg = e.message;
            }
            let r2 = g.next();
        "#}),
        TestAction::assert_eq("r1.value", 1),
        TestAction::assert_eq("r1.done", false),
        TestAction::assert_eq("threw", true),
        TestAction::assert_eq("errMsg", js_str!("boom")),
        TestAction::assert_eq("r2.value", JsValue::undefined()),
        TestAction::assert_eq("r2.done", true),
    ]);
}

#[test]
fn throw_method_caught() {
    // Checks that .throw(error) can be caught inside the generator via try/catch,
    // allowing the generator to continue yielding.
    run_test_actions([
        TestAction::run(indoc! {r#"
            function* gen() {
                let result;
                try {
                    result = yield 1;
                } catch (e) {
                    result = "caught: " + e.message;
                }
                yield result;
                return "done";
            }
            const g = gen();
            let r1 = g.next();
            let r2 = g.throw(new Error("oops"));
            let r3 = g.next();
        "#}),
        TestAction::assert_eq("r1.value", 1),
        TestAction::assert_eq("r1.done", false),
        TestAction::assert_eq("r2.value", js_str!("caught: oops")),
        TestAction::assert_eq("r2.done", false),
        TestAction::assert_eq("r3.value", js_str!("done")),
        TestAction::assert_eq("r3.done", true),
    ]);
}

#[test]
fn exhausted_generator() {
    // Checks that calling .next() on an already-completed generator
    // always returns {value: undefined, done: true}.
    run_test_actions([
        TestAction::run(indoc! {r#"
            function* gen() {
                yield 1;
            }
            const g = gen();
            g.next();
            g.next();
            let r1 = g.next();
            let r2 = g.next();
            let r3 = g.next();
        "#}),
        TestAction::assert_eq("r1.value", JsValue::undefined()),
        TestAction::assert_eq("r1.done", true),
        TestAction::assert_eq("r2.value", JsValue::undefined()),
        TestAction::assert_eq("r2.done", true),
        TestAction::assert_eq("r3.value", JsValue::undefined()),
        TestAction::assert_eq("r3.done", true),
    ]);
}

#[test]
fn return_before_start() {
    // Checks that calling .return() on a generator that hasn't started
    // completes it immediately without executing any body code.
    run_test_actions([
        TestAction::run(indoc! {r#"
            let bodyRan = false;
            function* gen() {
                bodyRan = true;
                yield 1;
            }
            const g = gen();
            let r1 = g.return(42);
            let r2 = g.next();
        "#}),
        TestAction::assert_eq("bodyRan", false),
        TestAction::assert_eq("r1.value", 42),
        TestAction::assert_eq("r1.done", true),
        TestAction::assert_eq("r2.value", JsValue::undefined()),
        TestAction::assert_eq("r2.done", true),
    ]);
}

#[test]
fn throw_before_start() {
    // Checks that calling .throw() on a generator that hasn't started
    // completes it immediately and propagates the error without executing any body code.
    run_test_actions([
        TestAction::run(indoc! {r#"
            let bodyRan = false;
            function* gen() {
                bodyRan = true;
                yield 1;
            }
            const g = gen();
            let threw = false;
            try {
                g.throw(new Error("early"));
            } catch (e) {
                threw = true;
                var errMsg = e.message;
            }
            let r1 = g.next();
        "#}),
        TestAction::assert_eq("bodyRan", false),
        TestAction::assert_eq("threw", true),
        TestAction::assert_eq("errMsg", js_str!("early")),
        TestAction::assert_eq("r1.value", JsValue::undefined()),
        TestAction::assert_eq("r1.done", true),
    ]);
}

#[test]
fn generator_return_value_survives_iterator_close() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            function make(onGet) {
                const it = { next() { return { done: false }; } };
                return {
                    [Symbol.iterator]() {
                        return new Proxy(it, {
                            get(t, k) { return k === "return" ? onGet() : t[k]; },
                        });
                    },
                };
            }
            const method = () => function () { return {}; };
            const missing = () => { (function () {})(); return undefined; };
            function* destructure(i) { [{} = yield] = i; }
            function* loop(i) { for (const x of i) yield x; }
            function run(g, onGet) {
                const gen = g(make(onGet));
                gen.next();
                return gen.return(777).value;
            }
        "#}),
        TestAction::assert_eq("run(destructure, method)", 777),
        TestAction::assert_eq("run(destructure, missing)", 777),
        TestAction::assert_eq("run(loop, method)", 777),
        TestAction::assert_eq("run(loop, missing)", 777),
    ]);
}

#[test]
fn generator_surfaces_inner_iterator_exception_on_return() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            function inner() {
              const it = { next() { return { done: false }; } };
              return {
                [Symbol.iterator]() {
                  return new Proxy(it, {
                    get(t, k) {
                      if (k === "return") {
                        throw "lookup"
                      }
                      return t[k]
                    },
                  });
                },
              };
            }

            function* loop(i) {
              for (const x of i) yield x;
            }

            const g = loop(inner());
        "#}),
        TestAction::assert_opaque_error("g.next(); g.return();", js_str!("lookup")),
    ]);
}

#[test]
fn generator_throws_overrides_iterator_return_throws() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var called = false;
            function inner() {
              const it = { next() { return { done: false }; } };
              return {
                [Symbol.iterator]() {
                  return new Proxy(it, {
                    get(t, k) {
                      if (k === "return") {
                        called = true;
                        throw "inner"
                      }
                      return t[k]
                    },
                  });
                },
              };
            }

            function* loop(i) {
              for (const x of i) {
                throw "outer";
              }
            }

            const g = loop(inner());
        "#}),
        TestAction::assert_opaque_error("g.next()", js_str!("outer")),
        TestAction::assert("called"),
    ]);
}

#[test]
fn async_generator_return_value_survives_iterator_close() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var output;
            const it = {
                [Symbol.asyncIterator]() { return this; },
                async next() { return { done: false }; },
                async return() { return { done: true, value: 776}; },
            };
            async function* loop(i) { for await (const x of it) yield x; }
            (async () => {
                const gen = loop();
                await gen.next();
                output = (await gen.return(777)).value
            })();
        "#}),
        TestAction::inspect_context(|ctx| ctx.run_jobs().expect("no errors")),
        TestAction::assert_eq("output", 777),
    ]);
}
