//! A Rust API wrapper for Boa's `RegExp` Builtin ECMAScript Object
use crate::{
    Context, JsExpect,
    builtins::RegExp,
    error::{
        PanicError,
        internal::{JsNativeError, JsResult},
    },
    object::{JsArray, internal::JsObject},
    value::{TryFromJs, internal::JsValue},
};

use boa_gc::{Finalize, Trace};
use std::ops::Deref;

/// `JsRegExp` provides a wrapper for Boa's implementation of the ECMAScript `RegExp` builtin object
#[derive(Debug, Clone, Trace, Finalize)]
pub(crate) struct JsRegExp {
    inner: JsObject,
}

impl JsRegExp {
    from_inner_unchecked!(JsObject);

    /// Create a new `JsRegExp` object
    pub(crate) fn new<S>(pattern: S, flags: S, context: &mut Context) -> JsResult<Self>
    where
        S: Into<JsValue>,
    {
        let regexp = RegExp::initialize(None, &pattern.into(), &flags.into(), context)?
            .as_object()
            .js_expect("RegExp::initialize must return a RegExp object")?
            .clone();

        Ok(Self { inner: regexp })
    }

    /// Create a `JsRegExp` from a regular expression `JsObject`
    #[inline]
    pub(crate) fn from_object(object: JsObject) -> Result<Self, JsObject> {
        if object.is::<RegExp>() {
            Ok(Self { inner: object })
        } else {
            Err(object)
        }
    }

    /// Returns a boolean value for whether the `d` flag is present in `JsRegExp` flags
    #[inline]
    pub(crate) fn has_indices(&self, context: &mut Context) -> JsResult<bool> {
        RegExp::get_has_indices(&self.inner.clone().into(), &[], context).and_then(|v| {
            v.as_boolean()
                .js_expect("value must be a bool")
                .map_err(Into::into)
        })
    }

    /// Returns a boolean value for whether the `g` flag is present in `JsRegExp` flags
    #[inline]
    pub(crate) fn global(&self, context: &mut Context) -> JsResult<bool> {
        RegExp::get_global(&self.inner.clone().into(), &[], context).and_then(|v| {
            v.as_boolean()
                .js_expect("value must be a bool")
                .map_err(Into::into)
        })
    }

    /// Returns a boolean value for whether the `i` flag is present in `JsRegExp` flags
    #[inline]
    pub(crate) fn ignore_case(&self, context: &mut Context) -> JsResult<bool> {
        RegExp::get_ignore_case(&self.inner.clone().into(), &[], context).and_then(|v| {
            v.as_boolean()
                .js_expect("value must be a bool")
                .map_err(Into::into)
        })
    }

    /// Returns a boolean value for whether the `m` flag is present in `JsRegExp` flags
    #[inline]
    pub(crate) fn multiline(&self, context: &mut Context) -> JsResult<bool> {
        RegExp::get_multiline(&self.inner.clone().into(), &[], context).and_then(|v| {
            v.as_boolean()
                .js_expect("value must be a bool")
                .map_err(Into::into)
        })
    }

    /// Returns a boolean value for whether the `s` flag is present in `JsRegExp` flags
    #[inline]
    pub(crate) fn dot_all(&self, context: &mut Context) -> JsResult<bool> {
        RegExp::get_dot_all(&self.inner.clone().into(), &[], context).and_then(|v| {
            v.as_boolean()
                .js_expect("value must be a bool")
                .map_err(Into::into)
        })
    }

    /// Returns a boolean value for whether the `u` flag is present in `JsRegExp` flags
    #[inline]
    pub(crate) fn unicode(&self, context: &mut Context) -> JsResult<bool> {
        RegExp::get_unicode(&self.inner.clone().into(), &[], context).and_then(|v| {
            v.as_boolean()
                .js_expect("value must be a bool")
                .map_err(Into::into)
        })
    }

    /// Returns a boolean value for whether the `y` flag is present in `JsRegExp` flags
    #[inline]
    pub(crate) fn sticky(&self, context: &mut Context) -> JsResult<bool> {
        RegExp::get_sticky(&self.inner.clone().into(), &[], context).and_then(|v| {
            v.as_boolean()
                .js_expect("value must be a bool")
                .map_err(Into::into)
        })
    }

    /// Returns the flags of `JsRegExp` as a string
    #[inline]
    pub(crate) fn flags(&self, context: &mut Context) -> JsResult<String> {
        RegExp::get_flags(&self.inner.clone().into(), &[], context).and_then(|v| {
            v.as_string()
                .js_expect("value must be string")?
                .to_std_string()
                .map_err(|e| PanicError::new(e.to_string()).into())
        })
    }

    /// Returns the source pattern of `JsRegExp` as a string
    #[inline]
    pub(crate) fn source(&self, context: &mut Context) -> JsResult<String> {
        RegExp::get_source(&self.inner.clone().into(), &[], context).and_then(|v| {
            v.as_string()
                .js_expect("value must be string")?
                .to_std_string()
                .map_err(|e| PanicError::new(e.to_string()).into())
        })
    }

    /// Executes a search for a match between `JsRegExp` and the provided string
    pub(crate) fn test<S>(&self, search_string: S, context: &mut Context) -> JsResult<bool>
    where
        S: Into<JsValue>,
    {
        RegExp::test(&self.inner.clone().into(), &[search_string.into()], context).and_then(|v| {
            v.as_boolean()
                .js_expect("value must be a bool")
                .map_err(Into::into)
        })
    }

    /// Executes a search for a match in a specified string
    ///
    /// Returns a `JsArray` containing matched value and updates the `lastIndex` property, or `None`
    pub(crate) fn exec<S>(
        &self,
        search_string: S,
        context: &mut Context,
    ) -> JsResult<Option<JsArray>>
    where
        S: Into<JsValue>,
    {
        RegExp::exec(&self.inner.clone().into(), &[search_string.into()], context).and_then(|v| {
            if v.is_null() {
                Ok(None)
            } else {
                let obj = v.to_object(context).js_expect("value must be an array")?;
                let array = JsArray::from_object(obj)
                    .ok()
                    .js_expect("from_object must not fail if value is an array object")?;
                Ok(Some(array))
            }
        })
    }

    /// Return a string representing the regular expression.
    #[inline]
    pub(crate) fn to_string(&self, context: &mut Context) -> JsResult<String> {
        RegExp::to_string(&self.inner.clone().into(), &[], context).and_then(|v| {
            v.as_string()
                .js_expect("value must be a string")?
                .to_std_string()
                .map_err(|e| PanicError::new(e.to_string()).into())
        })
    }
}

impl From<JsRegExp> for JsObject {
    #[inline]
    fn from(o: JsRegExp) -> Self {
        o.inner.clone()
    }
}

impl From<JsRegExp> for JsValue {
    #[inline]
    fn from(o: JsRegExp) -> Self {
        o.inner.clone().into()
    }
}

impl Deref for JsRegExp {
    type Target = JsObject;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl TryFromJs<JsValue> for JsRegExp {
    fn try_from_js(value: &JsValue, _context: &mut Context) -> JsResult<Self> {
        if let Some(o) = value.as_object() {
            Self::from_object(o.clone()).map_err(|_| {
                JsNativeError::typ()
                    .with_message("object is not a RegExp")
                    .into()
            })
        } else {
            Err(JsNativeError::typ()
                .with_message("value is not a RegExp object")
                .into())
        }
    }
}
