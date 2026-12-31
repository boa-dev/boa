#![allow(unused_crate_dependencies, missing_docs)]
//! An embedder program over the public handles: a class
//! with a `Traced` field, a native closure with traced captures, an object
//! built with `ObjectInitializer`, a module loaded through
//! `SimpleModuleLoader`, and promises driven by `run_jobs`.
//!
//! Every handle is held across safepoint collections over 4096-byte pages;
//! run it with `OSCARS_POISON_FREED=1` so that a handle to a collected object
//! panics.

use std::{num::NonZeroUsize, path::PathBuf, rc::Rc};

use boa_engine::{
    Context, Finalize, JsArgs, JsData, JsObject, JsResult, JsValue, Module, NativeFunction, Source,
    Trace, Traced, boa_class, builtins::promise::PromiseState, context::CollectKind,
    context::Collected, gc::GcConfig, job::NativeAsyncJob, js_string, module::SimpleModuleLoader,
    object::ObjectInitializer, object::WeakJsObject, object::builtins::JsPromise,
    property::Attribute,
};

/// The environment's GC config over 4096-byte pages, so that even this small
/// heap spans many.
fn small_pages_config() -> GcConfig {
    let mut config = GcConfig::from_env().expect("invalid GC config");
    config.collector.page_size = NonZeroUsize::new(4096).expect("non-zero");
    config
}

/// Requests collections and allocates enough garbage for them to run, then
/// collects outside any script.
fn churn(context: &mut Context) {
    drop(
        (0..200)
            .map(|_| JsObject::with_null_proto(context))
            .collect::<Vec<_>>(),
    );
    for _ in 0..4 {
        context.request_collect(CollectKind::Any);
        let length = context
            .eval(Source::from_bytes(
                "{ let junk = []; for (let i = 0; i < 3000; i++) junk.push({ i, s: 'x' + i }); junk.length }",
            ))
            .expect("the churn script runs");
        assert_eq!(length, JsValue::from(3000));
    }
    assert_eq!(context.collect(), Collected::Ran);
}

/// A class whose data holds handles, as `Traced` fields.
#[derive(Debug, Trace, Finalize, JsData)]
struct Counter {
    count: i32,
    owner: Traced<JsObject>,
    label: Traced<JsValue>,
}

#[boa_class]
impl Counter {
    #[boa(constructor)]
    fn new(owner: JsObject, label: JsValue, context: &mut Context) -> Self {
        Self {
            count: 0,
            owner: Traced::new(&owner, context),
            label: Traced::new(&label, context),
        }
    }

    fn increment(&mut self) -> i32 {
        self.count += 1;
        self.count
    }

    #[boa(getter)]
    fn owner(&self, context: &mut Context) -> JsObject {
        self.owner.root(context)
    }

    #[boa(getter)]
    fn label(&self, context: &mut Context) -> JsValue {
        self.label.root(context)
    }
}

impl Counter {
    /// Creates an instance from Rust, through the registered class.
    fn construct_from(
        context: &mut Context,
        owner: &JsObject,
        label: boa_engine::JsString,
    ) -> JsResult<JsObject> {
        let data = Self {
            count: 0,
            owner: Traced::new(owner, context),
            label: Traced::new(&JsValue::from(label), context),
        };
        <Self as boa_engine::class::Class>::from_data(data, context)
    }
}

/// The captures of the `tally` closure.
#[derive(Trace, Finalize)]
struct Tally {
    target: Traced<JsObject>,
}

fn eval(context: &mut Context, source: &str) -> JsResult<JsValue> {
    context.eval(Source::from_bytes(source))
}

/// The program's state: `api` comes first so that it drops before its
/// context.
struct Program {
    api: JsObject,
    /// The `tally` closure's target, which only the closure's captures hold.
    tally_target: WeakJsObject,
    loader: Rc<SimpleModuleLoader>,
    assets: PathBuf,
    context: Context,
}

/// A context over small pages with `Counter` registered and the global `api`
/// object installed.
fn program() -> JsResult<Program> {
    let assets = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("run by cargo"))
        .join("tests/assets/rooted")
        .canonicalize()
        .expect("the assets exist");
    let loader = Rc::new(SimpleModuleLoader::new(&assets).expect("a module root"));
    let mut context = Context::builder()
        .gc_config(small_pages_config())
        .module_loader(loader.clone())
        .build()
        .expect("a context");

    context.register_global_class::<Counter>()?;
    let (api, tally_target) = install_api(&mut context)?;

    Ok(Program {
        api,
        tally_target,
        loader,
        assets,
        context,
    })
}

/// Installs the global `api` object: a version, a nested config object, the
/// `tally` closure and the async `echo` function. Also returns a weak handle to
/// the closure's target.
fn install_api(context: &mut Context) -> JsResult<(JsObject, WeakJsObject)> {
    // A native closure whose captures hold a handle; the closure is the only
    // thing that keeps `target` alive once the local is dropped.
    let target = JsObject::with_null_proto(context);
    target.set(js_string!("n"), 0, true, context)?;
    let tally = NativeFunction::from_copy_closure_with_captures(
        context,
        |_, args, captures, context| {
            let target = captures.target.root(context);
            let n = target.get(js_string!("n"), context)?.to_i32(context)?;
            let n = n + args.get_or_undefined(0).to_i32(context)?;
            target.set(js_string!("n"), n, true, context)?;
            Ok(JsValue::from(n))
        },
        Tally {
            target: Traced::new(&target, context),
        },
    );
    let tally_target = WeakJsObject::new(&target, context);
    drop(target);

    let echo = NativeFunction::from_async_fn(context, async |_, args, _| {
        Ok(args.get_or_undefined(0).clone())
    });

    let config = boa_engine::js_object!({
        "name": "boa",
        "nested": { "deep": [1, 2, 3] }
    }, context);

    let api = ObjectInitializer::new(context)
        .property(js_string!("version"), 1, Attribute::all())
        .property(js_string!("config"), config, Attribute::all())
        .function(tally, js_string!("tally"), 1)
        .function(echo, js_string!("echo"), 1)
        .build();
    context
        .realm()
        .register_property(js_string!("api"), api.clone(), Attribute::all(), context)?;
    Ok((api, tally_target))
}

#[test]
fn closure_captures_and_built_objects_survive_collections() -> JsResult<()> {
    let mut program = program()?;
    let context = &mut program.context;

    churn(context);

    assert_eq!(
        eval(context, "api.tally(5); api.tally(2)")?,
        JsValue::from(7)
    );
    assert_eq!(
        eval(
            context,
            "api.config.nested.deep.join('-') + api.config.name"
        )?,
        js_string!("1-2-3boa").into()
    );

    // With the closure gone, nothing holds its target.
    eval(context, "delete api.tally")?;
    assert_eq!(context.collect(), Collected::Ran);
    assert!(!program.tally_target.is_upgradable(context));
    Ok(())
}

/// An instance created from Rust, whose `Traced` fields outlive the handles
/// they were made from.
#[test]
fn class_instance_keeps_its_traced_fields() -> JsResult<()> {
    let mut program = program()?;
    let context = &mut program.context;

    let counter = Counter::construct_from(context, &program.api, js_string!("from-rust"))?;
    let weak_counter = WeakJsObject::new(&counter, context);
    churn(context);
    assert_eq!(
        counter.get(js_string!("label"), context)?,
        js_string!("from-rust").into()
    );
    assert_eq!(
        counter.get(js_string!("owner"), context)?,
        program.api.clone().into()
    );
    let increment = counter.get(js_string!("increment"), context)?;
    let increment = increment.as_callable().expect("a method");
    increment.call(&counter.clone().into(), &[], context)?;
    assert_eq!(
        increment.call(&counter.clone().into(), &[], context)?,
        JsValue::from(2)
    );

    drop(counter);
    assert_eq!(context.collect(), Collected::Ran);
    assert!(!weak_counter.is_upgradable(context));
    Ok(())
}

/// A module, loaded with its dependency through `SimpleModuleLoader`, which
/// caches the dependency rooted.
#[test]
fn module_and_cached_dependency_survive_collections() -> JsResult<()> {
    let mut program = program()?;
    let context = &mut program.context;
    let loader = &program.loader;

    let main_path = program.assets.join("main.js");
    let module = Module::parse(
        Source::from_filepath(&main_path).expect("main.js exists"),
        None,
        context,
    )?;
    loader.insert(main_path.clone(), module.clone());
    let evaluation = module.load_link_evaluate(context);
    context.run_jobs()?;
    churn(context);
    assert!(matches!(evaluation.state(), PromiseState::Fulfilled(_)));
    assert_eq!(
        module.get_value(js_string!("result"), context)?,
        JsValue::from(84)
    );
    let from_module = module
        .get_value(js_string!("counter"), context)?
        .into_object()
        .expect("an instance");
    assert_eq!(
        from_module.get(js_string!("label"), context)?,
        js_string!("from-module").into()
    );
    let dep = loader
        .get(&program.assets.join("dep.js"))
        .expect("the loader caches the dependency");
    churn(context);
    assert_eq!(
        dep.get_value(js_string!("answer"), context)?,
        JsValue::from(42)
    );
    assert_eq!(loader.get(&main_path), Some(module.clone()));
    // No negative: `SimpleModuleLoader` caches its modules and cannot evict them.
    Ok(())
}

/// A pending promise resolved from Rust, a future of it, an async native
/// function and a rooted async job.
#[test]
fn promises_and_async_jobs_survive_collections() -> JsResult<()> {
    let mut program = program()?;
    let context = &mut program.context;

    let (promise, resolvers) = JsPromise::new_pending(context);
    let future = promise.clone().into_js_future(context)?;
    let echoed = eval(context, "api.echo({ tag: 'echo' })")?
        .as_promise()
        .expect("a promise");
    let job_result = JsObject::with_null_proto(context);
    let weak_job_result = WeakJsObject::new(&job_result, context);
    let job_target = job_result.clone();
    context.enqueue_job(
        NativeAsyncJob::new(async move |context| {
            let context = &mut context.borrow_mut();
            job_target.set(js_string!("done"), true, true, context)?;
            Ok(JsValue::undefined())
        })
        .into(),
    );
    churn(context);

    resolvers
        .resolve
        .call(&JsValue::undefined(), &[JsValue::from(21)], context)?;
    context.run_jobs()?;
    churn(context);

    assert_eq!(futures_lite::future::block_on(future)?, JsValue::from(21));
    let PromiseState::Fulfilled(echo) = echoed.state() else {
        panic!("the async function settled: {:?}", echoed.state());
    };
    let echo = echo.as_object().expect("the echoed object");
    assert_eq!(
        echo.get(js_string!("tag"), context)?,
        js_string!("echo").into()
    );
    assert_eq!(
        job_result.get(js_string!("done"), context)?,
        JsValue::from(true)
    );

    // The job has run and dropped its capture.
    drop(job_result);
    assert_eq!(context.collect(), Collected::Ran);
    assert!(!weak_job_result.is_upgradable(context));
    Ok(())
}
