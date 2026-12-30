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
fn dtf_calendar_option() {
    use crate::js_string;

    run_test_actions([
        TestAction::run(indoc! {"
            const epoch = new Date(0);
            const optFmt = new Intl.DateTimeFormat('en-US', {
                calendar: 'buddhist',
                year: 'numeric',
                timeZone: 'UTC',
            });
            const extFmt = new Intl.DateTimeFormat('en-US-u-ca-buddhist', {
                year: 'numeric',
                timeZone: 'UTC',
            });
            const overrideFmt = new Intl.DateTimeFormat('en-US-u-ca-hebrew', {
                calendar: 'buddhist',
                year: 'numeric',
                timeZone: 'UTC',
            });
            const gregFmt = new Intl.DateTimeFormat('en-US', {
                calendar: 'gregory',
                year: 'numeric',
                timeZone: 'UTC',
            });
            const thDefaultFmt = new Intl.DateTimeFormat('th-TH', {
                year: 'numeric',
                timeZone: 'UTC',
            });
            const formatParts = (parts) => parts.map(p => p.type + '=' + p.value).join(',');
        "}),
        TestAction::assert_eq("optFmt.resolvedOptions().locale", js_string!("en-US")),
        TestAction::assert_eq("optFmt.resolvedOptions().calendar", js_string!("buddhist")),
        TestAction::assert_eq("optFmt.format(epoch)", js_string!("2513 BE")),
        TestAction::assert_eq(
            "formatParts(optFmt.formatToParts(epoch))",
            js_string!("year=2513,literal= ,era=BE"),
        ),
        TestAction::assert_eq("optFmt.format(epoch) === extFmt.format(epoch)", true),
        TestAction::assert_eq(
            "formatParts(optFmt.formatToParts(epoch)) === formatParts(extFmt.formatToParts(epoch))",
            true,
        ),
        TestAction::assert_eq("overrideFmt.resolvedOptions().locale", js_string!("en-US")),
        TestAction::assert_eq(
            "overrideFmt.resolvedOptions().calendar",
            js_string!("buddhist"),
        ),
        TestAction::assert_eq("overrideFmt.format(epoch)", js_string!("2513 BE")),
        TestAction::assert_eq("gregFmt.resolvedOptions().calendar", js_string!("gregory")),
        TestAction::assert_eq("gregFmt.format(epoch)", js_string!("1970")),
        TestAction::assert_eq("thDefaultFmt.format(epoch)", js_string!("พ.ศ. 2513")),
    ]);
}

#[cfg(all(feature = "intl_bundled", feature = "temporal"))]
#[test]
fn dtf_plain_date_calendar_option() {
    use crate::{JsNativeErrorKind, js_string};

    run_test_actions([
        TestAction::run(indoc! {"
            const isoDate = new Temporal.PlainDate(2024, 1, 2);
            const buddhistDate = isoDate.withCalendar('buddhist');
            const gregDate = isoDate.withCalendar('gregory');
            const optFmt = new Intl.DateTimeFormat('en-US', {
                calendar: 'buddhist',
                year: 'numeric',
                timeZone: 'UTC',
            });
            const extFmt = new Intl.DateTimeFormat('en-US-u-ca-buddhist', {
                year: 'numeric',
                timeZone: 'UTC',
            });
            const gregFmt = new Intl.DateTimeFormat('en-US', {
                calendar: 'gregory',
                year: 'numeric',
                timeZone: 'UTC',
            });
            const isoFmt = new Intl.DateTimeFormat('en-US', {
                calendar: 'iso8601',
                year: 'numeric',
                timeZone: 'UTC',
            });
            const enDefaultFmt = new Intl.DateTimeFormat('en-US', {
                year: 'numeric',
                timeZone: 'UTC',
            });
            const thDefaultFmt = new Intl.DateTimeFormat('th-TH', {
                year: 'numeric',
                timeZone: 'UTC',
            });
            const formatParts = (parts) => parts.map(p => p.type + '=' + p.value).join(',');
        "}),
        TestAction::assert_eq("optFmt.resolvedOptions().locale", js_string!("en-US")),
        TestAction::assert_eq("optFmt.resolvedOptions().calendar", js_string!("buddhist")),
        TestAction::assert_eq("optFmt.format(isoDate)", js_string!("2567 BE")),
        TestAction::assert_eq(
            "formatParts(optFmt.formatToParts(isoDate))",
            js_string!("year=2567,literal= ,era=BE"),
        ),
        TestAction::assert_eq("optFmt.format(buddhistDate)", js_string!("2567 BE")),
        TestAction::assert_eq(
            "formatParts(optFmt.formatToParts(buddhistDate))",
            js_string!("year=2567,literal= ,era=BE"),
        ),
        TestAction::assert_eq(
            "extFmt.resolvedOptions().locale",
            js_string!("en-US-u-ca-buddhist"),
        ),
        TestAction::assert_eq("extFmt.resolvedOptions().calendar", js_string!("buddhist")),
        TestAction::assert_eq("extFmt.format(isoDate)", js_string!("2567 BE")),
        TestAction::assert_eq("extFmt.format(buddhistDate)", js_string!("2567 BE")),
        TestAction::assert_eq(
            "formatParts(optFmt.formatToParts(isoDate)) === formatParts(extFmt.formatToParts(isoDate))",
            true,
        ),
        TestAction::assert_eq("gregFmt.resolvedOptions().calendar", js_string!("gregory")),
        TestAction::assert_eq("gregFmt.format(isoDate)", js_string!("2024")),
        TestAction::assert_eq("isoFmt.resolvedOptions().calendar", js_string!("iso8601")),
        TestAction::assert_eq("isoFmt.format(isoDate)", js_string!("2024")),
        TestAction::assert_eq("enDefaultFmt.format(isoDate)", js_string!("2024")),
        TestAction::assert_eq("thDefaultFmt.format(isoDate)", js_string!("พ.ศ. 2567")),
        TestAction::assert_eq("thDefaultFmt.format(buddhistDate)", js_string!("พ.ศ. 2567")),
        TestAction::assert_native_error(
            "thDefaultFmt.format(gregDate)",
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
