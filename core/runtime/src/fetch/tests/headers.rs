use super::TestFetcher;
use crate::test::{TestAction, run_test_actions};
use boa_engine::{JsValue, js_string};

fn register(ctx: &mut boa_engine::Context) {
    crate::fetch::register(TestFetcher::default(), None, ctx).expect("failed to register fetch");
}

/// Shared setup for the `forEach` tests: a `Headers` object with a single header, and a `record`
/// function that callbacks use to log each visited pair.
const FOR_EACH_SETUP: &str = r#"
    const headers = new Headers([["a", "1"]]);
    const visited = [];
    let ownerIsHeaders = true;

    function record(value, name, owner) {
        ownerIsHeaders &&= owner === headers;
        visited.push([name, value]);
        if (visited.length > 4) throw new Error("Iteration did not terminate");
    }
"#;

#[test]
fn headers_for_each_set_existing_value() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(FOR_EACH_SETUP),
        TestAction::run(
            r#"
                headers.forEach((value, name, owner) => {
                    record(value, name, owner);
                    owner.set(name, "2");
                });
            "#,
        ),
        TestAction::assert("ownerIsHeaders"),
        TestAction::assert_eq(r#"headers.get("a")"#, js_string!("2")),
        TestAction::assert_eq("JSON.stringify(visited)", js_string!(r#"[["a","1"]]"#)),
    ]);
}

#[test]
fn headers_for_each_append_is_visited() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(FOR_EACH_SETUP),
        TestAction::run(
            r#"
                headers.forEach((value, name, owner) => {
                    record(value, name, owner);
                    if (name === "a") owner.append("b", "2");
                });
            "#,
        ),
        TestAction::assert("ownerIsHeaders"),
        TestAction::assert_eq(r#"headers.get("b")"#, js_string!("2")),
        TestAction::assert_eq(
            "JSON.stringify(visited)",
            js_string!(r#"[["a","1"],["b","2"]]"#),
        ),
    ]);
}

#[test]
fn headers_for_each_delete_only_header() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(FOR_EACH_SETUP),
        TestAction::run(
            r#"
                headers.forEach((value, name, owner) => {
                    record(value, name, owner);
                    owner.delete(name);
                });
            "#,
        ),
        TestAction::assert("ownerIsHeaders"),
        TestAction::assert_eq(r#"headers.has("a")"#, false),
        TestAction::assert_eq("JSON.stringify(visited)", js_string!(r#"[["a","1"]]"#)),
    ]);
}

#[test]
fn headers_for_each_deleted_header_is_not_visited() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(FOR_EACH_SETUP),
        TestAction::run(
            r#"
                headers.append("b", "2");
                headers.append("c", "3");
                headers.forEach((value, name, owner) => {
                    record(value, name, owner);
                    if (name === "a") owner.delete("b");
                });
            "#,
        ),
        TestAction::assert("ownerIsHeaders"),
        TestAction::assert_eq(r#"headers.has("b")"#, false),
        TestAction::assert_eq(
            "JSON.stringify(visited)",
            js_string!(r#"[["a","1"],["c","3"]]"#),
        ),
    ]);
}

#[test]
fn headers_for_each_deletion_updates_iteration_index() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(FOR_EACH_SETUP),
        TestAction::run(
            r#"
                headers.append("b", "2");
                headers.append("c", "3");
                headers.forEach((value, name, owner) => {
                    record(value, name, owner);
                    if (name === "a") owner.delete("a");
                });
            "#,
        ),
        TestAction::assert("ownerIsHeaders"),
        TestAction::assert_eq(r#"headers.has("a")"#, false),
        TestAction::assert_eq(r#"headers.get("b")"#, js_string!("2")),
        // Web IDL refreshes the live pairs, then increments the index.
        TestAction::assert_eq(
            "JSON.stringify(visited)",
            js_string!(r#"[["a","1"],["c","3"]]"#),
        ),
    ]);
}

#[test]
fn headers_for_each_read_only_callback_contract() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(FOR_EACH_SETUP),
        TestAction::run(
            r#"
                const receiver = {};
                let thisIsReceiver = true;
                let valueMatchesGet = true;
                headers.forEach(function (value, name, owner) {
                    thisIsReceiver &&= this === receiver;
                    record(value, name, owner);
                    valueMatchesGet &&= owner.get(name) === value;
                }, receiver);
            "#,
        ),
        TestAction::assert("ownerIsHeaders"),
        TestAction::assert("thisIsReceiver"),
        TestAction::assert("valueMatchesGet"),
        TestAction::assert_eq("JSON.stringify(visited)", js_string!(r#"[["a","1"]]"#)),
    ]);
}

#[test]
fn headers_for_each_callback_exception_propagates() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(FOR_EACH_SETUP),
        TestAction::run(
            r#"
                const sentinel = new Error("callback sentinel");
                let caught;
                try {
                    headers.forEach(() => {
                        throw sentinel;
                    });
                } catch (error) {
                    caught = error;
                }
            "#,
        ),
        TestAction::assert("caught === sentinel"),
        // A thrown callback must also release the borrow.
        TestAction::run(r#"headers.set("a", "after catch")"#),
        TestAction::assert_eq(r#"headers.get("a")"#, js_string!("after catch")),
    ]);
}

#[test]
fn headers_for_each_updated_value_is_visited() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(FOR_EACH_SETUP),
        TestAction::run(
            r#"
                headers.append("b", "2");
                headers.forEach((value, name, owner) => {
                    record(value, name, owner);
                    if (name === "a") owner.set("b", "updated");
                });
            "#,
        ),
        TestAction::assert("ownerIsHeaders"),
        TestAction::assert_eq(
            "JSON.stringify(visited)",
            js_string!(r#"[["a","1"],["b","updated"]]"#),
        ),
    ]);
}

#[test]
fn headers_for_each_insertion_updates_sorted_index() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(FOR_EACH_SETUP),
        TestAction::run(
            r#"
                headers.forEach((value, name, owner) => {
                    record(value, name, owner);
                    if (visited.length === 1) owner.append("0", "first");
                });
            "#,
        ),
        TestAction::assert("ownerIsHeaders"),
        // Inserting before the current index makes the current header run again.
        TestAction::assert_eq(
            "JSON.stringify(visited)",
            js_string!(r#"[["a","1"],["a","1"]]"#),
        ),
    ]);
}

#[test]
fn headers_for_each_duplicate_values_are_combined() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(FOR_EACH_SETUP),
        TestAction::run(
            r#"
                headers.append("c", "3");
                headers.append("b", "");
                headers.forEach((value, name, owner) => {
                    record(value, name, owner);
                    if (name === "a") {
                        owner.append("a", "another");
                        owner.append("b", "2");
                    }
                });
            "#,
        ),
        TestAction::assert("ownerIsHeaders"),
        TestAction::assert_eq(
            "JSON.stringify(visited)",
            js_string!(r#"[["a","1"],["b",", 2"],["c","3"]]"#),
        ),
    ]);
}

#[test]
fn headers_for_each_set_cookie_values_remain_separate() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(FOR_EACH_SETUP),
        TestAction::run(
            r#"
                headers.append("set-cookie", "first=1");
                headers.forEach((value, name, owner) => {
                    record(value, name, owner);
                    if (value === "first=1") owner.append(name, "second=2");
                });
            "#,
        ),
        TestAction::assert("ownerIsHeaders"),
        TestAction::assert_eq(
            "JSON.stringify(visited)",
            js_string!(r#"[["a","1"],["set-cookie","first=1"],["set-cookie","second=2"]]"#),
        ),
    ]);
}

#[test]
fn headers_for_each_nested_callback_can_mutate() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(FOR_EACH_SETUP),
        TestAction::run(
            r#"
                headers.append("b", "2");
                let innerOwnerIsHeaders = true;
                headers.forEach((value, name, owner) => {
                    record(value, name, owner);
                    if (name === "a") {
                        owner.forEach((innerValue, innerName, innerOwner) => {
                            innerOwnerIsHeaders &&= innerOwner === headers;
                            innerOwner.set(innerName, innerValue + "!");
                        });
                    }
                });
            "#,
        ),
        TestAction::assert("ownerIsHeaders"),
        TestAction::assert("innerOwnerIsHeaders"),
        TestAction::assert_eq(
            "JSON.stringify(visited)",
            js_string!(r#"[["a","1"],["b","2!"]]"#),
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
fn headers_get_matches_iteration_for_empty_values() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers([
                    ["x-test", ""],
                    ["x-test", "a"],
                    ["x-test", ""],
                    ["x-empty", ""],
                ]);
            "#,
        ),
        TestAction::assert_eq(r#"headers.get("x-test")"#, js_string!(", a, ")),
        TestAction::assert_eq(r#"new Map(headers).get("x-test")"#, js_string!(", a, ")),
        // An empty value is not the same as a missing header.
        TestAction::assert_eq(r#"headers.get("x-empty")"#, js_string!("")),
        TestAction::assert_eq(r#"headers.get("x-missing")"#, JsValue::null()),
    ]);
}

#[test]
fn headers_iteration_sorts_and_combines() {
    // Only `set-cookie` keeps its values separate, in insertion order.
    const EXPECTED: &str = r#"[["set-cookie","d=4"],["set-cookie","c=3"],["set-cookie2","e=5, f=6"],["x-a","2"],["x-b","1, 3"]]"#;

    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                // Use pairs, since the constructor already sorts the keys of an object literal.
                const headers = new Headers([
                    ["x-b", "1"],
                    ["X-A", "2"],
                    ["set-cookie2", "e=5"],
                    ["set-cookie", "d=4"],
                    ["x-b", "3"],
                    ["set-cookie", "c=3"],
                    ["set-cookie2", "f=6"],
                ]);
                const visited = [];
                headers.forEach((value, name) => visited.push([name, value]));
            "#,
        ),
        TestAction::assert_eq("JSON.stringify([...headers])", js_string!(EXPECTED)),
        TestAction::assert_eq(
            "JSON.stringify([...headers.entries()])",
            js_string!(EXPECTED),
        ),
        TestAction::assert_eq(
            "JSON.stringify([...headers.keys()])",
            js_string!(r#"["set-cookie","set-cookie","set-cookie2","x-a","x-b"]"#),
        ),
        TestAction::assert_eq(
            "JSON.stringify([...headers.values()])",
            js_string!(r#"["d=4","c=3","e=5, f=6","2","1, 3"]"#),
        ),
        TestAction::assert_eq("JSON.stringify(visited)", js_string!(EXPECTED)),
    ]);
}

/// Ported from the WPT test `fetch/api/headers/headers-basic.any.js`, but built from pairs, since
/// the constructor already sorts the keys of an object literal.
#[test]
fn headers_iterator_sees_changes_made_during_iteration() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                function visit(change) {
                    const headers = new Headers([
                        ["foo", "2"],
                        ["baz", "1"],
                        ["BAR", "0"],
                        ["quux", "3"],
                    ]);
                    const visited = [];
                    for (const [name, value] of headers) {
                        visited.push(`${name}=${value}`);
                        if (visited.length > 5) throw new Error("Iteration did not terminate");
                        if (name === "baz") change(headers);
                    }
                    return visited;
                }
            "#,
        ),
        // Removing a visited header skips the next one.
        TestAction::assert_eq(
            r#"JSON.stringify(visit((headers) => headers.delete("bar")))"#,
            js_string!(r#"["bar=0","baz=1","quux=3"]"#),
        ),
        // A header added after the current one is visited.
        TestAction::assert_eq(
            r#"JSON.stringify(visit((headers) => headers.append("X-yZ", "4")))"#,
            js_string!(r#"["bar=0","baz=1","foo=2","quux=3","x-yz=4"]"#),
        ),
        // A header added before the current one repeats it.
        TestAction::assert_eq(
            r#"JSON.stringify(visit((headers) => headers.append("abc", "-1")))"#,
            js_string!(r#"["bar=0","baz=1","baz=1","foo=2","quux=3"]"#),
        ),
    ]);
}

/// Ported from the WPT test `fetch/api/headers/header-setcookie.any.js`.
#[test]
fn headers_iterator_sees_set_cookie_changes() {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers([["fizz", "buzz"], ["X-Header", "test"]]);
                const iterator = headers[Symbol.iterator]();
            "#,
        ),
        TestAction::assert_eq(
            "JSON.stringify(iterator.next().value)",
            js_string!(r#"["fizz","buzz"]"#),
        ),
        TestAction::run(r#"headers.append("Set-Cookie", "a=b")"#),
        TestAction::assert_eq(
            "JSON.stringify(iterator.next().value)",
            js_string!(r#"["set-cookie","a=b"]"#),
        ),
        TestAction::run(r#"headers.append("Accept", "text/html")"#),
        TestAction::assert_eq(
            "JSON.stringify(iterator.next().value)",
            js_string!(r#"["set-cookie","a=b"]"#),
        ),
        TestAction::assert_eq(
            "JSON.stringify(iterator.next().value)",
            js_string!(r#"["x-header","test"]"#),
        ),
        TestAction::run(r#"headers.append("set-cookie", "c=d")"#),
        TestAction::assert_eq(
            "JSON.stringify(iterator.next().value)",
            js_string!(r#"["x-header","test"]"#),
        ),
        TestAction::assert("iterator.next().done"),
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
