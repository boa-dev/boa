//! Implements a set type that preserves insertion order.

use crate::{
    JsData, JsValue, NativeObject,
    builtins::map::ordered_map::{MAX_SHIFTED_ENTRIES, MapKey},
    object::JsObject,
};
use boa_gc::{Finalize, Trace, custom_trace};
use indexmap::IndexSet;
use std::fmt::Debug;

/// A type wrapping `indexmap::IndexSet`
#[derive(Default, Clone, Finalize, JsData)]
pub struct OrderedSet {
    inner: IndexSet<MapKey>,
    lock: u32,
    empty_count: usize,
}

unsafe impl Trace for OrderedSet {
    custom_trace!(this, mark, {
        for v in &this.inner {
            if let MapKey::Key(v) = v {
                mark(v);
            }
        }
    });
}

impl Debug for OrderedSet {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        self.inner.fmt(formatter)
    }
}

impl OrderedSet {
    /// Creates a new empty `OrderedSet`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new empty `OrderedSet` with the specified capacity.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            inner: IndexSet::with_capacity(capacity),
            lock: 0,
            empty_count: 0,
        }
    }

    /// Return the number of elements in the set, including empty elements.
    ///
    /// Computes in **O(1)** time.
    #[must_use]
    pub fn full_len(&self) -> usize {
        self.inner.len()
    }

    /// Return the number of elements in the set.
    ///
    /// Computes in **O(1)** time.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.len() - self.empty_count
    }

    /// Returns true if the set contains no elements.
    ///
    /// Computes in **O(1)** time.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Insert a value pair in the set.
    ///
    /// If an equivalent value already exists in the set, returns `false` leaving
    /// original value in the set and without altering its insertion order.
    ///
    /// If no equivalent value existed in the set, returns `true` and inserts
    /// the new value at the end of the set.
    ///
    /// If the set is not locked and has more empty elements than values, the
    /// empty elements are removed first.
    /// **This perturbs the index of the values that follow them!**
    ///
    /// Computes in **O(1)** time (amortized average).
    pub fn add(&mut self, value: JsValue) -> bool {
        if self.lock == 0 && self.empty_count > self.len() {
            self.remove_empty();
        }
        self.inner.insert(MapKey::Key(value))
    }

    /// Delete the `value` from the set and return true if successful
    ///
    /// The relative order of the values that follow it is preserved.
    /// **Their index can change if the set is not locked!**
    ///
    /// Return `false` if `value` is not in set.
    ///
    /// Computes in **O(1)** time (amortized average).
    pub fn delete(&mut self, value: &JsValue) -> bool {
        let Some(index) = self.inner.get_index_of(value) else {
            return false;
        };
        let following = self.inner.len() - index - 1;
        if self.lock == 0 && following <= MAX_SHIFTED_ENTRIES {
            self.inner.shift_remove_index(index);
        } else {
            self.inner.insert(MapKey::Empty(self.empty_count));
            self.empty_count += 1;
            self.inner.swap_remove_index(index);
        }
        true
    }

    /// Removes all elements in the set, while preserving its capacity.
    pub fn clear(&mut self) {
        if self.lock == 0 {
            self.inner.clear();
            self.inner.shrink_to_fit();
            self.empty_count = 0;
        } else {
            let len = self.inner.len();
            self.inner.clear();
            for i in 0..len {
                self.inner.insert(MapKey::Empty(i));
            }
            self.empty_count = len;
        }
    }

    /// Checks if a given value is present in the set
    ///
    /// Return `true` if `value` is present in set, false otherwise.
    ///
    /// Computes in **O(n)** time (average).
    #[must_use]
    pub fn contains(&self, value: &JsValue) -> bool {
        self.inner.contains(value)
    }

    /// Get a value by index, or `None` if the element is empty
    /// Valid indices are 0 <= `index` < `self.full_len()`
    /// Computes in O(1) time.
    #[must_use]
    pub fn get_index(&self, index: usize) -> Option<&JsValue> {
        if let MapKey::Key(value) = self.inner.get_index(index)? {
            Some(value)
        } else {
            None
        }
    }

    /// Return an iterator over the values of the set, in their order
    pub fn iter(&self) -> impl Iterator<Item = &JsValue> {
        self.inner.iter().filter_map(|v| {
            if let MapKey::Key(v) = v {
                Some(v)
            } else {
                None
            }
        })
    }

    /// Increases the lock counter and returns a lock object that will decrement the counter when dropped.
    ///
    /// This allows objects to be removed from the set during iteration without affecting the indexes until the iteration has completed.
    pub(crate) fn lock(&mut self) {
        if self.lock == 0 {
            // No iteration is in progress, so don't make this one go through old empty elements.
            self.remove_empty();
        }
        self.lock += 1;
    }

    /// Decreases the lock counter and, if 0, removes all empty entries.
    pub(crate) fn unlock(&mut self) {
        self.lock -= 1;
        if self.lock == 0 {
            self.remove_empty();
        }
    }

    /// Removes all empty elements.
    fn remove_empty(&mut self) {
        match self.empty_count {
            0 => return,
            // `retain` rebuilds the whole set, which is slower than shifting the elements once.
            1 => {
                self.inner.shift_remove(&MapKey::Empty(0));
            }
            _ => self.inner.retain(|k| matches!(k, MapKey::Key(_))),
        }
        self.empty_count = 0;
    }
}

pub(crate) struct SetLock<'a, A: AsMut<OrderedSet> + NativeObject>(&'a JsObject<A>);

impl<'a, A: AsMut<OrderedSet> + NativeObject> SetLock<'a, A> {
    pub(crate) fn new(js_object: &'a JsObject<A>) -> Self {
        js_object.borrow_mut().data_mut().as_mut().lock();
        Self(js_object)
    }
}

impl<A: AsMut<OrderedSet> + NativeObject> Drop for SetLock<'_, A> {
    fn drop(&mut self) {
        self.0.borrow_mut().data_mut().as_mut().unlock();
    }
}
