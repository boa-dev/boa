//! The `DOMException` Web API.

use boa_engine::realm::Realm;
use boa_engine::{
    Context, Finalize, JsData, JsResult, JsString, Trace, boa_class, boa_module, js_string,
};

/// A JavaScript `DOMException` object.
#[derive(Debug, Clone, JsData, Trace, Finalize)]
pub struct DOMException {
    #[unsafe_ignore_trace]
    name: JsString,
    #[unsafe_ignore_trace]
    message: JsString,
}

impl DOMException {
    fn code_for_name(name: &str) -> u16 {
        match name {
            "IndexSizeError" => 1,
            "HierarchyRequestError" => 3,
            "WrongDocumentError" => 4,
            "InvalidCharacterError" => 5,
            "NoModificationAllowedError" => 7,
            "NotFoundError" => 8,
            "NotSupportedError" => 9,
            "InUseAttributeError" => 10,
            "InvalidStateError" => 11,
            "SyntaxError" => 12,
            "InvalidModificationError" => 13,
            "NamespaceError" => 14,
            "InvalidAccessError" => 15,
            "TypeMismatchError" => 17,
            "SecurityError" => 18,
            "NetworkError" => 19,
            "AbortError" => 20,
            "URLMismatchError" => 21,
            "QuotaExceededError" => 22,
            "TimeoutError" => 23,
            "InvalidNodeTypeError" => 24,
            "DataCloneError" => 25,
            "EncodingError" => 0,
            "NotReadableError" => 0,
            "UnknownError" => 0,
            "ConstraintError" => 0,
            "DataError" => 0,
            "TransactionInactiveError" => 0,
            "ReadOnlyError" => 0,
            "VersionError" => 0,
            "OperationError" => 0,
            "NotAllowedError" => 0,
            _ => 0,
        }
    }
}

#[boa_class(rename = "DOMException")]
#[boa(rename_all = "camelCase")]
impl DOMException {
    #[boa(constructor)]
    fn constructor(message: Option<JsString>, name: Option<JsString>) -> JsResult<Self> {
        let message = message.unwrap_or_else(|| js_string!(""));
        let name = name.unwrap_or_else(|| js_string!("Error"));
        Ok(Self { name, message })
    }

    #[boa(getter)]
    fn name(&self) -> JsString {
        self.name.clone()
    }

    #[boa(getter)]
    fn message(&self) -> JsString {
        self.message.clone()
    }

    #[boa(getter)]
    fn code(&self) -> u16 {
        let name = self.name.to_std_string_lossy();
        Self::code_for_name(&name)
    }

    fn to_string(&self) -> JsString {
        let name = self.name.to_std_string_lossy();
        let message = self.message.to_std_string_lossy();
        if message.is_empty() {
            JsString::from(name)
        } else {
            JsString::from(format!("{name}: {message}"))
        }
    }
}

#[boa_module]
pub mod js_module {
    type DOMException = super::DOMException;
}

/// Register the `DOMException` constructor.
pub fn register(realm: Option<Realm>, context: &mut Context) -> JsResult<()> {
    js_module::boa_register(realm, context)
}

#[cfg(test)]
mod tests {
    use crate::test::{TestAction, run_test_actions};

    #[test]
    fn dom_exception_properties() {
        run_test_actions([TestAction::run(
            r#"
            const error = new DOMException("missing", "NotFoundError");
            if (error.name !== "NotFoundError") throw new Error("bad name");
            if (error.message !== "missing") throw new Error("bad message");
            if (error.code !== 8) throw new Error("bad code");
            if (error.toString() !== "NotFoundError: missing") throw new Error("bad string");
            "#,
        )]);
    }

    #[test]
    fn dom_exception_defaults() {
        run_test_actions([TestAction::run(
            r#"
            const error = new DOMException();
            if (error.name !== "Error") throw new Error("bad name");
            if (error.message !== "") throw new Error("bad message");
            if (error.code !== 0) throw new Error("bad code");
            "#,
        )]);
    }
}
