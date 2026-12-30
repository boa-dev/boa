//! Boa's wrappers for native Rust functions to be compatible with ECMAScript calls.
//!
//! [`NativeFunction`] is the main type of this module, providing APIs to create native callables
//! from native Rust functions and closures.

use std::rc::Rc;

use boa_gc::{Finalize, Gc, Root, RootHandle, Trace, custom_trace, unsize};
use boa_string::JsString;

use crate::handles::{IntoRaw, IntoRooted, NativeAsyncJob, root_args, unroot};
use crate::object::internal_methods::InternalMethodCallContext;
use crate::value::JsVariant;
use crate::{
    Context,
    builtins::{OrdinaryObject, function::ConstructorKind},
    context::intrinsics::internal::StandardConstructors,
    error::internal::{JsNativeError, JsResult},
    object::{
        FunctionObjectBuilder, JsData, JsFunction,
        internal::JsObject,
        internal_methods::{
            CallValue, InternalObjectMethods, ORDINARY_INTERNAL_METHODS,
            get_prototype_from_constructor,
        },
    },
    realm::internal::Realm,
    value::internal::JsValue,
    vm::{native_frames::NativeEntry, restore_frame_depth_on_drop},
};
use smallvec::SmallVec;
use std::cell::RefCell;

mod continuation;

pub(crate) use continuation::{CoroutineBranch, CoroutineState, NativeCoroutine};
/// A native function over rooted handles: it receives `this` and its
/// arguments rooted and returns a rooted result.
///
/// Calling one from JavaScript roots `this` and the arguments before the
/// function runs, and unroots the result after it returns.
pub type NativeFunctionPointer =
    fn(&crate::JsValue, &[crate::JsValue], &mut Context) -> crate::JsResult<crate::JsValue>;

pub(crate) fn call_rooted_fn(
    function: NativeFunctionPointer,
    this: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let this = this.root(context);
    let args = root_args(args, context);
    let result = function(&this, &args, context);
    unroot(result, context)
}

/// The required signature for all native built-in function pointers.
///
/// # Arguments
///
/// - The first argument represents the `this` variable of every ECMAScript function.
///
/// - The second argument represents the list of all arguments passed to the function.
///
/// - The last argument is the engine [`Context`].
pub(crate) type InternalNativeFunctionPointer =
    fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>;

pub(crate) trait TraceableClosure: Trace {
    fn call(&self, this: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue>;
}

#[derive(Trace, Finalize)]
struct Closure<F, T>
where
    F: Fn(&JsValue, &[JsValue], &T, &mut Context) -> JsResult<JsValue>,
    T: Trace,
{
    // SAFETY: `NativeFunction`'s safe API ensures only `Copy` closures are stored; its unsafe API,
    // on the other hand, explains the invariants to hold in order for this to be safe, shifting
    // the responsibility to the caller.
    #[unsafe_ignore_trace]
    f: F,
    captures: T,
}

impl<F, T> TraceableClosure for Closure<F, T>
where
    F: Fn(&JsValue, &[JsValue], &T, &mut Context) -> JsResult<JsValue>,
    T: Trace,
{
    fn call(&self, this: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
        (self.f)(this, args, &self.captures, context)
    }
}

#[derive(Clone, Debug, Finalize)]
/// The data of an object containing a `NativeFunction`.
pub struct NativeFunctionObject {
    /// The rust function.
    pub(crate) f: NativeFunction,

    /// JavaScript name of the function.
    pub(crate) name: JsString,

    /// The kind of the function constructor if it is a constructor.
    pub(crate) constructor: Option<ConstructorKind>,

    /// The [`Realm`] in which the function is defined, or `None` if the realm is uninitialized.
    pub(crate) realm: Option<Realm>,
}

// SAFETY: this traces all fields that need to be traced by the GC.
unsafe impl Trace for NativeFunctionObject {
    custom_trace!(this, mark, needs_finalize: <NativeFunction as Trace>::needs_finalize()
        || <Option<Realm> as Trace>::needs_finalize(), {
        mark(&this.f);
        mark(&this.realm);
    });
}

impl JsData for NativeFunctionObject {
    fn internal_methods(&self) -> &'static InternalObjectMethods {
        static FUNCTION: InternalObjectMethods = InternalObjectMethods {
            __call__: native_function_call,
            ..ORDINARY_INTERNAL_METHODS
        };

        static CONSTRUCTOR: InternalObjectMethods = InternalObjectMethods {
            __call__: native_function_call,
            __construct__: native_function_construct,
            ..ORDINARY_INTERNAL_METHODS
        };

        if self.constructor.is_some() {
            &CONSTRUCTOR
        } else {
            &FUNCTION
        }
    }

    fn type_name() -> &'static str
    where
        Self: Sized,
    {
        "NativeFunctionObject"
    }
}

/// A Rust function or closure callable from JavaScript, over rooted
/// handles.
///
/// The function receives `this` and its arguments as rooted [`JsValue`](crate::JsValue)s
/// and returns a rooted result. A closure's captures live on the GC heap
/// once the function is created: a handle among them must be a
/// [`Traced`](super::Traced), which the closure roots with
/// [`Traced::root`](super::Traced::root) to use it.
///
/// The `NativeFunction` itself is a root: holding one keeps its closure and
/// captures alive and follows them when compaction moves them.
///
/// ```
/// # use boa_engine::{
/// #     Context, Finalize, JsArgs, JsObject, JsResult, JsValue, NativeFunction, Trace, Traced,
/// #     js_string,
/// # };
/// #[derive(Trace, Finalize)]
/// struct Captures {
///     counter: Traced<JsObject>,
/// }
///
/// # fn main() -> JsResult<()> {
/// let context = &mut Context::default();
/// let counter = JsObject::with_null_proto(context);
/// counter.set(js_string!("n"), 0, true, context)?;
///
/// let add = NativeFunction::from_copy_closure_with_captures(
///     context,
///     |_, args, captures, context| {
///         let counter = captures.counter.root(context);
///         let n = counter.get(js_string!("n"), context)?.to_i32(context)?;
///         let step = args.get_or_undefined(0).to_i32(context)?;
///         counter.set(js_string!("n"), n + step, true, context)?;
///         Ok(JsValue::undefined())
///     },
///     Captures { counter: Traced::new(&counter, context) },
/// );
///
/// add.call(&JsValue::undefined(), &[JsValue::from(5)], context)?;
/// assert_eq!(counter.get(js_string!("n"), context)?, 5.into());
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Finalize)]
pub struct NativeFunction {
    pub(crate) inner: Inner,
}

#[derive(Clone)]
pub(crate) enum Inner {
    PointerFn(InternalNativeFunctionPointer),
    RootedFn(NativeFunctionPointer),
    Closure(Gc<'static, dyn TraceableClosure>),
    /// A closure on the heap, kept by its typed root: never stored on the
    /// heap, which holds the `Closure` form instead.
    Rooted(Rc<dyn RootedClosure>),
}

// Manual implementation because deriving `Trace` triggers the `single_use_lifetimes` lint.
// SAFETY: Only closures can contain `Trace` captures, so this implementation is safe.
unsafe impl Trace for NativeFunction {
    custom_trace!(this, mark,
        needs_finalize: <Gc<'static, dyn TraceableClosure> as Trace>::needs_finalize(), {
        if let Inner::Closure(c) = &this.inner {
            mark(c);
        }
    });
}

impl std::fmt::Debug for NativeFunction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeFunction").finish_non_exhaustive()
    }
}

impl NativeFunction {
    /// Creates a `NativeFunction` from a function over rooted handles.
    pub(crate) const fn from_rooted_fn_ptr(function: NativeFunctionPointer) -> Self {
        Self {
            inner: Inner::RootedFn(function),
        }
    }

    pub(crate) unsafe fn rooted_closure<F, T>(
        context: &Context,
        closure: F,
        captures: T,
    ) -> Rc<dyn RootedClosure>
    where
        F: Fn(&JsValue, &[JsValue], &T, &mut Context) -> JsResult<JsValue> + 'static,
        T: Trace + 'static,
    {
        let closure = context.mc().alloc(Closure {
            f: closure,
            captures,
        });
        Rc::new(context.mc().root(closure))
    }
    /// Creates a `NativeFunction` from a function returning a [`Future`]-like.
    ///
    /// The returned `NativeFunction` will return an ECMAScript `Promise` that will be fulfilled
    /// or rejected when the returned `Future` completes.
    ///
    /// If you only need to convert a `Future`-like into a [`JsPromise`](crate::object::builtins::JsPromise), see
    /// [`JsPromise::from_async_fn`](crate::object::builtins::JsPromise::from_async_fn).
    ///
    /// # Examples
    ///
    /// ```
    /// # use std::cell::RefCell;
    /// # use boa_engine::{
    /// #   JsValue,
    /// #   Context,
    /// #   JsResult,
    /// #   NativeFunction,
    /// #   JsArgs,
    /// # };
    /// async fn test(
    ///     _this: &JsValue,
    ///     args: &[JsValue],
    ///     context: &RefCell<&mut Context>,
    /// ) -> JsResult<JsValue> {
    ///     let arg = args.get_or_undefined(0).clone();
    ///     std::future::ready(()).await;
    ///     let value = arg.to_u32(&mut context.borrow_mut())?;
    ///     Ok(JsValue::from(value * 2))
    /// }
    /// let context = &mut Context::default();
    /// NativeFunction::from_async_fn(context, test);
    /// ```
    pub fn from_async_fn<F>(context: &Context, f: F) -> Self
    where
        F: AsyncFn(
                &crate::JsValue,
                &[crate::JsValue],
                &RefCell<&mut Context>,
            ) -> crate::JsResult<crate::JsValue>
            + Copy
            + 'static,
    {
        Self::from_copy_closure(context, move |this, args, context| {
            let (promise, resolvers) = crate::JsPromise::new_pending(context);
            let this = this.clone();
            let args = args.to_vec();
            let job = NativeAsyncJob::new(async move |context| {
                let result = f(&this, &args, context).await;
                let context = &mut context.borrow_mut();
                match result {
                    Ok(value) => {
                        resolvers
                            .resolve
                            .call(&crate::JsValue::undefined(), &[value], context)
                    }
                    Err(err) => {
                        let reason = err.into_opaque(context)?;
                        resolvers
                            .reject
                            .call(&crate::JsValue::undefined(), &[reason], context)
                    }
                }
            });
            context.internal_enqueue_job(job.into());
            Ok(promise.into())
        })
    }

    pub(crate) fn raw(&self) -> Self {
        match &self.inner {
            Inner::Rooted(closure) => closure.function(),
            _ => self.clone(),
        }
    }

    pub(crate) fn raw_in(&self, context: &Context) -> Self {
        if let Inner::Rooted(closure) = &self.inner {
            let _ = closure.handle().get_in(context.mc());
        }
        self.raw()
    }
}

impl IntoRaw for NativeFunction {
    type Raw = Self;

    fn into_raw(&self, context: &Context) -> Self {
        self.raw_in(context)
    }
}

pub(crate) trait RootedClosure {
    fn handle(&self) -> &RootHandle;

    /// The closure as a `NativeFunction`. Valid until the next collection,
    /// which may move the closure.
    fn function(&self) -> NativeFunction;
}

impl<F, T> RootedClosure for Root<'static, Closure<F, T>>
where
    F: Fn(&JsValue, &[JsValue], &T, &mut Context) -> JsResult<JsValue> + 'static,
    T: Trace + 'static,
{
    fn handle(&self) -> &RootHandle {
        self.as_handle()
    }

    fn function(&self) -> NativeFunction {
        let closure = unsize!(self.get_detached() => dyn TraceableClosure);
        NativeFunction {
            inner: Inner::Closure(closure),
        }
    }
}

impl NativeFunction {
    /// Creates a `NativeFunction` from a function pointer.
    #[inline]
    #[must_use]
    pub const fn from_fn_ptr(function: NativeFunctionPointer) -> Self {
        Self::from_rooted_fn_ptr(function)
    }

    /// Creates a `NativeFunction` from a function pointer.
    #[inline]
    pub(crate) fn internal_from_fn_ptr(function: InternalNativeFunctionPointer) -> Self {
        Self {
            inner: Inner::PointerFn(function),
        }
    }

    /// Creates a `NativeFunction` from a `Copy` closure.
    pub fn from_copy_closure<F>(context: &Context, closure: F) -> Self
    where
        F: Fn(&crate::JsValue, &[crate::JsValue], &mut Context) -> crate::JsResult<crate::JsValue>
            + Copy
            + 'static,
    {
        // SAFETY: safe code cannot give a closure an unrooted handle into
        // this heap: the engine hands out only rooted and traced ones, and
        // the other source, `boa_gc::GcContext::mc`, is `unsafe` and forbids
        // carrying its handles into another heap.
        unsafe { Self::from_closure(context, closure) }
    }

    /// Creates a `NativeFunction` from a `Copy` closure.
    pub(crate) fn internal_from_copy_closure<F>(
        mc: &boa_gc::MutationContext<'static>,
        closure: F,
    ) -> Self
    where
        F: Fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue> + Copy + 'static,
    {
        // SAFETY: The `Copy` bound ensures there are no traceable types inside the closure.
        unsafe { Self::internal_from_closure(mc, closure) }
    }

    /// Creates a `NativeFunction` from a `Copy` closure and a list of traceable captures.
    pub fn from_copy_closure_with_captures<F, T>(context: &Context, closure: F, captures: T) -> Self
    where
        F: Fn(
                &crate::JsValue,
                &[crate::JsValue],
                &T,
                &mut Context,
            ) -> crate::JsResult<crate::JsValue>
            + Copy
            + 'static,
        T: Trace + 'static,
    {
        // SAFETY: as in `from_copy_closure`.
        unsafe { Self::from_closure_with_captures(context, closure, captures) }
    }

    pub(crate) fn internal_from_copy_closure_with_captures<F, T>(
        mc: &boa_gc::MutationContext<'static>,
        closure: F,
        captures: T,
    ) -> Self
    where
        F: Fn(&JsValue, &[JsValue], &T, &mut Context) -> JsResult<JsValue> + Copy + 'static,
        T: Trace + 'static,
    {
        // SAFETY: The `Copy` bound ensures there are no traceable types inside the closure.
        unsafe { Self::internal_from_closure_with_captures(mc, closure, captures) }
    }

    /// Creates a new `NativeFunction` from a closure.
    ///
    /// # Safety
    ///
    /// Passing a closure that contains a captured variable that needs to be traced by the garbage
    /// collector could cause an use after free, memory corruption or other kinds of **Undefined
    /// Behaviour**. See <https://github.com/Manishearth/rust-gc/issues/50> for a technical explanation
    /// on why that is the case.
    pub unsafe fn from_closure<F>(context: &Context, closure: F) -> Self
    where
        F: Fn(&crate::JsValue, &[crate::JsValue], &mut Context) -> crate::JsResult<crate::JsValue>
            + 'static,
    {
        // SAFETY: the caller upholds the contract.
        unsafe {
            Self::from_closure_with_captures(
                context,
                move |this, args, (), context| closure(this, args, context),
                (),
            )
        }
    }

    /// Creates a new `NativeFunction` from a closure.
    ///
    /// # Safety
    ///
    /// Passing a closure that contains a captured variable that needs to be traced by the garbage
    /// collector could cause an use after free, memory corruption or other kinds of **Undefined
    /// Behaviour**. See <https://github.com/Manishearth/rust-gc/issues/50> for a technical explanation
    /// on why that is the case.
    pub(crate) unsafe fn internal_from_closure<F>(
        mc: &boa_gc::MutationContext<'static>,
        closure: F,
    ) -> Self
    where
        F: Fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue> + 'static,
    {
        // SAFETY: The caller must ensure the invariants of the closure hold.
        unsafe {
            Self::internal_from_closure_with_captures(
                mc,
                move |this, args, (), context| closure(this, args, context),
                (),
            )
        }
    }

    /// Create a new `NativeFunction` from a closure and a list of traceable captures.
    ///
    /// # Safety
    ///
    /// Passing a closure that contains a captured variable that needs to be traced by the garbage
    /// collector could cause an use after free, memory corruption or other kinds of **Undefined
    /// Behaviour**. See <https://github.com/Manishearth/rust-gc/issues/50> for a technical explanation
    /// on why that is the case.
    pub unsafe fn from_closure_with_captures<F, T>(
        context: &Context,
        closure: F,
        captures: T,
    ) -> Self
    where
        F: Fn(
                &crate::JsValue,
                &[crate::JsValue],
                &T,
                &mut Context,
            ) -> crate::JsResult<crate::JsValue>
            + 'static,
        T: Trace + 'static,
    {
        let adapter =
            move |this: &JsValue, args: &[JsValue], captures: &T, context: &mut Context| {
                let this = this.root(context);
                let args = root_args(args, context);
                let result = closure(&this, &args, captures, context);
                unroot(result, context)
            };
        // SAFETY: the adapter holds only `closure`, which the caller vouches
        // for.
        let closure = unsafe { Self::rooted_closure(context, adapter, captures) };
        Self {
            inner: Inner::Rooted(closure),
        }
    }

    /// Create a new `NativeFunction` from a closure and a list of traceable captures.
    ///
    /// # Safety
    ///
    /// Passing a closure that contains a captured variable that needs to be traced by the garbage
    /// collector could cause an use after free, memory corruption or other kinds of **Undefined
    /// Behaviour**. See <https://github.com/Manishearth/rust-gc/issues/50> for a technical explanation
    /// on why that is the case.
    pub(crate) unsafe fn internal_from_closure_with_captures<F, T>(
        mc: &boa_gc::MutationContext<'static>,
        closure: F,
        captures: T,
    ) -> Self
    where
        F: Fn(&JsValue, &[JsValue], &T, &mut Context) -> JsResult<JsValue> + 'static,
        T: Trace + 'static,
    {
        let closure = mc.alloc(Closure {
            f: closure,
            captures,
        });
        Self {
            inner: Inner::Closure(unsize!(closure => dyn TraceableClosure)),
        }
    }

    /// Calls this `NativeFunction`, forwarding the arguments to the corresponding function.
    pub fn call(
        &self,
        this: &crate::JsValue,
        args: &[crate::JsValue],
        context: &mut Context,
    ) -> crate::JsResult<crate::JsValue> {
        let function = self.raw_in(context);
        // The call borrows the closure, which only the root reaches: pin it so
        // that a compaction while JavaScript runs does not move it.
        let _pin = match &self.inner {
            Inner::Rooted(closure) => Some(closure.handle().pin()),
            _ => None,
        };
        let this = this.raw_in(context);
        let args: SmallVec<[JsValue; 8]> = args.iter().map(|arg| arg.raw_in(context)).collect();
        function
            .internal_call(&this, &args, context)
            .into_rooted(context)
    }

    #[inline]
    pub(crate) fn internal_call(
        &self,
        this: &JsValue,
        args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        match self.inner {
            Inner::PointerFn(f) => f(this, args, context),
            Inner::RootedFn(f) => call_rooted_fn(f, this, args, context),
            Inner::Closure(ref c) => c.call(this, args, context),
            Inner::Rooted(ref c) => {
                let _pin = c.handle().pin();
                c.function().internal_call(this, args, context)
            }
        }
    }

    /// Converts this `NativeFunction` into a `JsFunction` without setting its name or length.
    ///
    /// Useful to create functions that will only be used once, such as callbacks.
    #[must_use]
    pub fn to_js_function(self, realm: &crate::Realm, context: &Context) -> crate::JsFunction {
        FunctionObjectBuilder::new(realm, self).build(context)
    }

    /// Converts this `NativeFunction` into a `JsFunction` without setting its name or length.
    ///
    /// Useful to create functions that will only be used once, such as callbacks.
    #[must_use]
    pub(crate) fn internal_to_js_function(self, realm: &Realm, context: &Context) -> JsFunction {
        FunctionObjectBuilder::internal_new(realm, context, self).internal_build(context)
    }
}

/// Call this object.
///
/// # Panics
///
/// Panics if the object is currently mutably borrowed.
// <https://tc39.es/ecma262/#sec-built-in-function-objects-call-thisargument-argumentslist>
pub(crate) fn native_function_call(
    obj: &JsObject,
    argument_count: usize,
    context: &mut InternalMethodCallContext<'_>,
) -> JsResult<CallValue> {
    let args = context
        .vm
        .stack
        .calling_convention_pop_arguments(argument_count);
    let _func = context.vm.stack.pop();
    let this = context.vm.stack.pop();

    // We technically don't need this since native functions don't push any new frames to the
    // vm, but we'll eventually have to combine the native stack with the vm stack.
    context.check_runtime_limits()?;
    let this_function_object = obj.clone();

    let NativeFunctionObject {
        f: function,
        name,
        constructor,
        realm,
    } = (*obj
        .downcast_ref::<NativeFunctionObject>()
        .expect("the object should be a native function object"))
    .clone();

    let native_source_info = context.native_source_info();
    let realm = realm.unwrap_or_else(|| context.internal_realm().clone());
    let mut scope = restore_frame_depth_on_drop(context);
    scope.vm.push_native_frame(
        NativeEntry::new(this_function_object, name, native_source_info),
        realm,
    );

    // `this` and `args` now live only in these locals; root them so a
    // builtin that calls back into JS cannot have its receiver collected.
    // SAFETY: the guard is dropped before `scope` goes out of scope.
    let roots =
        unsafe { crate::vm::root_native_call_values_until_drop(&mut scope.vm, &this, &args) };
    let result = if constructor.is_some() {
        function.internal_call(&JsValue::undefined(), &args, &mut scope)
    } else {
        function.internal_call(&this, &args, &mut scope)
    }
    .map_err(|err| err.inject_realm(scope.internal_realm().clone()));

    drop(roots);
    drop(scope);

    context.vm.stack.push(result?);

    Ok(CallValue::Complete)
}

/// Construct an instance of this object with the specified arguments.
///
/// # Panics
///
/// Panics if the object is currently mutably borrowed.
// <https://tc39.es/ecma262/#sec-built-in-function-objects-construct-argumentslist-newtarget>
fn native_function_construct(
    obj: &JsObject,
    argument_count: usize,
    context: &mut InternalMethodCallContext<'_>,
) -> JsResult<CallValue> {
    // We technically don't need this since native functions don't push any new frames to the
    // vm, but we'll eventually have to combine the native stack with the vm stack.
    context.check_runtime_limits()?;
    let this_function_object = obj.clone();

    let NativeFunctionObject {
        f: function,
        name,
        constructor,
        realm,
    } = (*obj
        .downcast_ref::<NativeFunctionObject>()
        .expect("the object should be a native function object"))
    .clone();

    let native_source_info = context.native_source_info();
    let realm = realm.unwrap_or_else(|| context.internal_realm().clone());
    let new_target = context.vm.stack.pop();
    let args = context
        .vm
        .stack
        .calling_convention_pop_arguments(argument_count);
    let _func = context.vm.stack.pop();
    let _this = context.vm.stack.pop();

    let mut scope = restore_frame_depth_on_drop(context);
    scope.vm.push_native_frame(
        NativeEntry::new(this_function_object, name, native_source_info),
        realm,
    );

    // SAFETY: the guard is dropped before `scope` goes out of scope.
    let roots =
        unsafe { crate::vm::root_native_call_values_until_drop(&mut scope.vm, &new_target, &args) };
    let result = function
        .internal_call(&new_target, &args, &mut scope)
        .map_err(|err| err.inject_realm(scope.internal_realm().clone()))
        .and_then(|v| match v.variant() {
            JsVariant::Object(o) => Ok(o.clone()),
            val => {
                if constructor.expect("must be a constructor").is_base() || val.is_undefined() {
                    let prototype = get_prototype_from_constructor(
                        &new_target,
                        StandardConstructors::object,
                        &mut scope,
                    )?;
                    Ok(JsObject::from_proto_and_data_with_shared_shape(
                        scope.mc(),
                        scope.root_shape(),
                        prototype,
                        OrdinaryObject,
                    )
                    .upcast())
                } else {
                    Err(JsNativeError::typ()
                        .with_message("derived constructor can only return an Object or undefined")
                        .into())
                }
            }
        });

    drop(roots);
    drop(scope);

    context.vm.stack.push(result?);

    Ok(CallValue::Complete)
}
