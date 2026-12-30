//! Boa's implementation of the global `AsyncDisposableStack` object.
//!
//! More information:
//!  - [TC39 proposal][spec]
//!
//! [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-asyncdisposablestack-objects

use boa_gc::{Finalize, Gc, GcRefCell, Trace};
use boa_macros::JsData;

use crate::{
    Context, JsArgs, JsExpect, JsNativeError, JsResult, JsString, JsSymbol, JsValue,
    builtins::{
        BuiltInBuilder, BuiltInConstructor, BuiltInObject, IntrinsicObject,
        explicit_resource_management::{
            DisposeCapability, DisposeHint, add_disposable_resource, create_adopt_closure,
            dispose_resources_async,
        },
    },
    context::intrinsics::{Intrinsics, StandardConstructor, StandardConstructors},
    js_error, js_string,
    object::{JsObject, JsPromise, internal_methods::get_prototype_from_constructor},
    property::Attribute,
    realm::Realm,
    string::StaticJsStrings,
};

/// The `[[AsyncDisposableState]]` internal slot of an `AsyncDisposableStack`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Trace, Finalize)]
// Safety: this enum does not contain any traceable types.
#[boa_gc(unsafe_empty_trace)]
pub(crate) enum AsyncDisposableState {
    /// `~pending~`
    Pending,
    /// `~disposed~`
    Disposed,
}

/// The `AsyncDisposableStack` object.
#[derive(Debug, Trace, Finalize, JsData)]
pub(crate) struct AsyncDisposableStack {
    /// `[[AsyncDisposableState]]`
    state: AsyncDisposableState,
    /// `[[DisposeCapability]]`
    capability: Gc<GcRefCell<DisposeCapability>>,
}

impl IntrinsicObject for AsyncDisposableStack {
    fn init(realm: &Realm) {
        let attribute = Attribute::WRITABLE | Attribute::NON_ENUMERABLE | Attribute::CONFIGURABLE;

        let get_disposed = BuiltInBuilder::callable(realm, Self::get_disposed)
            .name(js_string!("get disposed"))
            .build();

        let dispose_async = BuiltInBuilder::callable(realm, Self::dispose_async)
            .name(js_string!("disposeAsync"))
            .length(0)
            .build();

        BuiltInBuilder::from_standard_constructor::<Self>(realm)
            .method(Self::adopt, js_string!("adopt"), 2)
            .method(Self::defer, js_string!("defer"), 1)
            .property(js_string!("disposeAsync"), dispose_async.clone(), attribute)
            .property(JsSymbol::async_dispose(), dispose_async, attribute)
            .method(Self::move_, js_string!("move"), 0)
            .method(Self::use_, js_string!("use"), 1)
            .accessor(
                js_string!("disposed"),
                Some(get_disposed),
                None,
                Attribute::CONFIGURABLE,
            )
            .property(
                JsSymbol::to_string_tag(),
                Self::NAME,
                Attribute::READONLY | Attribute::NON_ENUMERABLE | Attribute::CONFIGURABLE,
            )
            .build();
    }

    fn get(intrinsics: &Intrinsics) -> JsObject {
        Self::STANDARD_CONSTRUCTOR(intrinsics.constructors()).constructor()
    }
}

impl BuiltInObject for AsyncDisposableStack {
    const NAME: JsString = StaticJsStrings::ASYNC_DISPOSABLE_STACK;
}

impl BuiltInConstructor for AsyncDisposableStack {
    const CONSTRUCTOR_ARGUMENTS: usize = 0;
    const PROTOTYPE_STORAGE_SLOTS: usize = 9;
    const CONSTRUCTOR_STORAGE_SLOTS: usize = 0;

    const STANDARD_CONSTRUCTOR: fn(&StandardConstructors) -> &StandardConstructor =
        StandardConstructors::async_disposable_stack;

    /// `AsyncDisposableStack ( )`
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-asyncdisposablestack
    fn constructor(
        new_target: &JsValue,
        _args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. If NewTarget is undefined, throw a TypeError exception.
        if new_target.is_undefined() {
            return Err(js_error!(
                TypeError: "cannot call `AsyncDisposableStack` constructor without new"
            ));
        }

        // 2. Let asyncDisposableStack be ? OrdinaryCreateFromConstructor(NewTarget, "%AsyncDisposableStack.prototype%", « [[AsyncDisposableState]], [[DisposeCapability]] »).
        let prototype = get_prototype_from_constructor(
            new_target,
            StandardConstructors::async_disposable_stack,
            context,
        )?;

        // 3. Set asyncDisposableStack.[[AsyncDisposableState]] to ~pending~.
        // 4. Set asyncDisposableStack.[[DisposeCapability]] to NewDisposeCapability().
        let stack = JsObject::from_proto_and_data_with_shared_shape(
            context.root_shape(),
            prototype,
            Self {
                state: AsyncDisposableState::Pending,
                capability: Gc::new(GcRefCell::new(DisposeCapability::new())),
            },
        )
        .upcast();

        // 5. Return asyncDisposableStack.
        Ok(stack.into())
    }
}

impl AsyncDisposableStack {
    /// `AsyncDisposableStack.prototype.adopt ( value, onDisposeAsync )`
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-asyncdisposablestack.prototype.adopt
    pub(crate) fn adopt(
        this: &JsValue,
        args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 2. Perform ? RequireInternalSlot(asyncDisposableStack, [[AsyncDisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If asyncDisposableStack.[[AsyncDisposableState]] is ~disposed~, throw a ReferenceError exception.
        let capability = {
            let stack = stack.borrow();
            if stack.data().state == AsyncDisposableState::Disposed {
                return Err(js_error!(
                    ReferenceError: "cannot add a resource to a disposed `AsyncDisposableStack`"
                ));
            }
            stack.data().capability.clone()
        };

        // 4. If IsCallable(onDisposeAsync) is false, throw a TypeError exception.
        let value = args.get_or_undefined(0).clone();
        let Some(on_dispose_async) = args.get_or_undefined(1).as_callable() else {
            return Err(js_error!(TypeError: "`onDisposeAsync` must be a function"));
        };

        // 5. Let closure be a new Abstract Closure with no parameters that captures value and
        //    onDisposeAsync and performs the following steps when called:
        //    a. Return ? Call(onDisposeAsync, undefined, « value »).
        // 6. Let F be CreateBuiltinFunction(closure, 0, "", « »).
        let closure = create_adopt_closure(value.clone(), on_dispose_async, context);

        // 7. Perform ? AddDisposableResource(asyncDisposableStack.[[DisposeCapability]], undefined, ~async-dispose~, F).
        add_disposable_resource(
            &capability,
            JsValue::undefined(),
            DisposeHint::Async,
            Some(closure.into()),
            context,
        )?;

        // 8. Return value.
        Ok(value)
    }

    /// `AsyncDisposableStack.prototype.defer ( onDisposeAsync )`
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-asyncdisposablestack.prototype.defer
    pub(crate) fn defer(
        this: &JsValue,
        args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 2. Perform ? RequireInternalSlot(asyncDisposableStack, [[AsyncDisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If asyncDisposableStack.[[AsyncDisposableState]] is ~disposed~, throw a ReferenceError exception.
        let capability = {
            let stack = stack.borrow();
            if stack.data().state == AsyncDisposableState::Disposed {
                return Err(js_error!(
                    ReferenceError: "cannot add a resource to a disposed `AsyncDisposableStack`"
                ));
            }
            stack.data().capability.clone()
        };

        // 4. If IsCallable(onDisposeAsync) is false, throw a TypeError exception.
        let Some(on_dispose_async) = args.get_or_undefined(0).as_callable() else {
            return Err(js_error!(TypeError: "`onDisposeAsync` must be a function"));
        };

        // 5. Perform ? AddDisposableResource(asyncDisposableStack.[[DisposeCapability]], undefined, ~async-dispose~, onDisposeAsync).
        add_disposable_resource(
            &capability,
            JsValue::undefined(),
            DisposeHint::Async,
            Some(on_dispose_async),
            context,
        )?;

        // 6. Return undefined.
        Ok(JsValue::undefined())
    }

    /// `AsyncDisposableStack.prototype.disposeAsync ( )`
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-asyncdisposablestack.prototype.disposeAsync
    pub(crate) fn dispose_async(
        this: &JsValue,
        _args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 2. Let promiseCapability be ! NewPromiseCapability(%Promise%).
        let (promise, resolvers) = JsPromise::new_pending(context);

        // 3. If asyncDisposableStack does not have an [[AsyncDisposableState]] internal slot, then
        //    a. Perform ! Call(promiseCapability.[[Reject]], undefined, « a newly created TypeError object »).
        //    b. Return promiseCapability.[[Promise]].
        let Ok(stack) = this.require_internal_slot::<Self>() else {
            let error: JsValue = JsNativeError::typ()
                .with_message("`disposeAsync` called on an incompatible receiver")
                .into_opaque(context)
                .into();
            resolvers
                .reject
                .call(&JsValue::undefined(), &[error], context)
                .js_expect("default reject function cannot throw")?;

            return Ok(promise.into());
        };

        let resources = {
            let mut stack = stack.borrow_mut();

            // 4. If asyncDisposableStack.[[AsyncDisposableState]] is ~disposed~, then
            //    a. Perform ! Call(promiseCapability.[[Resolve]], undefined, « undefined »).
            //    b. Return promiseCapability.[[Promise]].
            if stack.data().state == AsyncDisposableState::Disposed {
                resolvers
                    .resolve
                    .call(&JsValue::undefined(), &[JsValue::undefined()], context)
                    .js_expect("default resolve function cannot throw")?;

                return Ok(promise.into());
            }

            // 5. Set asyncDisposableStack.[[AsyncDisposableState]] to ~disposed~.
            let data = stack.data_mut();
            data.state = AsyncDisposableState::Disposed;

            // 6. Let result be DisposeResources(asyncDisposableStack.[[DisposeCapability]], NormalCompletion(undefined)).
            data.capability.borrow_mut().take()
        };

        // 7. IfAbruptRejectPromise(result, promiseCapability).
        // 8. Perform ! Call(promiseCapability.[[Resolve]], undefined, « result »).
        // 9. Return promiseCapability.[[Promise]].
        if let Err(err) = dispose_resources_async(resources, resolvers.clone(), context) {
            let err = err.into_opaque(context)?;
            resolvers
                .reject
                .call(&JsValue::undefined(), &[err], context)
                .js_expect("default reject function cannot throw")?;
        }

        Ok(promise.into())
    }

    /// `get AsyncDisposableStack.prototype.disposed`
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-get-asyncdisposablestack.prototype.disposed
    pub(crate) fn get_disposed(
        this: &JsValue,
        _args: &[JsValue],
        _context: &mut Context,
    ) -> JsResult<JsValue> {
        // 2. Perform ? RequireInternalSlot(asyncDisposableStack, [[AsyncDisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If asyncDisposableStack.[[AsyncDisposableState]] is ~disposed~, return true.
        // 4. Otherwise, return false.
        Ok((stack.borrow().data().state == AsyncDisposableState::Disposed).into())
    }

    /// `AsyncDisposableStack.prototype.move ( )`
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-asyncdisposablestack.prototype.move
    pub(crate) fn move_(
        this: &JsValue,
        _args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 2. Perform ? RequireInternalSlot(asyncDisposableStack, [[AsyncDisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        let capability = {
            let mut stack = stack.borrow_mut();

            // 3. If asyncDisposableStack.[[AsyncDisposableState]] is ~disposed~, throw a ReferenceError exception.
            if stack.data().state == AsyncDisposableState::Disposed {
                return Err(js_error!(
                    ReferenceError: "cannot move a disposed `AsyncDisposableStack`"
                ));
            }

            // 6. Set newAsyncDisposableStack.[[DisposeCapability]] to asyncDisposableStack.[[DisposeCapability]].
            // 7. Set asyncDisposableStack.[[DisposeCapability]] to NewDisposeCapability().
            // 8. Set asyncDisposableStack.[[AsyncDisposableState]] to ~disposed~.
            let data = stack.data_mut();
            data.state = AsyncDisposableState::Disposed;

            std::mem::replace(
                &mut data.capability,
                Gc::new(GcRefCell::new(DisposeCapability::new())),
            )
        };

        // 4. Let newAsyncDisposableStack be ? OrdinaryCreateFromConstructor(%AsyncDisposableStack%, "%AsyncDisposableStack.prototype%", « [[AsyncDisposableState]], [[DisposeCapability]] »).
        // 5. Set newAsyncDisposableStack.[[AsyncDisposableState]] to ~pending~.
        let prototype = context
            .intrinsics()
            .constructors()
            .async_disposable_stack()
            .prototype();
        let new_stack = JsObject::from_proto_and_data_with_shared_shape(
            context.root_shape(),
            prototype,
            Self {
                state: AsyncDisposableState::Pending,
                capability,
            },
        )
        .upcast();

        // 9. Return newAsyncDisposableStack.
        Ok(new_stack.into())
    }

    /// `AsyncDisposableStack.prototype.use ( value )`
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-asyncdisposablestack.prototype.use
    pub(crate) fn use_(
        this: &JsValue,
        args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 2. Perform ? RequireInternalSlot(asyncDisposableStack, [[AsyncDisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If asyncDisposableStack.[[AsyncDisposableState]] is ~disposed~, throw a ReferenceError exception.
        let capability = {
            let stack = stack.borrow();
            if stack.data().state == AsyncDisposableState::Disposed {
                return Err(js_error!(
                    ReferenceError: "cannot add a resource to a disposed `AsyncDisposableStack`"
                ));
            }
            stack.data().capability.clone()
        };

        // 4. Perform ? AddDisposableResource(asyncDisposableStack.[[DisposeCapability]], value, ~async-dispose~).
        let value = args.get_or_undefined(0).clone();
        add_disposable_resource(
            &capability,
            value.clone(),
            DisposeHint::Async,
            None,
            context,
        )?;

        // 5. Return value.
        Ok(value)
    }
}
