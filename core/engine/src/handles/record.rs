use std::{
    fmt,
    hash::{Hash, Hasher},
};

use boa_gc::{Gc, Root, RootPin, TracedRef};

use crate::{Context, module, realm, script};

pub(crate) trait RecordHandle: Clone {
    type Inner;

    fn from_gc(gc: Gc<'static, Self::Inner>) -> Self;

    fn gc(&self) -> Gc<'static, Self::Inner>;
}

impl RecordHandle for realm::internal::Realm {
    type Inner = realm::Inner;

    fn from_gc(gc: Gc<'static, Self::Inner>) -> Self {
        Self::from_gc(gc)
    }

    fn gc(&self) -> Gc<'static, Self::Inner> {
        self.gc()
    }
}

impl RecordHandle for script::internal::Script {
    type Inner = script::Inner;

    fn from_gc(gc: Gc<'static, Self::Inner>) -> Self {
        Self::from_gc(gc)
    }

    fn gc(&self) -> Gc<'static, Self::Inner> {
        self.gc()
    }
}

impl RecordHandle for module::internal::Module {
    type Inner = module::ModuleRepr;

    fn from_gc(gc: Gc<'static, Self::Inner>) -> Self {
        Self::from_gc(gc)
    }

    fn gc(&self) -> Gc<'static, Self::Inner> {
        self.gc()
    }
}

pub(crate) struct RecordRoot<R: RecordHandle>(Root<'static, R::Inner>);

impl<R: RecordHandle> RecordRoot<R> {
    pub(crate) fn new(record: &R, context: &Context) -> Self {
        Self(context.mc().root(record.gc()))
    }

    pub(crate) fn reached_from<A>(anchor: &Root<'static, A>, record: &R) -> Self {
        // SAFETY: a record reached through another heap value belongs to its
        // context.
        Self(unsafe { anchor.root_in_same_context(record.gc()) })
    }

    pub(crate) fn anchor(&self) -> &Root<'static, R::Inner> {
        &self.0
    }

    pub(crate) fn pin(&self) -> RootPin<'_> {
        self.0.as_handle().pin()
    }

    pub(crate) fn raw(&self) -> R {
        R::from_gc(self.0.get_detached())
    }

    pub(crate) fn raw_in(&self, context: &Context) -> R {
        R::from_gc(self.0.get_in(context.mc()))
    }

    pub(crate) fn to_traced(&self, context: &Context) -> TracedRef<R::Inner> {
        context.mc().traced_ref(self.raw_in(context).gc())
    }

    pub(crate) fn from_traced(slot: &TracedRef<R::Inner>, context: &Context) -> Option<Self> {
        slot.root(context.mc()).map(Self)
    }
}

impl<R: RecordHandle> Clone for RecordRoot<R> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<R: RecordHandle> PartialEq for RecordRoot<R> {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_handle().heap_id() == other.0.as_handle().heap_id()
            && self.raw().gc().identity() == other.raw().gc().identity()
    }
}

impl<R: RecordHandle> Eq for RecordRoot<R> {}

impl<R: RecordHandle> Hash for RecordRoot<R> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.raw().gc().identity().hash(state);
    }
}

impl<R: RecordHandle + fmt::Debug> fmt::Debug for RecordRoot<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.raw(), f)
    }
}
