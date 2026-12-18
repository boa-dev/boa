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

#[test]
#[cfg(feature = "intl")]
fn to_locale_string_checks_styles_after_reading_options() {
    use crate::JsNativeErrorKind;

    run_test_actions([
        TestAction::run(indoc::indoc! {"
            const dt = new Temporal.PlainDateTime(2000, 5, 2, 12, 34, 56);
            const log = [];
            const options = {
                get timeZone() { log.push('timeZone'); },
                get year() { log.push('year'); return 'numeric'; },
                get formatMatcher() { log.push('formatMatcher'); },
                get dateStyle() { log.push('dateStyle'); return 'short'; },
                get timeStyle() { log.push('timeStyle'); }
            };
        "}),
        TestAction::assert_native_error(
            "dt.toLocaleString.call({}, 'en', options)",
            JsNativeErrorKind::Type,
            "object does not contain required internal slot `PlainDateTime`",
        ),
        TestAction::assert_eq("log.length", 0),
        TestAction::assert_native_error(
            "dt.toLocaleString('en', options)",
            JsNativeErrorKind::Type,
            "cannot have explicit format components when timeStyle or dateStyle is defined",
        ),
        TestAction::assert("log.join() === 'timeZone,year,formatMatcher,dateStyle,timeStyle'"),
        TestAction::assert_native_error(
            "dt.toLocaleString('en', { timeStyle: 'short', fractionalSecondDigits: 3 })",
            JsNativeErrorKind::Type,
            "cannot have explicit format components when timeStyle or dateStyle is defined",
        ),
        TestAction::assert(
            "dt.toLocaleString('en', { dateStyle: 'short', timeStyle: 'long', year: undefined }) === '2000-05-02T12:34:56'",
        ),
    ]);
}
