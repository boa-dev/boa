use crate::fetch::request::JsRequest;
use crate::fetch::response::JsResponse;
use crate::test::{TestAction, run_test_actions_with};
use boa_engine::{Context, Finalize, JsData, JsError, JsResult, JsString, Trace, js_error, js_str};
use http::Response;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use url::Url;

/// This is a special end-to-end fetcher that processes requests.
#[derive(Debug, Clone, Trace, Finalize, JsData)]
struct E2eFetcher;

impl E2eFetcher {
    fn headers(request: &JsRequest, _context: &mut Context) -> JsResult<JsResponse> {
        let url = Url::parse(&request.uri().to_string()).map_err(JsError::from_rust)?;
        let request_query: BTreeMap<String, String> = url
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();

        let Some(header) = request_query.get("header") else {
            return Err(js_error!("Invalid query."));
        };

        let mut response = Response::new(b"".to_vec());
        response.headers_mut().append(
            "x-headers",
            request
                .inner()
                .headers()
                .get(header)
                .cloned()
                .unwrap_or("--not found--".parse().unwrap()),
        );

        Ok(JsResponse::basic(
            JsString::from(url.to_string().as_str()),
            response,
        ))
    }
}

impl crate::fetch::Fetcher for E2eFetcher {
    fn fetch(
        self: Rc<Self>,
        request: JsRequest,
        _signal: Option<boa_engine::JsObject>,
        context: &RefCell<&mut Context>,
    ) -> impl Future<Output = JsResult<JsResponse>> {
        std::future::ready(match request.uri().path() {
            "/headers" => Self::headers(&request, &mut context.borrow_mut()),
            _ => Err(js_error!("Invalid request.")),
        })
    }
}

fn await_response(ctx: &mut Context) {
    let response = ctx.global_object().get(js_str!("response"), ctx).unwrap();
    response.as_promise().unwrap().await_blocking(ctx).unwrap();
}

#[test]
fn custom_header() {
    let mut context = Context::default();
    crate::register_with_fetcher(E2eFetcher, None, &mut context)
        .expect("failed to register WinterTC APIs with the test fetcher");
    run_test_actions_with(
        [
            TestAction::harness(),
            TestAction::run(
                r#"
                globalThis.response = (async () => {
                    const response = await fetch("http://unit.test/headers?header=test", {
                        headers: {
                            "test": "123",
                        },
                    });
                    assertEq(response.headers.get("x-headers"), "123");

                    const text = await response.text();
                    assertEq(text, "");
                })();
            "#,
            ),
            TestAction::inspect_context(await_response),
        ],
        &mut context,
    );
}
