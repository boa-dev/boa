//! A Rust API wrapper for the `WeakMap` Builtin ECMAScript Object

use super::internal;
use crate::handles::{IntoRaw, wrapper};
use crate::{Context, JsObject, JsResult, JsValue, handles::IntoRooted, object::ErasedObjectData};

wrapper! {
    /// `JsWeakMap` provides a wrapper for Boa's implementation of the ECMAScript `WeakMap` object.
    JsWeakMap(ErasedObjectData, from_inner_unchecked);
}

impl JsWeakMap {
    /// Creates a new empty `WeakMap`.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/WeakMap
    #[inline]
    pub fn new(context: &mut Context) -> Self {
        internal::JsWeakMap::new(context).into_rooted(context)
    }

    /// Returns the value associated with the specified key in the `WeakMap`,
    /// or `undefined` if the key is not present.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/get
    #[inline]
    pub fn get(&self, key: &JsObject, context: &mut Context) -> JsResult<JsValue> {
        let key = key.into_raw_owned(context);
        self.raw_in(context).get(&key, context).into_rooted(context)
    }

    /// Inserts a key-value pair into the `WeakMap`.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/set
    #[inline]
    pub fn set(&self, key: &JsObject, value: JsValue, context: &mut Context) -> JsResult<JsValue> {
        let key = key.into_raw_owned(context);
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .set(&key, value, context)
            .into_rooted(context)
    }

    /// Returns `true` if the specified key exists in the `WeakMap`.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/has
    #[inline]
    pub fn has(&self, key: &JsObject, context: &mut Context) -> JsResult<bool> {
        let key = key.into_raw_owned(context);
        self.raw_in(context).has(&key, context).into_rooted(context)
    }

    /// Removes the element associated with the specified key.
    /// Returns `true` if the element existed, `false` otherwise.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/delete
    #[inline]
    pub fn delete(&self, key: &JsObject, context: &mut Context) -> JsResult<bool> {
        let key = key.into_raw_owned(context);
        self.raw_in(context)
            .delete(&key, context)
            .into_rooted(context)
    }

    /// Returns the value associated with the key if it exists; otherwise inserts
    /// the provided default value and returns it.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/getOrInsert
    #[inline]
    pub fn get_or_insert(
        &self,
        key: &JsObject,
        default: JsValue,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let key = key.into_raw_owned(context);
        let default = default.into_raw_owned(context);
        self.raw_in(context)
            .get_or_insert(&key, default, context)
            .into_rooted(context)
    }

    /// Returns the value associated with the key if it exists; otherwise calls
    /// the provided callback with the key, inserts the result, and returns it.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/getOrInsertComputed
    #[inline]
    pub fn get_or_insert_computed(
        &self,
        key: &JsObject,
        callback: JsValue,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let key = key.into_raw_owned(context);
        let callback = callback.into_raw_owned(context);
        self.raw_in(context)
            .get_or_insert_computed(&key, callback, context)
            .into_rooted(context)
    }

    /// Creates a `JsWeakMap` from a `JsObject`, or returns the original object as `Err`
    /// if it is not a `WeakMap`.
    #[inline]
    pub fn from_object(object: JsObject) -> Result<Self, JsObject> {
        Self::checked(object)
    }
}
