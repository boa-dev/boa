//! Traits and structs for implementing native classes.
//!
//! Native classes are implemented through the [`Class`][class-trait] trait.
//!
//! # Examples
//!
//! ```
//! # use boa_engine::{
//! #    NativeFunction,
//! #    property::Attribute,
//! #    class::{Class, ClassBuilder},
//! #    Context, JsResult, JsValue,
//! #    JsArgs, Source, JsObject, js_str, js_string,
//! #    JsNativeError, JsData,
//! # };
//! # use boa_gc::{Finalize, Trace};
//! #
//! // Can also be a struct containing `Trace` types.
//! #[derive(Debug, Trace, Finalize, JsData)]
//! enum Animal {
//!     Cat,
//!     Dog,
//!     Other,
//! }
//!
//! impl Class for Animal {
//!     // we set the binding name of this function to be `"Animal"`.
//!     const NAME: &'static str = "Animal";
//!
//!     // We set the length to `2` since we accept 2 arguments in the constructor.
//!     const LENGTH: usize = 2;
//!
//!     // This is what is called when we do `new Animal()` to construct the inner data of the class.
//!     // `_new_target` is the target of the `new` invocation, in this case the `Animal` constructor
//!     // object.
//!     fn data_constructor(_new_target: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<Self> {
//!         // This is equivalent to `String(arg)`.
//!         let kind = args.get_or_undefined(0).to_string(context)?;
//!
//!         let animal = match kind.to_std_string_escaped().as_str() {
//!             "cat" => Self::Cat,
//!             "dog" => Self::Dog,
//!             _ => Self::Other,
//!         };
//!
//!         Ok(animal)
//!     }
//!
//!     // This is also called on instance construction, but it receives the object wrapping the
//!     // native data as its `instance` argument.
//!     fn object_constructor(
//!         instance: &JsObject<Self>,
//!         args: &[JsValue],
//!         context: &mut Context,
//!     ) -> JsResult<()> {
//!         let age = args.get_or_undefined(1).to_number(context)?;
//!
//!         // Roughly equivalent to `this.age = Number(age)`.
//!         instance.clone().upcast().set(js_string!("age"), age, true, context)?;
//!
//!         Ok(())
//!     }
//!
//!     /// This is where the class object is initialized.
//!     fn init(class: &mut ClassBuilder) -> JsResult<()> {
//!         class.method(
//!             js_string!("speak"),
//!             0,
//!             NativeFunction::from_fn_ptr(|this, _args, _ctx| {
//!                 if let Some(object) = this.as_object() {
//!                     if let Some(animal) = object.downcast_ref::<Animal>() {
//!                         return Ok(match &*animal {
//!                             Self::Cat => js_string!("meow"),
//!                             Self::Dog => js_string!("woof"),
//!                             Self::Other => js_string!(r"¯\_(ツ)_/¯"),
//!                         }.into());
//!                     }
//!                 }
//!                 Err(JsNativeError::typ().with_message("invalid this for class method").into())
//!             }),
//!         );
//!         Ok(())
//!     }
//! }
//!
//! fn main() {
//!     let mut context = Context::default();
//!
//!     context.register_global_class::<Animal>().unwrap();
//!
//!     let result = context.eval(Source::from_bytes(r#"
//!         let pet = new Animal("dog", 3);
//!
//!         `My pet is ${pet.age} years old. Right, buddy? - ${pet.speak()}!`
//!     "#)).unwrap();
//!
//!     assert_eq!(
//!         result.as_string().unwrap(),
//!         js_str!("My pet is 3 years old. Right, buddy? - woof!")
//!     );
//! }
//! ```
//!
//! [class-trait]: ./trait.Class.html

use crate::handles::{IntoRooted, NativeFunction, PropertyDescriptor, root_args};
use crate::object::ConstructorBuilder;
use crate::{
    Context,
    error::internal::{JsNativeError, JsResult},
    object::{PROTOTYPE, internal::JsObject},
    value::internal::JsValue,
};
use crate::{
    object::{FunctionBinding, NativeObject},
    property::{Attribute, PropertyKey},
};

/// A native class over rooted handles.
///
/// A handle in the class's data must be a [`Traced`](super::Traced):
/// rooted handles are not `Trace`.
///
/// ```
/// # use boa_engine::{
/// #     Context, Finalize, JsArgs, JsData, JsResult, JsValue, NativeFunction, Source,
/// #     Trace, Traced,
/// #     class::{Class, ClassBuilder},
/// #     js_string,
/// # };
/// #[derive(Trace, Finalize, JsData)]
/// struct Labelled {
///     label: Traced<JsValue>,
/// }
///
/// impl Class for Labelled {
///     const NAME: &'static str = "Labelled";
///     const LENGTH: usize = 1;
///
///     fn data_constructor(
///         _: &JsValue,
///         args: &[JsValue],
///         context: &mut Context,
///     ) -> JsResult<Self> {
///         Ok(Self { label: Traced::new(args.get_or_undefined(0), context) })
///     }
///
///     fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
///         class.method(
///             js_string!("label"),
///             0,
///             NativeFunction::from_fn_ptr(|this, _, context| {
///                 let object = this.as_object().expect("an instance");
///                 let data = object.downcast_ref::<Labelled>().expect("a Labelled");
///                 Ok(data.label.root(context))
///             }),
///         );
///         Ok(())
///     }
/// }
///
/// # fn main() -> JsResult<()> {
/// let context = &mut Context::default();
/// context.register_global_class::<Labelled>()?;
/// let label = context.eval(Source::from_bytes("new Labelled('x').label()"))?;
/// assert_eq!(label, js_string!("x").into());
/// # Ok(())
/// # }
/// ```
pub trait Class: NativeObject + Sized {
    /// The binding name of this class.
    const NAME: &'static str;
    /// The amount of arguments this class' constructor takes. Default is `0`.
    const LENGTH: usize = 0;
    /// The property attributes of this class' constructor in the global object.
    /// Default is `writable`, `enumerable`, `configurable`.
    const ATTRIBUTES: Attribute = Attribute::all();

    /// Initializes the properties and methods of this class.
    fn init(class: &mut ClassBuilder<'_>) -> crate::JsResult<()>;

    /// Creates the internal data for an instance of this class.
    fn data_constructor(
        new_target: &crate::JsValue,
        args: &[crate::JsValue],
        context: &mut Context,
    ) -> crate::JsResult<Self>;

    /// Initializes the properties of the constructed object for an instance of this class.
    ///
    /// Useful to initialize additional properties for the constructed object that aren't
    /// stored inside the native data.
    #[allow(unused_variables)] // Saves work when IDEs autocomplete trait impls.
    fn object_constructor(
        instance: &crate::JsObject<Self>,
        args: &[crate::JsValue],
        context: &mut Context,
    ) -> crate::JsResult<()> {
        Ok(())
    }

    /// Creates a new [`JsObject`](crate::JsObject) with its internal data set to the result of calling
    /// [`Class::data_constructor`] and [`Class::object_constructor`].
    ///
    /// # Errors
    ///
    /// - Throws an error if `new_target` is undefined.
    /// - Throws an error if this class is not registered in `new_target`'s realm.
    ///   See [`Context::register_global_class`].
    ///
    /// <div class="warning">
    /// Overriding this method could be useful for certain usages, but incorrectly implementing this
    /// could lead to weird errors like missing inherited methods or incorrect internal data.
    /// </div>
    fn construct(
        new_target: &crate::JsValue,
        args: &[crate::JsValue],
        context: &mut Context,
    ) -> crate::JsResult<crate::JsObject> {
        let raw_target = new_target.raw_in(context);
        check_new_target::<Self>(&raw_target).into_rooted(context)?;
        let prototype = class_prototype::<Self>(&raw_target, context).into_rooted(context)?;
        let data = Self::data_constructor(new_target, args, context)?;
        let object = crate::JsObject::<_>::new(context, prototype, data);
        Self::object_constructor(&object, args, context)?;

        Ok(object.upcast())
    }

    /// Constructs an instance of this class from its inner native data.
    ///
    /// Note that the default implementation won't call [`Class::data_constructor`], but it will
    /// call [`Class::object_constructor`] with no arguments.
    ///
    /// # Errors
    /// - Throws an error if this class is not registered in the context's realm. See
    ///   [`Context::register_global_class`].
    ///
    /// <div class="warning">
    /// Overriding this method could be useful for certain usages, but incorrectly implementing this
    /// could lead to weird errors like missing inherited methods or incorrect internal data.
    /// </div>
    fn from_data(data: Self, context: &mut Context) -> crate::JsResult<crate::JsObject> {
        let prototype = global_class_prototype::<Self>(context).into_rooted(context)?;
        let object = crate::JsObject::<_>::new(context, prototype, data);
        Self::object_constructor(&object, &[], context)?;

        Ok(object.upcast())
    }
}
/// Adds methods and properties to a [`Class`].
///
/// Members are held rooted until the class is built, so
/// [`context`](Self::context) may run anything, collections included.
#[derive(Debug)]
pub struct ClassBuilder<'ctx> {
    builder: ConstructorBuilder<'ctx>,
}

impl<'ctx> ClassBuilder<'ctx> {
    /// Create a new `ClassBuilder` from a [`Class`] type.
    ///
    /// # Examples
    ///
    /// ```
    /// # use boa_engine::{
    /// #     Context, Finalize, JsData, JsResult, JsValue, NativeFunction, Trace,
    /// #     class::{Class, ClassBuilder},
    /// #     js_string,
    /// # };
    /// #[derive(Trace, Finalize, JsData)]
    /// struct Point;
    ///
    /// impl Class for Point {
    ///     const NAME: &'static str = "Point";
    ///
    ///     fn init(_: &mut ClassBuilder<'_>) -> JsResult<()> {
    ///         Ok(())
    ///     }
    ///
    ///     fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
    ///         Ok(Self)
    ///     }
    /// }
    ///
    /// # fn main() -> JsResult<()> {
    /// let context = &mut Context::default();
    /// let mut class = ClassBuilder::new::<Point>(context);
    /// class.method(
    ///     js_string!("x"),
    ///     0,
    ///     NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::from(3))),
    /// );
    /// let point = class.build();
    ///
    /// let x = point.prototype().get(js_string!("x"), context)?;
    /// assert!(x.is_callable());
    /// assert!(!context.has_global_class::<Point>());
    /// # Ok(())
    /// # }
    /// ```
    pub fn new<T: Class>(context: &'ctx mut Context) -> Self {
        let mut builder = ConstructorBuilder::new(
            context,
            NativeFunction::internal_from_fn_ptr(|this, args, context| {
                internal_construct_class::<T>(this, args, context).map(JsValue::from)
            }),
        );
        builder.name(T::NAME).length(T::LENGTH);
        Self { builder }
    }

    /// Create the [`StandardConstructor`](crate::context::intrinsics::StandardConstructor) from this class builder.
    #[must_use]
    pub fn build(self) -> crate::StandardConstructor {
        self.builder.build()
    }

    pub(crate) fn internal_build(
        self,
    ) -> crate::context::intrinsics::internal::StandardConstructor {
        self.builder.internal_build()
    }

    /// Add a method to the class.
    ///
    /// It is added to `prototype`.
    pub fn method<N: Into<FunctionBinding>>(
        &mut self,
        name: N,
        length: usize,
        function: NativeFunction,
    ) -> &mut Self {
        self.builder.method(function, name, length);
        self
    }

    /// Add a static method to the class.
    ///
    /// It is added to class object itself.
    pub fn static_method<N: Into<FunctionBinding>>(
        &mut self,
        name: N,
        length: usize,
        function: NativeFunction,
    ) -> &mut Self {
        self.builder.static_method(function, name, length);
        self
    }

    /// Add a data property to the class, with the specified attribute.
    ///
    /// It is added to `prototype`.
    pub fn property<K, V>(&mut self, key: K, value: V, attribute: Attribute) -> &mut Self
    where
        K: Into<PropertyKey>,
        V: Into<crate::JsValue>,
    {
        self.builder.property(key, value, attribute);
        self
    }

    /// Add a static data property to the class, with the specified attribute.
    ///
    /// It is added to class object itself.
    pub fn static_property<K, V>(&mut self, key: K, value: V, attribute: Attribute) -> &mut Self
    where
        K: Into<PropertyKey>,
        V: Into<crate::JsValue>,
    {
        self.builder.static_property(key, value, attribute);
        self
    }

    /// Add an accessor property to the class, with the specified attribute.
    ///
    /// It is added to `prototype`.
    pub fn accessor<K: Into<PropertyKey>>(
        &mut self,
        key: K,
        get: Option<crate::JsFunction>,
        set: Option<crate::JsFunction>,
        attribute: Attribute,
    ) -> &mut Self {
        self.builder.accessor(key, get, set, attribute);
        self
    }

    /// Add a static accessor property to the class, with the specified attribute.
    ///
    /// It is added to class object itself.
    pub fn static_accessor<K: Into<PropertyKey>>(
        &mut self,
        key: K,
        get: Option<crate::JsFunction>,
        set: Option<crate::JsFunction>,
        attribute: Attribute,
    ) -> &mut Self {
        self.builder.static_accessor(key, get, set, attribute);
        self
    }

    /// Add a property descriptor to the class, with the specified attribute.
    ///
    /// It is added to `prototype`.
    pub fn property_descriptor<K, P>(&mut self, key: K, property: P) -> &mut Self
    where
        K: Into<PropertyKey>,
        P: Into<PropertyDescriptor>,
    {
        self.builder.property_descriptor(key, property);
        self
    }

    /// Add a static property descriptor to the class, with the specified attribute.
    ///
    /// It is added to class object itself.
    pub fn static_property_descriptor<K, P>(&mut self, key: K, property: P) -> &mut Self
    where
        K: Into<PropertyKey>,
        P: Into<PropertyDescriptor>,
    {
        self.builder.static_property_descriptor(key, property);
        self
    }

    /// Return the current context.
    #[inline]
    pub fn context(&mut self) -> &mut Context {
        self.builder.context()
    }
}
pub(crate) fn internal_init_class<C: Class>(class: &mut ClassBuilder<'_>) -> JsResult<()> {
    let heap = class.context().heap_id();
    let result = C::init(class);
    class.context().assert_returned(heap);
    result.map_err(|err| err.raw_in(class.context()))
}
fn internal_construct_class<C: Class>(
    new_target: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsObject> {
    let new_target = new_target.root(context);
    let args = root_args(args, context);
    context
        .lend(|context| C::construct(&new_target, &args, context))
        .map(|object| object.raw_in(context))
        .map_err(|err| err.raw_in(context))
}

pub(crate) fn check_new_target<C: Class>(new_target: &JsValue) -> JsResult<()> {
    if new_target.is_undefined() {
        return Err(JsNativeError::typ()
            .with_message(format!(
                "cannot call constructor of native class `{}` without new",
                C::NAME
            ))
            .into());
    }
    Ok(())
}

pub(crate) fn class_prototype<C: Class>(
    new_target: &JsValue,
    context: &mut Context,
) -> JsResult<JsObject> {
    let realm = if let Some(constructor) = new_target.as_object() {
        if let Some(proto) = constructor.get(PROTOTYPE, context)?.as_object() {
            return Ok(proto.clone());
        }
        constructor.get_function_realm(context)?
    } else {
        context.internal_realm().clone()
    };
    realm
        .get_class::<C>()
        .map(|class| class.prototype())
        .ok_or_else(|| unregistered::<C>())
}

pub(crate) fn global_class_prototype<C: Class>(context: &Context) -> JsResult<JsObject> {
    context
        .internal_get_global_class::<C>()
        .map(|class| class.prototype())
        .ok_or_else(|| unregistered::<C>())
}

fn unregistered<C: Class>() -> crate::error::internal::JsError {
    JsNativeError::typ()
        .with_message(format!(
            "could not find native class `{}` in the map of registered classes",
            C::NAME
        ))
        .into()
}
