//! Boa's implementation of the explicit resource management built-ins.
//!
//! More information:
//!  - [TC39 proposal][spec]
//!
//! [spec]: https://tc39.es/proposal-explicit-resource-management/

mod async_disposable_stack;
mod disposable_stack;

#[cfg(test)]
mod tests;

pub(crate) use async_disposable_stack::AsyncDisposableStack;
pub(crate) use disposable_stack::DisposableStack;

use boa_gc::{Finalize, Gc, GcRefCell, Trace};

use crate::{
    Context, JsArgs, JsError, JsExpect, JsNativeError, JsObject, JsResult, JsSymbol, JsValue,
    builtins::{Promise, SuppressedError, promise::ResolvingFunctions},
    js_string,
    native_function::NativeFunction,
    object::{FunctionObjectBuilder, JsFunction, JsPromise},
    vm::CompletionRecord,
};

/// The `[[Hint]]` field of a `DisposableResource` Record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Trace, Finalize)]
// Safety: this enum does not contain any traceable types.
#[boa_gc(unsafe_empty_trace)]
pub(crate) enum DisposeHint {
    /// `~sync-dispose~`
    Sync,
    /// `~async-dispose~`
    Async,
}

/// A `DisposableResource` Record.
#[derive(Debug, Trace, Finalize)]
pub(crate) struct DisposableResource {
    /// `[[ResourceValue]]`
    value: JsValue,
    /// `[[Hint]]`
    hint: DisposeHint,
    /// `[[DisposeMethod]]`
    method: Option<JsObject>,
}

/// A `DisposeCapability` Record.
#[derive(Debug, Default, Trace, Finalize)]
pub(crate) struct DisposeCapability {
    /// `[[DisposableResourceStack]]`
    stack: Vec<DisposableResource>,
}

impl DisposeCapability {
    /// `NewDisposeCapability ( )`
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Takes the `[[DisposableResourceStack]]` of this capability, leaving it empty.
    pub(crate) fn take(&mut self) -> Vec<DisposableResource> {
        std::mem::take(&mut self.stack)
    }

    /// Appends a resource to the `[[DisposableResourceStack]]` of this capability.
    pub(crate) fn push(&mut self, resource: DisposableResource) {
        self.stack.push(resource);
    }
}

/// Captures of the function created by `GetDisposeMethod` for an `~async-dispose~` hint.
#[derive(Debug, Trace, Finalize)]
struct SyncDisposeMethod {
    method: JsObject,
}

/// Creates the `adopt` wrapper closure that calls `on_dispose(value)` with `undefined` receiver.
pub(crate) fn create_adopt_closure(
    value: JsValue,
    on_dispose: JsObject,
    context: &Context,
) -> JsFunction {
    NativeFunction::from_copy_closure_with_captures(
        |_this, _args, captures: &(JsValue, JsObject), context| {
            captures.1.call(
                &JsValue::undefined(),
                std::slice::from_ref(&captures.0),
                context,
            )
        },
        (value, on_dispose),
    )
    .to_js_function(context.realm())
}

/// `AddDisposableResource ( disposeCapability, V, hint [ , method ] )`
///
/// # Errors
///
/// Throws a `TypeError` if `value` is not an object or if it does not have a usable dispose
/// method.
pub(crate) fn add_disposable_resource(
    capability: &GcRefCell<DisposeCapability>,
    value: JsValue,
    hint: DisposeHint,
    method: Option<JsObject>,
    context: &mut Context,
) -> JsResult<()> {
    let resource = if let Some(method) = method {
        // Assert: V is undefined.
        if !method.is_callable() {
            return Err(JsNativeError::typ()
                .with_message("dispose method is not callable")
                .into());
        }

        DisposableResource {
            value: JsValue::undefined(),
            hint,
            method: Some(method),
        }
    } else if value.is_null_or_undefined() {
        // A nullish value is only recorded for `~async-dispose~`, since the disposal still has to
        // await before it continues.
        if hint == DisposeHint::Sync {
            return Ok(());
        }

        DisposableResource {
            value: JsValue::undefined(),
            hint,
            method: None,
        }
    } else {
        if !value.is_object() {
            return Err(JsNativeError::typ()
                .with_message("value is not an object")
                .into());
        }

        let Some(method) = get_dispose_method(&value, hint, context)? else {
            return Err(JsNativeError::typ()
                .with_message("value does not have a dispose method")
                .into());
        };

        DisposableResource {
            value,
            hint,
            method: Some(method),
        }
    };

    capability.borrow_mut().push(resource);

    Ok(())
}

/// `GetDisposeMethod ( V, hint )`
///
/// # Errors
///
/// Throws a `TypeError` if the dispose property of `value` is not callable.
fn get_dispose_method(
    value: &JsValue,
    hint: DisposeHint,
    context: &mut Context,
) -> JsResult<Option<JsObject>> {
    // 1. If hint is ~async-dispose~, then
    if hint == DisposeHint::Async {
        // a. Let method be ? GetMethod(V, @@asyncDispose).
        let method = value.get_method(JsSymbol::async_dispose(), context)?;

        // b. If method is undefined, then
        if method.is_some() {
            return Ok(method);
        }

        // i. Set method to ? GetMethod(V, @@dispose).
        let Some(method) = value.get_method(JsSymbol::dispose(), context)? else {
            return Ok(None);
        };

        // ii. If method is not undefined, then
        //     1. Let closure be a new Abstract Closure that calls `method` and always returns a
        //        promise, so that its result is never awaited synchronously.
        let closure = NativeFunction::from_copy_closure_with_captures(
            |this, _args, captures: &SyncDisposeMethod, context| {
                // b. Let promiseCapability be ! NewPromiseCapability(%Promise%).
                let (promise, resolvers) = JsPromise::new_pending(context);

                // c. Let result be Completion(Call(method, O)).
                // d. IfAbruptRejectPromise(result, promiseCapability).
                match captures.method.call(this, &[], context) {
                    Ok(_) => {
                        // e. Perform ? Call(promiseCapability.[[Resolve]], undefined, « undefined »).
                        resolvers
                            .resolve
                            .call(&JsValue::undefined(), &[JsValue::undefined()], context)
                            .js_expect("default resolve function cannot throw")?;
                    }
                    Err(err) => {
                        let err = err.into_opaque(context)?;
                        resolvers
                            .reject
                            .call(&JsValue::undefined(), &[err], context)
                            .js_expect("default reject function cannot throw")?;
                    }
                }

                // f. Return promiseCapability.[[Promise]].
                Ok(promise.into())
            },
            SyncDisposeMethod { method },
        )
        .to_js_function(context.realm());

        return Ok(Some(closure.into()));
    }

    // 2. Else, let method be ? GetMethod(V, @@dispose).
    value.get_method(JsSymbol::dispose(), context)
}

/// Merges `error` into the throw completion of `state`, wrapping both in a `SuppressedError` if
/// the completion was already a throw completion.
fn merge_error(state: &GcRefCell<AsyncDisposeState>, error: JsValue, context: &mut Context) {
    let previous = state.borrow_mut().completion.take();

    let completion = match previous {
        None => error,
        Some(previous) => SuppressedError::create_for_disposal(error, previous, context).into(),
    };

    state.borrow_mut().completion = Some(completion);
}

/// `DisposeResources ( disposeCapability, completion )` for a stack of resources that can only
/// contain `~sync-dispose~` resources.
pub(crate) fn dispose_resources_sync(
    resources: Vec<DisposableResource>,
    context: &mut Context,
) -> JsResult<()> {
    let mut completion: Option<JsValue> = None;

    // 1. For each resource of disposeCapability.[[DisposableResourceStack]], in reverse list order, do
    for resource in resources.into_iter().rev() {
        let Some(ref method) = resource.method else {
            continue;
        };

        // a. Let result be Completion(Call(method, value)).
        if let Err(err) = method.call(&resource.value, &[], context) {
            let err = err.into_opaque(context)?;

            // b. If result is a throw completion, then
            //    i. If completion is a throw completion, then
            //       1. Let error be a newly created SuppressedError object.
            completion = Some(match completion {
                None => err,
                Some(previous) => {
                    SuppressedError::create_for_disposal(err, previous, context).into()
                }
            });
        }
    }

    match completion {
        Some(error) => Err(JsError::from_opaque(error)),
        None => Ok(()),
    }
}

/// The phase of the asynchronous disposal of a `DisposeCapability`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Trace, Finalize)]
// Safety: this enum does not contain any traceable types.
#[boa_gc(unsafe_empty_trace)]
enum DisposePhase {
    /// The next resource of the stack must be processed.
    Loop,
    /// Resumed from `Await(undefined)`; `pending` must be disposed before continuing.
    DisposingPending,
    /// Resumed from awaiting the result of an asynchronous dispose method.
    AwaitingResult,
    /// Every resource of the stack has been disposed.
    Done,
}

/// The state of the asynchronous disposal of a `DisposeCapability`.
#[derive(Debug, Trace, Finalize)]
struct AsyncDisposeState {
    /// The resources that still have to be disposed.
    stack: Vec<DisposableResource>,
    /// The resource that has to be disposed after an `Await(undefined)`.
    pending: Option<DisposableResource>,
    /// The completion of the disposal, if it is a throw completion.
    completion: Option<JsValue>,
    /// `needsAwait`
    needs_await: bool,
    /// `hasAwaited`
    has_awaited: bool,
    /// The phase of the disposal.
    phase: DisposePhase,
    /// The resolving functions of the promise returned by `disposeAsync`.
    resolvers: ResolvingFunctions,
}

/// Captures of the functions that resume the asynchronous disposal.
#[derive(Debug, Trace, Finalize)]
struct DisposalContinuation {
    state: Gc<GcRefCell<AsyncDisposeState>>,
}

/// `DisposeResources ( disposeCapability, completion )` for a stack of resources that can contain
/// `~async-dispose~` resources.
///
/// Starts the disposal of `resources`, settling `resolvers` when every resource has been disposed.
pub(crate) fn dispose_resources_async(
    resources: Vec<DisposableResource>,
    resolvers: ResolvingFunctions,
    context: &mut Context,
) -> JsResult<()> {
    let state = Gc::new(GcRefCell::new(AsyncDisposeState {
        stack: resources,
        pending: None,
        completion: None,
        needs_await: false,
        has_awaited: false,
        phase: DisposePhase::Loop,
        resolvers,
    }));

    if let Some(promise) = advance(
        &state,
        CompletionRecord::Normal(JsValue::undefined()),
        context,
    )? {
        await_then_continue(&promise, &state, context);
    }

    Ok(())
}

/// Creates a resolved `%Promise%` with `undefined` for `! Await(undefined)`.
fn resolved_undefined_promise(context: &mut Context) -> JsResult<JsPromise> {
    let (promise, resolvers) = JsPromise::new_pending(context);
    resolvers
        .resolve
        .call(&JsValue::undefined(), &[JsValue::undefined()], context)
        .js_expect("default resolve function cannot throw")?;
    Ok(promise)
}

/// Awaits `promise` and continues the disposal of the resources afterwards.
fn await_then_continue(
    promise: &JsPromise,
    state: &Gc<GcRefCell<AsyncDisposeState>>,
    context: &mut Context,
) {
    let on_fulfilled = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_this, args, captures: &DisposalContinuation, context| {
                let value = args.get_or_undefined(0).clone();

                resume(captures, CompletionRecord::Normal(value), context)
            },
            DisposalContinuation {
                state: state.clone(),
            },
        ),
    )
    .name(js_string!())
    .length(1)
    .build();

    let on_rejected = FunctionObjectBuilder::new(
        context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_this, args, captures: &DisposalContinuation, context| {
                let reason = args.get_or_undefined(0).clone();

                resume(
                    captures,
                    CompletionRecord::Throw(JsError::from_opaque(reason)),
                    context,
                )
            },
            DisposalContinuation {
                state: state.clone(),
            },
        ),
    )
    .name(js_string!())
    .length(1)
    .build();

    Promise::perform_promise_then(
        promise,
        Some(on_fulfilled),
        Some(on_rejected),
        None,
        context,
    );
}

/// Resumes the disposal of the resources after an awaited value settles.
fn resume(
    captures: &DisposalContinuation,
    completion: CompletionRecord,
    context: &mut Context,
) -> JsResult<JsValue> {
    if let Some(promise) = advance(&captures.state, completion, context)? {
        await_then_continue(&promise, &captures.state, context);
    }

    Ok(JsValue::undefined())
}

/// Performs `DisposeResources` until a value has to be awaited.
///
/// Returns the promise to await, if the disposal is not complete yet.
fn advance(
    state: &Gc<GcRefCell<AsyncDisposeState>>,
    completion: CompletionRecord,
    context: &mut Context,
) -> JsResult<Option<JsPromise>> {
    let mut completion = Some(completion);

    loop {
        let phase = state.borrow().phase;

        match phase {
            DisposePhase::Loop => {
                let Some(resource) = state.borrow_mut().stack.pop() else {
                    // 4. If needsAwait is true and hasAwaited is false, then
                    //    a. Perform ! Await(undefined).
                    let needs_await = {
                        let mut state = state.borrow_mut();
                        let needs_await = state.needs_await && !state.has_awaited;
                        state.needs_await = false;
                        needs_await
                    };

                    if needs_await {
                        state.borrow_mut().phase = DisposePhase::Done;

                        return resolved_undefined_promise(context).map(Some);
                    }

                    return finish(state, context).map(|()| None);
                };

                // If hint is ~sync-dispose~ and needsAwait is true and hasAwaited is false, then
                //   a. Perform ! Await(undefined).
                //   b. Set needsAwait to false.
                //   c. Set hasAwaited to true.
                let mut resource = Some(resource);
                let await_before_dispose = {
                    let mut state = state.borrow_mut();

                    let is_sync = resource
                        .as_ref()
                        .is_some_and(|resource| resource.hint == DisposeHint::Sync);

                    if is_sync && state.needs_await && !state.has_awaited {
                        state.needs_await = false;
                        state.pending = resource.take();
                        state.phase = DisposePhase::DisposingPending;
                        true
                    } else {
                        false
                    }
                };

                if await_before_dispose {
                    return resolved_undefined_promise(context).map(Some);
                }

                let resource = resource.expect("resource should still be present");

                if let Some(promise) = dispose_resource(&resource, state, context)? {
                    return Ok(Some(promise));
                }
            }
            DisposePhase::DisposingPending => {
                let resource = {
                    let mut state = state.borrow_mut();
                    state.phase = DisposePhase::Loop;
                    state.has_awaited = true;
                    state.pending.take()
                };

                if let Some(resource) = resource
                    && let Some(promise) = dispose_resource(&resource, state, context)?
                {
                    return Ok(Some(promise));
                }
            }
            DisposePhase::AwaitingResult => {
                let awaited = completion
                    .take()
                    .unwrap_or(CompletionRecord::Normal(JsValue::undefined()));

                {
                    let mut state = state.borrow_mut();
                    state.phase = DisposePhase::Loop;
                    state.has_awaited = true;
                }

                if let CompletionRecord::Throw(err) = awaited {
                    let err = err.into_opaque(context)?;
                    merge_error(state, err, context);
                }
            }
            DisposePhase::Done => return finish(state, context).map(|()| None),
        }
    }
}

/// `Dispose ( V, hint, method )`, returning the promise to await, if any.
fn dispose_resource(
    resource: &DisposableResource,
    state: &GcRefCell<AsyncDisposeState>,
    context: &mut Context,
) -> JsResult<Option<JsPromise>> {
    // 1. If method is undefined, let result be undefined.
    let Some(ref method) = resource.method else {
        // NOTE: This can only indicate a case where either `null` or `undefined` was the
        //       initialized value of an `await using` declaration.
        state.borrow_mut().needs_await = true;

        return Ok(None);
    };

    // 2. Else, let result be Completion(Call(method, V)).
    match method.call(&resource.value, &[], context) {
        Ok(value) => {
            // 3. If hint is ~async-dispose~, then
            //    a. Set result to Completion(Await(result)).
            //    b. Set hasAwaited to true.
            if resource.hint == DisposeHint::Async {
                let promise = match Promise::promise_resolve(
                    &context.intrinsics().constructors().promise().constructor(),
                    value,
                    context,
                ) {
                    Ok(obj) => obj
                        .require_internal_slot::<Promise>()
                        .js_expect("%Promise% constructor must return a `Promise` object")?,
                    Err(err) => {
                        state.borrow_mut().has_awaited = true;
                        let err = err.into_opaque(context)?;
                        merge_error(state, err, context);
                        return Ok(None);
                    }
                };

                state.borrow_mut().phase = DisposePhase::AwaitingResult;

                Ok(Some(promise.into()))
            } else {
                Ok(None)
            }
        }
        // 4. If result is a throw completion, then
        Err(err) => {
            let err = err.into_opaque(context)?;
            merge_error(state, err, context);

            Ok(None)
        }
    }
}

/// Settles the promise returned by `disposeAsync` with the completion of the disposal.
fn finish(state: &GcRefCell<AsyncDisposeState>, context: &mut Context) -> JsResult<()> {
    let (completion, resolvers) = {
        let mut state = state.borrow_mut();
        state.phase = DisposePhase::Done;
        (state.completion.take(), state.resolvers.clone())
    };

    match completion {
        None => {
            resolvers
                .resolve
                .call(&JsValue::undefined(), &[JsValue::undefined()], context)
                .js_expect("default resolve function cannot throw")?;
        }
        Some(error) => {
            resolvers
                .reject
                .call(&JsValue::undefined(), &[error], context)
                .js_expect("default reject function cannot throw")?;
        }
    }

    Ok(())
}
