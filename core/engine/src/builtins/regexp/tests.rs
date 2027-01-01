use crate::{
    JsNativeErrorKind, JsValue, TestAction, js_string, native_function::NativeFunctionObject,
    run_test_actions,
};
use boa_macros::js_str;
use indoc::indoc;

#[test]
fn constructors() {
    run_test_actions([
        TestAction::run(indoc! {r#"
                var constructed = new RegExp("[0-9]+(\\.[0-9]+)?");
                var literal = /[0-9]+(\.[0-9]+)?/;
                var ctor_literal = new RegExp(/[0-9]+(\.[0-9]+)?/);
            "#}),
        TestAction::assert("constructed.test('1.0')"),
        TestAction::assert("literal.test('1.0')"),
        TestAction::assert("ctor_literal.test('1.0')"),
    ]);
}

#[test]
fn unicode_sets_word_boundaries_ignore_case() {
    run_test_actions([
        TestAction::assert(r"/^(?:\D\b)$/iv.test('\u212a')"),
        TestAction::assert(r"/^(?:\D\b)$/iv.test('\u017f')"),
        TestAction::assert(r"/^(?:\D\b)$/iu.test('\u212a')"),
        TestAction::assert(r"!/^(?:\D\b)$/v.test('\u212a')"),
        TestAction::assert(r"!/^(?:\D\b)$/i.test('\u212a')"),
        TestAction::assert(r"/\w/iv.test('\u212a')"),
        TestAction::assert(r"!/\W/iv.test('\u212a')"),
        TestAction::assert(r"!/\W/iv.test('\u017f')"),
        TestAction::assert("!/a/v.unicode"),
        TestAction::assert("/a/v.unicodeSets"),
    ]);
}

#[test]
fn species() {
    run_test_actions([
        TestAction::run(indoc! {r#"
        var descriptor = Object.getOwnPropertyDescriptor(RegExp, Symbol.species);
        var accessor = descriptor.get;
        var name = Object.getOwnPropertyDescriptor(accessor, "name");
        var length = Object.getOwnPropertyDescriptor(accessor, "length");
        var thisVal = {};
        "#}),
        // length
        TestAction::assert_eq("length.value", 0),
        TestAction::assert("!length.enumerable"),
        TestAction::assert("!length.writable"),
        TestAction::assert("length.configurable"),
        // return-value
        TestAction::assert("Object.is(accessor.call(thisVal), thisVal)"),
        // symbol-species-name
        TestAction::assert_eq("name.value", js_str!("get [Symbol.species]")),
        TestAction::assert("!name.enumerable"),
        TestAction::assert("!name.writable"),
        TestAction::assert("name.configurable"),
        // symbol-species
        TestAction::assert_eq("descriptor.set", JsValue::undefined()),
        TestAction::assert_with_op("accessor", |v, _| {
            v.as_object()
                .is_some_and(|o| o.is::<NativeFunctionObject>())
        }),
        TestAction::assert("!descriptor.enumerable"),
        TestAction::assert("descriptor.configurable"),
    ]);
}

#[test]
fn flags() {
    run_test_actions([
        TestAction::run(indoc! {r#"
                var re_gi = /test/gi;
                var re_sm = /test/sm;
                var re_u = /test/u;
            "#}),
        TestAction::assert("re_gi.global"),
        TestAction::assert("re_gi.ignoreCase"),
        TestAction::assert("!re_gi.multiline"),
        TestAction::assert("!re_gi.dotAll"),
        TestAction::assert("!re_gi.unicode"),
        TestAction::assert("!re_gi.sticky"),
        TestAction::assert_eq("re_gi.flags", js_str!("gi")),
        //
        TestAction::assert("!re_sm.global"),
        TestAction::assert("!re_sm.ignoreCase"),
        TestAction::assert("re_sm.multiline"),
        TestAction::assert("re_sm.dotAll"),
        TestAction::assert("!re_sm.unicode"),
        TestAction::assert("!re_sm.sticky"),
        TestAction::assert_eq("re_sm.flags", js_str!("ms")),
        //
        TestAction::assert("!re_u.global"),
        TestAction::assert("!re_u.ignoreCase"),
        TestAction::assert("!re_u.multiline"),
        TestAction::assert("!re_u.dotAll"),
        TestAction::assert("re_u.unicode"),
        TestAction::assert("!re_u.sticky"),
        TestAction::assert_eq("re_u.flags", js_str!("u")),
    ]);
}

#[test]
fn escape() {
    run_test_actions([
        TestAction::assert_eq(
            r"RegExp.escape('The Quick Brown Fox')",
            js_str!("\\x54he\\x20Quick\\x20Brown\\x20Fox"),
        ),
        TestAction::assert_eq(
            r"RegExp.escape('Buy it. use it. break it. fix it.')",
            js_str!("\\x42uy\\x20it\\.\\x20use\\x20it\\.\\x20break\\x20it\\.\\x20fix\\x20it\\."),
        ),
        TestAction::assert_eq(r"RegExp.escape('(*.*)')", js_str!("\\(\\*\\.\\*\\)")),
        TestAction::assert_eq(r"RegExp.escape('｡^･ｪ･^｡')", js_str!("｡\\^･ｪ･\\^｡")),
        TestAction::assert_eq(
            r"RegExp.escape('😊 *_* +_+ ... 👍')",
            js_str!("😊\\x20\\*_\\*\\x20\\+_\\+\\x20\\.\\.\\.\\x20👍"),
        ),
        TestAction::assert_eq(
            r"RegExp.escape('\\d \\D (?:)')",
            js_str!("\\\\d\\x20\\\\D\\x20\\(\\?\\x3a\\)"),
        ),
        TestAction::assert_native_error(
            "RegExp.escape(1)",
            JsNativeErrorKind::Type,
            "RegExp.escape requires a string argument",
        ),
    ]);
}

#[test]
fn last_index() {
    run_test_actions([
        TestAction::run(r"var regex = /[0-9]+(\.[0-9]+)?/g;"),
        TestAction::assert_eq("regex.lastIndex", 0),
        TestAction::assert("regex.test('1.0foo')"),
        TestAction::assert_eq("regex.lastIndex", 3),
        TestAction::assert("!regex.test('1.0foo')"),
        TestAction::assert_eq("regex.lastIndex", 0),
    ]);
}

#[test]
fn exec() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(indoc! {r"
                var re = /quick\s(brown).+?(jumps)/ig;
                var result = re.exec('The Quick Brown Fox Jumps Over The Lazy Dog');
            "}),
        TestAction::assert(indoc! {r#"
            arrayEquals(
                result,
                ["Quick Brown Fox Jumps", "Brown", "Jumps"]
            )
        "#}),
        TestAction::assert_eq("result.index", 4),
        TestAction::assert_eq(
            "result.input",
            js_str!("The Quick Brown Fox Jumps Over The Lazy Dog"),
        ),
    ]);
}

#[test]
fn no_panic_on_parse_fail() {
    run_test_actions([
        TestAction::assert_native_error(
            r"var re = /]/u;",
            JsNativeErrorKind::Syntax,
            "Invalid regular expression literal: Invalid atom character at line 1, col 10",
        ),
        TestAction::assert_native_error(
            r"var re = /a{/u;",
            JsNativeErrorKind::Syntax,
            "Invalid regular expression literal: Invalid quantifier at line 1, col 10",
        ),
    ]);
}

#[test]
fn to_string() {
    run_test_actions([
        TestAction::assert_eq("(new RegExp('a+b+c')).toString()", js_str!("/a+b+c/")),
        TestAction::assert_eq("(new RegExp('bar', 'g')).toString()", js_str!("/bar/g")),
        TestAction::assert_eq(r"(new RegExp('\\n', 'g')).toString()", js_string!(r"/\n/g")),
        TestAction::assert_eq(r"/\n/g.toString()", js_string!(r"/\n/g")),
        TestAction::assert_eq(r"/,\;/.toString()", js_string!(r"/,\;/")),
    ]);
}
#[test]
fn source_escapes_slash() {
    run_test_actions([
        TestAction::assert_eq(r#"new RegExp("/").source"#, js_string!(r"\/")),
        TestAction::assert_eq(r"/a\/b/.source", js_string!(r"a\/b")),
        TestAction::assert_eq(r#"new RegExp("\\/").source"#, js_string!(r"\/")),
        // The backslash is escaped, the `/` is not.
        TestAction::assert_eq(r#"new RegExp("\\\\/").source"#, js_string!(r"\\\/")),
    ]);
}

#[test]
fn source_escapes_line_terminators() {
    run_test_actions([
        TestAction::assert_eq(r#"new RegExp("\n").source"#, js_string!(r"\n")),
        TestAction::assert_eq(r#"new RegExp("\\\n").source"#, js_string!(r"\n")),
        TestAction::assert_eq(r#"new RegExp("\\\r").source"#, js_string!(r"\r")),
        TestAction::assert_eq(r#"new RegExp("\\\u2028").source"#, js_string!(r"\u2028")),
        TestAction::assert_eq(r#"new RegExp("\\\u2029").source"#, js_string!(r"\u2029")),
        // The backslash is escaped, the line terminator is not.
        TestAction::assert_eq(r#"new RegExp("\\\\\n").source"#, js_string!(r"\\\n")),
    ]);
}

#[test]
fn source_round_trips() {
    run_test_actions([
        TestAction::run(indoc! {r#"
                function roundTrips(re, inputs) {
                    var copies = [
                        new RegExp(re.source, re.flags),
                        eval("/" + re.source + "/" + re.flags),
                    ];
                    return copies.every(function (copy) {
                        return inputs.every(function (input) {
                            return copy.test(input) === re.test(input);
                        });
                    });
                }
            "#}),
        TestAction::assert(r#"roundTrips(/a\/b/, ["a/b", "a\\/b"])"#),
        TestAction::assert(r#"roundTrips(new RegExp("/"), ["/", "\\/"])"#),
        TestAction::assert(r#"roundTrips(new RegExp("\\\\/"), ["/", "\\/", "\\"])"#),
        TestAction::assert(r#"roundTrips(new RegExp("[/]"),["/", "\\"])"#),
        TestAction::assert(r#"roundTrips(new RegExp("\\\n"), ["\n", "\\n"])"#),
        TestAction::assert(r#"roundTrips(new RegExp("\\\u2028"), ["\u2028", "\\u2028"])"#),
    ]);
}

#[test]
fn search() {
    const ERROR: &str = "RegExp.prototype[Symbol.search] method called on incompatible value";
    run_test_actions([
        TestAction::run(indoc! {r#"
                var search = Object.getOwnPropertyDescriptor(RegExp.prototype, Symbol.search);
                var length = Object.getOwnPropertyDescriptor(search.value, 'length');
                var name = Object.getOwnPropertyDescriptor(search.value, 'name');
            "#}),
        // prop-desc
        TestAction::assert("!search.enumerable"),
        TestAction::assert("search.writable"),
        TestAction::assert("search.configurable"),
        // length
        TestAction::assert_eq("length.value", 1),
        TestAction::assert("!length.enumerable"),
        TestAction::assert("!length.writable"),
        TestAction::assert("length.configurable"),
        // name
        TestAction::assert_eq("name.value", js_str!("[Symbol.search]")),
        TestAction::assert("!name.enumerable"),
        TestAction::assert("!name.writable"),
        TestAction::assert("name.configurable"),
        // success-return-val
        TestAction::assert_eq("/a/[Symbol.search]('abc')", 0),
        TestAction::assert_eq("/b/[Symbol.search]('abc')", 1),
        TestAction::assert_eq("/c/[Symbol.search]('abc')", 2),
        // failure-return-val
        TestAction::assert_eq("/z/[Symbol.search]('a')", -1),
        // coerce-string
        TestAction::assert_eq(
            indoc! {r#"
                /ring/[Symbol.search]({
                    toString: function() {
                        return 'toString value';
                    }
                });
            "#},
            4,
        ),
        // this-val-non-obj
        TestAction::assert_native_error("search.value.call()", JsNativeErrorKind::Type, ERROR),
        TestAction::assert_native_error(
            "search.value.call(undefined)",
            JsNativeErrorKind::Type,
            ERROR,
        ),
        TestAction::assert_native_error("search.value.call(null)", JsNativeErrorKind::Type, ERROR),
        TestAction::assert_native_error("search.value.call(true)", JsNativeErrorKind::Type, ERROR),
        TestAction::assert_native_error(
            "search.value.call('string')",
            JsNativeErrorKind::Type,
            ERROR,
        ),
        TestAction::assert_native_error(
            "search.value.call(Symbol.search)",
            JsNativeErrorKind::Type,
            ERROR,
        ),
        TestAction::assert_native_error("search.value.call(86)", JsNativeErrorKind::Type, ERROR),
        // u-lastindex-advance
        TestAction::assert_eq(r"/\udf06/u[Symbol.search]('\ud834\udf06')", -1),
        TestAction::assert_eq("/a/[Symbol.search](\"a\")", 0),
        TestAction::assert_eq("/a/[Symbol.search](\"ba\")", 1),
        TestAction::assert_eq("/a/[Symbol.search](\"bb\")", -1),
        TestAction::assert_eq("/u/[Symbol.search](null)", 1),
        TestAction::assert_eq("/d/[Symbol.search](undefined)", 2),
    ]);
}

#[test]
fn regular_expression_construction_independent_of_global_reg_exp() {
    let regex = "/abc/";
    run_test_actions([
        TestAction::run(regex),
        TestAction::run("RegExp = null"),
        TestAction::run(regex),
    ]);
}

#[test]
fn regexp_no_panic_on_empty_class_quantifier() {
    // Regression test for https://github.com/boa-dev/boa/issues/2718
    // `/[]*1/u.exec()` previously caused a panic in the regress crate.
    // It should return null without panicking.
    run_test_actions([TestAction::assert_eq("/[]*1/u.exec()", JsValue::null())]);
}

#[test]
fn split_with_captures_and_limit() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::assert(r#"arrayEquals("a1b2c".split(/(\d)/), ["a", "1", "b", "2", "c"])"#),
        TestAction::assert(r#"arrayEquals("a-b-c".split(/-/, 2), ["a", "b"])"#),
        TestAction::assert(r#"arrayEquals("a-b-c".split(/-/, 0), [])"#),
        TestAction::assert(r#"arrayEquals("abc".split(/x/), ["abc"])"#),
        TestAction::assert(r#"arrayEquals("".split(/a/), [""])"#),
        TestAction::assert(r#"arrayEquals("".split(/(?:)/), [])"#),
    ]);
}

#[test]
fn split_empty_matches() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::assert(r#"arrayEquals("foo".split(/(?:)/), ["f", "o", "o"])"#),
        TestAction::assert(r#"arrayEquals("aba".split(/a/), ["", "b", ""])"#),
        TestAction::assert(r#"arrayEquals("xax".split(/a*/), ["x", "x"])"#),
        TestAction::assert(r#"arrayEquals("x".split(/$/), ["x"])"#),
        TestAction::assert(r#"arrayEquals("x".split(/^/), ["x"])"#),
        TestAction::assert(r#"arrayEquals("x".split(/\b/), ["x"])"#),
    ]);
}

#[test]
fn split_unicode_and_latin1() {
    run_test_actions([
        TestAction::run_harness(),
        // Latin-1 stored string.
        TestAction::assert(r#"arrayEquals("café".split(/é/), ["caf", ""])"#),
        TestAction::assert(r#"arrayEquals("aa".split(/a/), ["", "", ""])"#),
        // UTF-16 / surrogate pair: without `u`, empty matches split by code unit.
        TestAction::assert(r#"arrayEquals("😀".split(/(?:)/), ["\uD83D", "\uDE00"])"#),
        TestAction::assert(r#"arrayEquals("😀".split(/(?:)/u), ["😀"])"#),
        TestAction::assert(r#"arrayEquals("😀".split(/(?:)/v), ["😀"])"#),
    ]);
}

#[test]
fn split_proxy_prototype_uses_get_trap() {
    // A proxy on the splitter's prototype chain must not be probed with
    // `[[GetOwnProperty]]`. `@@split` has to follow `Get`, which runs `get`.
    run_test_actions([
        TestAction::run(indoc! {r#"
            var log = [];
            var proto = new Proxy(RegExp.prototype, {
                getOwnPropertyDescriptor(target, prop) {
                    if (prop === "exec") log.push("gopd");
                    return Reflect.getOwnPropertyDescriptor(target, prop);
                },
                get(target, prop, receiver) {
                    if (prop === "exec") {
                        log.push("get");
                        return function() {
                            log.push("trap");
                            return null;
                        };
                    }
                    return Reflect.get(target, prop, receiver);
                }
            });
            function C(pattern, flags) {
                var re = new RegExp(pattern, flags);
                Object.setPrototypeOf(re, proto);
                return re;
            }
            var re = /a/;
            re.constructor = { [Symbol.species]: C };
            var result = "aba".split(re);
        "#}),
        TestAction::run_harness(),
        TestAction::assert(r#"arrayEquals(result, ["aba"])"#),
        TestAction::assert(r#"arrayEquals(log, ["get", "trap", "get", "trap", "get", "trap"])"#),
    ]);
}

#[test]
fn split_proxy_get_own_property_descriptor_cannot_select_builtin_exec() {
    // Returning the real `%RegExp.prototype.exec%` from `getOwnPropertyDescriptor`
    // must not enable the fast path. The `get` trap's function is the one `@@split` calls.
    run_test_actions([
        TestAction::run(indoc! {r#"
            var log = [];
            var builtinExec = RegExp.prototype.exec;
            var proto = new Proxy(RegExp.prototype, {
                getOwnPropertyDescriptor(target, prop) {
                    if (prop === "exec") {
                        log.push("gopd");
                        return {
                            value: builtinExec,
                            writable: true,
                            enumerable: false,
                            configurable: true
                        };
                    }
                    return Reflect.getOwnPropertyDescriptor(target, prop);
                },
                get(target, prop, receiver) {
                    if (prop === "exec") {
                        log.push("get");
                        return function() {
                            log.push("trap");
                            return null;
                        };
                    }
                    return Reflect.get(target, prop, receiver);
                }
            });
            function C(pattern, flags) {
                var re = new RegExp(pattern, flags);
                Object.setPrototypeOf(re, proto);
                return re;
            }
            var re = /a/;
            re.constructor = { [Symbol.species]: C };
            var result = "aba".split(re);
        "#}),
        TestAction::run_harness(),
        TestAction::assert(r#"arrayEquals(result, ["aba"])"#),
        TestAction::assert(r#"arrayEquals(log, ["get", "trap", "get", "trap", "get", "trap"])"#),
    ]);
}

#[test]
fn split_own_exec_on_species_instance_is_called() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            var calls = [];
            function C(pattern, flags) {
                var re = new RegExp(pattern, flags);
                re.exec = function() {
                    calls.push("own");
                    return null;
                };
                return re;
            }
            var re = /a/;
            re.constructor = { [Symbol.species]: C };
            var result = "aba".split(re);
        "#}),
        TestAction::run_harness(),
        TestAction::assert(r#"arrayEquals(result, ["aba"])"#),
        TestAction::assert(r#"arrayEquals(calls, ["own", "own", "own"])"#),
    ]);
}

#[test]
fn split_exec_on_object_prototype_is_called_when_regexp_exec_is_deleted() {
    // `%RegExp.prototype%` no longer has `exec`, so a custom `exec` further up
    // the chain is observable and must run.
    run_test_actions([
        TestAction::run(indoc! {r#"
            var calls = [];
            var orig = RegExp.prototype.exec;
            delete RegExp.prototype.exec;
            Object.prototype.exec = function() {
                calls.push("obj");
                return null;
            };
            var result = "aba".split(/a/);
            RegExp.prototype.exec = orig;
            delete Object.prototype.exec;
        "#}),
        TestAction::run_harness(),
        TestAction::assert(r#"arrayEquals(result, ["aba"])"#),
        TestAction::assert(r#"arrayEquals(calls, ["obj", "obj", "obj"])"#),
    ]);
}

#[test]
fn split_regexp_subclass_matches_builtin_split() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(indoc! {r#"
            class R extends RegExp {}
            var result = "aba".split(new R("a"));
        "#}),
        TestAction::assert(r#"arrayEquals(result, ["", "b", ""])"#),
    ]);
}

#[test]
fn split_species_that_drops_sticky_flag_includes_separators() {
    // A species constructor that ignores `newFlags` returns a non-sticky regexp.
    // `@@split` must follow the spec loop instead of searching as if `"y"` were set.
    run_test_actions([
        TestAction::run(indoc! {r#"
            var re = /-/;
            re.constructor = {
                [Symbol.species]: function(p, f) {
                    return new RegExp(p);
                }
            };
            var result = "a-b-c".split(re);
        "#}),
        TestAction::run_harness(),
        TestAction::assert(r#"arrayEquals(result, ["a", "-", "b", "-", "c"])"#),
    ]);
}

#[test]
fn split_species_observes_last_index_updates() {
    // The species constructor can keep `splitter`. The spec loop writes `lastIndex`.
    // `"a-"` ends on a match, so the final `lastIndex` is 2 rather than the initial 0.
    run_test_actions([
        TestAction::run(indoc! {r#"
            var splitter;
            var re = /-/;
            re.constructor = {
                [Symbol.species]: function(p, f) {
                    splitter = new RegExp(p, f);
                    return splitter;
                }
            };
            var result = "a-".split(re);
        "#}),
        TestAction::run_harness(),
        TestAction::assert(r#"arrayEquals(result, ["a", ""])"#),
        TestAction::assert_eq("splitter.flags", js_string!("y")),
        TestAction::assert_eq("splitter.lastIndex", 2),
    ]);
}

#[test]
fn split_overridden_exec_is_called_at_every_index() {
    // A user-defined `exec` is observable, so @@split must take the spec path
    // and call it at every index instead of searching forward once per piece.
    run_test_actions([
        TestAction::run(indoc! {r#"
            var calls = [];
            var orig = RegExp.prototype.exec;
            RegExp.prototype.exec = function(s) {
                calls.push(this.lastIndex);
                return orig.call(this, s);
            };
            var result = "aba".split(/a/);
            RegExp.prototype.exec = orig;
        "#}),
        TestAction::run_harness(),
        TestAction::assert(r#"arrayEquals(result, ["", "b", ""])"#),
        TestAction::assert(r#"arrayEquals(calls, [0, 1, 2])"#),
    ]);
}

#[test]
fn sticky_exec() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(indoc! {r#"
            var re = /a/y;
            var first = re.exec("aaa");
            var second = re.exec("aaa");
            var third = re.exec("aaa");
            var done = re.exec("aaa");
        "#}),
        TestAction::assert(r#"arrayEquals(first, ["a"])"#),
        TestAction::assert_eq("first.index", 0),
        TestAction::assert(r#"arrayEquals(second, ["a"])"#),
        TestAction::assert_eq("second.index", 1),
        TestAction::assert(r#"arrayEquals(third, ["a"])"#),
        TestAction::assert_eq("third.index", 2),
        TestAction::assert_eq("done", JsValue::null()),
        TestAction::assert_eq("re.lastIndex", 0),
        TestAction::assert_eq("/a/y.exec('baa')", JsValue::null()),
    ]);
}

#[test]
fn unicode_sets_replace_steps_by_code_point() {
    // With the `v` flag, an empty match must advance past a whole surrogate pair,
    // the same as with `u`.
    run_test_actions([
        TestAction::assert_eq(r#""💛".replace(/(?:)/gv, "-")"#, js_str!("-💛-")),
        TestAction::assert_eq(r#""a💛".replaceAll(/(?:)/gv, "-")"#, js_str!("-a-💛-")),
    ]);
}

/// `RegExp(re)` reads the active function object after `IsRegExp` has run
/// user code. A native call inside that code must not clear it: the spec
/// result is `re` itself.
#[test]
fn regexp_call_active_function_after_nested_native_call() {
    run_test_actions([TestAction::assert(
        "const re = /a/;
         Object.defineProperty(re, Symbol.match, {
             get() { Math.abs(1); return true; }
         });
         RegExp(re) === re",
    )]);
}

#[test]
fn regexp_call_active_function_after_nested_native_construct() {
    run_test_actions([TestAction::assert(
        "const re = /a/;
         Object.defineProperty(re, Symbol.match, {
             get() { Reflect.construct(Object, []); return true; }
         });
         RegExp(re) === re",
    )]);
}

#[test]
fn unicode_sets_negated_property_ignore_case() {
    run_test_actions([TestAction::run(indoc! {r#"
        for (const property of ["Lowercase_Letter", "Ll", "Uppercase_Letter"]) {
            for (const pattern of ["\\P{" + property + "}", "[\\P{" + property + "}]"]) {
                const unicode = new RegExp(pattern, "iu");
                const sets = new RegExp(pattern, "iv");
                for (const letter of ["a", "A", "é", "É", "ſ", "S", "\u212A", "k"]) {
                    if (!unicode.test(letter) || sets.test(letter)) {
                        throw new Error(pattern + " incorrectly matched " + letter);
                    }
                }
                for (const other of ["1", "!", "😀"]) {
                    if (!sets.test(other)) throw new Error("Excluded non-letter " + other);
                }
            }
        }
        if (!/\P{Lowercase_Letter}/iu.test("a")) throw new Error("iu literal");
        if (/\P{Lowercase_Letter}/iv.test("a")) throw new Error("iv literal");
        if (/[\P{Lowercase_Letter}]/iv.test("a")) throw new Error("iv class");
        if (!/[^\P{Lowercase_Letter}]/iv.test("a")) throw new Error("double negation");
        if (/\P{Lowercase_Letter}/v.test("a")) throw new Error("v lowercase");
        if (!/\P{Lowercase_Letter}/v.test("A")) throw new Error("v uppercase");
    "#})]);
}
