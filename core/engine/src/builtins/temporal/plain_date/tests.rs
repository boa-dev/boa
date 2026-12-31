use crate::{JsNativeErrorKind, TestAction, js_string, run_test_actions};

#[test]
fn property_bag_null_option_value() {
    run_test_actions([TestAction::assert_native_error(
        "Temporal.PlainDate.from({ year: 1976, month: 11, day: 18}, null)",
        JsNativeErrorKind::Type,
        "GetOptionsObject: provided options is not an object",
    )]);
}

#[test]
fn pd_null_option_value() {
    run_test_actions([TestAction::assert_native_error(
        "Temporal.PlainDate.from(new Temporal.PlainDate(1976, 11, 18), null)",
        JsNativeErrorKind::Type,
        "GetOptionsObject: provided options is not an object",
    )]);
}

#[test]
fn pdt_null_option_value() {
    run_test_actions([TestAction::assert_native_error(
        "Temporal.PlainDate.from(new Temporal.PlainDateTime(1976, 11, 18), null)",
        JsNativeErrorKind::Type,
        "GetOptionsObject: provided options is not an object",
    )]);
}

#[test]
fn zdt_null_option_value() {
    run_test_actions([TestAction::assert_native_error(
        "Temporal.PlainDate.from(new Temporal.ZonedDateTime(0n, 'UTC'), null)",
        JsNativeErrorKind::Type,
        "GetOptionsObject: provided options is not an object",
    )]);
}

#[test]
fn string_null_option_value() {
    run_test_actions([TestAction::assert_native_error(
        "Temporal.PlainDate.from('1976-11-18Z', null)",
        JsNativeErrorKind::Range,
        "RangeError: Unexpected character found after parsing was completed.",
    )]);
}

#[cfg(feature = "intl_bundled")]
#[test]
fn to_locale_string_uses_locale_and_options() {
    run_test_actions([
        TestAction::assert_eq(
            "new Temporal.PlainDate(1976, 11, 18).toLocaleString('en-US')",
            js_string!("11/18/1976"),
        ),
        TestAction::assert_eq(
            "new Temporal.PlainDate(1976, 11, 18).toLocaleString('en-US', { month: 'long', day: 'numeric', year: 'numeric' })",
            js_string!("November 18, 1976"),
        ),
    ]);
}
