use indoc::indoc;

use crate::{JsNativeErrorKind, TestAction, js_string, run_test_actions};

#[test]
fn with_overflow_reject_throws_on_negative_components() {
    // Temporal Builtin tests.
    run_test_actions([
        TestAction::run(indoc! {"
            let plain = new Temporal.PlainTime();
            let options = {overflow: 'reject'};
        "}),
        TestAction::assert_native_error(
            "plain.with({hour: -1}, options)",
            JsNativeErrorKind::Range,
            "time value 'hour' not in 0..23: -1",
        ),
        TestAction::assert_native_error(
            "plain.with({minute: -1}, options)",
            JsNativeErrorKind::Range,
            "time value 'minute' not in 0..59: -1",
        ),
        TestAction::assert_native_error(
            "plain.with({second: -1}, options)",
            JsNativeErrorKind::Range,
            "time value 'second' not in 0..59: -1",
        ),
        TestAction::assert_native_error(
            "plain.with({millisecond: -1}, options)",
            JsNativeErrorKind::Range,
            "time value 'millisecond' not in 0..999: -1",
        ),
        TestAction::assert_native_error(
            "plain.with({microsecond: -1}, options)",
            JsNativeErrorKind::Range,
            "time value 'microsecond' not in 0..999: -1",
        ),
        TestAction::assert_native_error(
            "plain.with({nanosecond: -1}, options)",
            JsNativeErrorKind::Range,
            "time value 'nanosecond' not in 0..999: -1",
        ),
    ]);
}

#[cfg(feature = "intl_bundled")]
#[test]
fn to_locale_string_uses_locale_and_options() {
    run_test_actions([TestAction::assert_eq(
        "new Temporal.PlainTime(15, 23, 30).toLocaleString('en-US', { hour: 'numeric', minute: '2-digit', second: '2-digit' })",
        js_string!("3:23:30\u{202f}PM"),
    )]);
}
