//! Where the dispatch loop polls for a pending collection: at `run` entry
//! and after loop back-edges, calls and returns, not after every
//! instruction.
//!
//! Each script reads the collection count with `collections()`, a native
//! call whose own safepoint runs after the count is read. Between two reads
//! the script reaches only the poll sites under test, so the count rises
//! only if those sites poll.

use boa_gc::GcConfig;
use boa_parser::Source;

use crate::{
    Context, NativeFunction,
    builtins::string::String,
    context::{CollectKind, ContextBuilder},
    js_string,
    value::internal::JsValue,
};

/// Registers `collections()`, which returns the context's collection count.
fn register_collections(context: &mut Context) {
    context
        .register_global_callable(
            js_string!("collections"),
            0,
            NativeFunction::from_fn_ptr(|_, _, context| {
                Ok(crate::JsValue::new(context.gc.collection_count() as f64))
            }),
        )
        .unwrap();
}

/// Evaluates `source` in a context with `collections()`, and returns the
/// number it evaluates to.
fn collections_during(source: &str) -> f64 {
    let context = &mut ContextBuilder::new()
        .gc_config(GcConfig::default())
        .build()
        .expect("context");
    register_collections(context);
    context
        .eval(Source::from_bytes(source))
        .unwrap()
        .as_number()
        .expect("the script evaluates to a number")
}

/// An array literal of 256 fresh objects: straight-line allocation, with no
/// call and no loop.
fn allocation() -> std::string::String {
    format!("[{}]", "{ a: n },".repeat(256))
}

/// A loop with no calls in its body collects at its back-edge.
#[test]
fn loop_back_edge_collects() {
    let delta = collections_during(
        r"
        const before = collections();
        let i = 0;
        while (i < 200000) {
            ({ a: i, b: [i] });
            i++;
        }
        collections() - before;
        ",
    );
    assert!(delta > 0.0, "no collection inside the loop");
}

/// Recursion with no loops collects at its calls: the count rises before
/// any frame returns.
#[test]
fn call_collects() {
    let allocation = allocation();
    let delta = collections_during(&format!(
        r"
        function down(n) {{
            {allocation};
            if (n === 0) {{
                return collections();
            }}
            return down(n - 1);
        }}
        const before = collections();
        down(400) - before;
        "
    ));
    assert!(delta > 0.0, "no collection while the recursion descends");
}

/// Recursion with no loops collects at its returns: it allocates only once
/// the bottom frame has read the count.
#[test]
fn return_collects() {
    let allocation = allocation();
    let delta = collections_during(&format!(
        r"
        let mark;
        function up(n) {{
            if (n > 0) {{
                up(n - 1);
            }} else {{
                // The first call's safepoint services any request left by
                // the descent, so `mark` counts it.
                collections();
                mark = collections();
            }}
            {allocation};
        }}
        up(400);
        collections() - mark;
        "
    ));
    assert!(delta > 0.0, "no collection while the recursion returns");
}

/// A loop inside a generator body, resumed by the native `next` from a
/// script, runs in a nested run and does not collect; the script's own loop
/// afterwards takes the pending request.
#[test]
fn generator_loop_defers_to_the_outermost_run() {
    let context = &mut ContextBuilder::new()
        .gc_config(GcConfig::default())
        .build()
        .expect("context");
    register_collections(context);
    let deltas = context
        .eval(Source::from_bytes(
            r"
            function* allocate() {
                let i = 0;
                while (i < 200000) {
                    ({ a: i, b: [i] });
                    i++;
                }
                yield collections();
            }
            const before = collections();
            const inside = allocate().next().value - before;
            let i = 0;
            while (i < 1000) {
                ({ a: i });
                i++;
            }
            [inside, collections() - before].join()
            ",
        ))
        .unwrap()
        .to_string(context)
        .unwrap()
        .to_std_string_escaped();
    let (inside, after) = deltas.split_once(',').expect("two counts");
    assert_eq!(inside, "0", "the generator's loop collected under `next`");
    assert_ne!(after, "0", "the script's loop did not collect");
}

/// A loop inside an async function, resumed by a promise job, collects at
/// its back-edge.
#[test]
fn async_loop_collects() {
    let context = &mut Context::default();
    register_collections(context);
    context
        .eval(Source::from_bytes(
            r"
            var delta;
            async function allocate() {
                await null;
                const before = collections();
                let i = 0;
                while (i < 200000) {
                    ({ a: i, b: [i] });
                    i++;
                }
                delta = collections() - before;
            }
            allocate();
            ",
        ))
        .unwrap();
    context.run_jobs().unwrap();

    let delta = context
        .global_object()
        .get(js_string!("delta"), context)
        .unwrap()
        .as_number()
        .expect("the job ran");
    assert!(
        delta > 0.0,
        "no collection inside the async function's loop"
    );
}

/// `String.prototype.repeat` charges each repetition through
/// `IncrementLoopIteration::operation`, inside native code. That must not
/// collect, even with a request pending at host-call depth 0: the request
/// waits for the next VM safepoint.
#[test]
fn native_loop_iteration_does_not_collect() {
    let context = &mut Context::default();
    let collections = context.gc.collection_count();
    context.request_collect(CollectKind::Any);

    let this = JsValue::from(js_string!("ab"));
    let repeated = String::repeat(&this, &[JsValue::from(1000.0)], context).unwrap();
    assert_eq!(repeated.as_string().map(|s| s.len()), Some(2000));

    assert_eq!(
        context.gc.collection_count(),
        collections,
        "the native loop collected"
    );
    assert!(context.gc.collect_requested(), "the request was dropped");

    context.eval(Source::from_bytes("0")).unwrap();
    assert!(
        context.gc.collection_count() > collections,
        "the next safepoint did not collect"
    );
}
