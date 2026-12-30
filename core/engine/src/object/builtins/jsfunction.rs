//! A Rust API wrapper for Boa's `Function` Builtin ECMAScript Object

use crate::handles::wrapper;
use crate::{Context, JsResult, JsValue, handles::TryFromJs, object::ErasedObjectData, value};
use smallvec::SmallVec;
use std::{fmt, marker::PhantomData};

use crate::JsObject;

use crate::TryIntoJsResult;

/// A trait for converting a tuple of Rust values into a vector of `JsValue`,
/// to be used as arguments for a JavaScript function.
pub trait TryIntoJsArguments {
    /// Converts the values.
    ///
    /// # Errors
    ///
    /// If a conversion fails.
    fn into_js_args(self, context: &mut Context) -> JsResult<Vec<JsValue>>;
}

impl TryIntoJsArguments for () {
    fn into_js_args(self, _: &mut Context) -> JsResult<Vec<JsValue>> {
        Ok(Vec::new())
    }
}

macro_rules! impl_try_into_js_args {
    ($($n: ident: $t: ident),*) => {
        impl<$($t),*> TryIntoJsArguments for ($($t,)*) where $($t: TryIntoJsResult),* {
            fn into_js_args(self, context: &mut Context) -> JsResult<Vec<JsValue>> {
                let ($($n,)*) = self;
                Ok(vec![$($n.try_into_js_result(context)?),*])
            }
        }
    };
}

impl_try_into_js_args!(a: A);
impl_try_into_js_args!(a: A, b: B);
impl_try_into_js_args!(a: A, b: B, c: C);
impl_try_into_js_args!(a: A, b: B, c: C, d: D);
impl_try_into_js_args!(a: A, b: B, c: C, d: D, e: E);

/// A JavaScript `Function` rust object, typed. This adds types to
/// a JavaScript exported function, allowing for type checking and
/// type conversion in Rust. Those types must convert to a [`JsValue`]
/// but will not be verified at runtime (since JavaScript doesn't
/// actually have strong typing).
///
/// To create this type, use the [`JsFunction::typed`] method.
pub struct TypedJsFunction<A, R> {
    inner: JsFunction,
    _args: PhantomData<A>,
    _ret: PhantomData<R>,
}

impl<A: TryIntoJsArguments, R: TryFromJs> TypedJsFunction<A, R> {
    /// Transforms this typed function back into a regular `JsFunction`.
    #[must_use]
    pub fn into_inner(self) -> JsFunction {
        self.inner
    }

    /// Get the inner `JsFunction` without consuming this object.
    #[must_use]
    pub fn as_js_function(&self) -> &JsFunction {
        &self.inner
    }

    /// Call the function with the given arguments.
    #[inline]
    #[cfg_attr(feature = "native-backtrace", track_caller)]
    pub fn call(&self, context: &mut Context, args: A) -> JsResult<R> {
        self.call_with_this(&JsValue::undefined(), context, args)
    }

    /// Call the function with the given argument and `this`.
    #[inline]
    #[cfg_attr(feature = "native-backtrace", track_caller)]
    pub fn call_with_this(&self, this: &JsValue, context: &mut Context, args: A) -> JsResult<R> {
        let arguments = args.into_js_args(context)?;
        let function = self.inner.raw_in(context);
        let arguments: SmallVec<[value::internal::JsValue; 8]> =
            arguments.iter().map(|arg| arg.raw_in(context)).collect();
        let result = function
            .call(&this.raw_in(context), &arguments, context)
            .map_err(|err| err.root(context))?
            .root(context);
        R::try_from_js(&result, context)
    }
}

impl<A: TryIntoJsArguments, R: TryFromJs> TryFromJs for TypedJsFunction<A, R> {
    fn try_from_js(value: &JsValue, context: &mut Context) -> JsResult<Self> {
        JsFunction::try_from_js(value, context).map(JsFunction::typed)
    }
}

impl<A: TryIntoJsArguments, R: TryFromJs> From<TypedJsFunction<A, R>> for JsFunction {
    #[inline]
    fn from(o: TypedJsFunction<A, R>) -> Self {
        o.inner
    }
}

wrapper! {
    /// JavaScript `Function` rust object.
    JsFunction(ErasedObjectData, from_object_unchecked);
}

impl JsFunction {
    /// Creates a [`JsFunction`] from a [`JsObject`], or returns `None` if the object is not a function.
    ///
    /// This does not clone the fields of the function, it only does a shallow clone of the object.
    #[must_use]
    #[inline]
    pub fn from_object(object: JsObject) -> Option<Self> {
        Self::checked(object).ok()
    }

    /// Creates a `TypedJsFunction` from a `JsFunction`.
    #[must_use]
    #[inline]
    pub fn typed<A: TryIntoJsArguments, R: TryFromJs>(self) -> TypedJsFunction<A, R> {
        TypedJsFunction {
            inner: self,
            _args: PhantomData,
            _ret: PhantomData,
        }
    }
}

impl<A: TryIntoJsArguments, R: TryFromJs> Clone for TypedJsFunction<A, R> {
    fn clone(&self) -> Self {
        self.inner.clone().typed()
    }
}

impl<A: TryIntoJsArguments, R: TryFromJs> fmt::Debug for TypedJsFunction<A, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TypedJsFunction")
            .field("inner", &self.inner)
            .finish()
    }
}

impl<A: TryIntoJsArguments, R: TryFromJs> From<TypedJsFunction<A, R>> for JsValue {
    #[inline]
    fn from(o: TypedJsFunction<A, R>) -> Self {
        o.inner.into()
    }
}
