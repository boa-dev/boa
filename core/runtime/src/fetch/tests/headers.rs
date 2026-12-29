use super::TestFetcher;
use crate::test::{TestAction, run_test_actions};

fn register(ctx: &mut boa_engine::Context) {
    crate::fetch::register(TestFetcher::default(), None, ctx).expect("failed to register fetch");
}

#[test]
fn headers_for_each_sets_current_value() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers({ a: "1" });
                headers.forEach((value, name, owner) => {
                    assertEq(owner, headers);
                    assertEq(value, "1");
                    owner.set(name, "2");
                });
                assertEq(headers.get("a"), "2");
            "#,
        ),
    ]);
}

#[test]
fn headers_for_each_visits_appended_header() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers({ a: "1" });
                const visited = [];
                headers.forEach((value, name) => {
                    visited.push(name);
                    if (name === "a") headers.append("b", "2");
                });
                assertArrayEqual(visited, ["a", "b"]);
                assertEq(headers.get("b"), "2");
            "#,
        ),
    ]);
}

#[test]
fn headers_for_each_deletes_only_header() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers({ a: "1" });
                headers.forEach((value, name) => headers.delete(name));
                assertEq(headers.has("a"), false);
            "#,
        ),
    ]);
}

#[test]
fn headers_for_each_skips_deleted_header() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers({ a: "1", b: "2", c: "3" });
                const visited = [];
                headers.forEach((value, name) => {
                    visited.push(name);
                    if (name === "a") headers.delete("b");
                });
                assertArrayEqual(visited, ["a", "c"]);
                assertEq(headers.has("b"), false);
            "#,
        ),
    ]);
}

#[test]
fn headers_for_each_advances_after_deleting_current_header() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers({ a: "1", b: "2", c: "3" });
                const visited = [];
                headers.forEach((value, name) => {
                    visited.push(name);
                    if (name === "a") headers.delete(name);
                });
                // "b" moves to index 0, so the next callback sees "c" at index 1.
                assertArrayEqual(visited, ["a", "c"]);
                assertEq(headers.has("a"), false);
                assertEq(headers.get("b"), "2");
            "#,
        ),
    ]);
}

#[test]
fn headers_for_each_passes_callback_arguments_and_this_arg() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers({ a: "1" });
                const receiver = {};
                let calls = 0;
                headers.forEach(function (value, name, owner) {
                    calls++;
                    assertEq(this, receiver);
                    assertEq(owner, headers);
                    assertEq(name, "a");
                    assertEq(value, "1");
                    assertEq(owner.get(name), value);
                }, receiver);
                assertEq(calls, 1);
            "#,
        ),
    ]);
}

#[test]
fn headers_for_each_sees_updated_value() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers({ a: "1", b: "2" });
                const values = [];
                headers.forEach((value, name) => {
                    values.push(value);
                    if (name === "a") headers.set("b", "updated");
                });
                assertArrayEqual(values, ["1", "updated"]);
            "#,
        ),
    ]);
}

#[test]
fn headers_for_each_revisits_header_after_earlier_insertion() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers({ b: "2" });
                const visited = [];
                headers.forEach((value, name) => {
                    visited.push(name);
                    if (visited.length === 1) headers.append("a", "1");
                });
                assertArrayEqual(visited, ["b", "b"]);
            "#,
        ),
    ]);
}

#[test]
fn headers_for_each_sorts_and_combines_duplicate_values() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers([["a", "1"], ["c", "3"], ["b", ""]]);
                const visited = [];
                headers.forEach((value, name) => {
                    visited.push([name, value]);
                    if (name === "a") {
                        headers.append("a", "another");
                        headers.append("b", "2µs");
                    }
                });
                assertEq(visited.length, 3);
                assertArrayEqual(visited[0], ["a", "1"]);
                assertArrayEqual(visited[1], ["b", ", 2µs"]);
                assertArrayEqual(visited[2], ["c", "3"]);
            "#,
        ),
    ]);
}

#[test]
fn headers_for_each_keeps_set_cookie_values_separate() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers({ "set-cookie": "first=µ" });
                const cookies = [];
                headers.forEach((value, name) => {
                    assertEq(name, "set-cookie");
                    cookies.push(value);
                    if (value === "first=µ") headers.append(name, "second=2");
                });
                assertArrayEqual(cookies, ["first=µ", "second=2"]);
            "#,
        ),
    ]);
}

#[test]
fn headers_for_each_allows_nested_mutation() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers({ a: "1", b: "2" });
                const values = [];
                headers.forEach((value, name) => {
                    values.push(value);
                    if (name === "a") {
                        headers.forEach((innerValue, innerName, owner) => {
                            assertEq(owner, headers);
                            owner.set(innerName, innerValue + "!");
                        });
                    }
                });
                assertArrayEqual(values, ["1", "2!"]);
            "#,
        ),
    ]);
}

#[test]
fn headers_for_each_propagates_callback_exception() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers({ a: "1" });
                const sentinel = new Error("callback sentinel");
                let caught;
                try {
                    headers.forEach(() => {
                        throw sentinel;
                    });
                } catch (error) {
                    caught = error;
                }
                assertEq(caught, sentinel);
                headers.set("a", "after catch");
                assertEq(headers.get("a"), "after catch");
            "#,
        ),
    ]);
}

#[test]
fn headers_are_iterable() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers([["x", "y"]]);
                const entries = [...headers];
                assertEq(entries.length, 1);
                assertEq(entries[0][0], "x");
                assertEq(entries[0][1], "y");

                const map = new Map(headers);
                assertEq(map.get("x"), "y");
            "#,
        ),
    ]);
}

#[test]
fn headers_get_combines_duplicate_values_with_comma_space() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers([
                    ["x-test", "1"],
                    ["x-test", "2"],
                ]);

                assertEq(headers.get("x-test"), "1, 2");
            "#,
        ),
    ]);
}

#[test]
fn headers_normalize_values() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const expectations = {
                    name1: [" space ", "space"],
                    name2: ["\ttab\t", "tab"],
                    name3: [" spaceAndTab\t", "spaceAndTab"],
                    name4: ["\r\n newLine", "newLine"],
                    name5: ["newLine\r\n ", "newLine"],
                    name6: ["\r\n\tnewLine", "newLine"],
                };

                const fromObject = new Headers(
                    Object.fromEntries(
                        Object.entries(expectations).map(([name, [value]]) => [name, value]),
                    ),
                );

                for (const [name, [, expected]] of Object.entries(expectations)) {
                    assertEq(fromObject.get(name), expected, `constructor should normalize ${name}`);
                }

                const appended = new Headers();
                for (const [name, [value, expected]] of Object.entries(expectations)) {
                    appended.append(name, value);
                    assertEq(appended.get(name), expected, `append should normalize ${name}`);
                }

                const setHeaders = new Headers();
                for (const [name, [value, expected]] of Object.entries(expectations)) {
                    setHeaders.set(name, value);
                    assertEq(setHeaders.get(name), expected, `set should normalize ${name}`);
                }
            "#,
        ),
    ]);
}

#[test]
fn headers_values_are_byte_strings() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                globalThis.headers = new Headers({"x-test": "1µs\u0080\u00ff"});
                headers.append("x-append", "µ");
                headers.set("set-cookie", "key=µ");
                const expected = "1µs\u0080\u00ff";
                assertEq(headers.get("x-test"), expected);
                assertEq(headers.get("x-append"), "µ");
                assertEq(headers.getSetCookie()[0], "key=µ");
                assertEq([...headers].find(([name]) => name === "x-test")[1], "1µs\u0080\u00ff");
                assertEq([...headers.values()].includes("1µs\u0080\u00ff"), true);
                let values = [];
                headers.forEach(value => values.push(value));
                assertEq(values.includes("1µs\u0080\u00ff"), true);
            "#,
        ),
        TestAction::inspect_context(|ctx| {
            use crate::fetch::headers::JsHeaders;
            use boa_engine::{js_str, value::TryFromJs};
            let value = ctx.global_object().get(js_str!("headers"), ctx).unwrap();
            let headers = JsHeaders::try_from_js(&value, ctx).unwrap();
            assert_eq!(
                headers.as_header_map().borrow()["x-test"].as_bytes(),
                b"1\xb5s\x80\xff"
            );
        }),
    ]);
}

#[test]
fn headers_invalid_inputs_throw_type_error_objects() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const cases = [
                    () => new Headers([["a\n", "b"]]),
                    () => new Headers([["x-test", "a\u0000b"]]),
                    () => new Headers([["x-test", "\u0100"]]),
                    () => new Headers({"x-test": "\u20ac"}),
                    () => {
                        const h = new Headers();
                        h.append("a\n", "b");
                    },
                    () => {
                        const h = new Headers();
                        h.set("x-test", "a\u0000b");
                    },
                    () => {
                        const h = new Headers();
                        h.append("x-test", "\ud83d\ude00");
                    },
                    () => {
                        const h = new Headers();
                        h.set("x-test", "\u0100");
                    },
                ];

                for (const make of cases) {
                    try {
                        make();
                        throw Error("expected the call above to throw");
                    } catch (e) {
                        assert(e instanceof TypeError, "should throw TypeError instance");
                        assert(typeof e.message === "string" && e.message.length > 0, "error message should be non-empty");
                    }

                }
            "#,
        ),
    ]);
}

#[test]
fn headers_iterator_throws_on_invalid_this() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                try {
                    const iterator = Headers.prototype[Symbol.iterator].call({});
                    throw Error("expected the call above to throw");
                } catch (e) {
                    assert(e instanceof TypeError);
                    assertEq(e.message, "object does not contain required internal slot `JsHeaders`");
                }

                try {
                    const iterator = Headers.prototype[Symbol.iterator].call(1);
                    throw Error("expected the call above to throw");
                } catch (e) {
                    assert(e instanceof TypeError);
                    assertEq(e.message, "cannot downcast a value of type `number` to an object with internal slot `JsHeaders`");
                }
            "#,
        ),
    ]);
}
