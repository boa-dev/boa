//! Verify that existing Rust callers can use the migrated `WinterTC` APIs through `boa_runtime`.

#![allow(unused_crate_dependencies)]

use std::any::TypeId;

#[test]
fn text_paths_are_preserved() {
    use boa_runtime::text;
    #[allow(unused_imports)] // Check the public module path even though its items are private.
    use boa_runtime::text::js_module;
    use boa_wintertc::encoding;

    assert_eq!(
        TypeId::of::<(
            text::Encoding,
            text::TextDecoder,
            text::TextDecoderOptions,
            text::TextEncoder,
        )>(),
        TypeId::of::<(
            encoding::Encoding,
            encoding::TextDecoder,
            encoding::TextDecoderOptions,
            encoding::TextEncoder,
        )>(),
    );
    text::register(None, &mut boa_engine::Context::default())
        .expect("register the text API through boa_runtime");
}

#[cfg(feature = "fetch")]
#[test]
fn abort_paths_are_preserved() {
    use boa_runtime::abort;
    #[allow(unused_imports)] // Check the public module path even though its items are private.
    use boa_runtime::abort::js_module;
    use boa_wintertc::abort as wintertc_abort;

    assert_eq!(
        TypeId::of::<(
            abort::CancellationToken,
            abort::JsAbortController,
            abort::JsAbortSignal
        )>(),
        TypeId::of::<(
            wintertc_abort::CancellationToken,
            wintertc_abort::JsAbortController,
            wintertc_abort::JsAbortSignal,
        )>(),
    );
    abort::register(None, &mut boa_engine::Context::default())
        .expect("register the abort API through boa_runtime");
}

#[cfg(feature = "url")]
#[test]
fn url_paths_are_preserved() {
    use boa_runtime::url as runtime_url;
    #[allow(unused_imports)] // Check the public module path even though its items are private.
    use boa_runtime::url::js_module;
    use boa_wintertc::url as wintertc_url;

    assert_eq!(
        TypeId::of::<(runtime_url::Url, runtime_url::UrlSearchParams)>(),
        TypeId::of::<(wintertc_url::Url, wintertc_url::UrlSearchParams)>(),
    );
    runtime_url::Url::register(None, &mut boa_engine::Context::default())
        .expect("register the URL API through boa_runtime");
}
