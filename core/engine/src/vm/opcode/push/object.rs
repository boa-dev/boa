use crate::{
    Context,
    builtins::OrdinaryObject,
    object::ObjectStorage,
    vm::opcode::{Operation, RegisterOperand},
};

/// `StoreEmptyObject` implements the Opcode Operation for `Opcode::StoreEmptyObject`
///
/// Operation:
///  - Store empty object `{}` in dst, with storage for `capacity` property values.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StoreEmptyObject;

impl StoreEmptyObject {
    #[inline(always)]
    pub(crate) fn operation((dst, capacity): (RegisterOperand, u32), context: &mut Context) {
        let o = context
            .internal_intrinsics()
            .templates()
            .ordinary_object()
            .create(
                context.mc(),
                OrdinaryObject,
                ObjectStorage::with_capacity(capacity as usize),
            );
        context.vm.set_register(dst.into(), o.into());
    }
}

impl Operation for StoreEmptyObject {
    const INSTRUCTION: &'static str = "INST - StoreEmptyObject";
    const COST: u8 = 1;
}
