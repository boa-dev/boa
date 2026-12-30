//! Boa's implementation of ECMAScript's `IteratorRecord` and iterator prototype objects.

use crate::context::intrinsics::root_object;
use crate::handles::{IntoRaw, IntoRooted};
use crate::{
    Context,
    builtins::{BuiltInBuilder, IntrinsicObject},
    context::intrinsics::internal::Intrinsics,
    error::internal::{JsNativeError, JsResult},
    js_string,
    object::internal::JsObject,
    realm::internal::Realm,
    symbol::JsSymbol,
    value::internal::JsValue,
};
use std::fmt;

mod async_from_sync_iterator;
pub(crate) mod iterator_constructor;
pub(crate) mod iterator_helper;
mod iterator_lock;
mod iterator_prototype;
pub(crate) mod wrap_for_valid_iterator;

#[cfg(test)]
mod tests;

pub(crate) use async_from_sync_iterator::AsyncFromSyncIterator;
pub(crate) use iterator_lock::{IteratorLock, LockToken, Lockable};
pub(crate) use iterator_prototype::Iterator;

/// `IfAbruptCloseIterator ( value, iteratorRecord )`
///
/// `IfAbruptCloseIterator` is a shorthand for a sequence of algorithm steps that use an `Iterator`
/// Record.
///
/// More information:
///  - [ECMA reference][spec]
///
///  [spec]: https://tc39.es/ecma262/#sec-ifabruptcloseiterator
macro_rules! if_abrupt_close_iterator {
    ($value:expr, $iterator_record:expr, $context:expr) => {
        match $value {
            // 1. If value is an abrupt completion, return ? IteratorClose(iteratorRecord, value).
            Err(err) => return $iterator_record.close(Err(err), $context),
            // 2. Else if value is a Completion Record, set value to value.
            Ok(value) => value,
        }
    };
}

// Export macro to crate level
pub(crate) use if_abrupt_close_iterator;

use super::OrdinaryObject;

/// A realm's iterator prototypes, read through its rooted handle.
#[derive(Clone)]
pub struct IteratorPrototypes(pub(crate) crate::Realm);

impl fmt::Debug for IteratorPrototypes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IteratorPrototypes").finish_non_exhaustive()
    }
}

impl IteratorPrototypes {
    pub(crate) fn root_object(
        &self,
        read: impl FnOnce(&crate::context::intrinsics::internal::IteratorPrototypes) -> JsObject,
    ) -> crate::JsObject {
        root_object(
            &self.0,
            &read(self.0.raw().intrinsics().objects().iterator_prototypes()),
        )
    }
}

/// `%AsyncIteratorPrototype%` object
///
/// More information:
///  - [ECMA reference][spec]
///
/// [spec]: https://tc39.es/ecma262/#sec-asynciteratorprototype
pub(crate) struct AsyncIterator;

impl IntrinsicObject for AsyncIterator {
    fn init(realm: &Realm, mc: &boa_gc::MutationContext<'static>) {
        BuiltInBuilder::with_intrinsic::<Self>(realm, mc)
            .static_method(|v, _, _| Ok(v.clone()), JsSymbol::async_iterator(), 0)
            .build();
    }

    fn get(intrinsics: &Intrinsics) -> JsObject {
        intrinsics.objects().iterator_prototypes().async_iterator()
    }
}

/// `CreateIterResultObject( value, done )`
///
/// Generates an object supporting the `IteratorResult` interface.
pub(crate) fn create_iter_result_object(
    value: JsValue,
    done: bool,
    context: &mut Context,
) -> JsValue {
    // 1. Assert: Type(done) is Boolean.
    // 2. Let obj be ! OrdinaryObjectCreate(%Object.prototype%).
    // 3. Perform ! CreateDataPropertyOrThrow(obj, "value", value).
    // 4. Perform ! CreateDataPropertyOrThrow(obj, "done", done).
    let obj = context
        .internal_intrinsics()
        .templates()
        .iterator_result()
        .create(context.mc(), OrdinaryObject, [value, done.into()].into());

    // 5. Return obj.
    obj.into()
}

/// Iterator hint for `GetIterator`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IteratorHint {
    /// Hints that the iterator should be sync.
    Sync,

    /// Hints that the iterator should be async.
    Async,
}

impl JsValue {
    /// `GetIteratorFromMethod ( obj, method )`
    ///
    /// More information:
    ///  - [ECMA reference][spec]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-getiteratorfrommethod
    pub(crate) fn get_iterator_from_method(
        &self,
        method: &JsObject,
        context: &mut Context,
    ) -> JsResult<internal::IteratorRecord> {
        // 1. Let iterator be ? Call(method, obj).
        let iterator = method.call(self, &[], context)?;
        // 2. If iterator is not an Object, throw a TypeError exception.
        let iterator_obj = iterator.as_object().ok_or_else(|| {
            JsNativeError::typ().with_message("returned iterator is not an object")
        })?;
        // 3. Let nextMethod be ? Get(iterator, "next").
        let next_method = iterator_obj.get(js_string!("next"), context)?;
        // 4. Let iteratorRecord be the Iterator Record { [[Iterator]]: iterator, [[NextMethod]]: nextMethod, [[Done]]: false }.
        // 5. Return iteratorRecord.
        Ok(internal::IteratorRecord::new(
            iterator_obj.clone(),
            next_method,
            context.mc(),
        ))
    }

    /// `GetIterator ( obj, kind )`
    ///
    /// More information:
    ///  - [ECMA reference][spec]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-getiterator
    pub(crate) fn get_iterator(
        &self,
        hint: IteratorHint,
        context: &mut Context,
    ) -> JsResult<internal::IteratorRecord> {
        let method = match hint {
            // 1. If kind is async, then
            IteratorHint::Async => {
                // a. Let method be ? GetMethod(obj, %Symbol.asyncIterator%).
                let Some(method) = self.get_method(JsSymbol::async_iterator(), context)? else {
                    // b. If method is undefined, then
                    //     i. Let syncMethod be ? GetMethod(obj, %Symbol.iterator%).
                    let sync_method =
                        self.get_method(JsSymbol::iterator(), context)?
                            .ok_or_else(|| {
                                // ii. If syncMethod is undefined, throw a TypeError exception.
                                JsNativeError::typ().with_message(format!(
                                    "value with type `{}` is not iterable",
                                    self.type_of()
                                ))
                            })?;
                    // iii. Let syncIteratorRecord be ? GetIteratorFromMethod(obj, syncMethod).
                    let sync_iterator_record =
                        self.get_iterator_from_method(&sync_method, context)?;
                    // iv. Return CreateAsyncFromSyncIterator(syncIteratorRecord).
                    return Ok(AsyncFromSyncIterator::create(sync_iterator_record, context));
                };

                Some(method)
            }
            // 2. Else,
            IteratorHint::Sync => {
                // a. Let method be ? GetMethod(obj, %Symbol.iterator%).
                self.get_method(JsSymbol::iterator(), context)?
            }
        };

        let method = method.ok_or_else(|| {
            // 3. If method is undefined, throw a TypeError exception.
            JsNativeError::typ().with_message(format!(
                "value with type `{}` is not iterable",
                self.type_of()
            ))
        })?;

        // 4. Return ? GetIteratorFromMethod(obj, method).
        self.get_iterator_from_method(&method, context)
    }
}

impl crate::JsValue {
    /// `GetIteratorFromMethod ( obj, method )`
    ///
    /// More information:
    ///  - [ECMA reference][spec]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-getiteratorfrommethod
    pub fn get_iterator_from_method(
        &self,
        method: &crate::JsObject,
        context: &mut Context,
    ) -> crate::JsResult<IteratorRecord> {
        let method = method.into_raw_owned(context);
        self.raw_in(context)
            .get_iterator_from_method(&method, context)
            .into_rooted(context)
    }

    /// `GetIterator ( obj, kind )`
    ///
    /// More information:
    ///  - [ECMA reference][spec]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-getiterator
    pub fn get_iterator(
        &self,
        hint: IteratorHint,
        context: &mut Context,
    ) -> crate::JsResult<IteratorRecord> {
        self.raw_in(context)
            .get_iterator(hint, context)
            .into_rooted(context)
    }
}

pub(crate) mod internal;

/// A rooted iterator result object, as returned by an iterator's `next`.
#[derive(Clone)]
pub struct IteratorResult(pub(crate) IteratorResultRepr);

impl IteratorResult {
    /// `IteratorComplete ( iterResult )`
    ///
    /// The abstract operation `IteratorComplete` takes argument `iterResult` (an `Object`) and
    /// returns either a normal completion containing a `Boolean` or a throw completion.
    ///
    /// More information:
    ///  - [ECMA reference][spec]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-iteratorcomplete
    pub fn complete(&self, context: &mut Context) -> crate::JsResult<bool> {
        Ok(self.0.object.get(js_string!("done"), context)?.to_boolean())
    }

    /// `IteratorValue ( iterResult )`
    ///
    /// The abstract operation `IteratorValue` takes argument `iterResult` (an `Object`) and
    /// returns either a normal completion containing an ECMAScript language value or a throw
    /// completion.
    ///
    /// More information:
    ///  - [ECMA reference][spec]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-iteratorvalue
    pub fn value(&self, context: &mut Context) -> crate::JsResult<crate::JsValue> {
        self.0.object.get(js_string!("value"), context)
    }
}

impl fmt::Debug for IteratorResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A rooted [Iterator Record][spec]: an iterator object, its `next` method and
/// whether it is done.
///
/// [spec]: https://tc39.es/ecma262/#sec-iterator-records
#[derive(Clone)]
pub struct IteratorRecord(pub(crate) IteratorRecordRepr);

impl IteratorRecord {
    /// Creates a new `IteratorRecord` with the given iterator object, next method and `done` flag.
    #[must_use]
    pub fn new(iterator: crate::JsObject, next_method: crate::JsValue, context: &Context) -> Self {
        IteratorRecord(IteratorRecordRepr {
            iterator,
            next_method,
            done: false,
            last_result: IteratorResult(IteratorResultRepr {
                object: crate::JsObject::with_null_proto(context),
            }),
        })
    }

    /// Get the `[[Iterator]]` field of the `IteratorRecord`.
    #[must_use]
    pub const fn iterator(&self) -> &crate::JsObject {
        &self.0.iterator
    }

    /// Gets the `[[NextMethod]]` field of the `IteratorRecord`.
    #[must_use]
    pub const fn next_method(&self) -> &crate::JsValue {
        &self.0.next_method
    }

    /// Gets the last result object of the iterator record.
    #[must_use]
    pub const fn last_result(&self) -> &IteratorResult {
        &self.0.last_result
    }

    /// Get the `[[Done]]` field of the `IteratorRecord`.
    #[must_use]
    pub const fn done(&self) -> bool {
        self.0.done
    }
}

impl fmt::Debug for IteratorRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct IteratorResultRepr {
    object: crate::JsObject,
}

#[derive(Debug, Clone)]
pub(crate) struct IteratorRecordRepr {
    iterator: crate::JsObject,
    next_method: crate::JsValue,
    done: bool,
    last_result: IteratorResult,
}

impl IntoRooted for internal::IteratorResult {
    type Rooted = IteratorResult;

    fn into_rooted(self, context: &Context) -> IteratorResult {
        IteratorResult(IteratorResultRepr {
            object: self.object().root(context),
        })
    }
}

impl IntoRooted for internal::IteratorRecord {
    type Rooted = IteratorRecord;

    fn into_rooted(self, context: &Context) -> IteratorRecord {
        IteratorRecord(IteratorRecordRepr {
            iterator: self.iterator().root(context),
            next_method: self.next_method().root(context),
            done: self.done(),
            last_result: self.last_result().clone().into_rooted(context),
        })
    }
}

/// `GetIteratorDirect ( obj )`
///
/// The abstract operation `GetIteratorDirect` takes argument `obj` (an Object)
/// and returns either a normal completion containing an Iterator Record or a
/// throw completion.
///
/// More information:
///  - [ECMAScript reference][spec]
///
/// [spec]: https://tc39.es/ecma262/#sec-getiteratordirect
pub(crate) fn get_iterator_direct(
    obj: &JsObject,
    context: &mut Context,
) -> JsResult<internal::IteratorRecord> {
    // 1. Let nextMethod be ? Get(obj, "next").
    let next_method = obj.get(js_string!("next"), context)?;
    // 2. Let iteratorRecord be the Iterator Record { [[Iterator]]: obj, [[NextMethod]]: nextMethod, [[Done]]: false }.
    // 3. Return iteratorRecord.
    Ok(internal::IteratorRecord::new(
        obj.clone(),
        next_method,
        context.mc(),
    ))
}

/// `GetIteratorFlattenable ( obj, stringHandling )`
///
/// The abstract operation `GetIteratorFlattenable` takes arguments `obj` (an ECMAScript
/// language value) and `stringHandling` (iterate-strings or reject-strings) and returns
/// either a normal completion containing an Iterator Record or a throw completion.
///
/// More information:
///  - [ECMAScript reference][spec]
///
/// [spec]: https://tc39.es/ecma262/#sec-getiteratorflattenable
pub(crate) fn get_iterator_flattenable(
    obj: &JsValue,
    iterate_strings: bool,
    context: &mut Context,
) -> JsResult<internal::IteratorRecord> {
    // 1. If obj is not an Object, then
    if !obj.is_object() {
        // a. If stringHandling is reject-strings or obj is not a String, throw a TypeError exception.
        if !iterate_strings || !obj.is_string() {
            return Err(JsNativeError::typ()
                .with_message("GetIteratorFlattenable: value is not an object")
                .into());
        }
    }

    // 2. Let method be ? GetMethod(obj, @@iterator).
    let method = obj.get_method(JsSymbol::iterator(), context)?;

    match method {
        // 3. If method is undefined, then
        None => {
            // a. Let iterator be obj.
            let iterator = obj.as_object().ok_or_else(|| {
                JsNativeError::typ()
                    .with_message("GetIteratorFlattenable: value is not iterable and not an object")
            })?;

            // b. Return ? GetIteratorDirect(iterator).
            get_iterator_direct(&iterator, context)
        }
        // 4. Else,
        Some(method) => {
            // a. Let iterator be ? Call(method, obj).
            let iterator = method.call(obj, &[], context)?;

            // b. If iterator is not an Object, throw a TypeError exception.
            let iterator_obj = iterator.as_object().ok_or_else(|| {
                JsNativeError::typ()
                    .with_message("GetIteratorFlattenable: iterator result is not an object")
            })?;

            // c. Return ? GetIteratorDirect(iterator).
            get_iterator_direct(&iterator_obj, context)
        }
    }
}

/// <https://tc39.es/ecma262/#sec-iteratorcloseall>
pub(crate) fn iterator_close_all(
    iters: impl IntoIterator<Item = internal::IteratorRecord>,
    mut completion: JsResult<JsValue>,
    context: &mut Context,
) -> JsResult<()> {
    let iters: Vec<_> = iters.into_iter().collect();

    // 1. For each element iterator of iterators, in reverse List order, do
    for iterator in iters.iter().rev() {
        // 1.a. Set completion to Completion(IteratorClose(iterator, completion)).
        completion = iterator.close(completion, context);
    }
    // 2. Return ? completion.
    completion.map(|_| ())
}
