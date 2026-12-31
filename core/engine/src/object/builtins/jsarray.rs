//! A Rust API wrapper for Boa's `Array` Builtin ECMAScript Object

use super::internal;
use crate::handles::{IntoRaw, wrapper};
use crate::{
    Context, JsFunction, JsResult, JsString, JsValue, handles::IntoRooted, object::ErasedObjectData,
};

use crate::{JsNativeError, JsObject};

wrapper! {
    /// `JsArray` provides a wrapper for Boa's implementation of the JavaScript `Array` object.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{Context, JsNativeError, JsObject, object::builtins::JsArray};
    /// let context = &mut Context::default();
    /// let error = JsArray::from_object(JsObject::with_null_proto(context)).unwrap_err();
    /// assert_eq!(
    ///     error.as_native().map(JsNativeError::message),
    ///     Some("object is not an Array")
    /// );
    /// ```
    JsArray(ErasedObjectData, from_inner_unchecked);
}

impl JsArray {
    /// Create a new empty array.
    ///
    /// # Errors
    ///
    /// Returns a `PanicError` if creating the array fails due to an engine bug.
    #[inline]
    pub fn new(context: &mut Context) -> JsResult<Self> {
        internal::JsArray::new(context).into_rooted(context)
    }

    /// Create an array from a `IntoIterator<Item = JsValue>` convertible object.
    pub fn from_iter<I>(elements: I, context: &mut Context) -> Self
    where
        I: IntoIterator<Item = JsValue>,
    {
        let elements: Vec<_> = elements
            .into_iter()
            .map(|element| element.raw_in(context))
            .collect();
        internal::JsArray::from_iter(elements, context).into_rooted(context)
    }

    /// Create a [`JsArray`] from a [`JsObject`], if the object is not an array throw a `TypeError`.
    ///
    /// This does not clone the fields of the array, it only does a shallow clone of the object.
    #[inline]
    pub fn from_object(object: JsObject) -> JsResult<Self> {
        Self::checked(object).map_err(|_| {
            JsNativeError::typ()
                .with_message("object is not an Array")
                .into()
        })
    }

    /// Get the length of the array.
    ///
    /// Same as `array.length` in JavaScript.
    #[inline]
    pub fn length(&self, context: &mut Context) -> JsResult<u64> {
        self.raw_in(context).length(context).into_rooted(context)
    }

    /// Check if the array is empty, i.e. the `length` is zero.
    #[inline]
    pub fn is_empty(&self, context: &mut Context) -> JsResult<bool> {
        self.raw_in(context).is_empty(context).into_rooted(context)
    }

    /// Push an element to the array.
    pub fn push<T>(&self, value: T, context: &mut Context) -> JsResult<JsValue>
    where
        T: Into<JsValue>,
    {
        let value: JsValue = value.into();
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .push(value, context)
            .into_rooted(context)
    }

    /// Pushes a slice of elements to the array.
    #[inline]
    pub fn push_items(&self, items: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        let items = items.into_raw_owned(context);
        self.raw_in(context)
            .push_items(&items, context)
            .into_rooted(context)
    }

    /// Pops an element from the array.
    #[inline]
    pub fn pop(&self, context: &mut Context) -> JsResult<JsValue> {
        self.raw_in(context).pop(context).into_rooted(context)
    }

    /// Calls `Array.prototype.at()`.
    pub fn at<T>(&self, index: T, context: &mut Context) -> JsResult<JsValue>
    where
        T: Into<i64>,
    {
        let index: i64 = index.into();
        self.raw_in(context).at(index, context).into_rooted(context)
    }

    /// Calls `Array.prototype.shift()`.
    #[inline]
    pub fn shift(&self, context: &mut Context) -> JsResult<JsValue> {
        self.raw_in(context).shift(context).into_rooted(context)
    }

    /// Calls `Array.prototype.unshift()`.
    #[inline]
    pub fn unshift(&self, items: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        let items = items.into_raw_owned(context);
        self.raw_in(context)
            .unshift(&items, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.reverse()`.
    #[inline]
    pub fn reverse(&self, context: &mut Context) -> JsResult<Self> {
        self.raw_in(context).reverse(context).into_rooted(context)
    }

    /// Calls `Array.prototype.concat()`.
    #[inline]
    pub fn concat(&self, items: &[JsValue], context: &mut Context) -> JsResult<Self> {
        let items = items.into_raw_owned(context);
        self.raw_in(context)
            .concat(&items, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.join()`.
    #[inline]
    pub fn join(&self, separator: Option<JsString>, context: &mut Context) -> JsResult<JsString> {
        self.raw_in(context)
            .join(separator, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.fill()`.
    pub fn fill<T>(
        &self,
        value: T,
        start: Option<u32>,
        end: Option<u32>,
        context: &mut Context,
    ) -> JsResult<Self>
    where
        T: Into<JsValue>,
    {
        let value: JsValue = value.into();
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .fill(value, start, end, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.indexOf()`.
    pub fn index_of<T>(
        &self,
        search_element: T,
        from_index: Option<u32>,
        context: &mut Context,
    ) -> JsResult<Option<u32>>
    where
        T: Into<JsValue>,
    {
        let search_element: JsValue = search_element.into();
        let search_element = search_element.into_raw_owned(context);
        self.raw_in(context)
            .index_of(search_element, from_index, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.lastIndexOf()`.
    pub fn last_index_of<T>(
        &self,
        search_element: T,
        from_index: Option<u32>,
        context: &mut Context,
    ) -> JsResult<Option<u32>>
    where
        T: Into<JsValue>,
    {
        let search_element: JsValue = search_element.into();
        let search_element = search_element.into_raw_owned(context);
        self.raw_in(context)
            .last_index_of(search_element, from_index, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.find()`.
    #[inline]
    pub fn find(
        &self,
        predicate: JsFunction,
        this_arg: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let predicate = predicate.into_raw_owned(context);
        let this_arg = this_arg.into_raw_owned(context);
        self.raw_in(context)
            .find(predicate, this_arg, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.filter()`.
    #[inline]
    pub fn filter(
        &self,
        callback: JsFunction,
        this_arg: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<Self> {
        let callback = callback.into_raw_owned(context);
        let this_arg = this_arg.into_raw_owned(context);
        self.raw_in(context)
            .filter(callback, this_arg, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.map()`.
    #[inline]
    pub fn map(
        &self,
        callback: JsFunction,
        this_arg: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<Self> {
        let callback = callback.into_raw_owned(context);
        let this_arg = this_arg.into_raw_owned(context);
        self.raw_in(context)
            .map(callback, this_arg, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.every()`.
    #[inline]
    pub fn every(
        &self,
        callback: JsFunction,
        this_arg: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<bool> {
        let callback = callback.into_raw_owned(context);
        let this_arg = this_arg.into_raw_owned(context);
        self.raw_in(context)
            .every(callback, this_arg, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.some()`.
    #[inline]
    pub fn some(
        &self,
        callback: JsFunction,
        this_arg: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<bool> {
        let callback = callback.into_raw_owned(context);
        let this_arg = this_arg.into_raw_owned(context);
        self.raw_in(context)
            .some(callback, this_arg, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.sort()`.
    #[inline]
    pub fn sort(&self, compare_fn: Option<JsFunction>, context: &mut Context) -> JsResult<Self> {
        let compare_fn = compare_fn.into_raw_owned(context);
        self.raw_in(context)
            .sort(compare_fn, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.slice()`.
    #[inline]
    pub fn slice(
        &self,
        start: Option<u32>,
        end: Option<u32>,
        context: &mut Context,
    ) -> JsResult<Self> {
        self.raw_in(context)
            .slice(start, end, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.values()`.
    #[inline]
    pub fn values(&self, context: &mut Context) -> JsResult<JsValue> {
        self.raw_in(context).values(context).into_rooted(context)
    }

    /// Calls `Array.prototype.splice()`.
    ///
    /// Removes and/or inserts elements from the array, returning the removed elements.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{Context, JsValue};
    /// # use boa_engine::object::builtins::JsArray;
    /// let context = &mut Context::default();
    /// let array = JsArray::from_iter([1, 2, 3].map(JsValue::from), context);
    ///
    /// // Insert elements at index 1 without removing
    /// let removed = array.splice(
    ///     1,
    ///     Some(0),
    ///     &[JsValue::from(10), JsValue::from(20)],
    ///     context,
    /// ).unwrap();
    ///
    /// assert_eq!(array.length(context).unwrap(), 5);
    /// assert_eq!(removed.length(context).unwrap(), 0);
    /// ```
    #[inline]
    pub fn splice(
        &self,
        start: u32,
        delete_count: Option<u32>,
        items: &[JsValue],
        context: &mut Context,
    ) -> JsResult<Self> {
        let items = items.into_raw_owned(context);
        self.raw_in(context)
            .splice(start, delete_count, &items, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.reduce()`.
    #[inline]
    pub fn reduce(
        &self,
        callback: JsFunction,
        initial_value: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let callback = callback.into_raw_owned(context);
        let initial_value = initial_value.into_raw_owned(context);
        self.raw_in(context)
            .reduce(callback, initial_value, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.reduceRight()`.
    #[inline]
    pub fn reduce_right(
        &self,
        callback: JsFunction,
        initial_value: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let callback = callback.into_raw_owned(context);
        let initial_value = initial_value.into_raw_owned(context);
        self.raw_in(context)
            .reduce_right(callback, initial_value, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.toReversed`.
    #[inline]
    pub fn to_reversed(&self, context: &mut Context) -> JsResult<Self> {
        self.raw_in(context)
            .to_reversed(context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.toSorted`.
    #[inline]
    pub fn to_sorted(
        &self,
        compare_fn: Option<JsFunction>,
        context: &mut Context,
    ) -> JsResult<Self> {
        let compare_fn = compare_fn.into_raw_owned(context);
        self.raw_in(context)
            .to_sorted(compare_fn, context)
            .into_rooted(context)
    }

    /// Calls `Array.prototype.with`.
    #[inline]
    pub fn with(&self, index: u64, value: JsValue, context: &mut Context) -> JsResult<Self> {
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .with(index, value, context)
            .into_rooted(context)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splice_remove() {
        let context = &mut Context::default();
        let array = JsArray::from_iter([1, 2, 3].map(JsValue::from), context);

        let removed = array.splice(1, Some(1), &[], context).unwrap();

        assert_eq!(array.length(context).unwrap(), 2);
        assert_eq!(removed.length(context).unwrap(), 1);
    }

    #[test]
    fn splice_insert() {
        let context = &mut Context::default();
        let array = JsArray::from_iter([1, 2, 3].map(JsValue::from), context);

        let removed = array
            .splice(1, Some(0), &[JsValue::from(10), JsValue::from(20)], context)
            .unwrap();

        assert_eq!(array.length(context).unwrap(), 5);
        assert_eq!(removed.length(context).unwrap(), 0);
    }

    #[test]
    fn splice_replace() {
        let context = &mut Context::default();
        let array = JsArray::from_iter([1, 2, 3].map(JsValue::from), context);

        let removed = array
            .splice(1, Some(1), &[JsValue::from(99)], context)
            .unwrap();

        assert_eq!(array.length(context).unwrap(), 3);
        assert_eq!(removed.length(context).unwrap(), 1);
    }

    #[test]
    fn splice_from_start() {
        let context = &mut Context::default();
        let array = JsArray::from_iter([1, 2, 3].map(JsValue::from), context);

        let removed = array.splice(0, Some(1), &[], context).unwrap();

        assert_eq!(array.length(context).unwrap(), 2);
        assert_eq!(removed.length(context).unwrap(), 1);
    }

    #[test]
    fn splice_empty_array() {
        let context = &mut Context::default();
        let array = JsArray::new(context).unwrap();

        let removed = array.splice(0, Some(0), &[], context).unwrap();

        assert_eq!(array.length(context).unwrap(), 0);
        assert_eq!(removed.length(context).unwrap(), 0);
    }
}
