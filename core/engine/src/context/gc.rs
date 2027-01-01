use crate::{Context, vm::until_drop};
use boa_gc::HeapId;
use std::cell::RefCell;

impl Context {
    #[inline]
    #[must_use]
    pub(crate) fn mc(&self) -> &boa_gc::MutationContext<'static> {
        // SAFETY: the context drops every handle before its heap (`gc` is
        // its last field). Engine code keeps each handle in its own context,
        // and public handles check their heap.
        unsafe { self.gc.mc() }
    }

    pub(crate) fn heap_id(&self) -> HeapId {
        self.mc().heap_id()
    }

    /// Calls embedder code, which can replace the whole `Context` behind the
    /// `&mut` it gets. The engine's frames below hold unrooted handles into
    /// this heap, so it must come back, and dropping it meanwhile leaks it.
    ///
    /// # Panics
    ///
    /// If `f` returns with a different context.
    #[inline]
    pub(crate) fn lend<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let heap = self.heap_id();
        self.vm.lent_depth += 1;
        let mut context = until_drop(self, |context| context.vm.lent_depth -= 1);
        let result = f(&mut context);
        context.assert_returned(heap);
        result
    }

    /// [`lend`](Self::lend) for async code, whose heap its pinned job captures
    /// keep alive.
    pub(crate) async fn lend_async<R>(
        context: &RefCell<&mut Self>,
        f: impl AsyncFnOnce(&RefCell<&mut Self>) -> R,
    ) -> R {
        let heap = context.borrow().heap_id();
        let result = f(context).await;
        context.borrow().assert_returned(heap);
        result
    }

    #[inline]
    #[track_caller]
    pub(crate) fn assert_returned(&self, heap: HeapId) {
        assert!(
            self.heap_id() == heap,
            "a callback replaced the `Context` it was given"
        );
    }

    /// # Safety
    ///
    /// Every live handle must be reachable from the engine's roots (the VM, `kept_alive` and the
    /// root shape) or the root table, as at an instruction boundary of the dispatch loop.
    unsafe fn collect_from_roots(&mut self) {
        let vm = &self.vm;
        let kept_alive = &self.kept_alive;
        let root_shape = &self.root_shape;
        let data = &self.data;
        // SAFETY: upheld by the caller.
        unsafe {
            self.gc.collect_at_safepoint(|tracer| {
                tracer.trace_child(vm);
                tracer.trace_child(kept_alive);
                tracer.trace_child(root_shape);
                tracer.pinned(|tracer| data.trace_conservatively(tracer));
            });
        }
    }

    /// Collects if a collection is pending and only the outermost run is active: a Rust frame below
    /// a nested run may hold handles that tracing cannot see.
    #[expect(
        clippy::inline_always,
        reason = "the poll is on the interpreter's hot path; only the collection is out of line"
    )]
    #[inline(always)]
    pub(crate) fn safepoint(&mut self) {
        if self.gc.collect_requested() {
            self.safepoint_collect();
        }
    }

    #[cold]
    #[inline(never)]
    fn safepoint_collect(&mut self) {
        if !self.vm.safepoint_may_collect() {
            return;
        }
        // SAFETY: at an instruction boundary of the outermost run every live
        // handle is reachable from the roots: opcode handlers hold no `Gc`
        // across this point.
        unsafe { self.collect_from_roots() };
    }

    /// Runs a collection that reclaims everything unreachable.
    ///
    /// While a run of the dispatch loop, a host call or a native call is
    /// active (in a native function, say, or a host hook), a Rust frame below
    /// may hold handles the roots do not reach. Then it only requests one for
    /// the next safepoint of the outermost run, and returns
    /// [`Collected::Deferred`].
    #[inline]
    #[must_use]
    pub fn collect(&mut self) -> Collected {
        self.gc.request_collect();
        if self.vm.in_engine_code() {
            return Collected::Deferred;
        }
        // SAFETY: with no engine code below, every handle a Rust frame holds
        // is rooted.
        unsafe { self.collect_from_roots() };
        Collected::Ran
    }

    /// Requests a collection of `kind` at the next safepoint.
    #[inline]
    pub fn request_collect(&self, kind: CollectKind) {
        match kind {
            CollectKind::Any | CollectKind::Full => self.gc.request_collect(),
        }
    }

    /// The GC config this context's heap was built with, for building
    /// sibling contexts (such as agents) the same way.
    #[inline]
    #[must_use]
    pub fn gc_config(&self) -> boa_gc::GcConfig {
        self.gc.config()
    }
}

/// What [`Context::collect`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collected {
    /// The collection ran.
    Ran,
    /// Engine code was active below, so the collection runs at the next
    /// safepoint of the outermost run.
    Deferred,
}

/// Which collection [`Context::request_collect`] asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectKind {
    /// Whichever kind the collector picks.
    Any,
    /// One that reclaims everything unreachable. Every `windowed` collection
    /// does, so this is the same as [`CollectKind::Any`] today.
    Full,
}
