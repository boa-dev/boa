//! A Rust API wrapper for Boa's `Generator` Builtin ECMAScript Object

use crate::handles::{IntoRaw, IntoRooted, wrapper};
use crate::{JsResult, JsValue, object::ErasedObjectData};

use crate::{Context, JsNativeError, JsObject};

wrapper! {
    /// `JsGenerator` provides a wrapper for Boa's implementation of the ECMAScript `Generator` builtin object
    JsGenerator(ErasedObjectData, from_inner_unchecked);
}

impl JsGenerator {
    /// Creates a `JsGenerator` from a generator `JsObject`
    #[inline]
    pub fn from_object(object: JsObject) -> JsResult<Self> {
        Self::checked(object).map_err(|_| {
            JsNativeError::typ()
                .with_message("object is not a Generator")
                .into()
        })
    }

    /// Calls `Generator.prototype.next()`
    ///
    /// This method returns an object with the properties `done` and `value`
    pub fn next<T>(&self, value: T, context: &mut Context) -> JsResult<JsValue>
    where
        T: Into<JsValue>,
    {
        let value: JsValue = value.into();
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .next(value, context)
            .into_rooted(context)
    }

    /// Calls `Generator.prototype.return()`
    ///
    /// This method returns the given value and finishes the generator
    pub fn r#return<T: Into<JsValue>>(&self, value: T, context: &mut Context) -> JsResult<JsValue> {
        let value: JsValue = value.into();
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .r#return(value, context)
            .into_rooted(context)
    }

    /// Calls `Generator.prototype.throw()`
    ///
    /// This method resumes the execution of a generator by throwing an error and returning an
    /// an object with the properties `done` and `value`
    pub fn throw<T>(&self, value: T, context: &mut Context) -> JsResult<JsValue>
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
