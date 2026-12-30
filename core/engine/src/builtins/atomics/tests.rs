use std::{rc::Rc, time::Duration};

use crate::{
    Context, JsNativeErrorKind, JsValue, TestAction,
    builtins::atomics::Atomics,
    js_string,
    module::IdleModuleLoader,
    object::{JsInt32Array, JsPromise, JsSharedArrayBuffer},
    run_test_actions,
    value::TryFromJs,
};

#[test]
fn waiterlist_block_indexedposition_wake() {
    const NUMAGENT: i32 = 2;
    const RUNNING: i32 = 4;

    let context = &mut Context::builder()
        .can_block(true)
        .module_loader(Rc::new(IdleModuleLoader))
        .build()
        .unwrap();
    let buffer = JsSharedArrayBuffer::new(size_of::<i32>() * 5, context).unwrap();
    let inner_buffer = buffer.inner();
    let i32a = JsInt32Array::from_shared_array_buffer(buffer.clone(), context).unwrap();

    std::thread::scope(|s| {
        let mut threads = Vec::new();
        for idx in [2, 0] {
            let buffer = inner_buffer.clone();
            let handle = s.spawn(move || {
                let context = &mut Context::builder()
                    .can_block(true)
                    .module_loader(Rc::new(IdleModuleLoader))
                    .build()
                    .unwrap();
                let buffer = JsSharedArrayBuffer::from_buffer(buffer, context);
                let i32a = JsInt32Array::from_shared_array_buffer(buffer, context).unwrap();

                Atomics::add(
                    &JsValue::undefined(),
                    &[i32a.clone().into(), RUNNING.into(), 1.into()],
                    context,
                )
                .unwrap();

                let promise = JsPromise::try_from_js(
                    &Atomics::wait::<true>(
                        &JsValue::undefined(),
                        &[
                            i32a.clone().into(),
                            idx.into(),
                            0.into(),
                            f64::INFINITY.into(),
                        ],
                        context,
                    )
                    .unwrap()
                    .as_object()
                    .unwrap()
                    .get(js_string!("value"), context)
                    .unwrap(),
                    context,
                )
                .unwrap();

                assert_eq!(
                    promise
                        .await_blocking(context)
                        .unwrap()
                        .to_string(context)
                        .unwrap()
                        .to_std_string_lossy(),
                    "ok"
                );
            });
            threads.push(handle);
        }

        while Atomics::load(
            &JsValue::undefined(),
            &[i32a.clone().into(), RUNNING.into()],
            context,
        )
        .unwrap()
        .to_i32(context)
        .unwrap()
            != NUMAGENT
        {}

        std::thread::sleep(Duration::from_millis(100));

        assert_eq!(
            Atomics::load(
                &JsValue::undefined(),
                &[i32a.clone().into(), RUNNING.into()],
                context,
            )
            .unwrap()
            .to_i32(context)
            .unwrap(),
            NUMAGENT
        );

        for missing in [1, 3] {
            assert_eq!(
                Atomics::notify(
                    &JsValue::undefined(),
                    &[i32a.clone().into(), missing.into()],
                    context
                )
                .unwrap()
                .to_i32(context)
                .unwrap(),
                0
            );
        }

        for exists in [2, 0] {
            assert_eq!(
                Atomics::notify(
                    &JsValue::undefined(),
                    &[i32a.clone().into(), exists.into()],
                    context
                )
                .unwrap()
                .to_i32(context)
                .unwrap(),
                1
            );
        }
    });
}

/// Calls every atomic operation with an argument that resizes the buffer when it is converted.
const RESIZE_IN_ARGUMENT: &str = r#"
    function resizeIn(op, TypedArray, index, newLength, arrayLength) {
        const buffer = new ArrayBuffer(8, { maxByteLength: 16 });
        const array = new TypedArray(buffer, 0, arrayLength);
        array.fill(1);
        const resize = (value) => ({ valueOf() { buffer.resize(newLength); return value; } });
        const args = {
            load: [resize(index)],
            compareExchange: [index, 1, resize(2)],
        }[op] ?? [index, resize(2)];
        const result = Atomics[op](array, ...args);
        return `${result}: ${array}`;
    }
"#;

#[test]
fn resize_in_argument_keeps_index_in_bounds() {
    run_test_actions([
        TestAction::run(RESIZE_IN_ARGUMENT),
        TestAction::assert_eq("resizeIn('load', Uint8Array, 1, 2)", js_string!("1: 1,1")),
        TestAction::assert_eq("resizeIn('store', Uint8Array, 1, 2)", js_string!("2: 1,2")),
        TestAction::assert_eq("resizeIn('add', Uint8Array, 1, 2)", js_string!("1: 1,3")),
        TestAction::assert_eq(
            "resizeIn('exchange', Uint8Array, 1, 2)",
            js_string!("1: 1,2"),
        ),
        TestAction::assert_eq(
            "resizeIn('compareExchange', Uint8Array, 1, 2)",
            js_string!("1: 1,2"),
        ),
        // The buffer can also grow.
        TestAction::assert_eq(
            "resizeIn('add', Uint16Array, 1, 12)",
            js_string!("1: 1,3,1,1,0,0"),
        ),
    ]);
}

#[test]
fn resize_in_argument_moves_index_out_of_bounds() {
    const OPS: [&str; 9] = [
        "load",
        "store",
        "add",
        "and",
        "exchange",
        "or",
        "sub",
        "xor",
        "compareExchange",
    ];

    run_test_actions(std::iter::once(TestAction::run(RESIZE_IN_ARGUMENT)).chain(
        OPS.iter().flat_map(|op| {
            [
                TestAction::assert_native_error(
                    format!("resizeIn('{op}', Uint8Array, 7, 2)"),
                    JsNativeErrorKind::Range,
                    "index for typed array outside of bounds",
                ),
                // Only the first byte of the element is still inside the buffer.
                TestAction::assert_native_error(
                    format!("resizeIn('{op}', Uint16Array, 1, 3)"),
                    JsNativeErrorKind::Range,
                    "index for typed array outside of bounds",
                ),
                // An array with a fixed length is out of bounds as a whole.
                TestAction::assert_native_error(
                    format!("resizeIn('{op}', Uint8Array, 0, 2, 4)"),
                    JsNativeErrorKind::Type,
                    "typed array is outside the bounds of its inner buffer",
                ),
            ]
        }),
    ));
}
