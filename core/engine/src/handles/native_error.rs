use std::{borrow::Cow, fmt};

use super::IntoRooted;

use crate::{
    Context, JsError, JsObject, Realm,
    error::{self, IgnoreEq, JsNativeErrorKind, TryNativeError, caller_stack},
    realm, value,
    vm::native_frames::ErrorStack,
};

/// Native representation of an ideal `Error` object from JavaScript.
///
/// This representation is more space efficient than its [`JsObject`] equivalent,
/// since it doesn't need to create a whole new `JsObject` to be instantiated.
/// Prefer using this over [`JsError`] when you don't need to throw
/// plain [`JsValue`](crate::JsValue)s as errors, or when you need to inspect the error type
/// of a `JsError`.
///
/// The kind constructors ([`typ`](Self::typ), [`range`](Self::range), …) and
/// [`with_message`](Self::with_message) need no `Context`. A cause or realm
/// is held rooted.
#[derive(Clone)]
pub struct JsNativeError(pub(crate) NativeErrorRepr);

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct NativeErrorRepr {
    kind: JsNativeErrorKind,
    message: Cow<'static, str>,
    cause: Option<Box<JsError>>,
    realm: Option<Realm>,
    stack: IgnoreEq<ErrorStack>,
}

impl error::internal::JsNativeError {
    #[must_use]
    pub(crate) fn root(&self, context: &Context) -> JsNativeError {
        JsNativeError::from_raw(self, |err| err.root(context), |realm| realm.root(context))
    }
}

impl JsNativeError {
    fn from_raw(
        raw: &error::internal::JsNativeError,
        mut error: impl FnMut(&error::internal::JsError) -> JsError,
        realm: impl FnOnce(&realm::internal::Realm) -> Realm,
    ) -> Self {
        JsNativeError(NativeErrorRepr {
            kind: raw.kind.map_errors(&mut error),
            message: raw.message.clone(),
            cause: raw.cause.as_deref().map(|cause| Box::new(error(cause))),
            realm: raw.realm.as_ref().map(realm),
            stack: raw.stack.clone(),
        })
    }

    /// Converts an unrooted error that holds no handle.
    ///
    /// # Panics
    ///
    /// If the error holds a realm, or a cause or aggregated error holding a
    /// handle.
    pub(crate) fn from_handle_free(raw: &error::internal::JsNativeError) -> Self {
        Self::from_raw(
            raw,
            |err| JsError::from_handle_free(err.clone()),
            |_| panic!("the native error holds a realm; root it with `JsNativeError::root`"),
        )
    }

    fn to_raw(
        &self,
        mut error: impl FnMut(&JsError) -> error::internal::JsError,
        realm: impl FnOnce(&Realm) -> realm::internal::Realm,
    ) -> error::internal::JsNativeError {
        error::internal::JsNativeError {
            kind: self.0.kind.map_errors(&mut error),
            message: self.0.message.clone(),
            cause: self.0.cause.as_deref().map(|cause| Box::new(error(cause))),
            realm: self.0.realm.as_ref().map(realm),
            stack: self.0.stack.clone(),
        }
    }

    /// The unrooted error; its handles are valid until the next collection.
    pub(crate) fn raw(&self) -> error::internal::JsNativeError {
        self.to_raw(JsError::raw, Realm::raw)
    }

    /// [`raw`](Self::raw); panics if a handle belongs to another context.
    pub(crate) fn raw_in(&self, context: &Context) -> error::internal::JsNativeError {
        self.to_raw(|err| err.raw_in(context), |realm| realm.raw_in(context))
    }

    /// The kind of the error.
    #[must_use]
    #[inline]
    pub const fn kind(&self) -> &JsNativeErrorKind {
        &self.0.kind
    }

    #[cfg_attr(feature = "native-backtrace", track_caller)]
    const fn of_kind(kind: JsNativeErrorKind) -> Self {
        JsNativeError(NativeErrorRepr {
            kind,
            message: Cow::Borrowed(""),
            cause: None,
            realm: None,
            stack: caller_stack(),
        })
    }

    /// Creates an `AggregateError` wrapping `errors`, with an empty message
    /// and no cause.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{JsNativeError, JsNativeErrorKind};
    /// let inner_errors = vec![
    ///     JsNativeError::typ().into(),
    ///     JsNativeError::syntax().into()
    /// ];
    /// let error = JsNativeError::aggregate(inner_errors);
    ///
    /// assert!(matches!(
    ///     error.kind(),
    ///     JsNativeErrorKind::Aggregate(errors) if errors.len() == 2
    /// ));
    /// ```
    #[must_use]
    #[inline]
    #[cfg_attr(feature = "native-backtrace", track_caller)]
    pub const fn aggregate(errors: Vec<JsError>) -> Self {
        Self::of_kind(JsNativeErrorKind::Aggregate(errors))
    }

    /// Whether this is an `AggregateError`.
    #[must_use]
    #[inline]
    pub const fn is_aggregate(&self) -> bool {
        matches!(self.0.kind, JsNativeErrorKind::Aggregate(_))
    }

    /// Creates an `Error` with an empty message and no cause.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{JsNativeError, JsNativeErrorKind};
    /// let error = JsNativeError::error();
    ///
    /// assert!(matches!(error.kind(), JsNativeErrorKind::Error));
    /// ```
    #[must_use]
    #[cfg_attr(feature = "native-backtrace", track_caller)]
    pub const fn error() -> Self {
        Self::of_kind(JsNativeErrorKind::Error)
    }

    /// Whether this is an `Error`.
    #[must_use]
    #[inline]
    pub const fn is_error(&self) -> bool {
        matches!(self.0.kind, JsNativeErrorKind::Error)
    }

    /// Creates an `EvalError` with an empty message and no cause.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{JsNativeError, JsNativeErrorKind};
    /// let error = JsNativeError::eval();
    ///
    /// assert!(matches!(error.kind(), JsNativeErrorKind::Eval));
    /// ```
    #[must_use]
    #[cfg_attr(feature = "native-backtrace", track_caller)]
    pub const fn eval() -> Self {
        Self::of_kind(JsNativeErrorKind::Eval)
    }

    /// Whether this is an `EvalError`.
    #[must_use]
    #[inline]
    pub const fn is_eval(&self) -> bool {
        matches!(self.0.kind, JsNativeErrorKind::Eval)
    }

    /// Creates a `RangeError` with an empty message and no cause.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{JsNativeError, JsNativeErrorKind};
    /// let error = JsNativeError::range();
    ///
    /// assert!(matches!(error.kind(), JsNativeErrorKind::Range));
    /// ```
    #[must_use]
    #[cfg_attr(feature = "native-backtrace", track_caller)]
    pub const fn range() -> Self {
        Self::of_kind(JsNativeErrorKind::Range)
    }

    /// Whether this is a `RangeError`.
    #[must_use]
    #[inline]
    pub const fn is_range(&self) -> bool {
        matches!(self.0.kind, JsNativeErrorKind::Range)
    }

    /// Creates a `ReferenceError` with an empty message and no cause.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{JsNativeError, JsNativeErrorKind};
    /// let error = JsNativeError::reference();
    ///
    /// assert!(matches!(error.kind(), JsNativeErrorKind::Reference));
    /// ```
    #[must_use]
    #[cfg_attr(feature = "native-backtrace", track_caller)]
    pub const fn reference() -> Self {
        Self::of_kind(JsNativeErrorKind::Reference)
    }

    /// Whether this is a `ReferenceError`.
    #[must_use]
    #[inline]
    pub const fn is_reference(&self) -> bool {
        matches!(self.0.kind, JsNativeErrorKind::Reference)
    }

    /// Creates a `SyntaxError` with an empty message and no cause.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{JsNativeError, JsNativeErrorKind};
    /// let error = JsNativeError::syntax();
    ///
    /// assert!(matches!(error.kind(), JsNativeErrorKind::Syntax));
    /// ```
    #[must_use]
    #[cfg_attr(feature = "native-backtrace", track_caller)]
    pub const fn syntax() -> Self {
        Self::of_kind(JsNativeErrorKind::Syntax)
    }

    /// Whether this is a `SyntaxError`.
    #[must_use]
    #[inline]
    pub const fn is_syntax(&self) -> bool {
        matches!(self.0.kind, JsNativeErrorKind::Syntax)
    }

    /// Creates a `TypeError` with an empty message and no cause.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{JsNativeError, JsNativeErrorKind};
    /// let error = JsNativeError::typ();
    ///
    /// assert!(matches!(error.kind(), JsNativeErrorKind::Type));
    /// ```
    #[must_use]
    #[cfg_attr(feature = "native-backtrace", track_caller)]
    pub const fn typ() -> Self {
        Self::of_kind(JsNativeErrorKind::Type)
    }

    /// Whether this is a `TypeError`.
    #[must_use]
    #[inline]
    pub const fn is_type(&self) -> bool {
        matches!(self.0.kind, JsNativeErrorKind::Type)
    }

    /// Creates a `URIError` with an empty message and no cause.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{JsNativeError, JsNativeErrorKind};
    /// let error = JsNativeError::uri();
    ///
    /// assert!(matches!(error.kind(), JsNativeErrorKind::Uri));
    /// ```
    #[must_use]
    #[cfg_attr(feature = "native-backtrace", track_caller)]
    pub const fn uri() -> Self {
        Self::of_kind(JsNativeErrorKind::Uri)
    }

    /// Whether this is a `URIError`.
    #[must_use]
    #[inline]
    pub const fn is_uri(&self) -> bool {
        matches!(self.0.kind, JsNativeErrorKind::Uri)
    }

    /// Sets the message of the error.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::JsNativeError;
    /// let error = JsNativeError::range().with_message("number too large");
    ///
    /// assert_eq!(error.message(), "number too large");
    /// ```
    #[must_use]
    #[inline]
    pub fn with_message<S>(mut self, message: S) -> Self
    where
        S: Into<Cow<'static, str>>,
    {
        self.0.message = message.into();
        self
    }

    /// Sets the cause of the error.
    ///
    /// # Panics
    ///
    /// If `cause` is an engine error, which JavaScript cannot catch.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::JsNativeError;
    /// let cause = JsNativeError::syntax();
    /// let error = JsNativeError::error().with_cause(cause);
    ///
    /// assert!(error.cause().unwrap().as_native().is_some());
    /// ```
    #[must_use]
    #[inline]
    pub fn with_cause<V>(mut self, cause: V) -> Self
    where
        V: Into<JsError>,
    {
        let err = cause.into();
        assert!(
            err.as_engine().is_none(),
            "uncatchable errors cannot be used as the cause of another error",
        );
        self.0.cause = Some(Box::new(err));
        self
    }

    /// The message of the error.
    #[must_use]
    #[inline]
    pub fn message(&self) -> &str {
        &self.0.message
    }

    /// The cause of the error.
    #[must_use]
    #[inline]
    pub fn cause(&self) -> Option<&JsError> {
        self.0.cause.as_deref()
    }

    /// Creates the JavaScript `Error` object for this error.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use boa_engine::{Context, JsError, JsNativeError, js_string};
    /// # use boa_engine::builtins::error::Error;
    /// let context = &mut Context::default();
    ///
    /// let error = JsNativeError::error().with_message("error!");
    /// let error_obj = error.into_opaque(context);
    ///
    /// assert!(error_obj.is::<Error>());
    /// assert_eq!(
    ///     error_obj.get(js_string!("message"), context).unwrap(),
    ///     js_string!("error!").into()
    /// )
    /// ```
    pub fn into_opaque(self, context: &mut Context) -> JsObject {
        let raw = self.raw_in(context);
        raw.into_opaque(context).root(context)
    }
}

impl PartialEq for JsNativeError {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for JsNativeError {}

impl fmt::Display for JsNativeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.kind)?;

        let message = self.0.message.trim();
        if !message.is_empty() {
            write!(f, ": {message}")?;
        }

        if let Some(entry) = self.0.stack.0.position() {
            write!(f, "{}", entry.display(false))?;
        }

        Ok(())
    }
}

impl fmt::Debug for JsNativeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JsNativeError")
            .field("kind", &self.0.kind)
            .field("message", &self.0.message)
            .field("cause", &self.0.cause)
            .finish_non_exhaustive()
    }
}

impl std::error::Error for JsNativeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        let cause: &JsError = self.0.cause.as_deref()?;
        Some(cause)
    }
}

impl From<boa_parser::Error> for JsNativeError {
    #[cfg_attr(feature = "native-backtrace", track_caller)]
    fn from(err: boa_parser::Error) -> Self {
        Self::syntax().with_message(err.to_string())
    }
}

impl IntoRooted for error::internal::JsNativeError {
    type Rooted = JsNativeError;

    fn into_rooted(self, context: &Context) -> JsNativeError {
        self.root(context)
    }
}

impl IntoRooted for TryNativeError<value::internal::JsValue> {
    type Rooted = TryNativeError;

    fn into_rooted(self, context: &Context) -> TryNativeError {
        match self {
            Self::InvalidPropertyType(property) => TryNativeError::InvalidPropertyType(property),
            Self::InvalidMessageEncoding => TryNativeError::InvalidMessageEncoding,
            Self::InvalidConstructor => TryNativeError::InvalidConstructor,
            Self::InaccessibleProperty { property, source } => {
                TryNativeError::InaccessibleProperty {
                    property,
                    source: source.root(context),
                }
            }
            Self::InvalidErrorsIndex { index, source } => TryNativeError::InvalidErrorsIndex {
                index,
                source: source.root(context),
            },
            Self::NotAnErrorObject(value) => TryNativeError::NotAnErrorObject(value.root(context)),
            Self::InaccessibleRealm { source } => TryNativeError::InaccessibleRealm {
                source: source.root(context),
            },
            Self::EngineError { source } => TryNativeError::EngineError { source },
        }
    }
}
