//! Tests for the Iterator Helpers proposal implementation (#4444).

use crate::{JsNativeErrorKind, JsValue, TestAction, run_test_actions};
use boa_macros::js_str;

// ── Iterator Constructor ──────────────────────────────────────────────────────

#[test]
fn iterator_constructor_requires_new() {
    run_test_actions([TestAction::assert_native_error(
        "Iterator()",
        JsNativeErrorKind::Type,
        "Iterator constructor requires 'new'",
    )]);
}

#[test]
fn iterator_constructor_abstract_class() {
    run_test_actions([TestAction::assert_native_error(
        "new Iterator()",
        JsNativeErrorKind::Type,
        "Abstract class Iterator not directly constructable",
    )]);
}

#[test]
fn iterator_subclass_can_be_constructed() {
    run_test_actions([TestAction::assert(
        "class MyIter extends Iterator {
           next() { return {value: 42, done: false}; }
         }
         new MyIter() instanceof Iterator",
    )]);
}

#[test]
fn iterator_to_string_tag() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.prototype[Symbol.toStringTag]",
        js_str!("Iterator"),
    )]);
}

// ── Iterator.from() ───────────────────────────────────────────────────────────

#[test]
fn iterator_from_array() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1, 2, 3]).toArray().join(',')",
        js_str!("1,2,3"),
    )]);
}

#[test]
fn iterator_from_string() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from('abc').toArray().join(',')",
        js_str!("a,b,c"),
    )]);
}

#[test]
fn iterator_from_returns_object() {
    run_test_actions([TestAction::assert_eq(
        "typeof Iterator.from([1, 2, 3])",
        js_str!("object"),
    )]);
}

// ── Lazy — map ────────────────────────────────────────────────────────────────

#[test]
fn iterator_map_basic() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1, 2, 3]).map(x => x * 2).toArray().join(',')",
        js_str!("2,4,6"),
    )]);
}

#[test]
fn iterator_map_counter() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from(['a','b','c']).map((v, i) => i).toArray().join(',')",
        js_str!("0,1,2"),
    )]);
}

#[test]
fn iterator_map_mapper_not_callable_throws() {
    run_test_actions([TestAction::assert_native_error(
        "Iterator.from([1]).map(42)",
        JsNativeErrorKind::Type,
        "Iterator.prototype.map: mapper is not callable",
    )]);
}

// ── Lazy — filter ─────────────────────────────────────────────────────────────

#[test]
fn iterator_filter_basic() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3,4,5]).filter(x => x % 2 === 0).toArray().join(',')",
        js_str!("2,4"),
    )]);
}

#[test]
fn iterator_filter_none_match() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3]).filter(x => x > 99).toArray().length",
        0,
    )]);
}

// ── Lazy — take ───────────────────────────────────────────────────────────────

#[test]
fn iterator_take_basic() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3,4,5]).take(3).toArray().join(',')",
        js_str!("1,2,3"),
    )]);
}

#[test]
fn iterator_take_zero() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3]).take(0).toArray().length",
        0,
    )]);
}

#[test]
fn iterator_take_negative_throws() {
    run_test_actions([TestAction::assert_native_error(
        "Iterator.from([1]).take(-1)",
        JsNativeErrorKind::Range,
        "Iterator.prototype.take: limit cannot be negative",
    )]);
}

#[test]
fn iterator_take_nan_throws() {
    run_test_actions([TestAction::assert_native_error(
        "Iterator.from([1]).take(NaN)",
        JsNativeErrorKind::Range,
        "Iterator.prototype.take: limit cannot be NaN",
    )]);
}

#[test]
fn iterator_take_limit_above_max_safe_integer_throws() {
    run_test_actions([TestAction::assert_native_error(
        "Iterator.from([1]).take(Number.MAX_SAFE_INTEGER + 1)",
        JsNativeErrorKind::Range,
        "Iterator.prototype.take: limit cannot be greater than 2^53 - 1",
    )]);
}

#[test]
fn iterator_take_limit_max_safe_integer_or_infinity() {
    run_test_actions([
        TestAction::assert_eq(
            "Iterator.from([1,2,3]).take(Number.MAX_SAFE_INTEGER).toArray().join(',')",
            js_str!("1,2,3"),
        ),
        TestAction::assert_eq(
            "Iterator.from([1,2,3]).take(Infinity).toArray().join(',')",
            js_str!("1,2,3"),
        ),
    ]);
}

#[test]
fn iterator_take_limit_above_max_safe_integer_closes_underlying() {
    run_test_actions([
        TestAction::run(
            "let closed = false;
             let it = {
               __proto__: Iterator.prototype,
               get next() { throw new Error('next should not be read'); },
               return() { closed = true; return {}; }
             };
             try { it.take(Number.MAX_SAFE_INTEGER + 1); } catch (e) { if (!(e instanceof RangeError)) throw e; }",
        ),
        TestAction::assert("closed"),
    ]);
}

#[test]
fn iterator_take_more_than_length() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3]).take(100).toArray().join(',')",
        js_str!("1,2,3"),
    )]);
}

// ── Lazy — drop ───────────────────────────────────────────────────────────────

#[test]
fn iterator_drop_basic() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3,4,5]).drop(2).toArray().join(',')",
        js_str!("3,4,5"),
    )]);
}

#[test]
fn iterator_drop_more_than_length() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3]).drop(10).toArray().length",
        0,
    )]);
}

#[test]
fn iterator_drop_limit_above_max_safe_integer_throws() {
    run_test_actions([TestAction::assert_native_error(
        "Iterator.from([1]).drop(Number.MAX_SAFE_INTEGER + 1)",
        JsNativeErrorKind::Range,
        "Iterator.prototype.drop: limit cannot be greater than 2^53 - 1",
    )]);
}

#[test]
fn iterator_drop_limit_max_safe_integer_or_infinity() {
    run_test_actions([
        TestAction::assert_eq(
            "Iterator.from([1,2,3]).drop(Number.MAX_SAFE_INTEGER).toArray().length",
            0,
        ),
        TestAction::assert_eq("Iterator.from([1,2,3]).drop(Infinity).toArray().length", 0),
    ]);
}

#[test]
fn iterator_drop_limit_above_max_safe_integer_closes_underlying() {
    run_test_actions([
        TestAction::run(
            "let closed = false;
             let it = {
               __proto__: Iterator.prototype,
               get next() { throw new Error('next should not be read'); },
               return() { closed = true; return {}; }
             };
             try { it.drop(Number.MAX_SAFE_INTEGER + 1); } catch (e) { if (!(e instanceof RangeError)) throw e; }",
        ),
        TestAction::assert("closed"),
    ]);
}

#[test]
fn iterator_drop_zero() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3]).drop(0).toArray().join(',')",
        js_str!("1,2,3"),
    )]);
}

// ── Lazy — flatMap ────────────────────────────────────────────────────────────

#[test]
fn iterator_flat_map_basic() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3]).flatMap(x => [x, x*10]).toArray().join(',')",
        js_str!("1,10,2,20,3,30"),
    )]);
}

#[test]
fn iterator_flat_map_inner_empty() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3]).flatMap(x => []).toArray().length",
        0,
    )]);
}

#[test]
fn iterator_flat_map_not_callable_throws() {
    run_test_actions([TestAction::assert_native_error(
        "Iterator.from([1]).flatMap(42)",
        JsNativeErrorKind::Type,
        "Iterator.prototype.flatMap: mapper is not callable",
    )]);
}

// ── Eager — reduce ────────────────────────────────────────────────────────────

#[test]
fn iterator_reduce_with_initial_value() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3,4]).reduce((acc, x) => acc + x, 0)",
        10,
    )]);
}

#[test]
fn iterator_reduce_no_initial_value() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3]).reduce((acc, x) => acc + x)",
        6,
    )]);
}

#[test]
fn iterator_reduce_empty_no_initial_throws() {
    run_test_actions([TestAction::assert_native_error(
        "Iterator.from([]).reduce((acc, x) => acc + x)",
        JsNativeErrorKind::Type,
        "Iterator.prototype.reduce: cannot reduce empty iterator with no initial value",
    )]);
}

// ── Eager — toArray ───────────────────────────────────────────────────────────

#[test]
fn iterator_to_array_basic() {
    run_test_actions([TestAction::assert_eq(
        "JSON.stringify(Iterator.from([1,2,3]).toArray())",
        js_str!("[1,2,3]"),
    )]);
}

#[test]
fn iterator_to_array_empty() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([]).toArray().length",
        0,
    )]);
}

// ── Eager — forEach ───────────────────────────────────────────────────────────

#[test]
fn iterator_for_each_basic() {
    run_test_actions([
        TestAction::run("let sum = 0; Iterator.from([1,2,3]).forEach(x => { sum += x; });"),
        TestAction::assert_eq("sum", 6),
    ]);
}

// ── Eager — some / every / find ───────────────────────────────────────────────

#[test]
fn iterator_some_true() {
    run_test_actions([TestAction::assert(
        "Iterator.from([1,2,3]).some(x => x === 2)",
    )]);
}

#[test]
fn iterator_some_false() {
    run_test_actions([TestAction::assert(
        "!Iterator.from([1,2,3]).some(x => x === 99)",
    )]);
}

#[test]
fn iterator_every_true() {
    run_test_actions([TestAction::assert(
        "Iterator.from([2,4,6]).every(x => x % 2 === 0)",
    )]);
}

#[test]
fn iterator_every_false() {
    run_test_actions([TestAction::assert(
        "!Iterator.from([2,4,5]).every(x => x % 2 === 0)",
    )]);
}

#[test]
fn iterator_find_found() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3]).find(x => x > 1)",
        2,
    )]);
}

#[test]
fn iterator_find_not_found() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3]).find(x => x > 99)",
        JsValue::undefined(),
    )]);
}

// ── IteratorHelper protocol ───────────────────────────────────────────────────

#[test]
fn iterator_helper_to_string_tag() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1]).map(x => x)[Symbol.toStringTag]",
        js_str!("Iterator Helper"),
    )]);
}

#[test]
fn iterator_helper_return_closes_underlying() {
    run_test_actions([
        TestAction::run(
            "let closed = false;
             const iter = {
               [Symbol.iterator]() { return this; },
               next() { return {value: 1, done: false}; },
               return() { closed = true; return {value: undefined, done: true}; }
             };
             const helper = Iterator.from(iter).map(x => x);
             helper.return();",
        ),
        TestAction::assert("closed"),
    ]);
}

// ── Chaining ─────────────────────────────────────────────────────────────────

#[test]
fn iterator_chaining() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.from([1,2,3,4,5,6,7,8,9,10])
           .filter(x => x % 2 === 0)
           .map(x => x * 3)
           .take(3)
           .toArray()
           .join(',')",
        js_str!("6,12,18"),
    )]);
}

#[test]
fn iterator_prototype_iterator_self() {
    run_test_actions([TestAction::assert(
        "Iterator.prototype[Symbol.iterator]() === Iterator.prototype",
    )]);
}

#[test]
fn iterator_concat_basic() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.concat([1,2],[3,4]).toArray().join(',')",
        js_str!("1,2,3,4"),
    )]);
}

#[test]
fn iterator_concat_zero_arguments() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.concat().toArray().length",
        0,
    )]);
}

#[test]
fn iterator_concat_single_argument() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.concat([1,2]).toArray().join(',')",
        js_str!("1,2"),
    )]);
}

#[test]
fn iterator_concat_three_arguments() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.concat([1],[2],[3]).toArray().join(',')",
        js_str!("1,2,3"),
    )]);
}

#[test]
fn iterator_concat_lazy_next() {
    run_test_actions([TestAction::assert_eq(
        "Iterator.concat([1,2],[3,4]).next().value",
        1,
    )]);
}

#[test]
fn iterator_concat_non_object_throws() {
    run_test_actions([TestAction::assert_native_error(
        "Iterator.concat(42)",
        JsNativeErrorKind::Type,
        "Iterator.concat requires iterable objects",
    )]);
}

#[test]
fn iterator_concat_missing_iterator_throws() {
    run_test_actions([TestAction::assert_native_error(
        "Iterator.concat({})",
        JsNativeErrorKind::Type,
        "Iterator.concat requires objects with @@iterator",
    )]);
}

#[test]
fn iterator_concat_return_closes_inner() {
    run_test_actions([
        TestAction::run(
            "let closed = false;
             const iter = {
                 [Symbol.iterator]() {
                     return {
                         next() { return { value: 1, done: false }; },
                         return() { closed = true; return { done: true }; }
                     };
                 }
             };
             const it = Iterator.concat(iter);
             it.next();
             it.return();",
        ),
        TestAction::assert("closed"),
    ]);
}

#[test]
fn iterator_concat_return_result_shape() {
    run_test_actions([TestAction::assert(
        "const it = Iterator.concat([1,2]); it.next();
         const r = it.return(); r.done === true && r.value === undefined",
    )]);
}

#[test]
#[cfg(feature = "experimental")]
fn iterator_includes_basic() {
    run_test_actions([
        TestAction::run("const gen = () => Iterator.from([1, 3]);"),
        TestAction::assert_eq("gen().includes(1)", true),
        TestAction::assert_eq("gen().includes(2)", false),
        TestAction::assert_eq("gen().includes(3)", true),
        TestAction::assert_eq("gen().drop(1).includes(1)", false),
        TestAction::assert_eq("gen().drop(1).includes(3)", true),
        TestAction::assert_eq("gen().drop(2).includes(3)", false),
        TestAction::assert_eq("gen().includes(1, 1)", false),
        TestAction::assert_eq("gen().includes(3, 1)", true),
        TestAction::assert_eq("gen().includes(3, 2)", false),
    ]);
}

#[test]
#[cfg(feature = "experimental")]
fn iterator_includes_generator() {
    run_test_actions([
        TestAction::run("function* gen() { yield 1; yield 3; }"),
        TestAction::assert_eq("gen().includes(1)", true),
        TestAction::assert_eq("gen().includes(2)", false),
        TestAction::assert_eq("gen().includes(3)", true),
        TestAction::assert_eq("gen().drop(1).includes(1)", false),
        TestAction::assert_eq("gen().drop(1).includes(3)", true),
        TestAction::assert_eq("gen().drop(2).includes(3)", false),
        TestAction::assert_eq("gen().includes(1, 1)", false),
        TestAction::assert_eq("gen().includes(3, 1)", true),
        TestAction::assert_eq("gen().includes(3, 2)", false),
    ]);
}

#[test]
#[cfg(feature = "experimental")]
fn iterator_includes_errors() {
    run_test_actions([
        TestAction::run("const gen = () => Iterator.from([1, 3]);"),
        TestAction::assert_native_error(
            "gen().includes(1, NaN)",
            JsNativeErrorKind::Type,
            "skippedElements must be a number",
        ),
        TestAction::assert_native_error(
            "gen().includes(1, 'a string')",
            JsNativeErrorKind::Type,
            "skippedElements must be a number",
        ),
        TestAction::assert_native_error(
            "gen().includes(1, -1)",
            JsNativeErrorKind::Range,
            "skippedElements must be a positive number",
        ),
    ]);
}

#[test]
#[cfg(feature = "experimental")]
fn iterator_join_basic() {
    run_test_actions([
        TestAction::run("const gen = () => Iterator.from(['a', 'b', 'c']);"),
        TestAction::assert_eq("gen().join()", js_str!("a,b,c")),
        TestAction::assert_eq("gen().join('-')", js_str!("a-b-c")),
        TestAction::assert_eq("gen().join('')", js_str!("abc")),
        TestAction::assert_eq("gen().join('---')", js_str!("a---b---c")),
        TestAction::assert_eq("Iterator.from([]).join()", js_str!("")),
        TestAction::assert_eq("Iterator.from(['single']).join()", js_str!("single")),
        TestAction::assert_eq("Iterator.from(['single']).join('-')", js_str!("single")),
    ]);
}

#[test]
#[cfg(feature = "experimental")]
fn iterator_join_generator() {
    run_test_actions([
        TestAction::run("function* gen() { yield 1; yield 2; yield 3; }"),
        TestAction::assert_eq("gen().join()", js_str!("1,2,3")),
        TestAction::assert_eq("gen().join(' + ')", js_str!("1 + 2 + 3")),
        TestAction::assert_eq("gen().take(2).join()", js_str!("1,2")),
        TestAction::assert_eq("gen().drop(1).join()", js_str!("2,3")),
    ]);
}

#[test]
#[cfg(feature = "experimental")]
fn iterator_join_nullish_elements() {
    run_test_actions([
        TestAction::assert_eq(
            "Iterator.from(['one', null, 'two', undefined]).join()",
            js_str!("one,,two,"),
        ),
        TestAction::assert_eq(
            "Iterator.from(['one', null, 'two', undefined, 'three']).join('-')",
            js_str!("one--two--three"),
        ),
    ]);
}

#[test]
#[cfg(feature = "experimental")]
fn iterator_join_errors() {
    run_test_actions([
        TestAction::assert_native_error(
            "Iterator.prototype.join.call(null)",
            JsNativeErrorKind::Type,
            "Iterator.prototype.join called on non-object",
        ),
        TestAction::assert_native_error(
            "Iterator.prototype.join.call(undefined)",
            JsNativeErrorKind::Type,
            "Iterator.prototype.join called on non-object",
        ),
        TestAction::assert_native_error(
            "Iterator.prototype.join.call(123)",
            JsNativeErrorKind::Type,
            "Iterator.prototype.join called on non-object",
        ),
    ]);
}

#[test]
#[cfg(feature = "experimental")]
fn iterator_dispose_basic() {
    run_test_actions([
        TestAction::run(
            "const IteratorPrototype = Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]()));",
        ),
        TestAction::assert_eq(
            "typeof IteratorPrototype[Symbol.dispose]",
            js_str!("function"),
        ),
        TestAction::assert_eq("IteratorPrototype[Symbol.dispose].length", 0),
        TestAction::assert_eq(
            "IteratorPrototype[Symbol.dispose].name",
            js_str!("[Symbol.dispose]"),
        ),
        TestAction::assert_eq("IteratorPrototype[Symbol.dispose]()", JsValue::undefined()),
        TestAction::run(
            r#"
            let returnCalled = false;
            let argCount = -1;
            const iter = Object.create(IteratorPrototype);
            iter.return = function () {
                argCount = arguments.length;
                returnCalled = true;
                return { done: true, value: 42 };
            };
            const disposeResult = iter[Symbol.dispose]();
            "#,
        ),
        TestAction::assert_eq("returnCalled", true),
        TestAction::assert_eq("argCount", 0),
        TestAction::assert_eq("disposeResult", JsValue::undefined()),
        TestAction::run(
            r#"
            let usedClosed = false;
            {
                using res = Object.assign(Object.create(IteratorPrototype), {
                    return() {
                        usedClosed = true;
                        return { done: true };
                    }
                });
            }
            "#,
        ),
        TestAction::assert_eq("usedClosed", true),
    ]);
}

#[test]
#[cfg(feature = "experimental")]
fn iterator_dispose_errors_and_edge_cases() {
    run_test_actions([
        TestAction::run(
            "const IteratorPrototype = Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]()));",
        ),
        TestAction::assert_native_error(
            "IteratorPrototype[Symbol.dispose].call(null)",
            JsNativeErrorKind::Type,
            "cannot convert 'null' or 'undefined' to object",
        ),
        TestAction::assert_native_error(
            "IteratorPrototype[Symbol.dispose].call(undefined)",
            JsNativeErrorKind::Type,
            "cannot convert 'null' or 'undefined' to object",
        ),
        TestAction::assert_native_error(
            "IteratorPrototype[Symbol.dispose].call({ return: 123 })",
            JsNativeErrorKind::Type,
            "value returned for property of object is not a function",
        ),
        TestAction::assert_eq(
            "IteratorPrototype[Symbol.dispose].call({ return: null })",
            JsValue::undefined(),
        ),
        TestAction::run(
            r#"
            let primitiveThis;
            Number.prototype.return = function () {
                'use strict';
                primitiveThis = this;
                return { done: true };
            };
            const primRes = IteratorPrototype[Symbol.dispose].call(42);
            delete Number.prototype.return;
            "#,
        ),
        TestAction::assert_eq("primitiveThis", 42),
        TestAction::assert_eq("primRes", JsValue::undefined()),
    ]);
}

#[test]
#[cfg(feature = "experimental")]
fn async_iterator_async_dispose() {
    run_test_actions([
        TestAction::run(
            r#"
            async function* gen() {}
            const AsyncIteratorPrototype = Object.getPrototypeOf(
                Object.getPrototypeOf(gen.prototype)
            );
            let called = false;
            let argCount = -1;
            let resolvedValue = 'unset';
            let missingReturnResolved = 'unset';
            let nullishThisRejected = false;
            let brokenPromiseCtorRejected = false;
            let brokenSpeciesCount = 0;

            const iter = Object.create(AsyncIteratorPrototype);
            iter.return = async function () {
                called = true;
                argCount = arguments.length;
                return { done: true, value: 99 };
            };
            iter[Symbol.asyncDispose]().then((v) => {
                resolvedValue = v;
            });

            AsyncIteratorPrototype[Symbol.asyncDispose].call({ return: null }).then((v) => {
                missingReturnResolved = v;
            });

            AsyncIteratorPrototype[Symbol.asyncDispose].call(null).catch((e) => {
                nullishThisRejected = e instanceof TypeError;
            });

            const p = Promise.resolve(1);
            Object.defineProperty(p, 'constructor', {
                get() {
                    throw new RangeError('broken constructor');
                }
            });
            AsyncIteratorPrototype[Symbol.asyncDispose].call({
                return() { return p; }
            }).catch((e) => {
                brokenPromiseCtorRejected = e instanceof RangeError;
            });

            const p2 = Promise.resolve(1);
            const origSpecies = Object.getOwnPropertyDescriptor(Promise, Symbol.species);
            Object.defineProperty(Promise, Symbol.species, {
                configurable: true,
                get() {
                    brokenSpeciesCount++;
                    return Promise;
                }
            });
            AsyncIteratorPrototype[Symbol.asyncDispose].call({
                return() { return p2; }
            });
            Object.defineProperty(Promise, Symbol.species, origSpecies);
            "#,
        ),
        TestAction::inspect_context(|ctx| ctx.run_jobs().unwrap()),
        TestAction::assert_eq("called", true),
        TestAction::assert_eq("argCount", 0),
        TestAction::assert_eq("resolvedValue", JsValue::undefined()),
        TestAction::assert_eq("missingReturnResolved", JsValue::undefined()),
        TestAction::assert_eq("nullishThisRejected", true),
        TestAction::assert_eq("brokenPromiseCtorRejected", true),
        TestAction::assert_eq("brokenSpeciesCount", 0),
    ]);
}

#[test]
#[cfg(not(feature = "experimental"))]
fn iterator_dispose_not_exposed_without_experimental() {
    run_test_actions([
        TestAction::run(
            r#"
            const IteratorPrototype = Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]()));
            async function* gen() {}
            const AsyncIteratorPrototype = Object.getPrototypeOf(
                Object.getPrototypeOf(gen.prototype)
            );
            "#,
        ),
        TestAction::assert_eq("IteratorPrototype[Symbol.dispose]", JsValue::undefined()),
        TestAction::assert_eq(
            "AsyncIteratorPrototype[Symbol.asyncDispose]",
            JsValue::undefined(),
        ),
    ]);
}
