//! A Rust API wrapper for the `WeakSet` Builtin ECMAScript Object

use super::internal;
use crate::handles::{IntoRaw, wrapper};
use crate::{Context, JsObject, JsResult, handles::IntoRooted, object::ErasedObjectData};

wrapper! {
    /// `JsWeakSet` provides a wrapper for Boa's implementation of the ECMAScript `WeakSet` object.
    JsWeakSet(ErasedObjectData, from_inner_unchecked);
}

impl JsWeakSet {
    /// Creates a new empty `WeakSet`.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakSet/WeakSet
    #[inline]
    pub fn new(context: &mut Context) -> Self {
        internal::JsWeakSet::new(context).into_rooted(context)
    }

    /// Adds the given object to the `WeakSet`.
    /// Returns the `JsWeakSet` itself.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakSet/add
    #[inline]
    pub fn add(&self, value: &JsObject, context: &mut Context) -> JsResult<Self> {
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .add(&value, context)
            .into_rooted(context)
    }

    /// Removes the given object from the `WeakSet`.
    /// Returns `true` if the element existed, `false` otherwise.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakSet/delete
    #[inline]
    pub fn delete(&self, value: &JsObject, context: &mut Context) -> JsResult<bool> {
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .delete(&value, context)
            .into_rooted(context)
    }

    /// Returns `true` if the given object exists in the `WeakSet`.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakSet/has
    #[inline]
    pub fn has(&self, value: &JsObject, context: &mut Context) -> JsResult<bool> {
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .has(&value, context)
            .into_rooted(context)
    }

    /// Creates a `JsWeakSet` from a `JsObject`, or returns the original object as `Err`
    /// if it is not a `WeakSet`.
    #[inline]
    pub fn from_object(object: JsObject) -> Result<Self, JsObject> {
        Self::checked(object)
    }
}
