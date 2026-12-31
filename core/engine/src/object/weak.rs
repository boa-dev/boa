//! This module implements the [`WeakJsObject`] structure.
//!
//! A [`WeakJsObject`] is a weak reference to a [`JsObject`], allowing an embedder to hold a
//! reference to an object without keeping it alive across garbage collections.

use super::{ErasedObjectData, NativeObject, jsobject::VTableObject};
use crate::{Context, JsObject};
use boa_gc::TracedRef;
use std::fmt::{self, Debug};

/// A weak reference to a [`JsObject`].
///
/// It lets embedders keep a handle to a [`JsObject`] without preventing it from being collected,
/// and follows the object when compaction moves it. Because the referenced object may be
/// collected at any point, [`WeakJsObject::upgrade`] returns an `Option<JsObject<T>>` that is
/// `None` once the object is gone.
///
/// # Examples
///
/// ```
/// # use boa_engine::{Context, JsObject, context::Collected, object::WeakJsObject};
/// let context = &mut Context::default();
/// let object = JsObject::with_null_proto(context);
/// let weak = WeakJsObject::new(&object, context);
///
/// // While `object` is alive, the weak reference can be upgraded.
/// assert_eq!(weak.upgrade(context).as_ref(), Some(&object));
///
/// drop(object);
/// assert_eq!(context.collect(), Collected::Ran);
/// assert!(weak.upgrade(context).is_none());
/// ```
pub struct WeakJsObject<T: NativeObject = ErasedObjectData> {
    inner: TracedRef<VTableObject<T>>,
}

impl<T: NativeObject> WeakJsObject<T> {
    /// Creates a new weak reference to the given [`JsObject`].
    ///
    /// # Panics
    ///
    /// If `object` belongs to another context.
    #[inline]
    #[must_use]
    pub fn new(object: &JsObject<T>, context: &Context) -> Self {
        Self {
            inner: object.to_traced(context),
        }
    }

    /// Upgrades the weak reference to a strong [`JsObject`] if the referenced object is still live,
    /// or returns `None` if it was already garbage collected.
    ///
    /// # Panics
    ///
    /// If the reference belongs to another context.
    #[inline]
    #[must_use]
    pub fn upgrade(&self, context: &Context) -> Option<JsObject<T>> {
        JsObject::<_>::from_traced(&self.inner, context)
    }

    /// Checks whether this weak reference can still be upgraded to a live [`JsObject`].
    ///
    /// # Panics
    ///
    /// If the reference belongs to another context.
    #[inline]
    #[must_use]
    pub fn is_upgradable(&self, context: &Context) -> bool {
        self.inner.get_in(context.mc()).is_some()
    }
}

impl<T: NativeObject> Clone for WeakJsObject<T> {
    fn clone(&self) -> Self {
        Self { inner: self.inner }
    }
}

// `PartialEq`/`Eq`/`Hash` are intentionally not implemented. The natural forwarding to the traced
// slot would compare and hash by the *live* referent, so two references to the same object would
// stop comparing equal (and change their hash) once that object is collected, breaking `Eq`'s
// reflexivity and the `Hash`/`Eq` invariant for a collected key. To compare two weak references,
// upgrade them first and compare the resulting `JsObject`s. These impls can be added later, without
// a breaking change, if a collection-stable identity is designed.

impl<T: NativeObject> Debug for WeakJsObject<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("WeakJsObject[unknown]").finish()
    }
}
