use std::{
    fmt,
    hash::{Hash, Hasher},
};

use boa_gc::Root;

use super::IntoRooted;
use crate::{
    Context, JsBigInt, JsError, JsFunction, JsObject, JsPromise, JsRegExp, JsResult, JsString,
    JsSymbol,
    object::{self, NativeObject},
    property::PropertyKey,
    string::JsStr,
    value::{
        self, AbstractRelation, IntegerOrInfinity, JsVariant, Numeric, PreferredType, Type,
        ValueDisplay,
    },
};

/// A rooted JavaScript value.
///
/// A primitive is stored inline and registers no root, so primitive values
/// need no `Context`; a `JsString` keeps its reference count. An object value
/// holds a rooted [`JsObject`].
///
/// `Eq` and `Hash` follow `SameValueZero`, with objects compared and hashed
/// by identity, which a move keeps.
///
/// # Examples
///
/// ```
/// # use boa_engine::{js_string, Context, JsValue};
/// let mut context = Context::default();
/// let value = JsValue::new(3);
/// assert_eq!(value.to_string(&mut context), Ok(js_string!("3")));
/// ```
#[derive(Clone)]
pub struct JsValue(Repr);

#[derive(Clone)]
enum Repr {
    Primitive(Primitive),
    Object(JsObject),
}

/// A value that is not an object, so it holds no edge the collector traces
/// or moves and needs no root.
///
/// Only [`JsValue::split`] makes one from an arbitrary value; the other
/// constructors take types that cannot hold an object.
#[derive(Clone, Debug, PartialEq, Hash)]
pub(crate) struct Primitive(value::internal::JsValue);

impl Primitive {
    pub(crate) const fn as_raw(&self) -> &value::internal::JsValue {
        &self.0
    }

    fn variant(&self) -> JsVariant {
        match self.0.variant() {
            JsVariant::Null => JsVariant::Null,
            JsVariant::Undefined => JsVariant::Undefined,
            JsVariant::Boolean(b) => JsVariant::Boolean(b),
            JsVariant::String(s) => JsVariant::String(s),
            JsVariant::Float64(f) => JsVariant::Float64(f),
            JsVariant::Integer32(i) => JsVariant::Integer32(i),
            JsVariant::BigInt(b) => JsVariant::BigInt(b),
            JsVariant::Symbol(s) => JsVariant::Symbol(s),
            JsVariant::Object(_) => unreachable!("`split` keeps objects out of a `Primitive`"),
        }
    }
}

pub(crate) enum SplitValue {
    Primitive(Primitive),
    Object(object::internal::JsObject),
}

pub(crate) enum SplitRooted<'a> {
    Primitive(&'a Primitive),
    Object(&'a JsObject),
}

impl value::internal::JsValue {
    pub(crate) fn split(self) -> SplitValue {
        match self.as_object() {
            Some(object) => SplitValue::Object(object),
            None => SplitValue::Primitive(Primitive(self)),
        }
    }

    /// Registers no root for a primitive.
    #[must_use]
    pub(crate) fn root(&self, context: &Context) -> JsValue {
        match self.clone().split() {
            SplitValue::Primitive(primitive) => JsValue::from_repr(Repr::Primitive(primitive)),
            SplitValue::Object(object) => JsValue::from_repr(Repr::Object(object.root(context))),
        }
    }
}

impl JsValue {
    const fn from_repr(repr: Repr) -> Self {
        JsValue(repr)
    }

    /// Downcasts `self` to a `JsObject<T>`, returning a
    /// `TypeError` if the cast fails.
    ///
    /// # Errors
    ///
    /// If the value is not an object, or its data is not a `T`.
    pub fn require_internal_slot<T: NativeObject>(&self) -> JsResult<JsObject<T>> {
        let Some(obj) = self.as_object() else {
            return Err(crate::js_error!(
                TypeError: "cannot downcast a value of type `{}` to an object with internal slot `{}`",
                self.type_of(),
                T::type_name()
            ));
        };
        obj.require_internal_slot()
    }

    pub(crate) const fn from_primitive(value: Primitive) -> Self {
        JsValue::from_repr(Repr::Primitive(value))
    }

    /// Roots `value`, which was reached through `anchor`'s object, in the same
    /// context. Needs no `Context`.
    pub(crate) fn reached_from<A>(
        anchor: &Root<'static, A>,
        value: &value::internal::JsValue,
    ) -> Self {
        match value.clone().split() {
            SplitValue::Primitive(primitive) => JsValue::from_repr(Repr::Primitive(primitive)),
            SplitValue::Object(object) => {
                JsValue::from_repr(Repr::Object(JsObject::reached_from(anchor, &object)))
            }
        }
    }

    pub(crate) fn split(&self) -> SplitRooted<'_> {
        match &self.0 {
            Repr::Primitive(primitive) => SplitRooted::Primitive(primitive),
            Repr::Object(object) => SplitRooted::Object(object),
        }
    }

    /// The unrooted value; an object in it is valid until the next
    /// collection.
    pub(crate) fn raw(&self) -> value::internal::JsValue {
        match &self.0 {
            Repr::Primitive(value) => value.0.clone(),
            Repr::Object(object) => object.raw().into(),
        }
    }

    /// [`raw`](Self::raw); panics if an object belongs to another context.
    pub(crate) fn raw_in(&self, context: &Context) -> value::internal::JsValue {
        match &self.0 {
            Repr::Primitive(value) => value.0.clone(),
            Repr::Object(object) => object.raw_in(context).into(),
        }
    }

    fn with_raw<R>(&self, f: impl FnOnce(&value::internal::JsValue) -> R) -> R {
        match &self.0 {
            Repr::Primitive(value) => f(&value.0),
            Repr::Object(object) => f(&object.raw().into()),
        }
    }

    /// Creates a value from anything convertible into one.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// let integer = JsValue::new(42);
    /// assert_eq!(integer.as_number(), Some(42.0));
    ///
    /// let float = JsValue::new(3.14);
    /// assert_eq!(float.as_number(), Some(3.14));
    ///
    /// let boolean = JsValue::new(true);
    /// assert_eq!(boolean.as_boolean(), Some(true));
    /// ```
    #[inline]
    #[must_use]
    pub fn new<T: Into<Self>>(value: T) -> Self {
        value.into()
    }

    /// `undefined`.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// let value = JsValue::undefined();
    /// assert!(value.is_undefined());
    /// assert!(value.is_null_or_undefined());
    /// assert_eq!(value.display().to_string(), "undefined");
    /// ```
    #[inline]
    #[must_use]
    pub const fn undefined() -> Self {
        JsValue::from_repr(Repr::Primitive(Primitive(
            value::internal::JsValue::undefined(),
        )))
    }

    /// `null`.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// let value = JsValue::null();
    /// assert!(value.is_null());
    /// assert!(value.is_null_or_undefined());
    /// assert_eq!(value.display().to_string(), "null");
    /// ```
    #[inline]
    #[must_use]
    pub const fn null() -> Self {
        JsValue::from_repr(Repr::Primitive(Primitive(value::internal::JsValue::null())))
    }

    /// `NaN`.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// let value = JsValue::nan();
    /// assert!(value.is_number());
    /// // NaN is not equal to itself.
    /// assert!(value.as_number().unwrap().is_nan());
    /// assert_eq!(value.display().to_string(), "NaN");
    /// ```
    #[inline]
    #[must_use]
    pub const fn nan() -> Self {
        JsValue::from_repr(Repr::Primitive(Primitive(value::internal::JsValue::nan())))
    }

    /// `Infinity`.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// let value = JsValue::positive_infinity();
    /// assert!(value.is_number());
    /// assert_eq!(value.as_number(), Some(f64::INFINITY));
    /// assert_eq!(value.display().to_string(), "Infinity");
    /// ```
    #[inline]
    #[must_use]
    pub const fn positive_infinity() -> Self {
        JsValue::from_repr(Repr::Primitive(Primitive(
            value::internal::JsValue::positive_infinity(),
        )))
    }

    /// `-Infinity`.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// let value = JsValue::negative_infinity();
    /// assert!(value.is_number());
    /// assert_eq!(value.as_number(), Some(f64::NEG_INFINITY));
    /// assert_eq!(value.display().to_string(), "-Infinity");
    /// ```
    #[inline]
    #[must_use]
    pub const fn negative_infinity() -> Self {
        JsValue::from_repr(Repr::Primitive(Primitive(
            value::internal::JsValue::negative_infinity(),
        )))
    }

    /// A number, stored as an integer when it is one.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// let value = JsValue::rational(3.14);
    /// assert!(value.is_number());
    /// assert_eq!(value.as_number(), Some(3.14));
    ///
    /// // Can also represent special float values.
    /// let neg_zero = JsValue::rational(-0.0);
    /// assert!(neg_zero.is_number());
    /// ```
    #[inline]
    #[must_use]
    pub fn rational(rational: f64) -> Self {
        JsValue::from_repr(Repr::Primitive(Primitive(
            value::internal::JsValue::rational(rational),
        )))
    }

    /// The value's variant, to match on.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::{JsValue, value::JsVariant};
    ///
    /// let value = JsValue::new(42);
    /// match value.variant() {
    ///     JsVariant::Integer32(n) => assert_eq!(n, 42),
    ///     _ => unreachable!(),
    /// }
    ///
    /// let value = JsValue::undefined();
    /// assert!(matches!(value.variant(), JsVariant::Undefined));
    /// ```
    #[must_use]
    pub fn variant(&self) -> JsVariant {
        match &self.0 {
            Repr::Object(object) => JsVariant::Object(object.clone()),
            Repr::Primitive(primitive) => primitive.variant(),
        }
    }

    /// Whether the value is an object.
    #[inline]
    #[must_use]
    pub fn is_object(&self) -> bool {
        matches!(self.0, Repr::Object(_))
    }

    /// The object, if the value is one. Registers another root for it.
    #[inline]
    #[must_use]
    pub fn as_object(&self) -> Option<JsObject> {
        match &self.0 {
            Repr::Object(object) => Some(object.clone()),
            Repr::Primitive(_) => None,
        }
    }

    /// The object, if the value is one, keeping its root.
    #[inline]
    #[must_use]
    pub fn into_object(self) -> Option<JsObject> {
        match self.0 {
            Repr::Object(object) => Some(object),
            Repr::Primitive(_) => None,
        }
    }

    /// Whether the value is a callable object.
    #[inline]
    #[must_use]
    pub fn is_callable(&self) -> bool {
        matches!(&self.0, Repr::Object(object) if object.is_callable())
    }

    /// The object, if the value is callable.
    #[inline]
    #[must_use]
    pub fn as_callable(&self) -> Option<JsObject> {
        self.as_object().filter(JsObject::is_callable)
    }

    /// Whether the value is a constructor.
    ///
    /// ```
    /// # use boa_engine::{Context, JsResult, JsValue, Source};
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// assert!(context.eval(Source::from_bytes("(class {})"))?.is_constructor());
    /// assert!(!context.eval(Source::from_bytes("(() => {})"))?.is_constructor());
    /// assert!(!JsValue::new(42).is_constructor());
    /// # Ok(())
    /// # }
    /// ```
    #[inline]
    #[must_use]
    pub fn is_constructor(&self) -> bool {
        matches!(&self.0, Repr::Object(object) if object.is_constructor())
    }

    /// The object, if the value is a constructor.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::{Context, JsValue, Source};
    ///
    /// let mut context = Context::default();
    /// let class = context.eval(Source::from_bytes(b"(class {})")).unwrap();
    /// assert!(class.as_constructor().is_some());
    ///
    /// let number = JsValue::new(42);
    /// assert!(number.as_constructor().is_none());
    /// ```
    #[inline]
    #[must_use]
    pub fn as_constructor(&self) -> Option<JsObject> {
        self.as_object().filter(JsObject::is_constructor)
    }

    /// The function, if the value is callable. Registers another root.
    #[inline]
    #[must_use]
    pub fn as_function(&self) -> Option<JsFunction> {
        self.as_callable().and_then(JsFunction::from_object)
    }

    /// The promise, if the value is a promise object. Registers another root.
    #[must_use]
    pub fn as_promise(&self) -> Option<JsPromise> {
        if !self.is_promise() {
            return None;
        }
        JsPromise::from_object(self.as_object()?).ok()
    }

    /// The regular expression, if the value is a `RegExp` object. Registers
    /// another root.
    #[must_use]
    pub fn as_regexp(&self) -> Option<JsRegExp> {
        if !self.is_regexp() {
            return None;
        }
        JsRegExp::from_object(self.as_object()?).ok()
    }

    /// Whether the value is a promise object.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::{Context, JsValue, object::builtins::JsPromise};
    ///
    /// let context = &mut Context::default();
    /// let (promise, _) = JsPromise::new_pending(context);
    /// let js_value = JsValue::from(promise);
    /// assert!(js_value.is_promise());
    ///
    /// let number = JsValue::new(42);
    /// assert!(!number.is_promise());
    /// ```
    #[must_use]
    pub fn is_promise(&self) -> bool {
        self.with_raw(value::internal::JsValue::is_promise)
    }

    /// Whether the value is a regular expression object.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::{Context, JsValue, js_string, object::builtins::JsRegExp};
    ///
    /// let context = &mut Context::default();
    /// let regexp = JsRegExp::new(js_string!("abc"), js_string!("g"), context).unwrap();
    /// let js_value = JsValue::from(regexp);
    /// assert!(js_value.is_regexp());
    ///
    /// let string = JsValue::new(js_string!("abc"));
    /// assert!(!string.is_regexp());
    /// ```
    #[must_use]
    pub fn is_regexp(&self) -> bool {
        self.with_raw(value::internal::JsValue::is_regexp)
    }

    /// Whether the value is a symbol.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::{JsValue, JsSymbol};
    ///
    /// let sym = JsValue::new(JsSymbol::new(None).unwrap());
    /// assert!(sym.is_symbol());
    ///
    /// let string = JsValue::new(boa_engine::js_string!("hello"));
    /// assert!(!string.is_symbol());
    /// ```
    #[must_use]
    pub fn is_symbol(&self) -> bool {
        self.with_raw(value::internal::JsValue::is_symbol)
    }

    /// The symbol, if the value is one.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::{JsValue, JsSymbol};
    ///
    /// let sym = JsValue::new(JsSymbol::new(None).unwrap());
    /// assert!(sym.as_symbol().is_some());
    ///
    /// let number = JsValue::new(42);
    /// assert!(number.as_symbol().is_none());
    /// ```
    #[must_use]
    pub fn as_symbol(&self) -> Option<JsSymbol> {
        self.with_raw(value::internal::JsValue::as_symbol)
    }

    /// Whether the value is `undefined`.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// assert!(JsValue::undefined().is_undefined());
    /// assert!(!JsValue::null().is_undefined());
    /// assert!(!JsValue::new(0).is_undefined());
    /// ```
    #[must_use]
    pub fn is_undefined(&self) -> bool {
        self.with_raw(value::internal::JsValue::is_undefined)
    }

    /// Whether the value is `null`.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// assert!(JsValue::null().is_null());
    /// assert!(!JsValue::undefined().is_null());
    /// assert!(!JsValue::new(0).is_null());
    /// ```
    #[must_use]
    pub fn is_null(&self) -> bool {
        self.with_raw(value::internal::JsValue::is_null)
    }

    /// Whether the value is `null` or `undefined`.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// assert!(JsValue::null().is_null_or_undefined());
    /// assert!(JsValue::undefined().is_null_or_undefined());
    /// assert!(!JsValue::new(0).is_null_or_undefined());
    /// assert!(!JsValue::new(false).is_null_or_undefined());
    /// ```
    #[must_use]
    pub fn is_null_or_undefined(&self) -> bool {
        self.with_raw(value::internal::JsValue::is_null_or_undefined)
    }

    /// The number as an `i32`, if it is one exactly.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// // Integers are returned directly.
    /// assert_eq!(JsValue::new(42).as_i32(), Some(42));
    ///
    /// // Floats that are whole numbers also succeed.
    /// assert_eq!(JsValue::new(5.0).as_i32(), Some(5));
    ///
    /// // Non-integral floats return None.
    /// assert_eq!(JsValue::new(3.14).as_i32(), None);
    ///
    /// // Non-number types return None.
    /// assert_eq!(JsValue::new(true).as_i32(), None);
    /// ```
    #[must_use]
    pub fn as_i32(&self) -> Option<i32> {
        self.with_raw(value::internal::JsValue::as_i32)
    }

    /// Whether the value is a number.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// assert!(JsValue::new(42).is_number());
    /// assert!(JsValue::new(3.14).is_number());
    /// assert!(JsValue::nan().is_number());
    ///
    /// assert!(!JsValue::new(true).is_number());
    /// assert!(!JsValue::undefined().is_number());
    /// ```
    #[must_use]
    pub fn is_number(&self) -> bool {
        self.with_raw(value::internal::JsValue::is_number)
    }

    /// The number, if the value is one.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// assert_eq!(JsValue::new(42).as_number(), Some(42.0));
    /// assert_eq!(JsValue::new(3.14).as_number(), Some(3.14));
    ///
    /// // Non-number types return None.
    /// assert_eq!(JsValue::null().as_number(), None);
    /// assert_eq!(JsValue::new(true).as_number(), None);
    /// ```
    #[must_use]
    pub fn as_number(&self) -> Option<f64> {
        self.with_raw(value::internal::JsValue::as_number)
    }

    /// Whether the value is a string.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::{JsValue, js_string};
    ///
    /// let s = JsValue::new(js_string!("hello"));
    /// assert!(s.is_string());
    ///
    /// let number = JsValue::new(42);
    /// assert!(!number.is_string());
    /// ```
    #[must_use]
    pub fn is_string(&self) -> bool {
        self.with_raw(value::internal::JsValue::is_string)
    }

    /// The string, if the value is one.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::{JsValue, js_string};
    ///
    /// let s = JsValue::new(js_string!("hello"));
    /// assert_eq!(s.as_string().map(|s| s == js_string!("hello")), Some(true));
    ///
    /// let number = JsValue::new(42);
    /// assert!(number.as_string().is_none());
    /// ```
    #[must_use]
    pub fn as_string(&self) -> Option<JsString> {
        self.with_raw(value::internal::JsValue::as_string)
    }

    /// Whether the value is a boolean.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// assert!(JsValue::new(true).is_boolean());
    /// assert!(JsValue::new(false).is_boolean());
    ///
    /// assert!(!JsValue::new(1).is_boolean());
    /// assert!(!JsValue::null().is_boolean());
    /// ```
    #[must_use]
    pub fn is_boolean(&self) -> bool {
        self.with_raw(value::internal::JsValue::is_boolean)
    }

    /// The boolean, if the value is one.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// assert_eq!(JsValue::new(true).as_boolean(), Some(true));
    /// assert_eq!(JsValue::new(false).as_boolean(), Some(false));
    ///
    /// // Non-boolean types return None, even "truthy" or "falsy" ones.
    /// assert_eq!(JsValue::new(1).as_boolean(), None);
    /// assert_eq!(JsValue::new(0).as_boolean(), None);
    /// ```
    #[must_use]
    pub fn as_boolean(&self) -> Option<bool> {
        self.with_raw(value::internal::JsValue::as_boolean)
    }

    /// Whether the value is a `BigInt`.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::{JsValue, JsBigInt};
    ///
    /// let big = JsValue::new(JsBigInt::from(42));
    /// assert!(big.is_bigint());
    ///
    /// // Regular numbers are not bigints.
    /// let number = JsValue::new(42);
    /// assert!(!number.is_bigint());
    /// ```
    #[must_use]
    pub fn is_bigint(&self) -> bool {
        self.with_raw(value::internal::JsValue::is_bigint)
    }

    /// The `BigInt`, if the value is one.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::{JsValue, JsBigInt};
    ///
    /// let big = JsValue::new(JsBigInt::from(100));
    /// assert!(big.as_bigint().is_some());
    ///
    /// let number = JsValue::new(100);
    /// assert!(number.as_bigint().is_none());
    /// ```
    #[must_use]
    pub fn as_bigint(&self) -> Option<JsBigInt> {
        self.with_raw(value::internal::JsValue::as_bigint)
    }

    /// Abstract operation `ToBoolean`.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::{JsValue, js_string};
    ///
    /// // Numbers: 0 and NaN are false, everything else is true.
    /// assert!(!JsValue::new(0).to_boolean());
    /// assert!(!JsValue::nan().to_boolean());
    /// assert!(JsValue::new(1).to_boolean());
    /// assert!(JsValue::new(-1).to_boolean());
    ///
    /// // Strings: empty string is false, non-empty is true.
    /// assert!(!JsValue::new(js_string!("")).to_boolean());
    /// assert!(JsValue::new(js_string!("hello")).to_boolean());
    ///
    /// // null and undefined are always false.
    /// assert!(!JsValue::null().to_boolean());
    /// assert!(!JsValue::undefined().to_boolean());
    ///
    /// // Booleans pass through.
    /// assert!(JsValue::new(true).to_boolean());
    /// assert!(!JsValue::new(false).to_boolean());
    /// ```
    #[must_use]
    pub fn to_boolean(&self) -> bool {
        self.with_raw(value::internal::JsValue::to_boolean)
    }

    /// The `typeof` operator.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::{JsValue, js_string, JsSymbol};
    ///
    /// assert_eq!(JsValue::undefined().type_of(), "undefined");
    /// assert_eq!(JsValue::null().type_of(), "object");
    /// assert_eq!(JsValue::new(true).type_of(), "boolean");
    /// assert_eq!(JsValue::new(42).type_of(), "number");
    /// assert_eq!(JsValue::new(js_string!("hi")).type_of(), "string");
    /// assert_eq!(JsValue::new(JsSymbol::new(None).unwrap()).type_of(), "symbol");
    /// ```
    #[must_use]
    pub fn type_of(&self) -> &'static str {
        self.with_raw(value::internal::JsValue::type_of)
    }

    /// The `typeof` operator, as a `JsString`.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::{JsValue, js_string};
    ///
    /// assert_eq!(JsValue::new(42).js_type_of(), js_string!("number"));
    /// assert_eq!(JsValue::new(true).js_type_of(), js_string!("boolean"));
    /// assert_eq!(JsValue::undefined().js_type_of(), js_string!("undefined"));
    /// ```
    #[must_use]
    pub fn js_type_of(&self) -> JsString {
        self.with_raw(value::internal::JsValue::js_type_of)
    }

    /// The specification type of the value.
    #[must_use]
    pub fn get_type(&self) -> Type {
        self.with_raw(value::internal::JsValue::get_type)
    }

    /// Displays the value.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// let value = JsValue::new(3);
    ///
    /// println!("{}", value.display());
    /// ```
    ///
    /// The display borrows the rooted value, so formatting reads the object
    /// where it is now, and the display cannot outlive the root:
    ///
    /// ```compile_fail,E0505
    /// # use boa_engine::{Context, JsObject, JsValue, Rooted};
    /// let context = &mut Context::default();
    /// let value = JsValue::from(JsObject::with_null_proto(context));
    /// let display = value.display();
    /// drop(value);
    /// println!("{display}");
    /// ```
    #[inline]
    #[must_use]
    pub const fn display(&self) -> ValueDisplay<'_> {
        ValueDisplay {
            value: self,
            internals: false,
        }
    }

    /// Prints an object value, optionally with its internal slots.
    #[must_use]
    pub fn display_obj(&self, print_internals: bool) -> String {
        self.with_raw(|value| value.display_obj(print_internals))
    }

    /// `f(self)` unless the value is `undefined`.
    ///
    /// # Example
    ///
    /// ```
    /// use boa_engine::{Context, JsValue};
    ///
    /// let mut context = Context::default();
    ///
    /// let defined_value = JsValue::from(5);
    /// let undefined = JsValue::undefined();
    ///
    /// let defined_result = defined_value
    ///     .map(|v| v.add(&JsValue::from(5), &mut context))
    ///     .transpose()
    ///     .unwrap();
    /// let undefined_result = undefined
    ///     .map(|v| v.add(&JsValue::from(5), &mut context))
    ///     .transpose()
    ///     .unwrap();
    ///
    /// assert_eq!(defined_result, Some(JsValue::from(10u8)));
    /// assert_eq!(undefined_result, None);
    /// ```
    pub fn map<T, F: FnOnce(&Self) -> T>(&self, f: F) -> Option<T> {
        (!self.is_undefined()).then(|| f(self))
    }

    /// `f(self)`, or `default` if the value is `undefined`.
    ///
    /// # Example
    ///
    /// ```
    /// use boa_engine::{Context, JsValue};
    ///
    /// let mut context = Context::default();
    ///
    /// let defined_value = JsValue::from(5);
    /// let undefined = JsValue::undefined();
    ///
    /// let defined_result = defined_value
    ///     .map_or(Ok(JsValue::new(true)), |v| {
    ///         v.add(&JsValue::from(5), &mut context)
    ///     })
    ///     .unwrap();
    /// let undefined_result = undefined
    ///     .map_or(Ok(JsValue::new(true)), |v| {
    ///         v.add(&JsValue::from(5), &mut context)
    ///     })
    ///     .unwrap();
    ///
    /// assert_eq!(defined_result, JsValue::new(10));
    /// assert_eq!(undefined_result, JsValue::new(true));
    /// ```
    pub fn map_or<T, F: FnOnce(&Self) -> T>(&self, default: T, f: F) -> T {
        if self.is_undefined() {
            default
        } else {
            f(self)
        }
    }

    /// The strict equality operator (`===`).
    #[must_use]
    pub fn strict_equals(&self, other: &Self) -> bool {
        self.with_raw(|lhs| other.with_raw(|rhs| lhs.strict_equals(rhs)))
    }

    /// Abstract operation `SameValue`.
    #[must_use]
    pub fn same_value(x: &Self, y: &Self) -> bool {
        x.with_raw(|x| y.with_raw(|y| value::internal::JsValue::same_value(x, y)))
    }

    /// Abstract operation `SameValueZero`.
    #[must_use]
    pub fn same_value_zero(x: &Self, y: &Self) -> bool {
        x.with_raw(|x| y.with_raw(|y| value::internal::JsValue::same_value_zero(x, y)))
    }

    /// The unary `-` operator.
    pub fn neg(&self, context: &mut Context) -> JsResult<JsValue> {
        let raw = self.raw_in(context);
        Ok(raw.neg(context).root(context))
    }

    /// The logical not operator (`!`).
    pub fn not(&self) -> JsResult<bool> {
        Ok(self.with_raw(value::internal::JsValue::not))
    }

    /// Abstract operation `RequireObjectCoercible`.
    ///
    /// # Examples
    ///
    /// ```
    /// use boa_engine::JsValue;
    ///
    /// // Most values are object-coercible.
    /// assert!(JsValue::new(42).require_object_coercible().is_ok());
    /// assert!(JsValue::new(true).require_object_coercible().is_ok());
    ///
    /// // null and undefined are not.
    /// assert!(JsValue::null().require_object_coercible().is_err());
    /// assert!(JsValue::undefined().require_object_coercible().is_err());
    /// ```
    pub fn require_object_coercible(&self) -> JsResult<&Self> {
        self.with_raw(|value| value.require_object_coercible().map(|_| ()))
            .map(|()| self)
            .map_err(JsError::from_handle_free)
    }

    /// Converts the value to `T` with its `TryFromJs` impl.
    ///
    /// # Errors
    ///
    /// If the value does not convert.
    pub fn try_js_into<T: value::TryFromJs<JsValue>>(&self, context: &mut Context) -> JsResult<T> {
        T::try_from_js(self, context)
    }

    /// Converts a JSON value.
    ///
    /// # Example
    ///
    /// ```
    /// use boa_engine::{Context, JsValue};
    ///
    /// let data = r#"
    ///     {
    ///         "name": "John Doe",
    ///         "age": 43,
    ///         "phones": [
    ///             "+44 1234567",
    ///             "+44 2345678"
    ///         ]
    ///      }"#;
    ///
    /// let json: serde_json::Value = serde_json::from_str(data).unwrap();
    ///
    /// let mut context = Context::default();
    /// let value = JsValue::from_json(&json, &mut context).unwrap();
    /// #
    /// # assert_eq!(Some(json), value.to_json(&mut context).unwrap());
    /// ```
    pub fn from_json(json: &serde_json::Value, context: &mut Context) -> JsResult<Self> {
        let value = value::internal::JsValue::from_json(json, context);
        IntoRooted::into_rooted(value, context)
    }

    /// Abstract operation `OrdinaryHasInstance`.
    pub fn ordinary_has_instance(
        function: &Self,
        object: &Self,
        context: &mut Context,
    ) -> JsResult<bool> {
        let function = function.raw_in(context);
        let object = object.raw_in(context);
        value::internal::JsValue::ordinary_has_instance(&function, &object, context)
            .into_rooted(context)
    }

    forward! {
        context;
        /// Abstract operation `IsLessThan`.
        fn abstract_relation(other: &JsValue, left_first: bool) -> JsResult<AbstractRelation>
            => (&other, left_first);
        /// The `+` operator.
        fn add(other: &JsValue) -> JsResult<JsValue> => (&other);
        /// The `-` operator.
        fn sub(other: &JsValue) -> JsResult<JsValue> => (&other);
        /// The `*` operator.
        fn mul(other: &JsValue) -> JsResult<JsValue> => (&other);
        /// The `/` operator.
        fn div(other: &JsValue) -> JsResult<JsValue> => (&other);
        /// The `%` operator.
        fn rem(other: &JsValue) -> JsResult<JsValue> => (&other);
        /// The `**` operator.
        fn pow(other: &JsValue) -> JsResult<JsValue> => (&other);
        /// The `&` operator.
        fn bitand(other: &JsValue) -> JsResult<JsValue> => (&other);
        /// The `|` operator.
        fn bitor(other: &JsValue) -> JsResult<JsValue> => (&other);
        /// The `^` operator.
        fn bitxor(other: &JsValue) -> JsResult<JsValue> => (&other);
        /// The `<<` operator.
        fn shl(other: &JsValue) -> JsResult<JsValue> => (&other);
        /// The `>>` operator.
        fn shr(other: &JsValue) -> JsResult<JsValue> => (&other);
        /// The `>>>` operator.
        fn ushr(other: &JsValue) -> JsResult<JsValue> => (&other);
        /// Abstract operation `InstanceofOperator`.
        fn instance_of(target: &JsValue) -> JsResult<bool> => (&target);
        /// The `<` operator.
        fn lt(other: &JsValue) -> JsResult<bool> => (&other);
        /// The `<=` operator.
        fn le(other: &JsValue) -> JsResult<bool> => (&other);
        /// The `>` operator.
        fn gt(other: &JsValue) -> JsResult<bool> => (&other);
        /// The `>=` operator.
        fn ge(other: &JsValue) -> JsResult<bool> => (&other);
        /// Whether both values are equal, comparing object properties
        /// recursively.
        fn deep_strict_equals(other: &JsValue) -> JsResult<bool> => (&other);
    }

    /// Abstract operation `ToPrimitive`.
    pub fn to_primitive(
        &self,
        context: &mut Context,
        preferred_type: PreferredType,
    ) -> JsResult<JsValue> {
        let raw = self.raw_in(context);
        raw.to_primitive(context, preferred_type)
            .into_rooted(context)
    }

    forward! {
        context;
        /// Abstract operation `ToBigInt`.
        fn to_bigint() -> JsResult<JsBigInt> => ();
        /// Abstract operation `ToString`.
        fn to_string() -> JsResult<JsString> => ();
        /// Abstract operation `ToObject`.
        fn to_object() -> JsResult<JsObject> => ();
        /// Abstract operation `ToPropertyKey`.
        fn to_property_key() -> JsResult<PropertyKey> => ();
        /// Abstract operation `ToNumeric`.
        fn to_numeric() -> JsResult<Numeric> => ();
        /// Abstract operation `ToUint32`.
        fn to_u32() -> JsResult<u32> => ();
        /// Abstract operation `ToInt32`.
        fn to_i32() -> JsResult<i32> => ();
        /// Abstract operation `ToInt8`.
        fn to_int8() -> JsResult<i8> => ();
        /// Abstract operation `ToUint8`.
        fn to_uint8() -> JsResult<u8> => ();
        /// Abstract operation `ToUint8Clamp`.
        fn to_uint8_clamp() -> JsResult<u8> => ();
        /// Abstract operation `ToInt16`.
        fn to_int16() -> JsResult<i16> => ();
        /// Abstract operation `ToUint16`.
        fn to_uint16() -> JsResult<u16> => ();
        /// Abstract operation `ToBigInt64`.
        fn to_big_int64() -> JsResult<i64> => ();
        /// Abstract operation `ToBigUint64`.
        fn to_big_uint64() -> JsResult<u64> => ();
        /// Abstract operation `ToIndex`.
        fn to_index() -> JsResult<u64> => ();
        /// Abstract operation `ToLength`.
        fn to_length() -> JsResult<u64> => ();
        /// Abstract operation `ToIntegerOrInfinity`.
        fn to_integer_or_infinity() -> JsResult<IntegerOrInfinity>
            => ();
        /// Abstract operation `ToNumber`.
        fn to_number() -> JsResult<f64> => ();
        /// `ToNumber`, rounded to an `f16`.
        #[cfg(feature = "float16")]
        fn to_f16() -> JsResult<float16::f16> => ();
        /// `ToNumber`, rounded to an `f32`.
        fn to_f32() -> JsResult<f32> => ();
        /// `ToNumeric`, then a number from a `BigInt`.
        fn to_numeric_number() -> JsResult<f64> => ();
        /// The unary `-` operator.
        fn neg() -> JsResult<JsValue> => ();
        /// The loose equality operator (`==`).
        fn equals(other: &JsValue) -> JsResult<bool>
            => (&other);
        /// The loose inequality operator (`!=`).
        fn not_equals(other: &JsValue) -> JsResult<bool>
            => (&other);
        /// Converts the value to JSON.
        ///
        /// # Example
        ///
        /// ```
        /// use boa_engine::{Context, JsValue};
        ///
        /// let data = r#"
        ///     {
        ///         "name": "John Doe",
        ///         "age": 43,
        ///         "phones": [
        ///             "+44 1234567",
        ///             "+44 2345678"
        ///         ]
        ///      }"#;
        ///
        /// let json: serde_json::Value = serde_json::from_str(data).unwrap();
        ///
        /// let mut context = Context::default();
        /// let value = JsValue::from_json(&json, &mut context).unwrap();
        ///
        /// let back_to_json = value.to_json(&mut context).unwrap();
        /// #
        /// # assert_eq!(Some(json), back_to_json);
        /// ```
        fn to_json() -> JsResult<Option<serde_json::Value>> => ();
    }
}

impl Default for JsValue {
    fn default() -> Self {
        Self::undefined()
    }
}

impl PartialEq for JsValue {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Repr::Primitive(lhs), Repr::Primitive(rhs)) => lhs == rhs,
            (Repr::Object(lhs), Repr::Object(rhs)) => lhs == rhs,
            _ => false,
        }
    }
}

impl Eq for JsValue {}

impl Hash for JsValue {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match &self.0 {
            Repr::Primitive(value) => value.hash(state),
            Repr::Object(object) => object.hash(state),
        }
    }
}

impl fmt::Debug for JsValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.with_raw(|value| fmt::Debug::fmt(value, f))
    }
}

impl<T: NativeObject> From<JsObject<T>> for JsValue {
    #[inline]
    fn from(object: JsObject<T>) -> Self {
        JsValue::from_repr(Repr::Object(object.upcast()))
    }
}

impl From<JsStr<'_>> for JsValue {
    #[inline]
    fn from(value: JsStr<'_>) -> Self {
        JsValue::from_repr(Repr::Primitive(Primitive(value.into())))
    }
}

impl From<&PropertyKey> for JsValue {
    #[inline]
    fn from(value: &PropertyKey) -> Self {
        JsValue::from_repr(Repr::Primitive(Primitive(value.into())))
    }
}

macro_rules! from_primitive {
    ($($t:ty),* $(,)?) => {
        $(
            impl From<$t> for JsValue {
                #[inline]
                fn from(value: $t) -> Self {
                    JsValue::from_repr(Repr::Primitive(Primitive(value.into())))
                }
            }
        )*
    };
}

from_primitive!(
    (),
    bool,
    char,
    u8,
    i8,
    u16,
    i16,
    u32,
    i32,
    u64,
    i64,
    usize,
    isize,
    f32,
    f64,
    JsString,
    JsSymbol,
    JsBigInt,
    Numeric,
    PropertyKey,
);

impl fmt::Display for ValueDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.value
            .with_raw(|value| fmt::Display::fmt(&value.display().internals(self.internals), f))
    }
}

impl JsVariant {
    /// The `typeof` operator.
    #[must_use]
    pub fn type_of(&self) -> &'static str {
        JsValue::from(self.clone()).type_of()
    }

    /// The `typeof` operator, as a `JsString`.
    #[must_use]
    pub fn js_type_of(&self) -> JsString {
        JsValue::from(self.clone()).js_type_of()
    }
}

impl From<JsVariant> for JsValue {
    fn from(variant: JsVariant) -> Self {
        match variant {
            JsVariant::Null => Self::null(),
            JsVariant::Undefined => Self::undefined(),
            JsVariant::Boolean(b) => b.into(),
            JsVariant::String(s) => s.into(),
            JsVariant::Float64(f) => f.into(),
            JsVariant::Integer32(i) => i.into(),
            JsVariant::BigInt(b) => b.into(),
            JsVariant::Object(o) => o.into(),
            JsVariant::Symbol(s) => s.into(),
        }
    }
}
