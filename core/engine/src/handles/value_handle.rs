use crate::{JsError, JsValue, value};

pub(crate) mod sealed {
    pub trait ValueHandle: Clone + std::fmt::Debug {
        fn get_type(&self) -> crate::value::Type;
    }
}

/// A value handle: the engine's internal value, or the [`JsValue`]
/// embedders hold. Sealed: only those two implement it.
pub trait ValueHandle: sealed::ValueHandle {
    /// The error an operation over this value fails with.
    type Error: std::error::Error + Clone + 'static;
}

impl ValueHandle for value::internal::JsValue {
    type Error = crate::error::internal::JsError;
}

impl ValueHandle for JsValue {
    type Error = JsError;
}

impl sealed::ValueHandle for value::internal::JsValue {
    fn get_type(&self) -> value::Type {
        self.get_type()
    }
}

impl sealed::ValueHandle for JsValue {
    fn get_type(&self) -> value::Type {
        self.get_type()
    }
}
