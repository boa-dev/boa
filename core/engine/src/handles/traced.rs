use std::fmt;

use boa_gc::{Finalize, Relocator, Trace, TracedRef, Tracer};

use super::{
    record::RecordRoot,
    value::{Primitive, SplitRooted},
};

use crate::{
    Context, JsObject, JsValue, Module,
    module::ModuleRepr,
    object::{ErasedObjectData, NativeObject, VTableObject},
    value,
};

mod slot {
    use crate::Context;

    pub trait Slot: Sized {
        type Slot: boa_gc::Trace + Clone + std::fmt::Debug;

        fn to_slot(&self, context: &Context) -> Self::Slot;

        fn from_slot(slot: &Self::Slot, context: &Context) -> Option<Self>;
    }
}

/// A rooted handle type that can be stored in a [`Traced`]: [`JsObject`],
/// [`JsValue`] and [`Module`].
pub trait TracedHandle: slot::Slot {}

impl<T: NativeObject> TracedHandle for JsObject<T> {}

impl<T: NativeObject> slot::Slot for JsObject<T> {
    type Slot = ObjectSlot<T>;

    fn to_slot(&self, context: &Context) -> ObjectSlot<T> {
        ObjectSlot(self.to_traced(context))
    }

    fn from_slot(slot: &ObjectSlot<T>, context: &Context) -> Option<Self> {
        Self::from_traced(&slot.0, context)
    }
}

pub struct ObjectSlot<T: NativeObject>(TracedRef<VTableObject<T>>);

impl<T: NativeObject> Clone for ObjectSlot<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: NativeObject> Copy for ObjectSlot<T> {}

impl<T: NativeObject> fmt::Debug for ObjectSlot<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<T: NativeObject> Finalize for ObjectSlot<T> {}

// SAFETY: forwards to the `TracedRef`.
unsafe impl<T: NativeObject> Trace for ObjectSlot<T> {
    fn trace(&self, tracer: &mut Tracer<'_>) {
        tracer.visit_traced(&self.0);
    }

    fn needs_finalize() -> bool {
        false
    }

    fn is_relocatable(&self) -> bool {
        true
    }
}

impl TracedHandle for JsValue {}

impl slot::Slot for JsValue {
    type Slot = TracedValue;

    fn to_slot(&self, context: &Context) -> TracedValue {
        match self.split() {
            SplitRooted::Primitive(primitive) => {
                TracedValue(SlotValue::Primitive(primitive.clone()))
            }
            SplitRooted::Object(object) => {
                TracedValue(SlotValue::Object(object.to_traced(context)))
            }
        }
    }

    fn from_slot(slot: &TracedValue, context: &Context) -> Option<Self> {
        match &slot.0 {
            SlotValue::Primitive(primitive) => Some(Self::from_primitive(primitive.clone())),
            SlotValue::Object(slot) => JsObject::from_traced(slot, context).map(Self::from),
        }
    }
}

impl TracedHandle for Module {}

impl slot::Slot for Module {
    type Slot = ModuleSlot;

    fn to_slot(&self, context: &Context) -> ModuleSlot {
        ModuleSlot(self.record().to_traced(context))
    }

    fn from_slot(slot: &ModuleSlot, context: &Context) -> Option<Self> {
        RecordRoot::from_traced(&slot.0, context).map(Self::from_record)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ModuleSlot(TracedRef<ModuleRepr>);

impl Finalize for ModuleSlot {}

// SAFETY: forwards to the `TracedRef`.
unsafe impl Trace for ModuleSlot {
    fn trace(&self, tracer: &mut Tracer<'_>) {
        tracer.visit_traced(&self.0);
    }

    fn needs_finalize() -> bool {
        false
    }

    fn is_relocatable(&self) -> bool {
        true
    }
}

#[derive(Clone, Debug)]
pub struct TracedValue(SlotValue);

#[derive(Clone, Debug)]
enum SlotValue {
    Primitive(Primitive),
    Object(TracedRef<VTableObject<ErasedObjectData>>),
}

// SAFETY: a primitive has no edges; the object edge lives in the weak table,
// reported through `visit_traced` and rewritten by the collector itself.
unsafe impl Trace for TracedValue {
    fn trace(&self, tracer: &mut Tracer<'_>) {
        if let SlotValue::Object(slot) = &self.0 {
            tracer.visit_traced(slot);
        }
    }

    fn run_finalizer(&self) {
        if let SlotValue::Primitive(primitive) = &self.0 {
            primitive.as_raw().run_finalizer();
        }
    }

    fn needs_finalize() -> bool {
        value::internal::JsValue::needs_finalize()
    }

    fn is_relocatable(&self) -> bool {
        true
    }

    fn relocate(&mut self, _: &mut Relocator<'_>) {}
}

/// A handle stored inside a GC-managed value: class data, closure captures,
/// `JsData` fields.
///
/// Its owner's `Trace` keeps the referent alive, and the collector follows
/// the referent when it moves. It is not a root: a cycle through a `Traced`
/// is collected. Off the heap (a Rust local, embedder state) nothing traces
/// it, so it does not keep the referent alive; [`root`](Self::root) then
/// panics once the referent is collected, instead of reading freed memory.
///
/// ```
/// # use boa_engine::{
/// #     Context, Finalize, JsData, JsObject, JsResult, Trace, Traced, context::Collected, js_string,
/// # };
/// #[derive(Trace, Finalize, JsData)]
/// struct Data {
///     target: Traced<JsObject>,
/// }
///
/// # fn main() -> JsResult<()> {
/// let context = &mut Context::default();
/// let target = JsObject::with_null_proto(context);
/// target.set(js_string!("x"), 1, true, context)?;
/// let data = Data { target: Traced::new(&target, context) };
/// let holder = JsObject::from_proto_and_data(context, None, data);
/// drop(target);
/// assert_eq!(context.collect(), Collected::Ran);
///
/// let target = holder.downcast_ref::<Data>().unwrap().target.root(context);
/// assert_eq!(target.get(js_string!("x"), context)?, 1.into());
/// # Ok(())
/// # }
/// ```
pub struct Traced<T: TracedHandle> {
    slot: T::Slot,
}

impl<T: TracedHandle> Traced<T> {
    /// Creates a traced copy of `handle`.
    ///
    /// # Panics
    ///
    /// If `handle` belongs to another context.
    #[must_use]
    pub fn new(handle: &T, context: &Context) -> Self {
        Self {
            slot: handle.to_slot(context),
        }
    }

    /// A rooted handle to the referent.
    ///
    /// # Panics
    ///
    /// If the referent was collected, or belongs to another context.
    #[must_use]
    #[track_caller]
    pub fn root(&self, context: &Context) -> T {
        self.try_root(context)
            .expect("Traced referent was collected")
    }

    /// [`root`](Self::root), or `None` if the referent was collected.
    #[must_use]
    pub fn try_root(&self, context: &Context) -> Option<T> {
        T::from_slot(&self.slot, context)
    }

    /// Points this at `handle`'s referent.
    ///
    /// # Panics
    ///
    /// If `handle` belongs to another context.
    pub fn set(&mut self, handle: &T, context: &Context) {
        self.slot = handle.to_slot(context);
    }
}

impl<T: TracedHandle> Clone for Traced<T> {
    fn clone(&self) -> Self {
        Self {
            slot: self.slot.clone(),
        }
    }
}

impl<T: TracedHandle> fmt::Debug for Traced<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Traced").field(&self.slot).finish()
    }
}

impl<T: TracedHandle> Finalize for Traced<T> {}

// SAFETY: forwards every operation to the slot.
unsafe impl<T: TracedHandle> Trace for Traced<T> {
    fn trace(&self, tracer: &mut Tracer<'_>) {
        self.slot.trace(tracer);
    }

    fn run_finalizer(&self) {
        self.slot.run_finalizer();
    }

    fn needs_finalize() -> bool {
        <T::Slot as Trace>::needs_finalize()
    }

    fn is_relocatable(&self) -> bool {
        self.slot.is_relocatable()
    }

    fn relocate(&mut self, relocator: &mut Relocator<'_>) {
        self.slot.relocate(relocator);
    }
}
