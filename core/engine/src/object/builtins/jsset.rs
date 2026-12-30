//! A Rust API wrapper for the `Set` Builtin ECMAScript Object

use super::internal;
use crate::handles::restore_error;
use crate::handles::{IntoRaw, wrapper};
use crate::{
    Context, JsFunction, JsObject, JsResult, JsValue, builtins::set::Set, handles::IntoRooted,
};

use crate::object::builtins::JsSetIterator;

wrapper! {
    /// `JsSet` provides a wrapper for Boa's implementation of the ECMAScript `Set` object.
    JsSet(Set, from_inner_unchecked) with_raw;
}

impl JsSet {
    /// Create a new empty set.
    ///
    /// Doesn't matches JavaScript `new Set()` as it doesn't takes an iterator
    /// similar to Rust initialization.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     object::builtins::JsSet,
    /// #     Context,
    /// # };
    /// let context = &mut Context::default();
    /// let set = JsSet::new(context);
    ///
    /// assert_eq!(set.size(), 0);
    /// ```
    #[inline]
    pub fn new(context: &mut Context) -> Self {
        internal::JsSet::new(context).into_rooted(context)
    }

    /// Returns the size of the `Set` as an integer.
    ///
    /// Same as JavaScript's `set.size`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     object::builtins::JsSet,
    /// #     Context, JsResult,
    /// # };
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let set = JsSet::new(context);
    ///
    /// assert_eq!(set.size(), 0);
    ///
    /// set.add(1, context)?;
    /// set.add(2, context)?;
    ///
    /// assert_eq!(set.size(), 2);
    ///
    /// // Adding a duplicate element does not increase size
    ///
    /// set.add(1, context)?;
    /// assert_eq!(set.size(), 2);
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    #[inline]
    pub fn size(&self) -> usize {
        self.raw().size()
    }

    /// Appends value to the Set object.
    /// Returns the Set object with added value.
    ///
    /// Same as JavaScript's `set.add(value)`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     object::builtins::JsSet,
    /// #     Context, JsResult,
    /// # };
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let set = JsSet::new(context);
    ///
    /// set.add(1, context)?;
    /// set.add(2, context)?;
    ///
    /// assert_eq!(set.size(), 2);
    /// assert!(set.has(1));
    /// assert!(set.has(2));
    /// # Ok(())
    /// # }
    /// ```
    pub fn add<T>(&self, value: T, context: &mut Context) -> JsResult<JsValue>
    where
        T: Into<JsValue>,
    {
        let value: JsValue = value.into();
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .add(value, context)
            .into_rooted(context)
    }

    /// Adds slice as a single element.
    /// Returns the Set object with added slice.
    ///
    /// Same as JavaScript's `set.add(["one", "two", "three"])`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     object::builtins::JsSet,
    /// #     Context, JsResult, JsValue,
    /// # };
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let set = JsSet::new(context);
    ///
    /// // Adds the first item in the argument slice; extra arguments are ignored
    /// set.add_items(&[JsValue::new(1), JsValue::new(2)], context)?;
    ///
    /// assert_eq!(set.size(), 1);
    /// assert!(set.has(1));
    /// assert!(!set.has(2));
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn add_items(&self, items: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        let items = items.into_raw_owned(context);
        self.raw_in(context)
            .add_items(&items, context)
            .into_rooted(context)
    }

    /// Removes all elements from the Set object.
    ///
    /// Same as JavaScript's `set.clear()`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     object::builtins::JsSet,
    /// #     Context, JsResult,
    /// # };
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let set = JsSet::new(context);
    ///
    /// set.add(1, context)?;
    /// set.add(2, context)?;
    /// assert_eq!(set.size(), 2);
    ///
    /// set.clear();
    ///
    /// assert_eq!(set.size(), 0);
    /// assert!(!set.has(1));
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn clear(&self) {
        self.raw().clear();
    }

    /// Removes the element associated to the value.
    /// Returns a boolean asserting whether an element was
    /// successfully removed or not.
    ///
    /// Same as JavaScript's `set.delete(value)`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     object::builtins::JsSet,
    /// #     Context, JsResult,
    /// # };
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let set = JsSet::new(context);
    ///
    /// set.add(1, context)?;
    /// assert_eq!(set.size(), 1);
    ///
    /// assert!(set.delete(1));
    /// assert_eq!(set.size(), 0);
    ///
    /// // Deleting an element that does not exist returns false
    /// assert!(!set.delete(1));
    /// # Ok(())
    /// # }
    /// ```
    pub fn delete<T>(&self, value: T) -> bool
    where
        T: Into<JsValue>,
    {
        self.raw().delete(value.into().raw())
    }

    /// Returns a boolean asserting whether an element is present
    /// with the given value in the Set object or not.
    ///
    /// Same as JavaScript's `set.has(value)`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     object::builtins::JsSet,
    /// #     Context, JsResult,
    /// # };
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let set = JsSet::new(context);
    ///
    /// assert!(!set.has(1));
    ///
    /// set.add(1, context)?;
    /// assert!(set.has(1));
    /// assert!(!set.has(2));
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn has<T>(&self, value: T) -> bool
    where
        T: Into<JsValue>,
    {
        self.raw().has(value.into().raw())
    }

    /// Returns a new iterator object that yields the values
    /// for each element in the Set object in insertion order.
    ///
    /// Same as JavaScript's `set.values()`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     object::builtins::JsSet,
    /// #     Context, JsResult, js_string,
    /// # };
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let set = JsSet::new(context);
    /// set.add(1, context)?;
    ///
    /// let iterator = set.values(context)?;
    /// let first = iterator.next(context)?;
    /// let first_obj = first.as_object().unwrap();
    ///
    /// assert_eq!(first_obj.get(js_string!("value"), context)?, 1.into());
    /// assert_eq!(first_obj.get(js_string!("done"), context)?, false.into());
    ///
    /// let second = iterator.next(context)?;
    /// let second_obj = second.as_object().unwrap();
    /// assert_eq!(second_obj.get(js_string!("done"), context)?, true.into());
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn values(&self, context: &mut Context) -> JsResult<JsSetIterator> {
        self.raw_in(context).values(context).into_rooted(context)
    }

    /// Alias for `Set.prototype.values()`
    /// Returns a new iterator object that yields the values
    /// for each element in the Set object in insertion order.
    ///
    /// Same as JavaScript's `set.keys()`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     object::builtins::JsSet,
    /// #     Context, JsResult, js_string,
    /// # };
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let set = JsSet::new(context);
    /// set.add(10, context)?;
    ///
    /// let iterator = set.keys(context)?;
    /// let first = iterator.next(context)?;
    /// let first_obj = first.as_object().unwrap();
    ///
    /// assert_eq!(first_obj.get(js_string!("value"), context)?, 10.into());
    /// assert_eq!(first_obj.get(js_string!("done"), context)?, false.into());
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn keys(&self, context: &mut Context) -> JsResult<JsSetIterator> {
        self.raw_in(context).keys(context).into_rooted(context)
    }

    /// Calls callbackFn once for each value present in the Set object,
    /// in insertion order.
    /// Returns `Undefined`.
    ///
    /// Same as JavaScript's `set.forEach(values)`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     object::builtins::JsSet,
    /// #     Context, JsResult, JsValue, Source,
    /// # };
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let set = JsSet::new(context);
    /// set.add(1, context)?;
    /// set.add(2, context)?;
    ///
    /// let callback = context
    ///     .eval(Source::from_bytes(b"(val) => { globalThis.last = val; }"))?
    ///     .as_function()
    ///     .unwrap();
    ///
    /// set.for_each(callback, JsValue::undefined(), context)?;
    ///
    /// assert_eq!(
    ///     context.eval(Source::from_bytes(b"globalThis.last"))?,
    ///     JsValue::new(2)
    /// );
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn for_each(
        &self,
        callback: JsFunction,
        this_arg: JsValue,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let callback = callback.into_raw_owned(context);
        let this_arg = this_arg.into_raw_owned(context);
        self.raw_in(context)
            .for_each(callback, this_arg, context)
            .into_rooted(context)
    }

    /// Executes the provided callback function for each value within the [`JsSet`].
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     object::builtins::JsSet,
    /// #     Context, JsResult,
    /// # };
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let set = JsSet::new(context);
    /// set.add(10, context)?;
    /// set.add(20, context)?;
    ///
    /// let mut sum = 0;
    /// set.for_each_native(|value| {
    ///     sum += value.as_i32().unwrap_or_default();
    ///     Ok(())
    /// })?;
    ///
    /// assert_eq!(sum, 30);
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn for_each_native<F>(&self, mut f: F) -> JsResult<()>
    where
        F: FnMut(JsValue) -> JsResult<()>,
    {
        let anchor = self.0.anchor();
        // `f` can run JS through a context it captures, and the set's unrooted handle is read again after each call: pin the set.
        let _pin = anchor.as_handle().pin();
        let mut failure = None;
        let result = self.raw().for_each_native(|value| {
            f(JsValue::reached_from(anchor, &value)).map_err(|err| {
                let raw = err.raw();
                failure = Some(err);
                raw
            })
        });
        result.map_err(|err| restore_error(err, failure))
    }

    /// Utility: Creates `JsSet` from `JsObject`, otherwise returns the original object as an `Err`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     object::{builtins::JsSet, JsObject},
    /// #     Context,
    /// # };
    /// let context = &mut Context::default();
    ///
    /// // Converting a valid JsSet to a JsObject and back succeeds
    /// let set = JsSet::new(context);
    /// let obj: JsObject = set.into();
    /// assert!(JsSet::from_object(obj).is_ok());
    ///
    /// // Converting an ordinary object without set data returns Err
    /// let ordinary = JsObject::with_null_proto(context);
    /// assert!(JsSet::from_object(ordinary).is_err());
    /// ```
    #[inline]
    pub fn from_object(object: JsObject) -> Result<Self, JsObject> {
        Self::checked(object)
    }

    /// Utility: Creates a `JsSet` from a `<IntoIterator<Item = JsValue>` convertible object.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     object::builtins::JsSet,
    /// #     Context, JsValue,
    /// # };
    /// let context = &mut Context::default();
    /// let set = JsSet::from_iter([JsValue::new(1), JsValue::new(2), JsValue::new(1)], context);
    ///
    /// assert_eq!(set.size(), 2);
    /// assert!(set.has(1));
    /// assert!(set.has(2));
    /// ```
    pub fn from_iter<I>(elements: I, context: &mut Context) -> Self
    where
        I: IntoIterator<Item = JsValue>,
    {
        let elements: Vec<_> = elements
            .into_iter()
            .map(|element| element.raw_in(context))
            .collect();
        internal::JsSet::from_iter(elements, context).into_rooted(context)
    }
}
