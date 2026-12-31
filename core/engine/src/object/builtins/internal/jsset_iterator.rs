//! A Rust API wrapper for Boa's `SetIterator` Builtin ECMAScript Object
use std::ops::Deref;

use boa_gc::{Finalize, Trace};

use crate::{
    Context,
    builtins::set::SetIterator,
    error::internal::{JsError, JsNativeError, JsResult},
    object::internal::JsObject,
    value::{TryFromJs, internal::JsValue},
};

/// `JsSetIterator` provides a wrapper for Boa's implementation of the ECMAScript `SetIterator` object
#[derive(Debug, Clone, Finalize, Trace)]
pub(crate) struct JsSetIterator {
    inner: JsObject,
}

impl JsSetIterator {
    from_inner_unchecked!(JsObject);

    pub(crate) fn from_object(object: JsObject) -> Result<Self, JsObject> {
        if object.is::<SetIterator>() {
            Ok(Self { inner: object })
        } else {
            Err(object)
        }
    }
    /// Advances the `JsSetIterator` and gets the next result in the `JsSet`.
    pub(crate) fn next(&self, context: &mut Context) -> JsResult<JsValue> {
        SetIterator::next(&self.inner.clone().into(), &[JsValue::null()], context)
    }
}

impl From<JsSetIterator> for JsObject {
    #[inline]
    fn from(o: JsSetIterator) -> Self {
        o.inner.clone()
    }
}

impl From<JsSetIterator> for JsValue {
    #[inline]
    fn from(o: JsSetIterator) -> Self {
        o.inner.clone().into()
    }
}

impl Deref for JsSetIterator {
    type Target = JsObject;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

pub(super) fn not_a_set_iterator(_: JsObject) -> JsError {
    JsNativeError::typ()
        .with_message("object is not a SetIterator")
        .into()
}

impl TryFromJs<JsValue> for JsSetIterator {
    fn try_from_js(value: &JsValue, _context: &mut Context) -> JsResult<Self> {
        if let Some(o) = value.as_object() {
            Self::from_object(o.clone()).map_err(not_a_set_iterator)
        } else {
            Err(JsNativeError::typ()
                .with_message("value is not a SetIterator object")
                .into())
        }
    }
}
