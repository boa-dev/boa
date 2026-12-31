use crate::{TestAction, run_test_actions};

#[test]
fn pdt_year_of_week_basic() {
    run_test_actions([
        TestAction::run(
            "let pdt = new Temporal.PlainDateTime(1976, 11, 18, 15, 23, 30, 123, 456, 789, 'iso8601')",
        ),
        TestAction::assert_eq("pdt.yearOfWeek", 1976),
    ]);
}

#[cfg(feature = "intl_bundled")]
#[test]
fn to_locale_string_uses_locale_and_options() {
    run_test_actions([TestAction::assert_eq(
        "new Temporal.PlainDateTime(1976, 11, 18, 15, 23, 30).toLocaleString('en-US')",
        crate::js_string!("11/18/1976, 3:23:30\u{202f}PM"),
    )]);
}
