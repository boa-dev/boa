use crate::{
    Context, JsError, JsResult, JsValue,
    builtins::disposable_stack::DisposableStack,
    object::JsObject,
    vm::opcode::{Operation, RegisterOperand},
};

/// Gets the internal disposable stack stored in a register.
///
/// The register is always initialized by [`CreateDisposableStack`] before use.
fn get_stack(register: RegisterOperand, context: &Context) -> JsObject<DisposableStack> {
    context
        .vm
        .get_register(register.into())
        .as_object()
        .and_then(|object| object.clone().downcast::<DisposableStack>().ok())
        .expect("the register must contain a disposable stack")
}

/// `CreateDisposableStack` implements the Opcode Operation for `Opcode::CreateDisposableStack`
///
/// Operation:
///  - Create the internal stack that tracks the resources of the `using` declarations of a scope.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CreateDisposableStack;

impl CreateDisposableStack {
    #[inline(always)]
    pub(crate) fn operation(dst: RegisterOperand, context: &mut Context) {
        let stack: JsObject = DisposableStack::create_internal().upcast();
        context.vm.set_register(dst.into(), stack.into());
    }
}

impl Operation for CreateDisposableStack {
    const NAME: &'static str = "CreateDisposableStack";
    const INSTRUCTION: &'static str = "INST - CreateDisposableStack";
    const COST: u8 = 2;
}

/// `AddDisposableResource` implements the Opcode Operation for `Opcode::AddDisposableResource`
///
/// Operation:
///  - Add the value of a `using` declaration to the disposable stack of the scope.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AddDisposableResource;

impl AddDisposableResource {
    #[inline(always)]
    pub(crate) fn operation(
        (stack, value): (RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let stack = get_stack(stack, context);
        let value = context.vm.get_register(value.into()).clone();
        DisposableStack::add_resource(&stack, &value, context)
    }
}

impl Operation for AddDisposableResource {
    const NAME: &'static str = "AddDisposableResource";
    const INSTRUCTION: &'static str = "INST - AddDisposableResource";
    const COST: u8 = 4;
}

/// `DisposeResources` implements the Opcode Operation for `Opcode::DisposeResources`
///
/// Operation:
///  - Dispose the resources of the disposable stack in reverse order, throwing if the completion
///    is a throw completion or if disposing a resource throws.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DisposeResources;

impl DisposeResources {
    #[inline(always)]
    pub(crate) fn operation(
        (stack, has_error, error): (RegisterOperand, RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) -> JsResult<()> {
        let stack = get_stack(stack, context);
        let has_error = context.vm.get_register(has_error.into()).to_boolean();
        let completion = if has_error {
            let error: JsValue = context.vm.get_register(error.into()).clone();
            Err(JsError::from_opaque(error))
        } else {
            Ok(())
        };
        DisposableStack::dispose_resources(&stack, completion, context)
    }
}

impl Operation for DisposeResources {
    const NAME: &'static str = "DisposeResources";
    const INSTRUCTION: &'static str = "INST - DisposeResources";
    const COST: u8 = 6;
}
