//! Tests for explicit resource management (using declarations).
//!
//! This module tests the core disposal mechanism for `using` declarations,
//! verifying that resources are properly disposed when scopes exit.

#![cfg(feature = "experimental")]
#![allow(unused_crate_dependencies)]

use boa_engine::{Context, JsValue, Module, Source, builtins::promise::PromiseState, js_string};

#[test]
fn basic_disposal() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let disposed = false;
        {
            using x = {
                [Symbol.dispose]() {
                    disposed = true;
                }
            };
        }
        disposed;
        ",
    ));

    assert!(result.is_ok(), "unexpected error: {result:?}");
    let value = result.unwrap();
    assert_eq!(value, JsValue::from(true));
}

#[test]
fn disposal_order() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let order = [];
        {
            using a = {
                [Symbol.dispose]() {
                    order.push('a');
                }
            };
            using b = {
                [Symbol.dispose]() {
                    order.push('b');
                }
            };
        }
        order.join(',');
        ",
    ));

    assert!(result.is_ok());
    let value = result.unwrap();
    // Should dispose in reverse order: b, then a
    assert_eq!(value.to_string(&mut context).unwrap(), "b,a");
}

#[test]
fn null_undefined_disposal() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        {
            using x = null;
            using y = undefined;
        }
        'ok';
        ",
    ));

    assert!(result.is_ok());
    let value = result.unwrap();
    assert_eq!(value.to_string(&mut context).unwrap(), "ok");
}

#[test]
fn disposal_with_no_method() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        {
            using x = {
                // No Symbol.dispose method
            };
        }
        'ok';
        ",
    ));

    // Should throw TypeError for missing dispose method
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.to_string().contains("not disposable"));
}

#[test]
fn disposal_on_exception() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let disposed = false;
        try {
            using x = {
                [Symbol.dispose]() {
                    disposed = true;
                }
            };
            throw new Error('test error');
        } catch (e) {
            // Disposal should happen before catch
        }
        disposed;
        ",
    ));

    assert!(result.is_ok());
    let value = result.unwrap();
    assert_eq!(value, JsValue::from(true));
}

#[test]
fn nested_scopes() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let order = [];
        {
            using a = {
                [Symbol.dispose]() {
                    order.push('a');
                }
            };
            {
                using b = {
                    [Symbol.dispose]() {
                        order.push('b');
                    }
                };
            }
            // b should be disposed here
            order.push('middle');
        }
        // a should be disposed here
        order.join(',');
        ",
    ));

    assert!(result.is_ok());
    let value = result.unwrap();
    // Should dispose b first, then a
    assert_eq!(value.to_string(&mut context).unwrap(), "b,middle,a");
}

#[test]
fn multiple_resources_in_one_declaration() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let order = [];
        {
            using a = {
                [Symbol.dispose]() {
                    order.push('a');
                }
            }, b = {
                [Symbol.dispose]() {
                    order.push('b');
                }
            };
        }
        order.join(',');
        ",
    ));

    assert!(result.is_ok());
    let value = result.unwrap();
    // Should dispose in reverse order: b, then a
    assert_eq!(value.to_string(&mut context).unwrap(), "b,a");
}

#[test]
fn disposal_on_return() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let disposed = false;
        function test() {
            using x = {
                [Symbol.dispose]() {
                    disposed = true;
                }
            };
            return 'early';
        }
        test();
        // Return the disposed flag
        disposed;
        ",
    ));

    assert!(result.is_ok());
    let value = result.unwrap();
    assert_eq!(value, JsValue::from(true));
}

#[test]
fn disposal_on_break() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let disposed = false;
        while (true) {
            using x = {
                [Symbol.dispose]() {
                    disposed = true;
                }
            };
            break;
        }
        disposed;
        ",
    ));

    assert!(result.is_ok());
    let value = result.unwrap();
    assert_eq!(value, JsValue::from(true));
}

#[test]
fn disposal_on_continue() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let disposed = false;
        let count = 0;
        while (count < 2) {
            count++;
            using x = {
                [Symbol.dispose]() {
                    disposed = true;
                }
            };
            continue;
        }
        disposed;
        ",
    ));

    assert!(result.is_ok());
    let value = result.unwrap();
    assert_eq!(value, JsValue::from(true));
}

#[test]
fn suppressed_error_on_multiple_dispose_errors() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let err1 = new Error('first error');
        let err2 = new Error('second error');
        let caught;
        try {
            using x = {
                [Symbol.dispose]() {
                    throw err1;
                }
            };
            using y = {
                [Symbol.dispose]() {
                    throw err2;
                }
            };
        } catch (e) {
            caught = e;
        }
        caught instanceof SuppressedError
            && caught.error === err1
            && caught.suppressed === err2;
        ",
    ));

    assert_eq!(result.unwrap(), JsValue::from(true));
}

#[test]
fn suppressed_error_on_body_and_dispose_errors() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let bodyErr = new Error('body error');
        let disposeErr = new Error('dispose error');
        let caught;
        try {
            using x = {
                [Symbol.dispose]() {
                    throw disposeErr;
                }
            };
            throw bodyErr;
        } catch (e) {
            caught = e;
        }
        caught instanceof SuppressedError
            && caught.error === disposeErr
            && caught.suppressed === bodyErr;
        ",
    ));

    assert_eq!(result.unwrap(), JsValue::from(true));
}

#[test]
fn script_and_eval_top_level_using_rejected() {
    let mut context = Context::default();

    let script_res = context.eval(Source::from_bytes("using x = { [Symbol.dispose]() {} };"));
    assert!(script_res.is_err());

    let eval_res = context.eval(Source::from_bytes(
        r#"
        let errName;
        try {
            eval("using x = { [Symbol.dispose]() {} };");
        } catch (e) {
            errName = e.name;
        }
        errName;
        "#,
    ));
    assert_eq!(eval_res.unwrap(), JsValue::from(js_string!("SyntaxError")));

    let eval_block_res = context.eval(Source::from_bytes(
        r#"
        globalThis.evalBlockDisposed = false;
        eval("{ using x = { [Symbol.dispose]() { globalThis.evalBlockDisposed = true; } }; }");
        globalThis.evalBlockDisposed;
        "#,
    ));
    assert_eq!(eval_block_res.unwrap(), JsValue::from(true));
}

#[test]
fn module_top_level_disposal() {
    let mut context = Context::default();
    let module = Module::parse(
        Source::from_bytes(
            r"
            globalThis.modOrder = [];
            using a = { [Symbol.dispose]() { globalThis.modOrder.push('a'); } };
            using b = { [Symbol.dispose]() { globalThis.modOrder.push('b'); } };
            globalThis.modOrder.push('body');
            ",
        ),
        None,
        &mut context,
    )
    .unwrap();

    let promise = module.load_link_evaluate(&mut context);
    context.run_jobs().unwrap();
    assert!(matches!(promise.state(), PromiseState::Fulfilled(_)));

    let order = context
        .eval(Source::from_bytes("globalThis.modOrder.join(',')"))
        .unwrap();
    assert_eq!(order, JsValue::from(js_string!("body,b,a")));
}

#[test]
fn for_loop_disposal_and_throwing_initializer() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let log = [];
        {
            for (using a = { [Symbol.dispose]() { log.push('a'); } },
                       b = { [Symbol.dispose]() { log.push('b'); } };
                 log.length < 2;) {
                log.push('iter');
                if (log.length === 2) break;
            }
            log.push('after');
        }
        try {
            for (using c = { [Symbol.dispose]() { log.push('c'); } },
                       d = (() => { throw new Error('init'); })();
                 false;) {
            }
        } catch (e) {
            log.push(e.message);
        }
        log.join(',');
        ",
    ));

    assert_eq!(
        result.unwrap(),
        JsValue::from(js_string!("iter,iter,b,a,after,c,init"))
    );
}

#[test]
fn for_of_loop_disposal() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let log = [];
        let make = (name) => ({ [Symbol.dispose]() { log.push(name); } });
        for (using r of [make('1'), make('2'), make('3')]) {
            if (r === undefined) break;
            if (log.length === 0) {
                continue;
            }
            break;
        }
        log.join(',');
        ",
    ));

    assert_eq!(result.unwrap(), JsValue::from(js_string!("1,2")));
}

#[test]
fn static_block_and_constructor_disposal() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let log = [];
        class C {
            static {
                using s = { [Symbol.dispose]() { log.push('static'); } };
                log.push('static-body');
            }
            constructor() {
                using c = { [Symbol.dispose]() { log.push('ctor'); } };
                log.push('ctor-body');
            }
        }
        new C();
        log.join(',');
        ",
    ));

    assert_eq!(
        result.unwrap(),
        JsValue::from(js_string!("static-body,static,ctor-body,ctor"))
    );
}

#[test]
fn throw_before_using_in_nested_block() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let log = [];
        {
            using outer = { [Symbol.dispose]() { log.push('outer'); } };
            try {
                if (true) {
                    throw new Error('early');
                }
                using inner = { [Symbol.dispose]() { log.push('inner'); } };
            } catch (e) {
                log.push('caught:' + log.length);
            }
            log.push('before-outer-end');
        }
        log.join(',');
        ",
    ));

    assert_eq!(
        result.unwrap(),
        JsValue::from(js_string!("caught:0,before-outer-end,outer"))
    );
}

#[test]
fn generator_yield_and_return_disposal() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        let log = [];
        function* gen() {
            using g = { [Symbol.dispose]() { log.push('g'); } };
            yield 1;
            yield 2;
        }
        {
            using outer = { [Symbol.dispose]() { log.push('outer'); } };
            let it = gen();
            log.push('n1:' + it.next().value);
            let ret = it.return('done');
            log.push('ret:' + ret.value + ':' + ret.done);
        }
        log.join(',');
        ",
    ));

    assert_eq!(
        result.unwrap(),
        JsValue::from(js_string!("n1:1,g,ret:done:true,outer"))
    );
}

#[test]
fn non_object_initializer_throws_type_error() {
    let mut context = Context::default();

    let result = context.eval(Source::from_bytes(
        r"
        Number.prototype[Symbol.dispose] = () => {};
        let errName;
        try {
            {
                using x = 42;
            }
        } catch (e) {
            errName = e.name;
        }
        delete Number.prototype[Symbol.dispose];
        errName;
        ",
    ));

    assert_eq!(result.unwrap(), JsValue::from(js_string!("TypeError")));
}
