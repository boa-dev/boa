//! Boa's implementation of ECMAScript's Scripts.
//!
//! This module contains the [`Script`] type, which represents a [**Script Record**][script].
//!
//! More information:
//!  - [ECMAScript reference][spec]
//!
//! [spec]: https://tc39.es/ecma262/#sec-scripts
//! [script]: https://tc39.es/ecma262/#sec-script-records

pub(crate) mod internal;

pub(crate) use internal::*;

use crate::handles::{IntoRooted, Ref, record::RecordRoot};
use crate::{Context, HostDefined, JsResult, JsValue, Realm, vm::CodeBlock};
use boa_parser::{Source, source::ReadChar};
use std::{fmt, path::PathBuf};

/// ECMAScript's [**Script Record**][spec].
///
/// [spec]: https://tc39.es/ecma262/#sec-script-records
#[derive(Clone)]
pub struct Script(RecordRoot<internal::Script>);

impl Script {
    pub(crate) fn raw(&self) -> internal::Script {
        self.0.raw()
    }

    pub(crate) fn raw_in(&self, context: &Context) -> internal::Script {
        self.0.raw_in(context)
    }

    /// Gets the realm of this script.
    #[must_use]
    pub fn realm(&self) -> Realm {
        Realm::reached_from(self.0.anchor(), self.raw().realm())
    }

    /// Returns the [`ECMAScript specification`][spec] defined [`\[\[HostDefined\]\]`][`HostDefined`] field of the [`Script`].
    ///
    /// [spec]: https://tc39.es/ecma262/#script-record
    #[must_use]
    pub fn host_defined(&self) -> Ref<'_, HostDefined> {
        let pin = self.0.pin();
        // SAFETY: the root keeps the script alive while `self` is, and the
        // pin keeps it in place while the guard is alive.
        Ref::plain(unsafe { self.raw().host_defined_unbounded() }, pin)
    }

    /// Abstract operation [`ParseScript ( sourceText, realm, hostDefined )`][spec].
    ///
    /// Parses the provided `src` as an ECMAScript script, returning an error if parsing fails.
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-parse-script
    pub fn parse<R: ReadChar>(
        src: Source<'_, R>,
        realm: Option<Realm>,
        context: &mut Context,
    ) -> JsResult<Self> {
        let realm = realm.map(|realm| realm.raw_in(context));
        internal::Script::parse(src, realm, context).into_rooted(context)
    }

    /// Evaluates this script and returns its result.
    ///
    /// Note that this won't run any scheduled promise jobs; you need to call [`Context::run_jobs`]
    /// on the context or [`JobExecutor::run_jobs`] on the provided queue to run them.
    ///
    /// [`JobExecutor::run_jobs`]: crate::job::JobExecutor::run_jobs
    pub fn evaluate(&self, context: &mut Context) -> JsResult<JsValue> {
        let raw = self.raw_in(context);
        raw.evaluate(context).into_rooted(context)
    }

    /// Compiles the script's bytecode, without running it. Does nothing if
    /// the script was already compiled.
    ///
    /// # Errors
    ///
    /// If compiling the script fails.
    pub fn compile(&self, context: &mut Context) -> JsResult<()> {
        let raw = self.raw_in(context);
        raw.codeblock(context)
            .map(|_| ())
            .map_err(|err| err.into_rooted(context))
    }

    /// Compiles the script's bytecode, like [`compile`](Self::compile),
    /// and calls `f` with it.
    ///
    /// `f` cannot run JavaScript, so the code block stays in place while `f`
    /// reads it.
    ///
    /// # Errors
    ///
    /// If compiling the script fails.
    pub fn with_codeblock<R>(
        &self,
        context: &mut Context,
        f: impl FnOnce(&CodeBlock) -> R,
    ) -> JsResult<R> {
        let raw = self.raw_in(context);
        match raw.codeblock(context) {
            Ok(codeblock) => Ok(f(&codeblock)),
            Err(err) => Err(err.into_rooted(context)),
        }
    }

    /// Evaluates this script and returns its result, periodically yielding to the executor
    /// in order to avoid blocking the current thread.
    ///
    /// This uses an implementation defined amount of "clock cycles" that need to pass before
    /// execution is suspended. See [`Script::evaluate_async_with_budget`] if you want to also
    /// customize this parameter.
    #[allow(clippy::future_not_send)]
    pub async fn evaluate_async(&self, context: &mut Context) -> JsResult<JsValue> {
        self.evaluate_async_with_budget(context, 256).await
    }

    /// Evaluates this script and returns its result, yielding to the executor each time `budget`
    /// number of "clock cycles" pass.
    ///
    /// Note that "clock cycle" is in quotation marks because we can't determine exactly how many
    /// CPU clock cycles a VM instruction will take, but all instructions have a "cost" associated
    /// with them that depends on their individual complexity. We'd recommend benchmarking with
    /// different budget sizes in order to find the ideal yielding time for your application.
    #[allow(clippy::future_not_send)]
    pub async fn evaluate_async_with_budget(
        &self,
        context: &mut Context,
        budget: u32,
    ) -> JsResult<JsValue> {
        // The running frame holds the script while it runs, so the unrooted
        // handle is not read across a collection.
        let raw = self.raw_in(context);
        let result = raw.evaluate_async_with_budget(context, budget).await;
        result.into_rooted(context)
    }

    /// The path of the file the script was parsed from, if any.
    #[must_use]
    pub fn path(&self) -> Option<PathBuf> {
        self.raw().path().map(PathBuf::from)
    }
}

impl PartialEq for Script {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for Script {}

impl std::hash::Hash for Script {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl fmt::Debug for Script {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl IntoRooted for internal::Script {
    type Rooted = Script;

    #[inline]
    fn into_rooted(self, context: &Context) -> Script {
        self.root(context)
    }
}

impl internal::Script {
    #[must_use]
    pub(crate) fn root(&self, context: &Context) -> Script {
        Script(RecordRoot::new(self, context))
    }
}
