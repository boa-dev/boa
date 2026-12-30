use indoc::indoc;

use crate::{TestAction, js_string, run_test_actions};

// Intl.DateTimeFormat tests

#[cfg(feature = "intl_bundled")]
#[test]
fn dtf_resolved_options_returns_fresh_object() {
    run_test_actions([
        TestAction::run(indoc! {"
            const formatter = new Intl.DateTimeFormat('en-US', { timeZone: 'UTC' });
            const first = formatter.resolvedOptions();
            first.timeZone = 'changed';
            const second = formatter.resolvedOptions();
        "}),
        TestAction::assert_eq("first === second", false),
        TestAction::assert_eq("first.timeZone", js_string!("changed")),
        TestAction::assert_eq("second.timeZone", js_string!("UTC")),
    ]);
}

#[cfg(feature = "intl_bundled")]
#[test]
fn dtf_basic() {
    run_test_actions([
        TestAction::run(indoc! {"
            // Setup date
            const date = new Date(Date.UTC(2020, 11, 20, 3, 23, 16, 738));

            let formatter = new Intl.DateTimeFormat('en-US');
            let result = formatter.format(date);
        "}),
        TestAction::assert_eq("result === '12/20/2020'", true),
    ]);
    run_test_actions([
        TestAction::run(indoc! {"
            // Setup date
            const date = new Date(Date.UTC(2020, 11, 20, 3, 23, 16, 738));

            let formatter = new Intl.DateTimeFormat('en-US', { dateStyle: 'full' });
            let result = formatter.format(date);
        "}),
        TestAction::assert_eq("result === 'Sunday, December 20, 2020'", true),
    ]);
    run_test_actions([
        TestAction::run(indoc! {"
            // Setup date
            const date = new Date(Date.UTC(2020, 11, 20, 3, 23, 16, 738));

            let formatter = new Intl.DateTimeFormat('en-GB');
            let result = formatter.format(date);
        "}),
        TestAction::assert_eq("result === '20/12/2020'", true),
    ]);
    run_test_actions([
        TestAction::run(indoc! {"
            // Setup date
            const date = new Date(Date.UTC(2020, 11, 20, 3, 23, 16, 738));

            let formatter = new Intl.DateTimeFormat('en-GB', {
                dateStyle: 'full',
                timeStyle: 'long',
            });
            let result = formatter.format(date);
        "}),
        TestAction::assert_eq("result === 'Sunday, 20 December 2020 at 03:23:16'", true),
    ]);
    run_test_actions([
        TestAction::run(indoc! {"
            // Setup date
            const date = new Date(Date.UTC(2020, 11, 20, 3, 23, 16, 738));

            let formatter = new Intl.DateTimeFormat('en-GB', {
                dateStyle: 'full',
                timeStyle: 'long',
                timeZone: 'Australia/Sydney',
            });
            let result = formatter.format(date);
        "}),
        TestAction::assert_eq("result === 'Sunday, 20 December 2020 at 14:23:16'", true),
    ]);
}

#[cfg(feature = "intl_bundled")]
#[test]
fn date_to_locale_string() {
    run_test_actions([
        TestAction::run(indoc! {"
            // Setup date
            const date = new Date(Date.UTC(2021, 3, 12, 6, 7));

            let result = date.toLocaleString('en-US', { dateStyle: 'short' });
        "}),
        TestAction::assert_eq("result === '4/12/21'", true),
    ]);
    run_test_actions([
        TestAction::run(indoc! {"
            // Setup date
            const date = new Date(Date.UTC(2021, 3, 12, 6, 7));

            let result = date.toLocaleString('en-US', { timeStyle: 'short' });
        "}),
        TestAction::assert_eq("result === '6:07\u{202f}AM'", true),
    ]);
}

#[cfg(feature = "intl_bundled")]
#[test]
fn dtf_ctor_observable_behavior() {
    run_test_actions([
        TestAction::run(indoc! {"
            const expected = [];

            const proxyConstructor = new Proxy(Intl.DateTimeFormat, {
              get(target, prop) {
                if (prop === 'prototype') {
                  expected.push('prototype-access');
                }
                return target[prop];
              }
            });

            try {
              new proxyConstructor('en', { timeZone: 'Invalid/Zone' });
            } catch (e) {
              expected.push('error-thrown');
            }
        "}),
        TestAction::assert_eq("expected.length === 2", true),
        TestAction::assert_eq("expected[0] === 'prototype-access'", true),
        TestAction::assert_eq("expected[1] === 'error-thrown'", true),
    ]);
}

#[test]
fn numeric_date_year() {
    run_test_actions([
        TestAction::run(indoc! {"
            const date = new Date(Date.UTC(2027, 2, 10, 12));
            const numeric = { year: 'numeric', month: 'numeric', day: 'numeric', timeZone: 'UTC' };
        "}),
        TestAction::assert_eq("date.toLocaleDateString('en-CA')", js_string!("2027-03-10")),
        TestAction::assert_eq(
            "new Intl.DateTimeFormat('en-CA', numeric).format(date)",
            js_string!("2027-03-10"),
        ),
        TestAction::assert_eq(
            "date.toLocaleDateString('en-US', numeric)",
            js_string!("3/10/2027"),
        ),
        TestAction::assert_eq(
            "date.toLocaleDateString('en-US', { dateStyle: 'short', timeZone: 'UTC' })",
            js_string!("3/10/27"),
        ),
        TestAction::assert_eq(
            "date.toLocaleDateString('en-US', { ...numeric, year: '2-digit' })",
            js_string!("3/10/27"),
        ),
    ]);
}

#[cfg(feature = "intl_bundled")]
#[test]
fn dtf_time_without_hour() {
    run_test_actions([
        TestAction::run(indoc! {"
            const time = Date.UTC(2020, 0, 1, 13, 2, 3, 567);
            const dtf = (options, locale = 'en-US') =>
                new Intl.DateTimeFormat(locale, { ...options, timeZone: 'UTC' });
            const parts = (options, locale) => dtf(options, locale)
                .formatToParts(time).map(p => p.type + '=' + p.value).join('|');
            const minute = 'numeric', second = 'numeric';
        "}),
        TestAction::assert_eq("dtf({ minute }).format(time)", js_string!("2")),
        TestAction::assert_eq("dtf({ second }).format(time)", js_string!("3")),
        TestAction::assert_eq("dtf({ minute, second }).format(time)", js_string!("02:03")),
        TestAction::assert_eq(
            "dtf({ fractionalSecondDigits: 3 }).format(time)",
            js_string!("567"),
        ),
        TestAction::assert_eq(
            "parts({ minute, second, fractionalSecondDigits: 2 })",
            js_string!("minute=02|literal=:|second=03|literal=.|fractionalSecond=56"),
        ),
        TestAction::assert_eq(
            "parts({ second, fractionalSecondDigits: 1 }, 'de')",
            js_string!("second=3|literal=,|fractionalSecond=5"),
        ),
        // The hour is still there when it is requested.
        TestAction::assert_eq(
            "dtf({ hour: 'numeric', minute, second }).format(time)",
            js_string!("1:02:03\u{202f}PM"),
        ),
    ]);
}

#[cfg(feature = "intl_bundled")]
#[test]
fn dtf_format_range_without_hour() {
    run_test_actions([
        TestAction::run(indoc! {"
            const time = Date.UTC(2020, 0, 1, 13, 2, 3, 567);
            const range = (options, end) => new Intl.DateTimeFormat('en-US', {
                ...options, timeZone: 'UTC'
            }).formatRange(time, time + end);
            const minute = 'numeric', second = 'numeric';
        "}),
        TestAction::assert_eq(
            "range({ minute, second }, 61000)",
            js_string!("02:03\u{2009}–\u{2009}03:04"),
        ),
        // Equal at the displayed precision.
        TestAction::assert_eq("range({ minute, second }, 400)", js_string!("02:03")),
        TestAction::assert_eq("range({ minute }, 50000)", js_string!("2")),
        // The same minute and second, one hour later.
        TestAction::assert_eq(
            "range({ minute, second }, 3600000)",
            js_string!("02:03\u{2009}–\u{2009}02:03"),
        ),
    ]);
}
