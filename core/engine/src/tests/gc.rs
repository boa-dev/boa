//! Collector behaviour seen from the engine: rooting, pinning and allocation sites.

use std::{cell::Cell, rc::Rc};

use boa_gc::{Finalize, Trace};

use super::{allocate_garbage, collect_at_safepoint, marked_object, small_pages_context};
use crate::{
    Context, JsData, Source, context::CollectKind, handles::Traced, js_string,
    object::WeakJsObject, value::internal::JsValue,
};

/// Requests a collection, then runs an allocating `eval` whose safepoints
/// take it.
pub(super) fn churn(context: &mut Context) {
    let collections = context.gc.collection_count();
    context.request_collect(CollectKind::Any);
    context
        .eval(Source::from_bytes(
            "let keep = [];
             for (let i = 0; i < 20000; i++) {
                 keep.push({ i });
                 if (keep.length > 1000) keep = [];
             }",
        ))
        .expect("allocating eval");
    assert!(
        context.gc.collection_count() > collections,
        "no collection ran"
    );
}

pub(super) fn marker_of(object: &crate::JsObject, context: &mut Context) -> crate::JsValue {
    object
        .get(js_string!("marker"), context)
        .expect("read marker")
}

/// Runs a full collection over a heap with garbage on both sides of a fresh
/// object.
pub(super) fn collect_over_garbage(context: &mut Context) {
    let _witness = marked_object(-1, context);
    allocate_garbage(context, 400);
    collect_at_safepoint(context);
}

/// An embedder holds a `JsObject` that no JavaScript value references in a
/// Rust local, across an `eval` that collects, and then uses it.
///
/// Run with `OSCARS_POISON_FREED=1`: a collected object then panics by type
/// name on use instead of being silently reused.
#[test]
fn embedder_held_object_survives_collection() {
    let context = &mut Context::default();
    let object = crate::JsObject::with_null_proto(context);
    object
        .set(js_string!("marker"), 42, true, context)
        .expect("define marker");

    let collections = context.gc.collection_count();
    context.request_collect(CollectKind::Any);
    context
        .eval(Source::from_bytes(
            "let keep = [];
             for (let i = 0; i < 100000; i++) {
                 keep.push({ i });
                 if (keep.length > 1000) keep = [];
             }",
        ))
        .expect("allocating eval");
    assert!(
        context.gc.collection_count() > collections,
        "the eval must collect for this test to mean anything"
    );

    assert_eq!(marker_of(&object, context), crate::JsValue::from(42));
}

/// Each clone of a handle roots the object until it drops.
#[test]
fn clone_and_drop_add_and_remove_roots() {
    let context = &mut Context::default();
    let base = context.gc.root_count();
    let object = crate::JsObject::with_null_proto(context);
    let weak = WeakJsObject::new(&object, context);
    let clone = object.clone();
    let value = crate::JsValue::from(clone.clone());

    drop(object);
    collect_at_safepoint(context);
    assert!(weak.is_upgradable(context), "the clones root the object");
    drop(clone);
    collect_at_safepoint(context);
    assert!(weak.is_upgradable(context), "the value roots the object");
    drop(value);
    collect_at_safepoint(context);
    assert!(
        weak.upgrade(context).is_none(),
        "a dropped clone still roots the object"
    );
    assert_eq!(context.gc.root_count(), base, "a root leaked");
}

#[test]
#[should_panic(expected = "root used in a different GcContext")]
fn using_a_handle_with_another_context_panics() {
    let first = &mut Context::default();
    let second = &mut Context::default();
    let object = crate::JsObject::with_null_proto(first);
    drop(object.get(js_string!("marker"), second));
}

#[test]
#[should_panic(expected = "root used after its GcContext was dropped")]
fn using_a_handle_after_its_context_panics() {
    let context = Context::default();
    let object = crate::JsObject::with_null_proto(&context);
    drop(context);
    let _ = object.is_callable();
}

/// Sets its flag when finalized.
#[derive(Debug, Trace, JsData)]
struct FinalizeFlag(#[unsafe_ignore_trace] Rc<Cell<bool>>);

impl Finalize for FinalizeFlag {
    fn finalize(&self) {
        self.0.set(true);
    }
}

/// An embedder's object in a realm's host-defined data is finalized when
/// the realm dies with its context.
#[test]
fn host_defined_data_is_finalized() {
    let finalized = Rc::new(Cell::new(false));
    let mut context = Context::default();
    let realm = context.create_realm().expect("create realm");
    realm
        .host_defined_mut()
        .insert(FinalizeFlag(finalized.clone()));
    drop(realm);

    drop(context);
    assert!(finalized.get(), "the host-defined finalizer did not run");
}

/// A realm nothing references dies while its context lives: its
/// host-defined data is finalized and its intrinsics die.
#[test]
fn unreachable_realm_is_collected() {
    let finalized = Rc::new(Cell::new(false));
    let mut context = Context::default();
    let realm = context.create_realm().expect("create realm");
    realm
        .host_defined_mut()
        .insert(FinalizeFlag(finalized.clone()));
    let object_constructor = WeakJsObject::new(
        &realm.intrinsics().constructors().object().constructor(),
        &context,
    );
    drop(realm);

    collect_at_safepoint(&mut context);
    assert!(
        object_constructor.upgrade(&context).is_none(),
        "the dropped realm's intrinsics are alive"
    );
    assert!(finalized.get(), "the dropped realm was not collected");
}

/// A `custom_trace!` type with its own finalizer, which also marks a value
/// with a finalizer.
struct CustomTraced {
    finalized: Rc<Cell<bool>>,
    marked: FinalizeFlag,
}

// SAFETY: `marked` holds no `Gc`, and is marked anyway.
unsafe impl Trace for CustomTraced {
    boa_gc::custom_trace!(this, mark, mark(&this.marked));
}

impl Finalize for CustomTraced {
    fn finalize(&self) {
        self.finalized.set(true);
    }
}

#[derive(Trace, Finalize)]
struct HoldsCustomTraced {
    inner: CustomTraced,
}

/// A `custom_trace!` field of a derived type runs its own finalizer and
/// those of the values it marks.
#[test]
fn custom_trace_field_is_finalized() {
    let own = Rc::new(Cell::new(false));
    let marked = Rc::new(Cell::new(false));
    let context = &mut Context::default();
    let _ = context.mc().alloc(HoldsCustomTraced {
        inner: CustomTraced {
            finalized: own.clone(),
            marked: FinalizeFlag(marked.clone()),
        },
    });

    collect_at_safepoint(context);
    assert!(own.get(), "the field's own finalizer did not run");
    assert!(marked.get(), "the field's marked value was not finalized");
}

/// An `empty_trace!` type with its own finalizer.
struct EmptyTraced(Rc<Cell<bool>>);

// SAFETY: holds no `Gc`.
unsafe impl Trace for EmptyTraced {
    boa_gc::empty_trace!();
}

impl Finalize for EmptyTraced {
    fn finalize(&self) {
        self.0.set(true);
    }
}

#[derive(Trace, Finalize)]
struct HoldsEmptyTraced {
    inner: EmptyTraced,
}

/// An `empty_trace!` field of a derived type runs its own finalizer.
#[test]
fn empty_trace_field_is_finalized() {
    let finalized = Rc::new(Cell::new(false));
    let context = &mut Context::default();
    let _ = context.mc().alloc(HoldsEmptyTraced {
        inner: EmptyTraced(finalized.clone()),
    });

    collect_at_safepoint(context);
    assert!(finalized.get(), "the field's finalizer did not run");
}

#[derive(Debug, Trace, Finalize, JsData)]
struct Holder {
    target: Option<Traced<crate::JsObject>>,
}

/// Points the `Holder` in `holder` at `target`.
fn hold(holder: &crate::JsObject, target: &crate::JsObject, context: &Context) {
    holder.downcast_mut::<Holder>().expect("a holder").target = Some(Traced::new(target, context));
}

/// A `Traced` is traced by its owner, not rooted: a cycle through one is
/// collected.
#[test]
fn traced_cycle_is_collected() {
    let context = &mut Context::default();
    let holder = crate::JsObject::from_proto_and_data(context, None, Holder { target: None });
    hold(&holder, &holder, context);
    let weak = WeakJsObject::new(&holder, context);

    collect_at_safepoint(context);
    assert!(
        weak.is_upgradable(context),
        "the root keeps the cycle alive"
    );

    drop(holder);
    collect_at_safepoint(context);
    assert!(
        weak.upgrade(context).is_none(),
        "the cycle was not collected"
    );
}

/// A referent only a `Traced` reaches stays alive.
#[test]
fn traced_keeps_its_referent() {
    let context = &mut small_pages_context();
    let holder = crate::JsObject::from_proto_and_data(context, None, Holder { target: None });
    let target = marked_object(42, context);
    hold(&holder, &target, context);
    drop(target);

    collect_at_safepoint(context);

    let target = holder
        .downcast_ref::<Holder>()
        .expect("a holder")
        .target
        .as_ref()
        .expect("a target")
        .root(context);
    assert_eq!(marker_of(&target, context), crate::JsValue::from(42));
}

/// Off the heap nothing traces a `Traced`: its referent is collected, and
/// rooting it then reports that instead of reading freed memory.
#[test]
fn untraced_traced_lets_its_referent_die() {
    let context = &mut Context::default();
    let object = crate::JsObject::with_null_proto(context);
    let traced = Traced::new(&object, context);
    let weak = WeakJsObject::new(&object, context);
    drop(object);

    collect_at_safepoint(context);
    assert!(weak.upgrade(context).is_none());
    assert!(traced.try_root(context).is_none());
}

/// Dropping the context under a live borrow guard leaks the heap instead
/// of destroying the borrowed object. Run with `OSCARS_POISON_FREED=1`.
#[test]
fn borrow_outliving_its_context_leaks_the_heap() {
    let context = Context::default();
    let object = crate::JsObject::with_null_proto(&context);
    let guard = object.borrow();
    drop(context);
    assert!(guard.prototype().is_none());
}

/// The identity of the empty code block every native frame runs. Reads a dead
/// identity once the slot is freed.
fn empty_code_block_identity(context: &Context) -> boa_gc::ObjectId {
    context.vm.empty_code_block.clone().identity()
}

/// Runs `source`, collects, then drains the job queue while `gc()` requests a
/// collection at every 100th resume. Each resume runs below the native frame
/// of an await continuation, so those collections trace a native frame.
fn resume_async_after_collection(source: &str, result: &str, expected: i32) {
    let context = &mut small_pages_context();
    let gc = crate::NativeFunction::internal_from_copy_closure(context.mc(), |_, _, context| {
        context.request_collect(CollectKind::Any);
        Ok(JsValue::undefined())
    });
    context
        .internal_register_global_callable(js_string!("gc"), 0, gc)
        .expect("register gc");
    let identity = empty_code_block_identity(context);
    context.eval(Source::from_bytes(source)).expect("script");
    collect_at_safepoint(context);
    context.run_jobs().expect("jobs");
    assert_eq!(empty_code_block_identity(context), identity);
    let value = context.eval(Source::from_bytes(result)).expect("result");
    assert_eq!(value.as_number(), Some(f64::from(expected)));
}

#[test]
fn async_function_resumes_after_collection() {
    resume_async_after_collection(
        r#"
            var result;
            async function step(i) { const o = { i }; await null; return o.i; }
            async function loop(n) {
                let sum = 0;
                for (let i = 0; i < n; i++) {
                    sum += await step(i);
                    if (i % 100 === 0) gc();
                }
                return sum;
            }
            loop(2000).then((v) => { result = v; });
        "#,
        "result",
        1_999_000,
    );
}

#[test]
fn async_generator_resumes_after_collection() {
    resume_async_after_collection(
        r#"
            var result;
            async function* produce(n) {
                for (let i = 0; i < n; i++) {
                    await null;
                    if (i % 100 === 0) gc();
                    yield { i };
                }
            }
            (async () => {
                let s = 0;
                for await (const v of produce(1000)) s += v.i;
                result = s;
            })();
        "#,
        "result",
        499_500,
    );
}
