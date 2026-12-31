use std::fmt;

use boa_gc::{Finalize, Root, Trace};

use super::{IntoRooted, TryNativeError, value::SplitValue};
use crate::{
    Context, JsNativeError, JsValue,
    error::{self, EngineError, JsErasedError, PanicError, RuntimeLimitError},
    vm::native_frames::Backtrace,
};

/// A rooted error: a native error, an engine error, or a thrown value.
///
/// It roots its handles, so its accessors return the parts of the error by value.
#[derive(Clone)]
pub struct JsError(Repr);

/// The result of a JavaScript operation.
pub type JsResult<T> = Result<T, JsError>;

#[derive(Clone)]
enum Repr {
    /// An engine error holding no handle, a panic's source included.
    Engine(error::internal::JsError),
    Thrown {
        value: JsValue,
        backtrace: Option<Backtrace>,
    },
    Native {
        error: Box<JsNativeError>,
        backtrace: Option<Backtrace>,
    },
    /// A panic whose source holds handles, kept in a rooted [`ErrorCell`].
    Panic(Root<'static, ErrorCell>),
}

/// The heap cell that roots a panic's source: the collector traces and
/// relocates its handles like any heap object's.
#[derive(Trace, Finalize)]
#[boa_gc(unsafe_no_drop)]
struct ErrorCell {
    error: error::internal::JsError,
}

impl error::internal::JsError {
    #[must_use]
    pub(crate) fn root(&self, context: &Context) -> JsError {
        if let Some(native) = self.as_native() {
            return JsError::from_repr(Repr::Native {
                error: Box::new(native.root(context)),
                backtrace: self.backtrace.clone(),
            });
        }
        if let Some(value) = self.as_opaque() {
            return JsError::from_repr(Repr::Thrown {
                value: value.root(context),
                backtrace: self.backtrace.clone(),
            });
        }
        if self.is_handle_free() {
            return JsError::from_repr(Repr::Engine(self.clone()));
        }
        let mc = context.mc();
        let cell = mc.alloc(ErrorCell {
            error: self.clone(),
        });
        JsError::from_repr(Repr::Panic(mc.root(cell)))
    }
}

fn with_cell_error<R>(
    root: &Root<'static, ErrorCell>,
    f: impl FnOnce(&error::internal::JsError) -> R,
) -> R {
    root.with_pinned(|cell| f(&cell.error))
}

impl JsError {
    const fn from_repr(repr: Repr) -> Self {
        JsError(repr)
    }

    /// Wraps an error that holds no handle.
    ///
    /// # Panics
    ///
    /// If the error holds a handle.
    pub(crate) fn from_handle_free(err: error::internal::JsError) -> Self {
        if let Some(native) = err.as_native() {
            return JsError::from_repr(Repr::Native {
                error: Box::new(JsNativeError::from_handle_free(native)),
                backtrace: err.backtrace,
            });
        }
        if let Some(value) = err.as_opaque() {
            let SplitValue::Primitive(primitive) = value.clone().split() else {
                panic!("the error holds a handle; root it with `JsError::root`");
            };
            return JsError::from_repr(Repr::Thrown {
                value: JsValue::from_primitive(primitive),
                backtrace: err.backtrace,
            });
        }
        assert!(
            err.is_handle_free(),
            "the error holds a handle; root it with `JsError::root`"
        );
        JsError::from_repr(Repr::Engine(err))
    }

    fn raw_native(
        error: error::internal::JsNativeError,
        backtrace: Option<&Backtrace>,
    ) -> error::internal::JsError {
        let mut err = error::internal::JsError::from_native(error);
        err.backtrace = backtrace.cloned();
        err
    }

    /// The unrooted error, valid until the next collection.
    pub(crate) fn raw(&self) -> error::internal::JsError {
        match &self.0 {
            Repr::Engine(err) => err.clone(),
            Repr::Thrown { value, backtrace } => {
                error::internal::JsError::from_thrown(value.raw(), backtrace.clone())
            }
            Repr::Native { error, backtrace } => Self::raw_native(error.raw(), backtrace.as_ref()),
            Repr::Panic(root) => with_cell_error(root, error::internal::JsError::clone),
        }
    }

    /// [`raw`](Self::raw); panics if a handle belongs to another context.
    pub(crate) fn raw_in(&self, context: &Context) -> error::internal::JsError {
        match &self.0 {
            Repr::Engine(err) => err.clone(),
            Repr::Thrown { value, backtrace } => {
                error::internal::JsError::from_thrown(value.raw_in(context), backtrace.clone())
            }
            Repr::Native { error, backtrace } => {
                Self::raw_native(error.raw_in(context), backtrace.as_ref())
            }
            Repr::Panic(root) => {
                let _ = root.get_in(context.mc());
                with_cell_error(root, error::internal::JsError::clone)
            }
        }
    }

    /// Creates an error from a native error.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{JsError, JsNativeError};
    /// let error = JsError::from_native(JsNativeError::syntax());
    ///
    /// assert!(error.as_native().is_some());
    /// ```
    #[must_use]
    pub fn from_native(err: JsNativeError) -> Self {
        JsError::from_repr(Repr::Native {
            error: Box::new(err),
            backtrace: None,
        })
    }

    /// Creates a native `Error` from a Rust error, with its sources as
    /// causes.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::JsError;
    /// let error = std::io::Error::new(std::io::ErrorKind::Other, "oh no!");
    /// let js_error: JsError = JsError::from_rust(error);
    ///
    /// assert_eq!(js_error.as_native().unwrap().message(), "oh no!");
    /// assert!(js_error.as_native().unwrap().cause().is_none());
    /// ```
    #[must_use]
    pub fn from_rust(err: impl std::error::Error) -> Self {
        Self::from_handle_free(error::internal::JsError::from_rust(err))
    }

    /// Creates an error from a thrown value.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::JsError;
    /// let error = JsError::from_opaque(5.0f64.into());
    ///
    /// assert!(error.as_opaque().is_some());
    /// ```
    #[must_use]
    pub fn from_opaque(value: JsValue) -> Self {
        let backtrace = error::internal::JsError::thrown_backtrace(&value.raw());
        JsError::from_repr(Repr::Thrown { value, backtrace })
    }

    /// Converts the error into the value JavaScript would catch.
    ///
    /// # Errors
    ///
    /// Returns `self` back for an engine error, which JavaScript cannot
    /// catch.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{Context, JsError, JsNativeError};
    /// # use boa_engine::builtins::error::Error;
    /// # use boa_engine::error::{EngineError, RuntimeLimitError};
    /// let context = &mut Context::default();
    /// let error: JsError =
    ///     JsNativeError::eval().with_message("invalid script").into();
    /// let error_val = error.into_opaque(context).unwrap();
    ///
    /// assert!(error_val.as_object().unwrap().is::<Error>());
    ///
    /// let error: JsError =
    ///     EngineError::RuntimeLimit(RuntimeLimitError::Recursion).into();
    ///
    /// assert!(error.into_opaque(context).is_err());
    /// ```
    pub fn into_opaque(self, context: &mut Context) -> JsResult<JsValue> {
        let err = self.raw_in(context);
        err.into_opaque(context).into_rooted(context)
    }

    /// Extracts a native error, reading the properties of a thrown `Error`
    /// object.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{Context, JsError, JsNativeError, JsNativeErrorKind};
    /// let context = &mut Context::default();
    ///
    /// // create a new, opaque Error object
    /// let error: JsError = JsNativeError::typ().with_message("type error!").into();
    /// let error_val = error.into_opaque(context).unwrap();
    ///
    /// // then, try to recover the original
    /// let error = JsError::from_opaque(error_val).try_native(context).unwrap();
    ///
    /// assert!(matches!(error.kind(), JsNativeErrorKind::Type));
    /// assert_eq!(error.message(), "type error!");
    /// ```
    pub fn try_native(&self, context: &mut Context) -> Result<JsNativeError, TryNativeError> {
        if let Repr::Native { error, .. } = &self.0 {
            return Ok((**error).clone());
        }
        let err = self.raw_in(context);
        err.try_native(context).into_rooted(context)
    }

    /// The thrown value, if this is an opaque error.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{JsError, JsNativeError};
    /// let error: JsError = JsNativeError::reference()
    ///     .with_message("variable not found!")
    ///     .into();
    ///
    /// assert!(error.as_opaque().is_none());
    ///
    /// let error = JsError::from_opaque(256u32.into());
    ///
    /// assert!(error.as_opaque().is_some());
    /// ```
    #[must_use]
    pub fn as_opaque(&self) -> Option<JsValue> {
        match &self.0 {
            Repr::Thrown { value, .. } => Some(value.clone()),
            Repr::Engine(_) | Repr::Native { .. } | Repr::Panic(_) => None,
        }
    }

    /// The native error, if this is one.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{JsError, JsNativeError, JsValue};
    /// let error: JsError =
    ///     JsNativeError::error().with_message("Unknown error").into();
    ///
    /// assert!(error.as_native().is_some());
    ///
    /// let error = JsError::from_opaque(JsValue::undefined());
    ///
    /// assert!(error.as_native().is_none());
    /// ```
    #[must_use]
    pub const fn as_native(&self) -> Option<&JsNativeError> {
        match &self.0 {
            Repr::Native { error, .. } => Some(error),
            Repr::Engine(_) | Repr::Thrown { .. } | Repr::Panic(_) => None,
        }
    }

    /// The native error, mutably, if this is one.
    #[must_use]
    pub const fn as_native_mut(&mut self) -> Option<&mut JsNativeError> {
        match &mut self.0 {
            Repr::Native { error, .. } => Some(error),
            Repr::Engine(_) | Repr::Thrown { .. } | Repr::Panic(_) => None,
        }
    }

    /// A copy of the engine error, if this is one. It holds no handle: a
    /// panic's source stays in this error.
    #[must_use]
    pub fn as_engine(&self) -> Option<EngineError> {
        match &self.0 {
            Repr::Engine(err) => err.as_engine(),
            Repr::Thrown { .. } | Repr::Native { .. } => None,
            Repr::Panic(root) => with_cell_error(root, error::internal::JsError::as_engine),
        }
    }

    /// Converts the error into its `Send + Sync` erased form.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{js_string, Context, JsError, JsNativeError, JsSymbol, JsValue};
    /// # use std::error::Error;
    /// let context = &mut Context::default();
    /// let cause = JsError::from_opaque(JsSymbol::new(Some(js_string!("error!"))).unwrap().into());
    ///
    /// let native_error: JsError = JsNativeError::typ()
    ///     .with_message("invalid type!")
    ///     .with_cause(cause)
    ///     .into();
    ///
    /// let erased_error = native_error.into_erased(context);
    ///
    /// assert_eq!(erased_error.to_string(), "TypeError: invalid type!");
    ///
    /// let send_sync_error: Box<dyn Error + Send + Sync> = Box::new(erased_error);
    ///
    /// assert_eq!(
    ///     send_sync_error.source().unwrap().to_string(),
    ///     "Symbol(error!)"
    /// );
    /// ```
    pub fn into_erased(self, context: &mut Context) -> JsErasedError {
        self.raw_in(context).into_erased(context)
    }
}

impl PartialEq for JsError {
    fn eq(&self, other: &Self) -> bool {
        self.raw() == other.raw()
    }
}

impl Eq for JsError {}

impl fmt::Debug for JsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.raw(), f)
    }
}

impl fmt::Display for JsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.raw(), f)
    }
}

impl std::error::Error for JsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.as_native().and_then(std::error::Error::source)
    }
}

impl From<JsNativeError> for JsError {
    #[inline]
    fn from(err: JsNativeError) -> Self {
        Self::from_native(err)
    }
}

macro_rules! from_engine {
    ($($t:ty),* $(,)?) => {
        $(
            impl From<$t> for JsError {
                #[inline]
                fn from(err: $t) -> Self {
                    JsError::from_repr(Repr::Engine(err.into()))
                }
            }
        )*
    };
}

from_engine!(EngineError, RuntimeLimitError, PanicError);

/// # Panics
///
/// If `err` holds a handle; convert a [`JsNativeError`] instead.
impl From<error::internal::JsNativeError> for JsError {
    #[inline]
    fn from(err: error::internal::JsNativeError) -> Self {
        Self::from_handle_free(err.into())
    }
}

impl From<boa_parser::Error> for JsError {
    #[inline]
    fn from(err: boa_parser::Error) -> Self {
        Self::from_handle_free(err.into())
    }
}
