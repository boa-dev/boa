//! Records, descriptors and errors held across collections, and what they
//! hold collected once they are dropped.

use std::{cell::RefCell, collections::HashSet, path::Path, rc::Rc};

use boa_gc::{Finalize, Trace};

use super::gc::marker_of;
use super::{allocate_garbage, collect_at_safepoint, marked_object, small_pages_context};

use crate::{
    Context, JsData, Source,
    builtins::promise::PromiseState,
    context::CollectKind,
    handles::PropertyDescriptor,
    js_string,
    module::{ModuleLoader, ModuleRequest},
    object::WeakJsObject,
};
use crate::{JsError, JsNativeError, JsValue, Module, Referrer, Script};

/// Serves modules from source text, parsing each on request and keeping
/// none, so it holds no unrooted module across a collection.
struct SourceLoader {
    sources: Vec<(&'static str, &'static str)>,
}

impl ModuleLoader for SourceLoader {
    fn load_imported_module(
        self: Rc<Self>,
        _referrer: Referrer,
        request: ModuleRequest,
        context: &RefCell<&mut Context>,
    ) -> impl Future<Output = crate::JsResult<Module>> {
        let result = (|| {
            let specifier = request.specifier().to_std_string_escaped();
            let source = self
                .sources
                .iter()
                .find(|(name, _)| *name == specifier)
                .map(|(_, source)| *source)
                .ok_or_else(|| crate::js_error!(TypeError: "no module `{}`", specifier))?;
            Module::parse(Source::from_bytes(source), None, &mut context.borrow_mut())
        })();

        async { result }
    }
}

/// `examples/src/bin/modules.rs` over small pages: the module and the
/// promise for its evaluation are held across `run_jobs` and a collection,
/// then used. Once dropped, its namespace and exports are collected.
#[test]
#[expect(
    clippy::mutable_key_type,
    reason = "`Hash` and `Eq` read only the identity, not the root table"
)]
fn module_evaluates_across_run_jobs_with_collection() {
    const MAIN: &str = r#"
        import { pyth } from "./trig.mjs";
        import * as ops from "./operations.mjs";

        export let result = pyth(3, 4);
        export function mix(a, b) {
            return ops.sum(ops.mult(a, ops.sub(b, a)), 10);
        }
    "#;
    const TRIG: &str = r#"
        import { sum, mult } from "./operations.mjs";
        export function pyth(a, b) {
            return Math.sqrt(sum(mult(a, a), mult(b, b)));
        }
    "#;
    const OPERATIONS: &str = r"
        export function sum(a, b) { return a + b; }
        export function sub(a, b) { return a - b; }
        export function mult(a, b) { return a * b; }
    ";

    let loader = Rc::new(SourceLoader {
        sources: vec![("./trig.mjs", TRIG), ("./operations.mjs", OPERATIONS)],
    });
    let context = &mut Context::builder()
        .module_loader(loader)
        .gc_config(super::small_pages())
        .build()
        .expect("context");

    allocate_garbage(context, 200);
    let module = Module::parse(
        Source::from_reader(MAIN.as_bytes(), Some(Path::new("./main.mjs"))),
        None,
        context,
    )
    .expect("parse main");
    let modules: HashSet<Module> = HashSet::from([module.clone()]);
    let promise = module.load_link_evaluate(context);

    let collections = context.gc.collection_count();
    context.request_collect(CollectKind::Full);
    context.run_jobs().expect("run jobs");
    assert!(
        context.gc.collection_count() > collections,
        "run_jobs did not collect"
    );
    allocate_garbage(context, 400);
    collect_at_safepoint(context);

    assert_eq!(
        promise.state(),
        PromiseState::Fulfilled(JsValue::undefined())
    );
    assert!(
        modules.contains(&module),
        "a moved module must still be found"
    );
    assert_eq!(module.realm(), context.realm());
    assert_eq!(module.path().as_deref(), Some(Path::new("./main.mjs")));

    let namespace = module.namespace(context);
    collect_at_safepoint(context);
    assert_eq!(
        namespace.get(js_string!("result"), context),
        Ok(JsValue::from(5))
    );
    assert_eq!(
        module.get_value(js_string!("result"), context),
        Ok(5.into())
    );
    let mix = namespace
        .get(js_string!("mix"), context)
        .expect("read mix")
        .as_callable()
        .expect("mix is a function");
    assert_eq!(
        mix.call(&JsValue::undefined(), &[5.into(), 10.into()], context),
        Ok(JsValue::from(35))
    );
    let typed_mix = module
        .get_typed_fn::<(i32, i32), i32>(js_string!("mix"), context)
        .expect("mix is a function");
    assert_eq!(typed_mix.call(context, (1, 2)), Ok(11));

    let weak_namespace = WeakJsObject::new(&namespace, context);
    let weak_mix = WeakJsObject::new(&mix, context);
    drop((module, modules, promise, namespace, mix, typed_mix));
    collect_at_safepoint(context);
    assert!(!weak_namespace.is_upgradable(context));
    assert!(!weak_mix.is_upgradable(context));
}

/// A descriptor built from rooted handles keeps them alive across a
/// collection, defines the property, and reads back equal.
#[test]
fn descriptor_round_trips() {
    let context = &mut small_pages_context();
    let get_own_property_descriptor = context
        .eval(Source::from_bytes("Object.getOwnPropertyDescriptor"))
        .expect("read getOwnPropertyDescriptor")
        .as_callable()
        .expect("a function");
    let getter = context
        .eval(Source::from_bytes("(function () { return this.marker; })"))
        .expect("create getter");

    let value = marked_object(7, context);
    let data = PropertyDescriptor::builder()
        .value(value)
        .writable(true)
        .enumerable(false)
        .configurable(true)
        .build();
    let accessor = PropertyDescriptor::builder()
        .get(getter.clone())
        .enumerable(true)
        .configurable(false)
        .build();
    collect_at_safepoint(context);

    let object = marked_object(9, context);
    object
        .define_property_or_throw(js_string!("data"), data.clone(), context)
        .expect("define data");
    object
        .define_property_or_throw(js_string!("accessor"), accessor, context)
        .expect("define accessor");
    collect_at_safepoint(context);

    let read = |key: &str, context: &mut Context| -> PropertyDescriptor<JsValue> {
        get_own_property_descriptor
            .call(
                &JsValue::undefined(),
                &[object.clone().into(), js_string!(key).into()],
                context,
            )
            .expect("getOwnPropertyDescriptor")
            .to_property_descriptor(context)
            .expect("to descriptor")
    };

    let data = read("data", context);
    assert!(data.is_data_descriptor());
    assert_eq!(data.writable(), Some(true));
    assert_eq!(data.enumerable(), Some(false));
    assert_eq!(data.configurable(), Some(true));
    let value = data.expect_value().as_object().expect("an object");
    assert_eq!(marker_of(&value, context), JsValue::from(7));

    let accessor = read("accessor", context);
    assert!(accessor.is_accessor_descriptor());
    assert_eq!(accessor.get(), Some(&getter));
    assert_eq!(accessor.set(), Some(&JsValue::undefined()));
    assert_eq!(accessor.enumerable(), Some(true));
    assert_eq!(accessor.configurable(), Some(false));
    assert_eq!(
        object.get(js_string!("accessor"), context),
        Ok(JsValue::from(9))
    );

    let replaced = PropertyDescriptor::builder()
        .value(js_string!("inserted"))
        .writable(false)
        .enumerable(true)
        .configurable(true)
        .build();
    assert!(
        object.insert_property(js_string!("data"), replaced, context),
        "the property existed"
    );
    let data = read("data", context);
    assert_eq!(data.value(), Some(&js_string!("inserted").into()));
    assert_eq!(data.writable(), Some(false));
}

#[test]
fn dropped_descriptor_releases_its_value() {
    let context = &mut small_pages_context();
    let value = marked_object(7, context);
    let weak = WeakJsObject::new(&value, context);
    let descriptor: PropertyDescriptor<JsValue> =
        PropertyDescriptor::builder().value(value).build();

    collect_at_safepoint(context);
    assert!(weak.is_upgradable(context));

    drop(descriptor);
    collect_at_safepoint(context);
    assert!(!weak.is_upgradable(context));
}

/// A native error's rooted cause outlives the handle it was built from.
#[test]
fn error_cause_survives_collection() {
    let context = &mut small_pages_context();
    let cause = marked_object(42, context);
    let weak = WeakJsObject::new(&cause, context);
    let error: JsError = JsNativeError::typ()
        .with_message("outer")
        .with_cause(JsError::from_opaque(cause.into()))
        .into();

    collect_at_safepoint(context);

    let native = error.as_native().expect("a native error");
    assert_eq!(native.message(), "outer");
    let cause = native
        .cause()
        .and_then(JsError::as_opaque)
        .expect("an opaque cause");
    let cause = cause.into_object().expect("an object");
    assert_eq!(marker_of(&cause, context), JsValue::from(42));

    let thrown = error
        .into_opaque(context)
        .expect("a catchable error")
        .as_object()
        .expect("an Error object");
    let thrown_cause = thrown
        .get(js_string!("cause"), context)
        .expect("read cause")
        .as_object()
        .expect("an object");
    assert_eq!(marker_of(&thrown_cause, context), JsValue::from(42));

    drop((cause, thrown, thrown_cause));
    collect_at_safepoint(context);
    assert!(!weak.is_upgradable(context));
}

/// `try_native` on an error thrown by JavaScript roots the cause and realm
/// it reads off the `Error` object.
#[test]
fn thrown_error_converts_to_a_rooted_native_error() {
    let context = &mut small_pages_context();
    let error = context
        .eval(Source::from_bytes(
            "throw new RangeError('thrown', { cause: { marker: 3 } })",
        ))
        .expect_err("the script throws");
    let native = error.try_native(context).expect("an Error object");
    drop(error);

    allocate_garbage(context, 400);
    collect_at_safepoint(context);

    assert!(native.is_range());
    assert_eq!(native.message(), "thrown");
    let cause = native
        .cause()
        .and_then(JsError::as_opaque)
        .expect("an opaque cause")
        .as_object()
        .expect("an object");
    assert_eq!(marker_of(&cause, context), JsValue::from(3));
    let weak = WeakJsObject::new(&cause, context);
    drop(cause);

    let object = native.into_opaque(context);
    let range_error = context
        .eval(Source::from_bytes("RangeError.prototype"))
        .expect("read RangeError.prototype");
    assert_eq!(object.prototype().map(JsValue::from), Some(range_error));

    drop(object);
    collect_at_safepoint(context);
    assert!(!weak.is_upgradable(context));
}

#[derive(Debug, Trace, Finalize, JsData)]
struct Counter(u32);

/// A parsed script and a realm are held across a collection,
/// then evaluated and read.
#[test]
fn script_and_realm_survive_collection() {
    let context = &mut small_pages_context();
    allocate_garbage(context, 200);
    let script = Script::parse(Source::from_bytes("40 + 2"), None, context).expect("parse");
    let realm = context.realm();
    realm.host_defined_mut().insert(Counter(7));
    allocate_garbage(context, 200);

    collect_at_safepoint(context);

    assert_eq!(script.realm(), realm);
    assert_eq!(script.evaluate(context), Ok(JsValue::from(42)));
    assert_eq!(
        realm
            .host_defined()
            .get::<Counter>()
            .map(|counter| counter.0),
        Some(7)
    );

    let other = context.create_realm().expect("create realm");
    assert_ne!(other, realm);
    let previous = context.enter_realm(other.clone());
    assert_eq!(previous, realm);
    assert_eq!(context.realm(), other);
    assert_eq!(context.enter_realm(previous), other);
}

/// A script roots the realm it was parsed in, through which the realm's
/// intrinsics are reachable.
#[test]
fn dropped_script_releases_its_realm() {
    let context = &mut small_pages_context();
    let realm = context.create_realm().expect("create realm");
    let object_constructor = WeakJsObject::new(
        &realm.intrinsics().constructors().object().constructor(),
        context,
    );
    let script = Script::parse(Source::from_bytes("40 + 2"), Some(realm), context).expect("parse");

    collect_at_safepoint(context);
    assert!(object_constructor.is_upgradable(context));

    drop(script);
    collect_at_safepoint(context);
    assert!(!object_constructor.is_upgradable(context));
}
