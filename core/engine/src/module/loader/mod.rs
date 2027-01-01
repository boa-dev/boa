use std::cell::RefCell;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use rustc_hash::FxHashMap;

use boa_parser::Source;

use crate::{
    Context, JsString,
    error::internal::{JsError, JsNativeError, JsResult},
    handles::IntoRooted,
    internal_js_error, js_error, js_string,
};

use crate::module::{ImportAttribute, ModuleRequest, internal::Module};
use dynify::{Dynify, dynify};
use std::{fmt, mem::MaybeUninit};

pub mod embedded;

/// Resolves paths from the referrer and the specifier, normalize the paths and ensure the path
/// is within a base. If the base is empty, that last verification will be skipped.
///
/// The returned specifier is a resolved absolute path that is guaranteed to be
/// a descendant of `base`. All path component that are either empty or `.` and
/// `..` have been resolved.
///
/// # Errors
/// This predicate will return an error if the specifier is relative but the referrer
/// does not have a path, or if the resolved path is outside `base`.
///
/// # Examples
/// ```
/// #[cfg(target_family = "unix")]
/// # {
/// # use std::path::Path;
/// # use boa_engine::{Context, js_string};
/// # use boa_engine::module::resolve_module_specifier;
/// assert_eq!(
///     resolve_module_specifier(
///         Some(Path::new("/base")),
///         &js_string!("../a.js"),
///         Some(Path::new("/base/hello/ref.js")),
///         &mut Context::default()
///     ),
///     Ok("/base/a.js".into())
/// );
/// # }
/// ```
pub fn resolve_module_specifier(
    base: Option<&Path>,
    specifier: &JsString,
    referrer: Option<&Path>,
    context: &mut Context,
) -> crate::JsResult<PathBuf> {
    internal_resolve_module_specifier(base, specifier, referrer, context)
        .map_err(crate::JsError::from_handle_free)
}

pub(crate) fn internal_resolve_module_specifier(
    base: Option<&Path>,
    specifier: &JsString,
    referrer: Option<&Path>,
    _context: &mut Context,
) -> JsResult<PathBuf> {
    let base_path = base.map_or_else(|| PathBuf::from(""), PathBuf::from);
    let referrer_dir = referrer.and_then(|p| p.parent());

    let specifier = specifier.to_std_string_escaped();

    // On Windows, also replace `/` with `\`. JavaScript imports use `/` as path separator.
    #[cfg(target_family = "windows")]
    let specifier = cow_utils::CowUtils::cow_replace(&*specifier, '/', "\\");

    let short_path = Path::new(&*specifier);

    // In ECMAScript, a path is considered relative if it starts with
    // `./` or `../`. In Rust it's any path that start with `/`.
    let is_relative = short_path.starts_with(".") || short_path.starts_with("..");

    let long_path = if is_relative {
        if let Some(r_path) = referrer_dir {
            base_path.join(r_path).join(short_path)
        } else {
            return Err(internal_js_error!(TypeError: "relative path without referrer"));
        }
    } else {
        base_path.join(&*specifier)
    };

    if long_path.is_relative() && base.is_some() {
        return Err(internal_js_error!(TypeError: "resolved path is relative"));
    }

    // Normalize the path. We cannot use `canonicalize` here because it will fail
    // if the path doesn't exist.
    let path = long_path
        .components()
        .filter(|c| c != &Component::CurDir || c == &Component::Normal("".as_ref()))
        .try_fold(PathBuf::new(), |mut acc, c| {
            if c == Component::ParentDir {
                if acc.as_os_str().is_empty() {
                    return Err(internal_js_error!(TypeError: "path is outside the module root"));
                }
                acc.pop();
            } else {
                acc.push(c);
            }
            Ok(acc)
        })?;

    if path.starts_with(&base_path) {
        Ok(path)
    } else {
        Err(internal_js_error!(TypeError: "path is outside the module root"))
    }
}

/// The referrer from which a load request of a module originates.
#[derive(Clone)]
pub struct Referrer(pub(crate) ReferrerRepr);

impl Referrer {
    /// Gets the path of the referrer, if it has one.
    #[must_use]
    pub fn path(&self) -> Option<PathBuf> {
        match &self.0 {
            ReferrerRepr::Module(module) => module.path(),
            ReferrerRepr::Realm(_) => None,
            ReferrerRepr::Script(script) => script.path(),
        }
    }

    /// The module, if the request comes from a module.
    #[must_use]
    pub const fn as_module(&self) -> Option<&crate::Module> {
        match &self.0 {
            ReferrerRepr::Module(module) => Some(module),
            _ => None,
        }
    }

    /// The realm, if the request comes from a realm.
    #[must_use]
    pub const fn as_realm(&self) -> Option<&crate::Realm> {
        match &self.0 {
            ReferrerRepr::Realm(realm) => Some(realm),
            _ => None,
        }
    }

    /// The script, if the request comes from a script.
    #[must_use]
    pub const fn as_script(&self) -> Option<&crate::Script> {
        match &self.0 {
            ReferrerRepr::Script(script) => Some(script),
            _ => None,
        }
    }
}

impl fmt::Debug for Referrer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl PartialEq for Referrer {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for Referrer {}

impl std::hash::Hash for Referrer {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl From<crate::Module> for Referrer {
    fn from(module: crate::Module) -> Self {
        Referrer(ReferrerRepr::Module(module))
    }
}

impl From<crate::Realm> for Referrer {
    fn from(realm: crate::Realm) -> Self {
        Referrer(ReferrerRepr::Realm(realm))
    }
}

impl From<crate::Script> for Referrer {
    fn from(script: crate::Script) -> Self {
        Referrer(ReferrerRepr::Script(script))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum ReferrerRepr {
    /// A source text module.
    Module(crate::Module),
    /// A realm.
    Realm(crate::Realm),
    /// A script.
    Script(crate::Script),
}

impl IntoRooted for crate::module::internal::Referrer {
    type Rooted = Referrer;

    fn into_rooted(self, context: &Context) -> Referrer {
        Referrer(match self {
            Self::Module(module) => ReferrerRepr::Module(module.root(context)),
            Self::Realm(realm) => ReferrerRepr::Realm(realm.root(context)),
            Self::Script(script) => ReferrerRepr::Script(script.root(context)),
        })
    }
}

/// Module loading related host hooks.
///
/// This trait allows to customize the behaviour of the engine on module load requests and
/// `import.meta` requests.
///
/// ```
/// # use std::{cell::RefCell, rc::Rc};
/// # use boa_engine::{module::Referrer, Context, JsNativeError, JsResult, JsValue, Module, Source, context::ContextBuilder, js_string, module::{ModuleLoader, ModuleRequest}};
/// struct Constant;
///
/// impl ModuleLoader for Constant {
///     async fn load_imported_module(
///         self: Rc<Self>,
///         _: Referrer,
///         request: ModuleRequest,
///         context: &RefCell<&mut Context>,
///     ) -> JsResult<Module> {
///         if request.specifier() != &js_string!("answer") {
///             return Err(JsNativeError::typ().with_message("not found").into());
///         }
///         Ok(Module::from_value_as_default(JsValue::from(42), &mut context.borrow_mut()))
///     }
/// }
///
/// # fn main() -> JsResult<()> {
/// let context = &mut ContextBuilder::new().module_loader(Rc::new(Constant)).build().unwrap();
/// let module = Module::parse(
///     Source::from_bytes("import answer from 'answer'; export default answer + 1;"),
///     None,
///     context,
/// )?;
/// let promise = module.load_link_evaluate(context);
/// context.run_jobs()?;
/// promise.await_blocking(context)?;
/// assert_eq!(module.get_value(js_string!("default"), context)?, 43.into());
/// # Ok(())
/// # }
/// ```
#[dynify]
pub trait ModuleLoader: std::any::Any {
    /// Host hook [`HostLoadImportedModule ( referrer, specifier, hostDefined, payload )`][spec].
    ///
    /// This hook allows to customize the module loading functionality of the engine. Technically,
    /// this should call the [`FinishLoadingImportedModule`][finish] operation, but this simpler API just provides
    /// an async method that replaces `FinishLoadingImportedModule`.
    ///
    /// # Requirements
    ///
    /// - The host environment must perform `FinishLoadingImportedModule(referrer, specifier, payload, result)`,
    ///   where result is either a normal completion containing the loaded Module Record or a throw
    ///   completion, either synchronously or asynchronously. This is replaced by simply returning from
    ///   the method.
    /// - If this operation is called multiple times with the same `(referrer, specifier)` pair and
    ///   it performs FinishLoadingImportedModule(referrer, specifier, payload, result) where result
    ///   is a normal completion, then it must perform
    ///   `FinishLoadingImportedModule(referrer, specifier, payload, result)` with the same result each
    ///   time.
    /// - The operation must treat payload as an opaque value to be passed through to
    ///   `FinishLoadingImportedModule`. (can be ignored)
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-HostLoadImportedModule
    /// [finish]: https://tc39.es/ecma262/#sec-FinishLoadingImportedModule
    #[allow(async_fn_in_trait, reason = "all our APIs are single-threaded")]
    async fn load_imported_module(
        self: Rc<Self>,
        referrer: Referrer,
        request: ModuleRequest,
        context: &RefCell<&mut Context>,
    ) -> crate::JsResult<crate::Module>;

    /// Host hooks [`HostGetImportMetaProperties ( moduleRecord )`][meta] and
    /// [`HostFinalizeImportMeta ( importMeta, moduleRecord )`][final].
    ///
    /// This unifies both APIs into a single hook that can be overridden on both cases.
    /// The most common usage is to add properties to `import_meta` and return, but this also
    /// allows modifying the import meta object in more exotic ways before exposing it to ECMAScript
    /// code.
    ///
    /// The default implementation of `HostGetImportMetaProperties` is to return a new empty List.
    ///
    /// [meta]: https://tc39.es/ecma262/#sec-hostgetimportmetaproperties
    /// [final]: https://tc39.es/ecma262/#sec-hostfinalizeimportmeta
    #[allow(unused_variables, reason = "this should be overridden by implementors")]
    fn init_import_meta(
        self: Rc<Self>,
        import_meta: &crate::JsObject,
        module: &crate::Module,
        context: &mut Context,
    ) {
    }
}

impl dyn DynModuleLoader {
    pub(crate) fn internal_load_imported_module(
        self: Rc<Self>,
        referrer: crate::module::internal::Referrer,
        request: ModuleRequest,
        context: &RefCell<&mut Context>,
    ) -> impl Future<Output = JsResult<Module>> {
        let referrer = referrer.into_rooted(&context.borrow());
        async move {
            let mut stack = [MaybeUninit::<u8>::uninit(); 16];
            let mut heap = Vec::<MaybeUninit<u8>>::new();
            let module = Context::lend_async(context, async |context| {
                self.load_imported_module(referrer, request, context)
                    .init2(&mut stack, &mut heap)
                    .await
            })
            .await;
            let context = context.borrow();
            module
                .map(|module| module.raw_in(&context))
                .map_err(|err| err.raw_in(&context))
        }
    }

    pub(crate) fn internal_init_import_meta(
        self: Rc<Self>,
        import_meta: &crate::object::internal::JsObject,
        module: &Module,
        context: &mut Context,
    ) {
        let import_meta = import_meta.root(context);
        let module = module.root(context);
        context.lend(|context| self.init_import_meta(&import_meta, &module, context));
    }
}

/// A module loader that throws when trying to load any modules.
///
/// Useful to disable the module system on platforms that don't have a filesystem, for example.
#[derive(Debug, Clone, Copy)]
pub struct IdleModuleLoader;

impl ModuleLoader for IdleModuleLoader {
    fn load_imported_module(
        self: Rc<Self>,
        _referrer: Referrer,
        _request: ModuleRequest,
        _context: &RefCell<&mut Context>,
    ) -> impl Future<Output = crate::JsResult<crate::Module>> {
        std::future::ready(Err(JsNativeError::typ()
            .with_message("module resolution is disabled for this context")
            .into()))
    }
}

/// A module loader that uses a map of specifier -> Module to resolve.
/// If the module was not registered, it will not be resolved.
///
/// A resolution relative to the referrer is performed when loading a
/// module.
#[derive(Default, Debug, Clone)]
pub struct MapModuleLoader {
    inner: RefCell<FxHashMap<PathBuf, crate::Module>>,
}

impl MapModuleLoader {
    /// Creates an empty map module loader.
    #[must_use]
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert or replace a mapping in the inner map, returning any previous module
    /// if there was one.
    #[inline]
    pub fn insert(
        &self,
        specifier: impl AsRef<str>,
        module: crate::Module,
    ) -> Option<crate::Module> {
        self.inner
            .borrow_mut()
            .insert(PathBuf::from(specifier.as_ref()), module)
    }

    /// Gets the module mapped to `specifier`.
    #[must_use]
    pub fn get(&self, specifier: impl AsRef<str>) -> Option<crate::Module> {
        self.inner
            .borrow()
            .get(Path::new(specifier.as_ref()))
            .cloned()
    }

    /// Clear the map.
    pub fn clear(&self) {
        self.inner.borrow_mut().clear();
    }
}

impl FromIterator<(String, crate::Module)> for MapModuleLoader {
    fn from_iter<T: IntoIterator<Item = (String, crate::Module)>>(iter: T) -> Self {
        Self {
            inner: RefCell::new(
                iter.into_iter()
                    .map(|(k, v)| (PathBuf::from(k), v))
                    .collect(),
            ),
        }
    }
}

impl ModuleLoader for MapModuleLoader {
    fn load_imported_module(
        self: Rc<Self>,
        referrer: Referrer,
        request: ModuleRequest,
        context: &RefCell<&mut Context>,
    ) -> impl Future<Output = crate::JsResult<crate::Module>> {
        let result = (|| {
            let path = resolve_module_specifier(
                None,
                request.specifier(),
                referrer.path().as_deref(),
                &mut context.borrow_mut(),
            )?;
            self.get(path.to_string_lossy())
                .ok_or_else(|| js_error!(TypeError: "Module could not be found."))
        })();

        async { result }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, boa_gc::Trace, boa_gc::Finalize)]
struct ModuleCacheKey {
    path: PathBuf,
    attributes: Box<[ImportAttribute]>,
}

impl ModuleCacheKey {
    fn new(path: PathBuf, attributes: &[ImportAttribute]) -> Self {
        let mut attributes = attributes.to_vec();
        attributes.sort_unstable_by(|left, right| left.key().cmp(right.key()));
        Self {
            path,
            attributes: attributes.into_boxed_slice(),
        }
    }
}

/// A simple module loader that loads modules relative to a root path.
///
/// # Note
///
/// This loader only works by using the type methods [`SimpleModuleLoader::insert`] and
/// [`SimpleModuleLoader::get`]. The utility methods on [`ModuleLoader`] don't work at the moment,
/// but we'll unify both APIs in the future.
#[derive(Debug)]
pub struct SimpleModuleLoader {
    root: PathBuf,
    module_map: RefCell<FxHashMap<ModuleCacheKey, crate::Module>>,
}

impl SimpleModuleLoader {
    /// Creates a new `SimpleModuleLoader` from a root module path.
    pub fn new<P: AsRef<Path>>(root: P) -> crate::JsResult<Self> {
        if cfg!(target_family = "wasm") {
            return Err(JsNativeError::typ()
                .with_message("cannot resolve a relative path in Wasm targets")
                .into());
        }
        let root = root.as_ref();
        let absolute = root.canonicalize().map_err(|e| {
            crate::JsNativeError::typ()
                .with_message(format!("could not set module root `{}`", root.display()))
                .with_cause(crate::JsError::from_rust(e))
        })?;
        Ok(Self {
            root: absolute,
            module_map: RefCell::default(),
        })
    }

    /// Inserts a new module onto the module map.
    #[inline]
    pub fn insert(&self, path: PathBuf, module: crate::Module) {
        self.insert_with_attributes(path, &[], module);
    }

    /// Inserts a new module onto the module map with the given attributes.
    #[inline]
    pub fn insert_with_attributes(
        &self,
        path: PathBuf,
        attributes: &[ImportAttribute],
        module: crate::Module,
    ) {
        self.module_map
            .borrow_mut()
            .insert(ModuleCacheKey::new(path, attributes), module);
    }

    /// Gets a module from its original path.
    #[inline]
    #[must_use]
    pub fn get(&self, path: &Path) -> Option<crate::Module> {
        self.get_with_attributes(path, &[])
    }

    /// Gets a module from its original path and attributes.
    #[inline]
    #[must_use]
    pub fn get_with_attributes(
        &self,
        path: &Path,
        attributes: &[ImportAttribute],
    ) -> Option<crate::Module> {
        self.module_map
            .borrow()
            .get(&ModuleCacheKey::new(path.to_path_buf(), attributes))
            .cloned()
    }
}

impl ModuleLoader for SimpleModuleLoader {
    fn load_imported_module(
        self: Rc<Self>,
        referrer: Referrer,
        request: ModuleRequest,
        context: &RefCell<&mut Context>,
    ) -> impl Future<Output = crate::JsResult<crate::Module>> {
        let result = (|| {
            let path = resolve_module_specifier(
                Some(&self.root),
                request.specifier(),
                referrer.path().as_deref(),
                &mut context.borrow_mut(),
            )?;

            if let Some(module) = self.get_with_attributes(&path, request.attributes()) {
                return Ok(module);
            }
            let module = Self::parse(&path, &request, context).into_rooted(&context.borrow())?;
            self.insert_with_attributes(path, request.attributes(), module.clone());
            Ok(module)
        })();

        async { result }
    }
}

impl SimpleModuleLoader {
    fn parse(
        path: &Path,
        request: &ModuleRequest,
        context: &RefCell<&mut Context>,
    ) -> JsResult<Module> {
        let short_path = request.specifier().to_std_string_escaped();

        // Check for import attribute type
        let mut module_type = None;
        let type_key = js_string!("type");
        for attr in request.attributes() {
            if attr.key() == &type_key {
                module_type = Some(attr.value());
            }
        }

        if path
            .extension()
            .is_some_and(|ext| ext.to_string_lossy() == "json")
        {
            let is_json_type = module_type.is_some_and(|t| t == &js_string!("json"));
            if !is_json_type {
                return Err(JsNativeError::typ()
                    .with_message(format!(
                        "module `{short_path}` needs an import attribute of type \"json\""
                    ))
                    .into());
            }
        }
        let module = if let Some(ty) = module_type {
            // Handle different module types based on the type attribute
            match ty.to_std_string_escaped().as_str() {
                "json" => {
                    // Load and parse as JSON module
                    let json_content = std::fs::read_to_string(path).map_err(|err| {
                        JsNativeError::typ()
                            .with_message(format!("could not open file `{short_path}`"))
                            .with_cause(JsError::from_rust(err))
                    })?;
                    let json_string = js_string!(json_content.as_str());
                    Module::parse_json(json_string, &mut context.borrow_mut()).map_err(|err| {
                        JsNativeError::syntax()
                            .with_message(format!("could not parse JSON module `{short_path}`"))
                            .with_cause(err)
                    })?
                }
                other => {
                    // Unknown module type
                    return Err(JsNativeError::typ()
                        .with_message(format!(
                            "unsupported module type `{other}` for module `{short_path}`"
                        ))
                        .into());
                }
            }
        } else {
            // No type attribute, load as regular JavaScript module
            let source = Source::from_filepath(path).map_err(|err| {
                JsNativeError::typ()
                    .with_message(format!("could not open file `{short_path}`"))
                    .with_cause(JsError::from_rust(err))
            })?;
            Module::parse(source, None, &mut context.borrow_mut()).map_err(|err| {
                JsNativeError::syntax()
                    .with_message(format!("could not parse module `{short_path}`"))
                    .with_cause(err)
            })?
        };

        Ok(module)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use test_case::test_case;

    use super::*;

    // Tests on Windows and Linux are different because of the path separator and the definition
    // of absolute paths.
    #[rustfmt::skip]
    #[cfg(target_family = "unix")]
    #[test_case(Some("/hello/ref.js"),      "a.js",             Ok("/base/a.js"))]
    #[test_case(Some("/base/ref.js"),       "./b.js",           Ok("/base/b.js"))]
    #[test_case(Some("/base/other/ref.js"), "./c.js",           Ok("/base/other/c.js"))]
    #[test_case(Some("/base/other/ref.js"), "../d.js",          Ok("/base/d.js"))]
    #[test_case(Some("/base/ref.js"),        "e.js",            Ok("/base/e.js"))]
    #[test_case(Some("/base/ref.js"),        "./f.js",          Ok("/base/f.js"))]
    #[test_case(Some("./ref.js"),           "./g.js",           Ok("/base/g.js"))]
    #[test_case(Some("./other/ref.js"),     "./other/h.js",     Ok("/base/other/other/h.js"))]
    #[test_case(Some("./other/ref.js"),     "./other/../h1.js", Ok("/base/other/h1.js"))]
    #[test_case(Some("./other/ref.js"),     "./../h2.js",       Ok("/base/h2.js"))]
    #[test_case(None,                       "./i.js",           Err(()))]
    #[test_case(None,                       "j.js",             Ok("/base/j.js"))]
    #[test_case(None,                       "other/k.js",       Ok("/base/other/k.js"))]
    #[test_case(None,                       "other/../../l.js", Err(()))]
    #[test_case(Some("/base/ref.js"),       "other/../../m.js", Err(()))]
    #[test_case(None,                       "../n.js",          Err(()))]
    fn resolve_test(ref_path: Option<&str>, spec: &str, expected: Result<&str, ()>) {
        let base = PathBuf::from("/base");

        let mut context = Context::default();
        let spec = js_string!(spec);
        let ref_path = ref_path.map(PathBuf::from);

        let actual = resolve_module_specifier(
            Some(&base),
            &spec,
            ref_path.as_deref(),
            &mut context,
        );
        assert_eq!(actual.map_err(|_| ()), expected.map(PathBuf::from));
    }

    // This tests the same cases as the previous test, but without a base path.
    #[rustfmt::skip]
    #[cfg(target_family = "unix")]
    #[test_case(Some("hello/ref.js"),       "a.js",             Ok("a.js"))]
    #[test_case(Some("base/ref.js"),        "./b.js",           Ok("base/b.js"))]
    #[test_case(Some("base/other/ref.js"),  "./c.js",           Ok("base/other/c.js"))]
    #[test_case(Some("base/other/ref.js"),  "../d.js",          Ok("base/d.js"))]
    #[test_case(Some("base/ref.js"),        "e.js",             Ok("e.js"))]
    #[test_case(Some("base/ref.js"),        "./f.js",           Ok("base/f.js"))]
    #[test_case(Some("./ref.js"),           "./g.js",           Ok("g.js"))]
    #[test_case(Some("./other/ref.js"),     "./other/h.js",     Ok("other/other/h.js"))]
    #[test_case(Some("./other/ref.js"),     "./other/../h1.js", Ok("other/h1.js"))]
    #[test_case(Some("./other/ref.js"),     "./../h2.js",       Ok("h2.js"))]
    #[test_case(None,                       "./i.js",           Err(()))]
    #[test_case(None,                       "j.js",             Ok("j.js"))]
    #[test_case(None,                       "other/k.js",       Ok("other/k.js"))]
    #[test_case(None,                       "other/../../l.js", Err(()))]
    #[test_case(Some("/base/ref.js"),       "other/../../m.js", Err(()))]
    #[test_case(None,                       "../n.js",          Err(()))]
    fn resolve_test_no_base(ref_path: Option<&str>, spec: &str, expected: Result<&str, ()>) {
        let mut context = Context::default();
        let spec = js_string!(spec);
        let ref_path = ref_path.map(PathBuf::from);

        let actual = resolve_module_specifier(
            None,
            &spec,
            ref_path.as_deref(),
            &mut context,
        );
        assert_eq!(actual.map_err(|_| ()), expected.map(PathBuf::from));
    }

    #[rustfmt::skip]
    #[cfg(target_family = "windows")]
    #[test_case(Some("a:\\hello\\ref.js"),       "a.js",                Ok("a:\\base\\a.js"))]
    #[test_case(Some("a:\\base\\ref.js"),        "./b.js",              Ok("a:\\base\\b.js"))]
    #[test_case(Some("a:\\base\\other\\ref.js"), "./c.js",              Ok("a:\\base\\other\\c.js"))]
    #[test_case(Some("a:\\base\\other\\ref.js"), "../d.js",             Ok("a:\\base\\d.js"))]
    #[test_case(Some("a:\\base\\ref.js"),        "e.js",                Ok("a:\\base\\e.js"))]
    #[test_case(Some("a:\\base\\ref.js"),        "./f.js",              Ok("a:\\base\\f.js"))]
    #[test_case(Some(".\\ref.js"),               "./g.js",              Ok("a:\\base\\g.js"))]
    #[test_case(Some(".\\other\\ref.js"),        "./other/h.js",        Ok("a:\\base\\other\\other\\h.js"))]
    #[test_case(Some(".\\other\\ref.js"),        "./other/../h1.js",    Ok("a:\\base\\other\\h1.js"))]
    #[test_case(Some(".\\other\\ref.js"),        "./../h2.js",          Ok("a:\\base\\h2.js"))]
    #[test_case(None,                            "./i.js",              Err(()))]
    #[test_case(None,                            "j.js",                Ok("a:\\base\\j.js"))]
    #[test_case(None,                            "other/k.js",          Ok("a:\\base\\other\\k.js"))]
    #[test_case(None,                            "other/../../l.js",    Err(()))]
    #[test_case(Some("\\base\\ref.js"),          "other/../../m.js",    Err(()))]
    #[test_case(None,                            "../n.js",             Err(()))]
    fn resolve_test(ref_path: Option<&str>, spec: &str, expected: Result<&str, ()>) {
        let base = PathBuf::from("a:\\base");

        let mut context = Context::default();
        let spec = js_string!(spec);
        let ref_path = ref_path.map(PathBuf::from);

        let actual = resolve_module_specifier(
            Some(&base),
            &spec,
            ref_path.as_deref(),
            &mut context,
        );
        assert_eq!(actual.map_err(|_| ()), expected.map(PathBuf::from));
    }
}
