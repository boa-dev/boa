//! A Rust API wrapper for Boa's `GeneratorFunction` Builtin ECMAScript Object

use crate::handles::{IntoRaw, IntoRooted, wrapper};
use crate::{Context, JsGenerator, JsResult, JsValue, object::ErasedObjectData};

use crate::{JsNativeError, JsObject};

wrapper! {
    /// `JsGeneratorFunction` provides a wrapper for Boa's implementation of the ECMAScript `GeneratorFunction` builtin object.
    JsGeneratorFunction(ErasedObjectData, from_inner_unchecked);
}

impl JsGeneratorFunction {
    /// Creates a `JsGeneratorFunction` from a generator function `JsObject`.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/GeneratorFunction
    #[inline]
    pub fn from_object(object: JsObject) -> JsResult<Self> {
        Self::checked(object).map_err(|_| {
            JsNativeError::typ()
                .with_message("object is not a GeneratorFunction")
                .into()
        })
    }

    /// Calls the generator function and returns a new `JsGenerator` object.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/GeneratorFunction
    pub fn call(
        &self,
        this: &JsValue,
        args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsGenerator> {
        let this = this.into_raw_owned(context);
        let args = args.into_raw_owned(context);
        self.raw_in(context)
            .call(&this, &args, context)
            .into_rooted(context)
    }
}
