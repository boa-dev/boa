//! A Rust API wrapper for Boa's `MapIterator` Builtin ECMAScript Object

use crate::handles::wrapper;
use crate::{Context, JsObject, JsResult, JsValue, handles::IntoRooted, object::ErasedObjectData};

use crate::JsNativeError;

wrapper! {
    /// `JsMapIterator` provides a wrapper for Boa's implementation of the ECMAScript `MapIterator` object.
    JsMapIterator(ErasedObjectData, from_inner_unchecked);
}

impl JsMapIterator {
    /// Create a [`JsMapIterator`] from a [`JsObject`]. If object is not a `MapIterator`, throw `TypeError`
    #[inline]
    pub fn from_object(object: JsObject) -> JsResult<Self> {
        Self::checked(object).map_err(|_| {
            JsNativeError::typ()
                .with_message("object is not a MapIterator")
                .into()
        })
    }

    /// Advances the `JsMapIterator` and gets the next result in the `JsMap`
    pub fn next(&self, context: &mut Context) -> JsResult<JsValue> {
        self.raw_in(context).next(context).into_rooted(context)
    }
}
