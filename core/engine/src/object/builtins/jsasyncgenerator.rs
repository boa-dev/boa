//! A Rust API wrapper for Boa's `AsyncGenerator` Builtin ECMAScript Object

use crate::handles::{IntoRaw, IntoRooted, wrapper};
use crate::{JsPromise, JsResult, JsValue, builtins::async_generator::AsyncGenerator};

use crate::{Context, JsNativeError, JsObject};

wrapper! {
    /// `JsAsyncGenerator` provides a wrapper for Boa's implementation of the ECMAScript `AsyncGenerator` builtin object.
    JsAsyncGenerator(AsyncGenerator, from_inner_unchecked);
}

impl JsAsyncGenerator {
    /// Creates a `JsAsyncGenerator` from an async generator `JsObject`.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/AsyncGenerator
    #[inline]
    pub fn from_object(object: JsObject) -> JsResult<Self> {
        Self::checked(object).map_err(|_| {
            JsNativeError::typ()
                .with_message("object is not an AsyncGenerator object")
                .into()
        })
    }

    /// Calls `AsyncGenerator.prototype.next()`.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/AsyncGenerator/next
    pub fn next<T>(&self, value: T, context: &mut Context) -> JsResult<JsPromise>
    where
        T: Into<JsValue>,
    {
        let value: JsValue = value.into();
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .next(value, context)
            .into_rooted(context)
    }

    /// Calls `AsyncGenerator.prototype.return()`.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/AsyncGenerator/return
    pub fn r#return<T: Into<JsValue>>(
        &self,
        value: T,
        context: &mut Context,
    ) -> JsResult<JsPromise> {
        let value: JsValue = value.into();
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .r#return(value, context)
            .into_rooted(context)
    }

    /// Calls `AsyncGenerator.prototype.throw()`.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/AsyncGenerator/throw
    pub fn throw<T>(&self, value: T, context: &mut Context) -> JsResult<JsPromise>
    where
        T: Into<JsValue>,
    {
        let value: JsValue = value.into();
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .throw(value, context)
            .into_rooted(context)
    }
}
