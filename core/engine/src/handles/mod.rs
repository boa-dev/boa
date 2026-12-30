//! The public handle types: rooted handles over the engine's internal ones.
//!
//! The engine runs on internal handles (`crate::value::internal::JsValue`,
//! `crate::object::internal::JsObject`, …): heap pointers that stay valid only until the next
//! collection. They are crate-private, in an `internal` child of the module that names them. The
//! public API uses the rooted handles of this module ([`JsValue`], [`JsObject`], …) and
//! [`Traced`], re-exported under the original public paths (`boa_engine::JsValue`,
//! `boa_engine::object::builtins::JsArray`, `boa_engine::realm::Realm`, …).
//!
//! Each public method reads the internal handle, checking that it belongs to the context, calls
//! the internal method of the same name and roots the result ([`IntoRooted`]). Callbacks the
//! engine calls (native functions, host hooks, module loaders, job executors) get rooted
//! arguments and hand back unrooted results.
//!
//! TODO: rename the internal unrooted handle types to `UnrootedJsValue`, `UnrootedJsObject`, …
//! so they cannot be confused with the public rooted handles of the same name.

use crate::{
    Context, JsBigInt, JsString, JsSymbol,
    builtins::{
        array_buffer::{AlignedVec, SharedArrayBuffer},
        iterable::IteratorHint,
        promise::{PromiseState, ResolvingFunctions},
    },
    object::{IntegrityLevel, NativeObject},
    property::{Attribute, PropertyKey, PropertyNameKind},
    value::{AbstractRelation, IntegerOrInfinity, JsVariant, Numeric, PreferredType, Type},
};
use smallvec::SmallVec;

macro_rules! forward {
    (
        $cx:ident;
        $(
            $(#[$attr:meta])*
            fn $name:ident $(<$($gen:ident: $bound:path),+>)?
                ($($arg:ident: $ty:ty $(as $conv:ty)?),* $(,)?) -> $ret:ty
                => ($($e:expr),* $(,)?);
        )*
    ) => {
        $(
            $(#[$attr])*
            pub fn $name $(<$($gen: $bound),+>)? (
                &self,
                $($arg: $ty,)*
                $cx: &mut $crate::Context,
            ) -> $ret {
                let raw = self.raw_in($cx);
                $(
                    let $arg = $(::core::convert::Into::<$conv>::into)? ($arg);
                    let $arg = $crate::handles::IntoRaw::into_raw(&$arg, $cx);
                )*
                $crate::handles::IntoRooted::into_rooted(raw.$name($($e,)* $cx), $cx)
            }
        )*
    };
}

mod no_trace {
    /// Never implemented: a rooted handle's `Trace` impl requires it, so a
    /// `#[derive(Trace)]` type holding a rooted handle fails to compile with
    /// this message.
    #[diagnostic::on_unimplemented(
        message = "a rooted handle cannot be stored in a `Trace` type",
        label = "a rooted handle is a root, not a traced edge",
        note = "hold a `boa_engine::Traced` of the handle instead, and call `Traced::root` to use it",
        note = "a root inside a GC-managed value keeps alive any cycle through it; `#[unsafe_ignore_trace]` opts the field out of tracing and leaks such cycles"
    )]
    pub trait UseTracedInstead {}
}

/// Makes `#[derive(Trace)]` reject the rooted handle types with an error
/// pointing to [`Traced`]: their `Trace` impls require a trait nothing
/// implements. The bound is higher-ranked so that it is not a trivially
/// false bound, which the compiler would reject at the impl itself.
macro_rules! reject_trace {
    ($([$($gen:tt)*] $t:ty),* $(,)?) => {
        $(
            // SAFETY: never used: the bound does not hold.
            unsafe impl<$($gen)*> boa_gc::Trace for $t
            where
                for<'a> &'a $t: $crate::handles::no_trace::UseTracedInstead,
            {
                fn trace(&self, _: &mut boa_gc::Tracer<'_>) {
                    unreachable!("a rooted handle is never traced")
                }
            }
        )*
    };
}

mod builders;
mod builtins;
mod class;
mod context;
mod conversions;
mod error;
mod hooks;
mod interop;
mod intrinsics;
mod iterator;
mod job;
mod loader;
mod module;
mod native_error;
mod native_function;
mod object;
mod property;
mod realm;
mod record;
mod script;
mod traced;
mod value;
mod value_handle;
mod weak;

pub(crate) use crate::property::PropertyDescriptor;
pub(crate) use crate::{
    error::TryNativeError,
    job::{Job, NativeAsyncJob},
    native_function::NativeFunction,
};
pub use builders::{
    ConstructorBuilder, FunctionObjectBuilder, ObjectInitializer, StandardConstructor,
};
pub use builtins::*;
pub(crate) use class::internal_init_class;
pub use class::{Class, ClassBuilder};
pub use conversions::{TryFromJs, TryIntoJs, TryIntoJsResult};
pub use error::{JsError, JsResult};
pub use hooks::{DefaultHooks, HostHooks};
pub use interop::{
    IntoJsFunctionCopied, JsArgs, JsClass, JsRest, TryFromJsArgument, TryIntoJsArguments,
    UnsafeIntoJsFunction,
};
pub use intrinsics::{IntrinsicObjects, Intrinsics, IteratorPrototypes, StandardConstructors};
pub use iterator::{IteratorRecord, IteratorResult};
pub use job::JobExecutor;
pub use loader::{DynModuleLoader, IntoJsModule, ModuleLoader, Referrer};
pub use module::{ActiveRunnable, Module};
pub use native_error::JsNativeError;
pub use native_function::NativeFunctionPointer;
pub(crate) use native_function::call_rooted_fn;
pub use object::{JsObject, Ref, RefMut};
pub use realm::Realm;
pub use script::Script;
pub use traced::{Traced, TracedHandle};
pub use value::JsValue;
pub use value_handle::ValueHandle;
pub use weak::WeakJsObject;

/// Creates a [`JsError`] from a value or a string literal. Optionally the
/// first argument of the macro can be a type of error (such as `TypeError` or
/// `RangeError`).
///
/// Can be used with an expression that converts into [`JsValue`] or a format
/// string with arguments.
///
/// # Native Errors
///
/// The only native error that is not buildable using this macro is
/// `AggregateError`, which requires multiple error objects available at
/// construction.
///
/// [`InternalError`][mdn] is non-standard and unsupported in Boa.
///
/// All other native error types can be created from the macro using their
/// JavaScript name followed by a colon, as in the examples below.
///
/// # Examples
///
/// ```
/// # use boa_engine::{Context, JsError, JsValue, js_error};
/// let context = &mut Context::default();
///
/// let error: JsError = js_error!(TypeError: "bad {}", 1);
/// assert_eq!(error.as_native().map(|err| err.message()), Some("bad 1"));
///
/// let error = js_error!("error: {}", 5);
/// assert_eq!(
///     error.as_opaque().unwrap().to_string(context).unwrap(),
///     "error: 5"
/// );
///
/// // Non-string literals must be used as an expression.
/// let error = js_error!({ true });
/// assert_eq!(error.as_opaque(), Some(JsValue::from(true)));
/// ```
///
/// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/InternalError
#[macro_export]
macro_rules! js_error {
    (Error: $($rest: tt)+) => { $crate::js_error!(@native error, $($rest)+) };
    (TypeError: $($rest: tt)+) => { $crate::js_error!(@native typ, $($rest)+) };
    (SyntaxError: $($rest: tt)+) => { $crate::js_error!(@native syntax, $($rest)+) };
    (RangeError: $($rest: tt)+) => { $crate::js_error!(@native range, $($rest)+) };
    (EvalError: $($rest: tt)+) => { $crate::js_error!(@native eval, $($rest)+) };
    (ReferenceError: $($rest: tt)+) => { $crate::js_error!(@native reference, $($rest)+) };
    (URIError: $($rest: tt)+) => { $crate::js_error!(@native uri, $($rest)+) };

    (@native $kind: ident, $value: literal) => {
        $crate::JsError::from($crate::JsNativeError::$kind().with_message($value))
    };
    (@native $kind: ident, $value: literal $(, $args: expr)* $(,)?) => {
        $crate::JsError::from(
            $crate::JsNativeError::$kind().with_message(format!($value $(, $args)*))
        )
    };

    ($value: literal) => {
        $crate::JsError::from_opaque($crate::JsValue::from($crate::js_string!($value)))
    };
    ($value: expr) => {
        $crate::JsError::from_opaque($crate::JsValue::from($value))
    };
    ($value: literal $(, $args: expr)* $(,)?) => {
        $crate::JsError::from_opaque($crate::JsValue::from(
            $crate::JsString::from(format!($value $(, $args)*))
        ))
    };
}

pub(crate) trait IntoRaw {
    type Raw;

    /// Valid until the next collection.
    #[allow(clippy::wrong_self_convention)]
    fn into_raw(&self, context: &Context) -> Self::Raw;
}

impl<T: IntoRaw + ?Sized> IntoRaw for &T {
    type Raw = T::Raw;

    #[inline]
    fn into_raw(&self, context: &Context) -> T::Raw {
        (**self).into_raw(context)
    }
}

impl IntoRaw for JsValue {
    type Raw = crate::value::internal::JsValue;

    #[inline]
    fn into_raw(&self, context: &Context) -> crate::value::internal::JsValue {
        self.raw_in(context)
    }
}

impl<T: NativeObject> IntoRaw for JsObject<T> {
    type Raw = crate::object::internal::JsObject<T>;

    #[inline]
    fn into_raw(&self, context: &Context) -> crate::object::internal::JsObject<T> {
        self.raw_in(context)
    }
}

impl<T: IntoRaw> IntoRaw for Option<T> {
    type Raw = Option<T::Raw>;

    #[inline]
    fn into_raw(&self, context: &Context) -> Self::Raw {
        self.as_ref().map(|value| value.into_raw(context))
    }
}

impl IntoRaw for [JsValue] {
    type Raw = SmallVec<[crate::value::internal::JsValue; 8]>;

    #[inline]
    fn into_raw(&self, context: &Context) -> Self::Raw {
        self.iter().map(|value| value.raw_in(context)).collect()
    }
}

pub(crate) trait IntoRooted {
    type Rooted;

    fn into_rooted(self, context: &Context) -> Self::Rooted;
}

impl IntoRooted for crate::value::internal::JsValue {
    type Rooted = JsValue;

    #[inline]
    fn into_rooted(self, context: &Context) -> JsValue {
        self.root(context)
    }
}

impl<T: NativeObject> IntoRooted for crate::object::internal::JsObject<T> {
    type Rooted = JsObject<T>;

    #[inline]
    fn into_rooted(self, context: &Context) -> JsObject<T> {
        self.root(context)
    }
}

impl IntoRooted for crate::error::internal::JsError {
    type Rooted = JsError;

    #[inline]
    fn into_rooted(self, context: &Context) -> JsError {
        self.root(context)
    }
}

impl<T: IntoRooted> IntoRooted for Option<T> {
    type Rooted = Option<T::Rooted>;

    #[inline]
    fn into_rooted(self, context: &Context) -> Self::Rooted {
        self.map(|value| value.into_rooted(context))
    }
}

impl<T: IntoRooted> IntoRooted for Vec<T> {
    type Rooted = Vec<T::Rooted>;

    #[inline]
    fn into_rooted(self, context: &Context) -> Self::Rooted {
        self.into_iter()
            .map(|value| value.into_rooted(context))
            .collect()
    }
}

impl<T: IntoRooted, E: IntoRooted> IntoRooted for Result<T, E> {
    type Rooted = Result<T::Rooted, E::Rooted>;

    #[inline]
    fn into_rooted(self, context: &Context) -> Self::Rooted {
        match self {
            Ok(value) => Ok(value.into_rooted(context)),
            Err(err) => Err(err.into_rooted(context)),
        }
    }
}

macro_rules! pass_as_itself {
    ($($t:ty),* $(,)?) => {
        $(
            impl IntoRooted for $t {
                type Rooted = Self;

                #[inline]
                fn into_rooted(self, _: &Context) -> Self {
                    self
                }
            }

            impl IntoRaw for $t {
                type Raw = Self;

                #[inline]
                fn into_raw(&self, _: &Context) -> Self {
                    Self::clone(self)
                }
            }
        )*
    };
}

pass_as_itself!(
    (),
    bool,
    i8,
    u8,
    i16,
    u16,
    i32,
    u32,
    i64,
    u64,
    isize,
    usize,
    i128,
    u128,
    num_bigint::BigInt,
    f32,
    f64,
    &'static str,
    String,
    JsString,
    JsSymbol,
    JsBigInt,
    PropertyKey,
    PropertyNameKind,
    IntegrityLevel,
    IteratorHint,
    IntegerOrInfinity,
    Numeric,
    Type,
    AbstractRelation,
    serde_json::Value,
    PreferredType,
    Attribute,
    SharedArrayBuffer,
    AlignedVec<u8>,
);

#[cfg(feature = "float16")]
pass_as_itself!(float16::f16);

fn root_args(
    args: &[crate::value::internal::JsValue],
    context: &Context,
) -> SmallVec<[JsValue; 8]> {
    args.iter().map(|arg| arg.root(context)).collect()
}

fn unroot(
    result: JsResult<JsValue>,
    context: &Context,
) -> crate::error::internal::JsResult<crate::value::internal::JsValue> {
    result
        .map(|value| value.raw_in(context))
        .map_err(|err| err.raw_in(context))
}

reject_trace!(
    [T: NativeObject] JsObject<T>,
    [] JsValue,
    [] JsVariant,
    [] JsError,
    [] JsNativeError,
    [] Module,
    [] Script,
    [] Realm,
    [] ActiveRunnable,
    [] IteratorRecord,
    [] IteratorResult,
    [] StandardConstructor,
    [] ResolvingFunctions,
    [] PromiseState,
    [] JsFuture,
    [T: NativeObject] JsClass<T>,
    [A: TryIntoJsArguments, R: TryFromJs] TypedJsFunction<A, R>,
);
