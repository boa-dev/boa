use super::RegisterOperand;
use crate::{
    Context,
    module::{ModuleKind, SourceTextModule},
    object::internal::JsObject,
    value::internal::JsValue,
    vm::{internal::ActiveRunnable, opcode::Operation},
};
use boa_gc::field;
use std::unreachable;

/// `NewTarget` implements the Opcode Operation for `Opcode::NewTarget`
///
/// Operation:
///  - Store the current new target in dst.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NewTarget;

impl NewTarget {
    #[inline(always)]
    pub(super) fn operation(dst: RegisterOperand, context: &mut Context) {
        let new_target = if let Some(new_target) = {
            let frame = context.vm.frame();
            frame
                .environments
                .get_this_environment(frame.realm.environment())
                .kind()
                .as_function()
                .and_then(|env| env.slots().new_target().cloned())
        } {
            new_target.into()
        } else {
            JsValue::undefined()
        };
        context.vm.set_register(dst.into(), new_target);
    }
}

impl Operation for NewTarget {
    const INSTRUCTION: &'static str = "INST - NewTarget";
    const COST: u8 = 2;
}

/// `ImportMeta` implements the Opcode Operation for `Opcode::ImportMeta`
///
/// Operation:
///  - Store the current `import.meta` in dst.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ImportMeta;

impl ImportMeta {
    #[inline(always)]
    pub(super) fn operation(dst: RegisterOperand, context: &mut Context) {
        // Meta Properties
        //
        // ImportMeta : import . meta
        //
        // https://tc39.es/ecma262/#sec-meta-properties

        // 1. Let module be GetActiveScriptOrModule().

        let Some(ActiveRunnable::Module(module)) = context.internal_get_active_script_or_module()
        else {
            unreachable!("2. Assert: module is a Source Text Module Record.");
        };

        let ModuleKind::SourceText(src) = module.kind() else {
            unreachable!("2. Assert: module is a Source Text Module Record.");
        };

        // 3. Let importMeta be module.[[ImportMeta]].
        // 4. If importMeta is empty, then
        // 5. Else,
        //     a. Assert: importMeta is an Object.
        let existing = src.import_meta.borrow().clone();
        let import_meta = if let Some(import_meta) = existing {
            import_meta
        } else {
            // a. Set importMeta to OrdinaryObjectCreate(null).
            let import_meta = JsObject::with_null_proto(context.mc());

                // b. Let importMetaValues be HostGetImportMetaProperties(module).
                // c. For each Record { [[Key]], [[Value]] } p of importMetaValues, do
                //     i. Perform ! CreateDataPropertyOrThrow(importMeta, p.[[Key]], p.[[Value]]).
                // d. Perform HostFinalizeImportMeta(importMeta, module).
                context
                    .module_loader()
                .internal_init_import_meta(&import_meta, &module, context);

            // e. Set module.[[ImportMeta]] to importMeta. The host hook above
            //    may run code, so the barrier goes right before the store.
            let Some(src) = module.write_source_text() else {
                unreachable!("2. Assert: module is a Source Text Module Record.");
            };
            *field!(src, SourceTextModule, import_meta).borrow_mut() = Some(import_meta.clone());
            import_meta
        };

        //     b. Return importMeta.
        //     f. Return importMeta.
        context.vm.set_register(dst.into(), import_meta.into());
    }
}

impl Operation for ImportMeta {
    const INSTRUCTION: &'static str = "INST - ImportMeta";
    const COST: u8 = 6;
}
