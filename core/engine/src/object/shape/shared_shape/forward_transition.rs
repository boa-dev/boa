#![allow(clippy::trivially_copy_pass_by_ref)]
#![allow(clippy::needless_pass_by_value)]
use std::fmt::Debug;

use boa_gc::{Finalize, Gc, GcRefCell, ObjectId, Trace, WeakGc, Write, field};
use rustc_hash::FxHashMap;

use crate::object::internal::JsObject;

use super::{Inner as SharedShapeInner, TransitionKey};

/// Maps transition key type to a [`SharedShapeInner`] transition.
#[derive(Debug, Trace, Finalize)]
struct TransitionMap<T: Debug + Trace + Finalize> {
    map: FxHashMap<T, WeakGc<'static, SharedShapeInner>>,

    /// This counts the number of insertions after a prune operation.
    insertion_count_since_prune: u8,
}

impl<T: Debug + Trace + Finalize> Default for TransitionMap<T> {
    fn default() -> Self {
        Self {
            map: FxHashMap::default(),
            insertion_count_since_prune: 0,
        }
    }
}

impl<T: Debug + Trace + Finalize> TransitionMap<T> {
    fn get_and_increment_count(&mut self) -> u8 {
        let result = self.insertion_count_since_prune;

        // NOTE(HalidOdat): This is done so it overflows to 0, on every 256 insertion
        // operations. Fulfills the prune condition every 256 insertions.
        self.insertion_count_since_prune = self.insertion_count_since_prune.wrapping_add(1);

        result
    }
}

/// The key of a prototype transition: the prototype's identity, which keeps
/// nothing alive, so a dropped realm's prototypes can die while the root
/// shape lives.
///
/// The transition's shape holds its prototype, so a live transition implies
/// a live prototype; ids are never reused and survive moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Finalize)]
struct PrototypeKey(Option<ObjectId>);

impl PrototypeKey {
    fn of(prototype: Option<&JsObject>) -> Self {
        Self(prototype.map(JsObject::identity))
    }
}

// SAFETY: an identity holds no GC pointer.
unsafe impl Trace for PrototypeKey {
    boa_gc::empty_trace!();
}

/// The internal representation of [`ForwardTransition`].
#[derive(Default, Debug, Trace, Finalize)]
struct Inner {
    properties: Option<Box<TransitionMap<TransitionKey>>>,
    prototypes: Option<Box<TransitionMap<PrototypeKey>>>,
}

/// Holds a forward reference to a previously created transition.
///
/// The reference is weak, therefore it can be garbage collected, if it's not in use.
#[derive(Default, Debug, Trace, Finalize)]
pub(super) struct ForwardTransition {
    inner: GcRefCell<Inner>,
}

impl ForwardTransition {
    /// Insert a property transition.
    pub(super) fn insert_property(
        this: &Write<Self>,
        mc: &boa_gc::MutationContext<'static>,
        key: TransitionKey,
        value: &Gc<'static, SharedShapeInner>,
    ) {
        let mut this = field!(this, ForwardTransition, inner).borrow_mut();
        let properties = this.properties.get_or_insert_with(Box::default);

        if properties.get_and_increment_count() == u8::MAX {
            properties.map.retain(|_, v| v.is_upgradable(mc));
        }

        properties.map.insert(key, mc.downgrade(*value));
    }

    /// Insert a prototype transition.
    pub(super) fn insert_prototype(
        this: &Write<Self>,
        mc: &boa_gc::MutationContext<'static>,
        prototype: Option<&JsObject>,
        value: &Gc<'static, SharedShapeInner>,
    ) {
        let mut this = field!(this, ForwardTransition, inner).borrow_mut();
        let prototypes = this.prototypes.get_or_insert_with(Box::default);

        if prototypes.get_and_increment_count() == u8::MAX {
            prototypes.map.retain(|_, v| v.is_upgradable(mc));
        }

        prototypes
            .map
            .insert(PrototypeKey::of(prototype), mc.downgrade(*value));
    }

    /// Get a property transition, return [`None`] otherwise.
    #[allow(clippy::cloned_instead_of_copied)]
    pub(super) fn get_property(
        &self,
        key: &TransitionKey,
    ) -> Option<WeakGc<'static, SharedShapeInner>> {
        let this = self.inner.borrow();
        let transitions = this.properties.as_ref()?;
        transitions.map.get(key).cloned()
    }

    /// Get a prototype transition, return [`None`] otherwise.
    #[allow(clippy::cloned_instead_of_copied)]
    pub(super) fn get_prototype(
        &self,
        prototype: Option<&JsObject>,
    ) -> Option<WeakGc<'static, SharedShapeInner>> {
        let this = self.inner.borrow();
        let transitions = this.prototypes.as_ref()?;
        transitions.map.get(&PrototypeKey::of(prototype)).cloned()
    }

    /// Prunes the [`WeakGc`]s that have been garbage collected.
    pub(super) fn prune_property_transitions(
        this: &Write<Self>,
        mc: &boa_gc::MutationContext<'static>,
    ) {
        let mut this = field!(this, ForwardTransition, inner).borrow_mut();
        let Some(transitions) = this.properties.as_deref_mut() else {
            return;
        };

        transitions.insertion_count_since_prune = 0;
        transitions.map.retain(|_, v| v.is_upgradable(mc));
    }

    /// Prunes the [`WeakGc`]s that have been garbage collected.
    ///
    /// The insertion counter is intentionally left untouched, so that this
    /// opportunistic cleanup doesn't delay the periodic prune that would have
    /// happened anyway.
    pub(super) fn prune_prototype_transitions(
        this: &Write<Self>,
        mc: &boa_gc::MutationContext<'static>,
    ) {
        let mut this = field!(this, ForwardTransition, inner).borrow_mut();
        let Some(transitions) = this.prototypes.as_deref_mut() else {
            return;
        };

        transitions.map.retain(|_, v| v.is_upgradable(mc));
    }

    #[cfg(test)]
    pub(crate) fn property_transitions_count(&self) -> (usize, u8) {
        let this = self.inner.borrow();
        this.properties.as_ref().map_or((0, 0), |transitions| {
            (
                transitions.map.len(),
                transitions.insertion_count_since_prune,
            )
        })
    }

    #[cfg(test)]
    pub(crate) fn prototype_transitions_count(&self) -> (usize, u8) {
        let this = self.inner.borrow();
        this.prototypes.as_ref().map_or((0, 0), |transitions| {
            (
                transitions.map.len(),
                transitions.insertion_count_since_prune,
            )
        })
    }
}
