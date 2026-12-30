//! Data structures that contain intrinsic objects and constructors.

pub(crate) mod internal;

use crate::{
    JsFunction, JsObject, Realm,
    object::{self, NativeObject},
};
use std::fmt;

use crate::Context;
use crate::handles::{IntoRaw, IntoRooted};
use boa_gc::Root;

#[cfg(feature = "intl")]
use crate::builtins::intl::Intl;
use crate::builtins::iterable::IteratorPrototypes;

/// The intrinsic objects and constructors.
///
/// `Intrinsics` is internally stored using a `Gc`, which makes it cheapily cloneable
/// for multiple references to the same set of intrinsic objects.
///
/// # Examples
///
/// ```
/// # use boa_engine::Context;
/// let context = &mut Context::default();
/// let intrinsics = context.intrinsics();
/// let array = intrinsics.constructors().array();
/// let eval = intrinsics.objects().eval();
/// assert!(array.constructor().is_constructor());
/// assert!(eval.is_callable());
/// ```
#[derive(Clone)]
pub struct Intrinsics(pub(crate) Realm);

impl Intrinsics {
    /// Return the cached intrinsic objects.
    #[must_use]
    pub fn objects(&self) -> IntrinsicObjects {
        IntrinsicObjects(self.0.clone())
    }

    /// Return the cached standard constructors.
    #[must_use]
    pub fn constructors(&self) -> StandardConstructors {
        StandardConstructors(self.0.clone())
    }
}

/// Stores a constructor (such as `Object`) and its corresponding prototype.
#[derive(Clone)]
pub struct StandardConstructor(pub(crate) StandardConstructorRepr);

impl StandardConstructor {
    pub(crate) fn reached_from<A>(
        anchor: &Root<'static, A>,
        standard: &internal::StandardConstructor,
    ) -> Self {
        let constructor = JsObject::reached_from(anchor, &standard.constructor());
        StandardConstructor(StandardConstructorRepr {
            constructor: JsFunction::from_object(constructor)
                .expect("a standard constructor is callable"),
            prototype: JsObject::reached_from(anchor, &standard.prototype()),
        })
    }

    pub(crate) fn raw_in(&self, context: &Context) -> internal::StandardConstructor {
        internal::StandardConstructor::new(
            self.0.constructor.raw_in(context),
            self.0.prototype.raw_in(context),
        )
    }

    /// Return the prototype of the constructor object.
    ///
    /// This is the same as `Object.prototype`, `Array.prototype`, etc.
    #[must_use]
    pub fn prototype(&self) -> JsObject {
        self.0.prototype.clone()
    }

    /// Return the constructor object.
    ///
    /// This is the same as `Object`, `Array`, etc.
    #[must_use]
    pub fn constructor(&self) -> JsObject {
        self.0.constructor.clone().into()
    }
}

impl IntoRaw for StandardConstructor {
    type Raw = internal::StandardConstructor;

    fn into_raw(&self, context: &Context) -> internal::StandardConstructor {
        self.raw_in(context)
    }
}

/// Cached core standard constructors.
#[derive(Clone)]
pub struct StandardConstructors(pub(crate) Realm);

impl StandardConstructors {
    pub(crate) fn root_constructor(
        &self,
        read: impl FnOnce(&internal::StandardConstructors) -> &internal::StandardConstructor,
    ) -> StandardConstructor {
        StandardConstructor::reached_from(
            self.0.anchor(),
            read(self.0.raw().intrinsics().constructors()),
        )
    }
}

/// Cached intrinsic objects
#[derive(Clone)]
pub struct IntrinsicObjects(pub(crate) Realm);

impl IntrinsicObjects {
    /// Gets the cached iterator prototypes.
    #[must_use]
    pub fn iterator_prototypes(&self) -> IteratorPrototypes {
        IteratorPrototypes(self.0.clone())
    }

    pub(crate) fn root_object<T: NativeObject>(
        &self,
        read: impl FnOnce(&internal::IntrinsicObjects) -> object::internal::JsObject<T>,
    ) -> JsObject<T> {
        root_object(&self.0, &read(self.0.raw().intrinsics().objects()))
    }

    pub(crate) fn root_function(
        &self,
        read: impl FnOnce(&internal::IntrinsicObjects) -> object::builtins::internal::JsFunction,
    ) -> JsFunction {
        root_function(&self.0, read(self.0.raw().intrinsics().objects()))
    }
}

impl fmt::Debug for StandardConstructor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl PartialEq for StandardConstructor {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for StandardConstructor {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StandardConstructorRepr {
    constructor: JsFunction,
    prototype: JsObject,
}

impl IntoRooted for internal::StandardConstructor {
    type Rooted = StandardConstructor;

    fn into_rooted(self, context: &Context) -> StandardConstructor {
        StandardConstructor(StandardConstructorRepr {
            constructor: object::builtins::internal::JsFunction::from_object_unchecked(
                self.constructor(),
            )
            .into_rooted(context),
            prototype: self.prototype().root(context),
        })
    }
}

pub(crate) fn root_object<T: NativeObject>(
    realm: &Realm,
    object: &object::internal::JsObject<T>,
) -> JsObject<T> {
    JsObject::<_>::reached_from(realm.anchor(), object)
}

pub(crate) fn root_function(
    realm: &Realm,
    function: object::builtins::internal::JsFunction,
) -> JsFunction {
    JsFunction::from_object(root_object(realm, &function.into()))
        .expect("an intrinsic function is callable")
}

macro_rules! debug_view {
    ($($t:ty),*) => {
        $(
            impl fmt::Debug for $t {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.debug_struct(stringify!($t)).finish_non_exhaustive()
                }
            }
        )*
    };
}

debug_view!(Intrinsics, StandardConstructors, IntrinsicObjects);

/// Calls `$callback` with the intrinsics table: groups of intrinsics, each
/// intrinsic listed once. Entry kinds:
/// - `constructor`: a [`StandardConstructor`];
/// - `object` or `object(T)`: a [`JsObject`];
/// - `function`: a [`JsFunction`];
/// - `internal(T)`: a `T`, with no public accessor.
///
/// `= value` replaces the kind's empty value; the leading identifier names
/// the mutation context it can use.
macro_rules! with_intrinsics_table {
    ($callback:ident) => {
        $callback! {
            mc;

            /// Cached core standard constructors.
            struct StandardConstructors {
                /// Returns the `AsyncGeneratorFunction` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-asyncgeneratorfunction-constructor
                async_generator_function: constructor,
                /// Returns the `Object` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-object-constructor
                object: constructor = StandardConstructor::with_prototype(
                        mc,
                        JsObject::from_object_and_vtable(
                            mc, Object::<OrdinaryObject>::empty_in(mc),
                            &IMMUTABLE_PROTOTYPE_EXOTIC_INTERNAL_METHODS,
                        ),
                    ),
                /// Returns the `Proxy` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-proxy-constructor
                proxy: constructor,
                /// Returns the `Date` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-date-constructor
                date: constructor,
                /// Returns the `Function` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-function-constructor
                function: constructor = StandardConstructor {
                        constructor: JsFunction::empty_intrinsic_function_in(mc, true),
                        prototype: JsFunction::empty_intrinsic_function_in(mc, false).into(),
                    },
                /// Returns the `AsyncFunction` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-async-function-constructor
                async_function: constructor,
                /// Returns the `GeneratorFunction` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-generatorfunction-constructor
                generator_function: constructor,
                /// Returns the `Array` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-array-constructor
                array: constructor = StandardConstructor::with_prototype(mc, JsObject::from_proto_and_data(mc, None, Array)),
                /// Returns the `BigInt` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-bigint-constructor
                bigint: constructor,
                /// Returns the `Number` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-number-constructor
                number: constructor = StandardConstructor::with_prototype(mc, JsObject::from_proto_and_data(mc, None, 0.0)),
                /// Returns the `Boolean` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-boolean-constructor
                boolean: constructor = StandardConstructor::with_prototype(mc, JsObject::from_proto_and_data(mc, None, false)),
                /// Returns the `String` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-string-constructor
                string: constructor = StandardConstructor::with_prototype(
                        mc,
                        JsObject::from_proto_and_data(mc, None, js_string!()),
                    ),
                /// Returns the `RegExp` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-regexp-constructor
                regexp: constructor,
                /// Returns the `Symbol` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-symbol-constructor
                symbol: constructor,
                /// Returns the `Error` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-error-constructor
                error: constructor,
                /// Returns the `ReferenceError` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-native-error-types-used-in-this-standard-referenceerror
                reference_error: constructor,
                /// Returns the `TypeError` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-native-error-types-used-in-this-standard-typeerror
                type_error: constructor,
                /// Returns the `RangeError` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-native-error-types-used-in-this-standard-rangeerror
                range_error: constructor,
                /// Returns the `SyntaxError` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-native-error-types-used-in-this-standard-syntaxerror
                syntax_error: constructor,
                /// Returns the `EvalError` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-native-error-types-used-in-this-standard-evalerror
                eval_error: constructor,
                /// Returns the `URIError` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-native-error-types-used-in-this-standard-urierror
                uri_error: constructor,
                /// Returns the `AggregateError` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-aggregate-error-constructor
                aggregate_error: constructor,
                /// Returns the `SuppressedError` constructor.
                ///
                /// More information:
                ///  - [TC39 proposal][spec]
                ///
                /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-suppressederror-constructor
                suppressed_error: constructor,
                /// Returns the `Map` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-map-constructor
                map: constructor,
                /// Returns the `Set` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-set-constructor
                set: constructor,
                /// Returns the `TypedArray` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-typedarray-constructors
                typed_array: constructor,
                /// Returns the `Int8Array` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-typedarray-constructors
                typed_int8_array: constructor,
                /// Returns the `Uint8Array` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-typedarray-constructors
                typed_uint8_array: constructor,
                /// Returns the `Uint8ClampedArray` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-typedarray-constructors
                typed_uint8clamped_array: constructor,
                /// Returns the `Int16Array` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-typedarray-constructors
                typed_int16_array: constructor,
                /// Returns the `Uint16Array` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-typedarray-constructors
                typed_uint16_array: constructor,
                /// Returns the `Uint32Array` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-typedarray-constructors
                typed_uint32_array: constructor,
                /// Returns the `Int32Array` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-typedarray-constructors
                typed_int32_array: constructor,
                /// Returns the `BigInt64Array` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-typedarray-constructors
                typed_bigint64_array: constructor,
                /// Returns the `BigUint64Array` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-typedarray-constructors
                typed_biguint64_array: constructor,
                /// Returns the `Float16Array` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-typedarray-constructors
                #[cfg(feature = "float16")]
                typed_float16_array: constructor,
                /// Returns the `Float32Array` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-typedarray-constructors
                typed_float32_array: constructor,
                /// Returns the `Float64Array` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-typedarray-constructors
                typed_float64_array: constructor,
                /// Returns the `ArrayBuffer` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-arraybuffer-constructor
                array_buffer: constructor,
                /// Returns the `SharedArrayBuffer` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-sharedarraybuffer-constructor
                shared_array_buffer: constructor,
                /// Returns the `DataView` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-dataview-constructor
                data_view: constructor,
                /// Returns the `Intl.DateTimeFormat` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma402/#sec-intl-datetimeformat-constructor
                date_time_format: constructor,
                /// Returns the `Promise` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-promise-constructor
                promise: constructor,
                /// Returns the `WeakRef` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-weak-ref-constructor
                weak_ref: constructor,
                /// Returns the `WeakMap` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-weakmap-constructor
                weak_map: constructor,
                /// Returns the `WeakSet` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-weakset-constructor
                weak_set: constructor,
                /// Returns the `Iterator` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/proposal-iterator-helpers/#sec-iterator-constructor
                iterator: constructor,
                /// Returns the `FinalizationRegistry` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-finalization-registry-constructor
                finalization_registry: constructor,
                /// Returns the `Intl.Collator` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma402/#sec-intl.collator
                #[cfg(feature = "intl")]
                collator: constructor,
                /// Returns the `Intl.ListFormat` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma402/#sec-Intl.ListFormat
                #[cfg(feature = "intl")]
                list_format: constructor,
                /// Returns the `Intl.Locale` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale
                #[cfg(feature = "intl")]
                locale: constructor,
                /// Returns the `Intl.Segmenter` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma402/#sec-intl.segmenter
                #[cfg(feature = "intl")]
                segmenter: constructor,
                /// Returns the `Intl.PluralRules` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma402/#sec-intl.pluralrules
                #[cfg(feature = "intl")]
                plural_rules: constructor,
                /// Returns the `Intl.NumberFormat` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/ecma402/#sec-intl.numberformat
                #[cfg(feature = "intl")]
                number_format: constructor,
                /// Returns the `Temporal.Instant` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/proposal-temporal/#sec-temporal-instant-constructor
                #[cfg(feature = "temporal")]
                instant: constructor,
                /// Returns the `Temporal.PlainDateTime` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/proposal-temporal/#sec-temporal-plaindatetime-constructor
                #[cfg(feature = "temporal")]
                plain_date_time: constructor,
                /// Returns the `Temporal.PlainDate` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/proposal-temporal/#sec-temporal-plaindate-constructor
                #[cfg(feature = "temporal")]
                plain_date: constructor,
                /// Returns the `Temporal.PlainTime` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/proposal-temporal/#sec-temporal-plaintime-constructor
                #[cfg(feature = "temporal")]
                plain_time: constructor,
                /// Returns the `Temporal.PlainYearMonth` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/proposal-temporal/#sec-temporal-plainyearmonth-constructor
                #[cfg(feature = "temporal")]
                plain_year_month: constructor,
                /// Returns the `Temporal.PlainMonthDay` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/proposal-temporal/#sec-temporal-plainmonthday-constructor
                #[cfg(feature = "temporal")]
                plain_month_day: constructor,
                /// Returns the `Temporal.TimeZone` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/proposal-temporal/#sec-temporal-timezone-constructor
                #[cfg(feature = "temporal")]
                time_zone: constructor,
                /// Returns the `Temporal.Duration` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/proposal-temporal/#sec-temporal-duration-constructor
                #[cfg(feature = "temporal")]
                duration: constructor,
                /// Returns the `Temporal.ZonedDateTime` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/proposal-temporal/#sec-temporal-zoneddatetime-constructor
                #[cfg(feature = "temporal")]
                zoned_date_time: constructor,
                /// Returns the `Temporal.Calendar` constructor.
                ///
                /// More information:
                ///  - [ECMAScript reference][spec]
                ///
                /// [spec]: https://tc39.es/proposal-temporal/#sec-temporal-calendar-constructor
                #[cfg(feature = "temporal")]
                calendar: constructor,
            }

            /// Cached intrinsic objects.
            struct IntrinsicObjects {
                /// Gets the [`%ThrowTypeError%`][spec] intrinsic function.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-%throwtypeerror%
                throw_type_error: function,
                /// Gets the [`%Array.prototype.values%`][spec] intrinsic function.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-array.prototype.values
                array_prototype_values: function,
                /// Gets the [`%Array.prototype.toString%`][spec] intrinsic function.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-array.prototype.tostring
                array_prototype_to_string: function,
                /// Gets the [`%RegExp.prototype.exec%`][spec] intrinsic function.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-regexp.prototype.exec
                regexp_prototype_exec: function,
                /// Gets the cached iterator prototypes.
                iterator_prototypes: internal(IteratorPrototypes) = IteratorPrototypes::uninit(mc)?,
                /// Gets the [`%GeneratorFunction.prototype.prototype%`][spec] intrinsic object.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-generator-objects
                generator: object,
                /// Gets the [`%AsyncGeneratorFunction.prototype.prototype%`][spec] intrinsic object.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-asyncgenerator-objects
                async_generator: object,
                /// Gets the [`%Atomics%`][spec] intrinsic object.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-atomics
                atomics: object,
                /// Gets the [`%eval%`][spec] intrinsic function.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-eval-x
                eval: function,
                /// Gets the URI intrinsic functions.
                uri_functions: internal(UriFunctions) = UriFunctions::uninit_in(mc),
                /// Gets the [`%Reflect%`][spec] intrinsic object.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-reflect
                reflect: object,
                /// Gets the [`%Math%`][spec] intrinsic object.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-math
                math: object,
                /// Gets the [`%JSON%`][spec] intrinsic object.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-json
                json: object,
                /// Gets the [`%isFinite%`][spec] intrinsic function.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-isfinite-number
                is_finite: function,
                /// Gets the [`%isNaN%`][spec] intrinsic function.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-isnan-number
                is_nan: function,
                /// Gets the [`%parseFloat%`][spec] intrinsic function.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-parsefloat-string
                parse_float: function,
                /// Gets the [`%parseInt%`][spec] intrinsic function.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-parseint-string-radix
                parse_int: function,
                /// Gets the [`%escape%`][spec] intrinsic function.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-escape-string
                #[cfg(feature = "annex-b")]
                escape: function,
                /// Gets the [`%unescape%`][spec] intrinsic function.
                ///
                /// [spec]: https://tc39.es/ecma262/#sec-unescape-string
                #[cfg(feature = "annex-b")]
                unescape: function,
                /// Gets the [`%Intl%`][spec] intrinsic object.
                ///
                /// [spec]: https://tc39.es/ecma402/#intl-object
                #[cfg(feature = "intl")]
                intl: object(Intl) = JsObject::new_unique(mc, None, Intl::new()?),
                /// Gets the [`%SegmentsPrototype%`][spec] intrinsic object.
                ///
                /// [spec]: https://tc39.es/ecma402/#sec-%segmentsprototype%-object
                #[cfg(feature = "intl")]
                segments_prototype: object,
                /// Gets the [`%Temporal%`][spec] intrinsic object.
                ///
                /// [spec]: https://tc39.es/proposal-temporal/#sec-temporal-objects
                #[cfg(feature = "temporal")]
                temporal: object,
                /// Gets the [`%Temporal.Now%`][spec] intrinsic object.
                ///
                /// [spec]: https://tc39.es/proposal-temporal/#sec-temporal-now-object
                #[cfg(feature = "temporal")]
                now: object,
            }

            /// The built-in iterator prototypes.
            struct IteratorPrototypes {
                /// Returns the `ArrayIteratorPrototype` object.
                array: object,
                /// Returns the `AsyncIteratorPrototype` object.
                async_iterator: object,
                /// Returns the `AsyncFromSyncIteratorPrototype` object.
                async_from_sync_iterator: object,
                /// Returns the `SetIteratorPrototype` object.
                set: object,
                /// Returns the `StringIteratorPrototype` object.
                string: object,
                /// Returns the `RegExpStringIteratorPrototype` object.
                regexp_string: object,
                /// Returns the `MapIteratorPrototype` object.
                map: object,
                /// Returns the `%SegmentIteratorPrototype%` object.
                #[cfg(feature = "intl")]
                segment: object,
                /// Returns the `%IteratorHelperPrototype%` object.
                iterator_helper: object,
                /// Returns the `%WrapForValidIteratorPrototype%` object.
                wrap_for_valid_iterator: object,
            }
        }
    };
}

pub(crate) use with_intrinsics_table;

macro_rules! public_accessors {
    (@accessor $raw:ident [$($attr:tt)*] $name:ident: constructor) => {
        $($attr)*
        #[must_use]
        pub fn $name(&self) -> StandardConstructor {
            self.root_constructor(internal::$raw::$name)
        }
    };
    (@accessor $raw:ident [$($attr:tt)*] $name:ident: object $(($ty:ty))?) => {
        $($attr)*
        #[must_use]
        pub fn $name(&self) -> JsObject$(<$ty>)? {
            self.root_object(internal::$raw::$name)
        }
    };
    (@accessor $raw:ident [$($attr:tt)*] $name:ident: function) => {
        $($attr)*
        #[must_use]
        pub fn $name(&self) -> JsFunction {
            self.root_function(internal::$raw::$name)
        }
    };
    (@accessor $raw:ident [$($attr:tt)*] $name:ident: internal($ty:ty)) => {};

    (
        $mc:ident;
        $(
            $(#[doc = $group_doc:literal])*
            struct $raw:ident {
                $(
                    $(#[doc = $doc:literal])*
                    $(#[cfg($cfg:meta)])?
                    $name:ident: $kind:ident $(($ty:ty))? $(= $init:expr)?,
                )*
            }
        )*
    ) => {
        $(
            impl $raw {
                $(
                    public_accessors! {
                        @accessor $raw [$(#[doc = $doc])* $(#[cfg($cfg)])?] $name: $kind $(($ty))?
                    }
                )*
            }
        )*
    };
}

with_intrinsics_table!(public_accessors);
