use std::{
    cell::{Cell, RefCell},
    pin::{Pin, pin},
    rc::Rc,
};

use boa_parser::Source;
use futures_lite::future;

use super::{collect_at_safepoint, marked_object, small_pages_context};

use crate::{
    Context, NativeFunction, TestAction,
    context::{CollectKind, ContextBuilder, time::FixedClock},
    job::{GenericJob, JobExecutor, NativeAsyncJob, NativeJob, PromiseJob, SimpleJobExecutor},
    js_string,
    object::WeakJsObject,
    object::internal::JsObject,
    run_test_actions_with,
    value::internal::JsValue,
};

/// Registers `requestCollect()`, which makes the next safepoint collect.
fn register_request_collect(context: &mut Context) {
    context
        .register_global_callable(
            js_string!("requestCollect"),
            0,
            NativeFunction::from_fn_ptr(|_, _, context| {
                context.request_collect(CollectKind::Any);
                Ok(crate::JsValue::undefined())
            }),
        )
        .unwrap();
}

/// An async function resumed by `await` runs in a promise reaction job at
/// host-call depth 0, so a collection can run while the job's captures are
/// in use.
#[test]
fn collection_inside_promise_reaction_job() {
    let context = &mut Context::default();
    register_request_collect(context);
    let collections = context.gc.collection_count();
    context
        .eval(Source::from_bytes(
            r"
            var result;
            async function f() {
                await null;
                requestCollect();
                const kept = { values: [1, 2, 3] };
                await null;
                return kept.values.length;
            }
            f().then((v) => { result = v; });
            ",
        ))
        .unwrap();
    context.run_jobs().unwrap();
    assert!(
        context.gc.collection_count() > collections,
        "no collection ran in the job"
    );

    let result = context
        .global_object()
        .get(js_string!("result"), context)
        .unwrap();
    assert_eq!(result, crate::JsValue::new(3));
}

#[test]
fn test_async_job_not_blocking_event_loop() {
    let clock = Rc::new(FixedClock::default());
    let context = &mut ContextBuilder::default()
        .clock(clock.clone())
        .build()
        .unwrap();

    run_test_actions_with(
        [TestAction::inspect_context_async(async move |ctx| {
            let executor = ctx.downcast_job_executor::<SimpleJobExecutor>().unwrap();
            let ctx = &RefCell::new(ctx);

            let mut event_loop = pin!(future::poll_once(executor.run_jobs_async(ctx)));

            // There are no jobs in our queue. Push
            // an async job that will consistently yield to the executor.
            ctx.borrow_mut().enqueue_job(
                NativeAsyncJob::new(async |_| {
                    loop {
                        future::yield_now().await;
                    }
                })
                .into(),
            );

            // Then, start the event loop
            assert!(event_loop.as_mut().await.is_none());

            let checker = Rc::new(Cell::new(false));
            {
                let checker = checker.clone();
                // At this point, the event loop should have yielded again to the async executor.
                // Thus, enqueue a generic job that should resolve in the next loop.
                let realm = ctx.borrow().realm();
                let job = GenericJob::new(
                    move |_| {
                        checker.set(true);
                        Ok(crate::JsValue::undefined())
                    },
                    &realm,
                    &ctx.borrow(),
                );
                ctx.borrow_mut().enqueue_job(job.into());
            }

            // Next iteration of the event loop
            assert!(event_loop.as_mut().await.is_none());

            // At this point, our generic job should have been executed.
            assert!(checker.get());
        })],
        context,
    );
}

/// Each job built with a realm reports it, one built without reports none,
/// and an async job's future is `Unpin`, so it can be polled through
/// `Pin::new`.
#[test]
fn jobs_report_their_realm() {
    let context = &mut Context::default();
    let realm = context.create_realm().expect("create realm");

    let job = NativeJob::with_realm(|_| Ok(crate::JsValue::undefined()), realm.clone());
    assert_eq!(job.realm(context), Some(realm.clone()));
    let job = NativeJob::new(|_| Ok(crate::JsValue::undefined()));
    assert_eq!(job.realm(context), None);

    let job = PromiseJob::with_realm(|_| Ok(crate::JsValue::undefined()), realm.clone());
    assert_eq!(job.realm(context), Some(realm.clone()));
    let job = PromiseJob::new(|_| Ok(crate::JsValue::undefined()));
    assert_eq!(job.realm(context), None);

    let job = NativeAsyncJob::new(async |_| Ok(crate::JsValue::undefined()));
    assert_eq!(job.realm(context), None);
    let expected = realm.clone();
    let job = NativeAsyncJob::with_realm(
        async move |context: &RefCell<&mut Context>| {
            assert_eq!(context.borrow().realm(), expected);
            Ok(crate::JsValue::from(7))
        },
        realm.clone(),
    );
    assert_eq!(job.realm(context), Some(realm));

    let context = &RefCell::new(context);
    let mut call = job.call(context);
    let output = future::block_on(future::poll_fn(|cx| Pin::new(&mut call).poll(cx)));
    assert_eq!(output, Ok(crate::JsValue::from(7)));
}

/// A [`marked_object`] as the raw handle a job captures, and a weak handle
/// that follows it.
fn marked_object_among_garbage(context: &mut Context) -> (JsObject, WeakJsObject) {
    let object = marked_object(42, context);
    let weak = WeakJsObject::new(&object, context);
    (object.raw(), weak)
}

/// Allocates `count` unreachable boxes the size of a job's captures, so that
/// captures allocated among them sit in a sparse slab after a collection.
fn allocate_captures_garbage(context: &Context, count: usize) {
    for _ in 0..count {
        let _ = context.mc().alloc(JsValue::undefined());
    }
}

/// What a job saw of its captured object: its address and its marker.
type Seen = Rc<Cell<Option<(usize, i32)>>>;

fn see(seen: &Seen, object: &JsObject, context: &mut Context) {
    let marker = object
        .get(js_string!("marker"), context)
        .expect("read marker")
        .as_i32()
        .expect("an integer marker");
    seen.set(Some((object.addr(), marker)));
}

/// Checks what the job saw against the object's current address.
fn assert_saw_current(seen: &Seen, weak: &WeakJsObject, context: &Context) {
    let (addr, marker) = seen.get().expect("the job ran");
    assert_eq!(marker, 42);
    let now = weak
        .upgrade(context)
        .expect("captures keep the object")
        .addr();
    assert_eq!(addr, now, "the job saw a stale address");
}

/// A queued job's captures are its only root. They survive a collection.
#[test]
fn queued_job_captures_survive_collection() {
    let context = &mut small_pages_context();
    let (object, weak) = marked_object_among_garbage(context);
    let seen = Seen::default();
    allocate_captures_garbage(context, 200);
    let job = {
        let seen = seen.clone();
        PromiseJob::with_realm_and_captures(
            context,
            object,
            move |context, object| {
                see(&seen, &object, context);
                Ok(JsValue::undefined())
            },
            context.internal_realm(),
        )
    };
    allocate_captures_garbage(context, 200);
    context.internal_enqueue_job(job.into());

    collect_at_safepoint(context);
    allocate_captures_garbage(context, 2000);
    context.run_jobs().expect("jobs");

    assert_saw_current(&seen, &weak, context);
}

/// A running async job's captures stay valid across an await, while a
/// collection runs between its polls.
#[test]
fn async_job_captures_survive_collection_across_an_await() {
    let context = &mut small_pages_context();
    let (object, _) = marked_object_among_garbage(context);
    let (inner, inner_weak) = {
        let inner = marked_object(43, context);
        let weak = WeakJsObject::new(&inner, context);
        (inner.raw(), weak)
    };
    object
        .set(js_string!("inner"), inner, true, context)
        .expect("define inner");
    let (seen, inner_seen) = (Seen::default(), Seen::default());
    allocate_captures_garbage(context, 200);
    let job = {
        let (seen, inner_seen) = (seen.clone(), inner_seen.clone());
        NativeAsyncJob::new_with_captures(
            context,
            object,
            async move |context: &RefCell<&mut Context>, object| {
                future::yield_now().await;
                let context = &mut context.borrow_mut();
                see(&seen, &object, context);
                let inner = object
                    .get(js_string!("inner"), context)
                    .expect("read inner")
                    .as_object()
                    .expect("an object");
                see(&inner_seen, &inner, context);
                Ok(JsValue::undefined())
            },
        )
    };
    allocate_captures_garbage(context, 200);

    {
        let cell = RefCell::new(&mut *context);
        let mut running = pin!(job.call(&cell));
        assert!(future::block_on(future::poll_once(&mut running)).is_none());
        {
            let context = &mut **cell.borrow_mut();
            collect_at_safepoint(context);
            allocate_captures_garbage(context, 2000);
        }
        future::block_on(running).expect("job");
    }

    let (_, marker) = seen.get().expect("the job ran");
    assert_eq!(marker, 42);
    let (inner_addr, inner_marker) = inner_seen.get().expect("the job ran");
    assert_eq!(inner_marker, 43);
    let inner_now = inner_weak
        .upgrade(context)
        .expect("captures keep the object")
        .addr();
    assert_eq!(inner_addr, inner_now, "the job saw a stale address");
}

/// A collection may run inside a job; the rooted handles its closure holds
/// stay valid.
#[test]
fn collection_runs_inside_a_job() {
    let context = &mut small_pages_context();
    let (object, weak) = marked_object_among_garbage(context);
    let held = object.root(context);
    let seen = Seen::default();
    let job = {
        let seen = seen.clone();
        PromiseJob::new(move |context| {
            context.request_collect(CollectKind::Full);
            context.eval(Source::from_bytes("0"))?;
            see(&seen, &held.raw_in(context), context);
            Ok(crate::JsValue::undefined())
        })
    };
    let collections = context.gc.collection_count();
    context.enqueue_job(job.into());
    context.run_jobs().expect("jobs");
    assert!(
        context.gc.collection_count() > collections,
        "no collection ran"
    );

    assert_saw_current(&seen, &weak, context);
}
