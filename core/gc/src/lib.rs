//! Boa's **`boa_gc`** crate implements a garbage collector.
//!
//! # Crate Overview
//! **`boa_gc`** is a mark-sweep garbage collector that implements a [`Trace`] and [`Finalize`] trait
//! for garbage collected values.
//!
//! # Backends
//! By default `boa_gc` runs its own collector. The `oscars_backend` feature
//! switches it to the `windowed` collector of oscars instead, unless the
//! `boa_gc_backend` feature is also on, which wins.
#![doc = include_str!("../ABOUT.md")]
#![doc(
    html_logo_url = "https://raw.githubusercontent.com/boa-dev/boa/main/assets/logo_black.svg",
    html_favicon_url = "https://raw.githubusercontent.com/boa-dev/boa/main/assets/logo_black.svg"
)]
#![cfg_attr(not(test), forbid(clippy::unwrap_used))]
#![allow(
    clippy::module_name_repetitions,
    clippy::redundant_pub_crate,
    clippy::let_unit_value
)]
#![cfg_attr(
    all(feature = "oscars_backend", feature = "boa_gc_backend"),
    allow(unused_crate_dependencies)
)]

#[cfg(not(all(feature = "oscars_backend", not(feature = "boa_gc_backend"))))]
extern crate self as boa_gc;

#[cfg(not(all(feature = "oscars_backend", not(feature = "boa_gc_backend"))))]
mod boa_allocator;
#[cfg(not(all(feature = "oscars_backend", not(feature = "boa_gc_backend"))))]
mod cell;
#[cfg(not(all(feature = "oscars_backend", not(feature = "boa_gc_backend"))))]
mod pointers;
#[cfg(all(
    feature = "gc-stats",
    not(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))
))]
mod stats;
#[cfg(not(all(feature = "oscars_backend", not(feature = "boa_gc_backend"))))]
mod trace;

#[cfg(not(all(feature = "oscars_backend", not(feature = "boa_gc_backend"))))]
pub(crate) mod internals;

#[cfg(not(all(feature = "oscars_backend", not(feature = "boa_gc_backend"))))]
pub use crate::trace::{Finalize, Trace, Tracer};
#[cfg(not(all(feature = "oscars_backend", not(feature = "boa_gc_backend"))))]
pub use boa_allocator::*;
pub use boa_macros::{Finalize, Trace};
#[cfg(not(all(feature = "oscars_backend", not(feature = "boa_gc_backend"))))]
pub use cell::{GcRef, GcRefCell, GcRefMut};
#[cfg(not(all(feature = "oscars_backend", not(feature = "boa_gc_backend"))))]
pub use internals::GcBox;
#[cfg(not(all(feature = "oscars_backend", not(feature = "boa_gc_backend"))))]
pub use pointers::{Ephemeron, Gc, GcErased, WeakGc, WeakMap};
#[cfg(all(
    feature = "gc-stats",
    not(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))
))]
pub use stats::{GcStats, reset_stats, stats};

#[cfg(all(
    test,
    not(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))
))]
mod test;

#[cfg(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))]
pub mod config;
#[cfg(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))]
pub mod context;
#[cfg(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))]
pub use config::{CollectTrigger, GcConfig};
#[cfg(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))]
pub use context::GcContext;

#[cfg(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))]
pub(crate) use oscars::collectors::windowed as backend;

// Only `boa_gc`'s own collector uses `hashbrown`.
#[cfg(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))]
use hashbrown as _;

// Traits come from the collector module, not the `oscars::windowed` facade:
// it also re-exports derive macros under the same names, which would collide
// with `boa_macros`'.
#[cfg(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))]
pub use backend::{
    EdgeStack, Ephemeron, Finalize, Gc, GcCell, GcRef, GcRefCell, GcRefMut, GcStats, HeapId,
    MutationContext, ObjectId, PersistentRoot, PersistentWeak, Relocator, Root, RootHandle,
    RootPin, Rootable, Trace, TracedRef, Tracer, Weak as WeakGc, WeakMap, WeakSet, Write, field,
    unsize, variant,
};

#[cfg(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))]
/// Re-export [`typeid::of`].
///
/// Computes a [`std::any::TypeId`] compatible value for `T` without requiring `T: 'static`.
/// oscars collectors use this to stamp `GcBox` at allocation, ensuring consistent
/// type comparisons.
pub use typeid::of as type_id_of;

#[cfg(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))]
/// Implements an empty `Trace` trait for the specified types.
///
/// The type owns nothing traced, so `needs_finalize` reports its own
/// `Finalize::custom()`: a hand-written `impl Finalize` with an empty body
/// should return `false` from `custom`.
#[macro_export]
macro_rules! empty_trace {
    () => {
        #[inline]
        fn trace(&self, _tracer: &mut $crate::Tracer<'_>) {}

        #[inline]
        fn is_relocatable(&self) -> bool {
            true
        }

        #[inline]
        fn run_finalizer(&self) {
            $crate::Finalize::finalize(self);
        }

        #[inline]
        fn needs_finalize() -> bool
        where
            Self: Sized,
        {
            <Self as $crate::Finalize>::custom()
        }
    };
    ($($T:ty),* $(,)?) => {
        $(
            unsafe impl $crate::Trace for $T {
                $crate::empty_trace!();
            }
        )*
    };
}

#[cfg(all(feature = "oscars_backend", not(feature = "boa_gc_backend")))]
/// Macro for custom trace.
///
/// `$body` calls `$mark` on every traced value of `$this`. The same body
/// runs the finalizers of those values: `run_finalizer` is
/// `Finalize::finalize` followed by `finalize_fields`, which runs each
/// marked value's `run_finalizer`.
///
/// `needs_finalize` is `true` by default. With
/// `needs_finalize: <expr>` before the body, it is
/// `Finalize::custom() || <expr>`, where `<expr>` must be `true` whenever
/// any marked value's type needs finalizing.
#[macro_export]
macro_rules! custom_trace {
    ($this:ident, $mark:ident, needs_finalize: $needs:expr, $body:expr) => {
        $crate::custom_trace!(@trace $this, $mark, $body);

        #[inline]
        fn needs_finalize() -> bool
        where
            Self: Sized,
        {
            <Self as $crate::Finalize>::custom() || $needs
        }
    };
    ($this:ident, $mark:ident, $body:expr) => {
        $crate::custom_trace!(@trace $this, $mark, $body);

        #[inline]
        fn needs_finalize() -> bool
        where
            Self: Sized,
        {
            true
        }
    };
    (@trace $this:ident, $mark:ident, $body:expr) => {
        #[inline]
        fn trace(&self, tracer: &mut $crate::Tracer<'_>) {
            let mut $mark = |it: &dyn $crate::Trace| {
                $crate::Trace::trace(it, tracer);
            };
            let $this = self;
            $body
        }

        #[inline]
        fn run_finalizer(&self) {
            $crate::Finalize::finalize(self);
            $crate::Trace::finalize_fields(self);
        }

        #[inline]
        fn finalize_fields(&self) {
            let $mark = |it: &dyn $crate::Trace| {
                $crate::Trace::run_finalizer(it);
            };
            let $this = self;
            $body
        }
    };
}
