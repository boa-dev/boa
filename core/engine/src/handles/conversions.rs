use num_bigint::BigInt;

use super::IntoRooted;
use crate::{
    Context, JsBigInt, JsNativeError, JsObject, JsResult, JsString, JsSymbol, JsValue,
    object::NativeObject,
    value::{self, Convert, TryFromJs, TryIntoJs},
};

fn from_raw<T: TryFromJs<value::internal::JsValue>>(
    value: &JsValue,
    context: &mut Context,
) -> JsResult<T> {
    let raw = value.raw_in(context);
    T::try_from_js(&raw, context).map_err(|err| err.into_rooted(context))
}

macro_rules! convert_by_raw {
    ($($t:ty),* $(,)?) => {
        $(
            impl TryFromJs for $t {
                #[inline]
                fn try_from_js(value: &JsValue, context: &mut Context) -> JsResult<Self> {
                    from_raw(value, context)
                }
            }
        )*
    };
}

convert_by_raw!(
    bool,
    (),
    String,
    JsString,
    JsBigInt,
    BigInt,
    f64,
    i8,
    u8,
    i16,
    u16,
    i32,
    u32,
    i64,
    u64,
    usize,
    i128,
    u128,
);
convert_by_raw!(
    Convert<i8>,
    Convert<i16>,
    Convert<i32>,
    Convert<u8>,
    Convert<u16>,
    Convert<u32>,
    Convert<f64>,
    Convert<String>,
    Convert<JsString>,
    Convert<bool>,
);

impl TryFromJs for JsValue {
    #[inline]
    fn try_from_js(value: &JsValue, _: &mut Context) -> JsResult<Self> {
        Ok(value.clone())
    }
}

impl TryFromJs for JsObject {
    fn try_from_js(value: &JsValue, _: &mut Context) -> JsResult<Self> {
        value.as_object().ok_or_else(|| {
            JsNativeError::typ()
                .with_message("cannot convert value to a Object")
                .into()
        })
    }
}

macro_rules! into_js_by_raw {
    ($($t:ty),* $(,)?) => {
        $(
            impl TryIntoJs for $t {
                #[inline]
                fn try_into_js(&self, context: &mut Context) -> JsResult<JsValue> {
                    TryIntoJs::<value::internal::JsValue>::try_into_js(self, context).into_rooted(context)
                }
            }
        )*
    };
}

into_js_by_raw!(
    bool,
    &str,
    String,
    i8,
    u8,
    i16,
    u16,
    i32,
    u32,
    f32,
    f64,
    i64,
    u64,
    isize,
    usize,
    i128,
    u128,
    (),
    JsString,
    JsBigInt,
    JsSymbol,
);

impl TryIntoJs for JsValue {
    #[inline]
    fn try_into_js(&self, _: &mut Context) -> JsResult<JsValue> {
        Ok(self.clone())
    }
}

impl<T: NativeObject> TryIntoJs for JsObject<T> {
    #[inline]
    fn try_into_js(&self, _: &mut Context) -> JsResult<JsValue> {
        Ok(self.clone().upcast().into())
    }
}

#[cfg(test)]
mod tests;
