use super::private::IntoJsFunctionSealed;
use super::{IntoJsFunctionCopied, UnsafeIntoJsFunction};
use crate::interop::{JsRest, TryFromJsArgument};
use crate::{Context, JsNativeError, NativeFunction, TryIntoJsResult};
use std::cell::RefCell;

/// A token to represent the context argument in the function signature.
/// This should not be used directly and has no external meaning.
#[derive(Debug, Copy, Clone)]
pub struct ContextArgToken;

macro_rules! impl_into_js_function {
    ($($id: ident: $t: ident),*) => {
        impl<$($t,)* R, T> IntoJsFunctionSealed<($($t,)*), R> for T
        where
            $($t: for<'a> TryFromJsArgument<'a> + 'static,)*
            R: TryIntoJsResult,
            T: FnMut($($t,)*) -> R + 'static
        {}

        impl<$($t,)* R, T> IntoJsFunctionSealed<($($t,)* ContextArgToken,), R> for T
        where
            $($t: for<'a> TryFromJsArgument<'a> + 'static,)*
            R: TryIntoJsResult,
            T: FnMut($($t,)* &mut Context) -> R + 'static
        {}

        impl<$($t,)* R, T> IntoJsFunctionSealed<($($t,)* JsRest<'_>,), R> for T
        where
            $($t: for<'a> TryFromJsArgument<'a> + 'static,)*
            R: TryIntoJsResult,
            T: FnMut($($t,)* JsRest<'_>) -> R + 'static
        {}

        impl<$($t,)* R, T> IntoJsFunctionSealed<($($t,)* JsRest<'_>, ContextArgToken), R> for T
        where
            $($t: for<'a> TryFromJsArgument<'a> + 'static,)*
            R: TryIntoJsResult,
            T: FnMut($($t,)* JsRest<'_>, &mut Context) -> R + 'static
        {}

        impl_into_js_function!(@unsafe [$($id: $t),*] ($($t,)*) [] [] (rest, ctx));
        impl_into_js_function!(@unsafe [$($id: $t),*] ($($t,)* JsRest<'_>,) [JsRest<'_>] [rest.into()] (rest, ctx));
        impl_into_js_function!(@unsafe [$($id: $t),*] ($($t,)* ContextArgToken,) [&mut Context] [ctx] (rest, ctx));
        impl_into_js_function!(
            @unsafe [$($id: $t),*] ($($t,)* JsRest<'_>, ContextArgToken)
            [JsRest<'_>, &mut Context] [rest.into(), ctx] (rest, ctx)
        );

        impl_into_js_function!(@copied [$($id: $t),*] ($($t,)*) [] [] (rest, ctx));
        impl_into_js_function!(@copied [$($id: $t),*] ($($t,)* JsRest<'_>,) [JsRest<'_>] [rest.into()] (rest, ctx));
        impl_into_js_function!(@copied [$($id: $t),*] ($($t,)* ContextArgToken,) [&mut Context] [ctx] (rest, ctx));
        impl_into_js_function!(
            @copied [$($id: $t),*] ($($t,)* JsRest<'_>, ContextArgToken)
            [JsRest<'_>, &mut Context] [rest.into(), ctx] (rest, ctx)
        );
    };

    (@unsafe [$($id: ident: $t: ident),*] $args: ty [$($extra: ty),*] [$($pass: expr),*] ($rest: ident, $ctx: ident)) => {
        impl<$($t,)* R, T> UnsafeIntoJsFunction<$args, R> for T
        where
            $($t: for<'a> TryFromJsArgument<'a> + 'static,)*
            R: TryIntoJsResult,
            T: FnMut($($t,)* $($extra),*) -> R + 'static,
        {
            #[allow(unused_variables)]
            unsafe fn into_js_function_unsafe(self, context: &mut Context) -> NativeFunction {
                let s = RefCell::new(self);
                // SAFETY: the caller vouches for the closure.
                unsafe {
                    NativeFunction::from_closure(context, move |this, args, $ctx| {
                        let $rest = args;
                        $(
                            let ($id, $rest) = $t::try_from_js_argument(this, $rest, $ctx)?;
                        )*
                        let result = match s.try_borrow_mut() {
                            Ok(mut f) => f($($id,)* $($pass),*),
                            Err(_) => {
                                return Err(JsNativeError::typ()
                                    .with_message("recursive calls to this function not supported")
                                    .into());
                            }
                        };
                        result.try_into_js_result($ctx)
                    })
                }
            }
        }
    };

    (@copied [$($id: ident: $t: ident),*] $args: ty [$($extra: ty),*] [$($pass: expr),*] ($rest: ident, $ctx: ident)) => {
        impl<$($t,)* R, T> IntoJsFunctionCopied<$args, R> for T
        where
            $($t: for<'a> TryFromJsArgument<'a> + 'static,)*
            R: TryIntoJsResult,
            T: Fn($($t,)* $($extra),*) -> R + Copy + 'static,
        {
            #[allow(unused_variables)]
            fn into_js_function_copied(self, context: &mut Context) -> NativeFunction {
                let s = self;
                NativeFunction::from_copy_closure(context, move |this, args, $ctx| {
                    let $rest = args;
                    $(
                        let ($id, $rest) = $t::try_from_js_argument(this, $rest, $ctx)?;
                    )*
                    let result = s($($id,)* $($pass),*);
                    result.try_into_js_result($ctx)
                })
            }
        }
    };
}

impl_into_js_function!();

impl_into_js_function!(a: A);

impl_into_js_function!(a: A, b: B);

impl_into_js_function!(a: A, b: B, c: C);

impl_into_js_function!(a: A, b: B, c: C, d: D);

impl_into_js_function!(a: A, b: B, c: C, d: D, e: E);

impl_into_js_function!(a: A, b: B, c: C, d: D, e: E, f: F);

impl_into_js_function!(a: A, b: B, c: C, d: D, e: E, f: F, g: G);

impl_into_js_function!(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H);

impl_into_js_function!(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H, i: I);

impl_into_js_function!(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H, i: I, j: J);

impl_into_js_function!(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H, i: I, j: J, k: K);

impl_into_js_function!(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H, i: I, j: J, k: K, l: L);
