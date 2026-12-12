use super::TestFetcher;
use crate::test::{TestAction, run_test_actions};

fn register(ctx: &mut boa_engine::Context) {
    crate::fetch::register(TestFetcher::default(), None, ctx).expect("failed to register fetch");
}

#[test_case::test_case("set"; "set_existing_value")]
#[test_case::test_case("append"; "append_is_visited")]
#[test_case::test_case("delete"; "delete_only_header")]
#[test_case::test_case("delete_pending"; "deleted_header_is_not_visited")]
#[test_case::test_case("delete_current"; "deletion_updates_iteration_index")]
#[test_case::test_case("read_only"; "read_only_callback_contract")]
#[test_case::test_case("throw"; "callback_exception_propagates")]
#[test_case::test_case("set_pending"; "updated_value_is_visited")]
#[test_case::test_case("append_before"; "insertion_updates_sorted_index")]
#[test_case::test_case("combine"; "duplicate_values_are_combined")]
#[test_case::test_case("cookies"; "set_cookie_values_remain_separate")]
#[test_case::test_case("nested"; "nested_callback_can_mutate")]
fn headers_for_each_callback_mutation(case: &str) {
    run_test_actions([
        TestAction::inspect_context(register),
        TestAction::run(include_str!("headers_foreach.js")),
        TestAction::run(format!("testHeadersForEach('{case}')")),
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
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers([
                    ["x-test", ""],
                    ["x-test", "a"],
                    ["x-test", ""],
                    ["x-empty", ""],
                ]);

                assertEq(headers.get("x-test"), ", a, ");
                assertEq(new Map(headers).get("x-test"), ", a, ");

                // An empty value is not the same as a missing header.
                assertEq(headers.get("x-empty"), "");
                assertEq(headers.get("x-missing"), null);
            "#,
        ),
    ]);
}

#[test]
fn headers_iteration_sorts_and_combines() {
    run_test_actions([
        TestAction::harness(),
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
                // Only `set-cookie` keeps its values separate, in insertion order.
                const expected = [
                    ["set-cookie", "d=4"],
                    ["set-cookie", "c=3"],
                    ["set-cookie2", "e=5, f=6"],
                    ["x-a", "2"],
                    ["x-b", "1, 3"],
                ];
                const assertPairs = (actual, expected, message) =>
                    assertEq(JSON.stringify(actual), JSON.stringify(expected), message);

                assertPairs([...headers], expected, "[Symbol.iterator]");
                assertPairs([...headers.entries()], expected, "entries");
                assertPairs([...headers.keys()], expected.map(([name]) => name), "keys");
                assertPairs([...headers.values()], expected.map(([, value]) => value), "values");

                const visited = [];
                headers.forEach((value, name) => visited.push([name, value]));
                assertPairs(visited, expected, "forEach");
            "#,
        ),
    ]);
}

/// Ported from the WPT test `fetch/api/headers/headers-basic.any.js`, but built from pairs, since
/// the constructor already sorts the keys of an object literal.
#[test]
fn headers_iterator_sees_changes_made_during_iteration() {
    run_test_actions([
        TestAction::harness(),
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
                        assert(visited.length <= 5, "iteration should terminate");
                        if (name === "baz") change(headers);
                    }
                    return visited;
                }

                assertArrayEqual(
                    visit((headers) => headers.delete("bar")),
                    ["bar=0", "baz=1", "quux=3"],
                    "removing a visited header skips the next one",
                );
                assertArrayEqual(
                    visit((headers) => headers.append("X-yZ", "4")),
                    ["bar=0", "baz=1", "foo=2", "quux=3", "x-yz=4"],
                    "a header added after the current one is visited",
                );
                assertArrayEqual(
                    visit((headers) => headers.append("abc", "-1")),
                    ["bar=0", "baz=1", "baz=1", "foo=2", "quux=3"],
                    "a header added before the current one repeats it",
                );
            "#,
        ),
    ]);
}

/// Ported from the WPT test `fetch/api/headers/header-setcookie.any.js`.
#[test]
fn headers_iterator_sees_set_cookie_changes() {
    run_test_actions([
        TestAction::harness(),
        TestAction::inspect_context(register),
        TestAction::run(
            r#"
                const headers = new Headers([["fizz", "buzz"], ["X-Header", "test"]]);
                const iterator = headers[Symbol.iterator]();

                assertArrayEqual(iterator.next().value, ["fizz", "buzz"]);
                headers.append("Set-Cookie", "a=b");
                assertArrayEqual(iterator.next().value, ["set-cookie", "a=b"]);
                headers.append("Accept", "text/html");
                assertArrayEqual(iterator.next().value, ["set-cookie", "a=b"]);
                assertArrayEqual(iterator.next().value, ["x-header", "test"]);
                headers.append("set-cookie", "c=d");
                assertArrayEqual(iterator.next().value, ["x-header", "test"]);
                assertEq(iterator.next().done, true);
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
