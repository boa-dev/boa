use crate::{
    Context,
    builtins::{iterable::internal::IteratorRecord, object::for_in_iterator::ForInIterator},
    error::internal::JsResult,
    value::internal::JsValue,
    vm::opcode::{Operation, RegisterOperand},
};

/// `CreateForInIterator` implements the Opcode Operation for `Opcode::CreateForInIterator`
///
/// Operation:
///  - Creates a new `ForInIterator` for the provided object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CreateForInIterator;

impl CreateForInIterator {
    #[inline(always)]
    pub(crate) fn operation(value: RegisterOperand, context: &mut Context) -> JsResult<()> {
        let object = context.vm.get_register(value.into()).clone();
        let object = object.to_object(context)?;
        let (iterator, next_method) =
            ForInIterator::create_for_in_iterator(JsValue::new(object), context);

        let mc = *context.mc();
        context
            .vm
            .frame_mut()
            .iterators
            .push(IteratorRecord::new(iterator, next_method, &mc));

        Ok(())
    }
}

impl Operation for CreateForInIterator {
    const INSTRUCTION: &'static str = "INST - CreateForInIterator";
    const COST: u8 = 4;
}
