use std::{
    fmt,
    hash::{Hash, Hasher},
    ops::{Deref, DerefMut},
};

use boa_gc::{GcRef, GcRefMut, Root, RootPin, TracedRef};

use super::IntoRooted;
use crate::{
    Context, JsResult, JsValue,
    builtins::object::OrdinaryObject,
    object::{
        self, BorrowError, BorrowMutError, ErasedObjectData, IntegrityLevel, NativeObject, Object,
        VTableObject, internal_methods::InternalMethodPropertyContext,
    },
    property::{PropertyDescriptor, PropertyKey, PropertyNameKind},
    value::PreferredType,
};

/// A rooted handle to a JavaScript object.
///
/// Keeps the object alive and follows it when compaction moves it. `Clone`
/// registers another root for the same object and `Drop` removes this one,
/// so the object can be collected once its last handle is dropped.
///
/// `!Send`, `!Sync`, and not `Trace`: inside a GC-managed value, hold a
/// [`Traced<JsObject>`](super::Traced) instead.
///
/// `Eq` and `Hash` use the object's identity, which a move keeps.
///
/// # Panics
///
/// Every method panics once the handle's [`Context`] has been dropped, and a
/// method taking a `Context` panics if it is another context.
pub struct JsObject<T: NativeObject = ErasedObjectData>(Root<'static, VTableObject<T>>);

impl<T: NativeObject> Clone for JsObject<T> {
    #[inline]
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: NativeObject> object::internal::JsObject<T> {
    #[must_use]
    pub(crate) fn root(&self, context: &Context) -> JsObject<T> {
        JsObject(context.mc().root(*self.inner()))
    }
}

impl<T: NativeObject> JsObject<T> {
    /// Roots `object`, which was reached through `anchor`'s referent, in the
    /// same context. Needs no `Context`.
    pub(crate) fn reached_from<A>(
        anchor: &Root<'static, A>,
        object: &object::internal::JsObject<T>,
    ) -> Self {
        Self(
            // SAFETY: an object reached through another heap value belongs to
            // its context.
            unsafe { anchor.root_in_same_context(*object.inner()) },
        )
    }

    pub(crate) fn to_traced(&self, context: &Context) -> TracedRef<VTableObject<T>> {
        context.mc().traced_ref(self.0.get_in(context.mc()))
    }

    pub(crate) fn from_traced(
        slot: &TracedRef<VTableObject<T>>,
        context: &Context,
    ) -> Option<Self> {
        slot.root(context.mc()).map(|root| Self(root))
    }

    /// The unrooted object, valid until the next collection.
    pub(crate) fn raw(&self) -> object::internal::JsObject<T> {
        object::internal::JsObject::from_inner(self.0.get_detached())
    }

    /// [`raw`](Self::raw); panics if the object belongs to another context.
    pub(crate) fn raw_in(&self, context: &Context) -> object::internal::JsObject<T> {
        object::internal::JsObject::from_inner(self.0.get_in(context.mc()))
    }

    /// The object's address now.
    ///
    /// It changes when compaction moves the object, so it is not an
    /// identity: compare handles with `==` instead.
    #[must_use]
    pub fn addr(&self) -> usize {
        self.raw().addr()
    }

    fn root_reached<U: NativeObject>(&self, object: &object::internal::JsObject<U>) -> JsObject<U> {
        JsObject::<_>::reached_from(&self.0, object)
    }

    pub(crate) fn anchor(&self) -> &Root<'static, VTableObject<T>> {
        &self.0
    }

    fn pinned_cell(&self) -> (RootPin<'_>, &boa_gc::GcRefCell<Object<T>>) {
        let pin = self.0.as_handle().pin();
        // SAFETY: the root keeps the object alive while `self` is, and the
        // pin keeps it in place while the guard built from it is alive.
        // Dropping the context while the pin is alive leaks the heap rather
        // than destroying it (oscars' `DetachedContext`'s `Drop`).
        let cell = unsafe { self.raw().cell_unbounded() };
        (pin, cell)
    }

    /// Immutably borrows the object.
    ///
    /// The object is pinned while the guard is alive, so compaction does not
    /// move it under the borrow.
    ///
    /// # Panics
    ///
    /// If the object is mutably borrowed.
    #[must_use]
    #[track_caller]
    pub fn borrow(&self) -> Ref<'_, Object<T>> {
        self.try_borrow().expect("Object already mutably borrowed")
    }

    /// Mutably borrows the object, running its write barrier.
    ///
    /// The object is pinned while the guard is alive. A collection while
    /// the guard is alive panics, as for an unrooted object.
    ///
    /// # Panics
    ///
    /// If the object is borrowed.
    #[must_use]
    #[track_caller]
    pub fn borrow_mut(&self) -> RefMut<'_, Object<T>> {
        self.try_borrow_mut().expect("Object already borrowed")
    }

    /// [`borrow`](Self::borrow), returning an error instead of panicking.
    pub fn try_borrow(&self) -> Result<Ref<'_, Object<T>>, BorrowError> {
        let (pin, cell) = self.pinned_cell();
        let value = cell.try_borrow().map_err(|_| BorrowError)?;
        Ok(Ref::new(value, pin))
    }

    /// [`borrow_mut`](Self::borrow_mut), returning an error instead of
    /// panicking.
    pub fn try_borrow_mut(&self) -> Result<RefMut<'_, Object<T>>, BorrowMutError> {
        let pin = self.0.as_handle().pin();
        // SAFETY: as in `pinned_cell`. A collection while the guard is alive
        // panics, so the barrier holds for the guard's life.
        let cell = unsafe { self.raw().write_unbounded() };
        let value = cell.try_borrow_mut().map_err(|_| BorrowMutError)?;
        Ok(RefMut::new(value, pin))
    }

    /// Whether both handles name the same object.
    #[must_use]
    #[inline]
    pub fn equals(lhs: &Self, rhs: &Self) -> bool {
        lhs == rhs
    }

    /// The object's prototype.
    ///
    /// # Panics
    ///
    /// If the object is mutably borrowed.
    #[must_use]
    #[track_caller]
    pub fn prototype(&self) -> Option<JsObject> {
        self.raw()
            .prototype()
            .map(|prototype| self.root_reached(&prototype))
    }

    /// Sets the object's prototype. Returns `false`, leaving it unchanged, if
    /// the object is not extensible and `prototype` differs from the current one.
    ///
    /// # Panics
    ///
    /// If the object is borrowed.
    #[track_caller]
    #[allow(clippy::must_use_candidate)]
    pub fn set_prototype(&self, prototype: Option<&JsObject>, context: &Context) -> bool {
        let prototype = prototype.map(|prototype| prototype.raw_in(context));
        self.raw_in(context).set_prototype(context.mc(), prototype)
    }

    /// Whether the object has a `[[Call]]` internal method.
    #[must_use]
    #[inline]
    pub fn is_callable(&self) -> bool {
        self.raw().is_callable()
    }

    /// Whether the object has a `[[Construct]]` internal method.
    #[must_use]
    #[inline]
    pub fn is_constructor(&self) -> bool {
        self.raw().is_constructor()
    }

    /// Erases the object's data type. Keeps the same root.
    #[must_use]
    pub fn upcast(self) -> JsObject {
        JsObject(
            // SAFETY: an erased object is any object, as for `JsObject::upcast`.
            unsafe { self.0.cast() },
        )
    }

    /// Creates an object with `data`, sharing the context's root shape.
    pub fn new<O: Into<Option<JsObject>>>(context: &Context, prototype: O, data: T) -> Self {
        let prototype = prototype.into().map(|prototype| prototype.raw_in(context));
        object::internal::JsObject::new(context.mc(), context.root_shape(), prototype, data)
            .root(context)
    }

    /// Creates an object with `data` and a shape of its own.
    pub fn new_unique<O: Into<Option<JsObject>>>(context: &Context, prototype: O, data: T) -> Self {
        let prototype = prototype.into().map(|prototype| prototype.raw_in(context));
        object::internal::JsObject::new_unique(context.mc(), prototype, data).root(context)
    }
}

impl JsObject {
    /// Creates an ordinary object whose prototype is `Object.prototype`.
    #[must_use]
    pub fn with_object_proto(context: &Context) -> Self {
        object::internal::JsObject::with_object_proto(context.mc(), context.internal_intrinsics())
            .root(context)
    }

    /// Same as [`with_object_proto`](Self::with_object_proto).
    #[must_use]
    pub fn default(context: &Context) -> Self {
        Self::with_object_proto(context)
    }

    /// Creates an ordinary object with a null prototype.
    #[must_use]
    pub fn with_null_proto(context: &Context) -> Self {
        object::internal::JsObject::with_null_proto(context.mc()).root(context)
    }

    /// Creates an object with `prototype` and `data`, erasing its data type.
    pub fn from_proto_and_data<O: Into<Option<Self>>, T: NativeObject>(
        context: &Context,
        prototype: O,
        data: T,
    ) -> Self {
        let prototype = prototype.into().map(|prototype| prototype.raw_in(context));
        object::internal::JsObject::from_proto_and_data(context.mc(), prototype, data).root(context)
    }

    /// Whether the object's data is a `T`.
    ///
    /// # Panics
    ///
    /// If the object is mutably borrowed.
    #[must_use]
    #[track_caller]
    pub fn is<T: NativeObject>(&self) -> bool {
        self.raw().is::<T>()
    }

    /// Whether the object is an ordinary object.
    #[inline]
    #[must_use]
    #[track_caller]
    pub fn is_ordinary(&self) -> bool {
        self.is::<OrdinaryObject>()
    }

    /// Whether the object is an `Array`.
    #[must_use]
    pub fn is_array(&self) -> bool {
        self.raw().is_array()
    }

    /// Types the object's data as `T` if it is one, keeping the same root.
    pub fn downcast<T: NativeObject>(self) -> Result<JsObject<T>, Self> {
        if self.is::<T>() {
            // SAFETY: the data was just checked to be a `T`.
            Ok(unsafe { self.downcast_unchecked() })
        } else {
            Err(self)
        }
    }

    /// Types the object's data as `T` without checking it.
    ///
    /// # Safety
    ///
    /// The object's data must be a `T`.
    #[must_use]
    pub unsafe fn downcast_unchecked<T: NativeObject>(self) -> JsObject<T> {
        JsObject(
            // SAFETY: upheld by the caller.
            unsafe { self.0.cast() },
        )
    }

    /// Borrows the object's data as a `T`, if it is one. The object is
    /// pinned while the guard is alive.
    ///
    /// # Panics
    ///
    /// If the object is mutably borrowed.
    #[must_use]
    #[track_caller]
    pub fn downcast_ref<T: NativeObject>(&self) -> Option<Ref<'_, T>> {
        let typed = self.raw().downcast::<T>().ok()?;
        let pin = self.0.as_handle().pin();
        // SAFETY: as in `pinned_cell`.
        let cell = unsafe { typed.cell_unbounded() };
        let value = cell.try_borrow().expect("Object already mutably borrowed");
        Some(Ref::map(Ref::new(value, pin), Object::data))
    }

    /// Mutably borrows the object's data as a `T`, if it is one, running the
    /// write barrier. The object is pinned while the guard is alive.
    ///
    /// # Panics
    ///
    /// If the object is borrowed.
    #[must_use]
    #[track_caller]
    pub fn downcast_mut<T: NativeObject>(&self) -> Option<RefMut<'_, T>> {
        let typed = self.raw().downcast::<T>().ok()?;
        let pin = self.0.as_handle().pin();
        // SAFETY: as in `try_borrow_mut`.
        let cell = unsafe { typed.write_unbounded() };
        let value = cell.try_borrow_mut().expect("Object already borrowed");
        Some(RefMut::map(RefMut::new(value, pin), Object::data_mut))
    }

    /// Whether both objects have equal own properties, recursively.
    pub fn deep_strict_equals(lhs: &Self, rhs: &Self, context: &mut Context) -> JsResult<bool> {
        let (lhs, rhs) = (lhs.raw_in(context), rhs.raw_in(context));
        object::internal::JsObject::deep_strict_equals(&lhs, &rhs, context)
            .map_err(|err| err.root(context))
    }

    forward! {
        context;
        /// Abstract operation `EnumerableOwnProperties`: the keys, values or
        /// `[key, value]` entries of the object's own enumerable string-keyed
        /// properties, as `Object.keys`, `Object.values` and `Object.entries`
        /// return them.
        fn enumerable_own_property_names(kind: PropertyNameKind) -> JsResult<Vec<JsValue>>
            => (kind);
        /// Abstract operation `SetIntegrityLevel`.
        fn set_integrity_level(level: IntegrityLevel) -> JsResult<bool> => (level);
        /// Abstract operation `TestIntegrityLevel`.
        fn test_integrity_level(level: IntegrityLevel) -> JsResult<bool> => (level);
    }

    /// Abstract operation `CopyDataProperties`.
    pub fn copy_data_properties<K: Into<PropertyKey>>(
        &self,
        source: &JsValue,
        excluded_keys: Vec<K>,
        context: &mut Context,
    ) -> JsResult<()> {
        let raw = self.raw_in(context);
        let source = source.raw_in(context);
        raw.copy_data_properties(&source, excluded_keys, context)
            .into_rooted(context)
    }

    /// Abstract operation `ToPrimitive`.
    pub fn to_primitive(
        &self,
        context: &mut Context,
        preferred_type: PreferredType,
    ) -> JsResult<JsValue> {
        let raw = self.raw_in(context);
        raw.to_primitive(context, preferred_type)
            .into_rooted(context)
    }

    /// Downcasts `self` to a `JsObject<T>`, returning a
    /// `TypeError` if the cast fails.
    ///
    /// # Errors
    ///
    /// If the object's data is not a `T`.
    pub fn require_internal_slot<T: NativeObject>(self) -> JsResult<JsObject<T>> {
        self.downcast::<T>().map_err(|_| {
            crate::js_error!(TypeError: "object does not contain required internal slot `{}`", T::type_name())
        })
    }

    /// Internal method `[[GetOwnProperty]]`: the object's own property `key`,
    /// if it has one. Proxies run their `getOwnPropertyDescriptor` trap.
    pub fn get_own_property<K: Into<PropertyKey>>(
        &self,
        key: K,
        context: &mut Context,
    ) -> JsResult<Option<PropertyDescriptor>> {
        let key = key.into();
        let raw = self.raw_in(context);
        raw.__get_own_property__(&key, &mut InternalMethodPropertyContext::new(context))
            .map(|desc| desc.map(PropertyDescriptor::from))
            .into_rooted(context)
    }

    forward! {
        context;
        /// Abstract operation `IsExtensible`.
        fn is_extensible() -> JsResult<bool> => ();
        /// Abstract operation `Get`.
        fn get<K: Into<PropertyKey>>(key: K as PropertyKey) -> JsResult<JsValue>
            => (key);
        /// Abstract operation `Set`.
        fn set<K: Into<PropertyKey>, V: Into<JsValue>>(
            key: K as PropertyKey,
            value: V as JsValue,
            throw: bool,
        ) -> JsResult<bool> => (key, value, throw);
        /// Abstract operation `CreateDataProperty`.
        fn create_data_property<K: Into<PropertyKey>, V: Into<JsValue>>(
            key: K as PropertyKey,
            value: V as JsValue,
        ) -> JsResult<bool> => (key, value);
        /// Abstract operation `CreateDataPropertyOrThrow`.
        fn create_data_property_or_throw<K: Into<PropertyKey>, V: Into<JsValue>>(
            key: K as PropertyKey,
            value: V as JsValue,
        ) -> JsResult<bool> => (key, value);
        /// Abstract operation `DeletePropertyOrThrow`.
        fn delete_property_or_throw<K: Into<PropertyKey>>(key: K as PropertyKey)
            -> JsResult<bool> => (key);
        /// Abstract operation `HasProperty`.
        fn has_property<K: Into<PropertyKey>>(key: K as PropertyKey) -> JsResult<bool>
            => (key);
        /// Abstract operation `HasOwnProperty`.
        fn has_own_property<K: Into<PropertyKey>>(key: K as PropertyKey) -> JsResult<bool>
            => (key);
        /// The object's own property keys.
        fn own_property_keys() -> JsResult<Vec<PropertyKey>> => ();
        /// Abstract operation `Call`.
        fn call(this: &JsValue, args: &[JsValue]) -> JsResult<JsValue>
            => (&this, &args);
        /// Abstract operation `Construct`.
        fn construct(
            args: &[JsValue],
            new_target: Option<&JsObject>,
        ) -> JsResult<JsObject> => (
            &args,
            new_target.as_ref(),
        );
    }
}

impl<T: NativeObject> PartialEq for JsObject<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_handle().heap_id() == other.0.as_handle().heap_id()
            && self.raw().identity() == other.raw().identity()
    }
}

impl<T: NativeObject> Eq for JsObject<T> {}

impl<T: NativeObject> Hash for JsObject<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.raw().identity().hash(state);
    }
}

impl<T: NativeObject> fmt::Debug for JsObject<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.raw(), f)
    }
}

/// An immutable borrow of data reached through a rooted handle. Keeps the
/// handle's referent pinned.
pub struct Ref<'a, T: ?Sized> {
    // Declared first: the borrow ends before the pin is released.
    value: Borrowed<'a, T>,
    _pin: RootPin<'a>,
}

enum Borrowed<'a, T: ?Sized> {
    Cell(GcRef<'a, T>),
    Plain(&'a T),
}

impl<'a, T: ?Sized> Ref<'a, T> {
    /// Wraps a borrow of a cell that `pin` keeps in place.
    pub(crate) fn new(value: GcRef<'a, T>, pin: RootPin<'a>) -> Self {
        Self {
            value: Borrowed::Cell(value),
            _pin: pin,
        }
    }

    /// Wraps a reference to data that `pin` keeps in place.
    pub(crate) fn plain(value: &'a T, pin: RootPin<'a>) -> Self {
        Self {
            value: Borrowed::Plain(value),
            _pin: pin,
        }
    }

    /// Narrows the borrow to a component of the value.
    pub fn map<U: ?Sized, F: FnOnce(&T) -> &U>(orig: Self, f: F) -> Ref<'a, U> {
        let Ref { value, _pin: pin } = orig;
        let value = match value {
            Borrowed::Cell(value) => Borrowed::Cell(GcRef::map(value, f)),
            Borrowed::Plain(value) => Borrowed::Plain(f(value)),
        };
        Ref { value, _pin: pin }
    }
}

impl<T: ?Sized> Deref for Ref<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        match &self.value {
            Borrowed::Cell(value) => value,
            Borrowed::Plain(value) => value,
        }
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for Ref<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

/// A mutable borrow of data reached through a rooted handle. Keeps the
/// handle's referent pinned.
pub struct RefMut<'a, T: ?Sized> {
    // Declared first: the borrow ends before the pin is released.
    value: GcRefMut<'a, T>,
    _pin: RootPin<'a>,
}

impl<'a, T: ?Sized> RefMut<'a, T> {
    /// Wraps a mutable borrow of a cell that `pin` keeps in place.
    pub(crate) fn new(value: GcRefMut<'a, T>, pin: RootPin<'a>) -> Self {
        Self { value, _pin: pin }
    }

    /// Narrows the borrow to a component of the value.
    pub fn map<U: ?Sized, F: FnOnce(&mut T) -> &mut U>(orig: Self, f: F) -> RefMut<'a, U> {
        let RefMut { value, _pin: pin } = orig;
        RefMut {
            value: GcRefMut::map(value, f),
            _pin: pin,
        }
    }
}

impl<T: ?Sized> Deref for RefMut<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T: ?Sized> DerefMut for RefMut<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for RefMut<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}
