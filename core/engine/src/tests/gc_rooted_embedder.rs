//! The jobs, global registration, synthetic modules, host hooks and
//! conversions of the public API, over a heap that collects between building
//! and using them, and what they hold collected once they are dropped.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use boa_gc::{Finalize, Trace};

use super::gc::{collect_over_garbage, marker_of};
use super::{collect_at_safepoint, marked_object, small_pages_context};

use crate::{
    Context, JsArgs, JsData, Source, boa_class, boa_module,
    builtins::{
        Promise,
        promise::{OperationType, PromiseState},
    },
    class::ClassBuilder,
    context::ContextBuilder,
    context::HostHooks,
    handles::{NativeFunction, Traced},
    interop::IntoJsFunctionCopied,
    job::{GenericJob, IntervalJob, JobCallback, NativeJobFn, TimeoutJob},
    js_string,
    object::{NativeObject, WeakJsObject},
    property::{Attribute, PropertyNameKind},
    value::{TryFromJs, TryIntoJs},
};
use crate::{JsFunction, JsNativeError, JsObject, JsValue, Module};

fn eval(source: &str, context: &mut Context) -> crate::JsResult<JsValue> {
    context.eval(Source::from_bytes(source))
}

/// A class with cloneable data, so it also converts with `TryIntoJs<JsValue>`.
#[derive(Debug, Clone, Trace, Finalize, JsData)]
struct Point {
    x: i32,
}

#[boa_class]
impl Point {
    #[boa(constructor)]
    fn new(x: i32) -> Self {
        Self { x }
    }

    #[boa(getter)]
    fn x(&self) -> i32 {
        self.x
    }
}

/// Jobs built from closures that capture rooted handles, called after
/// collections that move what they capture, in the realm they were given.
#[test]
fn rooted_jobs_keep_captures_and_realm() {
    let context = &mut small_pages_context();
    let home = context.realm();
    let other = context.create_realm().expect("a realm");
    let other_object_constructor = WeakJsObject::new(
        &other.intrinsics().constructors().object().constructor(),
        context,
    );

    // A repeated job, in `other`.
    let target = marked_object(1, context);
    let repeated_target = WeakJsObject::new(&target, context);
    let expected = other.clone();
    let repeated = NativeJobFn::with_realm(
        move |context| {
            assert_eq!(context.realm(), expected);
            let n = marker_of(&target, context).to_i32(context)? + 1;
            target.set(js_string!("marker"), n, true, context)?;
            Ok(JsValue::from(n))
        },
        other.clone(),
    );
    assert_eq!(repeated.realm(context), Some(other.clone()));
    assert_eq!(
        NativeJobFn::new(|_| Ok(JsValue::undefined())).realm(context),
        None
    );
    let interval = IntervalJob::new(repeated, 10);
    collect_over_garbage(context);
    assert_eq!(interval.call(context), Ok(JsValue::from(2)));
    collect_over_garbage(context);
    assert_eq!(interval.call(context), Ok(JsValue::from(3)));
    assert_eq!(context.realm(), home, "the realm is restored");

    // A timeout job, in `other`.
    let target = marked_object(4, context);
    let timeout_target = WeakJsObject::new(&target, context);
    let expected = other.clone();
    let timeout = TimeoutJob::with_realm(
        move |context| {
            assert_eq!(context.realm(), expected);
            Ok(marker_of(&target, context))
        },
        other,
        Duration::from_millis(5),
    );
    collect_over_garbage(context);
    assert_eq!(timeout.call(context), Ok(JsValue::from(4)));

    drop(interval);
    collect_at_safepoint(context);
    assert!(!repeated_target.is_upgradable(context));
    assert!(!timeout_target.is_upgradable(context));
    assert!(!other_object_constructor.is_upgradable(context));
}

/// A generic job keeps its realm alive when nothing else does, runs in it
/// through the executor, and reaches a captured object after a collection.
/// Once it has run, both are collected.
#[test]
fn rooted_generic_job_runs_in_its_realm() {
    let context = &mut small_pages_context();
    let realm = context.create_realm().expect("a realm");
    realm
        .register_property(js_string!("tag"), 3, Attribute::all(), context)
        .expect("define tag");
    let result = marked_object(1, context);
    let target = result.clone();
    let job = GenericJob::new(
        move |context| {
            let tag = context.global_object().get(js_string!("tag"), context)?;
            target.set(js_string!("tag"), tag, true, context)?;
            Ok(JsValue::undefined())
        },
        &realm,
        context,
    );
    assert_eq!(job.realm(context), realm);
    let object_constructor = WeakJsObject::new(
        &realm.intrinsics().constructors().object().constructor(),
        context,
    );
    let weak_result = WeakJsObject::new(&result, context);
    drop(realm);
    collect_over_garbage(context);

    context.enqueue_job(job.into());
    context.run_jobs().expect("run jobs");
    assert_eq!(result.get(js_string!("tag"), context), Ok(JsValue::from(3)));
    assert_eq!(
        context.global_object().get(js_string!("tag"), context),
        Ok(JsValue::undefined()),
        "the job ran in its own realm"
    );

    drop(result);
    collect_at_safepoint(context);
    assert!(!object_constructor.is_upgradable(context));
    assert!(!weak_result.is_upgradable(context));
}

/// The `Context` methods that register globals.
#[test]
fn rooted_global_registration() {
    let context = &mut small_pages_context();

    let object = marked_object(5, context);
    let weak_held = WeakJsObject::new(&object, context);
    context
        .register_global_property(js_string!("held"), object, Attribute::all())
        .expect("define held");
    context
        .register_global_callable(
            js_string!("Make"),
            0,
            NativeFunction::from_fn_ptr(|_, _, context| {
                Ok(JsObject::with_null_proto(context).into())
            }),
        )
        .expect("define Make");
    context
        .register_global_builtin_callable(
            js_string!("twice"),
            1,
            NativeFunction::from_fn_ptr(|_, args, context| {
                Ok(JsValue::from(
                    JsArgs::get_or_undefined(args, 0).to_i32(context)? * 2,
                ))
            }),
        )
        .expect("define twice");
    context
        .register_global_class::<Point>()
        .expect("register Point");
    assert!(
        context.register_global_class::<Point>().is_err(),
        "a class registers once"
    );
    collect_over_garbage(context);

    let global = context.global_object();
    let held = global
        .get(js_string!("held"), context)
        .expect("read held")
        .as_object()
        .expect("an object");
    assert_eq!(marker_of(&held, context), JsValue::from(5));
    assert_eq!(eval("twice(21)", context), Ok(JsValue::from(42)));
    assert_eq!(
        eval("typeof new Make()", context),
        Ok(js_string!("object").into())
    );
    assert!(eval("new twice(1)", context).is_err(), "not a constructor");
    assert_eq!(eval("new Point(3).x", context), Ok(JsValue::from(3)));

    let class = context
        .get_global_class::<Point>()
        .expect("Point is registered");
    assert_eq!(
        global.get(js_string!("Point"), context),
        Ok(class.constructor().into())
    );
    collect_over_garbage(context);
    let removed = context
        .unregister_global_class::<Point>()
        .expect("unregister Point")
        .expect("Point was registered");
    assert_eq!(removed, class);
    assert!(context.get_global_class::<Point>().is_none());
    assert_eq!(global.has_property(js_string!("Point"), context), Ok(false));

    let weak_point = WeakJsObject::new(&class.constructor(), context);
    drop((held, class, removed));
    assert_eq!(eval("delete held", context), Ok(JsValue::from(true)));
    collect_at_safepoint(context);
    assert!(!weak_held.is_upgradable(context));
    assert!(!weak_point.is_upgradable(context));
}

#[boa_module]
mod rooted_module {
    use crate::Context;
    use crate::{JsObject, JsValue};

    type Point = super::Point;

    const ANSWER: i32 = 42;

    fn tag(object: JsObject, value: JsValue, context: &mut Context) -> crate::JsResult<JsObject> {
        object.set(crate::js_string!("tag"), value, true, context)?;
        Ok(object)
    }
}

/// `#[boa_module]` registers globals in the current realm or a
/// given one, and builds a synthetic module.
#[test]
fn rooted_boa_module() {
    let context = &mut small_pages_context();

    rooted_module::boa_register(None, context).expect("register globals");
    collect_over_garbage(context);
    assert_eq!(eval("answer", context), Ok(JsValue::from(42)));
    assert_eq!(
        eval("tag({}, 'x').tag", context),
        Ok(js_string!("x").into())
    );
    assert_eq!(eval("new Point(7).x", context), Ok(JsValue::from(7)));

    let other = context.create_realm().expect("a realm");
    rooted_module::boa_register(Some(other.clone()), context).expect("register in a realm");
    assert!(other.has_class::<Point>());
    let home = context.enter_realm(other);
    assert_eq!(eval("answer", context), Ok(JsValue::from(42)));
    context.enter_realm(home);

    let module = rooted_module::boa_module(None, context);
    let promise = module.load_link_evaluate(context);
    context.run_jobs().expect("run jobs");
    collect_over_garbage(context);
    assert!(matches!(promise.state(), PromiseState::Fulfilled(_)));
    assert_eq!(
        module.get_value(js_string!("answer"), context),
        Ok(JsValue::from(42))
    );
    let tag = module
        .get_value(js_string!("tag"), context)
        .expect("read tag")
        .as_function()
        .expect("a function");
    let object = marked_object(8, context);
    let tagged = tag
        .call(
            &JsValue::undefined(),
            &[object.clone().into(), 1.into()],
            context,
        )
        .expect("call tag");
    assert_eq!(tagged, object.clone().into());
    assert_eq!(object.get(js_string!("tag"), context), Ok(JsValue::from(1)));
    let point = module
        .get_value(js_string!("Point"), context)
        .expect("read Point")
        .as_function()
        .expect("a constructor")
        .construct(&[11.into()], None, context)
        .expect("construct Point");
    assert_eq!(point.get(js_string!("x"), context), Ok(JsValue::from(11)));

    let weak_tag = WeakJsObject::new(&tag, context);
    drop((module, promise, tag));
    collect_at_safepoint(context);
    assert!(!weak_tag.is_upgradable(context));
}

/// The captures of a function that reads a module's export.
#[derive(Trace, Finalize)]
struct ModuleCaptures {
    module: Traced<Module>,
}

/// A `Traced<Module>` in a closure's captures keeps the module alive and
/// survives collections, once nothing else holds it, until the closure is
/// dropped.
#[test]
fn traced_module_in_captures() {
    let context = &mut small_pages_context();
    let module = rooted_module::boa_module(None, context);
    let promise = module.load_link_evaluate(context);
    context.run_jobs().expect("run jobs");
    assert!(matches!(promise.state(), PromiseState::Fulfilled(_)));
    let tag = module
        .get_value(js_string!("tag"), context)
        .expect("read tag")
        .as_object()
        .expect("a function");
    let weak_tag = WeakJsObject::new(&tag, context);
    drop(tag);

    let answer = NativeFunction::from_copy_closure_with_captures(
        context,
        |_, _, captures: &ModuleCaptures, context| {
            captures
                .module
                .root(context)
                .get_value(js_string!("answer"), context)
        },
        ModuleCaptures {
            module: Traced::new(&module, context),
        },
    )
    .to_js_function(&context.realm(), context);
    drop(module);
    drop(promise);
    collect_over_garbage(context);
    collect_over_garbage(context);
    assert_eq!(
        answer.call(&JsValue::undefined(), &[], context),
        Ok(JsValue::from(42))
    );
    assert!(weak_tag.is_upgradable(context));

    drop(answer);
    collect_at_safepoint(context);
    assert!(!weak_tag.is_upgradable(context));
}

/// The host's data of a job callback, set through `host_defined_mut`.
#[derive(Debug, Trace, Finalize, JsData)]
struct Tag(u32);

#[derive(Default)]
struct TaggingHooks {
    calls: Cell<u32>,
}

impl HostHooks for TaggingHooks {
    fn make_job_callback(&self, callback: JsFunction, _: &mut Context) -> JobCallback<JsFunction> {
        let mut job = JobCallback::new(callback, Tag(0));
        job.host_defined_mut()
            .downcast_mut::<Tag>()
            .expect("the host's data is a Tag")
            .0 = 7;
        job
    }

    fn call_job_callback(
        &self,
        callback: &JsFunction,
        host_defined: &dyn NativeObject,
        this: &JsValue,
        args: &[JsValue],
        context: &mut Context,
    ) -> crate::JsResult<JsValue> {
        let tag = host_defined.downcast_ref::<Tag>().expect("a Tag");
        assert_eq!(tag.0, 7);
        self.calls.set(self.calls.get() + 1);
        callback.call(this, args, context)
    }
}

#[test]
fn rooted_job_callback_host_defined_mut() {
    let hooks = Rc::new(TaggingHooks::default());
    let context = &mut ContextBuilder::new()
        .host_hooks(hooks.clone())
        .build()
        .expect("a context");
    eval(
        "Promise.resolve(1).then(v => { globalThis.seen = v; })",
        context,
    )
    .expect("eval");
    context.run_jobs().expect("run jobs");
    assert_eq!(eval("seen", context), Ok(JsValue::from(1)));
    assert_eq!(hooks.calls.get(), 1);
}

/// Records each promise the rejection tracker is told about.
#[derive(Default)]
struct RejectionLog {
    rejected: RefCell<Vec<(JsObject<Promise>, OperationType)>>,
}

impl HostHooks for RejectionLog {
    fn promise_rejection_tracker(
        &self,
        promise: &JsObject<Promise>,
        operation: OperationType,
        _: &mut Context,
    ) {
        self.rejected
            .borrow_mut()
            .push((promise.clone(), operation));
    }
}

#[test]
fn rejection_tracker_receives_the_promise() {
    let hooks = Rc::new(RejectionLog::default());
    let context = &mut ContextBuilder::new()
        .host_hooks(hooks.clone())
        .build()
        .expect("a context");
    let promise = eval("Promise.reject(1)", context).expect("eval");
    let rejected = hooks.rejected.take();
    let [(tracked, operation)] = rejected.as_slice() else {
        panic!("expected one rejection, got {}", rejected.len());
    };
    assert_eq!(*operation, OperationType::Reject);
    assert_eq!(JsValue::from(tracked.clone().upcast()), promise);
}

/// A class built without registering it, registered in a realm by value.
#[test]
fn built_class_registers_in_a_realm() {
    let context = &mut Context::default();
    let realm = context.create_realm().expect("a realm");
    let class = ClassBuilder::new::<Point>(context).build();
    assert!(!realm.has_class::<Point>());

    realm.register_class::<Point>(class.clone(), context);
    assert_eq!(realm.get_class::<Point>(), Some(class));
    assert!(!context.realm().has_class::<Point>());
}

/// Converts with `TryFromJs<JsValue>` and `TryIntoJs<JsValue>`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    Fast,
    Slow,
}

impl TryFromJs<JsValue> for Mode {
    fn try_from_js(value: &JsValue, context: &mut Context) -> crate::JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_str() {
            "fast" => Ok(Self::Fast),
            "slow" => Ok(Self::Slow),
            _ => Err(JsNativeError::typ().with_message("not a mode").into()),
        }
    }
}

impl TryIntoJs<JsValue> for Mode {
    fn try_into_js(&self, _: &mut Context) -> crate::JsResult<JsValue> {
        Ok(match self {
            Self::Fast => js_string!("fast").into(),
            Self::Slow => js_string!("slow").into(),
        })
    }
}

/// Doubles a number.
fn doubled(value: &JsValue, context: &mut Context) -> crate::JsResult<i32> {
    Ok(value.to_i32(context)? * 2)
}

/// A mode as its upper-case name.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    clippy::unnecessary_wraps,
    reason = "the derive's signature"
)]
fn shout(mode: &Mode, _: &mut Context) -> crate::JsResult<JsValue> {
    Ok(match mode {
        Mode::Fast => js_string!("FAST").into(),
        Mode::Slow => js_string!("SLOW").into(),
    })
}

#[derive(TryFromJs)]
struct Options {
    target: JsObject,
    label: Option<JsValue>,
    mode: Mode,
    #[boa(from_js_with = "doubled")]
    twice: i32,
}

#[derive(TryIntoJs)]
struct Report {
    target: JsObject,
    mode: Mode,
    #[boa(into_js_with = "shout")]
    loud: Mode,
}

#[test]
fn rooted_conversions() {
    let context = &mut small_pages_context();
    context
        .register_global_class::<Point>()
        .expect("register Point");

    // `TryFromJs` and `TryIntoJs` in a typed closure.
    let flip = (|mode: Mode| match mode {
        Mode::Fast => Mode::Slow,
        Mode::Slow => Mode::Fast,
    })
    .into_js_function_copied(context);
    let flipped = flip
        .call(&JsValue::undefined(), &[js_string!("fast").into()], context)
        .expect("flip");
    assert_eq!(flipped, js_string!("slow").into());

    // A `Clone` class converts into an instance.
    let make = (|x: i32| Point { x }).into_js_function_copied(context);
    let point = make
        .call(&JsValue::undefined(), &[5.into()], context)
        .expect("make a point");
    let weak_point = WeakJsObject::new(&point.as_object().expect("an instance"), context);
    collect_over_garbage(context);
    assert_eq!(
        point
            .as_object()
            .expect("an instance")
            .get(js_string!("x"), context),
        Ok(JsValue::from(5))
    );

    // A derived conversion with handle fields and `from_js_with`.
    let source = eval(
        "({ target: { marker: 6 }, label: 'l', mode: 'slow', twice: 4 })",
        context,
    )
    .expect("eval options");
    let options: Options = source.try_js_into(context).expect("convert options");
    let weak_options_target = WeakJsObject::new(&options.target, context);
    drop(source);
    collect_over_garbage(context);
    assert_eq!(marker_of(&options.target, context), JsValue::from(6));
    assert_eq!(options.label, Some(js_string!("l").into()));
    assert_eq!(options.mode, Mode::Slow);
    assert_eq!(options.twice, 8);

    // A derived conversion into an object, with `into_js_with`.
    let report = Report {
        target: marked_object(9, context),
        mode: Mode::Fast,
        loud: Mode::Slow,
    };
    let value = TryIntoJs::try_into_js(&report, context).expect("convert report");
    let weak_report_target = WeakJsObject::new(&report.target, context);
    drop(report);
    collect_over_garbage(context);
    let value = value.into_object().expect("an object");
    let target = value
        .get(js_string!("target"), context)
        .expect("read target")
        .as_object()
        .expect("an object");
    assert_eq!(marker_of(&target, context), JsValue::from(9));
    assert_eq!(
        value.get(js_string!("mode"), context),
        Ok(js_string!("fast").into())
    );
    assert_eq!(
        value.get(js_string!("loud"), context),
        Ok(js_string!("SLOW").into())
    );

    drop((point, options, value, target));
    collect_at_safepoint(context);
    assert!(!weak_point.is_upgradable(context));
    assert!(!weak_options_target.is_upgradable(context));
    assert!(!weak_report_target.is_upgradable(context));
}

/// Keys, values and entries of an object held across a collection.
#[test]
fn rooted_enumerable_own_property_names() {
    let context = &mut small_pages_context();
    let object = eval("({ a: 1, b: 'x', [Symbol()]: 2 })", context)
        .expect("eval object")
        .as_object()
        .expect("an object");
    let weak_object = WeakJsObject::new(&object, context);
    collect_over_garbage(context);
    let keys = object
        .enumerable_own_property_names(PropertyNameKind::Key, context)
        .expect("keys");
    assert_eq!(keys, [js_string!("a").into(), js_string!("b").into()]);
    let values = object
        .enumerable_own_property_names(PropertyNameKind::Value, context)
        .expect("values");
    assert_eq!(values, [JsValue::from(1), js_string!("x").into()]);
    let entries = object
        .enumerable_own_property_names(PropertyNameKind::KeyAndValue, context)
        .expect("entries");
    collect_over_garbage(context);
    let last = entries[1].as_object().expect("an entry");
    assert_eq!(last.get(0, context), Ok(js_string!("b").into()));
    assert_eq!(last.get(1, context), Ok(js_string!("x").into()));

    let weak_last = WeakJsObject::new(&last, context);
    drop((object, entries, last));
    collect_at_safepoint(context);
    assert!(!weak_object.is_upgradable(context));
    assert!(!weak_last.is_upgradable(context));
}
