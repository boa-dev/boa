use crate::{
    JsArgs, JsNativeErrorKind, JsValue, NativeFunction, TestAction, js_string,
    object::builtins::JsArrayBuffer, run_test_actions,
};
use indoc::indoc;

#[test]
fn uint8array_constructor_length() {
    run_test_actions([
        TestAction::run("let a = new Uint8Array(4);"),
        TestAction::assert_eq("a.length", 4),
        TestAction::assert_eq("a.byteLength", 4),
    ]);
}

#[test]
fn uint8array_constructor_from_array() {
    run_test_actions([
        TestAction::run("let a = new Uint8Array([1, 2, 3]);"),
        TestAction::assert_eq("a.length", 3),
        TestAction::assert_eq("a[1]", 2),
    ]);
}

#[test]
fn uint8array_constructor_from_array_buffer() {
    run_test_actions([
        TestAction::run("let buffer = new ArrayBuffer(4); let a = new Uint8Array(buffer);"),
        TestAction::assert_eq("a.length", 4),
    ]);
}

#[test]
fn uint8array_read_write_semantics() {
    run_test_actions([
        TestAction::run("let a = new Uint8Array(2); a[0] = 42;"),
        TestAction::assert_eq("a[0]", 42),
    ]);
}

#[test]
fn uint8array_out_of_bounds_behavior() {
    run_test_actions([
        TestAction::run("let a = new Uint8Array(2);"),
        TestAction::assert("a[10] === undefined"),
        TestAction::run("a[10] = 5;"),
        TestAction::assert_eq("a.length", 2),
    ]);
}

#[test]
fn uint8array_numeric_coercion() {
    run_test_actions([
        TestAction::run("let a = new Uint8Array(1); a[0] = 256;"),
        TestAction::assert_eq("a[0]", 0),
        TestAction::run("a[0] = -1;"),
        TestAction::assert_eq("a[0]", 255),
    ]);
}

#[test]
fn typed_array_large_values_numeric_coercion() {
    run_test_actions([
        // --- Uint8Array ---
        // Large values that used to saturate at 255; must all wrap to 0
        TestAction::run("let a = new Uint8Array([1e40, 2**63, 1e20, -(2**63), -1e20, 2**53 + 2]);"),
        TestAction::assert_eq("a[0]", 0), // 1e40      → 0
        TestAction::assert_eq("a[1]", 0), // 2^63      → 0
        TestAction::assert_eq("a[2]", 0), // 1e20      → 0
        TestAction::assert_eq("a[3]", 0), // -(2^63)   → 0
        TestAction::assert_eq("a[4]", 0), // -1e20     → 0
        TestAction::assert_eq("a[5]", 2), // 2^53+2: lower 8 bits → 2
        // Large *negative* float with non-zero lower bits: -(2^53+2) → 0xFFFFFFFE mod 256 = 254
        TestAction::run("let a2 = new Uint8Array([-(2**53 + 2)]);"),
        TestAction::assert_eq("a2[0]", 254),
        // 2^32+1 wraps modulo 2^32 → 1
        TestAction::run("let a3 = new Uint8Array([2**32 + 1]);"),
        TestAction::assert_eq("a3[0]", 1),
        // Boundary: 256 wraps to 0, -1 wraps to 255
        TestAction::run("let a4 = new Uint8Array([256, -1]);"),
        TestAction::assert_eq("a4[0]", 0),
        TestAction::assert_eq("a4[1]", 255),
        // --- Int8Array ---
        TestAction::run("let b = new Int8Array([1e40, -(2**53 + 2), 2**32 + 1, 128, -129]);"),
        TestAction::assert_eq("b[0]", 0),    // 1e40        → 0
        TestAction::assert_eq("b[1]", -2),   // -(2^53+2)   → 0xFE → -2 as i8
        TestAction::assert_eq("b[2]", 1),    // 2^32+1      → 1
        TestAction::assert_eq("b[3]", -128), // 128         → -128 (wraps)
        TestAction::assert_eq("b[4]", 127),  // -129        → 127 (wraps)
        // --- Uint16Array ---
        TestAction::run("let c = new Uint16Array([1e40, -(2**53 + 2), 2**32 + 1, 65536, -1]);"),
        TestAction::assert_eq("c[0]", 0),     // 1e40        → 0
        TestAction::assert_eq("c[1]", 65534), // -(2^53+2)   → 0xFFFFFFFE mod 65536 = 65534
        TestAction::assert_eq("c[2]", 1),     // 2^32+1      → 1
        TestAction::assert_eq("c[3]", 0),     // 65536       → 0 (wraps)
        TestAction::assert_eq("c[4]", 65535), // -1          → 65535
        // --- Int16Array ---
        TestAction::run("let d = new Int16Array([1e40, -(2**53 + 2), 2**32 + 1, 32768, -32769]);"),
        TestAction::assert_eq("d[0]", 0),      // 1e40        → 0
        TestAction::assert_eq("d[1]", -2),     // -(2^53+2)   → 0xFFFE → -2 as i16
        TestAction::assert_eq("d[2]", 1),      // 2^32+1      → 1
        TestAction::assert_eq("d[3]", -32768), // 32768       → -32768 (wraps)
        TestAction::assert_eq("d[4]", 32767),  // -32769      → 32767 (wraps)
    ]);
}

#[test]
fn float32array_storage() {
    run_test_actions([
        TestAction::run("let f = new Float32Array(1); f[0] = 1.5;"),
        TestAction::assert_eq("f[0]", 1.5),
    ]);
}

#[test]
fn float32array_nan_behavior() {
    run_test_actions([
        TestAction::run("let f = new Float32Array(1); f[0] = 'hello';"),
        TestAction::assert("Number.isNaN(f[0])"),
    ]);
}

#[test]
fn float32_precision_behavior() {
    run_test_actions([
        TestAction::run("let f = new Float32Array(1); f[0] = 1.337;"),
        TestAction::assert("Math.fround(1.337) === f[0]"),
    ]);
}

#[test]
fn typedarray_prototype_set() {
    run_test_actions([
        TestAction::run("let a = new Uint8Array(4); a.set([1, 2], 1);"),
        TestAction::assert_eq("a[1]", 1),
        TestAction::assert_eq("a[2]", 2),
    ]);
}

#[test]
fn typedarray_prototype_fill() {
    run_test_actions([
        TestAction::run("let a = new Uint8Array(3); a.fill(7);"),
        TestAction::assert_eq("a[2]", 7),
    ]);
}

#[test]
fn typedarray_prototype_subarray_shared_memory() {
    run_test_actions([
        TestAction::run(
            "
        let a = new Uint8Array([1, 2, 3, 4]);
        let b = a.subarray(1, 3);
        b[0] = 99;
        ",
        ),
        TestAction::assert_eq("a[1]", 99),
        TestAction::assert_eq("b[0]", 99),
    ]);
}

#[test]
fn typedarray_conversion_number() {
    run_test_actions([
        TestAction::run("let a = new Int8Array([1, -1, 127]);"),
        TestAction::run("let b = new Float64Array(a);"),
        TestAction::assert_eq("b.length", 3),
        TestAction::assert_eq("b[0]", 1),
        TestAction::assert_eq("b[1]", -1),
        TestAction::assert_eq("b[2]", 127),
    ]);
}

#[test]
fn typedarray_conversion_bigint() {
    run_test_actions([
        TestAction::run("let a = new BigInt64Array([1n, -1n]);"),
        TestAction::run("let b = new BigUint64Array(a);"),
        TestAction::assert_eq("b.length", 2),
        TestAction::assert("b[0] === 1n"),
        TestAction::assert("b[1] === 0xffffffffffffffffn"),
    ]);
}

#[test]
fn typedarray_conversion_clamped() {
    run_test_actions([
        TestAction::run("let a = new Float64Array([255.5, 256.1, -0.5]);"),
        TestAction::run("let b = new Uint8ClampedArray(a);"),
        TestAction::assert_eq("b[0]", 255),
        TestAction::assert_eq("b[1]", 255),
        TestAction::assert_eq("b[2]", 0),
    ]);
}

#[test]
fn typedarray_conversion_mismatch_throws() {
    run_test_actions([
        TestAction::run("let a = new Int8Array([1]);"),
        TestAction::assert_native_error(
            "new BigInt64Array(a)",
            JsNativeErrorKind::Type,
            "Cannot initialize typed array from different content type",
        ),
        TestAction::run("let b = new BigInt64Array([1n]);"),
        TestAction::assert_native_error(
            "new Int8Array(b)",
            JsNativeErrorKind::Type,
            "Cannot initialize typed array from different content type",
        ),
    ]);
}

#[test]
fn typedarray_exotic_prevent_extensions() {
    // ref: https://github.com/tc39/test262/blob/main/test/staging/built-ins/Object/preventExtensions/preventExtensions-variable-length-typed-arrays.js
    run_test_actions([
        TestAction::run("const gsab = new SharedArrayBuffer(4, { maxByteLength: 8 });"),
        TestAction::run("const fixedLength = new Uint8Array(gsab, 0, 4);"),
        TestAction::run("const fixedLengthWithOffset = new Uint8Array(gsab, 2, 2);"),
        TestAction::run("Object.preventExtensions(fixedLength);"),
        TestAction::run("Object.preventExtensions(fixedLengthWithOffset);"),
        TestAction::assert("!Object.isExtensible(fixedLength)"),
        TestAction::assert("!Object.isExtensible(fixedLengthWithOffset)"),
        TestAction::run("const rab = new ArrayBuffer(4);"),
        TestAction::run("const fixedLength1 = new Uint8Array(rab, 0, 4);"),
        TestAction::run("const fixedLengthWithOffset1 = new Uint8Array(rab, 2, 2);"),
        TestAction::run("Object.preventExtensions(fixedLength1);"),
        TestAction::run("Object.preventExtensions(fixedLengthWithOffset1);"),
        TestAction::assert("!Object.isExtensible(fixedLength1)"),
        TestAction::assert("!Object.isExtensible(fixedLengthWithOffset1)"),
    ]);
}

#[test]
fn uint8array_from_base64_rejects_concatenated_padded_input() {
    run_test_actions([TestAction::assert_native_error(
        "Uint8Array.fromBase64('AQ==AQ==')",
        JsNativeErrorKind::Syntax,
        "Invalid base64 string",
    )]);
}

#[test]
fn uint8array_from_base64_allows_trailing_whitespace_after_padding() {
    run_test_actions([TestAction::assert_eq(
        "Uint8Array.fromBase64('AQ== ')[0]",
        1,
    )]);
}

#[test]
fn uint8array_from_base64_rejects_trailing_non_whitespace_after_padding() {
    run_test_actions([TestAction::assert_native_error(
        "Uint8Array.fromBase64('AQ== AQ==')",
        JsNativeErrorKind::Syntax,
        "Invalid base64 string",
    )]);
}

#[test]
fn typedarray_to_locale_string_skips_elements_after_detach() {
    run_test_actions([
        TestAction::inspect_context(|context| {
            context
                .register_global_callable(
                    js_string!("detach"),
                    1,
                    NativeFunction::from_fn_ptr(|_, args, _| {
                        let buffer = args.get_or_undefined(0).as_object().unwrap().clone();
                        JsArrayBuffer::from_object(buffer)?.detach(&JsValue::undefined())?;
                        Ok(JsValue::undefined())
                    }),
                )
                .unwrap();
        }),
        TestAction::run(indoc! {r#"
            const ta = new Uint8Array(3);
            const original = Number.prototype.toLocaleString;
            let calls = 0;
            Number.prototype.toLocaleString = function() {
                calls++;
                detach(ta.buffer);
                return "x";
            };
            let result;
            try {
                result = ta.toLocaleString();
            } finally {
                Number.prototype.toLocaleString = original;
            }
            const separator = ["", ""].toLocaleString();
        "#}),
        TestAction::assert("result === 'x' + separator + separator"),
        TestAction::assert_eq("calls", 1),
    ]);
}

#[test]
fn uint8array_set_from_base64_grows_buffer_in_options_getter() {
    run_test_actions([
        // Grow from 0 to 4 inside `alphabet` getter
        TestAction::run(indoc! {r#"
            const rab1 = new ArrayBuffer(0, { maxByteLength: 8 });
            const ta1 = new Uint8Array(rab1);
            const res1 = ta1.setFromBase64("AQIDBA==", {
                get alphabet() {
                    rab1.resize(4);
                    return "base64";
                },
            });
        "#}),
        TestAction::assert_eq("res1.read", 8),
        TestAction::assert_eq("res1.written", 4),
        TestAction::assert_eq("ta1.length", 4),
        TestAction::assert("ta1[0] === 1 && ta1[1] === 2 && ta1[2] === 3 && ta1[3] === 4"),
        // Grow from 2 to 6 inside `lastChunkHandling` getter
        TestAction::run(indoc! {r#"
            const rab2 = new ArrayBuffer(2, { maxByteLength: 8 });
            const ta2 = new Uint8Array(rab2);
            const res2 = ta2.setFromBase64("AQIDBAUG", {
                get lastChunkHandling() {
                    rab2.resize(6);
                    return "loose";
                },
            });
        "#}),
        TestAction::assert_eq("res2.read", 8),
        TestAction::assert_eq("res2.written", 6),
        TestAction::assert_eq("ta2.length", 6),
        TestAction::assert(
            "ta2[0] === 1 && ta2[1] === 2 && ta2[2] === 3 && ta2[3] === 4 && ta2[4] === 5 && ta2[5] === 6",
        ),
        // Grow SharedArrayBuffer from 0 to 3 inside `alphabet` getter
        TestAction::run(indoc! {r#"
            const gsab = new SharedArrayBuffer(0, { maxByteLength: 8 });
            const ta3 = new Uint8Array(gsab);
            const res3 = ta3.setFromBase64("AQID", {
                get alphabet() {
                    gsab.grow(3);
                    return "base64";
                },
            });
        "#}),
        TestAction::assert_eq("res3.read", 4),
        TestAction::assert_eq("res3.written", 3),
        TestAction::assert_eq("ta3.length", 3),
        TestAction::assert("ta3[0] === 1 && ta3[1] === 2 && ta3[2] === 3"),
    ]);
}

#[test]
fn uint8array_set_from_base64_shrinks_buffer_in_options_getter() {
    run_test_actions([
        // Shrink auto-length Uint8Array from 6 to 3 inside `alphabet` getter
        TestAction::run(indoc! {r#"
            const rab1 = new ArrayBuffer(6, { maxByteLength: 8 });
            const ta1 = new Uint8Array(rab1);
            const res1 = ta1.setFromBase64("AQIDBAUG", {
                get alphabet() {
                    rab1.resize(3);
                    return "base64";
                },
            });
        "#}),
        TestAction::assert_eq("res1.read", 4),
        TestAction::assert_eq("res1.written", 3),
        TestAction::assert_eq("ta1.length", 3),
        TestAction::assert("ta1[0] === 1 && ta1[1] === 2 && ta1[2] === 3"),
        // Shrink auto-length Uint8Array from 4 to 0 inside `lastChunkHandling` getter
        TestAction::run(indoc! {r#"
            const rab2 = new ArrayBuffer(4, { maxByteLength: 8 });
            const ta2 = new Uint8Array(rab2);
            const res2 = ta2.setFromBase64("AQIDBA==", {
                get lastChunkHandling() {
                    rab2.resize(0);
                    return "loose";
                },
            });
        "#}),
        TestAction::assert_eq("res2.read", 0),
        TestAction::assert_eq("res2.written", 0),
        TestAction::assert_eq("ta2.length", 0),
        // Shrink fixed-length Uint8Array out of bounds inside options getter -> TypeError
        TestAction::run(indoc! {r#"
            const rab3 = new ArrayBuffer(4, { maxByteLength: 8 });
            const ta3 = new Uint8Array(rab3, 0, 4);
        "#}),
        TestAction::assert_native_error(
            indoc! {r#"
                ta3.setFromBase64("AQIDBA==", {
                    get lastChunkHandling() {
                        rab3.resize(2);
                        return "loose";
                    },
                })
            "#},
            JsNativeErrorKind::Type,
            "TypedArray is out of bounds",
        ),
        // Grow an initially out-of-bounds fixed-length Uint8Array back in-bounds inside options getter
        TestAction::run(indoc! {r#"
            const rab4 = new ArrayBuffer(4, { maxByteLength: 8 });
            const ta4 = new Uint8Array(rab4, 0, 4);
            rab4.resize(2);
            const res4 = ta4.setFromBase64("AQIDBA==", {
                get alphabet() {
                    rab4.resize(4);
                    return "base64";
                },
            });
        "#}),
        TestAction::assert_eq("res4.read", 8),
        TestAction::assert_eq("res4.written", 4),
        TestAction::assert("ta4[0] === 1 && ta4[1] === 2 && ta4[2] === 3 && ta4[3] === 4"),
    ]);
}

#[test]
fn uint8array_set_from_base64_detaches_buffer_in_options_getter() {
    run_test_actions([
        TestAction::inspect_context(|context| {
            context
                .register_global_callable(
                    js_string!("detach"),
                    1,
                    NativeFunction::from_fn_ptr(|_, args, _| {
                        let buffer = args.get_or_undefined(0).as_object().unwrap().clone();
                        JsArrayBuffer::from_object(buffer)?.detach(&JsValue::undefined())?;
                        Ok(JsValue::undefined())
                    }),
                )
                .unwrap();
        }),
        // Detaching non-empty buffer in options getter throws TypeError
        TestAction::run("const ta1 = new Uint8Array(4);"),
        TestAction::assert_native_error(
            indoc! {r#"
                ta1.setFromBase64("AQIDBA==", {
                    get alphabet() {
                        detach(ta1.buffer);
                        return "base64";
                    },
                })
            "#},
            JsNativeErrorKind::Type,
            "TypedArray is detached",
        ),
        // Detaching initially 0-length buffer in options getter throws TypeError instead of returning { read: 0, written: 0 }
        TestAction::run("const ta2 = new Uint8Array(0);"),
        TestAction::assert_native_error(
            indoc! {r#"
                ta2.setFromBase64("", {
                    get lastChunkHandling() {
                        detach(ta2.buffer);
                        return "loose";
                    },
                })
            "#},
            JsNativeErrorKind::Type,
            "TypedArray is detached",
        ),
        // Options getter runs before detached/out-of-bounds check (steps 4-10 before 11-12)
        TestAction::run("const ta3 = new Uint8Array(4); detach(ta3.buffer);"),
        TestAction::assert_native_error(
            indoc! {r#"
                ta3.setFromBase64("AQID", {
                    get alphabet() {
                        throw new RangeError("options getter ran");
                    },
                })
            "#},
            JsNativeErrorKind::Range,
            "options getter ran",
        ),
        // Non-object options throws TypeError per GetOptionsObject
        TestAction::assert_native_error(
            "ta3.setFromBase64('AQID', null)",
            JsNativeErrorKind::Type,
            "GetOptionsObject: provided options is not an object",
        ),
    ]);
}
