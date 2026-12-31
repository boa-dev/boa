//! A Rust API wrapper for Boa's `DataView` Builtin ECMAScript Object

use super::internal;
use crate::handles::{IntoRaw, IntoRooted, wrapper};
use crate::{Context, JsNativeError, JsObject};
use crate::{JsResult, JsValue, builtins::DataView};

use crate::object::builtins::JsArrayBuffer;

wrapper! {
    /// `JsDataView` provides a wrapper for Boa's implementation of the ECMAScript `DataView` object
    ///
    /// # Examples
    /// ```
    /// # use boa_engine::{
    /// #     object::builtins::{JsArrayBuffer, JsDataView},
    /// #     Context, JsValue, JsResult,
    /// # };
    /// # fn main() -> JsResult<()> {
    /// // Create a new context and ArrayBuffer
    /// let context = &mut Context::default();
    /// let array_buffer = JsArrayBuffer::new(4, context)?;
    ///
    /// // Create a new Dataview from pre-existing ArrayBuffer
    /// let data_view =
    ///     JsDataView::from_js_array_buffer(array_buffer, None, None, context)?;
    ///
    /// # Ok(())
    /// # }
    /// ```
    JsDataView(DataView, from_inner_unchecked);
}

impl JsDataView {
    /// Create a new `JsDataView` object from an existing `JsArrayBuffer`.
    pub fn from_js_array_buffer(
        buffer: JsArrayBuffer,
        offset: Option<u64>,
        byte_len: Option<u64>,
        context: &mut Context,
    ) -> JsResult<Self> {
        let buffer = buffer.into_raw_owned(context);
        internal::JsDataView::from_js_array_buffer(buffer, offset, byte_len, context)
            .into_rooted(context)
    }

    /// Create a new `JsDataView` object from an existing object.
    #[inline]
    pub fn from_object(object: JsObject) -> JsResult<Self> {
        Self::checked(object).map_err(|_| {
            JsNativeError::typ()
                .with_message("object is not a DataView")
                .into()
        })
    }

    /// Returns the `viewed_array_buffer` field for [`JsDataView`]
    #[inline]
    pub fn buffer(&self, context: &mut Context) -> JsResult<JsValue> {
        self.raw_in(context).buffer(context).into_rooted(context)
    }

    /// Returns the `byte_length` property of [`JsDataView`] as a u64 integer
    #[inline]
    pub fn byte_length(&self, context: &mut Context) -> JsResult<u64> {
        self.raw_in(context)
            .byte_length(context)
            .into_rooted(context)
    }

    /// Returns the `byte_offset` field property of [`JsDataView`] as a u64 integer
    #[inline]
    pub fn byte_offset(&self, context: &mut Context) -> JsResult<u64> {
        self.raw_in(context)
            .byte_offset(context)
            .into_rooted(context)
    }

    /// Returns a signed 64-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn get_big_int64(
        &self,
        byte_offset: usize,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<i64> {
        self.raw_in(context)
            .get_big_int64(byte_offset, is_little_endian, context)
            .into_rooted(context)
    }

    /// Returns an unsigned 64-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn get_big_uint64(
        &self,
        byte_offset: usize,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<u64> {
        self.raw_in(context)
            .get_big_uint64(byte_offset, is_little_endian, context)
            .into_rooted(context)
    }

    /// Returns a signed 32-bit float integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn get_float32(
        &self,
        byte_offset: usize,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<f32> {
        self.raw_in(context)
            .get_float32(byte_offset, is_little_endian, context)
            .into_rooted(context)
    }

    /// Returns a signed 64-bit float integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn get_float64(
        &self,
        byte_offset: usize,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<f64> {
        self.raw_in(context)
            .get_float64(byte_offset, is_little_endian, context)
            .into_rooted(context)
    }

    /// Returns a signed 8-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn get_int8(
        &self,
        byte_offset: usize,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<i8> {
        self.raw_in(context)
            .get_int8(byte_offset, is_little_endian, context)
            .into_rooted(context)
    }

    /// Returns a signed 16-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn get_int16(
        &self,
        byte_offset: usize,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<i16> {
        self.raw_in(context)
            .get_int16(byte_offset, is_little_endian, context)
            .into_rooted(context)
    }

    /// Returns a signed 32-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn get_int32(
        &self,
        byte_offset: usize,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<i32> {
        self.raw_in(context)
            .get_int32(byte_offset, is_little_endian, context)
            .into_rooted(context)
    }

    /// Returns an unsigned 8-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn get_uint8(
        &self,
        byte_offset: usize,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<u8> {
        self.raw_in(context)
            .get_uint8(byte_offset, is_little_endian, context)
            .into_rooted(context)
    }

    /// Returns an unsigned 16-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn get_unit16(
        &self,
        byte_offset: usize,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<u16> {
        self.raw_in(context)
            .get_unit16(byte_offset, is_little_endian, context)
            .into_rooted(context)
    }

    /// Returns an unsigned 32-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn get_uint32(
        &self,
        byte_offset: usize,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<u32> {
        self.raw_in(context)
            .get_uint32(byte_offset, is_little_endian, context)
            .into_rooted(context)
    }

    /// Sets a signed 64-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn set_big_int64(
        &self,
        byte_offset: usize,
        value: i64,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        self.raw_in(context)
            .set_big_int64(byte_offset, value, is_little_endian, context)
            .into_rooted(context)
    }

    /// Sets an unsigned 64-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn set_big_uint64(
        &self,
        byte_offset: usize,
        value: u64,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        self.raw_in(context)
            .set_big_uint64(byte_offset, value, is_little_endian, context)
            .into_rooted(context)
    }

    /// Sets a signed 32-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn set_float32(
        &self,
        byte_offset: usize,
        value: f32,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        self.raw_in(context)
            .set_float32(byte_offset, value, is_little_endian, context)
            .into_rooted(context)
    }

    /// Sets a signed 64-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn set_float64(
        &self,
        byte_offset: usize,
        value: f64,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        self.raw_in(context)
            .set_float64(byte_offset, value, is_little_endian, context)
            .into_rooted(context)
    }

    /// Sets a signed 8-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn set_int8(
        &self,
        byte_offset: usize,
        value: i8,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        self.raw_in(context)
            .set_int8(byte_offset, value, is_little_endian, context)
            .into_rooted(context)
    }

    /// Sets a signed 16-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn set_int16(
        &self,
        byte_offset: usize,
        value: i16,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        self.raw_in(context)
            .set_int16(byte_offset, value, is_little_endian, context)
            .into_rooted(context)
    }

    /// Sets a signed 32-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn set_int32(
        &self,
        byte_offset: usize,
        value: i32,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        self.raw_in(context)
            .set_int32(byte_offset, value, is_little_endian, context)
            .into_rooted(context)
    }

    /// Sets an unsigned 8-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn set_uint8(
        &self,
        byte_offset: usize,
        value: u8,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        self.raw_in(context)
            .set_uint8(byte_offset, value, is_little_endian, context)
            .into_rooted(context)
    }

    /// Sets an unsigned 16-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn set_unit16(
        &self,
        byte_offset: usize,
        value: u16,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        self.raw_in(context)
            .set_unit16(byte_offset, value, is_little_endian, context)
            .into_rooted(context)
    }

    /// Sets an unsigned 32-bit integer at the specified offset from the start of the [`JsDataView`]
    #[inline]
    pub fn set_unit32(
        &self,
        byte_offset: usize,
        value: u32,
        is_little_endian: bool,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        self.raw_in(context)
            .set_unit32(byte_offset, value, is_little_endian, context)
            .into_rooted(context)
    }
}
