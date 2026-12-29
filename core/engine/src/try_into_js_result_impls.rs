//! Declare implementations of [`TryIntoJsResult`] trait for various types.

use crate::value::TryIntoJs;
use crate::{Context, RawResult, RawValue, TryIntoJsResult};

impl<T> TryIntoJsResult for T
where
    T: TryIntoJs,
{
    fn try_into_js_result(self, ctx: &mut Context) -> RawResult<RawValue> {
        self.try_into_js(ctx)
    }
}

impl<T> TryIntoJsResult for RawResult<T>
where
    T: TryIntoJsResult,
{
    fn try_into_js_result(self, cx: &mut Context) -> RawResult<RawValue> {
        self.and_then(|value| value.try_into_js_result(cx))
    }
}
