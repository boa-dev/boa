use std::fmt;

use boa_gc::TracedRef;

use crate::{
    Context, JsObject,
    object::{ErasedObjectData, NativeObject, VTableObject},
};

/// A weak reference to a rooted object.
///
/// Does not keep the object alive, and follows it when compaction moves it.
/// [`upgrade`](Self::upgrade) returns `None` once the object is collected.
///
/// ```
/// # use boa_engine::{Context, JsObject, context::Collected, object::WeakJsObject};
/// let context = &mut Context::default();
/// let object = JsObject::with_null_proto(context);
/// let weak = WeakJsObject::new(&object, context);
/// assert_eq!(weak.upgrade(context).as_ref(), Some(&object));
///
/// drop(object);
/// assert_eq!(context.collect(), Collected::Ran);
/// assert!(weak.upgrade(context).is_none());
/// ```
pub struct WeakJsObject<T: NativeObject = ErasedObjectData> {
    slot: TracedRef<VTableObject<T>>,
}

impl<T: NativeObject> WeakJsObject<T> {
    /// Creates a weak reference to `object`.
    ///
    /// # Panics
    ///
    /// If `object` belongs to another context.
    #[must_use]
    pub fn new(object: &JsObject<T>, context: &Context) -> Self {
        Self {
            slot: object.to_traced(context),
        }
    }

    /// A rooted handle to the object, or `None` if it was collected.
    ///
    /// # Panics
    ///
    /// If the reference belongs to another context.
    #[must_use]
    pub fn upgrade(&self, context: &Context) -> Option<JsObject<T>> {
        JsObject::<_>::from_traced(&self.slot, context)
    }

    /// Whether the object is still alive.
    ///
    /// # Panics
    ///
    /// If the reference belongs to another context.
    #[must_use]
    pub fn is_upgradable(&self, context: &Context) -> bool {
        self.slot.get_in(context.mc()).is_some()
    }
}

impl<T: NativeObject> Clone for WeakJsObject<T> {
    fn clone(&self) -> Self {
        Self { slot: self.slot }
    }
}

impl<T: NativeObject> fmt::Debug for WeakJsObject<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("WeakJsObject[unknown]").finish()
    }
}
