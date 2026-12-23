//! Boa's implementation of ECMAScript's `DisposableStack` object.
//!
//! A `DisposableStack` holds a list of resources and callbacks that are disposed, in reverse order,
//! when the stack is disposed. It is also used internally by the VM to track the resources
//! declared with `using` declarations of a block.
//!
//! More information:
//!  - [Proposal reference][spec]
//!  - [MDN documentation][mdn]
//!
//! [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack-objects
//! [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/DisposableStack

use boa_gc::{Finalize, Trace};
use boa_macros::JsData;

use crate::{
    Context, JsArgs, JsError, JsNativeError, JsResult, JsString, JsValue,
    builtins::{
        BuiltInBuilder, BuiltInConstructor, BuiltInObject, IntrinsicObject, error::SuppressedError,
    },
    context::intrinsics::{Intrinsics, StandardConstructor, StandardConstructors},
    js_error, js_string,
    object::{JsObject, internal_methods::get_prototype_from_constructor},
    property::Attribute,
    realm::Realm,
    string::StaticJsStrings,
    symbol::JsSymbol,
};

#[cfg(test)]
mod tests;

/// A resource, or a callback, registered in a [`DisposableStack`].
///
/// This is a specialized version of the [`DisposableResource` Record][spec] that avoids allocating a
/// closure for the callbacks registered with `adopt` and `defer`.
///
/// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposableresource-records
#[derive(Debug, Clone, Trace, Finalize)]
pub(crate) enum DisposableResource {
    /// A value registered by `use` or a `using` declaration: calls `method` with `value` as the
    /// `this` value.
    Method { value: JsValue, method: JsObject },

    /// A value registered by `adopt`: calls `callback(value)`.
    Adopt { value: JsValue, callback: JsObject },

    /// A callback registered by `defer`: calls `callback()`.
    Defer { callback: JsObject },
}

impl DisposableResource {
    /// Calls the dispose method of this resource, discarding its return value.
    fn dispose(&self, context: &mut Context) -> JsResult<()> {
        match self {
            Self::Method { value, method } => method.call(value, &[], context),
            Self::Adopt { value, callback } => {
                callback.call(&JsValue::undefined(), std::slice::from_ref(value), context)
            }
            Self::Defer { callback } => callback.call(&JsValue::undefined(), &[], context),
        }
        .map(|_| ())
    }
}

/// The `DisposableStack` object.
#[derive(Debug, Default, Trace, Finalize, JsData)]
pub(crate) struct DisposableStack {
    /// Whether the stack is in the `disposed` state.
    #[unsafe_ignore_trace]
    disposed: bool,

    /// The [`DisposableResource`]s of the stack, in the order they were added.
    resources: Vec<DisposableResource>,
}

impl DisposableStack {
    /// Creates a new stack that is not exposed to user code, with no prototype.
    ///
    /// This is used by the VM to track the resources of `using` declarations.
    pub(crate) fn create_internal() -> JsObject<Self> {
        JsObject::from_proto_and_data(None, Self::default())
            .downcast::<Self>()
            .expect("the object was just created with `DisposableStack` data")
    }

    /// [`AddDisposableResource ( disposeCapability, V, hint )`][spec] with a `sync-dispose` hint.
    ///
    /// Gets the `@@dispose` method of `value` and adds it to `stack`. `null` and `undefined` values
    /// are ignored.
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-adddisposableresource
    pub(crate) fn add_resource(
        stack: &JsObject<Self>,
        value: &JsValue,
        context: &mut Context,
    ) -> JsResult<()> {
        // 1. If method is not present, then
        //     a. If V is either null or undefined and hint is sync-dispose, then
        //         i. Return unused.
        if value.is_null_or_undefined() {
            return Ok(());
        }

        //     b. If V is not an Object, throw a TypeError exception.
        let Some(object) = value.as_object() else {
            return Err(js_error!(
                TypeError: "cannot dispose a value of type `{}`, expected an object",
                value.type_of()
            ));
        };

        //     c. Let method be ? GetDisposeMethod(V, hint).
        //     d. If method is undefined, throw a TypeError exception.
        let Some(method) = object.get_method(JsSymbol::dispose(), context)? else {
            return Err(js_error!(
                TypeError: "cannot dispose an object without a `[Symbol.dispose]` method"
            ));
        };

        // 2. Let resource be ? NewDisposableResource(V, hint, method).
        // 3. Append resource to disposeCapability.[[DisposableResourceStack]].
        stack
            .borrow_mut()
            .data_mut()
            .resources
            .push(DisposableResource::Method {
                value: value.clone(),
                method,
            });

        // 4. Return unused.
        Ok(())
    }

    /// Marks the stack as disposed and disposes its resources, as done by
    /// [`DisposableStack.prototype.dispose`][spec].
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack.prototype.dispose
    pub(crate) fn dispose_stack(
        stack: &JsObject<Self>,
        completion: JsResult<()>,
        context: &mut Context,
    ) -> JsResult<()> {
        let resources = {
            let mut stack = stack.borrow_mut();
            let stack = stack.data_mut();
            stack.disposed = true;
            std::mem::take(&mut stack.resources)
        };

        dispose_resources(resources, completion, context)
    }

    /// Disposes the resources of the stack without marking it as disposed, leaving the stack empty.
    ///
    /// This is used by the VM, since the internal stacks are never exposed to user code.
    pub(crate) fn dispose_resources(
        stack: &JsObject<Self>,
        completion: JsResult<()>,
        context: &mut Context,
    ) -> JsResult<()> {
        let resources = std::mem::take(&mut stack.borrow_mut().data_mut().resources);
        dispose_resources(resources, completion, context)
    }
}

/// [`DisposeResources ( disposeCapability, completion )`][spec] for synchronous resources.
///
/// Disposes `resources` in reverse order. If disposing a resource throws, and `completion` is
/// already a throw completion, both errors are combined in a `SuppressedError`. Otherwise
/// the new error becomes the completion.
///
/// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposeresources
fn dispose_resources(
    resources: Vec<DisposableResource>,
    mut completion: JsResult<()>,
    context: &mut Context,
) -> JsResult<()> {
    // 1. For each element resource of disposeCapability.[[DisposableResourceStack]], in reverse
    //    list order, do
    for resource in resources.into_iter().rev() {
        // a. Let result be Completion(Dispose(resource.[[ResourceValue]], resource.[[Hint]],
        //    resource.[[DisposeMethod]])).
        // b. If result is a throw completion, then
        if let Err(error) = resource.dispose(context) {
            // Engine errors, such as exceeding a runtime limit, cannot be caught nor suppressed.
            if !error.is_catchable() {
                return Err(error);
            }

            completion = match completion {
                // ii. Else, set completion to result.
                Ok(()) => Err(error),

                // i. If completion is a throw completion, then
                Err(suppressed) => {
                    // 1. Set result to result.[[Value]].
                    // 2. Let suppressed be completion.[[Value]].
                    let error = error.into_opaque(context)?;
                    let suppressed = suppressed.into_opaque(context)?;

                    // 3. Let error be a newly created SuppressedError object.
                    // 4. Perform CreateNonEnumerableDataPropertyOrThrow(error, "error", result).
                    // 5. Perform CreateNonEnumerableDataPropertyOrThrow(error, "suppressed",
                    //    suppressed).
                    // 6. Set completion to ThrowCompletion(error).
                    Err(JsError::from_opaque(
                        SuppressedError::create(error, suppressed, context).into(),
                    ))
                }
            };
        }
    }

    // 2. Return ? completion.
    completion
}

impl IntrinsicObject for DisposableStack {
    fn init(realm: &Realm) {
        let get_disposed = BuiltInBuilder::callable(realm, Self::get_disposed)
            .name(js_string!("get disposed"))
            .build();

        let dispose = BuiltInBuilder::callable(realm, Self::dispose)
            .name(js_string!("dispose"))
            .length(0)
            .build();

        BuiltInBuilder::from_standard_constructor::<Self>(realm)
            .property(
                js_string!("dispose"),
                dispose.clone(),
                Attribute::WRITABLE | Attribute::NON_ENUMERABLE | Attribute::CONFIGURABLE,
            )
            .property(
                JsSymbol::dispose(),
                dispose,
                Attribute::WRITABLE | Attribute::NON_ENUMERABLE | Attribute::CONFIGURABLE,
            )
            .property(
                JsSymbol::to_string_tag(),
                Self::NAME,
                Attribute::READONLY | Attribute::NON_ENUMERABLE | Attribute::CONFIGURABLE,
            )
            .accessor(
                js_string!("disposed"),
                Some(get_disposed),
                None,
                Attribute::CONFIGURABLE,
            )
            .method(Self::adopt, js_string!("adopt"), 2)
            .method(Self::defer, js_string!("defer"), 1)
            .method(Self::r#move, js_string!("move"), 0)
            .method(Self::r#use, js_string!("use"), 1)
            .build();
    }

    fn get(intrinsics: &Intrinsics) -> JsObject {
        Self::STANDARD_CONSTRUCTOR(intrinsics.constructors()).constructor()
    }
}

impl BuiltInObject for DisposableStack {
    const NAME: JsString = StaticJsStrings::DISPOSABLE_STACK;
}

impl BuiltInConstructor for DisposableStack {
    const CONSTRUCTOR_ARGUMENTS: usize = 0;
    const PROTOTYPE_STORAGE_SLOTS: usize = 9;
    const CONSTRUCTOR_STORAGE_SLOTS: usize = 0;

    const STANDARD_CONSTRUCTOR: fn(&StandardConstructors) -> &StandardConstructor =
        StandardConstructors::disposable_stack;

    /// [`DisposableStack ( )`][spec]
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack
    fn constructor(
        new_target: &JsValue,
        _args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. If NewTarget is undefined, throw a TypeError exception.
        if new_target.is_undefined() {
            return Err(js_error!(
                TypeError: "calling a builtin `DisposableStack` constructor without new is forbidden"
            ));
        }

        // 2. Let disposableStack be ? OrdinaryCreateFromConstructor(NewTarget,
        //    "%DisposableStack.prototype%", « [[DisposableState]], [[DisposeCapability]] »).
        let prototype = get_prototype_from_constructor(
            new_target,
            StandardConstructors::disposable_stack,
            context,
        )?;

        // 3. Set disposableStack.[[DisposableState]] to pending.
        // 4. Set disposableStack.[[DisposeCapability]] to NewDisposeCapability().
        // 5. Return disposableStack.
        Ok(JsObject::from_proto_and_data(prototype, Self::default()).into())
    }
}

impl DisposableStack {
    /// [`get DisposableStack.prototype.disposed`][spec]
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-get-disposablestack.prototype.disposed
    fn get_disposed(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let disposableStack be the this value.
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If disposableStack.[[DisposableState]] is disposed, return true.
        // 4. Otherwise, return false.
        Ok(stack.borrow().data().disposed.into())
    }

    /// [`DisposableStack.prototype.adopt ( value, onDispose )`][spec]
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack.prototype.adopt
    fn adopt(this: &JsValue, args: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let disposableStack be the this value.
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If disposableStack.[[DisposableState]] is disposed, throw a ReferenceError exception.
        stack.borrow().data().ensure_pending()?;

        // 4. If IsCallable(onDispose) is false, throw a TypeError exception.
        let value = args.get_or_undefined(0);
        let Some(callback) = args.get_or_undefined(1).as_callable() else {
            return Err(js_error!(TypeError: "`onDispose` must be callable"));
        };

        // 5. Let closure be a new Abstract Closure with no parameters that captures value and
        //    onDispose and performs the following steps when called:
        //     a. Return ? Call(onDispose, undefined, « value »).
        // 6. Let F be CreateBuiltinFunction(closure, 0, "", « »).
        // 7. Perform ? AddDisposableResource(disposableStack.[[DisposeCapability]], undefined,
        //    sync-dispose, F).
        stack
            .borrow_mut()
            .data_mut()
            .resources
            .push(DisposableResource::Adopt {
                value: value.clone(),
                callback,
            });

        // 8. Return value.
        Ok(value.clone())
    }

    /// [`DisposableStack.prototype.defer ( onDispose )`][spec]
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack.prototype.defer
    fn defer(this: &JsValue, args: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let disposableStack be the this value.
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If disposableStack.[[DisposableState]] is disposed, throw a ReferenceError exception.
        stack.borrow().data().ensure_pending()?;

        // 4. If IsCallable(onDispose) is false, throw a TypeError exception.
        let Some(callback) = args.get_or_undefined(0).as_callable() else {
            return Err(js_error!(TypeError: "`onDispose` must be callable"));
        };

        // 5. Perform ? AddDisposableResource(disposableStack.[[DisposeCapability]], undefined,
        //    sync-dispose, onDispose).
        stack
            .borrow_mut()
            .data_mut()
            .resources
            .push(DisposableResource::Defer { callback });

        // 6. Return undefined.
        Ok(JsValue::undefined())
    }

    /// [`DisposableStack.prototype.dispose ( )`][spec]
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack.prototype.dispose
    fn dispose(this: &JsValue, _: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        // 1. Let disposableStack be the this value.
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If disposableStack.[[DisposableState]] is disposed, return undefined.
        if stack.borrow().data().disposed {
            return Ok(JsValue::undefined());
        }

        // 4. Set disposableStack.[[DisposableState]] to disposed.
        // 5. Return ? DisposeResources(disposableStack.[[DisposeCapability]],
        //    NormalCompletion(undefined)).
        Self::dispose_stack(&stack, Ok(()), context)?;
        Ok(JsValue::undefined())
    }

    /// [`DisposableStack.prototype.move ( )`][spec]
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack.prototype.move
    fn r#move(this: &JsValue, _: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        // 1. Let disposableStack be the this value.
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If disposableStack.[[DisposableState]] is disposed, throw a ReferenceError exception.
        stack.borrow().data().ensure_pending()?;

        // 4. Let newDisposableStack be ? OrdinaryCreateFromConstructor(%DisposableStack%,
        //    "%DisposableStack.prototype%", « [[DisposableState]], [[DisposeCapability]] »).
        // 5. Set newDisposableStack.[[DisposableState]] to pending.
        // 6. Set newDisposableStack.[[DisposeCapability]] to disposableStack.[[DisposeCapability]].
        // 7. Set disposableStack.[[DisposeCapability]] to NewDisposeCapability().
        // 8. Set disposableStack.[[DisposableState]] to disposed.
        let resources = {
            let mut stack = stack.borrow_mut();
            let stack = stack.data_mut();
            stack.disposed = true;
            std::mem::take(&mut stack.resources)
        };
        let prototype = context
            .intrinsics()
            .constructors()
            .disposable_stack()
            .prototype();

        // 9. Return newDisposableStack.
        Ok(JsObject::from_proto_and_data(
            prototype,
            Self {
                disposed: false,
                resources,
            },
        )
        .into())
    }

    /// [`DisposableStack.prototype.use ( value )`][spec]
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack.prototype.use
    fn r#use(this: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        // 1. Let disposableStack be the this value.
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If disposableStack.[[DisposableState]] is disposed, throw a ReferenceError exception.
        stack.borrow().data().ensure_pending()?;

        // 4. Perform ? AddDisposableResource(disposableStack.[[DisposeCapability]], value,
        //    sync-dispose).
        let value = args.get_or_undefined(0);
        Self::add_resource(&stack, value, context)?;

        // 5. Return value.
        Ok(value.clone())
    }

    /// Throws a `ReferenceError` if the stack is already disposed.
    fn ensure_pending(&self) -> JsResult<()> {
        if self.disposed {
            return Err(JsNativeError::reference()
                .with_message("the `DisposableStack` is already disposed")
                .into());
        }
        Ok(())
    }
}
