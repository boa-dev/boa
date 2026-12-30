//! Rust API wrappers for the `TypedArray` Builtin ECMAScript Objects

use super::internal;
use crate::handles::{IntoRaw, wrapper};
use crate::{
    Context, JsArrayBuffer, JsError, JsFunction, JsNativeError, JsObject, JsResult,
    JsSharedArrayBuffer, JsString, JsValue, builtins::typed_array::TypedArrayKind,
    handles::IntoRooted, object::ErasedObjectData,
};

use crate::builtins::typed_array::TypedArray;

wrapper! {
    /// `JsTypedArray` provides a wrapper for Boa's implementation of the ECMAScript `TypedArray`
    /// builtin object.
    JsTypedArray(ErasedObjectData, from_inner_unchecked);
}

impl JsTypedArray {
    /// Create a [`JsTypedArray`] from a [`JsObject`], if the object is not a typed array throw a
    /// `TypeError`.
    ///
    /// This does not clone the fields of the typed array, it only does a shallow clone of the
    /// object.
    #[inline]
    pub fn from_object(object: JsObject) -> JsResult<Self> {
        Self::checked(object).map_err(|_| {
            JsNativeError::typ()
                .with_message("object is not a TypedArray")
                .into()
        })
    }

    /// Return the kind of typed array this is. This can be used in conjunction with
    /// [`js_typed_array_from_kind`] to create a typed array of the same kind.
    #[must_use]
    #[inline]
    pub fn kind(&self) -> Option<TypedArrayKind> {
        self.downcast_ref::<TypedArray>().map(|array| array.kind())
    }

    /// Get the length of the array.
    ///
    /// Same as `array.length` in JavaScript.
    ///
    /// # Errors
    ///
    /// Returns an error if the length value is not a number.
    #[inline]
    pub fn length(&self, context: &mut Context) -> JsResult<usize> {
        self.raw_in(context).length(context).into_rooted(context)
    }

    /// Check if the array is empty, i.e. the `length` is zero.
    #[inline]
    pub fn is_empty(&self, context: &mut Context) -> JsResult<bool> {
        self.raw_in(context).is_empty(context).into_rooted(context)
    }

    /// Calls `TypedArray.prototype.at()`.
    pub fn at<T>(&self, index: T, context: &mut Context) -> JsResult<JsValue>
    where
        T: Into<i64>,
    {
        let index: i64 = index.into();
        self.raw_in(context).at(index, context).into_rooted(context)
    }

    /// Returns the `ArrayBuffer` referenced by this typed array at construction time.
    ///
    /// Calls `TypedArray.prototype.buffer()`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{js_string, JsResult, object::{builtins::{JsUint8Array, JsArrayBuffer}}, property::{PropertyKey}, JsValue, Context};
    /// # fn main() -> JsResult<()> {
    ///
    /// let context = &mut Context::default();
    /// let array_buffer8 = JsArrayBuffer::new(8, context)?;
    /// let array = JsUint8Array::from_array_buffer(array_buffer8, context)?;
    /// assert_eq!(
    ///     array.buffer(context)?.as_object().unwrap().get(PropertyKey::String(js_string!("byteLength")), context).unwrap(),
    ///     JsValue::new(8)
    /// );
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn buffer(&self, context: &mut Context) -> JsResult<JsValue> {
        self.raw_in(context).buffer(context).into_rooted(context)
    }

    /// Returns `TypedArray.prototype.byteLength`.
    ///
    /// # Errors
    ///
    /// Returns an error if the byteLength value is not a number.
    #[inline]
    pub fn byte_length(&self, context: &mut Context) -> JsResult<usize> {
        self.raw_in(context)
            .byte_length(context)
            .into_rooted(context)
    }

    /// Returns `TypedArray.prototype.byteOffset`.
    ///
    /// # Errors
    ///
    /// Returns an error if the byteOffset value is not a number.
    #[inline]
    pub fn byte_offset(&self, context: &mut Context) -> JsResult<usize> {
        self.raw_in(context)
            .byte_offset(context)
            .into_rooted(context)
    }

    /// Function that created the instance object. It is the hidden `TypedArray` constructor function,
    /// but each typed array subclass also defines its own constructor property.
    ///
    /// Returns `TypedArray.prototype.constructor`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{JsResult, object::{builtins::JsUint8Array}, JsNativeError, Context};
    /// # fn main() -> JsResult<()> {
    ///
    /// let context = &mut Context::default();
    /// let array = JsUint8Array::from_iter(vec![1, 2, 3, 4, 5], context)?;
    /// assert_eq!(
    ///     Err(JsNativeError::typ()
    ///         .with_message("the TypedArray constructor should never be called directly")
    ///         .into()),
    ///     array.constructor(context)
    /// );
    ///
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn constructor(&self, context: &mut Context) -> JsResult<JsValue> {
        self.raw_in(context)
            .constructor(context)
            .into_rooted(context)
    }

    /// Shallow copies part of this typed array to another location in the same typed
    /// array and returns this typed array without modifying its length.
    ///
    /// Returns `TypedArray.prototype.copyWithin()`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{JsResult, JsValue, object::{builtins::{JsUint8Array}}, Context};
    /// # fn main() -> JsResult<()> {
    ///
    /// let context = &mut Context::default();
    /// let array = JsUint8Array::from_iter(vec![1u8, 2u8, 3u8, 4u8, 5u8, 6u8, 7u8, 8u8], context)?;
    /// array.copy_within(3, 1, Some(3), context)?;
    /// assert_eq!(array.get(0, context)?, JsValue::new(1.0));
    /// assert_eq!(array.get(1, context)?, JsValue::new(2.0));
    /// assert_eq!(array.get(2, context)?, JsValue::new(3.0));
    /// assert_eq!(array.get(3, context)?, JsValue::new(2.0));
    /// assert_eq!(array.get(4, context)?, JsValue::new(3.0));
    /// assert_eq!(array.get(5, context)?, JsValue::new(6.0));
    /// assert_eq!(array.get(6, context)?, JsValue::new(7.0));
    /// assert_eq!(array.get(7, context)?, JsValue::new(8.0));
    ///
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn copy_within<T>(
        &self,
        target: T,
        start: u64,
        end: Option<u64>,
        context: &mut Context,
    ) -> JsResult<Self>
    where
        T: Into<JsValue>,
    {
        let target: JsValue = target.into();
        let target = target.into_raw_owned(context);
        self.raw_in(context)
            .copy_within(target, start, end, context)
            .into_rooted(context)
    }

    /// Calls `TypedArray.prototype.fill()`.
    pub fn fill<T>(
        &self,
        value: T,
        start: Option<usize>,
        end: Option<usize>,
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

    /// Calls `TypedArray.prototype.every()`.
    pub fn every(
        &self,
        predicate: JsFunction,
        this_arg: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<bool> {
        let predicate = predicate.into_raw_owned(context);
        let this_arg = this_arg.into_raw_owned(context);
        self.raw_in(context)
            .every(predicate, this_arg, context)
            .into_rooted(context)
    }

    /// Calls `TypedArray.prototype.some()`.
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

    /// Calls `TypedArray.prototype.sort()`.
    #[inline]
    pub fn sort(&self, compare_fn: Option<JsFunction>, context: &mut Context) -> JsResult<Self> {
        let compare_fn = compare_fn.into_raw_owned(context);
        self.raw_in(context)
            .sort(compare_fn, context)
            .into_rooted(context)
    }

    /// Returns a new typed array on the same `ArrayBuffer` store and with the same element
    /// types as for this typed array.
    /// The begin offset is inclusive and the end offset is exclusive.
    ///
    /// Calls `TypedArray.prototype.subarray()`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{JsResult, object::{builtins::JsUint8Array}, JsValue, Context};
    /// # fn main() -> JsResult<()> {
    ///
    /// let context = &mut Context::default();
    /// let array = JsUint8Array::from_iter(vec![1u8, 2u8, 3u8, 4u8, 5u8, 6u8, 7u8, 8u8], context)?;
    /// let subarray2_6 = array.subarray(2, 6, context)?;
    /// assert_eq!(subarray2_6.length(context)?, 4);
    /// assert_eq!(subarray2_6.get(0, context)?, JsValue::new(3.0));
    /// assert_eq!(subarray2_6.get(1, context)?, JsValue::new(4.0));
    /// assert_eq!(subarray2_6.get(2, context)?, JsValue::new(5.0));
    /// assert_eq!(subarray2_6.get(3, context)?, JsValue::new(6.0));
    /// let subarray4_6 = array.subarray(-4, 6, context)?;
    /// assert_eq!(subarray4_6.length(context)?, 2);
    /// assert_eq!(subarray4_6.get(0, context)?, JsValue::new(5.0));
    /// assert_eq!(subarray4_6.get(1, context)?, JsValue::new(6.0));
    ///
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn subarray(&self, begin: i64, end: i64, context: &mut Context) -> JsResult<Self> {
        self.raw_in(context)
            .subarray(begin, end, context)
            .into_rooted(context)
    }

    /// Calls `TypedArray.prototype.toLocaleString()`
    #[inline]
    pub fn to_locale_string(
        &self,
        reserved1: Option<JsValue>,
        reserved2: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let reserved1 = reserved1.into_raw_owned(context);
        let reserved2 = reserved2.into_raw_owned(context);
        self.raw_in(context)
            .to_locale_string(reserved1, reserved2, context)
            .into_rooted(context)
    }

    /// Calls `TypedArray.prototype.filter()`.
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

    /// Calls `TypedArray.prototype.map()`.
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

    /// Calls `TypedArray.prototype.reduce()`.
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

    /// Calls `TypedArray.prototype.reduceRight()`.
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

    /// Calls `TypedArray.prototype.reverse()`.
    #[inline]
    pub fn reverse(&self, context: &mut Context) -> JsResult<Self> {
        self.raw_in(context).reverse(context).into_rooted(context)
    }

    /// Stores multiple values in the typed array, reading input values from a specified array.
    ///
    /// Returns `TypedArray.prototype.set()`.
    ///
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{JsResult, object::{builtins::{JsUint8Array, JsArray, JsArrayBuffer}}, JsValue, Context};
    /// # fn main() -> JsResult<()> {
    ///
    /// let context = &mut Context::default();
    /// let array_buffer8 = JsArrayBuffer::new(8, context)?;
    /// let initialized8_array = JsUint8Array::from_array_buffer(array_buffer8, context)?;
    /// initialized8_array.set_values(
    ///   JsArray::from_iter(vec![JsValue::new(1), JsValue::new(2)], context).into(),
    ///   Some(3),
    ///   context,
    /// )?;
    /// assert_eq!(initialized8_array.get(0, context)?, JsValue::new(0));
    /// assert_eq!(initialized8_array.get(1, context)?, JsValue::new(0));
    /// assert_eq!(initialized8_array.get(2, context)?, JsValue::new(0));
    /// assert_eq!(initialized8_array.get(3, context)?, JsValue::new(1.0));
    /// assert_eq!(initialized8_array.get(4, context)?, JsValue::new(2.0));
    /// assert_eq!(initialized8_array.get(5, context)?, JsValue::new(0));
    /// assert_eq!(initialized8_array.get(6, context)?, JsValue::new(0));
    /// assert_eq!(initialized8_array.get(7, context)?, JsValue::new(0));
    /// assert_eq!(initialized8_array.get(8, context)?, JsValue::undefined());
    ///
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn set_values(
        &self,
        source: JsValue,
        offset: Option<u64>,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let source = source.into_raw_owned(context);
        self.raw_in(context)
            .set_values(source, offset, context)
            .into_rooted(context)
    }

    /// Calls `TypedArray.prototype.slice()`.
    #[inline]
    pub fn slice(
        &self,
        start: Option<usize>,
        end: Option<usize>,
        context: &mut Context,
    ) -> JsResult<Self> {
        self.raw_in(context)
            .slice(start, end, context)
            .into_rooted(context)
    }

    /// Calls `TypedArray.prototype.find()`.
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

    /// Returns the index of the first element in an array that satisfies the
    /// provided testing function.
    /// If no elements satisfy the testing function, `JsResult::Ok(None)` is returned.
    ///
    /// Calls `TypedArray.prototype.findIndex()`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{JsResult, object::{builtins::JsUint8Array, FunctionObjectBuilder}, NativeFunction, JsValue, Context};
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let data: Vec<u8> = (0..=255).collect();
    /// let array = JsUint8Array::from_iter(data, context)?;
    ///
    /// let greater_than_10_predicate = FunctionObjectBuilder::new(
    ///     &context.realm(),
    ///     NativeFunction::from_fn_ptr(|_this, args, _context| {
    ///         let element = args
    ///             .first()
    ///             .cloned()
    ///             .unwrap_or_default()
    ///             .as_number()
    ///             .expect("error at number conversion");
    ///         Ok(JsValue::from(element > 10.0))
    ///     }),
    /// )
    /// .build(context);
    /// assert_eq!(
    ///     array.find_index(greater_than_10_predicate, None, context),
    ///     Ok(Some(11))
    /// );
    ///
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn find_index(
        &self,
        predicate: JsFunction,
        this_arg: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<Option<u64>> {
        let predicate = predicate.into_raw_owned(context);
        let this_arg = this_arg.into_raw_owned(context);
        self.raw_in(context)
            .find_index(predicate, this_arg, context)
            .into_rooted(context)
    }

    /// Iterates the typed array in reverse order and returns the value of
    /// the first element that satisfies the provided testing function.
    /// If no elements satisfy the testing function, `JsResult::Ok(None)` is returned.
    ///
    /// Calls `TypedArray.prototype.findLast()`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{JsResult, object::{builtins::JsUint8Array, FunctionObjectBuilder}, NativeFunction, JsValue, Context};
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let data: Vec<u8> = (0..=255).collect();
    /// let array = JsUint8Array::from_iter(data, context)?;
    ///
    /// let lower_than_200_predicate = FunctionObjectBuilder::new(
    ///     &context.realm(),
    ///     NativeFunction::from_fn_ptr(|_this, args, _context| {
    ///         let element = args
    ///             .first()
    ///             .cloned()
    ///             .unwrap_or_default()
    ///             .as_number()
    ///             .expect("error at number conversion");
    ///         Ok(JsValue::from(element < 200.0))
    ///     }),
    /// )
    /// .build(context);
    /// assert_eq!(
    ///     array.find_last(lower_than_200_predicate.clone(), None, context),
    ///     Ok(JsValue::new(199))
    /// );
    ///
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn find_last(
        &self,
        predicate: JsFunction,
        this_arg: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let predicate = predicate.into_raw_owned(context);
        let this_arg = this_arg.into_raw_owned(context);
        self.raw_in(context)
            .find_last(predicate, this_arg, context)
            .into_rooted(context)
    }

    /// Iterates the typed array in reverse order and returns the index of
    /// the first element that satisfies the provided testing function.
    /// If no elements satisfy the testing function, `JsResult::OK(None)` is returned.
    ///
    /// Calls `TypedArray.prototype.findLastIndex()`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{JsResult, object::{builtins::JsUint8Array, FunctionObjectBuilder}, NativeFunction, JsValue, Context};
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let data: Vec<u8> = (0..=255).collect();
    /// let array = JsUint8Array::from_iter(data, context)?;
    ///
    /// let lower_than_200_predicate = FunctionObjectBuilder::new(
    ///     &context.realm(),
    ///     NativeFunction::from_fn_ptr(|_this, args, _context| {
    ///         let element = args
    ///             .first()
    ///             .cloned()
    ///             .unwrap_or_default()
    ///             .as_number()
    ///             .expect("error at number conversion");
    ///         Ok(JsValue::from(element < 200.0))
    ///     }),
    /// )
    /// .build(context);
    /// assert_eq!(
    ///     array.find_last(lower_than_200_predicate.clone(), None, context),
    ///     Ok(JsValue::new(199))
    /// );
    ///
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn find_last_index(
        &self,
        predicate: JsFunction,
        this_arg: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<Option<u64>> {
        let predicate = predicate.into_raw_owned(context);
        let this_arg = this_arg.into_raw_owned(context);
        self.raw_in(context)
            .find_last_index(predicate, this_arg, context)
            .into_rooted(context)
    }

    /// Executes a provided function once for each typed array element.
    ///
    /// Calls `TypedArray.prototype.forEach()`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     Context, Finalize, JsObject, JsResult, JsValue, NativeFunction, Trace, Traced, js_string,
    /// #     object::{FunctionObjectBuilder, builtins::JsUint8Array},
    /// # };
    /// #[derive(Trace, Finalize)]
    /// struct Captures {
    ///     sum: Traced<JsObject>,
    /// }
    ///
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let array = JsUint8Array::from_iter(vec![1, 2, 3, 4, 5], context)?;
    /// let sum = JsObject::with_null_proto(context);
    /// sum.set(js_string!("n"), 0, true, context)?;
    ///
    /// let js_function = FunctionObjectBuilder::new(
    ///     &context.realm(),
    ///     NativeFunction::from_copy_closure_with_captures(
    ///         context,
    ///         |_, args, captures, inner_context| {
    ///             let element = args
    ///                 .first()
    ///                 .cloned()
    ///                 .unwrap_or_default()
    ///                 .to_uint8(inner_context)
    ///                 .expect("error at number conversion");
    ///             let sum = captures.sum.root(inner_context);
    ///             let n = sum.get(js_string!("n"), inner_context)?.to_u32(inner_context)?;
    ///             sum.set(js_string!("n"), n + u32::from(element), true, inner_context)?;
    ///             Ok(JsValue::undefined())
    ///         },
    ///         Captures { sum: Traced::new(&sum, context) },
    ///     ),
    /// )
    /// .build(context);
    ///
    /// array.for_each(js_function, None, context)?;
    /// assert_eq!(sum.get(js_string!("n"), context)?, 15.into());
    ///
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn for_each(
        &self,
        callback: JsFunction,
        this_arg: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let callback = callback.into_raw_owned(context);
        let this_arg = this_arg.into_raw_owned(context);
        self.raw_in(context)
            .for_each(callback, this_arg, context)
            .into_rooted(context)
    }

    /// Determines whether a typed array includes a certain value among its entries,
    /// returning true or false as appropriate.
    ///
    /// Calls `TypedArray.prototype.includes()`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{JsResult, object::{builtins::JsUint8Array}, JsValue, Context};
    /// # fn main() -> JsResult<()> {
    ///
    /// let context = &mut Context::default();
    /// let data: Vec<u8> = (0..=255).collect();
    /// let array = JsUint8Array::from_iter(data, context)?;
    ///
    /// assert_eq!(array.includes(JsValue::new(2), None, context), Ok(true));
    /// let empty_array = JsUint8Array::from_iter(vec![], context)?;
    /// assert_eq!(
    ///     empty_array.includes(JsValue::new(2), None, context),
    ///     Ok(false)
    /// );
    ///
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn includes<T>(
        &self,
        search_element: T,
        from_index: Option<u64>,
        context: &mut Context,
    ) -> JsResult<bool>
    where
        T: Into<JsValue>,
    {
        let search_element: JsValue = search_element.into();
        let search_element = search_element.into_raw_owned(context);
        self.raw_in(context)
            .includes(search_element, from_index, context)
            .into_rooted(context)
    }

    /// Calls `TypedArray.prototype.indexOf()`.
    pub fn index_of<T>(
        &self,
        search_element: T,
        from_index: Option<usize>,
        context: &mut Context,
    ) -> JsResult<Option<usize>>
    where
        T: Into<JsValue>,
    {
        let search_element: JsValue = search_element.into();
        let search_element = search_element.into_raw_owned(context);
        self.raw_in(context)
            .index_of(search_element, from_index, context)
            .into_rooted(context)
    }

    /// Calls `TypedArray.prototype.lastIndexOf()`.
    pub fn last_index_of<T>(
        &self,
        search_element: T,
        from_index: Option<usize>,
        context: &mut Context,
    ) -> JsResult<Option<usize>>
    where
        T: Into<JsValue>,
    {
        let search_element: JsValue = search_element.into();
        let search_element = search_element.into_raw_owned(context);
        self.raw_in(context)
            .last_index_of(search_element, from_index, context)
            .into_rooted(context)
    }

    /// Calls `TypedArray.prototype.join()`.
    #[inline]
    pub fn join(&self, separator: Option<JsString>, context: &mut Context) -> JsResult<JsString> {
        self.raw_in(context)
            .join(separator, context)
            .into_rooted(context)
    }

    /// Calls `TypedArray.prototype.toReversed ( )`.
    #[inline]
    pub fn to_reversed(&self, context: &mut Context) -> JsResult<Self> {
        self.raw_in(context)
            .to_reversed(context)
            .into_rooted(context)
    }

    /// Calls `TypedArray.prototype.toSorted ( comparefn )`.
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

    /// Calls `TypedArray.prototype.with ( index, value )`.
    #[inline]
    pub fn with(&self, index: u64, value: JsValue, context: &mut Context) -> JsResult<Self> {
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .with(index, value, context)
            .into_rooted(context)
    }

    /// Calls `TypedArray.prototype.entries()`.
    #[inline]
    pub fn entries(&self, context: &mut Context) -> JsResult<JsValue> {
        self.raw_in(context).entries(context).into_rooted(context)
    }

    /// Calls `TypedArray.prototype.keys()`.
    #[inline]
    pub fn keys(&self, context: &mut Context) -> JsResult<JsValue> {
        self.raw_in(context).keys(context).into_rooted(context)
    }

    /// Calls `TypedArray.prototype.values()`.
    #[inline]
    pub fn values(&self, context: &mut Context) -> JsResult<JsValue> {
        self.raw_in(context).values(context).into_rooted(context)
    }

    /// Calls `TypedArray.prototype[@@iterator]()`.
    #[inline]
    pub fn iterator(&self, context: &mut Context) -> JsResult<JsValue> {
        self.raw_in(context).iterator(context).into_rooted(context)
    }

    /// Calls `TypedArray.prototype.toString()`.
    #[inline]
    pub fn to_string(&self, context: &mut Context) -> JsResult<JsString> {
        self.raw_in(context).to_string(context).into_rooted(context)
    }

    /// It is a getter that returns the same string as the typed array constructor's name.
    /// It returns `Ok(JsValue::Undefined)` if the this value is not one of the typed array subclasses.
    ///
    /// Returns `TypedArray.prototype.toStringTag()`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{JsResult, js_string, object::{builtins::{JsUint8Array}}, Context};
    /// # fn main() -> JsResult<()> {
    ///
    /// let context = &mut Context::default();
    /// let array = JsUint8Array::from_iter(vec![1u8, 2u8, 3u8, 4u8, 5u8, 6u8, 7u8, 8u8], context)?;
    /// let tag = array.to_string_tag(context)?.to_string(context)?;
    /// assert_eq!(tag, js_string!("Uint8Array"));
    ///
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn to_string_tag(&self, context: &mut Context) -> JsResult<JsValue> {
        self.raw_in(context)
            .to_string_tag(context)
            .into_rooted(context)
    }
}

impl JsUint8Array {
    /// Copies the viewed byte range of this `Uint8Array` into a new `Vec<u8>`.
    ///
    /// Works with both `ArrayBuffer` and `SharedArrayBuffer` backing storage. The buffer must not be
    /// detached; otherwise a `TypeError` is returned.
    ///
    /// # Example
    ///
    /// ```
    /// # use boa_engine::{Context, JsResult, object::builtins::JsUint8Array};
    /// # fn main() -> JsResult<()> {
    ///
    /// let context = &mut Context::default();
    /// let data: Vec<u8> = (0..=255).collect();
    /// let array = JsUint8Array::from_iter(data.clone(), context)?;
    /// let bytes = array.to_vec(context)?;
    /// assert_eq!(bytes, data);
    ///
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    pub fn to_vec(&self, context: &mut Context) -> JsResult<Vec<u8>> {
        internal::JsUint8Array::from_inner_unchecked(self.0.raw_in(context))
            .to_vec(context)
            .into_rooted(context)
    }
}

macro_rules! typed_array {
    ($raw:ident, $element:ty, $value_to_elem:ident, $js:literal) => {
        #[doc = concat!("A rooted `", $js, "` object.")]
        ///
        /// A rooted handle: it keeps its object alive and follows it when
        /// compaction moves it. `Eq` and `Hash` use the object's identity.
        #[derive(Clone, PartialEq, Eq, Hash)]
        pub struct $raw(JsTypedArray);

        impl $raw {
            #[doc = concat!("Wraps `object` if it is a `", $js, "`, keeping its root.")]
            ///
            /// # Errors
            ///
            /// If the object is not of this kind.
            pub fn from_object(object: JsObject) -> JsResult<Self> {
                match internal::$raw::from_object(object.raw()) {
                    Ok(_) => Ok(Self(JsTypedArray(object))),
                    Err(_) => Err(JsError::from_native(
                        JsNativeError::typ().with_message("object is not a TypedArray"),
                    )),
                }
            }

            /// Creates the typed array over `array_buffer`.
            pub fn from_array_buffer(
                array_buffer: JsArrayBuffer,
                context: &mut Context,
            ) -> JsResult<Self> {
                let array_buffer = array_buffer.into_raw_owned(context);
                internal::$raw::from_array_buffer(array_buffer, context).into_rooted(context)
            }

            /// Creates the typed array over `buffer`.
            pub fn from_shared_array_buffer(
                buffer: JsSharedArrayBuffer,
                context: &mut Context,
            ) -> JsResult<Self> {
                let buffer = buffer.into_raw_owned(context);
                internal::$raw::from_shared_array_buffer(buffer, context).into_rooted(context)
            }

            /// Creates the typed array from the elements, which hold no handle.
            pub fn from_iter<I: IntoIterator<Item = $element>>(
                elements: I,
                context: &mut Context,
            ) -> JsResult<Self> {
                internal::$raw::from_iter(elements, context).into_rooted(context)
            }

            /// Iterates over the elements, stopping at the first that cannot be
            /// read.
            pub fn iter<'a>(
                &'a self,
                context: &'a mut Context,
            ) -> impl Iterator<Item = $element> + 'a {
                let length = self.length(context).unwrap_or(0);
                let mut index = 0;
                std::iter::from_fn(move || {
                    if index < length {
                        let value = self.get(index, context).ok()?;
                        index += 1;
                        value.raw_in(context).$value_to_elem(context).ok()
                    } else {
                        None
                    }
                })
            }
        }

        impl std::fmt::Debug for $raw {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_tuple(stringify!($raw)).field(&self.0).finish()
            }
        }

        impl std::ops::Deref for $raw {
            type Target = JsTypedArray;

            #[inline]
            fn deref(&self) -> &JsTypedArray {
                &self.0
            }
        }

        impl AsRef<JsObject> for $raw {
            #[inline]
            fn as_ref(&self) -> &JsObject {
                &self.0.0
            }
        }

        impl From<$raw> for JsObject {
            #[inline]
            fn from(o: $raw) -> Self {
                o.0.0
            }
        }

        impl From<$raw> for JsValue {
            #[inline]
            fn from(o: $raw) -> Self {
                o.0.0.into()
            }
        }

        impl TryFrom<JsObject> for $raw {
            /// The object, when it is not of this kind.
            type Error = JsObject;

            fn try_from(object: JsObject) -> Result<Self, JsObject> {
                if internal::$raw::from_object(object.raw()).is_ok() {
                    Ok(Self(JsTypedArray(object)))
                } else {
                    Err(object)
                }
            }
        }

        impl IntoRooted for internal::$raw {
            type Rooted = $raw;

            #[inline]
            fn into_rooted(self, context: &Context) -> $raw {
                let typed: &internal::JsTypedArray = &self;
                $raw(typed.clone().into_rooted(context))
            }
        }

        impl crate::handles::TryFromJs<JsValue> for $raw {
            fn try_from_js(value: &JsValue, context: &mut Context) -> JsResult<Self> {
                let raw = value.raw_in(context);
                <internal::$raw as crate::handles::TryFromJs<
                                                            crate::value::internal::JsValue,
                                                        >>::try_from_js(&raw, context)
                                                        .map(|raw| raw.into_rooted(context))
                                                        .map_err(|err| err.into_rooted(context))
            }
        }

        impl crate::handles::TryIntoJs<JsValue> for $raw {
            fn try_into_js(&self, _: &mut Context) -> JsResult<JsValue> {
                Ok(self.clone().into())
            }
        }
    };
}

typed_array!(JsUint8Array, u8, to_uint8, "Uint8Array");

typed_array!(JsUint8ClampedArray, u8, to_uint8_clamp, "Uint8ClampedArray");

typed_array!(JsInt8Array, i8, to_int8, "Int8Array");

typed_array!(JsUint16Array, u16, to_uint16, "Uint16Array");

typed_array!(JsInt16Array, i16, to_int16, "Int16Array");

typed_array!(JsUint32Array, u32, to_u32, "Uint32Array");

typed_array!(JsInt32Array, i32, to_i32, "Int32Array");

#[cfg(feature = "float16")]
typed_array!(JsFloat16Array, float16::f16, to_f16, "Float16Array");

typed_array!(JsBigInt64Array, i64, to_big_int64, "BigInt64Array");

typed_array!(JsBigUint64Array, u64, to_big_uint64, "BigUint64Array");

typed_array!(JsFloat32Array, f32, to_f32, "Float32Array");

typed_array!(JsFloat64Array, f64, to_number, "Float64Array");

/// Creates a typed array of `kind` over `inner`.
///
/// # Errors
///
/// If creating the typed array fails.
pub fn js_typed_array_from_kind(
    kind: TypedArrayKind,
    inner: JsArrayBuffer,
    context: &mut Context,
) -> JsResult<JsValue> {
    let inner = inner.into_raw_owned(context);
    internal::internal_typed_array_from_kind(kind, inner, context).into_rooted(context)
}
