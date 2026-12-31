use crate::object::{NativeObject, internal::JsObject};
use boa_gc::{Finalize, Trace};
use std::cell::Cell;

pub(crate) struct LockToken(());

pub(crate) trait Lockable: NativeObject {
    /// Increases the lock counter.
    fn lock(&mut self, token: LockToken);

    fn unlock(&mut self, token: LockToken);
}

/// Unlocks exactly once: from `Finalize`, which the GC runs while every dead
/// object is still intact, or from `Drop` when the iterator releases the lock
/// itself. The GC drops dead objects in no particular order, so a `Drop`
/// after `Finalize` must not touch the target.
#[derive(Debug, Trace)]
// SAFETY: the manual `Drop` only finalizes, as the derived one would.
#[boa_gc(unsafe_no_drop)]
pub(crate) struct IteratorLock<T: Lockable> {
    target: JsObject<T>,
    #[unsafe_ignore_trace]
    released: Cell<bool>,
}

impl<T: Lockable> IteratorLock<T> {
    pub(crate) fn new(target: JsObject<T>) -> Self {
        target.borrow_mut().data_mut().lock(LockToken(()));
        Self {
            target,
            released: Cell::new(false),
        }
    }

    pub(crate) fn target(&self) -> &JsObject<T> {
        &self.target
    }
}

impl<T: Lockable> Finalize for IteratorLock<T> {
    fn finalize(&self) {
        if !self.released.replace(true) {
            self.target.borrow_mut().data_mut().unlock(LockToken(()));
        }
    }
}

impl<T: Lockable> Drop for IteratorLock<T> {
    fn drop(&mut self) {
        self.finalize();
    }
}
