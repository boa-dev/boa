//! Collections reached from a run nested under a builtin's Rust frame, whose
//! raw handles the roots do not reach. Such a run defers its collections to
//! the outermost run.
//!
//! Also run with `OSCARS_POISON_FREED=1`.

use std::{cell::Cell, num::NonZeroUsize, rc::Rc};

use boa_gc::{CollectTrigger, GcConfig};

use super::small_pages;

use crate::{
    Context, Source,
    builtins::{Promise, promise::OperationType},
    context::HostHooks,
    context::{Collected, ContextBuilder, default_gc_config},
    handles::NativeFunction,
    js_string,
};
use crate::{JsObject, JsValue};

/// Whether a collection ran during `f`.
fn collected(context: &mut Context, f: impl FnOnce(&mut Context)) -> bool {
    let collections = context.gc.collection_count();
    f(context);
    context.gc.collection_count() > collections
}

/// Requests a collection on every allocation, so the first safepoint of any
/// run collects unless it defers.
fn eager(mut config: GcConfig) -> GcConfig {
    config.collect_trigger = CollectTrigger::EveryBytes(NonZeroUsize::new(1).expect("non-zero"));
    config
}

fn eager_context() -> Context {
    ContextBuilder::new()
        .gc_config(eager(default_gc_config()))
        .build()
        .expect("context")
}

fn eager_small_pages_context() -> Context {
    ContextBuilder::new()
        .gc_config(eager(small_pages()))
        .build()
        .expect("context")
}

fn eval_string(source: &str, context: &mut Context) -> String {
    context
        .eval(Source::from_bytes(source))
        .unwrap_or_else(|err| panic!("eval failed: {err:?}\n{source}"))
        .to_string(context)
        .expect("to string")
        .to_std_string_escaped()
}

/// Allocates and drops enough to fill several 4096-byte pages.
const CHURN_JS: &str = "(function () { let g = []; for (let i = 0; i < 3000; i++) { g.push({ i }); if (g.length > 64) g = []; } return 0; })()";

/// `map`'s result array lives only in its Rust local; its callback `eval`
/// runs allocating code in a nested run.
#[test]
fn eval_as_map_callback_keeps_result_array() {
    let context = &mut eager_context();
    let source = format!(
        "const code = {CHURN_JS:?};
         const r = [code, code, code, code].map(eval);
         {CHURN_JS};
         r.length + ':' + r.join()"
    );
    assert_eq!(eval_string(&source, context), "4:0,0,0,0");
}

/// `JSON.parse` polls a safepoint at its run's entry.
#[test]
fn json_parse_as_map_callback_keeps_result_array() {
    let context = &mut eager_context();
    let source = format!(
        "const r = ['[1]', '[2]', '[3]', '[4]'].map(JSON.parse);
         {CHURN_JS};
         r.length + ':' + r.map(a => a[0]).join()"
    );
    assert_eq!(eval_string(&source, context), "4:1,2,3,4");
}

/// The native `next` resumes an allocating generator body.
#[test]
fn generator_next_as_map_callback_keeps_result_array() {
    let context = &mut eager_context();
    let source = format!(
        "function* g() {{ while (true) {{ {CHURN_JS}; yield {{ v: 1 }}; }} }}
         const it = g();
         const r = [0, 0, 0, 0].map(it.next.bind(it));
         {CHURN_JS};
         r.length + ':' + r.map(x => x.value.v).join()"
    );
    assert_eq!(eval_string(&source, context), "4:1,1,1,1");
}

/// `toSorted` keeps the values its getters returned only in a Rust vector
/// while the comparator `eval` runs.
#[test]
fn eval_as_sort_comparator_keeps_items() {
    let context = &mut eager_context();
    let source = format!(
        "const code = {CHURN_JS:?};
         const src = {{ length: 8 }};
         for (let i = 0; i < 8; i++) {{
             Object.defineProperty(src, i, {{
                 get() {{ return (i === 0 || i === 7) ? code : {{ v: i }}; }}
             }});
         }}
         const out = Array.prototype.toSorted.call(src, eval);
         {CHURN_JS};
         out.filter(o => typeof o === 'object').map(o => o.v).join()"
    );
    assert_eq!(eval_string(&source, context), "1,2,3,4,5,6");
}

/// `Array.from` keeps its result array in a Rust local while the native
/// `next` resumes the generator.
#[test]
fn array_from_generator_keeps_result_array() {
    let context = &mut eager_context();
    let source = format!(
        "const r = Array.from((function* () {{ for (let i = 0; i < 4; i++) {{ {CHURN_JS}; yield {{ i }}; }} }})());
         {CHURN_JS};
         r.length + ':' + r.map(o => o.i).join()"
    );
    assert_eq!(eval_string(&source, context), "4:0,1,2,3");
}

/// The same under the default context, whose own pacing requests the
/// collections.
#[test]
fn array_from_generator_keeps_result_array_default_pacing() {
    let context = &mut Context::default();
    let source = "const r = Array.from((function* () {
             for (let i = 0; i < 4; i++) {
                 let g = [];
                 for (let j = 0; j < 300000; j++) { g.push({ j }); if (g.length > 64) g = []; }
                 yield { i };
             }
         })());
         let h = []; for (let j = 0; j < 300000; j++) { h.push({ j }); if (h.length > 64) h = []; }
         r.length + ':' + r.map(o => o.i).join()";
    let mut got = String::new();
    assert!(
        collected(context, |context| got = eval_string(source, context)),
        "no collection ran"
    );
    assert_eq!(got, "4:0,1,2,3");
}

/// A promise job calls `Array.from` directly: no run is active below it,
/// but its native frame is.
#[test]
fn array_from_as_promise_reaction_keeps_result_array() {
    let context = &mut eager_context();
    let source = format!(
        "globalThis.out = 'none';
         const g = (function* () {{ for (let i = 0; i < 4; i++) {{ {CHURN_JS}; yield {{ i }}; }} }})();
         Promise.resolve(g).then(Array.from).then(r => {{ {CHURN_JS}; out = r.length + ':' + r.map(o => o.i).join(); }});
         0"
    );
    eval_string(&source, context);
    context.run_jobs().expect("jobs");
    assert_eq!(eval_string("out", context), "4:0,1,2,3");
}

/// Array destructuring's rest element (`IteratorToArray`) keeps the values
/// in a Rust vector while it steps the generator.
#[test]
fn destructuring_rest_from_generator_keeps_values() {
    let context = &mut eager_context();
    let source = format!(
        "function* g() {{ for (let i = 0; i < 5; i++) {{ {CHURN_JS}; yield {{ i }}; }} }}
         const [a, b, ...rest] = g();
         {CHURN_JS};
         [a.i, b.i, rest.map(o => o.i).join('|')].join()"
    );
    assert_eq!(eval_string(&source, context), "0,1,2|3|4");
}

/// Registers `gc()`, which calls [`Context::collect`] and returns whether it
/// ran, and `churn()`, which allocates and then calls `gc()`.
fn register_gc(context: &mut Context) {
    context
        .register_global_callable(
            js_string!("gc"),
            0,
            NativeFunction::from_fn_ptr(|_, _, context| {
                Ok(JsValue::from(context.collect() == Collected::Ran))
            }),
        )
        .expect("register gc");
    context
        .eval(Source::from_bytes(&format!(
            "globalThis.churn = function () {{ {CHURN_JS}; return gc(); }};"
        )))
        .expect("define churn");
}

/// `Array.from` over a generator with a `mapFn`, both calling `gc()` under
/// `Array.from`'s frame, over small pages.
#[test]
fn array_from_generator_with_gc_in_body() {
    let context = &mut eager_small_pages_context();
    register_gc(context);
    let got = eval_string(
        "Array.from((function* () { for (let i = 0; i < 5; i++) { churn(); yield { i }; } })(), (o) => (churn(), o.i)).join()",
        context,
    );
    assert_eq!(got, "0,1,2,3,4");
}

/// [`Context::collect`] from a native callback of `map` defers: the
/// callback is not a host call, but `map`'s frame holds its result.
#[test]
fn collect_in_native_map_callback_defers() {
    let context = &mut eager_context();
    register_gc(context);
    let source = format!(
        "const r = [1, 2, 3, 4].map(() => [gc()]);
         const s = [1, 2].map(gc);
         {CHURN_JS};
         r.length + ':' + r.join() + ':' + s.join()"
    );
    assert_eq!(
        eval_string(&source, context),
        "4:false,false,false,false:false,false"
    );
}

/// Calls [`Context::collect`] from the hooks below and records whether any
/// call ran.
#[derive(Default)]
struct CollectingHooks {
    ran: Cell<bool>,
}

impl CollectingHooks {
    fn collect(&self, context: &mut Context) {
        if context.collect() == Collected::Ran {
            self.ran.set(true);
        }
    }
}

impl HostHooks for CollectingHooks {
    fn promise_rejection_tracker(
        &self,
        _: &JsObject<Promise>,
        operation: OperationType,
        context: &mut Context,
    ) {
        if operation == OperationType::Handle {
            self.collect(context);
        }
    }

    fn max_buffer_size(&self, context: &mut Context) -> u64 {
        self.collect(context);
        1 << 20
    }
}

fn hooked_context() -> (Context, Rc<CollectingHooks>) {
    let hooks = Rc::new(CollectingHooks::default());
    let context = ContextBuilder::new()
        .host_hooks(hooks.clone())
        .build()
        .expect("context");
    (context, hooks)
}

/// `then` on a rejected promise calls the tracker while its fresh result
/// capability lives only in Rust locals.
#[test]
fn collect_in_rejection_tracker_defers() {
    let (mut context, hooks) = hooked_context();
    let context = &mut context;
    let source = format!(
        "globalThis.seen = 'none';
         const p = Promise.reject(1);
         const q = p.then(undefined, (e) => ({{ e }}));
         {CHURN_JS};
         q.then((v) => {{ globalThis.seen = 'e=' + v.e; }});
         0"
    );
    eval_string(&source, context);
    context.run_jobs().expect("jobs");
    assert_eq!(eval_string("seen", context), "e=1");
    assert!(!hooks.ran.get(), "a collection ran under `then`");
}

/// `ArrayBuffer`'s constructor holds the prototype it read from `newTarget`
/// in a Rust local across the size hook.
#[test]
fn collect_in_max_buffer_size_defers() {
    let (mut context, hooks) = hooked_context();
    let context = &mut context;
    let source = format!(
        "const nt = new Proxy(function () {{}}, {{
             get(t, k) {{ return k === 'prototype' ? {{ marker: 42 }} : t[k]; }}
         }});
         const buf = Reflect.construct(ArrayBuffer, [8], nt);
         {CHURN_JS};
         Object.getPrototypeOf(buf).marker"
    );
    assert_eq!(eval_string(&source, context), "42");
    assert!(!hooks.ran.get(), "a collection ran under `ArrayBuffer`");
}
