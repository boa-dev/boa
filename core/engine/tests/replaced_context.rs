#![allow(unused_crate_dependencies, missing_docs)]
//! A callback gets `&mut Context`, so safe code can replace or swap the
//! context that is calling it. The engine must notice before it uses the wrong
//! heap, and must not free a heap it is still running on.

mod common;

use std::{
    cell::{Cell, RefCell},
    mem,
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
};

use boa_engine::{
    Context, Finalize, JsData, JsObject, JsResult, JsString, JsValue, Module, NativeFunction,
    Source, Trace,
    builtins::promise::{OperationType, Promise},
    class::{Class, ClassBuilder},
    context::{Collected, ContextBuilder, HostHooks},
    job::{Job, JobCallback, JobExecutor, NativeAsyncJob, NativeJob},
    js_string,
    module::{ModuleLoader, ModuleRequest, Referrer, SyntheticModuleInitializer},
    object::{
        NativeObject,
        builtins::{JsFunction, JsPromise},
    },
    realm::Realm,
};
use common::new_context;

fn replace(context: &mut Context) {
    *context = new_context();
}

fn eval(context: &mut Context, source: &str) -> JsResult<JsValue> {
    context.eval(Source::from_bytes(source))
}

fn register(context: &mut Context, name: JsString, function: NativeFunction) {
    context
        .register_global_callable(name, 0, function)
        .expect("the global is extensible");
}

/// Asserts that `run` panics because a callback replaced `context`, and that
/// the unwind left the replacement idle and usable.
fn assert_refused(callback: &str, mut context: Context, run: impl FnOnce(&mut Context)) {
    let panic = catch_unwind(AssertUnwindSafe(|| run(&mut context)))
        .expect_err(&format!("{callback}: the replaced context was accepted"));
    assert_eq!(
        panic.downcast_ref::<&str>(),
        Some(&"a callback replaced the `Context` it was given"),
        "{callback}"
    );
    assert_works(callback, &mut context);
}

fn assert_works(callback: &str, context: &mut Context) {
    assert_eq!(context.collect(), Collected::Ran, "{callback}");
    let joined = eval(context, "[1, 2, 3].map(x => ({ x })).map(o => o.x).join()");
    assert_eq!(
        joined.expect("the script runs"),
        js_string!("1,2,3").into(),
        "{callback}"
    );
}

#[derive(Trace, Finalize)]
struct Captures {
    text: String,
}

#[test]
fn native_functions() {
    let mut context = new_context();
    let pointer = NativeFunction::from_fn_ptr(|_, _, context| {
        replace(context);
        Ok(JsValue::undefined())
    });
    register(&mut context, js_string!("replace"), pointer);
    assert_refused("a function pointer", context, |context| {
        drop(eval(context, "replace()"));
    });

    let mut context = new_context();
    let captures = Captures {
        text: "captured".into(),
    };
    let closure = NativeFunction::from_copy_closure_with_captures(
        &context,
        |_, _, captures, context| {
            replace(context);
            // The heap that holds the captures was just dropped.
            assert_eq!(captures.text, "captured");
            Ok(JsValue::undefined())
        },
        captures,
    );
    register(&mut context, js_string!("replace"), closure);
    assert_refused("a closure", context, |context| {
        drop(eval(context, "replace()"));
    });
}

/// Each script has engine frames, and the guards they hold, below the call.
#[test]
fn native_functions_below_engine_code() {
    for script in [
        "[1].map(() => replace())",
        "`${{ toString: replace }}`",
        "+{ valueOf: replace }",
        "Object.defineProperty({}, 'y', { get: replace })['y' + '']",
        "({ ...{ get a() { replace() } } })",
        "const [...rest] = (function* () { yield replace() })()",
        "eval('replace()')",
        "new Proxy({}, { get: replace }).a",
        "Array.from({ length: 1 }, replace)",
        "[2, 1].sort(replace)",
        "JSON.stringify({ toJSON: replace })",
    ] {
        let mut context = new_context();
        let function = NativeFunction::from_fn_ptr(|_, _, context| {
            replace(context);
            Ok(JsValue::from(0))
        });
        register(&mut context, js_string!("replace"), function);
        assert_refused(script, context, |context| drop(eval(context, script)));
    }
}

thread_local!(static OTHER: RefCell<Option<Context>> = const { RefCell::new(None) });

fn swap(context: &mut Context) {
    OTHER.with_borrow_mut(|other| mem::swap(context, other.as_mut().expect("a context")));
}

/// Both contexts stay usable: the original never ran to its end, so it only
/// stops collecting.
#[test]
fn swapped_contexts() {
    let mut context = new_context();
    OTHER.set(Some(new_context()));
    let function = NativeFunction::from_fn_ptr(|_, _, context| {
        swap(context);
        Ok(JsValue::undefined())
    });
    register(&mut context, js_string!("swap"), function);
    assert_refused("a swap", context, |context| {
        drop(eval(context, "[1].map(() => swap())"));
    });

    let mut original = OTHER.take().expect("the original");
    assert_eq!(original.collect(), Collected::Deferred);
    assert_eq!(
        eval(&mut original, "1 + 1").expect("the script runs"),
        2.into()
    );
}

#[derive(Trace, Finalize, JsData)]
struct ReplacesInConstructor;

impl Class for ReplacesInConstructor {
    const NAME: &'static str = "Replaces";

    fn init(_: &mut ClassBuilder<'_>) -> JsResult<()> {
        Ok(())
    }

    fn data_constructor(_: &JsValue, _: &[JsValue], context: &mut Context) -> JsResult<Self> {
        replace(context);
        // The prototype is then looked up in the replacement.
        context.register_global_class::<Self>()?;
        Ok(Self)
    }
}

#[derive(Trace, Finalize, JsData)]
struct ReplacesInInit;

impl Class for ReplacesInInit {
    const NAME: &'static str = "ReplacesInInit";

    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        replace(class.context());
        Ok(())
    }

    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Ok(Self)
    }
}

#[test]
fn classes() {
    assert_refused("`Class::init`", new_context(), |context| {
        drop(context.register_global_class::<ReplacesInInit>());
    });

    let mut context = new_context();
    context
        .register_global_class::<ReplacesInConstructor>()
        .expect("a new class");
    let result = catch_unwind(AssertUnwindSafe(|| {
        drop(eval(&mut context, "new Replaces()"));
    }));
    assert!(result.is_err(), "the replaced context was accepted");
    assert_works("`Class::construct`", &mut context);
}

#[derive(Default)]
struct Hooks {
    replace_in: &'static str,
}

impl Hooks {
    fn hook(&self, name: &str, context: &mut Context) {
        if self.replace_in == name {
            replace(context);
        }
    }
}

impl HostHooks for Hooks {
    fn make_job_callback(&self, callback: JsFunction, context: &mut Context) -> JobCallback {
        self.hook("make_job_callback", context);
        JobCallback::new(callback, ())
    }

    fn call_job_callback(
        &self,
        _: &JsFunction,
        _: &dyn NativeObject,
        _: &JsValue,
        _: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        self.hook("call_job_callback", context);
        Ok(JsValue::undefined())
    }

    fn promise_rejection_tracker(
        &self,
        _: &JsObject<Promise>,
        _: OperationType,
        context: &mut Context,
    ) {
        self.hook("promise_rejection_tracker", context);
    }

    fn ensure_can_compile_strings(
        &self,
        _: Realm,
        _: &[JsString],
        _: &JsString,
        _: bool,
        context: &mut Context,
    ) -> JsResult<()> {
        self.hook("ensure_can_compile_strings", context);
        Ok(())
    }

    fn ensure_can_add_private_element(&self, _: &JsObject, context: &mut Context) -> JsResult<()> {
        self.hook("ensure_can_add_private_element", context);
        Ok(())
    }

    fn max_buffer_size(&self, context: &mut Context) -> u64 {
        self.hook("max_buffer_size", context);
        1024
    }
}

#[test]
fn host_hooks() {
    for (hook, script) in [
        ("make_job_callback", "Promise.resolve().then(() => {})"),
        ("call_job_callback", "Promise.resolve().then(() => {})"),
        ("promise_rejection_tracker", "Promise.reject(1)"),
        ("ensure_can_compile_strings", "eval('1')"),
        ("ensure_can_add_private_element", "new (class { #a = 1 })()"),
        ("max_buffer_size", "new ArrayBuffer(8)"),
    ] {
        let context = ContextBuilder::new()
            .host_hooks(Rc::new(Hooks { replace_in: hook }))
            .build()
            .expect("context should build");
        assert_refused(hook, context, |context| {
            drop(eval(context, script));
            drop(context.run_jobs());
        });
    }
}

#[test]
fn jobs() {
    assert_refused("a job", new_context(), |context| {
        let job = NativeJob::new(|context| {
            replace(context);
            Ok(JsValue::undefined())
        });
        drop(job.call(context));
    });
    assert_refused("a job with a realm", new_context(), |context| {
        let realm = context.realm();
        let job = NativeJob::with_realm(
            |context| {
                replace(context);
                Ok(JsValue::undefined())
            },
            realm,
        );
        drop(job.call(context));
    });
    assert_refused("an async job", new_context(), |context| {
        context.enqueue_job(
            NativeAsyncJob::new(async |context| {
                replace(&mut context.borrow_mut());
                Ok(JsValue::undefined())
            })
            .into(),
        );
        drop(context.run_jobs());
    });
    assert_refused("an async promise", new_context(), |context| {
        let _promise = JsPromise::from_async_fn(
            async |context| {
                replace(&mut context.borrow_mut());
                Ok(JsValue::undefined())
            },
            context,
        );
        drop(context.run_jobs());
    });
    assert_refused("a promise executor", new_context(), |context| {
        drop(JsPromise::new(
            |_, context| {
                replace(context);
                Ok(JsValue::undefined())
            },
            context,
        ));
    });
}

/// Runs `on_enqueue` for each job, and drops the job.
struct Executor {
    on_enqueue: fn(&mut Context),
    replace_in_run: bool,
}

impl JobExecutor for Executor {
    fn enqueue_job(self: Rc<Self>, _: Job, context: &mut Context) {
        (self.on_enqueue)(context);
    }

    fn run_jobs(self: Rc<Self>, context: &mut Context) -> JsResult<()> {
        if self.replace_in_run {
            replace(context);
        }
        Ok(())
    }
}

fn context_with(executor: Executor) -> Context {
    ContextBuilder::new()
        .job_executor(Rc::new(executor))
        .build()
        .expect("context should build")
}

#[test]
fn job_executors() {
    let context = context_with(Executor {
        on_enqueue: replace,
        replace_in_run: false,
    });
    assert_refused("`enqueue_job`", context, |context| {
        drop(eval(context, "Promise.resolve().then(() => {})"));
    });
    let context = context_with(Executor {
        on_enqueue: |_| {},
        replace_in_run: true,
    });
    assert_refused("`run_jobs`", context, |context| drop(context.run_jobs()));
}

/// Where a [`Loader`] replaces its context.
#[derive(Clone, Copy, PartialEq)]
enum ReplaceIn {
    Call,
    Poll,
    Meta,
}

struct Loader(ReplaceIn);

impl ModuleLoader for Loader {
    fn load_imported_module(
        self: Rc<Self>,
        _: Referrer,
        _: ModuleRequest,
        context: &RefCell<&mut Context>,
    ) -> impl Future<Output = JsResult<Module>> {
        if self.0 == ReplaceIn::Call {
            replace(&mut context.borrow_mut());
        }
        async move {
            let context = &mut context.borrow_mut();
            if self.0 == ReplaceIn::Poll {
                replace(context);
            }
            Module::parse(Source::from_bytes("export const a = 1;"), None, context)
        }
    }

    fn init_import_meta(self: Rc<Self>, _: &JsObject, _: &Module, context: &mut Context) {
        if self.0 == ReplaceIn::Meta {
            replace(context);
        }
    }
}

#[test]
fn modules() {
    let run = |source: &'static str| {
        move |context: &mut Context| {
            let module =
                Module::parse(Source::from_bytes(source), None, context).expect("a valid module");
            let _promise = module.load_link_evaluate(context);
            drop(context.run_jobs());
        }
    };
    for (callback, replace_in, source) in [
        ("a loader", ReplaceIn::Call, "import { a } from 'a';"),
        (
            "a loader's future",
            ReplaceIn::Poll,
            "import { a } from 'a';",
        ),
        ("`import()`", ReplaceIn::Call, "await import('a');"),
        ("`import()`'s future", ReplaceIn::Poll, "await import('a');"),
        ("`init_import_meta`", ReplaceIn::Meta, "import.meta;"),
    ] {
        let context = ContextBuilder::new()
            .module_loader(Rc::new(Loader(replace_in)))
            .build()
            .expect("context should build");
        assert_refused(callback, context, run(source));
    }

    assert_refused("a synthetic module", new_context(), |context| {
        let steps = SyntheticModuleInitializer::from_copy_closure(context, |_, context| {
            replace(context);
            Ok(())
        });
        let module = Module::synthetic(&[], steps, None, None, context);
        let _promise = module.load_link_evaluate(context);
        drop(context.run_jobs());
    });
}

/// The engine holds unrooted handles while these callbacks run, so a
/// collection they ask for has to wait.
#[test]
fn collections_in_callbacks_defer() {
    thread_local!(static SEEN: Cell<Option<Collected>> = const { Cell::new(None) });

    let mut context = context_with(Executor {
        on_enqueue: |context| SEEN.set(Some(context.collect())),
        replace_in_run: false,
    });
    let promise = JsPromise::resolve(1, &mut context).expect("a promise");
    let _then = promise.then(None, None, &mut context);
    assert_eq!(SEEN.take(), Some(Collected::Deferred), "`enqueue_job`");

    let promise = JsPromise::new(
        |resolvers, context| {
            SEEN.set(Some(context.collect()));
            resolvers
                .resolve
                .call(&JsValue::undefined(), &[1.into()], context)
        },
        &mut context,
    );
    assert!(promise.is_ok());
    assert_eq!(SEEN.take(), Some(Collected::Deferred), "`JsPromise::new`");
}
