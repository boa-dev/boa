//! This module implements the `HeadersIterator` object.
//!
//! More information:
//!  - [Fetch specification][spec]
//!
//! [spec]: https://fetch.spec.whatwg.org/#headers-class

use boa_engine::{
    Context, JsData, JsResult, JsString, JsValue, Traced, boa_class, error::JsNativeError,
    interop::JsClass, js_error, js_string, object::JsObject, object::builtins::JsArray,
};
use boa_gc::{Finalize, Trace};

use super::headers::{JsHeaders, header_value_to_js_string};

/// The `IterationKind` enum represents the different kinds of iteration that can be performed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IterationKind {
    /// Iterates over the keys.
    Key,
    /// Iterates over the values.
    Value,
    /// Iterates over the keys and values.
    KeyAndValue,
}

/// The Headers Iterator object represents an iteration over a Headers object.
/// It implements the iterator protocol.
///
/// More information:
///  - [Fetch specification][spec]
///
/// [spec]: https://fetch.spec.whatwg.org/#headers-class
#[derive(Debug, Finalize, Trace, JsData)]
pub(crate) struct HeadersIterator {
    iterated_headers: Traced<JsObject<JsHeaders>>,
    next_index: usize,
    #[unsafe_ignore_trace]
    iteration_kind: IterationKind,
}

#[boa_class(rename = "Headers Iterator")]
impl HeadersIterator {
    /// Prevent direct construction — `HeadersIterator` instances are only
    /// created internally via [`HeadersIterator::create_headers_iterator`].
    #[boa(constructor)]
    fn constructor() -> JsResult<Self> {
        Err(JsNativeError::typ()
            .with_message("Illegal constructor")
            .into())
    }

    /// `%HeadersIteratorPrototype%.next()`
    ///
    /// Advances the iterator and returns the next `{ value, done }` result.
    #[boa(method)]
    fn next(&mut self, context: &mut Context) -> JsValue {
        let item_kind = self.iteration_kind;

        let iterated_headers = self.iterated_headers.root(context);
        let element = iterated_headers
            .borrow()
            .data()
            .headers
            .borrow()
            .iter()
            .nth(self.next_index)
            .map(|(k, v)| {
                (
                    JsValue::from(JsString::from(k.as_str())),
                    JsValue::from(header_value_to_js_string(v)),
                )
            });

        if let Some((key, value)) = element {
            self.next_index += 1;

            return match item_kind {
                IterationKind::Key => iter_result(key, false, context),
                IterationKind::Value => iter_result(value, false, context),
                IterationKind::KeyAndValue => {
                    let result = JsArray::from_iter([key, value], context);
                    iter_result(result.into(), false, context)
                }
            };
        }

        iter_result(JsValue::undefined(), true, context)
    }

    /// Returns `this`, making the iterator itself iterable (`for...of` support).
    #[boa(method)]
    #[boa(symbol = "iterator")]
    fn symbol_iterator(this: JsClass<Self>) -> JsValue {
        this.inner().into()
    }
}

/// `CreateIteratorResultObject ( value, done )`.
fn iter_result(value: JsValue, done: bool, context: &mut Context) -> JsValue {
    let object = JsObject::with_object_proto(context);
    object
        .create_data_property_or_throw(js_string!("value"), value, context)
        .expect("this CreateDataPropertyOrThrow call must not fail");
    object
        .create_data_property_or_throw(js_string!("done"), done, context)
        .expect("this CreateDataPropertyOrThrow call must not fail");
    object.into()
}

impl HeadersIterator {
    /// Creates a new iterator over the given `Headers` object.
    pub(crate) fn create_headers_iterator(
        headers: &JsObject<JsHeaders>,
        kind: IterationKind,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let iter = Self {
            iterated_headers: Traced::new(headers, context),
            next_index: 0,
            iteration_kind: kind,
        };

        let proto = context
            .realm()
            .get_class::<Self>()
            .ok_or_else(|| js_error!(Error: "Headers Iterator not registered"))?
            .prototype();

        let headers_iterator = JsObject::from_proto_and_data(context, proto, iter);
        Ok(headers_iterator.into())
    }
}
