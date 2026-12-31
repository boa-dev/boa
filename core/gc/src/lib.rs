//! Boa's **`boa_gc`** crate implements a garbage collector.
//!
//! # Crate Overview
//! **`boa_gc`** is a mark-sweep garbage collector that implements a [`Trace`] and [`Finalize`] trait
//! for garbage collected values.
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
#![allow(missing_docs)]

// `boa_string` implements the GC traits for `JsString` behind its `oscars`
// feature; the `boa_string` feature only enables them.
#[cfg(feature = "boa_string")]
use boa_string as _;

pub mod context;
pub use context::GcContext;

pub mod config;
#[cfg(feature = "diagnostics")]
mod diagnostics;
pub use config::{CollectTrigger, GcConfig};

pub use boa_macros::{Finalize, Trace};

pub(crate) use oscars::collectors::windowed as backend;

// Traits come from the collector module, not the `oscars::windowed` facade:
// it also re-exports derive macros under the same names, which would collide
// with `boa_macros`'.
pub use backend::{
    EdgeStack, Ephemeron, Finalize, Gc, GcCell, GcRef, GcRefCell, GcRefMut, GcStats, HeapId,
    MutationContext, ObjectId, PersistentRoot, PersistentWeak, Relocator, Root, RootHandle,
    RootPin, Rootable, Trace, TracedRef, Tracer, Weak as WeakGc, WeakMap, WeakSet, Write, field,
    unsize, variant,
};

/// Re-export [`typeid::of`].
///
/// Computes a [`std::any::TypeId`] compatible value for `T` without requiring `T: 'static`.
/// oscars collectors use this to stamp `GcBox` at allocation, ensuring consistent
/// type comparisons.
pub use typeid::of as type_id_of;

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
