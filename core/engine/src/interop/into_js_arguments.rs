use crate::handles::{Ref, RefMut};
use crate::value::TryFromJs;
use crate::{
    Context, JsNativeError, JsObject, JsResult, JsValue,
    object::{NativeObject, Object},
};
use std::ops::Deref;

/// Converts the next JavaScript arguments of a typed closure into a Rust
/// value.
///
/// Implemented for every [`TryFromJs`] type, which consumes one argument
/// (or reads `undefined` past the end), and for [`Ignore`], [`JsAll`],
/// [`JsThis`], [`ContextData`] and [`JsClass`].
pub trait TryFromJsArgument<'a>: Sized {
    /// Converts the value from the arguments `rest` (and `this`), returning
    /// it and the arguments left.
    ///
    /// # Errors
    ///
    /// If the conversion fails.
    fn try_from_js_argument(
        this: &'a JsValue,
        rest: &'a [JsValue],
        context: &mut Context,
    ) -> JsResult<(Self, &'a [JsValue])>;
}

impl<'a, T: TryFromJs> TryFromJsArgument<'a> for T {
    fn try_from_js_argument(
        _: &'a JsValue,
        rest: &'a [JsValue],
        context: &mut Context,
    ) -> JsResult<(Self, &'a [JsValue])> {
        match rest.split_first() {
            Some((first, rest)) => Ok((T::try_from_js(first, context)?, rest)),
            None => T::try_from_js(&JsValue::undefined(), context).map(|value| (value, rest)),
        }
    }
}

/// An argument that would be ignored in a JS function. This is equivalent of typing
/// `()` in Rust functions argument, but more explicit.
#[derive(Debug, Clone, Copy)]
pub struct Ignore;

impl<'a> TryFromJsArgument<'a> for Ignore {
    fn try_from_js_argument(
        _: &'a JsValue,
        rest: &'a [JsValue],
        _: &mut Context,
    ) -> JsResult<(Self, &'a [JsValue])> {
        Ok((Ignore, rest.get(1..).unwrap_or_default()))
    }
}

/// The remaining arguments of a typed closure. It must be the closure's last argument
/// before the `Context`, if any.
///
/// ```
/// # use boa_engine::{Context, IntoJsFunctionCopied, JsResult, JsValue, interop::JsRest};
/// # fn main() -> JsResult<()> {
/// let context = &mut Context::default();
/// let count = (|args: JsRest<'_>| args.len() as i32).into_js_function_copied(context);
/// let result = count.call(&JsValue::undefined(), &[1.into(), 2.into()], context)?;
/// assert_eq!(result, JsValue::from(2));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct JsRest<'a>(pub &'a [JsValue]);

impl<'a> JsRest<'a> {
    /// The arguments.
    #[must_use]
    pub const fn into_inner(self) -> &'a [JsValue] {
        self.0
    }

    /// The arguments, cloned into a `Vec`.
    #[must_use]
    pub fn to_vec(&self) -> Vec<JsValue> {
        self.0.to_vec()
    }

    /// An iterator over the arguments.
    pub fn iter(&self) -> std::slice::Iter<'a, JsValue> {
        self.0.iter()
    }

    /// How many arguments there are.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there are no arguments.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<'a> From<&'a [JsValue]> for JsRest<'a> {
    fn from(values: &'a [JsValue]) -> Self {
        Self(values)
    }
}

impl<'a> IntoIterator for JsRest<'a> {
    type Item = &'a JsValue;
    type IntoIter = std::slice::Iter<'a, JsValue>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// An argument that when used in a JS function will capture all
/// the arguments that can be converted to `T`. The first argument
/// that cannot be converted to `T` will stop the conversion.
///
/// For example,
/// ```
/// # use boa_engine::{Context, JsValue, IntoJsFunctionCopied};
/// # use boa_engine::interop::JsAll;
/// # let mut context = Context::default();
/// let sums = (|args: JsAll<i32>, context: &mut Context| -> i32 {
///     args.iter().sum()
/// })
/// .into_js_function_copied(&mut context);
///
/// let result = sums
///     .call(
///         &JsValue::undefined(),
///         &[
///             JsValue::from(1),
///             JsValue::from(2),
///             JsValue::from(3),
///             JsValue::from(true),
///             JsValue::from(4),
///         ],
///         &mut context,
///     )
///     .unwrap();
/// assert_eq!(result, JsValue::new(6));
/// ```
#[derive(Debug, Clone)]
pub struct JsAll<T>(pub Vec<T>);

impl<T> JsAll<T> {
    /// Consumes the `JsAll` and returns the inner list of `T`.
    #[must_use]
    pub fn into_inner(self) -> Vec<T> {
        self.0
    }

    /// Returns an iterator over the inner list of `T`.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.0.iter()
    }

    /// Returns a mutable iterator over the inner list of `T`.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.0.iter_mut()
    }

    /// Returns the length of the inner list of `T`.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns `true` if the inner list of `T` is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<'a, T: TryFromJs> TryFromJsArgument<'a> for JsAll<T> {
    fn try_from_js_argument(
        _: &'a JsValue,
        mut rest: &'a [JsValue],
        context: &mut Context,
    ) -> JsResult<(Self, &'a [JsValue])> {
        let mut values = Vec::new();
        while let Some((first, tail)) = rest.split_first() {
            let Ok(value) = first.try_js_into(context) else {
                break;
            };
            values.push(value);
            rest = tail;
        }
        Ok((JsAll(values), rest))
    }
}

/// Captures the `this` value in a JS function. Although this can be
/// specified multiple times as argument, it will always be filled
/// with clone of the same value.
#[derive(Debug, Clone)]
pub struct JsThis<T>(pub T);

impl<'a, T: TryFromJs> TryFromJsArgument<'a> for JsThis<T> {
    fn try_from_js_argument(
        this: &'a JsValue,
        rest: &'a [JsValue],
        context: &mut Context,
    ) -> JsResult<(Self, &'a [JsValue])> {
        Ok((JsThis(this.try_js_into(context)?), rest))
    }
}

impl<T> Deref for JsThis<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// The `this` of a typed closure, as an instance of the native class `T`.
#[derive(Debug, Clone)]
pub struct JsClass<T: NativeObject> {
    inner: JsObject<T>,
}

impl<T: NativeObject> JsClass<T> {
    /// The instance.
    #[must_use]
    pub fn inner(&self) -> JsObject<T> {
        self.inner.clone()
    }

    /// Borrows the instance's data. The object is pinned while the guard is
    /// alive.
    ///
    /// # Panics
    ///
    /// If the data is mutably borrowed.
    #[must_use]
    #[track_caller]
    pub fn borrow(&self) -> Ref<'_, T> {
        Ref::map(self.inner.borrow(), Object::data)
    }

    /// Mutably borrows the instance's data, running the write barrier. The
    /// object is pinned while the guard is alive.
    ///
    /// # Panics
    ///
    /// If the data is borrowed.
    #[must_use]
    #[track_caller]
    pub fn borrow_mut(&self) -> RefMut<'_, T> {
        RefMut::map(self.inner.borrow_mut(), Object::data_mut)
    }
}

impl<T: NativeObject + Clone> JsClass<T> {
    /// A clone of the instance's data.
    ///
    /// # Panics
    ///
    /// If the data is mutably borrowed.
    #[must_use]
    pub fn clone_inner(&self) -> T {
        self.borrow().clone()
    }
}

impl<'a, T: NativeObject> TryFromJsArgument<'a> for JsClass<T> {
    fn try_from_js_argument(
        this: &'a JsValue,
        rest: &'a [JsValue],
        _: &mut Context,
    ) -> JsResult<(Self, &'a [JsValue])> {
        let inner = this
            .as_object()
            .and_then(|object| object.downcast::<T>().ok())
            .ok_or_else(|| JsNativeError::typ().with_message("invalid this for class method"))?;
        Ok((Self { inner }, rest))
    }
}

/// Captures a [`ContextData`] data from the [`Context`](crate::Context) as a JS function argument,
/// based on its type.
///
/// The host defined type must implement [`Clone`], otherwise the borrow
/// checker would not be able to ensure the safety of the context while
/// making the function call. Because of this, it is recommended to use
/// types that are cheap to clone.
///
/// For example,
/// ```
/// # use boa_engine::{Context, Finalize, JsData, JsValue, Trace, IntoJsFunctionCopied};
/// # use boa_engine::interop::ContextData;
///
/// #[derive(Clone, Debug, Finalize, JsData, Trace)]
/// struct CustomHostDefinedStruct {
///     #[unsafe_ignore_trace]
///     pub counter: usize,
/// }
/// let mut context = Context::default();
/// context.insert_data(CustomHostDefinedStruct { counter: 123 });
/// let f = (|ContextData(host): ContextData<CustomHostDefinedStruct>| host.counter + 1)
///     .into_js_function_copied(&mut context);
///
/// assert_eq!(
///     f.call(&JsValue::undefined(), &[], &mut context),
///     Ok(JsValue::new(124))
/// );
/// ```
#[derive(Debug, Clone)]
pub struct ContextData<T: Clone>(pub T);

impl<'a, T: NativeObject + Clone> TryFromJsArgument<'a> for ContextData<T> {
    fn try_from_js_argument(
        _: &'a JsValue,
        rest: &'a [JsValue],
        context: &mut Context,
    ) -> JsResult<(Self, &'a [JsValue])> {
        match context.get_data::<T>() {
            Some(value) => Ok((ContextData(value.clone()), rest)),
            None => Err(JsNativeError::typ()
                .with_message("Context data not found")
                .into()),
        }
    }
}

impl<'a> IntoIterator for &JsRest<'a> {
    type Item = &'a JsValue;
    type IntoIter = std::slice::Iter<'a, JsValue>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}
