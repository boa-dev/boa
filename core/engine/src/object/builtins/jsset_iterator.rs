//! A Rust API wrapper for Boa's `SetIterator` Builtin ECMAScript Object

use crate::handles::wrapper;
use crate::{Context, JsObject, JsResult, JsValue, handles::IntoRooted, object::ErasedObjectData};

use crate::JsNativeError;

wrapper! {
    /// `JsSetIterator` provides a wrapper for Boa's implementation of the ECMAScript `SetIterator` object
    JsSetIterator(ErasedObjectData, from_inner_unchecked);
}

impl JsSetIterator {
    /// Create a `JsSetIterator` from a `JsObject`.
    /// If object is not a `SetIterator`, throw `TypeError`.
    pub fn from_object(object: JsObject) -> JsResult<Self> {
        Self::checked(object).map_err(|_| {
            JsNativeError::typ()
                .with_message("object is not a SetIterator")
                .into()
        })
    }

    /// Advances the `JsSetIterator` and gets the next result in the `JsSet`.
    pub fn next(&self, context: &mut Context) -> JsResult<JsValue> {
        self.raw_in(context).next(context).into_rooted(context)
    }
}
