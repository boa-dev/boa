//! Boa's implementation of the global `DisposableStack` object.
//!
//! More information:
//!  - [TC39 proposal][spec]
//!
//! [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack-objects

use boa_gc::{Finalize, Gc, GcRefCell, Trace};
use boa_macros::JsData;

use crate::{
    Context, JsArgs, JsResult, JsString, JsSymbol, JsValue,
    builtins::{
        BuiltInBuilder, BuiltInConstructor, BuiltInObject, IntrinsicObject,
        explicit_resource_management::{
            DisposeCapability, DisposeHint, add_disposable_resource, create_adopt_closure,
            dispose_resources_sync,
        },
    },
    context::intrinsics::{Intrinsics, StandardConstructor, StandardConstructors},
    js_error, js_string,
    object::{JsObject, internal_methods::get_prototype_from_constructor},
    property::Attribute,
    realm::Realm,
    string::StaticJsStrings,
};

/// The `[[DisposableState]]` internal slot of a `DisposableStack`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Trace, Finalize)]
// Safety: this enum does not contain any traceable types.
#[boa_gc(unsafe_empty_trace)]
pub(crate) enum DisposableState {
    /// `~pending~`
    Pending,
    /// `~disposed~`
    Disposed,
}

/// The `DisposableStack` object.
#[derive(Debug, Trace, Finalize, JsData)]
pub(crate) struct DisposableStack {
    /// `[[DisposableState]]`
    state: DisposableState,
    /// `[[DisposeCapability]]`
    capability: Gc<GcRefCell<DisposeCapability>>,
}

impl IntrinsicObject for DisposableStack {
    fn init(realm: &Realm) {
        let attribute = Attribute::WRITABLE | Attribute::NON_ENUMERABLE | Attribute::CONFIGURABLE;

        let get_disposed = BuiltInBuilder::callable(realm, Self::get_disposed)
            .name(js_string!("get disposed"))
            .build();

        let dispose = BuiltInBuilder::callable(realm, Self::dispose)
            .name(js_string!("dispose"))
            .length(0)
            .build();

        BuiltInBuilder::from_standard_constructor::<Self>(realm)
            .method(Self::adopt, js_string!("adopt"), 2)
            .method(Self::defer, js_string!("defer"), 1)
            .property(js_string!("dispose"), dispose.clone(), attribute)
            .property(JsSymbol::dispose(), dispose, attribute)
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

impl BuiltInObject for DisposableStack {
    const NAME: JsString = StaticJsStrings::DISPOSABLE_STACK;
}

impl BuiltInConstructor for DisposableStack {
    const CONSTRUCTOR_ARGUMENTS: usize = 0;
    const PROTOTYPE_STORAGE_SLOTS: usize = 9;
    const CONSTRUCTOR_STORAGE_SLOTS: usize = 0;

    const STANDARD_CONSTRUCTOR: fn(&StandardConstructors) -> &StandardConstructor =
        StandardConstructors::disposable_stack;

    /// `DisposableStack ( )`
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
                TypeError: "cannot call `DisposableStack` constructor without new"
            ));
        }

        // 2. Let disposableStack be ? OrdinaryCreateFromConstructor(NewTarget, "%DisposableStack.prototype%", « [[DisposableState]], [[DisposeCapability]] »).
        let prototype = get_prototype_from_constructor(
            new_target,
            StandardConstructors::disposable_stack,
            context,
        )?;

        // 3. Set disposableStack.[[DisposableState]] to ~pending~.
        // 4. Set disposableStack.[[DisposeCapability]] to NewDisposeCapability().
        let stack = JsObject::from_proto_and_data_with_shared_shape(
            context.root_shape(),
            prototype,
            Self {
                state: DisposableState::Pending,
                capability: Gc::new(GcRefCell::new(DisposeCapability::new())),
            },
        )
        .upcast();

        // 5. Return disposableStack.
        Ok(stack.into())
    }
}

impl DisposableStack {
    /// `DisposableStack.prototype.adopt ( value, onDispose )`
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack.prototype.adopt
    pub(crate) fn adopt(
        this: &JsValue,
        args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If disposableStack.[[DisposableState]] is ~disposed~, throw a ReferenceError exception.
        let capability = {
            let stack = stack.borrow();
            if stack.data().state == DisposableState::Disposed {
                return Err(js_error!(
                    ReferenceError: "cannot add a resource to a disposed `DisposableStack`"
                ));
            }
            stack.data().capability.clone()
        };

        // 4. If IsCallable(onDispose) is false, throw a TypeError exception.
        let value = args.get_or_undefined(0).clone();
        let Some(on_dispose) = args.get_or_undefined(1).as_callable() else {
            return Err(js_error!(TypeError: "`onDispose` must be a function"));
        };

        // 5. Let closure be a new Abstract Closure with no parameters that captures value and
        //    onDispose and performs the following steps when called:
        //    a. Return ? Call(onDispose, undefined, « value »).
        // 6. Let F be CreateBuiltinFunction(closure, 0, "", « »).
        let closure = create_adopt_closure(value.clone(), on_dispose, context);

        // 7. Perform ? AddDisposableResource(disposableStack.[[DisposeCapability]], undefined, ~sync-dispose~, F).
        add_disposable_resource(
            &capability,
            JsValue::undefined(),
            DisposeHint::Sync,
            Some(closure.into()),
            context,
        )?;

        // 8. Return value.
        Ok(value)
    }

    /// `DisposableStack.prototype.defer ( onDispose )`
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack.prototype.defer
    pub(crate) fn defer(
        this: &JsValue,
        args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If disposableStack.[[DisposableState]] is ~disposed~, throw a ReferenceError exception.
        let capability = {
            let stack = stack.borrow();
            if stack.data().state == DisposableState::Disposed {
                return Err(js_error!(
                    ReferenceError: "cannot add a resource to a disposed `DisposableStack`"
                ));
            }
            stack.data().capability.clone()
        };

        // 4. If IsCallable(onDispose) is false, throw a TypeError exception.
        let Some(on_dispose) = args.get_or_undefined(0).as_callable() else {
            return Err(js_error!(TypeError: "`onDispose` must be a function"));
        };

        // 5. Perform ? AddDisposableResource(disposableStack.[[DisposeCapability]], undefined, ~sync-dispose~, onDispose).
        add_disposable_resource(
            &capability,
            JsValue::undefined(),
            DisposeHint::Sync,
            Some(on_dispose),
            context,
        )?;

        // 6. Return undefined.
        Ok(JsValue::undefined())
    }

    /// `DisposableStack.prototype.dispose ( )`
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack.prototype.dispose
    pub(crate) fn dispose(
        this: &JsValue,
        _args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        let resources = {
            let mut stack = stack.borrow_mut();

            // 3. If disposableStack.[[DisposableState]] is ~disposed~, return undefined.
            if stack.data().state == DisposableState::Disposed {
                return Ok(JsValue::undefined());
            }

            // 4. Set disposableStack.[[DisposableState]] to ~disposed~.
            let data = stack.data_mut();
            data.state = DisposableState::Disposed;

            // 5. Return DisposeResources(disposableStack.[[DisposeCapability]], NormalCompletion(undefined)).
            data.capability.borrow_mut().take()
        };

        dispose_resources_sync(resources, context)?;

        Ok(JsValue::undefined())
    }

    /// `get DisposableStack.prototype.disposed`
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-get-disposablestack.prototype.disposed
    pub(crate) fn get_disposed(
        this: &JsValue,
        _args: &[JsValue],
        _context: &mut Context,
    ) -> JsResult<JsValue> {
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If disposableStack.[[DisposableState]] is ~disposed~, return true.
        // 4. Otherwise, return false.
        Ok((stack.borrow().data().state == DisposableState::Disposed).into())
    }

    /// `DisposableStack.prototype.move ( )`
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack.prototype.move
    pub(crate) fn move_(
        this: &JsValue,
        _args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        let capability = {
            let mut stack = stack.borrow_mut();

            // 3. If disposableStack.[[DisposableState]] is ~disposed~, throw a ReferenceError exception.
            if stack.data().state == DisposableState::Disposed {
                return Err(js_error!(
                    ReferenceError: "cannot move a disposed `DisposableStack`"
                ));
            }

            // 6. Set newDisposableStack.[[DisposeCapability]] to disposableStack.[[DisposeCapability]].
            // 7. Set disposableStack.[[DisposeCapability]] to NewDisposeCapability().
            // 8. Set disposableStack.[[DisposableState]] to ~disposed~.
            let data = stack.data_mut();
            data.state = DisposableState::Disposed;

            std::mem::replace(
                &mut data.capability,
                Gc::new(GcRefCell::new(DisposeCapability::new())),
            )
        };

        // 4. Let newDisposableStack be ? OrdinaryCreateFromConstructor(%DisposableStack%, "%DisposableStack.prototype%", « [[DisposableState]], [[DisposeCapability]] »).
        // 5. Set newDisposableStack.[[DisposableState]] to ~pending~.
        let prototype = context
            .intrinsics()
            .constructors()
            .disposable_stack()
            .prototype();
        let new_stack = JsObject::from_proto_and_data_with_shared_shape(
            context.root_shape(),
            prototype,
            Self {
                state: DisposableState::Pending,
                capability,
            },
        )
        .upcast();

        // 9. Return newDisposableStack.
        Ok(new_stack.into())
    }

    /// `DisposableStack.prototype.use ( value )`
    ///
    /// [spec]: https://tc39.es/proposal-explicit-resource-management/#sec-disposablestack.prototype.use
    pub(crate) fn use_(
        this: &JsValue,
        args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 2. Perform ? RequireInternalSlot(disposableStack, [[DisposableState]]).
        let stack = this.require_internal_slot::<Self>()?;

        // 3. If disposableStack.[[DisposableState]] is ~disposed~, throw a ReferenceError exception.
        let capability = {
            let stack = stack.borrow();
            if stack.data().state == DisposableState::Disposed {
                return Err(js_error!(
                    ReferenceError: "cannot add a resource to a disposed `DisposableStack`"
                ));
            }
            stack.data().capability.clone()
        };

        // 4. Perform ? AddDisposableResource(disposableStack.[[DisposeCapability]], value, ~sync-dispose~).
        let value = args.get_or_undefined(0).clone();
        add_disposable_resource(&capability, value.clone(), DisposeHint::Sync, None, context)?;

        // 5. Return value.
        Ok(value)
    }
}
