//! Boa's implementation of ECMAScript's `Realm Records`
//!
//! Conceptually, a realm consists of a set of intrinsic objects, an ECMAScript global environment,
//! all of the ECMAScript code that is loaded within the scope of that global environment,
//! and other associated state and resources.
//!
//! A realm is represented in this implementation as a Realm struct with the fields specified from the spec.

pub(crate) mod internal;

pub(crate) use internal::*;

use crate::handles::{IntoRaw, IntoRooted, Ref, RefMut, record::RecordRoot};
use crate::{
    Context, HostDefined, JsNativeError, JsObject, JsResult, JsString,
    class::Class,
    context::{
        HostHooks,
        intrinsics::{Intrinsics, StandardConstructor},
    },
    environments::DeclarativeEnvironment,
    module::Module,
    object::shape::RootShape,
};
use boa_ast::scope::Scope;
use std::fmt;

/// Representation of a Realm.
///
/// In the specification these are called Realm Records.
#[derive(Clone)]
pub struct Realm(RecordRoot<internal::Realm>);

impl Eq for Realm {}

impl PartialEq for Realm {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Realm {
    pub(crate) fn reached_from<A>(
        anchor: &boa_gc::Root<'static, A>,
        realm: &internal::Realm,
    ) -> Self {
        Self(RecordRoot::reached_from(anchor, realm))
    }

    pub(crate) fn raw(&self) -> internal::Realm {
        self.0.raw()
    }

    pub(crate) fn raw_in(&self, context: &Context) -> internal::Realm {
        self.0.raw_in(context)
    }

    pub(super) fn anchor(&self) -> &boa_gc::Root<'static, Inner> {
        self.0.anchor()
    }

    /// Create a new [`Realm`].
    #[inline]
    pub fn create(hooks: &dyn HostHooks, root_shape: &RootShape) -> JsResult<Self> {
        let intrinsics = Intrinsics::uninit(root_shape).ok_or_else(|| {
            JsNativeError::typ().with_message("failed to create the realm intrinsics")
        })?;

        let global_object = JsObject::with_object_proto(mc, &intrinsics);
        let global_this = global_object.clone();
        let environment = mc.alloc(DeclarativeEnvironment::global());
        let scope = Scope::new_global();

        let realm = Self {
            inner: mc.alloc(Inner {
                intrinsics,
                environment,
                scope,
                global_object,
                global_this,
                template_map: GcRefCell::default(),
                loaded_modules: GcRefCell::default(),
                host_classes: GcRefCell::default(),
                host_defined: GcRefCell::default(),
            }),
        };

        realm.initialize(mc);

        Ok(realm)
    }

    /// Gets the intrinsics of this `Realm`.
    #[must_use]
    pub fn intrinsics(&self) -> Intrinsics {
        Intrinsics(self.clone())
    }

    /// Returns an immutable reference to the [`ECMAScript specification`][spec] defined
    /// [`\[\[\HostDefined]\]`][`HostDefined`] field of the [`Realm`].
    ///
    /// [spec]: https://tc39.es/ecma262/#table-realm-record-fields
    ///
    /// # Panics
    ///
    /// Panics if [`HostDefined`] field is mutably borrowed.
    #[must_use]
    #[track_caller]
    pub fn host_defined(&self) -> Ref<'_, HostDefined> {
        let pin = self.0.pin();
        // SAFETY: the root keeps the realm alive while `self` is, and the pin
        // keeps it in place while the guard is alive.
        let cell = unsafe { self.raw().host_defined_unbounded() };
        Ref::new(cell.borrow(), pin)
    }

    /// Returns a mutable reference to [`ECMAScript specification`][spec] defined
    /// [`\[\[\HostDefined]\]`][`HostDefined`] field of the [`Realm`].
    ///
    /// [spec]: https://tc39.es/ecma262/#table-realm-record-fields
    ///
    /// # Panics
    ///
    /// Panics if [`HostDefined`] field is borrowed.
    #[must_use]
    #[track_caller]
    pub fn host_defined_mut(&self) -> RefMut<'_, HostDefined> {
        let pin = self.0.pin();
        // SAFETY: as in `host_defined`. A collection while the guard is
        // alive panics, so the barrier holds for the guard's life.
        let cell = unsafe { self.raw().write_host_defined_unbounded() };
        RefMut::new(cell.borrow_mut(), pin)
    }

    /// Checks if this `Realm` has the class `C` registered into its class map.
    #[must_use]
    pub fn has_class<C: crate::class::Class>(&self) -> bool {
        self.raw().has_class::<C>()
    }

    /// Gets the constructor and prototype of the class `C` if it is registered in the class map.
    #[must_use]
    pub fn get_class<C: crate::class::Class>(&self) -> Option<StandardConstructor> {
        self.raw()
            .get_class::<C>()
            .map(|class| StandardConstructor::reached_from(self.0.anchor(), &class))
    }

    /// Returns the scope of this realm.
    #[must_use]
    pub fn scope(&self) -> Scope {
        self.raw().scope().clone()
    }

    /// Register a property on the global object of this realm.
    ///
    /// It will return an error if the property is already defined.
    pub fn register_property<K, V>(
        &self,
        key: K,
        value: V,
        attribute: Attribute,
        context: &mut Context,
    ) -> JsResult<()>
    where
        K: Into<PropertyKey>,
        V: Into<JsValue>,
    {
        let key: PropertyKey = key.into();
        let value: JsValue = value.into();
        let value = value.into_raw_owned(context);
        self.raw_in(context)
            .register_property(key, value, attribute, context)
            .into_rooted(context)
    }

    /// Register a class `C` in this realm.
    pub fn register_class<C: crate::class::Class>(
        &self,
        class: StandardConstructor,
        context: &Context,
    ) {
        self.raw_in(context)
            .register_class::<C>(class.into_raw_owned(context));
    }

    /// Unregister a class `C` in this realm.
    #[must_use]
    pub fn unregister_class<C: crate::class::Class>(&self) -> Option<StandardConstructor> {
        self.raw()
            .unregister_class::<C>()
            .map(|class| StandardConstructor::reached_from(self.0.anchor(), &class))
    }
}

impl IntoRaw for Realm {
    type Raw = internal::Realm;

    fn into_raw(&self, context: &Context) -> internal::Realm {
        self.raw_in(context)
    }
}

impl std::hash::Hash for Realm {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl fmt::Debug for Realm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl IntoRooted for internal::Realm {
    type Rooted = Realm;

    #[inline]
    fn into_rooted(self, context: &Context) -> Realm {
        self.root(context)
    }
}

impl internal::Realm {
    #[must_use]
    pub(crate) fn root(&self, context: &Context) -> Realm {
        Realm(RecordRoot::new(self, context))
    }
}
