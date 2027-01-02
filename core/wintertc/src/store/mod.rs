//! Module containing the types related to the [`JsValueStore`].
use boa_engine::bigint::RawBigInt;
use boa_engine::builtins::array_buffer::{AlignedVec, SharedArrayBuffer};
use boa_engine::builtins::error::ErrorKind;
use boa_engine::builtins::typed_array::TypedArrayKind;
use boa_engine::value::TryIntoJs;
use boa_engine::{Context, JsError, JsResult, JsString, JsValue, JsVariant, js_error};
use rustc_hash::FxHashSet;
use std::sync::{Arc, OnceLock};

mod from;
mod to;

/// Maximum nesting depth allowed while converting between a [`JsValue`] and a
/// [`JsValueStore`].
///
/// Both conversions are implemented as recursive native functions, so this limit
/// is what turns an overly deep object graph into a catchable `DataCloneError`
/// instead of a native stack overflow that aborts the process. It is kept well
/// below the native stack capacity to account for the larger frames of debug
/// builds and for the deserialization pass, which uses a different call chain.
const MAX_CLONE_DEPTH: usize = 256;

/// Convenience method to avoid copy-pasting the same message.
#[inline]
fn unsupported_type() -> JsError {
    js_error!(Error: "DataCloneError: unsupported type for structured data")
}

/// Error returned when the value is nested deeper than [`MAX_CLONE_DEPTH`].
#[inline]
fn depth_limit_exceeded() -> JsError {
    js_error!(Error: "DataCloneError: object graph is too deeply nested")
}

#[inline]
fn unsupported_transfer() -> JsError {
    js_error!(TypeError: "Found an invalid value in transferList")
}

/// A type to help store [`JsString`]. Because [`JsString`] relies on [`std::rc::Rc`],
/// it cannot be `Send`, which is a necessary contract for the Store. The [`StringStore`]
/// can be transformed from and into `JsString`, but owns its data. It is _not_ copy-on-
/// write.
#[derive(Debug, Eq, PartialEq, Hash)]
struct StringStore(Vec<u16>);

impl StringStore {
    fn to_js_string(&self) -> JsString {
        JsString::from(self.0.as_slice())
    }
}

impl From<JsString> for StringStore {
    fn from(value: JsString) -> Self {
        Self(value.to_vec())
    }
}

impl From<StringStore> for JsString {
    fn from(value: StringStore) -> Self {
        JsString::from(value.0.as_slice())
    }
}

/// The parts of an `Error` object that are kept when it is cloned.
#[derive(Debug)]
struct ErrorStore {
    /// The native error type, selected by the `name` property.
    kind: ErrorKind,

    /// The own `message` property, if any.
    message: Option<StringStore>,

    /// The stack trace, if it is available.
    stack: Option<StringStore>,

    /// The own `cause` property, if any.
    cause: Option<JsValueStore>,
}

/// Inner value for [`JsValueStore`].
#[derive(Debug)]
enum ValueStoreInner {
    /// Primitive values - `null`.
    Null,

    /// Primitive values - `undefined`.
    Undefined,

    /// Primitive values - `Boolean`.
    Boolean(bool),

    /// Primitive values - `float64`. No need to store integers separately,
    /// they'll be checked when recreating the `JsValue`.
    Float(f64),

    /// [`JsString`]s are context-free, but not `Send`. Since we want to be
    /// `Send`, we'll have to make a copy of the data.
    String(StringStore),

    /// [`boa_engine::JsBigInt`]s are context-free but not `Send`. The Raw version
    /// of it is, though.
    BigInt(RawBigInt),

    /// A dictionary of strings to values which should be reconstructed into
    /// a `JsObject`. Note: the prototype and constructor are not maintained,
    /// and during reconstruction the default `Object` prototype will be used.
    Object(Vec<(StringStore, JsValueStore)>),

    /// A `Map()` object in JavaScript.
    Map(Vec<(JsValueStore, JsValueStore)>),

    /// A `Set()` object in JavaScript. The elements are already unique at
    /// construction.
    Set(Vec<JsValueStore>),

    /// An `Array` object in JavaScript.
    Array(Vec<Option<JsValueStore>>),

    /// A `Date` object in JavaScript. Although this can be marshaled, it uses
    /// the system's datetime library to be reconstructed and may diverge.
    Date(f64),

    /// Allowed error types (see the structured clone algorithm page).
    Error(ErrorStore),

    /// Regular expression. We store the expression and its flags. Everything else
    /// is reset. These are extracted as `String`, so we don't need to use the
    /// [`StringStore`] type.
    RegExp { source: String, flags: String },

    /// Array Buffer. The `max_byte_length` is only set if the buffer is resizable.
    ArrayBuffer {
        data: AlignedVec<u8>,
        max_byte_length: Option<u64>,
    },

    /// Shared Array Buffer.
    SharedArrayBuffer(SharedArrayBuffer),

    /// Dataview.
    #[expect(unused)]
    DataView {
        buffer: JsValueStore,
        byte_length: u64,
        byte_offset: u64,
    },

    /// Typed Array, including its kind, its data and the part of the buffer it views.
    /// The `length` is in elements, and `None` if it follows the length of the buffer.
    TypedArray {
        kind: TypedArrayKind,
        buffer: JsValueStore,
        byte_offset: u64,
        length: Option<u64>,
    },
}

/// A [`JsValue`]-like structure that can rebuild its value given any [`Context`].
/// It essentially stores the value itself and its original type. During
/// reconstruction, the constructors of the new [`Context`] will be used.
///
/// This follows the rules of the [structured clone algorithm][sca], but does not
/// require a [`Context`] to copy/move, and can be [`Send`] between threads.
///
/// It is not serializable as it allows recursive values.
///
/// To transform a [`JsValue`] into a [`JsValueStore`], the application MUST
/// pass in the context of the initial value. To transform it back to a
/// [`JsValue`], the application MUST pass the context that will contain
/// all prototypes for the new types (e.g. Object).
///
/// [sca]: https://developer.mozilla.org/en-US/docs/Web/API/Web_Workers_API/Structured_clone_algorithm
#[derive(Debug, Clone)]
pub struct JsValueStore(Arc<OnceLock<ValueStoreInner>>);

impl TryIntoJs for JsValueStore {
    fn try_into_js(&self, context: &mut Context) -> JsResult<JsValue> {
        let mut seen = to::ReverseSeenMap::default();
        to::try_value_into_js(self, &mut seen, context)
    }
}

impl JsValueStore {
    /// Fill an empty store with its content. This is necessary as the content
    /// holder must be allocated before its own content is created (to allow for
    /// recursive data). Therefore, the pattern is to create an empty store,
    /// then create the sub-content, and set it on the empty store. All clones of
    /// the store will observe the new content.
    ///
    /// # Panics
    /// Panics if the store already has content.
    fn replace(&self, inner: ValueStoreInner) {
        assert!(self.0.set(inner).is_ok(), "ValueStoreInner must be empty.");
    }

    /// A still-being-constructed value.
    fn empty() -> Self {
        Self(Arc::new(OnceLock::new()))
    }

    fn new(inner: ValueStoreInner) -> Self {
        Self(Arc::new(OnceLock::from(inner)))
    }

    /// Create a context-free [`JsValue`] equivalent from an existing `JsValue` and the
    /// [`Context`] that was used to create it. The `transfer` argument allows for
    /// transferring ownership of the inner data to the context-free value instead of
    /// cloning it. By default, if a value isn't in the transfer vector, it is cloned.
    ///
    /// # Errors
    /// Any errors related to transferring or cloning a value's inner data.
    pub fn try_from_js(
        value: &JsValue,
        context: &mut Context,
        transfer: Vec<JsValue>,
    ) -> JsResult<Self> {
        let mut seen = from::SeenMap::default();
        // Verify the validity of the transfer list and make it a set.
        let transfer = transfer
            .into_iter()
            .map(|v| match v.variant() {
                JsVariant::Object(o) if from::is_transferable(&o) => Ok(o),
                _ => Err(unsupported_transfer()),
            })
            .collect::<Result<FxHashSet<_>, _>>()?;

        let v = from::try_from_js_value(value, &transfer, &mut seen, context)?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::{JsValueStore, ValueStoreInner};
    use boa_engine::context::HostHooks;
    use boa_engine::object::builtins::{JsArrayBuffer, JsUint8Array};
    use boa_engine::value::TryIntoJs;
    use boa_engine::{Context, JsError, JsNativeErrorKind, JsValue};
    use std::rc::Rc;

    #[derive(Debug)]
    struct MaxBufferSize(u64);

    impl HostHooks for MaxBufferSize {
        fn max_buffer_size(&self, _context: &mut Context) -> u64 {
            self.0
        }
    }

    fn context_with_max_buffer_size(limit: u64) -> Context {
        Context::builder()
            .host_hooks(Rc::new(MaxBufferSize(limit)))
            .build()
            .unwrap()
    }

    fn assert_max_buffer_range_error(err: &JsError, context: &mut Context) {
        let native = err
            .try_native(context)
            .expect("expected a native RangeError");
        assert_eq!(native.kind(), &JsNativeErrorKind::Range);
        assert_eq!(
            native.message(),
            "cannot allocate a buffer that exceeds the maximum buffer size"
        );
    }

    #[test]
    fn replace_is_visible_to_existing_clones() {
        let store = JsValueStore::empty();
        let alias = store.clone();

        store.replace(ValueStoreInner::Array(vec![Some(alias.clone())]));

        assert!(matches!(alias.0.get(), Some(ValueStoreInner::Array(_))));
    }

    #[test]
    #[should_panic(expected = "ValueStoreInner must be empty.")]
    fn replace_panics_on_filled_store() {
        let store = JsValueStore::new(ValueStoreInner::Null);
        store.replace(ValueStoreInner::Undefined);
    }

    #[test]
    fn array_buffer_respects_max_buffer_size() {
        let sender = &mut context_with_max_buffer_size(64);
        let receiver = &mut context_with_max_buffer_size(4);

        // Control: direct allocation over the limit fails in receiver.
        assert_max_buffer_range_error(&JsArrayBuffer::new(5, receiver).unwrap_err(), receiver);

        // Clone path: receiver rejects the over-limit buffer while sender stays intact.
        let src = JsArrayBuffer::new(8, sender).unwrap();
        src.data_mut()
            .unwrap()
            .copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        let src_val = JsValue::from(src.clone());
        let cloned = JsValueStore::try_from_js(&src_val, sender, Vec::new()).unwrap();
        assert_max_buffer_range_error(&cloned.try_into_js(receiver).unwrap_err(), receiver);
        assert_eq!(src.to_vec(), Some(vec![1, 2, 3, 4, 5, 6, 7, 8]));

        // Transfer path: receiver also rejects the over-limit transferred buffer.
        let transferred =
            JsValueStore::try_from_js(&src_val, sender, vec![src_val.clone()]).unwrap();
        assert_eq!(src.data().as_deref(), None);
        assert_max_buffer_range_error(&transferred.try_into_js(receiver).unwrap_err(), receiver);
    }

    #[test]
    fn array_buffer_boundary_and_empty_roundtrip() {
        let sender = &mut context_with_max_buffer_size(64);

        // Exact boundary succeeds and preserves all bytes.
        let receiver = &mut context_with_max_buffer_size(4);
        let src = JsArrayBuffer::new(4, sender).unwrap();
        src.data_mut().unwrap().copy_from_slice(&[1, 2, 3, 4]);
        let store = JsValueStore::try_from_js(&JsValue::from(src), sender, Vec::new()).unwrap();
        let out = store.try_into_js(receiver).unwrap();
        let out_buf = JsArrayBuffer::from_object(out.as_object().unwrap().clone()).unwrap();
        assert_eq!(out_buf.to_vec(), Some(vec![1, 2, 3, 4]));

        // Zero-length buffer succeeds even with a zero limit.
        let zero_receiver = &mut context_with_max_buffer_size(0);
        let empty = JsArrayBuffer::new(0, sender).unwrap();
        let empty_store =
            JsValueStore::try_from_js(&JsValue::from(empty), sender, Vec::new()).unwrap();
        let empty_out = empty_store.try_into_js(zero_receiver).unwrap();
        let empty_buf = JsArrayBuffer::from_object(empty_out.as_object().unwrap().clone()).unwrap();
        assert_eq!(empty_buf.to_vec(), Some(Vec::new()));
    }

    #[test]
    fn typed_array_respects_max_buffer_size() {
        let sender = &mut context_with_max_buffer_size(64);
        let receiver = &mut context_with_max_buffer_size(4);

        let backing = JsArrayBuffer::new(8, sender).unwrap();
        let view = JsUint8Array::from_array_buffer(backing, sender).unwrap();
        let store = JsValueStore::try_from_js(&JsValue::from(view), sender, Vec::new()).unwrap();
        assert_max_buffer_range_error(&store.try_into_js(receiver).unwrap_err(), receiver);
    }

    #[test]
    fn resizable_array_buffer_respects_max_buffer_size() {
        let sender = &mut context_with_max_buffer_size(64);

        // The maximum length counts, even if the current length is below the limit.
        let src = JsArrayBuffer::new(2, sender)
            .unwrap()
            .with_max_byte_length(8);
        let store = JsValueStore::try_from_js(&JsValue::from(src), sender, Vec::new()).unwrap();
        let receiver = &mut context_with_max_buffer_size(7);
        assert_max_buffer_range_error(&store.try_into_js(receiver).unwrap_err(), receiver);
        let receiver = &mut context_with_max_buffer_size(8);
        store.try_into_js(receiver).unwrap();

        // Maximum lengths that the constructor would reject are a clean error too.
        for max in [1, 1 << 53, u64::MAX] {
            let src = JsArrayBuffer::new(2, sender)
                .unwrap()
                .with_max_byte_length(max);
            let store = JsValueStore::try_from_js(&JsValue::from(src), sender, Vec::new()).unwrap();
            let err = store.try_into_js(sender).unwrap_err();
            let err = err.try_native(sender).unwrap();
            assert_eq!(err.kind(), &JsNativeErrorKind::Range);
        }
    }
}
