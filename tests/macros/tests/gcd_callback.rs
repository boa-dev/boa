#![allow(unused_crate_dependencies)]
//! A test that mimics the `boa_engine`'s GCD test with a typed callback.

mod common;

use boa_engine::interop::ContextData;
use boa_engine::object::builtins::JsFunction;
use boa_engine::{Finalize, IntoJsFunctionCopied, JsData, Module, Source, Trace, js_string};
use common::new_context;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The result the callback stores, shared between Rust and the context data.
#[derive(Clone, Trace, Finalize, JsData)]
struct CallbackResult(#[unsafe_ignore_trace] Rc<AtomicUsize>);

fn callback_from_js(ContextData(r): ContextData<CallbackResult>, result: usize) {
    r.0.store(result, Ordering::Relaxed);
}

#[test]
fn gcd_callback() {
    let assets_dir =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("tests/assets");

    // Create the engine.
    let context = &mut new_context();
    let result = Rc::new(AtomicUsize::new(0));
    context.insert_data(CallbackResult(result.clone()));

    // Load the JavaScript code.
    let gcd_path = assets_dir.join("gcd_callback.js");
    let source = Source::from_filepath(&gcd_path).unwrap();
    let module = Module::parse(source, None, context).unwrap();
    module
        .load_link_evaluate(context)
        .await_blocking(context)
        .unwrap();

    let js_gcd = module
        .get_typed_fn::<(i32, i32, JsFunction), ()>(js_string!("gcd_callback"), context)
        .unwrap();

    let function = callback_from_js
        .into_js_function_copied(context)
        .to_js_function(&context.realm(), context);

    result.store(0, Ordering::Relaxed);
    assert_eq!(js_gcd.call(context, (6, 9, function.clone())), Ok(()));
    assert_eq!(result.load(Ordering::Relaxed), 3);

    result.store(0, Ordering::Relaxed);
    assert_eq!(js_gcd.call(context, (9, 6, function)), Ok(()));
    assert_eq!(result.load(Ordering::Relaxed), 3);
}
