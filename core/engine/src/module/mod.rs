//! Boa's implementation of the ECMAScript's module system.
//!
//! This module contains the [`Module`] type, which represents an [**Abstract Module Record**][module],
//! a [`ModuleLoader`] trait for custom module loader implementations, and [`SimpleModuleLoader`],
//! the default `ModuleLoader` for [`Context`] which can be used for most simple usecases.
//!
//! Every module roughly follows the same lifecycle:
//! - Parse using [`Module::parse`].
//! - Load all its dependencies using [`Module::load`].
//! - Link its dependencies together using [`Module::link`].
//! - Evaluate the module and its dependencies using [`Module::evaluate`].
//!
//! The [`ModuleLoader`] trait allows customizing the "load" step on the lifecycle
//! of a module, which allows doing things like fetching modules from urls, having multiple
//! "modpaths" from where to import modules, or using Rust futures to avoid blocking the main thread
//! on loads.
//!
//! More information:
//!  - [ECMAScript reference][spec]
//!
//! [spec]: https://tc39.es/ecma262/#sec-modules
//! [module]: https://tc39.es/ecma262/#sec-abstract-module-records

use std::collections::HashSet;
use std::hash::Hash;
use std::path::PathBuf;

use boa_ast::declaration::ImportAttribute as AstImportAttribute;
use boa_engine::property::PropertyKey;
use boa_gc::{Finalize, GcCell, GcRefCell, Trace};
use boa_interner::Interner;
use boa_parser::Source;
use boa_parser::source::ReadChar;

pub use loader::*;
pub use namespace::ModuleNamespace;
pub(crate) use source::SourceTextModule;
pub use synthetic::SyntheticModule;
pub use synthetic::SyntheticModuleInitializer;

#[doc(inline)]
use crate::bytecompiler::ToJsString;
use crate::handles::{IntoRaw, IntoRooted, Ref, record::RecordRoot};
use crate::object::builtins::{TryIntoJsArguments, TypedJsFunction};
use crate::spanned_source_text::SourceText;
use crate::{
    Context, HostDefined, JsString, NativeFunction, builtins::promise::PromiseCapability,
    object::internal::JsObject, realm::internal::Realm,
};
use std::fmt;

mod loader;
mod namespace;
mod source;
mod synthetic;

/// Import attribute.
///
/// [spec]: https://tc39.es/ecma262/#table-importattribute-fields
#[derive(Debug, Clone, PartialEq, Eq, Hash, Trace, Finalize)]
pub struct ImportAttribute {
    key: JsString,
    value: JsString,
}

impl ImportAttribute {
    /// Creates a new import attribute.
    #[must_use]
    pub fn new(key: JsString, value: JsString) -> Self {
        Self { key, value }
    }

    /// Gets the attribute key.
    #[must_use]
    pub fn key(&self) -> &JsString {
        &self.key
    }

    /// Gets the attribute value.
    #[must_use]
    pub fn value(&self) -> &JsString {
        &self.value
    }
}

/// A module request with optional import attributes.
///
/// Represents a module specifier and its associated import attributes.
/// According to the [ECMAScript specification][spec], the module cache key
/// should be (referrer, specifier, attributes).
///
/// [spec]: https://tc39.es/ecma262/#sec-modulerequest-record
#[derive(Debug, Clone, PartialEq, Eq, Hash, Trace, Finalize)]
pub struct ModuleRequest {
    specifier: JsString,
    attributes: Box<[ImportAttribute]>,
}

impl ModuleRequest {
    /// Creates a new module request from a specifier and attributes.
    #[must_use]
    pub fn new(specifier: JsString, mut attributes: Box<[ImportAttribute]>) -> Self {
        // Sort attributes by key to ensure canonical cache keys.
        attributes.sort_unstable_by(|k1, k2| k1.key.cmp(&k2.key));
        Self {
            specifier,
            attributes,
        }
    }

    /// Creates a new module request from only a specifier with no attributes.
    #[must_use]
    pub fn from_specifier(specifier: JsString) -> Self {
        Self {
            specifier,
            attributes: Box::default(),
        }
    }

    /// Creates a new module request from an AST specifier and attributes.
    #[must_use]
    pub(crate) fn from_ast(
        specifier: JsString,
        attributes: &[AstImportAttribute],
        interner: &Interner,
    ) -> Self {
        let attributes = attributes
            .iter()
            .map(|attr| {
                ImportAttribute::new(
                    attr.key().to_js_string(interner),
                    attr.value().to_js_string(interner),
                )
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self::new(specifier, attributes)
    }

    /// Gets the module specifier.
    #[must_use]
    pub fn specifier(&self) -> &JsString {
        &self.specifier
    }

    /// Gets the import attributes as key-value pairs.
    #[must_use]
    pub fn attributes(&self) -> &[ImportAttribute] {
        &self.attributes
    }

    /// Gets the value of a specific attribute by key.
    #[must_use]
    pub fn get_attribute(&self, key: &str) -> Option<&JsString> {
        self.attributes
            .iter()
            .find(|attr| attr.key == key)
            .map(|attr| &attr.value)
    }
}

pub(crate) mod internal;

/// A rooted handle to a module record.
///
/// Keeps the module alive and follows it when compaction moves it, like
/// [`JsObject`](super::JsObject). `Eq` and `Hash` use the module's
/// identity, so a module can key a map across collections.
///
/// # Panics
///
/// Every method panics once the handle's [`Context`] has been dropped, and a
/// method taking a `Context` panics if it is another context.
#[derive(Clone)]
pub struct Module(RecordRoot<internal::Module>);

impl fmt::Debug for Module {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

#[derive(Trace, Finalize)]
pub(crate) struct ModuleRepr {
    realm: Realm,
    namespace: GcRefCell<Option<JsObject>>,
    kind: ModuleKind,
    host_defined: HostDefined,
    path: Option<PathBuf>,
}

/// The kind of a [`Module`].
#[derive(Debug, Trace, Finalize)]
pub(crate) enum ModuleKind {
    /// A [**Source Text Module Record**](https://tc39.es/ecma262/#sec-source-text-module-records)
    SourceText(Box<SourceTextModule>),
    /// A [**Synthetic Module Record**](https://tc39.es/proposal-json-modules/#sec-synthetic-module-records)
    Synthetic(Box<SyntheticModule>),
}

impl ModuleKind {
    /// Returns the inner `SourceTextModule`.
    pub(crate) fn as_source_text(&self) -> Option<&SourceTextModule> {
        match self {
            ModuleKind::SourceText(src) => Some(src),
            ModuleKind::Synthetic(_) => None,
        }
    }
}

/// Return value of the [`Module::resolve_export`] operation.
///
/// Indicates how to access a specific export in a module.
#[derive(Debug, Clone, Trace, Finalize)]
// SAFETY: This does not implement drop, so this is safe.
#[boa_gc(unsafe_no_drop)]
pub(crate) struct ResolvedBinding {
    module: internal::Module,
    binding_name: BindingName,
}

/// The local name of the resolved binding within its containing module.
///
/// Note that a resolved binding can resolve to a single binding inside a module (`export var a = 1"`)
/// or to a whole module namespace (`export * as ns from "mod.js"`).
#[derive(Debug, Clone, Trace, Finalize)]
// SAFETY: This does not implement drop, so this is safe.
#[boa_gc(unsafe_no_drop)]
pub(crate) enum BindingName {
    /// A local binding.
    Name(JsString),
    /// The whole namespace of the containing module.
    Namespace,
}

impl ResolvedBinding {
    /// Gets the module from which the export resolved.
    pub(crate) const fn module(&self) -> &internal::Module {
        &self.module
    }

    /// Consumes `self` and returns the module from which the export resolved.
    pub(crate) fn into_module(self) -> internal::Module {
        self.module
    }

    /// Gets a reference to the binding associated with the resolved export.
    pub(crate) const fn binding_name(&self) -> &BindingName {
        &self.binding_name
    }
}

#[derive(Debug, Trace, Finalize)]
struct GraphLoadingState {
    capability: PromiseCapability,
    loading: GcCell<bool>,
    pending_modules: GcCell<usize>,
    /// Hash-set keys cannot be rewritten in place, so the set's `Trace`
    /// pins the modules.
    visited: GcRefCell<HashSet<internal::Module>>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum ResolveExportError {
    NotFound,
    Ambiguous,
}

impl Module {
    pub(crate) const fn record(&self) -> &RecordRoot<internal::Module> {
        &self.0
    }

    pub(crate) const fn from_record(record: RecordRoot<internal::Module>) -> Self {
        Self(record)
    }

    pub(crate) fn raw(&self) -> internal::Module {
        self.0.raw()
    }

    pub(crate) fn raw_in(&self, context: &Context) -> internal::Module {
        self.0.raw_in(context)
    }

    /// Abstract operation [`ParseModule ( sourceText, realm, hostDefined )`][spec].
    ///
    /// Parses the provided `src` as an ECMAScript module, returning an error if parsing fails.
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-parsemodule
    pub fn parse<R: ReadChar>(
        src: Source<'_, R>,
        realm: Option<crate::Realm>,
        context: &mut Context,
    ) -> crate::JsResult<Self> {
        let realm = realm.map(|realm| realm.raw_in(context));
        internal::Module::parse(src, realm, context).into_rooted(context)
    }

    /// Abstract operation [`CreateSyntheticModule ( exportNames, evaluationSteps, realm )`][spec].
    ///
    /// Creates a new Synthetic Module from its list of exported names, its evaluation steps and
    /// optionally a root realm.
    ///
    /// [spec]: https://tc39.es/proposal-json-modules/#sec-createsyntheticmodule
    pub fn synthetic(
        export_names: &[JsString],
        evaluation_steps: SyntheticModuleInitializer,
        path: Option<PathBuf>,
        realm: Option<crate::Realm>,
        context: &mut Context,
    ) -> Self {
        let realm = realm.map(|realm| realm.raw_in(context));
        let steps = evaluation_steps.into_raw_owned(context);
        internal::Module::synthetic(export_names, steps, path, realm, context).root(context)
    }

    /// Create a [`Module`] from a `JsValue`, exporting that value as the default export.
    /// This will clone the module everytime it is initialized.
    pub fn from_value_as_default(value: crate::JsValue, context: &mut Context) -> Self {
        let value = value.into_raw_owned(context);
        internal::Module::from_value_as_default(value, context).root(context)
    }

    /// Create a module that exports a single JSON value as the default export, from its
    /// JSON string.
    ///
    /// # Specification
    /// This is a custom extension to the ECMAScript specification. The current proposal
    /// for JSON modules is being considered in <https://github.com/tc39/proposal-json-modules>
    /// and might differ from this implementation.
    ///
    /// This method is provided as a convenience for hosts to create JSON modules.
    ///
    /// # Errors
    /// This will return an error if the JSON string is invalid or cannot be converted.
    pub fn parse_json(json: JsString, context: &mut Context) -> crate::JsResult<Self> {
        internal::Module::parse_json(json, context).into_rooted(context)
    }

    /// Gets the realm of this `Module`.
    #[must_use]
    pub fn realm(&self) -> crate::Realm {
        crate::Realm::reached_from(self.0.anchor(), self.raw().realm())
    }

    /// Returns the [`ECMAScript specification`][spec] defined [`\[\[HostDefined\]\]`][`HostDefined`] field of the [`Module`].
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-abstract-module-records
    #[must_use]
    pub fn host_defined(&self) -> Ref<'_, HostDefined> {
        let pin = self.0.pin();
        // SAFETY: the root keeps the module alive while `self` is, and the
        // pin keeps it in place while the guard is alive.
        Ref::plain(unsafe { self.raw().host_defined_unbounded() }, pin)
    }

    /// Abstract method [`LoadRequestedModules ( [ hostDefined ] )`][spec].
    ///
    /// Prepares the module for linking by loading all its module dependencies. Returns a `JsPromise`
    /// that will resolve when the loading process either completes or fails.
    ///
    /// [spec]: https://tc39.es/ecma262/#table-abstract-methods-of-module-records
    pub fn load(&self, context: &mut Context) -> crate::JsPromise {
        self.raw_in(context).load(context).into_rooted(context)
    }

    /// Abstract method [`Link() `][spec].
    ///
    /// Prepares this module for evaluation by resolving all its module dependencies and initializing
    /// its environment.
    ///
    /// # Note
    ///
    /// This must only be called if the [`JsPromise`](crate::object::builtins::JsPromise) returned by [`Module::load`] has fulfilled.
    ///
    /// [spec]: https://tc39.es/ecma262/#table-abstract-methods-of-module-records
    pub fn link(&self, context: &mut Context) -> crate::JsResult<()> {
        self.raw_in(context).link(context).into_rooted(context)
    }

    /// Abstract method [`Evaluate()`][spec].
    ///
    /// Evaluates this module, returning a promise for the result of the evaluation of this module
    /// and its dependencies.
    /// If the promise is rejected, hosts are expected to handle the promise rejection and rethrow
    /// the evaluation error.
    ///
    /// # Note
    ///
    /// This must only be called if the [`Module::link`] method finished successfully.
    ///
    /// [spec]: https://tc39.es/ecma262/#table-abstract-methods-of-module-records
    pub fn evaluate(&self, context: &mut Context) -> crate::JsResult<crate::JsPromise> {
        self.raw_in(context).evaluate(context).into_rooted(context)
    }

    /// Loads, links and evaluates this module, returning a promise that will resolve after the module
    /// finishes its lifecycle.
    ///
    /// # Examples
    /// ```
    /// # use std::{path::Path, rc::Rc};
    /// # use boa_engine::{Context, Source, Module, JsValue};
    /// # use boa_engine::builtins::promise::PromiseState;
    /// # use boa_engine::module::{ModuleLoader, SimpleModuleLoader};
    /// let loader = Rc::new(SimpleModuleLoader::new(Path::new(".")).unwrap());
    /// let mut context = &mut Context::builder()
    ///     .module_loader(loader.clone())
    ///     .build()
    ///     .unwrap();
    ///
    /// let source = Source::from_bytes("1 + 3");
    ///
    /// let module = Module::parse(source, None, context).unwrap();
    ///
    /// loader.insert(Path::new("main.mjs").to_path_buf(), module.clone());
    ///
    /// let promise = module.load_link_evaluate(context);
    ///
    /// context.run_jobs().unwrap();
    ///
    /// assert_eq!(
    ///     promise.state(),
    ///     PromiseState::Fulfilled(JsValue::undefined())
    /// );
    /// ```
    pub fn load_link_evaluate(&self, context: &mut Context) -> crate::JsPromise {
        self.raw_in(context)
            .load_link_evaluate(context)
            .into_rooted(context)
    }

    /// Abstract operation [`GetModuleNamespace ( module )`][spec].
    ///
    /// Gets the [**Module Namespace Object**][ns] that represents this module's exports.
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-getmodulenamespace
    /// [ns]: https://tc39.es/ecma262/#sec-module-namespace-exotic-objects
    pub fn namespace(&self, context: &mut Context) -> crate::JsObject {
        self.raw_in(context).namespace(context).into_rooted(context)
    }

    /// Get an exported value from the module.
    pub fn get_value<K: Into<PropertyKey>>(
        &self,
        name: K,
        context: &mut Context,
    ) -> crate::JsResult<crate::JsValue> {
        let name: PropertyKey = name.into();
        self.raw_in(context)
            .get_value(name, context)
            .into_rooted(context)
    }

    /// Get an exported function, typed, from the module.
    #[allow(clippy::needless_pass_by_value)]
    pub fn get_typed_fn<A, R>(
        &self,
        name: JsString,
        context: &mut Context,
    ) -> crate::JsResult<TypedJsFunction<A, R>>
    where
        A: TryIntoJsArguments,
        R: crate::value::TryFromJs,
    {
        let value = self.get_value(name.clone(), context)?;
        let function = value
            .into_object()
            .and_then(crate::JsFunction::from_object)
            .ok_or_else(|| {
                crate::JsNativeError::typ().with_message(format!("{name:?} is not a function"))
            })?;
        Ok(function.typed())
    }

    /// Returns the path of the module, if it was created from a file or assigned.
    #[must_use]
    pub fn path(&self) -> Option<PathBuf> {
        self.raw().path().map(PathBuf::from)
    }
}

impl internal::Module {
    #[must_use]
    pub(crate) fn root(&self, context: &Context) -> Module {
        Module(RecordRoot::new(self, context))
    }
}

impl IntoRooted for internal::Module {
    type Rooted = Module;

    #[inline]
    fn into_rooted(self, context: &Context) -> Module {
        self.root(context)
    }
}

impl PartialEq for Module {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for Module {}

impl Hash for Module {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

/// Converts a list of named functions into a synthetic module exporting
/// them.
///
/// ```
/// # use boa_engine::{Context, IntoJsModule, JsResult, JsValue, NativeFunction, js_string};
/// # fn main() -> JsResult<()> {
/// let context = &mut Context::default();
/// let module = [(
///     js_string!("answer"),
///     NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::from(42))),
/// )]
/// .into_js_module(context);
/// module.load_link_evaluate(context);
/// context.run_jobs()?;
///
/// let answer = module
///     .get_value(js_string!("answer"), context)?
///     .as_function()
///     .expect("a function");
/// assert_eq!(answer.call(&JsValue::undefined(), &[], context)?, JsValue::from(42));
/// # Ok(())
/// # }
/// ```
pub trait IntoJsModule {
    /// Creates the module.
    fn into_js_module(self, context: &mut Context) -> Module;
}

impl<T: IntoIterator<Item = (JsString, NativeFunction)>> IntoJsModule for T {
    fn into_js_module(self, context: &mut Context) -> Module {
        let (names, functions): (Vec<_>, Vec<_>) = self.into_iter().unzip();
        let exports = names.clone();
        // SAFETY: the closure captures names and rooted functions, and no
        // unrooted handle.
        let steps = unsafe {
            SyntheticModuleInitializer::from_closure(context, move |module, context| {
                let realm = context.realm();
                for (name, function) in names.iter().zip(&functions) {
                    let function = function.clone().to_js_function(&realm, context);
                    module.set_export(name, function, context)?;
                }
                Ok(())
            })
        };
        Module::synthetic(&exports, steps, None, None, context)
    }
}

#[cfg(test)]
use crate::js_string;

#[test]
#[allow(clippy::missing_panics_doc)]
fn into_js_module() {
    use boa_engine::interop::{ContextData, JsRest};
    use boa_engine::{
        Context, IntoJsFunctionCopied, JsData, JsValue, Module, Source, UnsafeIntoJsFunction,
        js_string,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Clone, Default, Trace, Finalize, JsData)]
    struct ResultSink(#[unsafe_ignore_trace] Rc<RefCell<Option<u32>>>);

    let loader = Rc::new(MapModuleLoader::default());
    let mut context = Context::builder()
        .module_loader(loader.clone())
        .build()
        .unwrap();

    let foo_count = Rc::new(RefCell::new(0));
    let bar_count = Rc::new(RefCell::new(0));
    let dad_count = Rc::new(RefCell::new(0));

    let sink = ResultSink::default();
    context.insert_data(sink.clone());

    let module = unsafe {
        vec![
            (
                js_string!("foo"),
                {
                    let counter = foo_count.clone();
                    move || {
                        *counter.borrow_mut() += 1;

                        *counter.borrow()
                    }
                }
                .into_js_function_unsafe(&mut context),
            ),
            (
                js_string!("bar"),
                UnsafeIntoJsFunction::into_js_function_unsafe(
                    {
                        let counter = bar_count.clone();
                        move |i: i32| {
                            *counter.borrow_mut() += i;
                        }
                    },
                    &mut context,
                ),
            ),
            (
                js_string!("dad"),
                UnsafeIntoJsFunction::into_js_function_unsafe(
                    {
                        let counter = dad_count.clone();
                        move |args: JsRest<'_>, context: &mut Context| {
                            *counter.borrow_mut() += args
                                .into_iter()
                                .map(|i| i.try_js_into::<i32>(context).unwrap())
                                .sum::<i32>();
                        }
                    },
                    &mut context,
                ),
            ),
            (
                js_string!("send"),
                (move |value: JsValue,
                       ContextData(ResultSink(result)): ContextData<ResultSink>,
                       context: &mut Context| {
                    *result.borrow_mut() = Some(value.try_js_into(context).unwrap());
                })
                .into_js_function_copied(&mut context),
            ),
        ]
    }
    .into_js_module(&mut context);

    loader.insert("test", module);

    let source = Source::from_bytes(
        r"
            import * as test from 'test';
            let result = test.foo();
            test.foo();
            for (let i = 1; i <= 5; i++) {
                test.bar(i);
            }
            for (let i = 1; i < 5; i++) {
                test.dad(1, 2, 3);
            }

            test.send(result);
        ",
    );
    let root_module = Module::parse(source, None, &mut context).unwrap();

    let promise_result = root_module.load_link_evaluate(&mut context);
    context.run_jobs().unwrap();

    // Checking if the final promise didn't return an error.
    assert!(
        promise_result.state().as_fulfilled().is_some(),
        "module didn't execute successfully! Promise: {:?}",
        promise_result.state()
    );

    assert_eq!(*foo_count.borrow(), 2);
    assert_eq!(*bar_count.borrow(), 15);
    assert_eq!(*dad_count.borrow(), 24);
    assert_eq!(*sink.0.borrow(), Some(1));
}

#[test]
fn can_throw_exception() {
    use boa_engine::{
        Context, IntoJsFunctionCopied, JsError, JsResult, JsValue, Module, Source, js_string,
    };
    use std::rc::Rc;

    let loader = Rc::new(MapModuleLoader::default());
    let mut context = Context::builder()
        .module_loader(loader.clone())
        .build()
        .unwrap();

    let module = vec![(
        js_string!("doTheThrow"),
        IntoJsFunctionCopied::into_js_function_copied(
            |message: JsValue| -> JsResult<()> { Err(JsError::from_opaque(message)) },
            &mut context,
        ),
    )]
    .into_js_module(&mut context);

    loader.insert("test", module);

    let source = Source::from_bytes(
        r"
            import * as test from 'test';
            try {
                test.doTheThrow('javascript');
            } catch(e) {
                throw 'from ' + e;
            }
        ",
    );
    let root_module = Module::parse(source, None, &mut context).unwrap();

    let promise_result = root_module.load_link_evaluate(&mut context);
    context.run_jobs().unwrap();

    // Checking if the final promise didn't return an error.
    assert_eq!(
        promise_result.state().as_rejected(),
        Some(&js_string!("from javascript").into())
    );
}

#[test]
fn test_module_request_attribute_sorting() {
    let request1 = ModuleRequest::new(
        js_string!("specifier"),
        Box::new([
            ImportAttribute::new(js_string!("key2"), js_string!("val2")),
            ImportAttribute::new(js_string!("key1"), js_string!("val1")),
        ]),
    );

    let request2 = ModuleRequest::new(
        js_string!("specifier"),
        Box::new([
            ImportAttribute::new(js_string!("key1"), js_string!("val1")),
            ImportAttribute::new(js_string!("key2"), js_string!("val2")),
        ]),
    );

    assert_eq!(request1, request2);
    assert_eq!(request1.attributes()[0].key(), &js_string!("key1"));
    assert_eq!(request1.attributes()[1].key(), &js_string!("key2"));
}

/// A module graph loads through a loader that yields and allocates before
/// each module, so collections run while the loading state's job captures
/// are live and before the freshly parsed module is added to `visited`.
#[test]
fn graph_loading_survives_collections_between_loads() {
    use boa_engine::{
        Context, JsResult, Module, Referrer, Source, context::CollectKind, js_string,
    };
    use futures_lite::future;
    use std::{cell::RefCell, rc::Rc};

    struct AllocatingLoader;

    impl ModuleLoader for AllocatingLoader {
        async fn load_imported_module(
            self: Rc<Self>,
            _referrer: Referrer,
            request: ModuleRequest,
            context: &RefCell<&mut Context>,
        ) -> JsResult<Module> {
            future::yield_now().await;
            context.borrow_mut().request_collect(CollectKind::Any);
            context.borrow_mut().eval(Source::from_bytes(
                "{
                     let keep = [];
                     for (let i = 0; i < 5000; i++) {
                         keep.push({ i });
                         if (keep.length > 100) keep = [];
                     }
                 }",
            ))?;
            future::yield_now().await;
            let source = match request.specifier().to_std_string_escaped().as_str() {
                "a" => "import { b } from 'b'; export const a = b + 1;",
                "b" => "import { c } from 'c'; export const b = c + 1;",
                "c" => "import { d } from 'd'; export const c = d + 1;",
                "d" => "export const d = 1;",
                other => panic!("unexpected specifier {other}"),
            };
            Module::parse(Source::from_bytes(source), None, &mut context.borrow_mut())
        }
    }

    let context = &mut Context::builder()
        .module_loader(Rc::new(AllocatingLoader))
        .build()
        .unwrap();
    let collections = context.gc.collection_count();
    let root = Module::parse(
        Source::from_bytes("import { a } from 'a'; globalThis.result = a;"),
        None,
        context,
    )
    .unwrap();
    let promise = root.load_link_evaluate(context);
    context.run_jobs().unwrap();
    assert!(
        context.gc.collection_count() > collections + 3,
        "the loader must collect between loads"
    );
    assert!(
        promise.state().as_fulfilled().is_some(),
        "{:?}",
        promise.state()
    );
    let result = context
        .global_object()
        .get(js_string!("result"), context)
        .unwrap();
    assert_eq!(result.as_number(), Some(4.0));
}
