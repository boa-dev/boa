//! C bindings for the Boa JavaScript engine.
//!
//! The C API and its ownership rules are documented in the crate's README.
//! Rust applications should use `boa_engine` directly.
//!
//! Each [`ffi::BoaContext`] owns its own garbage-collected heap. A value or
//! error handle that holds an object keeps it rooted in that heap for as long
//! as C holds the handle. Once the context is destroyed the heap is gone: the
//! handle can still be destroyed and inspected through the getters that read
//! no object (they are written so that they never dereference one), but any
//! call that must read the object, or that pairs it with a different context,
//! panics, which aborts the process at the C boundary.
#![cfg_attr(
    not(test),
    forbid(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)
)]

/// Entry points used by the generated C bindings.
#[diplomat::bridge]
#[diplomat::abi_rename = "boa_{0}"]
#[allow(
    clippy::unnecessary_box_returns,
    reason = "Diplomat transfers opaque handle ownership to C through boxed pointers"
)]
pub mod ffi {
    use std::rc::Rc;

    use boa_engine::{
        Context, JsError as BoaJsError, JsNativeErrorKind as BoaJsNativeErrorKind,
        JsValue as BoaJsValue, Source, context::ContextBuilder, error::TryNativeError,
        job::IdleJobExecutor, value::Type,
    };
    use diplomat_runtime::{DiplomatOption, DiplomatStr, DiplomatUtf8StrSlice};

    type BoaJsNativeError = boa_engine::JsNativeError;

    /// An owned Boa context, exposed as an opaque C handle.
    ///
    /// Keep the handle on the thread that created it. Destroy it exactly once
    /// with `boa_BoaContext_destroy`; copying the pointer does not copy ownership.
    /// The destructor requires a live, non-null handle. Do not call `free` on it.
    ///
    /// The context owns the heap of every object its calls return. Handles to
    /// those objects may outlive it; see the crate documentation.
    #[derive(Debug)]
    #[diplomat::opaque_mut]
    pub struct BoaContext {
        context: Context,
    }

    impl BoaContext {
        /// Creates a context, or returns null if engine initialization fails.
        ///
        /// A successful call transfers ownership to the caller. Multiple contexts
        /// can coexist on one thread. Unexpected Rust panics and allocation
        /// failures may abort the process rather than return null.
        #[must_use]
        pub fn new() -> Option<Box<BoaContext>> {
            Self::from_builder(Context::builder().job_executor(Rc::new(IdleJobExecutor)))
        }

        fn from_builder(builder: ContextBuilder) -> Option<Box<Self>> {
            builder
                .build()
                .ok()
                .map(|context| Box::new(Self { context }))
        }

        /// Evaluates UTF-8 source text as a script and returns its completion value.
        ///
        /// Empty source evaluates to undefined. The source is borrowed only for
        /// this call. The context discards promise jobs as they are scheduled.
        /// Evaluation has no time limit.
        ///
        /// In C, check `is_ok`, then destroy the handle that was returned with
        /// `boa_JsValue_destroy` or `boa_JsError_destroy`. It is never null.
        ///
        /// # Errors
        ///
        /// Returns the engine's error unchanged if the source does not parse or
        /// the script throws. Source that is not valid UTF-8 returns a native
        /// type error, and nothing is evaluated.
        pub fn eval(&mut self, source: &DiplomatStr) -> Result<Box<JsValue>, Box<JsError>> {
            let Ok(source) = std::str::from_utf8(source) else {
                let error = BoaJsNativeError::typ().with_message("source text is not valid UTF-8");
                return Err(Box::new(JsError(error.into())));
            };
            match self.context.eval(Source::from_bytes(source)) {
                Ok(value) => Ok(Box::new(JsValue(value))),
                Err(error) => Err(Box::new(JsError(error))),
            }
        }
    }

    /// The ECMAScript language type of a value.
    ///
    /// Unlike JavaScript's `typeof`, this distinguishes null from objects.
    /// Functions have the object type.
    #[derive(Debug, PartialEq, Eq)]
    #[diplomat::enum_convert(Type)]
    pub enum JsValueType {
        /// The undefined type.
        Undefined,
        /// The null type.
        Null,
        /// The boolean type.
        Boolean,
        /// The number type.
        Number,
        /// The string type.
        String,
        /// The symbol type.
        Symbol,
        /// The bigint type.
        BigInt,
        /// The object type, including functions.
        Object,
    }

    /// An owned JavaScript value, exposed as an opaque C handle.
    ///
    /// Keep it on its creating thread and destroy it exactly once with
    /// `boa_JsValue_destroy`. Getters borrow a live, non-null handle without
    /// transferring ownership. Do not call `free` on it.
    ///
    /// An object value keeps its object rooted in its context's heap while the
    /// handle lives. The getters here never read the object, so they and the
    /// destructor stay valid after that context is destroyed.
    #[derive(Debug)]
    #[diplomat::opaque]
    pub struct JsValue(BoaJsValue);

    impl JsValue {
        /// Creates an owned number value without requiring a context.
        #[must_use]
        pub fn from_number(number: f64) -> Box<JsValue> {
            Box::new(Self(BoaJsValue::from(number)))
        }

        /// Creates an owned null value without requiring a context.
        #[must_use]
        pub fn from_null() -> Box<JsValue> {
            Box::new(Self(BoaJsValue::null()))
        }

        /// Creates an owned undefined value without requiring a context.
        #[must_use]
        pub fn from_undefined() -> Box<JsValue> {
            Box::new(Self(BoaJsValue::undefined()))
        }

        /// Returns the language type without conversion or JavaScript execution.
        #[must_use]
        pub fn get_type(&self) -> JsValueType {
            // Answered without reading the object, whose heap may already have
            // been dropped with its context.
            if self.0.is_object() {
                return JsValueType::Object;
            }
            self.0.get_type().into()
        }

        /// Returns the number, or an absent result for any other type.
        ///
        /// No conversion is performed. In C, check `is_ok` before reading `ok`.
        /// `NaN` is a number and produces a present result.
        #[must_use]
        pub fn as_number(&self) -> DiplomatOption<f64> {
            // As in `get_type`, an object is never read.
            if self.0.is_object() {
                return None.into();
            }
            self.0.as_number().into()
        }
    }

    /// The stored representation of an error, without normalization.
    #[derive(Debug, PartialEq, Eq)]
    pub enum JsErrorRepresentation {
        /// A native Boa error with a category and message.
        Native,
        /// An arbitrary thrown JavaScript value, including Error objects.
        Opaque,
        /// An engine failure that JavaScript cannot catch.
        Engine,
    }

    /// The category of a native Boa error.
    #[derive(Debug, PartialEq, Eq)]
    pub enum JsNativeErrorKind {
        /// A generic error.
        Error,
        /// An evaluation error.
        Eval,
        /// A range error.
        Range,
        /// A reference error.
        Reference,
        /// A syntax error.
        Syntax,
        /// A type error.
        Type,
        /// A URI error.
        Uri,
        /// An aggregate error.
        Aggregate,
        /// A native category not recognized by these bindings; inspection only.
        Other,
    }

    /// The reason an error could not be converted into a native error.
    #[derive(Debug, PartialEq, Eq)]
    pub enum JsTryNativeError {
        /// The error holds a thrown value that is not an Error object.
        NotAnErrorObject,
        /// The `message` is not a string, or an aggregate's `errors` is not an array.
        InvalidPropertyType,
        /// The `message` contains an unpaired surrogate, so it has no UTF-8 form.
        InvalidMessageEncoding,
        /// The `constructor` property is missing or is not a constructor.
        InvalidConstructor,
        /// Reading a property of the Error object threw, for example in a getter.
        InaccessibleProperty,
        /// Reading a member of an aggregate's `errors` threw.
        InvalidErrorsIndex,
        /// The realm of the Error object's constructor could not be found.
        InaccessibleRealm,
        /// The error is an engine failure, which has no native form.
        EngineError,
    }

    /// Native error details borrowed from a live error handle.
    pub struct JsNativeErrorInfo<'a> {
        /// The native category.
        pub kind: JsNativeErrorKind,
        /// UTF-8 bytes, valid until the error is destroyed. Do not free them.
        pub message: DiplomatUtf8StrSlice<'a>,
    }

    /// An owned Boa error, retaining its original representation and data.
    ///
    /// Keep it on its creating thread and destroy it exactly once with
    /// `boa_JsError_destroy`. Getters borrow a live, non-null handle.
    #[derive(Debug)]
    #[diplomat::opaque]
    pub struct JsError(BoaJsError);

    impl JsError {
        /// Creates a native error, copying the UTF-8 message, including any NULs.
        ///
        /// Returns null in C for `Other` or malformed UTF-8. Aggregate errors start
        /// with no members. No context is required. Allocation failures and panics
        /// may abort.
        #[must_use]
        pub fn from_native(kind: JsNativeErrorKind, message: &DiplomatStr) -> Option<Box<JsError>> {
            let message = std::str::from_utf8(message).ok()?;
            let error = match kind {
                JsNativeErrorKind::Error => BoaJsNativeError::error(),
                JsNativeErrorKind::Eval => BoaJsNativeError::eval(),
                JsNativeErrorKind::Range => BoaJsNativeError::range(),
                JsNativeErrorKind::Reference => BoaJsNativeError::reference(),
                JsNativeErrorKind::Syntax => BoaJsNativeError::syntax(),
                JsNativeErrorKind::Type => BoaJsNativeError::typ(),
                JsNativeErrorKind::Uri => BoaJsNativeError::uri(),
                JsNativeErrorKind::Aggregate => BoaJsNativeError::aggregate(Vec::new()),
                JsNativeErrorKind::Other => return None,
            };
            let error = error.with_message(message.to_owned());
            Some(Box::new(Self(error.into())))
        }

        /// Retains a borrowed value in a new owned opaque error.
        ///
        /// The caller keeps the input handle. Object identity is preserved.
        /// An object value is read to capture its backtrace, so its context
        /// must still be alive.
        #[must_use]
        pub fn from_opaque(value: &JsValue) -> Box<JsError> {
            Box::new(Self(BoaJsError::from_opaque(value.0.clone())))
        }

        /// Returns the stored representation without executing JavaScript.
        #[must_use]
        pub fn get_representation(&self) -> JsErrorRepresentation {
            if self.0.as_native().is_some() {
                JsErrorRepresentation::Native
            } else if self.0.as_opaque().is_some() {
                JsErrorRepresentation::Opaque
            } else {
                JsErrorRepresentation::Engine
            }
        }

        /// Borrows native details, or returns an absent result for other representations.
        ///
        /// In C, check `is_ok` before reading `ok`. The message view is valid only
        /// while this error is alive. No JavaScript properties are read.
        #[must_use]
        #[allow(
            clippy::elidable_lifetime_names,
            reason = "Diplomat requires a named lifetime for this borrowed return type"
        )]
        pub fn as_native<'a>(&'a self) -> Option<JsNativeErrorInfo<'a>> {
            self.0.as_native().map(|error| JsNativeErrorInfo {
                kind: match error.kind() {
                    BoaJsNativeErrorKind::Error => JsNativeErrorKind::Error,
                    BoaJsNativeErrorKind::Eval => JsNativeErrorKind::Eval,
                    BoaJsNativeErrorKind::Range => JsNativeErrorKind::Range,
                    BoaJsNativeErrorKind::Reference => JsNativeErrorKind::Reference,
                    BoaJsNativeErrorKind::Syntax => JsNativeErrorKind::Syntax,
                    BoaJsNativeErrorKind::Type => JsNativeErrorKind::Type,
                    BoaJsNativeErrorKind::Uri => JsNativeErrorKind::Uri,
                    BoaJsNativeErrorKind::Aggregate(_) => JsNativeErrorKind::Aggregate,
                    _ => JsNativeErrorKind::Other,
                },
                message: error.message().into(),
            })
        }

        /// Returns a new owned handle for an opaque payload, or null in C otherwise.
        ///
        /// Null and undefined payloads are present. Destroy each returned handle
        /// with `boa_JsValue_destroy`, independently of this error. No JavaScript runs.
        #[must_use]
        pub fn as_opaque(&self) -> Option<Box<JsValue>> {
            self.0
                .as_opaque()
                .map(|value| Box::new(JsValue(value.clone())))
        }

        /// Converts this error into a new owned native error.
        ///
        /// A native error is copied with its captured backtrace. For an opaque
        /// Error object, the category comes from its internal type. Reading its
        /// message, cause and aggregate members can run JavaScript getters.
        ///
        /// Pass the object's original context when reading an Error object;
        /// any other context, or a destroyed one, aborts the process.
        /// A native error can be copied with any live context on its creating
        /// thread. In C, check `is_ok` and destroy the returned handle with
        /// `boa_JsError_destroy` independently of the original.
        ///
        /// # Errors
        ///
        /// Returns the reason the conversion failed. An exception thrown while
        /// reading a property is discarded.
        pub fn try_native(
            &self,
            context: &mut BoaContext,
        ) -> Result<Box<JsError>, JsTryNativeError> {
            // Rebuilding a native error from its inner value drops the outer backtrace.
            if self.0.as_native().is_some() {
                return Ok(Box::new(Self(self.0.clone())));
            }
            match self.0.try_native(&mut context.context) {
                Ok(native) => Ok(Box::new(JsError(native.into()))),
                Err(error) => Err(match error {
                    TryNativeError::NotAnErrorObject(_) => JsTryNativeError::NotAnErrorObject,
                    TryNativeError::InvalidPropertyType(_) => JsTryNativeError::InvalidPropertyType,
                    TryNativeError::InvalidMessageEncoding => {
                        JsTryNativeError::InvalidMessageEncoding
                    }
                    TryNativeError::InvalidConstructor => JsTryNativeError::InvalidConstructor,
                    TryNativeError::InaccessibleProperty { .. } => {
                        JsTryNativeError::InaccessibleProperty
                    }
                    TryNativeError::InvalidErrorsIndex { .. } => {
                        JsTryNativeError::InvalidErrorsIndex
                    }
                    TryNativeError::InaccessibleRealm { .. } => JsTryNativeError::InaccessibleRealm,
                    TryNativeError::EngineError { .. } => JsTryNativeError::EngineError,
                }),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::{
            BoaContext, BoaJsError, BoaJsNativeError, BoaJsNativeErrorKind, BoaJsValue, Context,
            JsError, JsErrorRepresentation, JsNativeErrorKind, JsTryNativeError, JsValue,
            JsValueType,
        };
        use boa_engine::{
            Source,
            context::CollectKind,
            error::{EngineError, PanicError, RuntimeLimitError},
            js_string,
        };

        /// Runs a full collection in `context`'s heap.
        ///
        /// Each context owns its heap and collects only at its safepoints, so
        /// there is no global `force_collect`: request one, then reach a
        /// safepoint with a trivial script. It may also move objects, which
        /// checks that the handles follow them.
        fn collect(context: &mut Context) {
            context.request_collect(CollectKind::Full);
            context
                .eval(Source::from_bytes("0"))
                .expect("trivial script should evaluate");
        }

        #[test]
        fn initialization_failure_returns_none() {
            let context = BoaContext::new().expect("default context should initialize");

            // A blocking context cannot share a thread with this live context.
            assert!(BoaContext::from_builder(Context::builder().can_block(true)).is_none());

            drop(context);

            // Destruction must release the engine's per-thread context state.
            let blocking = BoaContext::from_builder(Context::builder().can_block(true))
                .expect("blocking context should initialize after the conflict is gone");
            drop(blocking);
        }

        #[test]
        fn contexts_can_coexist_and_be_destroyed_in_any_order() {
            let first = BoaContext::new().expect("first context should initialize");
            let second = BoaContext::new().expect("second context should initialize");
            drop(first);

            let third = BoaContext::new().expect("third context should initialize");
            drop(second);
            drop(third);

            let blocking = Context::builder()
                .can_block(true)
                .build()
                .expect("all nonblocking contexts should have been released");
            drop(blocking);
        }

        #[test]
        fn numbers_round_trip_without_coercion() {
            for number in [
                0.0,
                -0.0,
                7.0,
                -7.25,
                f64::from(i32::MAX),
                f64::from(i32::MAX) + 1.0,
                f64::from(i32::MIN),
                f64::from(i32::MIN) - 1.0,
                9_007_199_254_740_991.0,
                f64::MAX,
                f64::MIN_POSITIVE,
                f64::from_bits(1),
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NAN,
            ] {
                let value = JsValue::from_number(number);
                assert_eq!(value.get_type(), JsValueType::Number);
                let actual = value.as_number().into_option().expect("number is present");
                if number.is_nan() {
                    assert!(actual.is_nan());
                } else {
                    assert_eq!(actual.to_bits(), number.to_bits(), "{number:?}");
                }
            }
        }

        #[test]
        fn null_and_undefined_are_distinct_non_numbers() {
            for (value, expected_type) in [
                (JsValue::from_null(), JsValueType::Null),
                (JsValue::from_undefined(), JsValueType::Undefined),
            ] {
                assert_eq!(value.get_type(), expected_type);
                assert!(value.as_number().into_option().is_none());
            }
        }

        #[test]
        fn type_query_handles_every_boa_value_type() {
            let mut context = Context::builder()
                .build()
                .expect("context should initialize");
            for (source, expected_type) in [
                ("undefined", JsValueType::Undefined),
                ("null", JsValueType::Null),
                ("true", JsValueType::Boolean),
                ("7", JsValueType::Number),
                ("'text'", JsValueType::String),
                ("Symbol('test')", JsValueType::Symbol),
                ("7n", JsValueType::BigInt),
                ("({})", JsValueType::Object),
                ("(() => 7)", JsValueType::Object),
            ] {
                let value = JsValue(
                    context
                        .eval(Source::from_bytes(source))
                        .expect("valid source"),
                );
                assert_eq!(value.get_type(), expected_type, "{source}");
                assert_eq!(
                    value.as_number().into_option().is_some(),
                    expected_type == JsValueType::Number,
                    "{source}"
                );
            }
        }

        #[test]
        fn retained_object_keeps_its_identity_and_contents() {
            let mut context = Context::builder()
                .build()
                .expect("context should initialize");
            let original = JsValue(
                context
                    .eval(Source::from_bytes("({ payload: 7 })"))
                    .expect("object should be created"),
            );
            let retained = Box::new(JsValue(original.0.clone()));
            assert!(BoaJsValue::same_value(&original.0, &retained.0));
            drop(original);
            collect(&mut context);

            assert_eq!(retained.get_type(), JsValueType::Object);
            assert!(retained.as_number().into_option().is_none());
            let payload = retained
                .0
                .as_object()
                .expect("object should be retained")
                .get(js_string!("payload"), &mut context)
                .expect("property should be readable");
            assert_eq!(payload.as_number(), Some(7.0));
        }

        #[test]
        fn native_errors_preserve_categories_and_messages() {
            for (kind, expected) in [
                (JsNativeErrorKind::Error, BoaJsNativeErrorKind::Error),
                (JsNativeErrorKind::Eval, BoaJsNativeErrorKind::Eval),
                (JsNativeErrorKind::Range, BoaJsNativeErrorKind::Range),
                (
                    JsNativeErrorKind::Reference,
                    BoaJsNativeErrorKind::Reference,
                ),
                (JsNativeErrorKind::Syntax, BoaJsNativeErrorKind::Syntax),
                (JsNativeErrorKind::Type, BoaJsNativeErrorKind::Type),
                (JsNativeErrorKind::Uri, BoaJsNativeErrorKind::Uri),
                (
                    JsNativeErrorKind::Aggregate,
                    BoaJsNativeErrorKind::Aggregate(Vec::new()),
                ),
            ] {
                for message in ["", "invalid \u{1f980} input", "before\0after"] {
                    let error =
                        JsError::from_native(kind, message.as_bytes()).expect("known category");
                    assert_eq!(error.get_representation(), JsErrorRepresentation::Native);
                    let info = error.as_native().expect("native details");
                    assert_eq!(info.kind, kind);
                    assert_eq!(info.message.as_bytes(), message.as_bytes());
                    assert_eq!(error.0.as_native().expect("native error").kind(), &expected);
                    assert!(error.as_opaque().is_none());
                }
            }
            assert!(JsError::from_native(JsNativeErrorKind::Other, b"reserved").is_none());
            for invalid in [&b"\xff"[..], b"bad \xf0\x9f\xa6", b"\xed\xa0\x80"] {
                assert!(JsError::from_native(JsNativeErrorKind::Type, invalid).is_none());
            }
        }

        #[test]
        fn opaque_error_inspection_retains_objects_without_invoking_getters() {
            let mut context = Context::builder()
                .build()
                .expect("context should initialize");
            for expression in ["new TypeError('boom')", "({})"] {
                let source = format!(
                    "globalThis.inspections = 0;
                     (() => {{
                         const value = {expression};
                         Object.defineProperties(value, {{
                             name: {{ get() {{ inspections++; throw 1; }} }},
                             message: {{ get() {{ inspections++; throw 2; }} }},
                             cause: {{ get() {{ inspections++; throw 3; }} }},
                             payload: {{ value: 7 }}
                         }});
                         throw value;
                     }})()"
                );
                let thrown = context
                    .eval(Source::from_bytes(&source))
                    .expect_err("source should throw");
                let original = JsValue(thrown.as_opaque().expect("opaque throw").clone());
                let reconstructed = JsError::from_opaque(&original);
                assert!(reconstructed.as_native().is_none());
                drop(reconstructed);

                let error = JsError(thrown);
                assert_eq!(error.get_representation(), JsErrorRepresentation::Opaque);
                assert!(error.as_native().is_none());
                let payload = error.as_opaque().expect("retained payload");
                assert!(BoaJsValue::same_value(&payload.0, &original.0));
                drop(original);
                drop(error);
                collect(&mut context);

                let value = payload
                    .0
                    .as_object()
                    .expect("object should be retained")
                    .get(js_string!("payload"), &mut context)
                    .expect("data property should be readable");
                assert_eq!(value.as_number(), Some(7.0));
                let inspections = context
                    .eval(Source::from_bytes("inspections"))
                    .expect("counter should be readable");
                assert_eq!(inspections.as_number(), Some(0.0));
            }
        }

        #[test]
        fn native_errors_retain_causes_and_aggregate_members() {
            let mut context = Context::builder()
                .build()
                .expect("context should initialize");
            let value = context
                .eval(Source::from_bytes("({ payload: 7 })"))
                .expect("object should be created");
            let cause = BoaJsError::from_opaque(value);
            let error = JsError(
                BoaJsNativeError::aggregate(vec![cause.clone()])
                    .with_message("aggregate")
                    .with_cause(cause)
                    .into(),
            );
            collect(&mut context);

            let info = error.as_native().expect("native details");
            assert_eq!(info.kind, JsNativeErrorKind::Aggregate);
            assert_eq!(info.message.as_bytes(), b"aggregate");
            assert!(error.as_opaque().is_none());
            let native = error.0.as_native().expect("native error");
            let BoaJsNativeErrorKind::Aggregate(members) = native.kind() else {
                panic!("aggregate members should be retained");
            };
            assert_eq!(members.len(), 1);
            let cause = native.cause().expect("cause should be retained");
            assert_eq!(cause, &members[0]);
            let payload = cause
                .as_opaque()
                .expect("opaque cause")
                .as_object()
                .expect("object cause")
                .get(js_string!("payload"), &mut context)
                .expect("data property should be readable");
            assert_eq!(payload.as_number(), Some(7.0));
        }

        #[test]
        fn engine_errors_remain_distinct() {
            for original in [
                EngineError::from(RuntimeLimitError::LoopIteration),
                EngineError::from(RuntimeLimitError::Recursion),
                EngineError::from(RuntimeLimitError::StackSize),
                EngineError::from(PanicError::new("engine panic")),
            ] {
                let error = JsError(original.clone().into());
                assert_eq!(error.get_representation(), JsErrorRepresentation::Engine);
                assert!(error.as_native().is_none());
                assert!(error.as_opaque().is_none());
                assert_eq!(error.0.as_engine(), Some(original));
            }
        }

        /// Evaluates source that should succeed and reads the result as a number.
        fn eval_number(context: &mut BoaContext, source: &str) -> Option<f64> {
            context
                .eval(source.as_bytes())
                .expect("source should evaluate")
                .as_number()
                .into_option()
        }

        #[test]
        fn eval_returns_values_and_keeps_each_error_representation() {
            let mut context = BoaContext::new().expect("context should initialize");

            assert_eq!(eval_number(&mut context, "1 + 2"), Some(3.0));
            for source in ["undefined", "", "var a = 4;"] {
                let value = context
                    .eval(source.as_bytes())
                    .expect("source should evaluate");
                assert_eq!(value.get_type(), JsValueType::Undefined, "{source:?}");
            }

            for (source, payload_type) in [
                ("throw 7", JsValueType::Number),
                ("throw null", JsValueType::Null),
                ("throw undefined", JsValueType::Undefined),
                ("throw new Error('boom')", JsValueType::Object),
            ] {
                let error = context
                    .eval(source.as_bytes())
                    .expect_err("source should throw");
                assert_eq!(
                    error.get_representation(),
                    JsErrorRepresentation::Opaque,
                    "{source}"
                );
                assert!(error.as_native().is_none(), "{source}");
                let payload = error.as_opaque().expect("opaque payload");
                assert_eq!(payload.get_type(), payload_type, "{source}");
            }

            for (source, kind) in [
                ("1 +", JsNativeErrorKind::Syntax),
                ("setTimeout", JsNativeErrorKind::Reference),
            ] {
                let error = context
                    .eval(source.as_bytes())
                    .expect_err("source should fail");
                assert_eq!(
                    error.get_representation(),
                    JsErrorRepresentation::Native,
                    "{source}"
                );
                let info = error.as_native().expect("native details");
                assert_eq!(info.kind, kind, "{source}");
                assert!(error.as_opaque().is_none(), "{source}");
            }
        }

        #[test]
        fn eval_error_carries_the_thrown_object() {
            let mut context = BoaContext::new().expect("context should initialize");
            let error = context
                .eval(b"globalThis.thrown = { payload: 7 }; throw thrown")
                .expect_err("source should throw");
            let payload = error.as_opaque().expect("opaque payload");
            let thrown = context.eval(b"thrown").expect("global should be readable");
            assert!(BoaJsValue::same_value(&payload.0, &thrown.0));
        }

        #[test]
        fn eval_state_persists_across_calls_and_throws() {
            let mut context = BoaContext::new().expect("context should initialize");
            context
                .eval(b"var count = 1;")
                .expect("declaration should evaluate");
            assert_eq!(eval_number(&mut context, "count + 1"), Some(2.0));

            // Effects that happened before a throw are kept.
            let error = context
                .eval(b"count = 9; throw 7")
                .expect_err("source should throw");
            let payload = error.as_opaque().expect("opaque payload");
            assert_eq!(payload.as_number().into_option(), Some(7.0));
            assert_eq!(eval_number(&mut context, "count"), Some(9.0));
        }

        #[test]
        fn eval_rejects_invalid_utf8_before_running_anything() {
            let mut context = BoaContext::new().expect("context should initialize");
            context
                .eval(b"var ran = 0;")
                .expect("declaration should evaluate");
            for invalid in [
                &b"ran++; \xff"[..],
                b"ran++; '\xf0\x9f\xa6'",
                b"ran++; '\xed\xa0\x80'",
            ] {
                let error = context
                    .eval(invalid)
                    .expect_err("invalid UTF-8 should be rejected");
                assert_eq!(error.get_representation(), JsErrorRepresentation::Native);
                let info = error.as_native().expect("native details");
                assert_eq!(info.kind, JsNativeErrorKind::Type);
                assert_eq!(info.message.as_bytes(), b"source text is not valid UTF-8");
            }
            assert_eq!(eval_number(&mut context, "ran"), Some(0.0));
        }

        #[test]
        fn eval_source_may_contain_nul() {
            let mut context = BoaContext::new().expect("context should initialize");
            assert_eq!(eval_number(&mut context, "'a\0b'.length"), Some(3.0));
        }

        #[test]
        fn eval_reports_engine_errors_and_the_context_stays_usable() {
            let mut context = BoaContext::new().expect("context should initialize");
            let error = context
                .eval(b"function recurse() { recurse(); } recurse()")
                .expect_err("endless recursion should fail");
            assert_eq!(error.get_representation(), JsErrorRepresentation::Engine);
            assert!(error.as_native().is_none());
            assert!(error.as_opaque().is_none());
            assert_eq!(
                error.0.as_engine(),
                Some(EngineError::from(RuntimeLimitError::Recursion))
            );

            assert_eq!(eval_number(&mut context, "1 + 2"), Some(3.0));
        }

        #[test]
        fn eval_results_can_outlive_their_context() {
            let mut context = BoaContext::new().expect("context should initialize");
            let object = context
                .eval(b"({ payload: 7 })")
                .expect("object should be created");
            let function = context
                .eval(b"(function named() { return 7; })")
                .expect("function should be created");
            let error = context
                .eval(b"throw new Error('boom')")
                .expect_err("source should throw");
            let payload = error.as_opaque().expect("opaque payload");
            // The heap is dropped with its context, so there is nothing left to
            // collect. The handles keep no dangling root: the getters below
            // read no object, and dropping them afterwards is allowed.
            drop(context);

            assert_eq!(object.get_type(), JsValueType::Object);
            assert!(object.as_number().into_option().is_none());
            assert_eq!(function.get_type(), JsValueType::Object);
            assert_eq!(error.get_representation(), JsErrorRepresentation::Opaque);
            assert_eq!(payload.get_type(), JsValueType::Object);
            drop((object, function, error, payload));
        }

        #[test]
        fn eval_discards_promise_jobs() {
            let mut context = BoaContext::new().expect("context should initialize");
            let promise = context
                .eval(
                    b"var ran = 0;
                      Promise.resolve().then(() => { ran = 1; });
                      Promise.reject(new Error('boom'))",
                )
                .expect("a rejected promise is a value, not a thrown error");
            assert_eq!(promise.get_type(), JsValueType::Object);
            // A deferred callback would run when the executor is drained.
            context.context.run_jobs().expect("executor should finish");
            assert_eq!(eval_number(&mut context, "ran"), Some(0.0));
        }

        /// Evaluates source that should fail and returns its error.
        fn eval_error(context: &mut BoaContext, source: &str) -> Box<JsError> {
            context
                .eval(source.as_bytes())
                .expect_err("source should fail")
        }

        #[test]
        fn try_native_reads_the_category_and_message_of_error_objects() {
            let mut context = BoaContext::new().expect("context should initialize");
            for (source, kind, message) in [
                ("throw new Error('boom')", JsNativeErrorKind::Error, "boom"),
                (
                    "throw new TypeError('bad type')",
                    JsNativeErrorKind::Type,
                    "bad type",
                ),
                ("throw new RangeError()", JsNativeErrorKind::Range, ""),
                // The category is the object's internal type, not its class.
                (
                    "class Sub extends Error {} throw new Sub('sub')",
                    JsNativeErrorKind::Error,
                    "sub",
                ),
            ] {
                let error = eval_error(&mut context, source);
                let native = error
                    .try_native(&mut context)
                    .expect("Error object should convert");
                assert_eq!(
                    native.get_representation(),
                    JsErrorRepresentation::Native,
                    "{source}"
                );
                let info = native.as_native().expect("native details");
                assert_eq!(info.kind, kind, "{source}");
                assert_eq!(info.message.as_bytes(), message.as_bytes(), "{source}");
            }
        }

        #[test]
        fn try_native_leaves_the_original_error_unchanged() {
            let mut context = BoaContext::new().expect("context should initialize");
            let error = eval_error(
                &mut context,
                "globalThis.thrown = new Error('boom'); throw thrown",
            );
            let native = error
                .try_native(&mut context)
                .expect("Error object should convert");

            assert_eq!(error.get_representation(), JsErrorRepresentation::Opaque);
            assert!(error.as_native().is_none());
            let payload = error.as_opaque().expect("opaque payload");
            let thrown = context.eval(b"thrown").expect("global should be readable");
            assert!(BoaJsValue::same_value(&payload.0, &thrown.0));

            // The converted error does not depend on the original.
            drop((error, payload, thrown));
            collect(&mut context.context);
            let info = native.as_native().expect("native details");
            assert_eq!(info.message.as_bytes(), b"boom");
        }

        #[test]
        fn try_native_copies_an_error_that_is_already_native() {
            let mut context = BoaContext::new().expect("context should initialize");
            let runtime_error = eval_error(
                &mut context,
                "function readConfig() { return missingOption; } readConfig()",
            );
            assert!(runtime_error.0.to_string().contains("readConfig"));
            let errors = [
                runtime_error,
                eval_error(&mut context, "1 +"),
                JsError::from_native(JsNativeErrorKind::Range, b"out of range")
                    .expect("known category"),
            ];
            let mut other_context = BoaContext::new().expect("context should initialize");
            let copies = errors.map(|error| {
                let copy = error
                    .try_native(&mut other_context)
                    .expect("native error should convert");
                assert_eq!(copy.get_representation(), JsErrorRepresentation::Native);
                // Equality and `Display` read the handles an engine-thrown
                // error holds, which live in the original context's heap, so
                // they are checked before that context is dropped.
                assert_eq!(copy.0, error.0);
                // Boa ignores backtraces when comparing errors for equality.
                assert_eq!(copy.0.to_string(), error.0.to_string());
                (error, copy)
            });

            // Copies outlive the original context, as C sees them.
            drop(context);
            for (error, copy) in copies {
                let original = error.as_native().expect("native details");
                let duplicate = copy.as_native().expect("native details");
                assert_eq!(duplicate.kind, original.kind);
                assert_eq!(duplicate.message.as_bytes(), original.message.as_bytes());
            }
        }

        #[test]
        #[should_panic(expected = "root used in a different GcContext")]
        fn try_native_rejects_an_error_object_from_another_context() {
            let mut context = BoaContext::new().expect("context should initialize");
            let error = eval_error(&mut context, "throw new Error('boom')");
            let mut other_context = BoaContext::new().expect("context should initialize");
            // The object lives in `context`'s heap. Through C, the panic aborts.
            drop(error.try_native(&mut other_context));
        }

        #[test]
        fn try_native_runs_getters_that_inspection_does_not() {
            let mut context = BoaContext::new().expect("context should initialize");
            let error = eval_error(
                &mut context,
                "var reads = 0;
                 var thrown = new Error();
                 Object.defineProperty(thrown, 'message', {
                     get() { reads++; return 'boom'; }
                 });
                 throw thrown",
            );
            assert_eq!(error.get_representation(), JsErrorRepresentation::Opaque);
            assert!(error.as_native().is_none());
            assert!(error.as_opaque().is_some());
            assert_eq!(eval_number(&mut context, "reads"), Some(0.0));

            let native = error
                .try_native(&mut context)
                .expect("Error object should convert");
            let info = native.as_native().expect("native details");
            assert_eq!(info.message.as_bytes(), b"boom");
            assert_eq!(eval_number(&mut context, "reads"), Some(1.0));
        }

        #[test]
        fn try_native_keeps_aggregate_members_and_causes() {
            let mut context = BoaContext::new().expect("context should initialize");
            let error = eval_error(
                &mut context,
                "throw new AggregateError([new Error('first'), 7], 'all failed', { cause: 9 })",
            );
            let native = error
                .try_native(&mut context)
                .expect("aggregate error should convert");
            let info = native.as_native().expect("native details");
            assert_eq!(info.kind, JsNativeErrorKind::Aggregate);
            assert_eq!(info.message.as_bytes(), b"all failed");

            // C cannot reach members or causes yet, so check Boa's own data.
            let native = native.0.as_native().expect("native error");
            let BoaJsNativeErrorKind::Aggregate(members) = native.kind() else {
                panic!("aggregate members should be retained");
            };
            assert_eq!(members.len(), 2);
            let first = members[0].as_opaque().expect("opaque member");
            assert!(first.is_object());
            let second = members[1].as_opaque().expect("opaque member");
            assert_eq!(second.as_number(), Some(7.0));
            let cause = native.cause().expect("cause should be retained");
            let cause = cause.as_opaque().expect("opaque cause");
            assert_eq!(cause.as_number(), Some(9.0));
        }

        #[test]
        fn try_native_reports_why_conversion_failed() {
            let mut context = BoaContext::new().expect("context should initialize");
            for (source, reason) in [
                ("throw 7", JsTryNativeError::NotAnErrorObject),
                ("throw { message: 'x' }", JsTryNativeError::NotAnErrorObject),
                (
                    "var e = new Error(); e.message = 7; throw e",
                    JsTryNativeError::InvalidPropertyType,
                ),
                (
                    "var e = new AggregateError([]); e.errors = 7; throw e",
                    JsTryNativeError::InvalidPropertyType,
                ),
                (
                    "throw new Error('\\ud800')",
                    JsTryNativeError::InvalidMessageEncoding,
                ),
                (
                    "var e = new Error(); e.constructor = 7; throw e",
                    JsTryNativeError::InvalidConstructor,
                ),
                (
                    "var e = new Error();
                     Object.defineProperty(e, 'message', { get() { throw 1; } });
                     throw e",
                    JsTryNativeError::InaccessibleProperty,
                ),
                (
                    "var e = new AggregateError([1]);
                     Object.defineProperty(e.errors, 0, { get() { throw 1; } });
                     throw e",
                    JsTryNativeError::InvalidErrorsIndex,
                ),
                (
                    "var revocable = Proxy.revocable(function () {}, {});
                     var e = new Error();
                     e.constructor = revocable.proxy;
                     revocable.revoke();
                     throw e",
                    JsTryNativeError::InaccessibleRealm,
                ),
                (
                    "function recurse() { recurse(); } recurse()",
                    JsTryNativeError::EngineError,
                ),
            ] {
                let error = eval_error(&mut context, source);
                let representation = error.get_representation();
                let failure = error
                    .try_native(&mut context)
                    .expect_err("conversion should fail");
                assert_eq!(failure, reason, "{source}");
                // A failed conversion leaves the error as it was too.
                assert_eq!(error.get_representation(), representation, "{source}");
            }
        }

        #[test]
        #[cfg(feature = "default")]
        fn default_features_enable_optional_builtins() {
            let mut context = BoaContext::new().expect("context should initialize");
            for (name, expected) in [
                ("Temporal", "object"),
                ("Intl", "object"),
                ("Float16Array", "function"),
                ("Math.sumPrecise", "function"),
                ("escape", "function"),
            ] {
                let source = format!("typeof {name} === '{expected}' ? 1 : 0");
                assert_eq!(eval_number(&mut context, &source), Some(1.0), "{name}");
            }
        }
    }
}

impl std::fmt::Debug for ffi::JsNativeErrorInfo<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message: &str = self.message.into();
        f.debug_struct("JsNativeErrorInfo")
            .field("kind", &self.kind)
            .field("message", &message)
            .finish()
    }
}
