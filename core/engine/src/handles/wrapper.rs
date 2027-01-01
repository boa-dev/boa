use crate::{JsError, error};

macro_rules! wrapper {
    (
        $(#[$attr:meta])*
        $name:ident($data:ident, $unchecked:ident);
    ) => {
        $crate::handles::wrapper!(@define $(#[$attr])* $name($data, $unchecked));

        impl $name {
            pub(crate) fn raw_in(
                &self,
                context: &$crate::Context,
            ) -> $crate::object::builtins::internal::$name {
                $crate::object::builtins::internal::$name::$unchecked(self.0.raw_in(context))
            }
        }

        impl $crate::handles::IntoRaw for $name {
            type Raw = $crate::object::builtins::internal::$name;

            #[inline]
            fn into_raw(&self, context: &$crate::Context) -> Self::Raw {
                self.raw_in(context)
            }
        }
    };
    (
        $(#[$attr:meta])*
        $name:ident($data:ident, $unchecked:ident) with_raw;
    ) => {
        $crate::handles::wrapper!($(#[$attr])* $name($data, $unchecked););

        impl $name {
            pub(crate) fn raw(&self) -> $crate::object::builtins::internal::$name {
                $crate::object::builtins::internal::$name::$unchecked(self.0.raw())
            }
        }
    };
    (@define $(#[$attr:meta])* $name:ident($data:ident, $unchecked:ident)) => {
        $(#[$attr])*
        ///
        /// A rooted handle: it keeps its object alive and follows it when
        /// compaction moves it. `Eq` and `Hash` use the object's identity.
        #[derive(Clone, PartialEq, Eq, Hash)]
        pub struct $name($crate::JsObject<$data>);

        impl $name {
            fn checked(object: $crate::JsObject) -> Result<Self, $crate::JsObject> {
                match $crate::object::builtins::internal::$name::from_object(object.raw()) {
                    // SAFETY: the unrooted `from_object` checked the kind.
                    Ok(_) => Ok(Self(unsafe { object.downcast_unchecked::<$data>() })),
                    Err(_) => Err(object),
                }
            }
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_tuple(stringify!($name)).field(&self.0).finish()
            }
        }

        $crate::handles::reject_trace!([] $name);

        impl std::ops::Deref for $name {
            type Target = $crate::JsObject<$data>;

            #[inline]
            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl AsRef<$crate::JsObject<$data>> for $name {
            #[inline]
            fn as_ref(&self) -> &$crate::JsObject<$data> {
                &self.0
            }
        }

        $crate::handles::wrapper!(@typed_from $name $data);

        impl From<$name> for $crate::JsValue {
            #[inline]
            fn from(o: $name) -> Self {
                o.0.into()
            }
        }

        impl TryFrom<$crate::JsObject> for $name {
            /// The object, when it is not of this kind.
            type Error = $crate::JsObject;

            fn try_from(object: $crate::JsObject) -> Result<Self, Self::Error> {
                Self::checked(object)
            }
        }

        impl $crate::handles::IntoRooted for $crate::object::builtins::internal::$name {
            type Rooted = $name;

            #[inline]
            fn into_rooted(self, context: &$crate::Context) -> $name {
                let object: &$crate::object::internal::JsObject<$data> = &self;
                $name(object.root(context))
            }
        }

        impl $crate::value::TryFromJs for $name {
            fn try_from_js(
                value: &$crate::JsValue,
                context: &mut $crate::Context,
            ) -> $crate::JsResult<Self> {
                let raw = value.raw_in(context);
                <$crate::object::builtins::internal::$name as $crate::value::TryFromJs<
                    $crate::value::internal::JsValue,
                >>::try_from_js(&raw, context)
                .map(|raw| $crate::handles::IntoRooted::into_rooted(raw, context))
                .map_err(|err| $crate::handles::IntoRooted::into_rooted(err, context))
            }
        }

        impl $crate::value::TryIntoJs for $name {
            fn try_into_js(&self, _: &mut $crate::Context) -> $crate::JsResult<$crate::JsValue> {
                Ok(self.clone().into())
            }
        }
    };

    (@typed_from $name:ident ErasedObjectData) => {
        impl From<$name> for $crate::JsObject {
            #[inline]
            fn from(o: $name) -> Self {
                o.0
            }
        }
    };
    (@typed_from $name:ident $data:ident) => {
        impl From<$name> for $crate::JsObject {
            #[inline]
            fn from(o: $name) -> Self {
                o.0.upcast()
            }
        }

        impl From<$name> for $crate::JsObject<$data> {
            #[inline]
            fn from(o: $name) -> Self {
                o.0
            }
        }
    };
}

pub(crate) use wrapper;

pub(crate) fn restore_error(err: error::internal::JsError, failure: Option<JsError>) -> JsError {
    failure.unwrap_or_else(|| JsError::from_handle_free(err))
}
