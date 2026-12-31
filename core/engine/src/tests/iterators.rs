use indoc::indoc;

use crate::{TestAction, js_str, run_test_actions};

#[test]
fn iterator_close_in_continue_before_jobs() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(indoc! {r#"
            var actual = [];

            var iter = {
                [Symbol.iterator]() {
                    return this;
                },
                next() {
                    actual.push("call next");
                    return {
                        done: false,
                    };
                },
                get return() {
                    actual.push("get return");
                    return function () {
                        actual.push("return call");
                        return {
                            done: true
                        }
                    }
                }
            };

            Promise.resolve(0)
                .then(() => actual.push("tick 1"))
                .then(() => actual.push("tick 2"));

            void async function f() {
                actual.push("async fn start");
                let count = 0;
                loop: while (count === 0) {
                    count++;
                    for (_ of iter) {
                        continue loop;
                    }
                }
                actual.push("async fn end");
            }();
        "#}),
        TestAction::inspect_context(|ctx| ctx.run_jobs().unwrap()),
        TestAction::assert(indoc! {r#"
            arrayEquals(
                actual,
                [
                    "async fn start",
                    "call next",
                    "get return",
                    "return call",
                    "async fn end",
                    "tick 1",
                    "tick 2",
                ]
            )
            "#}),
    ]);
}

#[test]
fn async_iterator_close_in_continue_is_awaited() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(indoc! {r#"
            var actual = [];

            var asyncIter = {
                [Symbol.asyncIterator]() {
                    return this;
                },
                next() {
                    actual.push("async call next");
                    return {
                        done: false,
                    };
                },
                get return() {
                    actual.push("get async return");
                    return function () {
                        actual.push("async return call");
                        return {
                            done: true
                        };
                    }
                }
            };

            Promise.resolve(0)
                .then(() => actual.push("tick 1"))
                .then(() => actual.push("tick 2"))
                .then(() => actual.push("tick 3"));

            void async function f() {
                actual.push("async fn start");
                let count = 0;
                loop: while (count === 0) {
                    count++;
                    for await (__ of asyncIter) {
                        continue loop;
                    }
                }
                actual.push("async fn end");
            }();
        "#}),
        TestAction::inspect_context(|ctx| ctx.run_jobs().unwrap()),
        TestAction::assert(indoc! {r#"
            arrayEquals(
                actual,
                [
                    "async fn start",
                    "async call next",
                    "tick 1",
                    "get async return",
                    "async return call",
                    "tick 2",
                    "async fn end",
                    "tick 3"
                ]
            )
        "#}),
    ]);
}

#[test]
fn mixed_iterators_close_in_continue() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(indoc! {r#"
            var actual = [];

            var iter = {
                [Symbol.iterator]() {
                    return this;
                },
                next() {
                    actual.push("call next");
                    return {
                        done: false,
                    };
                },
                get return() {
                    actual.push("get return");
                    return function () {
                        actual.push("return call");
                        return {
                            done: true
                        }
                    }
                }
            };

            var asyncIter = {
                [Symbol.asyncIterator]() {
                    return this;
                },
                next() {
                    actual.push("async call next");
                    return {
                        done: false,
                    };
                },
                get return() {
                    actual.push("get async return");
                    return function () {
                        actual.push("async return call");
                        return {
                            done: true
                        };
                    }
                }
            };

            Promise.resolve(0)
                .then(() => actual.push("tick 1"))
                .then(() => actual.push("tick 2"))
                .then(() => actual.push("tick 3"));

            void async function f() {
                actual.push("async fn start");
                let count = 0;
                loop: while (count === 0) {
                    count++;
                    for (_ of iter) {
                        for await (__ of asyncIter) {
                            continue loop;
                        }
                    }
                }
                actual.push("async fn end");
            }();
        "#}),
        TestAction::inspect_context(|ctx| ctx.run_jobs().unwrap()),
        TestAction::assert(indoc! {r#"
            arrayEquals(
                actual,
                [
                    "async fn start",
                    "call next",
                    "async call next",
                    "tick 1",
                    "get async return",
                    "async return call",
                    "tick 2",
                    "get return",
                    "return call",
                    "async fn end",
                    "tick 3",
                ]
            )
        "#}),
    ]);
}

#[test]
fn array_rest_iterator_first_result_done() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(indoc! {r#"
            let calls = 0;
            const it = {
                [Symbol.iterator]() {
                    return this;
                },
                next() {
                    calls++;
                    return { done: true };
                }
            };
            const [x, ...y] = it;

            let assignCalls = 0;
            const it2 = {
                [Symbol.iterator]() {
                    return this;
                },
                next() {
                    assignCalls++;
                    return { done: true };
                }
            };
            let a, b;
            [a, ...b] = it2;
        "#}),
        TestAction::assert_eq("calls", 1),
        TestAction::assert("x === undefined"),
        TestAction::assert("arrayEquals(y, [])"),
        TestAction::assert_eq("assignCalls", 1),
        TestAction::assert("a === undefined"),
        TestAction::assert("arrayEquals(b, [])"),
    ]);
}

#[test]
fn array_rest_iterator_multiple_values() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(indoc! {r#"
            let calls = 0;
            const values = [1, 2, 3];
            const it = {
                [Symbol.iterator]() {
                    return this;
                },
                next() {
                    calls++;
                    if (values.length > 0) {
                        return { value: values.shift(), done: false };
                    }
                    return { done: true };
                }
            };
            const [first, ...rest] = it;
        "#}),
        TestAction::assert_eq("first", 1),
        TestAction::assert("arrayEquals(rest, [2, 3])"),
        TestAction::assert_eq("calls", 4),
    ]);
}

#[test]
fn array_rest_iterator_next_throws() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            let calls = 0;
            const it = {
                [Symbol.iterator]() {
                    return this;
                },
                next() {
                    calls++;
                    if (calls === 2) {
                        throw new Error("iterator next error");
                    }
                    return { value: calls, done: false };
                }
            };
            let caught = false;
            let errorMsg = "";
            try {
                const [first, ...rest] = it;
            } catch (err) {
                caught = true;
                errorMsg = err.message;
            }
        "#}),
        TestAction::assert("caught"),
        TestAction::assert_eq("calls", 2),
        TestAction::assert("errorMsg === 'iterator next error'"),
    ]);
}

#[test]
fn array_rest_normal_destructuring() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(indoc! {r#"
            const [a, b, ...rest] = [1, 2, 3, 4, 5];
            const [...all] = [10, 20];
            const [x, ...empty] = [42];
            const [...emptyAll] = [];
        "#}),
        TestAction::assert_eq("a", 1),
        TestAction::assert_eq("b", 2),
        TestAction::assert("arrayEquals(rest, [3, 4, 5])"),
        TestAction::assert("arrayEquals(all, [10, 20])"),
        TestAction::assert_eq("x", 42),
        TestAction::assert("arrayEquals(empty, [])"),
        TestAction::assert("arrayEquals(emptyAll, [])"),
    ]);
}

#[test]
fn array_rest_iterator_already_done_before_rest() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(indoc! {r#"
            let calls = 0;
            const it = {
                [Symbol.iterator]() {
                    return this;
                },
                next() {
                    calls++;
                    if (calls === 1) {
                        return { value: "first", done: false };
                    }
                    return { done: true };
                }
            };
            const [a, b, ...rest] = it;
        "#}),
        TestAction::assert_eq("calls", 2),
        TestAction::assert("a === 'first'"),
        TestAction::assert("b === undefined"),
        TestAction::assert("arrayEquals(rest, [])"),
    ]);
}

/// Runs `body` in the `try` block of every iteration of a `for...of` loop, and returns the values
/// that the loop produced until it finished.
fn caught_in_every_iteration(body: &str) -> String {
    format!(
        indoc! {r#"
            (() => {{
                const values = [];
                for (const value of ["a", "b", "c"]) {{
                    if (values.length > 5) return "the loop does not end: " + values;
                    try {{ {} }} catch {{ values.push(value); }}
                }}
                return values.join();
            }})()
        "#},
        body
    )
}

#[test]
fn throw_in_for_in_keeps_the_outer_iterator() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            const object = { x: 1, y: 2 };
            function thrower() { throw new Error("thrown"); }
        "#}),
        TestAction::assert_eq(
            caught_in_every_iteration("for (const key in object) { throw key; }"),
            js_str!("a,b,c"),
        ),
        TestAction::assert_eq(
            caught_in_every_iteration("for (const key in object) { thrower(); }"),
            js_str!("a,b,c"),
        ),
        TestAction::assert_eq(
            caught_in_every_iteration("for (const { missing = thrower() } in object);"),
            js_str!("a,b,c"),
        ),
        TestAction::assert_eq(
            caught_in_every_iteration("for (object.z[0] in object);"),
            js_str!("a,b,c"),
        ),
        TestAction::assert_eq(
            caught_in_every_iteration(
                "for (const i in object) for (const j of [1]) for (const k in object) thrower();",
            ),
            js_str!("a,b,c"),
        ),
        TestAction::assert_eq(
            caught_in_every_iteration(
                "try { for (const key in object) thrower(); } finally { object.x++; }",
            ),
            js_str!("a,b,c"),
        ),
        // An exception that is caught inside of the loop doesn't end it.
        TestAction::assert_eq(
            indoc! {r#"
                (() => {
                    const keys = [];
                    for (const key in object) {
                        try { thrower(); } catch { keys.push(key); }
                    }
                    return keys.join();
                })()
            "#},
            js_str!("x,y"),
        ),
    ]);
}

#[test]
fn throw_in_for_in_closes_the_outer_iterator() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            let closed = 0;
            function* values() { try { yield 1; yield 2; } finally { closed++; } }
        "#}),
        TestAction::assert_opaque_error(
            "for (const value of values()) { for (const key in { x: 1 }) { throw key; } }",
            js_str!("x"),
        ),
        TestAction::assert_eq("closed", 1),
        // `return` and `throw` of a generator that is suspended in the loop.
        TestAction::run(indoc! {r#"
            function* nested() {
                for (const value of values()) {
                    for (const key in { x: 1, y: 2 }) { yield key; }
                }
            }
            let generator = nested();
            generator.next();
            const returned = generator.return("returned");
        "#}),
        TestAction::assert("returned.value === 'returned' && returned.done"),
        TestAction::assert_eq("closed", 2),
        TestAction::assert_opaque_error(
            "generator = nested(); generator.next(); generator.throw('thrown')",
            js_str!("thrown"),
        ),
        TestAction::assert_eq("closed", 3),
    ]);
}

#[test]
fn throwing_return_in_for_in_closes_the_outer_iterators() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            const closed = [];
            const iterable = (name) => ({
                [Symbol.iterator]: () => ({
                    next: () => ({ value: name, done: false }),
                    return() { closed.push(name); throw name; },
                }),
            });
            function nested(leave) {
                outer: for (const a of iterable("a")) {
                    for (const b of iterable("b")) {
                        for (const key in { x: 1 }) {
                            if (leave) return;
                            continue outer;
                        }
                    }
                }
            }
        "#}),
        TestAction::assert_opaque_error("nested(true)", js_str!("b")),
        TestAction::assert_opaque_error("nested(false)", js_str!("b")),
        TestAction::assert_eq("closed.join()", js_str!("b,a,b,a")),
        TestAction::assert_eq(
            indoc! {r#"
                (() => {
                    const values = [];
                    for (const value of [1, 2]) {
                        try {
                            for (const key in { x: 1 }) {
                                for (const b of iterable("b")) return "not closed";
                            }
                        } catch (error) {
                            values.push(value + error);
                        }
                    }
                    return values.join();
                })()
            "#},
            js_str!("1b,2b"),
        ),
    ]);
}

#[test]
fn rejected_await_in_for_in_keeps_the_outer_iterator() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            const values = [];
            (async () => {
                for (const value of ["a", "b", "c"]) {
                    if (values.length > 5) return;
                    try {
                        for (const key in { x: 1, y: 2 }) await Promise.reject(key);
                    } catch (error) {
                        values.push(value + error);
                    }
                }
            })();
        "#}),
        TestAction::inspect_context(|context| context.run_jobs().expect("no errors")),
        TestAction::assert_eq("values.join()", js_str!("ax,bx,cx")),
    ]);
}

#[test]
fn throwing_iterator_in_array_pattern_keeps_the_outer_iterator() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            let returns = 0;
            const iterable = (next) => ({
                [Symbol.iterator]: () => ({ next, return() { returns++; return {}; } }),
            });
            const nextThrows = iterable(() => { throw 1; });
            const doneThrows = iterable(() => ({ get done() { throw 1; } }));
            const valueThrows = iterable(() => ({ get value() { throw 1; } }));
            let target = {};
        "#}),
        TestAction::assert_eq(
            caught_in_every_iteration("const [x] = nextThrows;"),
            js_str!("a,b,c"),
        ),
        TestAction::assert_eq(
            caught_in_every_iteration("const [x] = doneThrows;"),
            js_str!("a,b,c"),
        ),
        TestAction::assert_eq(
            caught_in_every_iteration("const [x = 1] = valueThrows;"),
            js_str!("a,b,c"),
        ),
        TestAction::assert_eq(
            caught_in_every_iteration("const [, x] = nextThrows;"),
            js_str!("a,b,c"),
        ),
        TestAction::assert_eq(
            caught_in_every_iteration("const [[x]] = valueThrows;"),
            js_str!("a,b,c"),
        ),
        TestAction::assert_eq(
            caught_in_every_iteration("[target.x] = valueThrows;"),
            js_str!("a,b,c"),
        ),
        TestAction::assert_eq(
            caught_in_every_iteration("(([x]) => x)(nextThrows);"),
            js_str!("a,b,c"),
        ),
        // `return` is not called on an iterator that threw.
        TestAction::assert_eq("returns", 0),
        TestAction::assert_eq(
            caught_in_every_iteration("const [x = null.x] = iterable(() => ({}));"),
            js_str!("a,b,c"),
        ),
        TestAction::assert_eq("returns", 3),
    ]);
}
