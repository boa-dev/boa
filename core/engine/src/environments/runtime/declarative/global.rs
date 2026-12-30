use crate::value::internal::JsValue;
use boa_gc::{Finalize, GcRefCell, Trace, Write, field};

#[derive(Debug, Trace, Finalize)]
pub(crate) struct GlobalEnvironment {
    bindings: GcRefCell<Vec<Option<JsValue>>>,
}

impl GlobalEnvironment {
    /// Creates a new `GlobalEnvironment`.
    pub(crate) fn new() -> Self {
        Self {
            bindings: GcRefCell::new(Vec::new()),
        }
    }

    /// Gets the binding value from the environment by it's index.
    ///
    /// # Panics
    ///
    /// Panics if the binding value is out of range or not initialized.
    #[track_caller]
    pub(crate) fn get(&self, index: u32) -> Option<JsValue> {
        self.bindings.borrow()[index as usize].clone()
    }

    /// Sets the binding value from the environment by index.
    ///
    /// # Panics
    ///
    /// Panics if the binding value is out of range.
    #[track_caller]
    pub(super) fn set(this: &Write<Self>, index: u32, value: JsValue) {
        field!(this, GlobalEnvironment, bindings).borrow_mut()[index as usize] = Some(value);
    }

    pub(super) fn grow(this: &Write<Self>, len: usize) {
        let mut bindings = field!(this, GlobalEnvironment, bindings).borrow_mut();
        if bindings.len() < len {
            bindings.resize(len, None);
        }
    }
}
