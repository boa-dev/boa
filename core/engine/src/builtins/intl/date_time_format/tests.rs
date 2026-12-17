use indoc::indoc;

use crate::{TestAction, run_test_actions};
use boa_macros::js_str;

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

#[cfg(feature = "intl_bundled")]
#[test]
fn dtf_offset_time_zones() {
    run_test_actions([
        TestAction::run(indoc! {"
            function resolvedTimeZone(timeZone) {
                return new Intl.DateTimeFormat('en', { timeZone }).resolvedOptions().timeZone;
            }
        "}),
        // Offsets beyond ±18:00 are valid up to ±23:59.
        TestAction::assert_eq("resolvedTimeZone('+23')", js_str!("+23:00")),
        TestAction::assert_eq("resolvedTimeZone('-2359')", js_str!("-23:59")),
        TestAction::assert_eq("resolvedTimeZone('+19:30')", js_str!("+19:30")),
        // Negative zero and sub-hour negative offsets keep the correct sign.
        TestAction::assert_eq("resolvedTimeZone('-00')", js_str!("+00:00")),
        TestAction::assert_eq("resolvedTimeZone('-00:30')", js_str!("-00:30")),
        TestAction::assert_eq("resolvedTimeZone('+0530')", js_str!("+05:30")),
        // Formatting uses the full offset.
        TestAction::assert_eq(
            indoc! {"
                new Intl.DateTimeFormat('en-GB', {
                    timeZone: '+23:30', hour: 'numeric', minute: 'numeric'
                }).format(new Date(Date.UTC(2020, 0, 1, 3, 0)))
            "},
            js_str!("02:30"),
        ),
        TestAction::assert_eq(
            indoc! {"
                new Intl.DateTimeFormat('en-GB', {
                    timeZone: '-00:30', hour: 'numeric', minute: 'numeric'
                }).format(new Date(Date.UTC(2020, 0, 1, 3, 0)))
            "},
            js_str!("02:30"),
        ),
    ]);
}

#[cfg(feature = "intl_bundled")]
#[test]
fn dtf_invalid_offset_time_zones() {
    run_test_actions([
        TestAction::run(indoc! {"
            function throwsRangeError(timeZone) {
                try {
                    new Intl.DateTimeFormat('en', { timeZone });
                } catch (e) {
                    return e instanceof RangeError;
                }
                return false;
            }
        "}),
        TestAction::assert("throwsRangeError('+24')"),
        TestAction::assert("throwsRangeError('-24:00')"),
        TestAction::assert("throwsRangeError('+23:60')"),
        TestAction::assert("throwsRangeError('+3')"),
        TestAction::assert("throwsRangeError('+0:30')"),
        TestAction::assert("throwsRangeError('+15:59:00')"),
        // U+2212 MINUS SIGN is not a valid sign for an offset time zone.
        TestAction::assert("throwsRangeError('\u{2212}05')"),
        TestAction::assert("throwsRangeError('Z')"),
    ]);
}
