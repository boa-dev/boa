use super::{TryFromJs, TryIntoJs};

use crate::{Context, JsResult};

#[test]
fn int_tuple_round_trip() -> JsResult<()> {
    let context = &mut Context::default();
    let tuple = (
        -42i8,
        42u8,
        1764i16,
        7641u16,
        -((1 << 27) + 13),
        (1 << 27) + 72u32,
        (1 << 49) + 1793i64,
        (1 << 49) + 1793u64,
        -((1 << 49) + 7193i128),
        (1 << 49) + 9173u128,
    );

    let value = tuple.try_into_js(context)?;
    assert_eq!(TryFromJs::try_from_js(&value, context), Ok(tuple));
    Ok(())
}

#[test]
fn vec_round_trip() -> JsResult<()> {
    let context = &mut Context::default();
    let vec = vec![(-4i64, 2u64), (15, 15), (32, 23)];

    let value = vec.try_into_js(context)?;
    assert_eq!(Vec::<(i64, u64)>::try_from_js(&value, context), Ok(vec));
    Ok(())
}
