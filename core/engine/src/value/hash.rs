use super::JsValue;
use crate::JsVariant;
use ordered_float::OrderedFloat;
use std::hash::{Hash, Hasher};

impl PartialEq for JsValue {
    fn eq(&self, other: &Self) -> bool {
        Self::same_value_zero(self, other)
    }
}

impl Eq for JsValue {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct UndefinedHashable;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct NullHashable;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct RationalHashable(OrderedFloat<f64>);

impl Hash for JsValue {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self.variant() {
            JsVariant::Undefined => UndefinedHashable.hash(state),
            JsVariant::Null => NullHashable.hash(state),
            JsVariant::String(string) => string.hash(state),
            JsVariant::Boolean(boolean) => boolean.hash(state),
            // Promote to f64 so Integer32 and equal Float64 values hash identically.
            JsVariant::Integer32(integer) => {
                RationalHashable(OrderedFloat(f64::from(integer))).hash(state);
            }
            JsVariant::BigInt(bigint) => bigint.hash(state),
            JsVariant::Float64(rational) => RationalHashable(OrderedFloat(rational)).hash(state),
            JsVariant::Symbol(symbol) => Hash::hash(&symbol, state),
            JsVariant::Object(object) => object.hash(state),
        }
    }
}
