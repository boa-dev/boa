//! This module implements the `ForInIterator` object.
//!
//! More information:
//!  - [ECMAScript reference][spec]
//!
//! [spec]: https://tc39.es/ecma262/#sec-for-in-iterator-objects

use crate::{
    Context, JsData, JsString, NativeFunction,
    builtins::iterable::create_iter_result_object,
    error::internal::{JsNativeError, JsResult},
    js_string,
    object::{
        FunctionObjectBuilder, internal::JsObject, internal_methods::InternalMethodPropertyContext,
    },
    property::PropertyKey,
    value::internal::JsValue,
};
use boa_gc::{Finalize, Trace};
use rustc_hash::FxHashSet;
use std::collections::VecDeque;

/// The `ForInIterator` object represents an iteration over some specific object.
/// It implements the iterator protocol.
///
/// More information:
///  - [ECMAScript reference][spec]
///
/// [spec]: https://tc39.es/ecma262/#sec-for-in-iterator-objects
#[derive(Debug, Clone, Finalize, Trace, JsData)]
pub(crate) struct ForInIterator {
    object: JsValue,
    visited_keys: FxHashSet<JsString>,
    remaining_keys: VecDeque<JsString>,
    object_was_visited: bool,
}

impl ForInIterator {
    fn new(object: JsValue) -> Self {
        Self {
            object,
            visited_keys: FxHashSet::default(),
            remaining_keys: VecDeque::default(),
            object_was_visited: false,
        }
    }

    /// `CreateForInIterator( object )`
    ///
    /// Creates a new iterator over the given object.
    ///
    /// Returns the iterator object and its `next` method as a pair,
    /// avoiding the need to look up `next` through the prototype chain.
    ///
    /// More information:
    ///  - [ECMA reference][spec]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-createforiniterator
    pub(crate) fn create_for_in_iterator(
        object: JsValue,
        context: &Context,
    ) -> (JsObject, JsValue) {
        let iterator = JsObject::from_proto_and_data_with_shared_shape(
            context.mc(),
            context.root_shape(),
            context
                .internal_intrinsics()
                .constructors()
                .iterator()
                .prototype(),
            Self::new(object),
        )
        .upcast();

        let next_method = FunctionObjectBuilder::internal_new(
            context.internal_realm(),
            context,
            NativeFunction::internal_from_fn_ptr(Self::next),
        )
        .name(js_string!("next"))
        .length(0)
        .internal_build(context);

        (iterator, next_method.into())
    }

    /// %ForInIteratorPrototype%.next( )
    ///
    /// Gets the next result in the object.
    ///
    /// More information:
    ///  - [ECMA reference][spec]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-%foriniteratorprototype%.next
    pub(crate) fn next(this: &JsValue, _: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        let iterator = this
            .as_object()
            .and_then(|o| o.downcast::<Self>().ok())
            .ok_or_else(|| JsNativeError::typ().with_message("`this` is not a ForInIterator"))?;
        // The state is moved out while the object's internal methods run: a
        // Proxy trap runs JS, whose collection traces the iterator and so
        // cannot find it mutably borrowed.
        let mut state = std::mem::replace(
            iterator.borrow_mut().data_mut(),
            Self::new(JsValue::undefined()),
        );
        let result = state.step(context);
        *iterator.borrow_mut().data_mut() = state;
        result
    }

    fn step(&mut self, context: &mut Context) -> JsResult<JsValue> {
        let mut object = self.object.to_object(context)?;
        loop {
            if !self.object_was_visited {
                let keys = object
                    .__own_property_keys__(&mut InternalMethodPropertyContext::new(context))?;
                for k in keys {
                    match k {
                        PropertyKey::String(ref k) => {
                            self.remaining_keys.push_back(k.clone());
                        }
                        PropertyKey::Index(i) => {
                            self.remaining_keys.push_back(i.get().into());
                        }
                        PropertyKey::Symbol(_) => {}
                    }
                }
                self.object_was_visited = true;
            }
            while let Some(r) = self.remaining_keys.pop_front() {
                if !self.visited_keys.contains(&r)
                    && let Some(desc) = object.__get_own_property__(
                        &PropertyKey::from(r.clone()),
                        &mut InternalMethodPropertyContext::new(context),
                    )?
                {
                    self.visited_keys.insert(r.clone());
                    if desc.enumerable() {
                        return Ok(create_iter_result_object(JsValue::new(r), false, context));
                    }
                }
            }
            let proto = object.__get_prototype_of__(context)?;
            match proto {
                Some(o) => {
                    object = o;
                }
                _ => {
                    return Ok(create_iter_result_object(
                        JsValue::undefined(),
                        true,
                        context,
                    ));
                }
            }
            self.object = JsValue::new(object.clone());
            self.object_was_visited = false;
        }
    }
}
