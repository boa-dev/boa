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
fn dtf_resolved_pattern_components() {
    run_test_actions([
        TestAction::run(indoc! {"
            const defaults = new Intl.DateTimeFormat('en-GB').resolvedOptions();
            const date = new Intl.DateTimeFormat('en-US', {
                weekday: 'long', era: 'short', year: 'numeric', month: 'long', day: 'numeric',
            }).resolvedOptions();
            const time = new Intl.DateTimeFormat('en-US', {
                dayPeriod: 'short', hour: 'numeric', minute: 'numeric', second: 'numeric',
                fractionalSecondDigits: 2, timeZoneName: 'longOffset',
            }).resolvedOptions();
            const styled = new Intl.DateTimeFormat('en-US', {
                dateStyle: 'full', timeStyle: 'long',
            }).resolvedOptions();
        "}),
        TestAction::assert("defaults.year === 'numeric'"),
        TestAction::assert("defaults.month === '2-digit' && defaults.day === '2-digit'"),
        TestAction::assert("!Object.hasOwn(defaults, 'timeZoneName')"),
        TestAction::assert("date.weekday === 'long' && date.month === 'long'"),
        TestAction::assert("Object.keys(date).slice(-5).join() === 'weekday,era,year,month,day'"),
        TestAction::assert("time.dayPeriod === 'short'"),
        TestAction::assert("time.hour === 'numeric' && time.minute === '2-digit'"),
        TestAction::assert("time.second === '2-digit' && time.fractionalSecondDigits === 2"),
        TestAction::assert(indoc! {"
            Object.keys(time).slice(-6).join() ===
                'dayPeriod,hour,minute,second,fractionalSecondDigits,timeZoneName'
        "}),
        TestAction::assert(indoc! {"
            ['weekday', 'year', 'month', 'day', 'hour', 'minute', 'second', 'timeZoneName']
                .every(key => !Object.hasOwn(styled, key))
        "}),
    ]);
}

#[cfg(feature = "intl_bundled")]
#[test]
fn dtf_resolved_time_zone_names() {
    run_test_actions([TestAction::assert(indoc! {"
        ['short', 'long', 'shortOffset', 'longOffset', 'shortGeneric', 'longGeneric']
            .every(timeZoneName => {
                const dtf = new Intl.DateTimeFormat('en', { timeZoneName });
                return dtf.resolvedOptions().timeZoneName === timeZoneName;
            })
    "})]);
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
