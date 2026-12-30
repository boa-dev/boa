#[cfg(feature = "experimental")]
use crate::JsError;
use crate::{
    Context,
    error::internal::JsResult,
    vm::opcode::{Operation, RegisterOperand},
};
#[cfg(feature = "experimental")]
use crate::{error::internal::JsError, value::internal::JsValue};

/// `PushDisposalScope` records the active frame's current disposal stack length.
///
/// Operation:
///  - Stack: **=>**
///  - Registers:
///    - Output: `dst`
pub(crate) struct PushDisposalScope;

impl PushDisposalScope {
    pub(crate) fn operation(dst: RegisterOperand, context: &mut Context) {
        #[cfg(feature = "experimental")]
        let len = context.vm.frame().disposal_stack.len() as u32;
        #[cfg(not(feature = "experimental"))]
        let len = 0_u32;

        context.vm.set_register(dst.into(), len.into());
    }
}

impl Operation for PushDisposalScope {
    const INSTRUCTION: &'static str = "INST - PushDisposalScope";
    const COST: u8 = 1;
}

/// `DisposeResources` implements the `DisposeResources` abstract operation.
///
/// It pops and disposes resources registered since `base`, chaining any thrown
/// errors (along with a pending body exception when `has_error` is `true`) into
/// a `SuppressedError`.
///
/// Operation:
///  - Stack: **=>**
///  - Registers:
///    - Input: `base`, `error`, `has_error`
pub(crate) struct DisposeResources;

impl DisposeResources {
    #[cfg_attr(not(feature = "experimental"), allow(clippy::unnecessary_wraps))]
    pub(crate) fn operation(
        (base, error, has_error): (RegisterOperand, RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        #[cfg(feature = "experimental")]
        {
            let base_len = context
                .vm
                .get_register(base.into())
                .as_number()
                .map_or(0, |n| n.max(0.0) as usize);
            let mut suppressed_error = context
                .vm
                .get_register(has_error.into())
                .to_boolean()
                .then(|| JsError::from_opaque(context.vm.get_register(error.into()).clone()));
            let mut disposal_error = false;

            // Dispose resources pushed in this scope in reverse order (LIFO).
            while context.vm.frame().disposal_stack.len() > base_len {
                let Some((value, method)) = context.vm.frame_mut().disposal_stack.pop() else {
                    break;
                };
                if let Err(err) = method.call(&value, &[], context) {
                    disposal_error = true;
                    suppressed_error = Some(match suppressed_error {
                        None => err,
                        Some(previous) => create_suppressed_error(err, &previous, context),
                    });
                }
            }

            if disposal_error && let Some(err) = suppressed_error {
                return Err(err);
            }
        }
        #[cfg(not(feature = "experimental"))]
        let _ = (base, error, has_error, context);

        Ok(())
    }
}

impl Operation for DisposeResources {
    const INSTRUCTION: &'static str = "INST - DisposeResources";
    const COST: u8 = 5;
}

/// Helper function to create a `SuppressedError`.
#[cfg(feature = "experimental")]
fn create_suppressed_error(error: JsError, suppressed: &JsError, context: &mut Context) -> JsError {
    // Create a proper SuppressedError using the builtin constructor
    // Call SuppressedError(error, suppressed)
    let Ok(error_val) = error.into_opaque(context) else {
        // If we can't convert the error, just return it
        return suppressed.clone();
    };
    let Ok(suppressed_val) = suppressed.clone().into_opaque(context) else {
        return JsError::from_opaque(error_val);
    };

    let args = [error_val, suppressed_val];

    let suppressed_error_constructor = context
        .internal_intrinsics()
        .constructors()
        .suppressed_error()
        .constructor();

    // Call the constructor as a function
    match suppressed_error_constructor.call(&JsValue::undefined(), &args, context) {
        Ok(obj) => JsError::from_opaque(obj),
        Err(e) => e, // Fallback if construction fails
    }
}
