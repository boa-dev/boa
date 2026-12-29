use crate::{
    Context, RawResult,
    vm::opcode::{Operation, RegisterOperand},
};

/// `AddDisposableResource` implements the AddDisposableResource operation.
///
/// This opcode adds a resource to the disposal stack for later cleanup.
///
/// Operation:
///  - Stack: **=>**
///  - Registers:
///    - Input: value
pub(crate) struct AddDisposableResource;

impl AddDisposableResource {
    pub(crate) fn operation(value: RegisterOperand, context: &mut Context) -> RawResult<()> {
        let value = context.vm.get_register(value.into()).clone();

        // Per spec: If value is null or undefined, return
        if value.is_null_or_undefined() {
            return Ok(());
        }

        // Per spec: If Type(V) is not Object, throw a TypeError
        if !value.is_object() {
            return Err(crate::JsNativeError::typ()
                .with_message("The value is not disposable")
                .into());
        }

        // Get the dispose method (value[Symbol.dispose])
        let key = crate::JsSymbol::dispose();
        let dispose_method = value.get_method(key, context)?;

        // If dispose method is None, throw TypeError (per spec)
        let Some(dispose_method) = dispose_method else {
            return Err(crate::JsNativeError::typ()
                .with_message("The value is not disposable")
                .into());
        };

        // Add to the active frame's disposal stack
        #[cfg(feature = "experimental")]
        context
            .vm
            .frame_mut()
            .disposal_stack
            .push((value, dispose_method.into()));
        #[cfg(not(feature = "experimental"))]
        drop(dispose_method);

        Ok(())
    }
}

impl Operation for AddDisposableResource {
    const NAME: &'static str = "AddDisposableResource";
    const INSTRUCTION: &'static str = "INST - AddDisposableResource";
    const COST: u8 = 3;
}
