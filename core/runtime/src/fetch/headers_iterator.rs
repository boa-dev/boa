//! This module implements the `HeadersIterator` object.
//!
//! More information:
//!  - [Fetch specification][spec]
//!
//! [spec]: https://fetch.spec.whatwg.org/#headers-class

use boa_engine::{
    Context, JsData, JsResult, JsValue, boa_class, builtins::iterable::create_iter_result_object,
    error::JsNativeError, interop::JsClass, object::JsObject, object::builtins::JsArray,
};
use boa_gc::{Finalize, Trace};

use super::headers::JsHeaders;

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
    iterated_headers: JsObject<JsHeaders>,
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
    ///
    /// More information:
    ///  - [Web IDL specification][spec]
    ///
    /// [spec]: https://webidl.spec.whatwg.org/#js-iterator-prototype-object
    #[boa(method)]
    fn next(&mut self, context: &mut Context) -> JsValue {
        // 1. Let interface be the interface for which the iterator prototype object exists.
        // 2. Let thisValue be the this value.
        // 3. Let object be ? ToObject(thisValue).
        // 4. If object is a platform object, then perform a security check, passing the platform
        //    object object, the identifier "next", and the type "method".
        // 5. If object is not a default iterator object for interface, then throw a TypeError.
        // NOTE: The `&mut self` receiver rejects any other this value, but `boa_class` throws a
        //       string there instead of a TypeError. Boa does not implement the security check.

        // 6. Let index be object's index.
        let index = self.next_index;

        // 7. Let kind be object's kind.
        let kind = self.iteration_kind;

        // 8. Let values be object's target's value pairs to iterate over.
        // NOTE: These are read again on every call, so that changes made to the headers between
        //       calls are visible.
        let values = self.iterated_headers.borrow().data().sorted_pairs();

        // 9. Let len be the length of values.
        // 10. If index is greater than or equal to len, then return
        //     CreateIteratorResultObject(undefined, true).
        // 11. Let pair be the entry in values at index index.
        let Some((key, value)) = values.into_iter().nth(index) else {
            return create_iter_result_object(JsValue::undefined(), true, context);
        };

        // 12. Set object's index to index + 1.
        self.next_index = index + 1;

        // 13. Return the iterator result for pair and kind.
        // NOTE: See https://webidl.spec.whatwg.org/#iterator-result
        let result = match kind {
            IterationKind::Key => key.into(),
            IterationKind::Value => value.into(),
            IterationKind::KeyAndValue => {
                JsArray::from_iter([key.into(), value.into()], context).into()
            }
        };
        create_iter_result_object(result, false, context)
    }

    /// Returns `this`, making the iterator itself iterable (`for...of` support).
    #[boa(method)]
    #[boa(symbol = "iterator")]
    fn symbol_iterator(this: JsClass<Self>) -> JsValue {
        this.inner().into()
    }
}

impl HeadersIterator {
    /// Creates a new iterator over the given `Headers` object.
    pub(crate) fn create_headers_iterator(
        headers: JsObject<JsHeaders>,
        kind: IterationKind,
        context: &mut Context,
    ) -> JsResult<JsValue> {
        let iter = Self {
            iterated_headers: headers,
            next_index: 0,
            iteration_kind: kind,
        };

        let proto = context
            .realm()
            .get_class::<Self>()
            .ok_or_else(|| boa_engine::js_error!(Error: "Headers Iterator not registered"))?
            .prototype();

        let headers_iterator = JsObject::from_proto_and_data(proto, iter);
        Ok(headers_iterator.into())
    }
}
