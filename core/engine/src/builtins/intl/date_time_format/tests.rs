use indoc::indoc;

use crate::{TestAction, run_test_actions};

// Intl.DateTimeFormat tests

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
        TestAction::assert_eq("result === '12/20/20'", true),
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

#[cfg(feature = "temporal")]
#[test]
fn dtf_plain_date() {
    use crate::{JsNativeErrorKind, js_string};

    run_test_actions([
        TestAction::run(indoc! {"
            const date = new Temporal.PlainDate(2024, 1, 2);
            const basic = new Intl.DateTimeFormat('en-US');
            const basicParts = basic.formatToParts(date);

            const styleDate = new Temporal.PlainDate(2021, 8, 4);
            styleDate.valueOf = () => { throw new Error('unexpected coercion'); };
            const dateStyleLong = new Intl.DateTimeFormat('en-US', {
                dateStyle: 'long',
                timeZone: 'Pacific/Apia',
            });
            const mixed = new Intl.DateTimeFormat('en-US', {
                dateStyle: 'long',
                timeStyle: 'short',
                timeZone: 'Pacific/Apia',
            });
            const zoned = new Intl.DateTimeFormat('en-US', {
                day: 'numeric',
                timeZoneName: 'long',
                timeZone: 'Pacific/Apia',
            });
            const tzOnly = new Intl.DateTimeFormat('en-US', {
                timeZoneName: 'long',
                timeZone: 'Pacific/Apia',
            });
            const buddhistFmt = new Intl.DateTimeFormat('en-US-u-ca-buddhist');
            const buddhistDate = styleDate.withCalendar('buddhist');
            const isoFmt = new Intl.DateTimeFormat('en', { calendar: 'iso8601' });
            const minDate = new Temporal.PlainDate(-271821, 4, 19, 'iso8601');
            const maxDate = new Temporal.PlainDate(275760, 9, 13, 'iso8601');
            const minParts = isoFmt.formatToParts(minDate);
            const maxParts = isoFmt.formatToParts(maxDate);
            const findPart = (parts, type) => parts.find(p => p.type === type).value;
        "}),
        TestAction::assert_eq("basic.format(date)", js_string!("1/2/24")),
        TestAction::assert_eq(
            "basicParts.map(p => p.type + '=' + p.value).join(',')",
            js_string!("month=1,literal=/,day=2,literal=/,year=24"),
        ),
        TestAction::assert_eq(
            "basicParts.map(p => p.value).join('') === basic.format(date)",
            true,
        ),
        TestAction::assert_eq(
            "dateStyleLong.format(styleDate)",
            js_string!("August 4, 2021"),
        ),
        TestAction::assert_eq("mixed.format(styleDate)", js_string!("August 4, 2021")),
        TestAction::assert_eq("zoned.format(styleDate)", js_string!("4")),
        TestAction::assert_eq(
            "zoned.formatToParts(styleDate).map(p => p.type + '=' + p.value).join(',')",
            js_string!("day=4"),
        ),
        TestAction::assert_eq("tzOnly.format(styleDate)", js_string!("8/4/21")),
        TestAction::assert_eq(
            "buddhistFmt.format(buddhistDate)",
            js_string!("8/4/2564 BE"),
        ),
        TestAction::assert_eq("buddhistFmt.format(styleDate)", js_string!("8/4/2564 BE")),
        TestAction::assert_eq("findPart(minParts, 'month')", js_string!("4")),
        TestAction::assert_eq("findPart(minParts, 'day')", js_string!("19")),
        TestAction::assert_eq(
            "findPart(minParts, 'year') === '271822' || findPart(minParts, 'year') === '-271821'",
            true,
        ),
        TestAction::assert_eq("findPart(maxParts, 'year')", js_string!("275760")),
        TestAction::assert_eq("findPart(maxParts, 'month')", js_string!("9")),
        TestAction::assert_eq("findPart(maxParts, 'day')", js_string!("13")),
        TestAction::assert_native_error(
            "new Intl.DateTimeFormat('en', { timeStyle: 'short' }).format(styleDate)",
            JsNativeErrorKind::Type,
            "date format has no fields in common with PlainDate",
        ),
        TestAction::assert_native_error(
            "new Intl.DateTimeFormat('en', { hour: 'numeric' }).formatToParts(styleDate)",
            JsNativeErrorKind::Type,
            "date format has no fields in common with PlainDate",
        ),
        TestAction::assert_native_error(
            "mixed.formatToParts(buddhistDate)",
            JsNativeErrorKind::Range,
            "calendar is incompatible with DateTimeFormat",
        ),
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
