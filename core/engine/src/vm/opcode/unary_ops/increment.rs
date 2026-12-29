use crate::{
    Context, JsBigInt, RawResult,
    value::{JsVariant, Numeric, RawValue},
    vm::opcode::{Operation, RegisterOperand},
};

/// `Inc` implements the Opcode Operation for `Opcode::Inc`
///
/// Operation:
///  - Unary `++` operator.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Inc;

impl Inc {
    #[inline(always)]
    pub(crate) fn operation(
        (dst, src): (RegisterOperand, RegisterOperand),
        context: &mut Context,
    ) -> RawResult<()> {
        let value = context.vm.get_register(src.into()).clone();

        let (numeric, value) = match value.variant() {
            JsVariant::Integer32(number) if number < i32::MAX => {
                (RawValue::from(number), RawValue::from(number + 1))
            }
            _ => match value.to_numeric(context)? {
                Numeric::Number(number) => (RawValue::from(number), RawValue::from(number + 1f64)),
                Numeric::BigInt(bigint) => (
                    RawValue::from(bigint.clone()),
                    RawValue::from(JsBigInt::add(&bigint, &JsBigInt::one())),
                ),
            },
        };
        context.vm.set_register(src.into(), numeric);
        context.vm.set_register(dst.into(), value);
        Ok(())
    }
}

impl Operation for Inc {
    const NAME: &'static str = "Inc";
    const INSTRUCTION: &'static str = "INST - Inc";
    const COST: u8 = 3;
}
