use std::any::TypeId;

use crate::value::internal::JsValue;
use crate::{
    Context, HostDefined, JsString,
    class::Class,
    context::intrinsics::{internal::Intrinsics, internal::StandardConstructor},
    environments::DeclarativeEnvironment,
    error::{internal::JsNativeError, internal::JsResult},
    module::internal::Module,
    object::{internal::JsObject, shape::RootShape},
};
use boa_ast::scope::Scope;
use boa_engine::property::{Attribute, PropertyDescriptor, PropertyKey};
use boa_gc::{Finalize, Gc, GcRefCell, Trace, Write, field};
use rustc_hash::FxHashMap;

/// Representation of a Realm.
///
/// In the specification these are called Realm Records.
#[derive(Clone, Trace, Finalize)]
pub(crate) struct Realm {
    inner: Gc<'static, Inner>,
}

impl Eq for Realm {}

impl PartialEq for Realm {
    fn eq(&self, other: &Self) -> bool {
        Gc::ptr_eq(&self.inner, &other.inner)
    }
}

impl std::fmt::Debug for Realm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Realm")
            .field("intrinsics", &self.inner.intrinsics)
            .field("environment", &self.inner.environment)
            .field("global_object", &self.inner.global_object)
            .field("global_this", &self.inner.global_this)
            .finish()
    }
}

#[derive(Trace, Finalize)]
pub(crate) struct Inner {
    intrinsics: Intrinsics,

    /// The global declarative environment of this realm.
    environment: Gc<'static, DeclarativeEnvironment>,

    /// The global scope of this realm.
    /// This is directly related to the global declarative environment.
    // Safety: Nothing in `Scope` needs tracing.
    #[unsafe_ignore_trace]
    scope: Scope,

    global_object: JsObject,
    global_this: JsObject,
    template_map: GcRefCell<FxHashMap<u64, JsObject>>,
    loaded_modules: GcRefCell<FxHashMap<JsString, Module>>,
    host_classes: GcRefCell<FxHashMap<TypeId, StandardConstructor>>,

    host_defined: GcRefCell<HostDefined>,
}

impl Realm {
    /// Create a new [`Realm`].
    #[inline]
    pub(crate) fn create(
        root_shape: &RootShape,
        mc: &boa_gc::MutationContext<'static>,
    ) -> JsResult<Self> {
        let intrinsics = Intrinsics::uninit(root_shape, mc).ok_or_else(|| {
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
    #[inline]
    #[must_use]
    pub(crate) fn intrinsics(&self) -> &Intrinsics {
        &self.inner.intrinsics
    }

    /// Checks if this `Realm` has the class `C` registered into its class map.
    #[must_use]
    pub(crate) fn has_class<C: Class>(&self) -> bool {
        self.inner
            .host_classes
            .borrow()
            .contains_key(&TypeId::of::<C>())
    }

    /// Gets the constructor and prototype of the class `C` if it is registered in the class map.
    #[must_use]
    pub(crate) fn get_class<C: Class>(&self) -> Option<StandardConstructor> {
        self.inner
            .host_classes
            .borrow()
            .get(&TypeId::of::<C>())
            .cloned()
    }

    pub(crate) fn environment(&self) -> &Gc<'static, DeclarativeEnvironment> {
        &self.inner.environment
    }

    /// Returns the scope of this realm.
    #[must_use]
    pub(crate) fn scope(&self) -> &Scope {
        &self.inner.scope
    }

    pub(crate) fn global_object(&self) -> &JsObject {
        &self.inner.global_object
    }

    pub(crate) fn global_this(&self) -> &JsObject {
        &self.inner.global_this
    }

    pub(crate) fn write_loaded_modules(&self) -> &Write<GcRefCell<FxHashMap<JsString, Module>>> {
        field!(self.inner.write(), Inner, loaded_modules)
    }

    /// Resizes the number of bindings on the global environment.
    pub(crate) fn resize_global_env(&self) {
        let binding_number = self.scope().num_bindings();
        DeclarativeEnvironment::grow_global(*self.environment(), binding_number as usize);
    }

    pub(crate) fn push_template(&self, site: u64, template: JsObject) {
        field!(self.inner.write(), Inner, template_map)
            .borrow_mut()
            .insert(site, template);
    }

    pub(crate) fn lookup_template(&self, site: u64) -> Option<JsObject> {
        self.inner.template_map.borrow().get(&site).cloned()
    }

    /// Register a property on the global object of this realm.
    ///
    /// It will return an error if the property is already defined.
    pub(crate) fn register_property<K, V>(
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
        self.global_object().define_property_or_throw(
            key,
            PropertyDescriptor::builder()
                .value(value)
                .writable(attribute.writable())
                .enumerable(attribute.enumerable())
                .configurable(attribute.configurable()),
            context,
        )?;
        Ok(())
    }

    /// Register a class `C` in this realm.
    pub(crate) fn register_class<C: Class>(&self, spec: StandardConstructor) {
        field!(self.inner.write(), Inner, host_classes)
            .borrow_mut()
            .insert(TypeId::of::<C>(), spec);
    }

    /// Unregister a class `C` in this realm.
    #[must_use]
    pub(crate) fn unregister_class<C: Class>(&self) -> Option<StandardConstructor> {
        field!(self.inner.write(), Inner, host_classes)
            .borrow_mut()
            .remove(&TypeId::of::<C>())
    }

    pub(crate) fn addr(&self) -> *const () {
        let ptr: *const _ = &raw const *self.inner;
        ptr.cast()
    }

    pub(crate) const fn from_gc(inner: Gc<'static, Inner>) -> Self {
        Self { inner }
    }

    pub(crate) fn gc(&self) -> Gc<'static, Inner> {
        self.inner
    }

    /// # Safety
    ///
    /// The realm must stay alive and in place for `'a`.
    pub(crate) unsafe fn host_defined_unbounded<'a>(&self) -> &'a GcRefCell<HostDefined> {
        let inner: *const Inner = &raw const *self.inner;
        // SAFETY: the caller keeps the realm alive and unmoved for `'a`.
        unsafe { &(*inner).host_defined }
    }

    /// # Safety
    ///
    /// As [`host_defined_unbounded`](Self::host_defined_unbounded), and no
    /// collection runs for `'a`.
    pub(crate) unsafe fn write_host_defined_unbounded<'a>(
        &self,
    ) -> &'a Write<GcRefCell<HostDefined>> {
        let cell: *const Write<GcRefCell<HostDefined>> =
            field!(self.inner.write(), Inner, host_defined);
        // SAFETY: the caller keeps the realm alive and unmoved, and the
        // barrier valid, for `'a`.
        unsafe { &*cell }
    }
}
