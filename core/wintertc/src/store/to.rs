//! All methods for deserializing a [`JsValueStore`] into a [`JsValue`].
use crate::store::{
    ErrorStore, JsValueStore, MAX_CLONE_DEPTH, StringStore, ValueStoreInner, depth_limit_exceeded,
    unsupported_type,
};
use boa_engine::builtins::array_buffer::SharedArrayBuffer;
use boa_engine::builtins::error::{Error, ErrorKind};
use boa_engine::builtins::typed_array::TypedArrayKind;
use boa_engine::object::builtins::{
    JsArray, JsArrayBuffer, JsDataView, JsDate, JsMap, JsRegExp, JsSet, JsSharedArrayBuffer,
    js_typed_array_view_from_kind,
};
use boa_engine::property::CompletePropertyDescriptor;
use boa_engine::{Context, JsBigInt, JsObject, JsResult, JsString, JsValue, js_string};
use rustc_hash::FxHashMap;

/// A Map of already reconstructed objects, keyed by the address of their
/// stored value. It also tracks the recursion depth of the walk.
#[derive(Default)]
pub(super) struct ReverseSeenMap {
    values: FxHashMap<usize, JsObject>,
    depth: usize,
}

impl ReverseSeenMap {
    fn get(&self, object: &JsValueStore) -> Option<JsObject> {
        let addr = std::ptr::from_ref(object.0.as_ref()).addr();
        self.values.get(&addr).cloned()
    }

    fn insert(&mut self, original: &JsValueStore, object: JsObject) {
        let addr = std::ptr::from_ref(original.0.as_ref()).addr();
        self.values.insert(addr, object);
    }
}

fn try_fields_into_js_object(
    store: &JsValueStore,
    fields: &Vec<(StringStore, JsValueStore)>,
    seen: &mut ReverseSeenMap,
    context: &mut Context,
) -> JsResult<JsValue> {
    let dolly = JsObject::with_object_proto(context.intrinsics());
    seen.insert(store, dolly.clone());

    for (k, v) in fields {
        let k = k.to_js_string();
        let value = try_value_into_js(v, seen, context)?;
        dolly.set(k, value, true, context)?;
    }
    Ok(JsValue::from(dolly))
}

fn try_items_into_js_array(
    store: &JsValueStore,
    items: &[Option<JsValueStore>],
    seen: &mut ReverseSeenMap,
    context: &mut Context,
) -> JsResult<JsValue> {
    let dolly = JsArray::new(context)?;
    seen.insert(store, dolly.clone().into());

    for (k, v) in items
        .iter()
        .enumerate()
        .filter_map(|(k, v)| v.as_ref().map(|v| (k, v)))
    {
        let value = try_value_into_js(v, seen, context)?;
        dolly.set(k, value, true, context)?;
    }
    Ok(JsValue::from(dolly))
}

fn try_into_js_array_buffer(
    store: &JsValueStore,
    data: &[u8],
    max_byte_length: Option<u64>,
    seen: &mut ReverseSeenMap,
    context: &mut Context,
) -> JsResult<JsValue> {
    // Use `JsArrayBuffer::new` or the constructor rather than `from_byte_block` so
    // deserialization goes through `CreateByteDataBlock`, enforcing
    // `HostHooks::max_buffer_size` and using fallible allocation.
    let buffer = if let Some(max_byte_length) = max_byte_length {
        // `with_max_byte_length` would skip those checks for the maximum length.
        let options = JsObject::with_null_proto();
        options.set(js_string!("maxByteLength"), max_byte_length, true, context)?;
        let constructor = context.intrinsics().constructors().array_buffer();
        let buffer = constructor.constructor().construct(
            &[data.len().into(), options.into()],
            None,
            context,
        )?;
        JsArrayBuffer::from_object(buffer)?
    } else {
        JsArrayBuffer::new(data.len(), context)?
    };
    buffer
        .data_mut()
        .expect("newly allocated ArrayBuffer is not detached")
        .copy_from_slice(data);
    let obj = JsObject::from(buffer);
    seen.insert(store, obj.clone());
    Ok(JsValue::from(obj))
}

fn try_into_js_shared_array_buffer(
    store: &JsValueStore,
    inner: &SharedArrayBuffer,
    seen: &mut ReverseSeenMap,
    context: &mut Context,
) -> JsValue {
    let buffer = JsSharedArrayBuffer::from_buffer(inner.clone(), context);
    let obj = JsObject::from(buffer);
    seen.insert(store, obj.clone());
    JsValue::from(obj)
}

fn try_into_js_typed_array(
    store: &JsValueStore,
    kind: TypedArrayKind,
    buffer: &JsValueStore,
    byte_offset: u64,
    length: Option<u64>,
    seen: &mut ReverseSeenMap,
    context: &mut Context,
) -> JsResult<JsValue> {
    let buffer = try_value_into_js(buffer, seen, context)?;
    let Some(buffer) = buffer.as_object() else {
        return Err(unsupported_type());
    };
    let buffer = JsArrayBuffer::from_object(buffer)?;
    let array = js_typed_array_view_from_kind(kind, buffer, byte_offset, length, context)?;
    if let Some(o) = array.as_object() {
        seen.insert(store, o);
    }
    Ok(array)
}

fn try_into_js_map(
    store: &JsValueStore,
    key_values: &[(JsValueStore, JsValueStore)],
    seen: &mut ReverseSeenMap,
    context: &mut Context,
) -> JsResult<JsValue> {
    let map = JsMap::new(context);
    seen.insert(store, map.clone().into());
    for (k, v) in key_values {
        let k = try_value_into_js(k, seen, context)?;
        let v = try_value_into_js(v, seen, context)?;
        map.set(k, v, context)?;
    }

    Ok(JsValue::from(map))
}

fn try_into_js_set(
    store: &JsValueStore,
    values: &[JsValueStore],
    seen: &mut ReverseSeenMap,
    context: &mut Context,
) -> JsResult<JsValue> {
    let set = JsSet::new(context);
    seen.insert(store, set.clone().into());
    for v in values {
        let v = try_value_into_js(v, seen, context)?;
        set.add(v, context)?;
    }

    Ok(JsValue::from(set))
}

fn try_into_js_date(
    store: &JsValueStore,
    ms_since_epoch: f64,
    seen: &mut ReverseSeenMap,
    context: &mut Context,
) -> JsResult<JsValue> {
    let date = JsDate::new(context);
    date.set_time(ms_since_epoch, context)?;
    seen.insert(store, date.clone().into());

    Ok(JsValue::from(date))
}

fn try_into_js_error(
    store: &JsValueStore,
    error: &ErrorStore,
    seen: &mut ReverseSeenMap,
    context: &mut Context,
) -> JsResult<JsValue> {
    let constructors = context.intrinsics().constructors();
    let constructor = match error.kind {
        ErrorKind::Eval => constructors.eval_error(),
        ErrorKind::Range => constructors.range_error(),
        ErrorKind::Reference => constructors.reference_error(),
        ErrorKind::Syntax => constructors.syntax_error(),
        ErrorKind::Type => constructors.type_error(),
        ErrorKind::Uri => constructors.uri_error(),
        _ => constructors.error(),
    };
    let dolly =
        JsObject::from_proto_and_data(constructor.prototype(), Error::new(error.kind)).upcast();
    seen.insert(store, dolly.clone());

    let define = |key: JsString, value: JsValue| {
        dolly.insert_property(
            key,
            CompletePropertyDescriptor::Data {
                value,
                writable: true,
                enumerable: false,
                configurable: true,
            },
        );
    };

    if let Some(stack) = &error.stack {
        define(js_string!("stack"), stack.to_js_string().into());
    }
    if let Some(message) = &error.message {
        define(js_string!("message"), message.to_js_string().into());
    }
    if let Some(cause) = &error.cause {
        define(
            js_string!("cause"),
            try_value_into_js(cause, seen, context)?,
        );
    }

    Ok(JsValue::from(dolly))
}

fn try_into_regexp(
    store: &JsValueStore,
    source: &str,
    flags: &str,
    seen: &mut ReverseSeenMap,
    context: &mut Context,
) -> JsResult<JsValue> {
    let re = JsRegExp::new(JsString::from(source), JsString::from(flags), context)?;
    seen.insert(store, re.clone().into());
    Ok(JsValue::from(re))
}

fn try_into_data_view(
    store: &JsValueStore,
    buffer: &JsValueStore,
    byte_length: u64,
    byte_offset: u64,
    seen: &mut ReverseSeenMap,
    context: &mut Context,
) -> JsResult<JsValue> {
    let buffer = try_value_into_js(buffer, seen, context)?;
    let data_view = JsDataView::from_js_array_buffer(
        JsArrayBuffer::from_object(buffer.as_object().ok_or_else(unsupported_type)?)?,
        Some(byte_offset),
        Some(byte_length),
        context,
    )?;

    seen.insert(store, data_view.clone().into());
    Ok(JsValue::from(data_view))
}

pub(super) fn try_value_into_js(
    store: &JsValueStore,
    seen: &mut ReverseSeenMap,
    context: &mut Context,
) -> JsResult<JsValue> {
    if seen.depth >= MAX_CLONE_DEPTH {
        return Err(depth_limit_exceeded());
    }

    seen.depth += 1;
    let result = try_value_into_js_inner(store, seen, context);
    seen.depth -= 1;
    result
}

fn try_value_into_js_inner(
    store: &JsValueStore,
    seen: &mut ReverseSeenMap,
    context: &mut Context,
) -> JsResult<JsValue> {
    if let Some(v) = seen.get(store) {
        return Ok(JsValue::from(v));
    }

    // Match the value
    let Some(inner) = store.0.get() else {
        unreachable!("An empty JsValueStore should not exist after storage.");
    };
    match inner {
        ValueStoreInner::Null => Ok(JsValue::null()),
        ValueStoreInner::Undefined => Ok(JsValue::undefined()),
        ValueStoreInner::Boolean(b) => Ok(JsValue::from(*b)),
        ValueStoreInner::Float(f) => Ok(JsValue::from(*f)),
        ValueStoreInner::String(s) => Ok(JsValue::from(s.to_js_string())),
        ValueStoreInner::BigInt(b) => Ok(JsValue::from(JsBigInt::new(b.clone()))),
        ValueStoreInner::Object(fields) => try_fields_into_js_object(store, fields, seen, context),
        ValueStoreInner::Map(key_values) => try_into_js_map(store, key_values, seen, context),
        ValueStoreInner::Set(values) => try_into_js_set(store, values, seen, context),
        ValueStoreInner::Array(items) => try_items_into_js_array(store, items, seen, context),
        ValueStoreInner::Date(msec) => try_into_js_date(store, *msec, seen, context),
        ValueStoreInner::Error(error) => try_into_js_error(store, error, seen, context),
        ValueStoreInner::RegExp { source, flags } => {
            try_into_regexp(store, source, flags, seen, context)
        }
        ValueStoreInner::ArrayBuffer {
            data,
            max_byte_length,
        } => try_into_js_array_buffer(store, data, *max_byte_length, seen, context),
        ValueStoreInner::SharedArrayBuffer(inner) => {
            Ok(try_into_js_shared_array_buffer(store, inner, seen, context))
        }
        ValueStoreInner::DataView {
            buffer,
            byte_length,
            byte_offset,
        } => try_into_data_view(store, buffer, *byte_length, *byte_offset, seen, context),
        ValueStoreInner::TypedArray {
            kind,
            buffer,
            byte_offset,
            length,
        } => try_into_js_typed_array(store, *kind, buffer, *byte_offset, *length, seen, context),
    }
}
