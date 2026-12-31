//! The GC context: owner of the heap, and the only source of mutation
//! windows.

pub use crate::backend::MutationContext;
use crate::config::GcConfig;

/// Owns a garbage-collected heap.
///
/// There is deliberately **no** way to manufacture a [`MutationContext`] out
/// of thin air: the only window comes from [`GcContext::mc`], and collection
/// only happens at a safepoint. That is what lets a `Gc` be a plain `Copy` tag with
/// no reference counting.
#[derive(Debug)]
pub struct GcContext {
    heap: crate::backend::DetachedContext,
    config: GcConfig,
}

impl Default for GcContext {
    fn default() -> Self {
        Self::new()
    }
}

impl GcContext {
    /// A context with the default [`GcConfig`].
    #[must_use]
    pub fn new() -> Self {
        Self::with_config(GcConfig::default())
    }

    /// A context whose heap is built from `config`.
    #[must_use]
    pub fn with_config(config: GcConfig) -> Self {
        let mut heap = crate::backend::GcContext::with_config(config.collector);
        heap.set_collect_trigger(config.collect_trigger);
        // SAFETY: the window's handles live in the engine's values, which the
        // engine drops before this context. Collection while the window is
        // open goes through `collect_at_safepoint`, which traces the engine's
        // roots.
        let heap = unsafe { crate::backend::DetachedContext::new(heap) };
        Self { heap, config }
    }

    /// The long-lived mutation window.
    ///
    /// Its `'static` brand does not tie a handle to this heap: the compiler
    /// cannot keep a handle from outliving it or reaching another heap, so
    /// the call takes `unsafe`:
    ///
    /// ```compile_fail,E0133
    /// let heap = boa_gc::GcContext::new();
    /// let _ = heap.mc().alloc(0_u64);
    /// ```
    ///
    /// # Safety
    ///
    /// No handle allocated through the window, or derived from one, may be
    /// used after this context drops, nor be stored in or traced from
    /// another heap.
    #[inline]
    #[must_use]
    pub unsafe fn mc(&self) -> &MutationContext<'static> {
        self.heap.mc()
    }

    /// Collects, tracing the engine's own roots.
    ///
    /// # Safety
    /// Every live `Gc` must be reachable from the root table or
    /// `trace_roots`. Call only at a VM safepoint.
    pub unsafe fn collect_at_safepoint<F>(&self, trace_roots: F)
    where
        F: FnOnce(&mut crate::backend::Tracer<'_>),
    {
        // SAFETY: upheld by the caller.
        unsafe { self.heap.collect_at_safepoint(trace_roots) }
    }

    /// The config this context was built with.
    #[inline]
    #[must_use]
    pub fn config(&self) -> GcConfig {
        self.config
    }

    /// Requests a collection at the next safepoint.
    pub fn request_collect(&self) {
        self.heap.heap().request_collect();
    }

    /// Whether a collection is pending.
    #[inline]
    #[must_use]
    pub fn collect_requested(&self) -> bool {
        self.heap.heap().collect_requested()
    }

    /// Collection counts, pauses and heap size.
    #[must_use]
    pub fn gc_stats(&self) -> crate::GcStats {
        self.heap.heap().gc_stats()
    }

    /// Number of collections run so far.
    #[must_use]
    pub fn collection_count(&self) -> usize {
        self.heap.heap().collections()
    }

    /// Number of registered roots: one per live rooted handle.
    #[must_use]
    pub fn root_count(&self) -> usize {
        self.heap.heap().root_count()
    }
}

/// Prints the collector's report. The heap drops after it, and is leaked
/// instead while a pinned root is alive.
#[cfg(feature = "diagnostics")]
impl Drop for GcContext {
    fn drop(&mut self) {
        crate::diagnostics::print_report(self.heap.heap());
    }
}
