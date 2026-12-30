use std::fmt::{self, Display};

use crate::value::internal::JsValue;

mod arguments;
mod array;
mod map;
mod object;
mod primitives;
mod set;
mod typed_array;
mod value;

/// This object is used for displaying a `Value`.
#[derive(Debug, Clone, Copy)]
pub struct ValueDisplay<'value, V = crate::JsValue> {
    pub(crate) value: &'value V,
    pub(super) internals: bool,
}

impl<V> ValueDisplay<'_, V> {
    /// Display internal information about value.
    ///
    /// By default this is `false`.
    #[inline]
    #[must_use]
    pub const fn internals(mut self, yes: bool) -> Self {
        self.internals = yes;
        self
    }
}

impl Display for ValueDisplay<'_, JsValue> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        value::log_value_to(f, self.value, self.internals, true)
    }
}
