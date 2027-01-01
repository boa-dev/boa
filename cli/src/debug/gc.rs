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

pub(super) fn create_object(context: &mut Context) -> JsObject {
    let mut object = ObjectInitializer::new(context);
    object.function(
        NativeFunction::from_fn_ptr(collect),
        js_string!("collect"),
        0,
    );

    object.build()
}
