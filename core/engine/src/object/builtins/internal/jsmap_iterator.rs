//! A Rust API wrapper for Boa's `MapIterator` Builtin ECMAScript Object
use crate::{
    Context,
    builtins::map::MapIterator,
    error::internal::{JsError, JsNativeError, JsResult},
    object::internal::JsObject,
    value::{TryFromJs, internal::JsValue},
};

use boa_gc::{Finalize, Trace};
use std::ops::Deref;

/// `JsMapIterator` provides a wrapper for Boa's implementation of the ECMAScript `MapIterator` object.
#[derive(Debug, Clone, Finalize, Trace)]
pub(crate) struct JsMapIterator {
    inner: JsObject,
}

impl JsMapIterator {
    from_inner_unchecked!(JsObject);

    #[inline]
    pub(crate) fn from_object(object: JsObject) -> Result<Self, JsObject> {
        if object.is::<MapIterator>() {
            Ok(Self { inner: object })
        } else {
            Err(object)
        }
    }

    /// Advances the `JsMapIterator` and gets the next result in the `JsMap`
    pub(crate) fn next(&self, context: &mut Context) -> JsResult<JsValue> {
        MapIterator::next(&self.inner.clone().into(), &[], context)
    }
}

impl From<JsMapIterator> for JsObject {
    #[inline]
    fn from(o: JsMapIterator) -> Self {
        o.inner.clone()
    }
}

impl From<JsMapIterator> for JsValue {
    #[inline]
    fn from(o: JsMapIterator) -> Self {
        o.inner.clone().into()
    }
}

impl Deref for JsMapIterator {
    type Target = JsObject;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

pub(super) fn not_a_map_iterator(_: JsObject) -> JsError {
    JsNativeError::typ()
        .with_message("object is not a MapIterator")
        .into()
}

impl TryFromJs<JsValue> for JsMapIterator {
    fn try_from_js(value: &JsValue, _context: &mut Context) -> JsResult<Self> {
        if let Some(o) = value.as_object() {
            Self::from_object(o.clone()).map_err(not_a_map_iterator)
        } else {
            Err(JsNativeError::typ()
                .with_message("value is not a MapIterator object")
                .into())
        }
    }
}
