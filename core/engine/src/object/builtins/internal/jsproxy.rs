//! A Rust API wrapper for the `Proxy` Builtin ECMAScript Object
use crate::{
    Context,
    builtins::Proxy,
    error::internal::{JsNativeError, JsResult},
    object::internal::JsObject,
    value::{TryFromJs, internal::JsValue},
};
use boa_gc::{Finalize, Trace};

/// `JsProxy` provides a wrapper for Boa's implementation of the ECMAScript `Proxy` object
///
/// This is a wrapper type for the [`Proxy`][proxy] API that allows customizing
/// essential behaviour for an object, like [property accesses][get] or the
/// [`delete`][delete] operator.
///
/// The only way to construct this type is to use the [`JsProxyBuilder`] type; also
/// accessible from [`JsProxy::builder`].
///
/// [get]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Proxy/Proxy/get
/// [delete]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Proxy/Proxy/deleteProperty
/// [proxy]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Proxy
#[derive(Debug, Clone, Trace, Finalize)]
pub(crate) struct JsProxy {
    inner: JsObject,
}

impl JsProxy {
    from_inner_unchecked!(JsObject);

    #[inline]
    pub(crate) fn from_object(object: JsObject) -> Result<Self, JsObject> {
        if object.is::<Proxy>() {
            Ok(Self { inner: object })
        } else {
            Err(object)
        }
    }
}

impl From<JsProxy> for JsObject {
    #[inline]
    fn from(o: JsProxy) -> Self {
        o.inner.clone()
    }
}

impl From<JsProxy> for JsValue {
    #[inline]
    fn from(o: JsProxy) -> Self {
        o.inner.clone().into()
    }
}

impl std::ops::Deref for JsProxy {
    type Target = JsObject;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl TryFromJs<JsValue> for JsProxy {
    fn try_from_js(value: &JsValue, _context: &mut Context) -> JsResult<Self> {
        if let Some(o) = value.as_object() {
            Self::from_object(o.clone()).map_err(|_| {
                JsNativeError::typ()
                    .with_message("object is not a Proxy")
                    .into()
            })
        } else {
            Err(JsNativeError::typ()
                .with_message("value is not a Proxy object")
                .into())
        }
    }
}
