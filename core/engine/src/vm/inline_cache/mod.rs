use arrayvec::ArrayVec;
use itertools::Itertools;
use std::{cell::Cell, fmt};

use boa_gc::GcRefCell;
use boa_macros::{Finalize, Trace};

use crate::{
    JsString,
    object::shape::{
        Shape, WeakShape,
        slot::{Slot, SlotAttributes},
    },
};

#[cfg(test)]
mod tests;

pub(crate) const PIC_CAPACITY: usize = 4;

/// A cached shape-to-slot mapping for a polymorphic inline cache.
#[derive(Clone, Debug, Trace, Finalize)]
pub(crate) struct CacheEntry {
    /// A weak reference is kept to the shape to avoid the shape preventing deallocation.
    pub(crate) shape: WeakShape,
    /// For slots found on the prototype, the shape the prototype had when the entry was cached.
    ///
    /// The receiver's shape does not change when the prototype's properties do, so this is
    /// what tells us that the cached slot index still points at the same property.
    pub(crate) prototype_shape: Option<WeakShape>,
    /// The shape's mutation revision at the time the slot was cached.
    ///
    /// Unique shapes can mutate their property table in place, which changes the
    /// attributes of a slot without changing the shape's address.
    #[unsafe_ignore_trace]
    pub(crate) revision: u64,
    #[unsafe_ignore_trace]
    pub(crate) slot: Slot,
}

impl CacheEntry {
    /// Returns the cached slot if this entry is still valid for `shape`.
    #[inline]
    fn slot_for(&self, shape: &Shape) -> Option<Slot> {
        let cached_shape = self.shape.upgrade()?;
        if cached_shape.to_addr_usize() == shape.to_addr_usize()
            && self.revision == shape.revision()
        {
            Some(self.slot)
        } else {
            None
        }
    }
}

/// A cache of the property slot a binding resolves to in the global object.
///
/// Each binding of a [`CodeBlock`][crate::vm::CodeBlock] owns one of these, so
/// looking up a global `var` does not have to go through the global object's
/// property lookup machinery on every access. The cache is only populated with
/// own, non-accessor data properties of the global object, so a hit can read or
/// write the object's storage directly.
#[derive(Clone, Debug, Trace, Finalize)]
pub(crate) struct BindingCache {
    entry: GcRefCell<Option<CacheEntry>>,
}

impl BindingCache {
    pub(crate) const fn new() -> Self {
        Self {
            entry: GcRefCell::new(None),
        }
    }

    /// Returns the cached slot if it is still valid for the given shape.
    #[inline]
    pub(crate) fn get(&self, shape: &Shape) -> Option<Slot> {
        let entry = self.entry.borrow();
        entry.as_ref()?.slot_for(shape)
    }

    /// Caches the slot the binding resolves to.
    #[inline]
    pub(crate) fn set(&self, shape: &Shape, slot: Slot) {
        *self.entry.borrow_mut() = Some(CacheEntry {
            shape: shape.into(),
            prototype_shape: None,
            revision: shape.revision(),
            slot,
        });
    }
}

/// An inline cache entry for a property access.
#[derive(Clone, Debug, Trace, Finalize)]
pub(crate) struct InlineCache {
    /// The property that is accessed.
    pub(crate) name: JsString,

    /// Multiple cached shape-to-slot entries.
    pub(crate) entries: GcRefCell<ArrayVec<CacheEntry, PIC_CAPACITY>>,

    /// Whether this access site has seen too many shapes and should no longer be cached.
    #[unsafe_ignore_trace]
    pub(crate) megamorphic: Cell<bool>,
}

impl fmt::Display for InlineCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "(name:{} entries:", self.name.display_escaped())?;

        if self.megamorphic.get() {
            return write!(f, "(megamorphic))");
        }

        let entries = self.entries.borrow();
        let entries = entries.iter().map(|e| e.shape.to_addr_usize()).format(", ");

        write!(f, "({entries:#x}))")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Layout {
    shape: usize,
    prototype_shape: Option<usize>,
}

impl Layout {
    pub(crate) fn of(shape: &Shape) -> Self {
        Self {
            shape: shape.to_addr_usize(),
            prototype_shape: shape
                .prototype()
                .map(|prototype| prototype.borrow().shape().to_addr_usize()),
        }
    }
}

impl InlineCache {
    pub(crate) fn new(name: JsString) -> Self {
        Self {
            name,
            entries: GcRefCell::new(ArrayVec::new()),
            megamorphic: Cell::new(false),
        }
    }

    pub(crate) fn set(&self, shape: &Shape, slot: Slot, before: Layout) {
        if self.megamorphic.get() || Layout::of(shape) != before {
            return;
        }

        if slot.attributes.contains(SlotAttributes::PROTOTYPE) && shape.is_unique() {
            return;
        }

        let prototype_shape = if slot.attributes.contains(SlotAttributes::PROTOTYPE) {
            shape
                .prototype()
                .map(|prototype| prototype.borrow().shape().into())
        } else {
            None
        };

        let mut entries = self.entries.borrow_mut();

        // Add a new entry if there's space.
        if entries
            .try_push(CacheEntry {
                shape: shape.into(),
                prototype_shape,
                revision: shape.revision(),
                slot,
            })
            .is_err()
        {
            // Polymorphic cache is full, transition to megamorphic.
            self.megamorphic.set(true);
            entries.clear();
        }
    }

    /// Returns the cached slot if a matching shape exists in the inline cache.
    ///
    /// Opportunistically cleans up stale weak shape references during lookup.
    pub(crate) fn get(&self, shape: &Shape) -> Option<Slot> {
        if self.megamorphic.get() {
            return None;
        }

        let mut entries = self.entries.borrow_mut();
        let mut i = 0;

        while i < entries.len() {
            if let Some(upgraded) = entries[i].shape.upgrade() {
                if upgraded.to_addr_usize() == shape.to_addr_usize()
                    && entries[i].revision == shape.revision()
                {
                    // The slot lives in the prototype, so it is only valid while the
                    // prototype still has the shape it had when the entry was cached.
                    //
                    // NOTE: This is not a permanent solution. Ideally each prototype shape
                    // would have a validity cell that we check here instead of checking the
                    // prototype directly.
                    // See: https://mathiasbynens.be/notes/prototypes
                    if let Some(cached) = &entries[i].prototype_shape {
                        let current = upgraded
                            .prototype()
                            .map(|prototype| prototype.borrow().shape().to_addr_usize());
                        if current != Some(cached.to_addr_usize()) {
                            entries.swap_remove(i);
                            break;
                        }
                    }
                    return Some(entries[i].slot);
                }
                i += 1;
            } else {
                // Opportunistically clean up stale weak shapes.
                entries.swap_remove(i);
            }
        }

        None
    }
}
