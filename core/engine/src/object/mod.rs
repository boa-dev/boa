//! Boa's representation of a JavaScript object and builtin object wrappers
//!
//! For the builtin object wrappers, please see [`object::builtins`][builtins] for implementors.

use datatypes::ObjectData;
pub use jsobject::RecursionLimiter;
pub use operations::IntegrityLevel;
pub use property_map::IndexedStorageKind;
pub use property_map::*;
use thin_vec::ThinVec;

use self::{internal_methods::ORDINARY_INTERNAL_METHODS, shape::Shape};
use crate::{
    Context, JsString, JsSymbol,
    builtins::{OrdinaryObject, function::ConstructorKind},
    context::intrinsics::internal::StandardConstructor,
    js_string,
    native_function::{NativeFunction, NativeFunctionObject},
    property::{Attribute, CompletePropertyDescriptor, PropertyKey},
    realm::Realm,
    string::StaticJsStrings,
    value::internal::JsValue,
};

use crate::handles::{IntoRooted, PropertyDescriptor};
use boa_gc::{Finalize, Trace};
use std::{
    any::{Any, TypeId},
    fmt::Debug,
};

#[cfg(test)]
mod tests;

pub(crate) mod internal_methods;

pub mod builtins;
mod datatypes;
mod jsobject;
mod operations;
mod property_map;
mod weak;

pub mod shape;

pub(crate) use builtins::internal::*;

pub use datatypes::JsData;
pub use jsobject::*;
pub use weak::WeakJsObject;
pub(crate) mod internal {
    pub(crate) use super::jsobject::JsObject;
}

#[doc(inline)]
pub use crate::handles::{JsObject, Ref, RefMut};

/// The internal storage of an object's property values.
///
/// The [`shape::Shape`] contains the property names and attributes.
pub(crate) type ObjectStorage = Vec<JsValue>;

/// Const `constructor`, usually set on prototypes as a key to point to their respective constructor object.
pub const CONSTRUCTOR: JsString = js_string!("constructor");

/// Const `prototype`, usually set on constructors as a key to point to their respective prototype object.
pub const PROTOTYPE: JsString = js_string!("prototype");

/// A type alias for an object prototype.
///
/// A `None` values means that the prototype is the `null` value.
pub type JsPrototype<O = JsObject> = Option<O>;

/// This trait allows Rust types to be passed around as objects.
///
/// This is automatically implemented when a type implements `Any`, `Trace`, and `JsData`.
pub trait NativeObject: Any + Trace + JsData {
    /// Convert the Rust type which implements `NativeObject` to a `&dyn Any`.
    fn as_any(&self) -> &dyn Any;

    /// Convert the Rust type which implements `NativeObject` to a `&mut dyn Any`.
    fn as_mut_any(&mut self) -> &mut dyn Any;

    /// Gets the type name of the value.
    fn type_name_of_value(&self) -> &'static str;
}

// TODO: Use super trait casting in Rust 1.75
impl<T: Any + Trace + JsData> NativeObject for T {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_mut_any(&mut self) -> &mut dyn Any {
        self
    }

    fn type_name_of_value(&self) -> &'static str {
        T::type_name()
    }
}

// The collector's `Box<T>` impl covers sized `T` only, since
// `needs_finalize` must name the boxed type; a boxed native object needs
// its own. `needs_finalize` keeps the conservative default: the concrete
// type is unknown here.
//
// SAFETY: forwards every operation to the boxed value.
unsafe impl Trace for Box<dyn NativeObject> {
    #[inline]
    fn trace(&self, tracer: &mut boa_gc::Tracer<'_>) {
        tracer.trace_child(&**self);
    }

    #[inline]
    fn is_relocatable(&self) -> bool {
        true
    }

    #[inline]
    fn relocate(&mut self, relocator: &mut boa_gc::Relocator<'_>) {
        relocator.relocate_child(&mut **self);
    }

    #[inline]
    fn run_finalizer(&self) {
        (**self).run_finalizer();
    }
}

// TODO: Use super trait casting in Rust 1.75
impl dyn NativeObject {
    /// Returns `true` if the inner type is the same as `T`.
    #[inline]
    pub fn is<T: NativeObject>(&self) -> bool {
        // Get `TypeId` of the type this function is instantiated with.
        let t = TypeId::of::<T>();

        // Get `TypeId` of the type in the trait object (`self`).
        let concrete = self.type_id();

        // Compare both `TypeId`s on equality.
        t == concrete
    }

    /// Returns some reference to the inner value if it is of type `T`, or
    /// `None` if it isn't.
    #[inline]
    pub fn downcast_ref<T: NativeObject>(&self) -> Option<&T> {
        if self.is::<T>() {
            // SAFETY: just checked whether we are pointing to the correct type, and we can rely on
            // that check for memory safety because we have implemented NativeObject for all types; no other
            // impls can exist as they would conflict with our impl.
            unsafe { Some(self.downcast_ref_unchecked()) }
        } else {
            None
        }
    }

    /// Returns some mutable reference to the inner value if it is of type `T`, or
    /// `None` if it isn't.
    #[inline]
    pub fn downcast_mut<T: NativeObject>(&mut self) -> Option<&mut T> {
        if self.is::<T>() {
            // SAFETY: Already checked if inner type is T, so this is safe.
            unsafe { Some(self.downcast_mut_unchecked()) }
        } else {
            None
        }
    }

    /// Returns a reference to the inner value as type `dyn T`.
    ///
    /// # Safety
    ///
    /// The contained value must be of type `T`. Calling this method
    /// with the incorrect type is *undefined behavior*.
    #[inline]
    pub unsafe fn downcast_ref_unchecked<T: NativeObject>(&self) -> &T {
        debug_assert!(self.is::<T>());
        let ptr: *const dyn NativeObject = self;
        // SAFETY: caller guarantees that T is the correct type
        unsafe { &*ptr.cast::<T>() }
    }

    /// Returns a mutable reference to the inner value as type `dyn T`.
    ///
    /// # Safety
    ///
    /// The contained value must be of type `T`. Calling this method
    /// with the incorrect type is *undefined behavior*.
    #[inline]
    pub unsafe fn downcast_mut_unchecked<T: NativeObject>(&mut self) -> &mut T {
        debug_assert!(self.is::<T>());
        // SAFETY: caller guarantees that T is the correct type
        let ptr: *mut dyn NativeObject = self;
        unsafe { &mut *ptr.cast::<T>() }
    }
}

/// The internal representation of a JavaScript object.
#[derive(Debug, Finalize, Trace)]
// SAFETY: This does not implement drop, so this is safe.
#[boa_gc(unsafe_no_drop)]
// SAFETY: This type must use `#[repr(C)]` to prevent the compiler from reordering fields,
//         as it is used for casting between types.
#[repr(C)]
pub struct Object<T: ?Sized> {
    /// The collection of properties contained in the object
    pub(crate) properties: PropertyMap,
    /// Whether it can have new properties added to it.
    pub(crate) extensible: bool,
    /// The `[[PrivateElements]]` internal slot.
    private_elements: ThinVec<(PrivateName, PrivateElement)>,
    /// The inner object data
    data: ObjectData<T>,
}

impl<T: Default> Object<T> {
    pub(crate) fn empty_in(mc: &boa_gc::MutationContext<'static>) -> Self {
        Self {
            properties: PropertyMap::empty_in(mc),
            extensible: true,
            private_elements: ThinVec::new(),
            data: ObjectData::default(),
        }
    }
}

/// A Private Name.
#[derive(Clone, Debug, PartialEq, Eq, Trace, Finalize)]
pub struct PrivateName {
    /// The `[[Description]]` internal slot of the private name.
    description: JsString,

    /// The unique identifier of the private name.
    id: usize,
}

impl PrivateName {
    /// Create a new private name.
    pub(crate) const fn new(description: JsString, id: usize) -> Self {
        Self { description, id }
    }
}

/// The representation of private object elements.
#[derive(Clone, Debug, Trace, Finalize)]
pub enum PrivateElement {
    /// A private field.
    Field(JsValue),

    /// A private method.
    Method(internal::JsObject),

    /// A private element accessor.
    Accessor {
        /// A getter function.
        getter: Option<internal::JsObject>,

        /// A setter function.
        setter: Option<internal::JsObject>,
    },
}

impl<T: ?Sized> Object<T> {
    /// Returns the shape of the object.
    #[must_use]
    pub const fn shape(&self) -> &Shape {
        self.properties.shape()
    }

    /// Returns the data of the object.
    #[inline]
    #[must_use]
    pub fn data(&self) -> &T {
        self.data.as_ref()
    }

    /// Returns the data of the object.
    #[inline]
    #[must_use]
    pub fn data_mut(&mut self) -> &mut T {
        self.data.as_mut()
    }

    /// Gets the prototype instance of this object.
    #[inline]
    #[must_use]
    pub(crate) fn prototype(&self) -> JsPrototype<internal::JsObject> {
        self.properties.shape.prototype()
    }

    /// Sets the prototype instance of the object.
    ///
    /// [More information][spec]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-invariants-of-the-essential-internal-methods
    #[track_caller]
    pub(crate) fn set_prototype<O: Into<JsPrototype<internal::JsObject>>>(
        &mut self,
        mc: &boa_gc::MutationContext<'static>,
        prototype: O,
    ) -> bool {
        let prototype = prototype.into();
        if self.extensible {
            self.properties.change_prototype(mc, prototype);
            true
        } else {
            // If target is non-extensible, [[SetPrototypeOf]] must return false
            // unless V is the SameValue as the target's observed [[GetPrototypeOf]] value.
            self.prototype() == prototype
        }
    }

    /// How the object stores its indexed properties.
    #[inline]
    #[must_use]
    pub fn indexed_storage_kind(&self) -> IndexedStorageKind {
        self.properties.index_properties().kind()
    }

    /// Returns the properties of the object.
    #[inline]
    #[must_use]
    pub const fn properties(&self) -> &PropertyMap {
        &self.properties
    }

    #[inline]
    pub(crate) fn properties_mut(&mut self) -> &mut PropertyMap {
        &mut self.properties
    }

    /// Inserts a field in the object `properties` without checking if it's writable.
    ///
    /// If a field was already in the object with the same name, then `true` is returned
    /// otherwise, `false` is returned.
    pub(crate) fn insert<K, P>(
        &mut self,
        mc: &boa_gc::MutationContext<'static>,
        key: K,
        property: P,
    ) -> bool
    where
        K: Into<PropertyKey>,
        P: Into<CompletePropertyDescriptor>,
    {
        self.properties.insert(mc, &key.into(), property.into())
    }

    /// Helper function for property removal without checking if it's configurable.
    ///
    /// Returns `true` if the property was removed, `false` otherwise.
    #[inline]
    pub(crate) fn remove(
        &mut self,
        mc: &boa_gc::MutationContext<'static>,
        key: &PropertyKey,
    ) -> bool {
        self.properties.remove(mc, key)
    }

    /// Append a private element to an object.
    pub(crate) fn append_private_element(&mut self, name: PrivateName, element: PrivateElement) {
        if let PrivateElement::Accessor { getter, setter } = &element {
            for (key, value) in &mut self.private_elements {
                if name == *key
                    && let PrivateElement::Accessor {
                        getter: existing_getter,
                        setter: existing_setter,
                    } = value
                {
                    if existing_getter.is_none() {
                        existing_getter.clone_from(getter);
                    }
                    if existing_setter.is_none() {
                        existing_setter.clone_from(setter);
                    }
                    return;
                }
            }
        }

        self.private_elements.push((name, element));
    }
}

/// The functions binding.
///
/// Specifies what is the name of the function object (`name` property),
/// and the binding name of the function object which can be different
/// from the function name.
///
/// The only way to construct this is with the `From` trait.
///
/// There are two implementations:
///  - From a single type `T` which implements `Into<FunctionBinding>` which sets the binding
///    name and the function name to the same value.
///  - From a tuple `(B: Into<PropertyKey>, N: Into<JsString>)`, where the `B` is the binding name
///    and the `N` is the function name.
#[derive(Debug, Clone)]
pub struct FunctionBinding {
    pub(crate) binding: PropertyKey,
    pub(crate) name: JsString,
}

impl From<JsString> for FunctionBinding {
    #[inline]
    fn from(name: JsString) -> Self {
        Self {
            binding: name.clone().into(),
            name,
        }
    }
}

impl From<JsSymbol> for FunctionBinding {
    #[inline]
    fn from(binding: JsSymbol) -> Self {
        Self {
            name: binding.fn_name(),
            binding: binding.into(),
        }
    }
}

impl<B, N> From<(B, N)> for FunctionBinding
where
    B: Into<PropertyKey>,
    N: Into<JsString>,
{
    fn from((binding, name): (B, N)) -> Self {
        Self {
            binding: binding.into(),
            name: name.into(),
        }
    }
}

/// Builder for creating native function objects
#[derive(Debug, Clone)]
pub struct FunctionObjectBuilder {
    realm: crate::Realm,
    function: NativeFunction,
    constructor: Option<ConstructorKind>,
    name: JsString,
    length: usize,
}

impl FunctionObjectBuilder {
    /// Create a new `FunctionBuilder` for creating a native function.
    #[inline]
    #[must_use]
    pub fn new(realm: &crate::Realm, function: NativeFunction) -> Self {
        Self {
            realm: realm.clone(),
            function,
            constructor: None,
            name: js_string!(),
            length: 0,
        }
    }

    pub(crate) fn internal_new(
        realm: &crate::realm::internal::Realm,
        context: &Context,
        function: NativeFunction,
    ) -> Self {
        Self::new(&realm.root(context), function)
    }

    /// Specify the name property of object function object.
    ///
    /// The default is `""` (empty string).
    #[must_use]
    pub fn name<N: Into<JsString>>(mut self, name: N) -> Self {
        self.name = name.into();
        self
    }

    /// Specify the length property of object function object.
    ///
    /// How many arguments this function takes.
    ///
    /// The default is `0`.
    #[inline]
    #[must_use]
    pub const fn length(mut self, length: usize) -> Self {
        self.length = length;
        self
    }

    /// Specify whether the object function object can be called with `new` keyword.
    ///
    /// The default is `false`.
    #[must_use]
    pub const fn constructor(mut self, yes: bool) -> Self {
        self.constructor = if yes {
            Some(ConstructorKind::Base)
        } else {
            None
        };
        self
    }

    /// Build the function object.
    #[must_use]
    pub fn build(self, context: &Context) -> crate::JsFunction {
        self.internal_build(context).into_rooted(context)
    }

    pub(crate) fn internal_build(self, context: &Context) -> JsFunction {
        let realm = self.realm.raw_in(context);
        let object = realm.intrinsics().templates().function().create(
            context.mc(),
            NativeFunctionObject {
                f: self.function.raw_in(context),
                name: self.name.clone(),
                constructor: self.constructor,
                realm: Some(realm.clone()),
            },
            [self.length.into(), self.name.into()].into(),
        );

        JsFunction::from_object_unchecked(object)
    }
}

/// Builder for creating objects with properties.
///
/// # Examples
///
/// ```
/// # use boa_engine::{
/// #     Context,
/// #     JsValue,
/// #     NativeFunction,
/// #     object::ObjectInitializer,
/// #     property::Attribute,
/// #     js_string,
/// # };
/// let mut context = Context::default();
/// let object = ObjectInitializer::new(&mut context)
///     .property(js_string!("hello"), js_string!("world"), Attribute::all())
///     .property(1, 1, Attribute::all())
///     .function(
///         NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::undefined())),
///         js_string!("func"),
///         0,
///     )
///     .build();
/// ```
///
/// The equivalent in JavaScript would be:
/// ```text
/// let object = {
///     hello: "world",
///     "1": 1,
///     func: function() {}
/// }
/// ```
#[derive(Debug)]
pub struct ObjectInitializer<'ctx> {
    context: &'ctx mut Context,
    object: JsObject,
}

impl<'ctx> ObjectInitializer<'ctx> {
    /// Create a new `ObjectBuilder`.
    #[inline]
    pub fn new(context: &'ctx mut Context) -> Self {
        let object = JsObject::with_object_proto(context);
        Self { context, object }
    }

    /// Create a new `ObjectBuilder` with custom [`NativeObject`] data.
    pub fn with_native_data<T: NativeObject>(data: T, context: &'ctx mut Context) -> Self {
        let prototype = context
            .internal_intrinsics()
            .constructors()
            .object()
            .prototype()
            .root(context);
        Self::with_native_data_and_proto(data, prototype, context)
    }

    /// Create a new `ObjectBuilder` with custom [`NativeObject`] data and custom prototype.
    pub fn with_native_data_and_proto<T: NativeObject>(
        data: T,
        prototype: JsObject,
        context: &'ctx mut Context,
    ) -> Self {
        let object = JsObject::<_>::new(context, prototype, data).upcast();
        Self { context, object }
    }

    fn insert<K: Into<PropertyKey>>(&self, key: K, property: CompletePropertyDescriptor) {
        self.object
            .raw_in(self.context)
            .borrow_mut()
            .insert(self.context.mc(), key, property);
    }

    /// Add a function to the object.
    pub fn function<B: Into<FunctionBinding>>(
        &mut self,
        function: NativeFunction,
        binding: B,
        length: usize,
    ) -> &mut Self {
        let binding = binding.into();
        let function = FunctionObjectBuilder::internal_new(
            self.context.internal_realm(),
            self.context,
            function,
        )
        .name(binding.name)
        .length(length)
        .internal_build(self.context);
        self.insert(
            binding.binding,
            CompletePropertyDescriptor::Data {
                value: function.into(),
                writable: true,
                enumerable: false,
                configurable: true,
            },
        );
        self
    }

    /// Add a property to the object.
    pub fn property<K, V>(&mut self, key: K, value: V, attribute: Attribute) -> &mut Self
    where
        K: Into<PropertyKey>,
        V: Into<crate::JsValue>,
    {
        let value = value.into().raw_in(self.context);
        self.insert(
            key,
            CompletePropertyDescriptor::Data {
                value,
                writable: attribute.writable(),
                enumerable: attribute.enumerable(),
                configurable: attribute.configurable(),
            },
        );
        self
    }

    /// Add new accessor property to the object.
    ///
    /// # Panics
    ///
    /// If both getter or setter are [`None`].
    pub fn accessor<K: Into<PropertyKey>>(
        &mut self,
        key: K,
        get: Option<crate::JsFunction>,
        set: Option<crate::JsFunction>,
        attribute: Attribute,
    ) -> &mut Self {
        let pair = accessor_pair(get, set).map(|function| function.raw_in(self.context));
        self.insert(key, pair.descriptor(attribute));
        self
    }

    /// Build the object.
    #[inline]
    pub fn build(&mut self) -> JsObject {
        self.object.clone()
    }

    #[cfg(feature = "intl")]
    pub(crate) fn internal_property<K, V>(
        &mut self,
        key: K,
        value: V,
        attribute: Attribute,
    ) -> &mut Self
    where
        K: Into<PropertyKey>,
        V: Into<JsValue>,
    {
        self.insert(
            key,
            CompletePropertyDescriptor::Data {
                value: value.into(),
                writable: attribute.writable(),
                enumerable: attribute.enumerable(),
                configurable: attribute.configurable(),
            },
        );
        self
    }

    #[cfg(feature = "intl")]
    pub(crate) fn internal_build(&mut self) -> internal::JsObject {
        self.object.raw_in(self.context)
    }

    /// Gets the context used to create the object.
    #[inline]
    pub fn context(&mut self) -> &mut Context {
        self.context
    }
}

/// Builder for creating constructors objects, like `Array`.
#[derive(Debug)]
pub struct ConstructorBuilder<'ctx> {
    context: &'ctx mut Context,
    function: NativeFunction,
    members: Members,
    name: Option<String>,
    length: usize,
    callable: bool,
    constructor: bool,
    has_prototype_property: bool,
    inherit: ProtoChoice<JsObject>,
    custom_prototype: ProtoChoice<JsObject>,
}

impl<'ctx> ConstructorBuilder<'ctx> {
    /// Create a new `ConstructorBuilder`.
    pub fn new(context: &'ctx mut Context, function: NativeFunction) -> Self {
        Self {
            context,
            function,
            members: Members::default(),
            name: None,
            length: 0,
            callable: true,
            constructor: true,
            has_prototype_property: true,
            inherit: ProtoChoice::Default,
            custom_prototype: ProtoChoice::Default,
        }
    }

    /// Add new method to the constructors prototype.
    pub fn method<B: Into<FunctionBinding>>(
        &mut self,
        function: NativeFunction,
        binding: B,
        length: usize,
    ) -> &mut Self {
        self.members
            .method(Placement::Prototype, function, binding, length);
        self
    }

    /// Add new static method to the constructors object itself.
    pub fn static_method<B: Into<FunctionBinding>>(
        &mut self,
        function: NativeFunction,
        binding: B,
        length: usize,
    ) -> &mut Self {
        self.members
            .method(Placement::Constructor, function, binding, length);
        self
    }

    /// Add new data property to the constructor's prototype.
    pub fn property<K, V>(&mut self, key: K, value: V, attribute: Attribute) -> &mut Self
    where
        K: Into<PropertyKey>,
        V: Into<crate::JsValue>,
    {
        self.members
            .property(Placement::Prototype, key, value, attribute);
        self
    }

    /// Add new static data property to the constructor object itself.
    pub fn static_property<K, V>(&mut self, key: K, value: V, attribute: Attribute) -> &mut Self
    where
        K: Into<PropertyKey>,
        V: Into<crate::JsValue>,
    {
        self.members
            .property(Placement::Constructor, key, value, attribute);
        self
    }

    /// Add new accessor property to the constructor's prototype.
    pub fn accessor<K: Into<PropertyKey>>(
        &mut self,
        key: K,
        get: Option<crate::JsFunction>,
        set: Option<crate::JsFunction>,
        attribute: Attribute,
    ) -> &mut Self {
        self.members.accessor(
            Placement::Prototype,
            key,
            accessor_pair(get, set),
            attribute,
        );
        self
    }

    /// Add new static accessor property to the constructor object itself.
    pub fn static_accessor<K: Into<PropertyKey>>(
        &mut self,
        key: K,
        get: Option<crate::JsFunction>,
        set: Option<crate::JsFunction>,
        attribute: Attribute,
    ) -> &mut Self {
        self.members.accessor(
            Placement::Constructor,
            key,
            accessor_pair(get, set),
            attribute,
        );
        self
    }

    /// Add new property to the constructor's prototype.
    pub fn property_descriptor<K, P>(&mut self, key: K, property: P) -> &mut Self
    where
        K: Into<PropertyKey>,
        P: Into<PropertyDescriptor>,
    {
        self.members.descriptor(Placement::Prototype, key, property);
        self
    }

    /// Add new static property to the constructor object itself.
    pub fn static_property_descriptor<K, P>(&mut self, key: K, property: P) -> &mut Self
    where
        K: Into<PropertyKey>,
        P: Into<PropertyDescriptor>,
    {
        self.members
            .descriptor(Placement::Constructor, key, property);
        self
    }

    /// Specify how many arguments the constructor function takes.
    ///
    /// Default is `0`.
    pub const fn length(&mut self, length: usize) -> &mut Self {
        self.length = length;
        self
    }

    /// Specify the name of the constructor function.
    ///
    /// Default is `"[object]"`
    pub fn name<N: AsRef<str>>(&mut self, name: N) -> &mut Self {
        self.name = Some(name.as_ref().to_owned());
        self
    }

    /// Specify whether the constructor function can be called.
    ///
    /// Default is `true`
    pub const fn callable(&mut self, callable: bool) -> &mut Self {
        self.callable = callable;
        self
    }

    /// Specify whether the constructor function can be called with `new` keyword.
    ///
    /// Default is `true`
    pub const fn constructor(&mut self, constructor: bool) -> &mut Self {
        self.constructor = constructor;
        self
    }

    /// Specify the parent prototype which objects created by this constructor
    /// inherit from.
    ///
    /// Default is `Object.prototype`
    pub fn inherit<O: Into<Option<JsObject>>>(&mut self, prototype: O) -> &mut Self {
        let prototype: Option<JsObject> = prototype.into();
        self.inherit = prototype.into();
        self
    }

    /// Specify the `[[Prototype]]` internal field of this constructor.
    ///
    /// Default is `Function.prototype`
    pub fn custom_prototype<O: Into<Option<JsObject>>>(&mut self, prototype: O) -> &mut Self {
        let prototype: Option<JsObject> = prototype.into();
        self.custom_prototype = prototype.into();
        self
    }

    /// Specify whether the constructor function has a 'prototype' property.
    ///
    /// Default is `true`
    pub const fn has_prototype_property(&mut self, has_prototype_property: bool) -> &mut Self {
        self.has_prototype_property = has_prototype_property;
        self
    }

    /// Return the current context.
    pub fn context(&mut self) -> &mut Context {
        self.context
    }

    /// Build the constructor function object.
    #[must_use]
    pub fn build(self) -> crate::StandardConstructor {
        let (standard, context) = self.assemble();
        standard.into_rooted(context)
    }

    pub(crate) fn internal_build(self) -> StandardConstructor {
        self.assemble().0
    }

    /// Creates the constructor and its prototype, applying the members at
    /// once so that no collection runs while they are unrooted.
    fn assemble(self) -> (StandardConstructor, &'ctx mut Context) {
        let Self {
            context,
            function,
            members,
            name,
            length,
            callable,
            constructor,
            has_prototype_property,
            inherit,
            custom_prototype,
        } = self;
        let inherit = inherit.map(|prototype| prototype.raw_in(context));
        let custom_prototype = custom_prototype.map(|prototype| prototype.raw_in(context));
        let function = function.raw_in(context);

        let mut builder = ConstructorAssembly::new(context, function);
        builder
            .length(length)
            .callable(callable)
            .constructor(constructor)
            .has_prototype_property(has_prototype_property);
        if let Some(name) = name {
            builder.name(name);
        }
        builder.inherit(inherit).custom_prototype(custom_prototype);
        members.apply(&mut builder);
        builder.build()
    }
}

#[track_caller]
fn accessor_pair(
    get: Option<crate::JsFunction>,
    set: Option<crate::JsFunction>,
) -> AccessorPair<crate::JsFunction> {
    AccessorPair::new(get, set).expect("an accessor needs a getter or a setter")
}

#[derive(Debug)]
enum Member {
    Method {
        function: NativeFunction,
        binding: FunctionBinding,
        length: usize,
    },
    Property {
        key: PropertyKey,
        value: crate::JsValue,
        attribute: Attribute,
    },
    Accessor {
        key: PropertyKey,
        pair: AccessorPair<crate::JsFunction>,
        attribute: Attribute,
    },
    Descriptor {
        key: PropertyKey,
        descriptor: PropertyDescriptor,
    },
}

/// Members recorded by a rooted builder, each with the object it goes on.
///
/// The unrooted builders keep their objects off the heap until `build`, so
/// the rooted builders hand them everything at once, when no collection can
/// run in between.
#[derive(Debug, Default)]
struct Members(Vec<(Placement, Member)>);

impl Members {
    fn method<B: Into<FunctionBinding>>(
        &mut self,
        placement: Placement,
        function: NativeFunction,
        binding: B,
        length: usize,
    ) {
        let binding = binding.into();
        self.0.push((
            placement,
            Member::Method {
                function,
                binding,
                length,
            },
        ));
    }

    fn property<K: Into<PropertyKey>, V: Into<crate::JsValue>>(
        &mut self,
        placement: Placement,
        key: K,
        value: V,
        attribute: Attribute,
    ) {
        self.0.push((
            placement,
            Member::Property {
                key: key.into(),
                value: value.into(),
                attribute,
            },
        ));
    }

    fn accessor<K: Into<PropertyKey>>(
        &mut self,
        placement: Placement,
        key: K,
        pair: AccessorPair<crate::JsFunction>,
        attribute: Attribute,
    ) {
        self.0.push((
            placement,
            Member::Accessor {
                key: key.into(),
                pair,
                attribute,
            },
        ));
    }

    fn descriptor<K: Into<PropertyKey>, P: Into<PropertyDescriptor>>(
        &mut self,
        placement: Placement,
        key: K,
        descriptor: P,
    ) {
        self.0.push((
            placement,
            Member::Descriptor {
                key: key.into(),
                descriptor: descriptor.into(),
            },
        ));
    }

    fn apply(self, builder: &mut ConstructorAssembly<'_>) {
        for (placement, member) in self.0 {
            match member {
                Member::Method {
                    function,
                    binding,
                    length,
                } => {
                    let function = function.raw_in(builder.context());
                    builder.method(placement, function, binding, length);
                }
                Member::Property {
                    key,
                    value,
                    attribute,
                } => {
                    let value = value.raw_in(builder.context());
                    builder.property(placement, key, value, attribute);
                }
                Member::Accessor {
                    key,
                    pair,
                    attribute,
                } => {
                    let pair = pair.map(|function| function.raw_in(builder.context()));
                    builder.accessor(placement, key, pair, attribute);
                }
                Member::Descriptor { key, descriptor } => {
                    let descriptor = descriptor
                        .raw_in(builder.context())
                        .complete_property_descriptor();
                    builder.property_descriptor(placement, key, descriptor);
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum AccessorPair<F> {
    Get(F),
    Set(F),
    Both { get: F, set: F },
}

impl<F> AccessorPair<F> {
    pub(crate) fn new(get: Option<F>, set: Option<F>) -> Option<Self> {
        match (get, set) {
            (Some(get), Some(set)) => Some(Self::Both { get, set }),
            (Some(get), None) => Some(Self::Get(get)),
            (None, Some(set)) => Some(Self::Set(set)),
            (None, None) => None,
        }
    }

    pub(crate) fn map<G>(self, mut f: impl FnMut(F) -> G) -> AccessorPair<G> {
        match self {
            Self::Get(get) => AccessorPair::Get(f(get)),
            Self::Set(set) => AccessorPair::Set(f(set)),
            Self::Both { get, set } => AccessorPair::Both {
                get: f(get),
                set: f(set),
            },
        }
    }
}

impl AccessorPair<JsFunction> {
    pub(crate) fn descriptor(self, attribute: Attribute) -> CompletePropertyDescriptor {
        let (get, set) = match self {
            Self::Get(get) => (Some(get), None),
            Self::Set(set) => (None, Some(set)),
            Self::Both { get, set } => (Some(get), Some(set)),
        };
        CompletePropertyDescriptor::Accessor {
            get,
            set,
            enumerable: attribute.enumerable(),
            configurable: attribute.configurable(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Placement {
    Prototype,
    Constructor,
}

#[derive(Debug, Clone)]
pub(crate) enum ProtoChoice<O> {
    Default,
    /// `null`.
    Null,
    Object(O),
}

impl<O> From<Option<O>> for ProtoChoice<O> {
    fn from(prototype: Option<O>) -> Self {
        prototype.map_or(Self::Null, Self::Object)
    }
}

impl<O> ProtoChoice<O> {
    pub(crate) fn map<P>(self, f: impl FnOnce(O) -> P) -> ProtoChoice<P> {
        match self {
            Self::Default => ProtoChoice::Default,
            Self::Null => ProtoChoice::Null,
            Self::Object(object) => ProtoChoice::Object(f(object)),
        }
    }

    pub(crate) fn or_default(self, default: impl FnOnce() -> O) -> Option<O> {
        match self {
            Self::Default => Some(default()),
            Self::Null => None,
            Self::Object(object) => Some(object),
        }
    }
}

/// The objects of a constructor and its prototype, like `Array`, while
/// [`ConstructorBuilder`] fills them in.
///
/// They live off the heap until [`build`](Self::build), so the builder makes
/// one only once it has every member, and no collection runs while it lives.
#[derive(Debug)]
pub(crate) struct ConstructorAssembly<'ctx> {
    context: &'ctx mut Context,
    function: NativeFunction,
    constructor_object: Object<OrdinaryObject>,
    has_prototype_property: bool,
    prototype: Object<OrdinaryObject>,
    name: JsString,
    length: usize,
    callable: bool,
    kind: Option<ConstructorKind>,
    inherit: ProtoChoice<internal::JsObject>,
    custom_prototype: ProtoChoice<internal::JsObject>,
}

impl<'ctx> ConstructorAssembly<'ctx> {
    /// Create a new `ConstructorBuilder`.
    #[inline]
    pub(crate) fn new(
        context: &'ctx mut Context,
        function: NativeFunction,
    ) -> ConstructorAssembly<'ctx> {
        let mc = *context.mc();
        Self {
            context,
            function,
            constructor_object: Object {
                data: ObjectData::new(OrdinaryObject),
                properties: PropertyMap::empty_in(&mc),
                extensible: true,
                private_elements: ThinVec::new(),
            },
            prototype: Object {
                data: ObjectData::new(OrdinaryObject),
                properties: PropertyMap::empty_in(&mc),
                extensible: true,
                private_elements: ThinVec::new(),
            },
            length: 0,
            name: js_string!(),
            callable: true,
            kind: Some(ConstructorKind::Base),
            inherit: ProtoChoice::Default,
            custom_prototype: ProtoChoice::Default,
            has_prototype_property: true,
        }
    }

    fn insert<K: Into<PropertyKey>>(
        &mut self,
        placement: Placement,
        key: K,
        property: CompletePropertyDescriptor,
    ) -> &mut Self {
        let target = match placement {
            Placement::Prototype => &mut self.prototype,
            Placement::Constructor => &mut self.constructor_object,
        };
        target.insert(self.context.mc(), key, property);
        self
    }

    pub(crate) fn method<B>(
        &mut self,
        placement: Placement,
        function: NativeFunction,
        binding: B,
        length: usize,
    ) -> &mut Self
    where
        B: Into<FunctionBinding>,
    {
        let binding = binding.into();
        let function = FunctionObjectBuilder::internal_new(
            self.context.internal_realm(),
            self.context,
            function,
        )
        .name(binding.name)
        .length(length)
        .internal_build(self.context);

        self.insert(
            placement,
            binding.binding,
            CompletePropertyDescriptor::Data {
                value: function.into(),
                writable: true,
                enumerable: false,
                configurable: true,
            },
        )
    }

    pub(crate) fn property<K, V>(
        &mut self,
        placement: Placement,
        key: K,
        value: V,
        attribute: Attribute,
    ) -> &mut Self
    where
        K: Into<PropertyKey>,
        V: Into<JsValue>,
    {
        let property = CompletePropertyDescriptor::Data {
            value: value.into(),
            writable: attribute.writable(),
            enumerable: attribute.enumerable(),
            configurable: attribute.configurable(),
        };
        self.insert(placement, key, property)
    }

    /// Add new static data property to the constructor object itself.
    pub fn static_property<K, V>(&mut self, key: K, value: V, attribute: Attribute) -> &mut Self
    where
        K: Into<PropertyKey>,
        V: Into<JsValue>,
    {
        self.constructor_object.insert(
            key,
            CompletePropertyDescriptor::Data {
                value: value.into(),
                writable: attribute.writable(),
                enumerable: attribute.enumerable(),
                configurable: attribute.configurable(),
            },
        );
        self
    }

    /// Add new accessor property to the constructor's prototype.
    pub fn accessor<K>(
        &mut self,
        placement: Placement,
        key: K,
        pair: AccessorPair<JsFunction>,
        attribute: Attribute,
    ) -> &mut Self
    where
        K: Into<PropertyKey>,
    {
        self.insert(placement, key, pair.descriptor(attribute))
    }

    pub(crate) fn property_descriptor<K, P>(
        &mut self,
        placement: Placement,
        key: K,
        property: P,
    ) -> &mut Self
    where
        K: Into<PropertyKey>,
    {
        self.constructor_object.insert(
            key,
            CompletePropertyDescriptor::Accessor {
                get,
                set,
                enumerable: attribute.enumerable(),
                configurable: attribute.configurable(),
            },
        );
        self
    }

    /// Add new property to the constructor's prototype.
    pub fn property_descriptor<K, P>(&mut self, key: K, property: P) -> &mut Self
    where
        K: Into<PropertyKey>,
        P: Into<CompletePropertyDescriptor>,
    {
        self.insert(placement, key, property.into())
    }

    /// Specify how many arguments the constructor function takes.
    ///
    /// Default is `0`.
    #[inline]
    pub fn length(&mut self, length: usize) -> &mut Self {
        self.length = length;
        self
    }

    /// Specify the name of the constructor function.
    ///
    /// Default is `"[object]"`
    pub fn name<N>(&mut self, name: N) -> &mut Self
    where
        N: AsRef<str>,
    {
        self.name = name.as_ref().into();
        self
    }

    /// Specify whether the constructor function can be called.
    ///
    /// Default is `true`
    #[inline]
    pub fn callable(&mut self, callable: bool) -> &mut Self {
        self.callable = callable;
        self
    }

    /// Specify whether the constructor function can be called with `new` keyword.
    ///
    /// Default is `true`
    #[inline]
    pub fn constructor(&mut self, constructor: bool) -> &mut Self {
        self.kind = constructor.then_some(ConstructorKind::Base);
        self
    }

    /// Specify the parent prototype which objects created by this constructor
    /// inherit from.
    ///
    /// Default is `Object.prototype`
    pub(crate) fn inherit(&mut self, prototype: ProtoChoice<internal::JsObject>) -> &mut Self {
        self.inherit = prototype;
        self
    }

    /// Specify the `[[Prototype]]` internal field of this constructor.
    ///
    /// Default is `Function.prototype`
    pub(crate) fn custom_prototype(
        &mut self,
        prototype: ProtoChoice<internal::JsObject>,
    ) -> &mut Self {
        self.custom_prototype = prototype;
        self
    }

    /// Specify whether the constructor function has a 'prototype' property.
    ///
    /// Default is `true`
    #[inline]
    pub fn has_prototype_property(&mut self, has_prototype_property: bool) -> &mut Self {
        self.has_prototype_property = has_prototype_property;
        self
    }

    /// Return the current context.
    #[inline]
    pub fn context(&mut self) -> &mut Context {
        self.context
    }

    /// Build the constructor function object.
    #[must_use]
    pub(crate) fn build(mut self) -> (StandardConstructor, &'ctx mut Context) {
        let length = CompletePropertyDescriptor::Data {
            value: self.length.into(),
            writable: false,
            enumerable: false,
            configurable: true,
        };
        let name = CompletePropertyDescriptor::Data {
            value: self.name.clone().into(),
            writable: false,
            enumerable: false,
            configurable: true,
        };

        let prototype = {
            let proto = self.inherit.or_default(|| {
                self.context
                    .internal_intrinsics()
                    .constructors()
                    .object()
                    .prototype()
            });
            self.prototype.set_prototype(self.context.mc(), proto);

            internal::JsObject::from_object_and_vtable(
                self.context.mc(),
                self.prototype,
                &ORDINARY_INTERNAL_METHODS,
            )
        };

        let constructor = {
            let data = NativeFunctionObject {
                f: self.function,
                name: self.name.clone(),
                constructor: self.kind,
                realm: Some(self.context.internal_realm().clone()),
            };
            let internal_methods = data.internal_methods();
            let mut constructor = Object {
                properties: self.constructor_object.properties,
                extensible: self.constructor_object.extensible,
                private_elements: self.constructor_object.private_elements,
                data: ObjectData::new(data),
            };

            constructor.insert(self.context.mc(), StaticJsStrings::LENGTH, length);
            constructor.insert(self.context.mc(), js_string!("name"), name);

            let proto = self.custom_prototype.or_default(|| {
                self.context
                    .internal_intrinsics()
                    .constructors()
                    .function()
                    .prototype()
            });
            constructor.set_prototype(self.context.mc(), proto);

            if self.has_prototype_property {
                constructor.insert(
                    self.context.mc(),
                    PROTOTYPE,
                    CompletePropertyDescriptor::Data {
                        value: prototype.clone().into(),
                        writable: false,
                        enumerable: false,
                        configurable: false,
                    },
                );
            }

            internal::JsObject::from_object_and_vtable(
                self.context.mc(),
                constructor,
                internal_methods,
            )
        };

        {
            let mut prototype = prototype.borrow_mut();
            prototype.insert(
                self.context.mc(),
                CONSTRUCTOR,
                CompletePropertyDescriptor::Data {
                    value: constructor.clone().into(),
                    writable: true,
                    enumerable: false,
                    configurable: true,
                },
            );
        }

        (
            StandardConstructor::new(JsFunction::from_object_unchecked(constructor), prototype),
            self.context,
        )
    }
}
