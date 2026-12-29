use arrayvec::ArrayVec;
use itertools::Itertools;
use std::{cell::Cell, fmt};

use boa_gc::{GcRefCell, HeapId, Trace, Write, field};
use boa_macros::Finalize;

use crate::{
    JsString,
    object::shape::{
        Shape, ShapeId, WeakShape,
        slot::{Slot, SlotAttributes},
    },
};

#[cfg(test)]
mod tests;

pub(crate) const PIC_CAPACITY: usize = 4;

/// A cached shape-to-slot mapping for a polymorphic inline cache.
///
/// - A hit matches `addr` and `id`. Identities are never reused within a heap and a cache holds
///   one heap's shapes ([`InlineCache::heap`]), so a dead or moved shape never matches.
/// - A prototype slot is cached only for the immediate prototype of a shared shape, and hits
///   only while the holder's shape identity is unchanged.
#[derive(Clone, Debug, Trace, Finalize)]
pub(crate) struct CacheEntry {
    /// Weak, so the cache does not keep the shape alive. Consulted only to
    /// drop dead entries when the cache fills.
    pub(crate) shape: WeakShape,
    #[unsafe_ignore_trace]
    addr: usize,
    #[unsafe_ignore_trace]
    id: ShapeId,
    #[unsafe_ignore_trace]
    pub(crate) slot: Slot,
    #[unsafe_ignore_trace]
    holder: Option<ShapeId>,
}

fn holder_id(shape: &Shape) -> Option<ShapeId> {
    Some(shape.prototype()?.borrow().shape().id())
}

/// The shapes a slow-path lookup started from. The lookup may run getters or
/// setters that change them, after which the slot it found is not where the
/// property lives, so [`InlineCache::set`] caches only if they are unchanged.
pub(crate) struct LookupStart {
    shape: ShapeId,
    holder: Option<ShapeId>,
}

impl LookupStart {
    pub(crate) fn new(shape: &Shape) -> Self {
        Self {
            shape: shape.id(),
            holder: holder_id(shape),
        }
    }
}

/// An inline cache entry for a property access.
#[derive(Clone, Debug, Trace, Finalize)]
pub(crate) struct InlineCache {
    /// The property that is accessed.
    pub(crate) name: JsString,

    /// Multiple cached shape-to-slot entries.
    pub(crate) entries: GcRefCell<ArrayVec<CacheEntry, PIC_CAPACITY>>,

    /// The heap whose shapes `entries` name. Code blocks run in any context
    /// and identities are per heap, so only this heap's lookups hit, and a
    /// fill from another heap empties the entries first.
    #[unsafe_ignore_trace]
    heap: Cell<Option<HeapId>>,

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
        let entries = entries.iter().map(|_| "<?>").format(", ");

        write!(f, "({entries}))")
    }
}

impl InlineCache {
    pub(crate) fn new(name: JsString) -> Self {
        Self {
            name,
            entries: GcRefCell::new(ArrayVec::new()),
            heap: Cell::new(None),
            megamorphic: Cell::new(false),
        }
    }

    pub(crate) fn set(
        this: &Write<Self>,
        mc: &boa_gc::MutationContext<'static>,
        shape: &Shape,
        slot: Slot,
        start: &LookupStart,
    ) {
        if this.megamorphic.get() || shape.id() != start.shape {
            return;
        }
        let holder = if slot.attributes.contains(SlotAttributes::PROTOTYPE) {
            if shape.is_unique() {
                return;
            }
            match holder_id(shape) {
                Some(holder) if start.holder == Some(holder) => Some(holder),
                _ => return,
            }
        } else {
            None
        };

        let mut entries = field!(this, InlineCache, entries).borrow_mut();
        let heap = Some(mc.heap_id());
        if this.heap.get() != heap {
            entries.clear();
            this.heap.set(heap);
        }
        let (addr, id) = (shape.to_addr_usize(), shape.id());

        // The same shape at a new address, after compaction moved it.
        if let Some(entry) = entries.iter_mut().find(|entry| entry.id == id) {
            entry.addr = addr;
            entry.slot = slot;
            entry.holder = holder;
            return;
        }

        entries.retain(|entry| entry.shape.upgrade(mc).is_some());

        // Add a new entry if there's space.
        if entries
            .try_push(CacheEntry {
                shape: WeakShape::new(mc, shape),
                addr,
                id,
                slot,
                holder,
            })
            .is_err()
        {
            // Polymorphic cache is full, transition to megamorphic.
            this.megamorphic.set(true);
            entries.clear();
        }
    }

    pub(crate) fn get(&self, shape: &Shape, heap: HeapId) -> Option<(Shape, Slot)> {
        if self.megamorphic.get() || self.heap.get() != Some(heap) {
            return None;
        }

        let addr = shape.to_addr_usize();
        let entries = self.entries.borrow();
        let entry = entries
            .iter()
            .find(|entry| entry.addr == addr && entry.id == shape.id())?;
        let (slot, holder) = (entry.slot, entry.holder);
        drop(entries);
        if holder.is_some() && holder != holder_id(shape) {
            return None;
        }
        Some((shape.clone(), slot))
    }
}
