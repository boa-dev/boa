#![allow(unused_crate_dependencies)]
//! Dropping a context: its heap's own teardown, and the handles an embedder
//! still holds.

mod common;

use boa_engine::Source;
use common::new_context;

/// Tearing down a context whose heap holds a Map and a live Map iterator in
/// a cycle (through the realm) must finalize the iterator before the Map is
/// dropped: the iterator's finalizer unlocks the Map, so the other order
/// writes into freed memory.
#[test]
fn map_iterator_outlives_map_at_teardown() {
    for _ in 0..20 {
        let mut context = new_context();
        let result = context.eval(Source::from_bytes(
            "var it = new Map([[1, 11], [2, 22]])[Symbol.iterator](); it.next.call({});",
        ));
        assert!(result.is_err(), "`next` on a non-iterator must throw");
    }
}

/// Safe code cannot cause undefined behavior through the order in which it
/// drops, moves or swaps contexts and handles. CI also runs these under Miri,
/// which selects tests by the name `miri`.
mod miri {
    use std::{cell::RefCell, mem, rc::Rc};

    use boa_engine::{
        Context, JsObject, JsValue, Module, NativeFunction, Script, Source,
        context::{Collected, ContextBuilder},
        js_string,
        module::IdleModuleLoader,
        object::WeakJsObject,
        property::Attribute,
        realm::Realm,
    };

    /// A context that reads no file, which Miri's isolation forbids.
    fn context() -> Context {
        ContextBuilder::new()
            .module_loader(Rc::new(IdleModuleLoader))
            .build()
            .expect("context should build")
    }

    fn object(context: &mut Context, marker: i32) -> JsObject {
        let object = JsObject::with_null_proto(context);
        object
            .create_data_property_or_throw(js_string!("marker"), marker, context)
            .expect("the object is extensible");
        object
    }

    fn marker(object: &JsObject, context: &mut Context) -> JsValue {
        object
            .get(js_string!("marker"), context)
            .expect("a data property")
    }

    /// Every kind of handle, declared after the context so that it drops
    /// after it.
    #[expect(dead_code, reason = "the fields are held only to be dropped")]
    struct ContextFirst {
        context: Context,
        object: JsObject,
        value: JsValue,
        weak: WeakJsObject,
        realm: Realm,
        script: Script,
        module: Module,
    }

    #[test]
    fn handles_may_drop_after_their_context() {
        let mut context = context();
        let object = object(&mut context, 1);
        context
            .register_global_property(js_string!("held"), object.clone(), Attribute::all())
            .expect("the global is extensible");

        let held = ContextFirst {
            value: object.clone().into(),
            weak: WeakJsObject::new(&object, &context),
            realm: context.realm(),
            script: Script::parse(Source::from_bytes("held"), None, &mut context)
                .expect("a valid script"),
            module: Module::parse(
                Source::from_bytes("export const one = 1;"),
                None,
                &mut context,
            )
            .expect("a valid module"),
            object,
            context,
        };
        drop(held);
    }

    #[test]
    #[should_panic(expected = "root used after its GcContext was dropped")]
    fn using_a_handle_after_its_context_panics() {
        let mut context = context();
        let object = object(&mut context, 1);
        drop(context);
        drop(object.prototype());
    }

    /// Runs JavaScript, allocates and collects in `context`, whose heap holds
    /// `held`.
    fn assert_heap_works(context: &mut Context, held: &JsObject, expected: i32) {
        let fresh = object(context, 10);
        let dropped = object(context, 20);
        let weak = WeakJsObject::new(&dropped, context);
        drop(dropped);

        assert_eq!(context.collect(), Collected::Ran);

        assert!(!weak.is_upgradable(context), "garbage is collected");
        assert_eq!(marker(held, context), JsValue::from(expected));
        assert_eq!(marker(&fresh, context), JsValue::from(10));
        let sum = context
            .eval(Source::from_bytes("[1, 2, 3].reduce((a, b) => a + b)"))
            .expect("the script runs");
        assert_eq!(sum, JsValue::from(6));
    }

    #[test]
    fn heaps_work_after_their_contexts_are_swapped_and_moved() {
        let (mut a, mut b) = (context(), context());
        let (from_a, from_b) = (object(&mut a, 1), object(&mut b, 2));

        mem::swap(&mut a, &mut b);
        let mut boxed = Box::new(a);

        assert_heap_works(&mut b, &from_a, 1);
        assert_heap_works(&mut boxed, &from_b, 2);

        // Dropping one context leaves the other's heap alone.
        drop(b);
        assert_heap_works(&mut boxed, &from_b, 2);
    }

    thread_local!(static OTHER: RefCell<Option<Context>> = const { RefCell::new(None) });

    fn swap(context: &mut Context) {
        OTHER.with_borrow_mut(|other| mem::swap(context, other.as_mut().expect("a context")));
    }

    /// A callback may use another context in place of the one it was given, if
    /// it puts the original back; `replaced_context.rs` has the other cases.
    #[test]
    fn a_callback_may_swap_its_context_and_swap_it_back() {
        let mut context = context();
        OTHER.set(Some(self::context()));
        let function = NativeFunction::from_fn_ptr(|_, _, context| {
            swap(context);
            let held = object(context, 7);
            assert_heap_works(context, &held, 7);
            swap(context);
            Ok(JsValue::from(5))
        });
        context
            .register_global_callable(js_string!("swap"), 0, function)
            .expect("the global is extensible");
        let held = object(&mut context, 1);

        let result = context.eval(Source::from_bytes("const o = { x: 1 }; swap() + o.x"));

        assert_eq!(result.expect("the script runs"), JsValue::from(6));
        assert_heap_works(&mut context, &held, 1);
        drop(OTHER.take());
    }
}
