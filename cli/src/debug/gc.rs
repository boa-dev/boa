#[cfg(feature = "gc-diagnostics")]
use boa_engine::property::Attribute;
use boa_engine::{
    Context, JsObject, JsResult, JsValue, NativeFunction, context::CollectKind, js_string,
    object::ObjectInitializer,
};

/// Triggers a full garbage collection.
///
/// The collection runs at the next safepoint, right after this function
/// returns to the VM: collecting here could free or move handles that the
/// engine's frames calling this function hold unrooted.
fn collect(_: &JsValue, _: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    context.request_collect(CollectKind::Full);
    Ok(JsValue::undefined())
}

/// Get the garbage collector statistics of the current context.
///
/// `collections` counts the collections so far; `report` is the collector's
/// pause report (count, total, max and percentiles per collection kind).
#[cfg(feature = "gc-diagnostics")]
fn stats(_: &JsValue, _: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let stats = context.gc_stats();
    let report = js_string!(stats.to_string());

    let object = ObjectInitializer::new(context)
        .property(
            js_string!("collections"),
            stats.collections(),
            Attribute::all(),
        )
        .property(js_string!("report"), report, Attribute::all())
        .build();

    Ok(object.into())
}

pub(super) fn create_object(context: &mut Context) -> JsObject {
    let mut object = ObjectInitializer::new(context);
    object.function(
        NativeFunction::from_fn_ptr(collect),
        js_string!("collect"),
        0,
    );

    #[cfg(feature = "gc-diagnostics")]
    object.function(NativeFunction::from_fn_ptr(stats), js_string!("stats"), 0);

    object.build()
}
