use std::path::Path;

use super::{MAX_AGGREGATE_ERRORS, TryNativeError};
use crate::{
    Context, JsError, JsNativeError, JsNativeErrorKind, Source,
    builtins::promise::PromiseState,
    module::Module,
    vm::{shadow_stack::ShadowEntry, source_info::SourcePath},
};
use indoc::indoc;

/// Helper to extract backtrace entries from a rejected module promise.
fn get_backtrace_from_rejection(
    context: &mut Context,
    js_code: &[u8],
    path: &str,
) -> Vec<ShadowEntry> {
    let source = Source::from_bytes(js_code).with_path(Path::new(path));
    let module = Module::parse(source, None, context).unwrap();
    let promise = module.load_link_evaluate(context);
    context.run_jobs().unwrap();

    match promise.state() {
        PromiseState::Rejected(err) => {
            let js_error = JsError::from_opaque(err);
            js_error
                .backtrace
                .as_ref()
                .expect("error should have a backtrace")
                .iter()
                .cloned()
                .collect()
        }
        PromiseState::Fulfilled(_) => panic!("Module should have thrown an error"),
        PromiseState::Pending => panic!("Module evaluation should not be pending"),
    }
}

/// Assert that a `ShadowEntry::Bytecode` frame matches expected function name, path, line, and column.
#[track_caller]
fn assert_bytecode_frame(
    entry: &ShadowEntry,
    expected_fn: &str,
    expected_path: &Path,
    expected_line: u32,
    expected_col: u32,
) {
    match entry {
        ShadowEntry::Bytecode { pc, source_info } => {
            assert_eq!(
                source_info.function_name().to_std_string_escaped(),
                expected_fn,
                "function name mismatch"
            );
            assert_eq!(
                source_info.map().path(),
                &SourcePath::Path(expected_path.into()),
                "path mismatch"
            );
            let pos = source_info
                .map()
                .find(*pc)
                .expect("should have a source position");
            assert_eq!(pos.line_number(), expected_line, "line number mismatch");
            assert_eq!(pos.column_number(), expected_col, "column number mismatch");
        }
        ShadowEntry::Native { .. } => panic!("expected Bytecode frame, got Native"),
        ShadowEntry::Resolved(_) => panic!("expected Bytecode frame, got Resolved"),
    }
}

/// Assert that a `ShadowEntry` is a `Native` frame.
#[track_caller]
fn assert_native_frame(entry: &ShadowEntry) {
    assert!(
        matches!(entry, ShadowEntry::Native { .. }),
        "expected Native frame, got Bytecode"
    );
}

/// Test that errors caught by internal handlers (e.g. async module evaluation)
/// preserve their backtrace through promise rejection (`JsError` -> `JsValue` -> `JsError`).
#[test]
fn backtrace_preserved_through_promise_rejection() {
    let mut context = Context::default();
    let entries = get_backtrace_from_rejection(
        &mut context,
        indoc! {br#"
            let x = undefined;
            x()
        "#},
        "test.js",
    );

    let path = Path::new("test.js");

    // Backtrace stored bottom-up: [Native (call site), Bytecode (<main>)]
    assert_eq!(entries.len(), 2, "expected 2 backtrace entries");
    assert_native_frame(&entries[0]);
    assert_bytecode_frame(&entries[1], "<main>", path, 2, 2);
}

/// Test that nested call frames produce a full backtrace through the
/// promise rejection round-trip.
#[test]
fn nested_backtrace_preserved_through_promise_rejection() {
    let mut context = Context::default();
    let entries = get_backtrace_from_rejection(
        &mut context,
        indoc! {br#"
            function foo() {
                function baz() {
                    import.meta.non_existent()
                }
                baz()
            }

            foo()
        "#},
        "test.js",
    );

    let path = Path::new("test.js");

    // Backtrace stored bottom-up: [Native, <main>, foo, baz]
    assert_eq!(entries.len(), 4, "expected 4 backtrace entries");
    assert_native_frame(&entries[0]);
    assert_bytecode_frame(&entries[1], "<main>", path, 8, 4);
    assert_bytecode_frame(&entries[2], "foo", path, 5, 8);
    assert_bytecode_frame(&entries[3], "baz", path, 3, 33);
}

/// Test that an explicit `throw new Error(...)` inside a module also preserves
/// the backtrace through the promise rejection round-trip.
#[test]
fn explicit_throw_backtrace_preserved_through_promise_rejection() {
    let mut context = Context::default();
    let entries = get_backtrace_from_rejection(
        &mut context,
        indoc! {br#"
            function foo() {
                throw new Error("test")
            }
            foo()
        "#},
        "test.js",
    );

    let path = Path::new("test.js");

    // Backtrace stored bottom-up: [Native, <main>, foo]
    assert_eq!(entries.len(), 3, "expected 3 backtrace entries");
    assert_native_frame(&entries[0]);
    assert_bytecode_frame(&entries[1], "<main>", path, 4, 4);
    assert_bytecode_frame(&entries[2], "foo", path, 2, 11);
}

/// Sanity check: `context.eval()` errors include a backtrace (relates to
/// <https://github.com/boa-dev/boa/discussions/4475>).
#[test]
fn eval_error_has_backtrace() {
    let mut context = Context::default();
    let code = indoc! {br#"
        const a = 0;
        iWillCauseAnError
        const b = a + 1;
    "#};
    let source = Source::from_reader(code.as_slice(), Some(Path::new("test.js")));
    match context.eval(source) {
        Ok(_) => panic!("Should have thrown a ReferenceError"),
        Err(e) => {
            assert!(e.backtrace.is_some(), "eval error should have a backtrace");
            let entries: Vec<_> = e.backtrace.as_ref().unwrap().iter().collect();
            assert!(
                !entries.is_empty(),
                "backtrace should have at least one entry"
            );
        }
    }
}

/// Evaluates `js_code` and converts the resulting error into a native error.
fn try_native_of(js_code: &str) -> Result<JsNativeError, TryNativeError> {
    let context = &mut Context::default();
    let error = context.eval(Source::from_bytes(js_code)).unwrap();
    JsError::from_opaque(error).try_native(context)
}

/// Returns the inner errors of an aggregate error.
fn aggregate_errors(error: &JsNativeError) -> &[JsError] {
    match error.kind() {
        JsNativeErrorKind::Aggregate(errors) => errors,
        kind => panic!("expected an aggregate error, got {kind:?}"),
    }
}

#[test]
fn try_native_rejects_aggregate_with_huge_sparse_errors() {
    let result = try_native_of(
        "const e = new AggregateError([]);
        e.errors = new Array(2 ** 32 - 1);
        e",
    );
    assert!(matches!(
        result,
        Err(TryNativeError::TooManyErrors {
            length: 4_294_967_295,
            max: MAX_AGGREGATE_ERRORS,
        })
    ));
}

#[test]
fn try_native_aggregate_length_limit_is_inclusive() {
    let with_length = |length: u64| {
        try_native_of(&format!(
            "const e = new AggregateError([]);
            e.errors = new Array({length});
            e"
        ))
    };

    let error = with_length(MAX_AGGREGATE_ERRORS).unwrap();
    assert_eq!(aggregate_errors(&error).len() as u64, MAX_AGGREGATE_ERRORS);

    assert!(matches!(
        with_length(MAX_AGGREGATE_ERRORS + 1),
        Err(TryNativeError::TooManyErrors { .. })
    ));
}

#[test]
fn try_native_aggregate_reads_holes_through_the_prototype() {
    let error = try_native_of(
        "const e = new AggregateError([]);
        e.errors = new Array(2);
        Object.setPrototypeOf(e.errors, new Proxy(Array.prototype, {
            get(target, key, receiver) {
                return key === '0' || key === '1'
                    ? new Error('proxy ' + key)
                    : Reflect.get(target, key, receiver);
            },
        }));
        e",
    )
    .unwrap();

    let context = &mut Context::default();
    let messages: Vec<_> = aggregate_errors(&error)
        .iter()
        .map(|e| e.try_native(context).unwrap().message().to_string())
        .collect();
    assert_eq!(messages, ["proxy 0", "proxy 1"]);
}
