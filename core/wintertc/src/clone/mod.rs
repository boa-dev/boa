//! Module containing all types and functions to implement `structuredClone`.
//!
//! See <https://developer.mozilla.org/en-US/docs/Web/API/Window/structuredClone>.
#![allow(clippy::needless_pass_by_value)]

use boa_engine::realm::Realm;
use boa_engine::value::TryFromJs;
use boa_engine::{Context, JsResult, JsValue, boa_module};

/// Options used by `structuredClone`. This is currently unused.
#[derive(Debug, Clone, TryFromJs)]
pub struct StructuredCloneOptions {
    transfer: Option<Vec<JsValue>>,
}

/// JavaScript module containing the `structuredClone` types and functions.
#[boa_module]
pub mod js_module {
    use super::StructuredCloneOptions;
    use crate::store::JsValueStore;
    use boa_engine::value::TryIntoJs;
    use boa_engine::{Context, JsResult, JsValue};

    /// The [`structuredClone()`][mdn] method of the Window interface creates a
    /// deep clone of a given value using the [structured clone algorithm][sca].
    ///
    /// # Errors
    /// Will return an error if the context cannot create objects or copy bytes, or
    /// if any unhandled case by the structured clone algorithm.
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/API/Window/structuredClone
    /// [sca]: https://developer.mozilla.org/en-US/docs/Web/API/Web_Workers_API/Structured_clone_algorithm
    pub fn structured_clone(
        value: JsValue,
        options: Option<StructuredCloneOptions>,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let v = JsValueStore::try_from_js(
            &value,
            context,
            options.and_then(|o| o.transfer).unwrap_or_default(),
        )?;
        v.try_into_js(context)
    }
}

/// Register the `structuredClone` function in the global context.
///
/// # Errors
/// Return an error if the function is already registered.
pub fn register(realm: Option<Realm>, context: &mut Context) -> JsResult<()> {
    js_module::boa_register(realm, context)
}

#[cfg(test)]
mod tests {
    use boa_engine::{Context, JsValue, Source};
    use std::path::Path;

    fn eval_with_clone(src: &str) -> (Context, boa_engine::JsResult<JsValue>) {
        let mut context = Context::default();
        super::register(None, &mut context).unwrap();
        let res = context.eval(Source::from_bytes(src));
        (context, res)
    }

    fn eval_with_clone_path(src: &str, path: &str) -> (Context, boa_engine::JsResult<JsValue>) {
        let mut context = Context::default();
        super::register(None, &mut context).unwrap();
        let res = context.eval(Source::from_bytes(src).with_path(Path::new(path)));
        (context, res)
    }

    #[test]
    fn structured_clone_error_preserves_internal_stack() {
        let (_ctx, res) = eval_with_clone(
            r#"
            function fail() {
                return new Error("boom");
            }
            const original = fail();
            const clone = structuredClone(original);
            if (Object.prototype.hasOwnProperty.call(clone, "stack")) {
                throw new Error("clone should not have own stack property");
            }
            if (clone.stack !== original.stack) {
                throw new Error("clone.stack mismatch");
            }
            "#,
        );
        res.expect("clone should preserve internal stack without own property");
    }

    #[test]
    fn structured_clone_error_ignores_stack_getter() {
        let (_ctx, res) = eval_with_clone(
            r#"
            function fail() {
                return new Error("boom");
            }
            const original = fail();
            const expectedStack = original.stack;
            const originalDesc = Object.getOwnPropertyDescriptor(Error.prototype, "stack");

            let protoGetterCalled = false;
            Object.defineProperty(Error.prototype, "stack", {
                get() {
                    protoGetterCalled = true;
                    throw new Error("prototype getter should not run");
                },
                configurable: true,
            });
            const clone = structuredClone(original);
            Object.defineProperty(Error.prototype, "stack", originalDesc);

            if (protoGetterCalled) {
                throw new Error("prototype stack getter was invoked");
            }
            if (Object.prototype.hasOwnProperty.call(clone, "stack")) {
                throw new Error("clone should not have own stack property");
            }
            if (clone.stack !== expectedStack) {
                throw new Error("clone.stack mismatch after restoring descriptor");
            }

            // Also cover an own overridden stack getter on the error instance itself.
            const withOwnGetter = fail();
            const expectedOwnStack = withOwnGetter.stack;
            let ownGetterCalled = false;
            Object.defineProperty(withOwnGetter, "stack", {
                get() {
                    ownGetterCalled = true;
                    throw new Error("own getter should not run");
                },
                configurable: true,
            });
            const clonedOwn = structuredClone(withOwnGetter);
            if (ownGetterCalled) {
                throw new Error("own stack getter was invoked");
            }
            if (Object.prototype.hasOwnProperty.call(clonedOwn, "stack")) {
                throw new Error("clonedOwn should not have own stack property");
            }
            if (clonedOwn.stack !== expectedOwnStack) {
                throw new Error("clonedOwn.stack mismatch");
            }
            "#,
        );
        res.expect("structuredClone should not invoke JS stack getter");
    }

    #[test]
    fn structured_clone_uncaught_error_reports_script_location() {
        let (_ctx1, original_res) = eval_with_clone_path(
            r#"
            function fail() {
                return new TypeError("boom");
            }
            const original = fail();
            throw original;
            "#,
            "repro.js",
        );
        let original_err = original_res
            .expect_err("uncaught original should error")
            .to_string();

        let (_ctx2, clone_res) = eval_with_clone_path(
            r#"
            function fail() {
                return new TypeError("boom");
            }
            const original = fail();
            const clone = structuredClone(original);
            throw clone;
            "#,
            "repro.js",
        );
        let clone_err = clone_res
            .expect_err("uncaught clone should error")
            .to_string();

        assert_eq!(clone_err, original_err);
        assert!(
            clone_err.contains("repro.js:3:"),
            "expected line 3 in repro.js, got: {clone_err}"
        );
        assert!(
            !clone_err.contains("native"),
            "uncaught cloned error should not report native location, got: {clone_err}"
        );
    }

    #[test]
    fn structured_clone_error_preserves_cause_and_cycle() {
        let (_ctx, res) = eval_with_clone(
            r#"
            function inner() {
                return new RangeError("inner", { cause: { code: 42 } });
            }
            const leaf = inner();
            const cyclic = new Error("outer");
            cyclic.cause = cyclic;

            const clonedLeaf = structuredClone(leaf);
            if (clonedLeaf.message !== "inner" || clonedLeaf.cause.code !== 42) {
                throw new Error("leaf cause/message mismatch");
            }
            if (Object.prototype.hasOwnProperty.call(clonedLeaf, "stack")) {
                throw new Error("clonedLeaf should not have own stack");
            }
            if (clonedLeaf.stack !== leaf.stack) {
                throw new Error("clonedLeaf stack mismatch");
            }

            const clonedCyclic = structuredClone(cyclic);
            if (clonedCyclic.cause !== clonedCyclic) {
                throw new Error("cyclic cause not preserved");
            }
            if (Object.prototype.hasOwnProperty.call(clonedCyclic, "stack")) {
                throw new Error("clonedCyclic should not have own stack");
            }
            if (clonedCyclic.stack !== cyclic.stack) {
                throw new Error("clonedCyclic stack mismatch");
            }
            "#,
        );
        res.expect("cause and cyclic cause should clone with internal stack");
    }
}
