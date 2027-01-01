use super::IntoRooted;

use crate::{
    Context, JsObject, JsResult, JsValue,
    property::{PropertyDescriptor, PropertyKey},
    value,
};

impl PropertyDescriptor<value::internal::JsValue> {
    #[must_use]
    pub(crate) fn root(&self, context: &Context) -> PropertyDescriptor {
        self.map_values(|value| value.root(context))
    }
}

impl PropertyDescriptor {
    /// Valid until the next collection. Panics if a value belongs to another context.
    pub(crate) fn raw_in(&self, context: &Context) -> PropertyDescriptor<value::internal::JsValue> {
        self.map_values(|value| value.raw_in(context))
    }
}

impl IntoRooted for PropertyDescriptor<value::internal::JsValue> {
    type Rooted = PropertyDescriptor;

    #[inline]
    fn into_rooted(self, context: &Context) -> PropertyDescriptor {
        self.root(context)
    }
}

impl<T: crate::object::NativeObject> JsObject<T> {
    /// Abstract operation `DefinePropertyOrThrow`.
    pub fn define_property_or_throw<K, P>(
        &self,
        key: K,
        desc: P,
        context: &mut Context,
    ) -> JsResult<bool>
    where
        K: Into<PropertyKey>,
        P: Into<PropertyDescriptor>,
    {
        let desc = desc.into().raw_in(context);
        let raw = self.raw_in(context).upcast();
        raw.define_property_or_throw(key, desc, context)
            .into_rooted(context)
    }

    /// Inserts a property without checking whether the object is extensible
    /// or the property writable.
    ///
    /// Returns whether the object already had the property.
    #[allow(clippy::must_use_candidate)]
    pub fn insert_property<K, P>(&self, key: K, property: P, context: &Context) -> bool
    where
        K: Into<PropertyKey>,
        P: Into<PropertyDescriptor>,
    {
        let property = property
            .into()
            .raw_in(context)
            .complete_property_descriptor();
        self.raw_in(context)
            .upcast()
            .insert_property(context.mc(), key, property)
    }

    /// Abstract operation `ToPropertyDescriptor`.
    pub fn to_property_descriptor(&self, context: &mut Context) -> JsResult<PropertyDescriptor> {
        let raw = self.raw_in(context).upcast();
        raw.to_property_descriptor(context).into_rooted(context)
    }
}

impl JsValue {
    /// Abstract operation `ToPropertyDescriptor`.
    pub fn to_property_descriptor(&self, context: &mut Context) -> JsResult<PropertyDescriptor> {
        let raw = self.raw_in(context);
        raw.to_property_descriptor(context).into_rooted(context)
    }
}
