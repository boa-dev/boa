use std::{
    collections::{BTreeMap, HashMap, HashSet},
    hash::{BuildHasher, Hash},
};

use boa_string::StaticJsStrings;
use num_bigint::BigInt;

use super::IntoRooted;
use crate::{
    Context, JsArray, JsBigInt, JsMap, JsNativeError, JsObject, JsResult, JsSet, JsString,
    JsSymbol, JsValue, ValueHandle,
    class::Class,
    js_error,
    object::NativeObject,
    value::{self, Convert, Nullable},
};

/// Converts a value handle into a Rust value.
///
/// `V` is the value handle and defaults to [`JsValue`].
/// `#[derive(TryFromJs)]` implements it.
///
/// Implemented for the primitive Rust types, [`JsString`], [`JsBigInt`],
/// [`JsValue`], [`JsObject`] and the typed object wrappers, and for
/// `Option`, `Vec`, tuples, `BTreeMap`, `HashMap`, [`Nullable`] and
/// [`Convert`] of convertible types. Typed closures convert their arguments
/// with it, as do `#[boa_class]` methods, [`JsValue::try_js_into`] and the
/// fields of a `#[derive(TryFromJs)]` type.
///
/// ```
/// # use boa_engine::{Context, IntoJsFunctionCopied, JsNativeError, JsResult, JsValue, js_string};
/// # use boa_engine::value::{TryFromJs, TryIntoJs};
/// #[derive(Debug, PartialEq)]
/// enum Mode {
///     Fast,
///     Slow,
/// }
///
/// impl TryFromJs for Mode {
///     fn try_from_js(value: &JsValue, context: &mut Context) -> JsResult<Self> {
///         match value.to_string(context)?.to_std_string_escaped().as_str() {
///             "fast" => Ok(Self::Fast),
///             "slow" => Ok(Self::Slow),
///             _ => Err(JsNativeError::typ().with_message("not a mode").into()),
///         }
///     }
/// }
///
/// impl TryIntoJs for Mode {
///     fn try_into_js(&self, _: &mut Context) -> JsResult<JsValue> {
///         Ok(match self {
///             Self::Fast => js_string!("fast").into(),
///             Self::Slow => js_string!("slow").into(),
///         })
///     }
/// }
///
/// # fn main() -> JsResult<()> {
/// let context = &mut Context::default();
/// let flip = (|mode: Mode| match mode {
///     Mode::Fast => Mode::Slow,
///     Mode::Slow => Mode::Fast,
/// })
/// .into_js_function_copied(context);
/// let flipped = flip.call(&JsValue::undefined(), &[js_string!("fast").into()], context)?;
/// assert_eq!(flipped.try_js_into::<Mode>(context)?, Mode::Slow);
/// # Ok(())
/// # }
/// ```
pub trait TryFromJs<V: ValueHandle = JsValue>: Sized {
    /// Converts `value`.
    ///
    /// # Errors
    ///
    /// If `value` does not convert.
    fn try_from_js(value: &V, context: &mut Context) -> Result<Self, V::Error>;
}

/// Converts a Rust value into a value handle.
///
/// `V` is the value handle and defaults to [`JsValue`].
/// `#[derive(TryIntoJs)]` implements it.
///
/// Implemented for the primitive Rust types, [`JsString`], [`JsBigInt`],
/// [`JsSymbol`], the handles, `Option`, `Vec`, tuples, `HashSet`, `HashMap`
/// and [`Nullable`] of convertible types, and every [`Class`](crate::class::Class)
/// that is `Clone`, as an instance holding a clone.
pub trait TryIntoJs<V: ValueHandle = JsValue> {
    /// Converts `self`.
    ///
    /// # Errors
    ///
    /// If `self` does not convert.
    fn try_into_js(&self, context: &mut Context) -> Result<V, V::Error>;
}

/// Converts a Rust value, or a [`JsResult`] of one, into the result of a
/// native function.
///
/// Implemented for every [`TryIntoJs`] type and for a [`JsResult`] of one;
/// typed closures ([`IntoJsFunctionCopied`](crate::IntoJsFunctionCopied),
/// [`UnsafeIntoJsFunction`](crate::UnsafeIntoJsFunction)) return it.
pub trait TryIntoJsResult {
    /// Converts `self`.
    ///
    /// # Errors
    ///
    /// The error `self` holds, or the conversion's.
    fn try_into_js_result(self, context: &mut Context) -> JsResult<JsValue>;
}

impl<T: TryIntoJs> TryIntoJsResult for T {
    fn try_into_js_result(self, context: &mut Context) -> JsResult<JsValue> {
        self.try_into_js(context)
    }
}

impl<T: TryIntoJsResult> TryIntoJsResult for JsResult<T> {
    fn try_into_js_result(self, context: &mut Context) -> JsResult<JsValue> {
        self.and_then(|value| value.try_into_js_result(context))
    }
}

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

impl<T: TryFromJs> TryFromJs for Option<T> {
    fn try_from_js(value: &JsValue, context: &mut Context) -> JsResult<Self> {
        if value.is_undefined() {
            Ok(None)
        } else {
            T::try_from_js(value, context).map(Some)
        }
    }
}

impl<T: TryFromJs> TryFromJs for Vec<T> {
    fn try_from_js(value: &JsValue, context: &mut Context) -> JsResult<Self> {
        let Some(object) = value.as_object() else {
            return Err(JsNativeError::typ()
                .with_message("cannot convert value to a Vec")
                .into());
        };
        let length = object.get(StaticJsStrings::LENGTH, context)?;
        if length.is_null_or_undefined() {
            return Err(js_error!(TypeError: "Not an array"));
        }
        let length = usize::try_from(length.to_length(context)?).map_err(|e| {
            JsNativeError::typ().with_message(format!("could not convert length to usize: {e}"))
        })?;
        let mut vec = Vec::with_capacity(length);
        for i in 0..length {
            let element = object.get(i, context)?;
            vec.push(T::try_from_js(&element, context)?);
        }
        Ok(vec)
    }
}

impl<T: TryFromJs> TryFromJs for Nullable<T> {
    fn try_from_js(value: &JsValue, context: &mut Context) -> JsResult<Self> {
        if value.is_null() {
            Ok(Nullable::Null)
        } else {
            T::try_from_js(value, context).map(Nullable::NonNull)
        }
    }
}

fn map_from_js<K, V, M>(value: &JsValue, name: &str, context: &mut Context) -> JsResult<M>
where
    K: TryFromJs,
    V: TryFromJs,
    M: Default + Extend<(K, V)> + FromIterator<(K, V)>,
{
    let Some(object) = value.as_object() else {
        return Err(JsNativeError::typ()
            .with_message(format!("cannot convert value to a {name}"))
            .into());
    };

    if let Ok(js_map) = JsMap::try_from(object.clone()) {
        let mut map = M::default();
        js_map.for_each_native(|key, value| {
            let entry = (
                K::try_from_js(&key, context)?,
                V::try_from_js(&value, context)?,
            );
            map.extend([entry]);
            Ok(())
        })?;
        return Ok(map);
    }

    object
        .own_property_keys(context)?
        .into_iter()
        .map(|key| {
            let value = object.get(key.clone(), context)?;
            Ok((
                K::try_from_js(&key.into(), context)?,
                V::try_from_js(&value, context)?,
            ))
        })
        .collect()
}

impl<K, V> TryFromJs for BTreeMap<K, V>
where
    K: TryFromJs + Ord,
    V: TryFromJs,
{
    fn try_from_js(value: &JsValue, context: &mut Context) -> JsResult<Self> {
        map_from_js(value, "BTreeMap", context)
    }
}

impl<K, V, S> TryFromJs for HashMap<K, V, S>
where
    K: TryFromJs + Ord + Hash,
    V: TryFromJs,
    S: BuildHasher + Default,
{
    fn try_from_js(value: &JsValue, context: &mut Context) -> JsResult<Self> {
        map_from_js(value, "HashMap", context)
    }
}

macro_rules! tuple_from_js {
    ($($name:ident),*) => {
        impl<$($name: TryFromJs),*> TryFromJs for ($($name,)*) {
            fn try_from_js(value: &JsValue, context: &mut Context) -> JsResult<Self> {
                let mut elements = Vec::<JsValue>::try_from_js(value, context)?.into_iter();
                Ok(($(
                    $name::try_from_js(&elements.next().unwrap_or_default(), context)?,
                )*))
            }
        }
    };
}

tuple_from_js!(A);
tuple_from_js!(A, B);
tuple_from_js!(A, B, C);
tuple_from_js!(A, B, C, D);
tuple_from_js!(A, B, C, D, E);
tuple_from_js!(A, B, C, D, E, F);
tuple_from_js!(A, B, C, D, E, F, G);
tuple_from_js!(A, B, C, D, E, F, G, H);
tuple_from_js!(A, B, C, D, E, F, G, H, I);
tuple_from_js!(A, B, C, D, E, F, G, H, I, J);

#[cfg(feature = "either")]
impl<L: TryFromJs, R: TryFromJs> TryFromJs for either::Either<L, R> {
    #[inline]
    fn try_from_js(value: &JsValue, context: &mut Context) -> JsResult<Self> {
        L::try_from_js(value, context)
            .map(Self::Left)
            .or_else(|_| R::try_from_js(value, context).map(Self::Right))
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

impl<T: Class + Clone> TryIntoJs for T {
    fn try_into_js(&self, context: &mut Context) -> JsResult<JsValue> {
        let object = T::from_data(self.clone(), context)?;
        Ok(object.into())
    }
}

impl<T: TryIntoJs> TryIntoJs for Option<T> {
    fn try_into_js(&self, context: &mut Context) -> JsResult<JsValue> {
        match self {
            Some(value) => value.try_into_js(context),
            None => Ok(JsValue::undefined()),
        }
    }
}

impl<T: TryIntoJs> TryIntoJs for Nullable<T> {
    fn try_into_js(&self, context: &mut Context) -> JsResult<JsValue> {
        match self {
            Nullable::Null => Ok(JsValue::null()),
            Nullable::NonNull(value) => value.try_into_js(context),
        }
    }
}

impl<T: TryIntoJs> TryIntoJs for Vec<T> {
    fn try_into_js(&self, context: &mut Context) -> JsResult<JsValue> {
        let elements = self
            .iter()
            .map(|value| value.try_into_js(context))
            .collect::<JsResult<Vec<_>>>()?;
        Ok(JsArray::from_iter(elements, context).into())
    }
}

macro_rules! tuple_into_js {
    ($($names:ident : $ts:ident),+) => {
        impl<$($ts: TryIntoJs,)+> TryIntoJs for ($($ts,)+) {
            fn try_into_js(&self, context: &mut Context) -> JsResult<JsValue> {
                let ($($names,)+) = self;
                let elements = [$($names.try_into_js(context)?,)+];
                Ok(JsArray::from_iter(elements, context).into())
            }
        }
    };
}

tuple_into_js!(a: A);
tuple_into_js!(a: A, b: B);
tuple_into_js!(a: A, b: B, c: C);
tuple_into_js!(a: A, b: B, c: C, d: D);
tuple_into_js!(a: A, b: B, c: C, d: D, e: E);
tuple_into_js!(a: A, b: B, c: C, d: D, e: E, f: F);
tuple_into_js!(a: A, b: B, c: C, d: D, e: E, f: F, g: G);
tuple_into_js!(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H);
tuple_into_js!(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H, i: I);
tuple_into_js!(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H, i: I, j: J);
tuple_into_js!(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H, i: I, j: J, k: K);

impl<T: TryIntoJs, S> TryIntoJs for HashSet<T, S> {
    fn try_into_js(&self, context: &mut Context) -> JsResult<JsValue> {
        let set = JsSet::new(context);
        for value in self {
            let value = value.try_into_js(context)?;
            set.add(value, context)?;
        }
        Ok(set.into())
    }
}

impl<K: TryIntoJs, V: TryIntoJs, S> TryIntoJs for HashMap<K, V, S> {
    fn try_into_js(&self, context: &mut Context) -> JsResult<JsValue> {
        let map = JsMap::new(context);
        for (key, value) in self {
            let key = key.try_into_js(context)?;
            let value = value.try_into_js(context)?;
            map.set(key, value, context)?;
        }
        Ok(map.into())
    }
}

#[cfg(test)]
mod tests;
