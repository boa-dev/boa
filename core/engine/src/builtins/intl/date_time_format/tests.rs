use indoc::indoc;

use crate::{JsNativeErrorKind, TestAction, js_str, js_string, run_test_actions};

#[cfg(feature = "intl_bundled")]
#[test]
fn dtf_uses_host_time_zone_hook() {
    use std::{borrow::Cow, rc::Rc};

    use crate::{Context, context::HostHooks, run_test_actions_with};

    struct Hooks(&'static str);

    impl HostHooks for Hooks {
        fn system_time_zone_identifier(&self) -> Cow<'static, str> {
            Cow::Borrowed(self.0)
        }
    }

    for (zone, expected) in [
        ("Asia/Kolkata", "Asia/Kolkata"),
        ("Invalid/Zone", "Etc/UTC"),
    ] {
        let mut context = Context::builder()
            .host_hooks(Rc::new(Hooks(zone)))
            .build()
            .unwrap();
        run_test_actions_with(
            [
                TestAction::assert_eq(
                    format!(
                        "new Intl.DateTimeFormat().resolvedOptions().timeZone === {expected:?}"
                    ),
                    true,
                ),
                TestAction::assert_eq(
                    "new Intl.DateTimeFormat('en', { timeZone: 'UTC' }).resolvedOptions().timeZone === 'UTC'",
                    true,
                ),
            ],
            &mut context,
        );
        #[cfg(feature = "temporal")]
        if zone == "Asia/Kolkata" {
            run_test_actions_with(
                [TestAction::assert_eq(
                    "Temporal.Now.timeZoneId() === 'Asia/Kolkata'",
                    true,
                )],
                &mut context,
            );
        }
    }
}

// Intl.DateTimeFormat tests

#[cfg(all(feature = "intl_bundled", feature = "system-time-zone"))]
#[test]
fn dtf_uses_host_time_zone() {
    let zone = iana_time_zone::get_timezone().unwrap_or_else(|_| "Etc/UTC".to_owned());
    run_test_actions([
        TestAction::run(format!(
            r#"
                const local = new Intl.DateTimeFormat('en-US', {{ timeStyle: 'long' }});
                const explicit = new Intl.DateTimeFormat('en-US', {{
                    timeStyle: 'long', timeZone: {zone:?}
                }});
            "#
        )),
        TestAction::assert_eq(
            "local.resolvedOptions().timeZone === explicit.resolvedOptions().timeZone",
            true,
        ),
        TestAction::assert_eq("local.format(0) === explicit.format(0)", true),
    ]);
}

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

            let formatter = new Intl.DateTimeFormat('en-US', { timeZone: 'UTC' });
            let result = formatter.format(date);
        "}),
        TestAction::assert_eq("result === '12/20/2020'", true),
    ]);
    run_test_actions([
        TestAction::run(indoc! {"
            // Setup date
            const date = new Date(Date.UTC(2020, 11, 20, 3, 23, 16, 738));

            let formatter = new Intl.DateTimeFormat('en-US', { dateStyle: 'full', timeZone: 'UTC' });
            let result = formatter.format(date);
        "}),
        TestAction::assert_eq("result === 'Sunday, December 20, 2020'", true),
    ]);
    run_test_actions([
        TestAction::run(indoc! {"
            // Setup date
            const date = new Date(Date.UTC(2020, 11, 20, 3, 23, 16, 738));

            let formatter = new Intl.DateTimeFormat('en-GB', { timeZone: 'UTC' });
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
                timeZone: 'UTC',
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
fn hour_cycle_options() {
    run_test_actions([
        TestAction::run(indoc! {"
            const date = new Date('2020-01-02T13:05:00Z');
            const make = (options, locale = 'en-US') => new Intl.DateTimeFormat(locale, {
                hour: 'numeric', timeZone: 'UTC', ...options,
            });
            const hour = (formatter, value) => Number(formatter.formatToParts(value)
                .find(part => part.type === 'hour').value);
            const byHour12 = make({ hour12: false });
            const byCycle = make({ hourCycle: 'h23' });
            const precedence = make({ hour12: false, hourCycle: 'h12' }, 'en-US-u-hc-h12');
            const twelve = make({ hour12: true, hourCycle: 'h23' });
            const zeroBased = make({ hourCycle: 'h11' });
            const oneBased = make({ hourCycle: 'h12' });
            const japaneseTwelve = make({ hour12: true }, 'ja-JP');
            const englishTwelve = make({ hour12: true }, 'en-US');
            const midnight = new Date('2020-01-02T00:00:00Z');
            const later = new Date('2020-01-02T15:00:00Z');
            const style = new Intl.DateTimeFormat('en-US', {
                timeStyle: 'short', hour12: false, timeZone: 'UTC',
            });
        "}),
        TestAction::assert("byHour12.resolvedOptions().hourCycle === 'h23'"),
        TestAction::assert_eq("byHour12.resolvedOptions().hour12", false),
        TestAction::assert_eq("hour(byHour12, date)", 13),
        TestAction::assert("byCycle.resolvedOptions().hourCycle === 'h23'"),
        TestAction::assert_eq("hour(byCycle, date)", 13),
        TestAction::assert("precedence.resolvedOptions().hourCycle === 'h23'"),
        TestAction::assert("precedence.resolvedOptions().locale === 'en-US'"),
        TestAction::assert_eq("hour(precedence, date)", 13),
        TestAction::assert("twelve.resolvedOptions().hourCycle === 'h12'"),
        TestAction::assert_eq("hour(twelve, date)", 1),
        TestAction::assert("japaneseTwelve.resolvedOptions().hourCycle === 'h11'"),
        TestAction::assert_eq("hour(japaneseTwelve, midnight)", 0),
        TestAction::assert("englishTwelve.resolvedOptions().hourCycle === 'h12'"),
        TestAction::assert_eq("hour(englishTwelve, midnight)", 12),
        TestAction::assert_eq("hour(zeroBased, midnight)", 0),
        TestAction::assert_eq("hour(oneBased, midnight)", 12),
        TestAction::assert("style.resolvedOptions().hourCycle === 'h23'"),
        TestAction::assert("!style.format(date).includes('PM')"),
        TestAction::assert("!byCycle.formatRange(date, later).includes('PM')"),
        TestAction::assert(
            "new Intl.DateTimeFormat('en-US', { year: 'numeric' }).resolvedOptions().hourCycle === undefined",
        ),
    ]);
}

#[cfg(feature = "intl_bundled")]
#[test]
fn date_to_locale_string() {
    run_test_actions([
        TestAction::run(indoc! {"
            // Setup date
            const date = new Date(Date.UTC(2021, 3, 12, 6, 7));

            let result = date.toLocaleString('en-US', { dateStyle: 'short', timeZone: 'UTC' });
        "}),
        TestAction::assert_eq("result === '4/12/21'", true),
    ]);
    run_test_actions([
        TestAction::run(indoc! {"
            // Setup date
            const date = new Date(Date.UTC(2021, 3, 12, 6, 7));

            let result = date.toLocaleString('en-US', { timeStyle: 'short', timeZone: 'UTC' });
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
        TestAction::assert_eq(
            "date.toLocaleDateString('en-CA', { timeZone: 'UTC' })",
            js_string!("2027-03-10"),
        ),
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

#[test]
fn dtf_extended_years() {
    run_test_actions([
        TestAction::run(indoc! {"
            const dtfUtc = new Intl.DateTimeFormat('en-US', { timeZone: 'UTC' });
            const dtfTokyo = new Intl.DateTimeFormat('en-US', { timeZone: 'Asia/Tokyo' });
            const dtfNy = new Intl.DateTimeFormat('en-US', { timeZone: 'America/New_York' });

            const dNeg10000 = new Date(Date.UTC(-10000, 0, 1));
            const dNeg9999 = new Date(Date.UTC(-9999, 0, 1));
            const d9999 = new Date(Date.UTC(9999, 0, 1));
            const d10000 = new Date(Date.UTC(10000, 0, 1));
            const dMin = new Date(-8640000000000000);
            const dMax = new Date(8640000000000000);

            const parts10000 = dtfUtc.formatToParts(d10000);
            const yearPart10000 = parts10000.find((p) => p.type === 'year')?.value;
        "}),
        // Boundary ISO years -10000, -9999, 9999, 10000
        // The BC suffix records Boa’s current output. This test makes no spec claim about it.
        TestAction::assert_eq("dtfUtc.format(dNeg10000)", js_str!("1/1/10001 BC")),
        TestAction::assert_eq("dtfUtc.format(dNeg9999)", js_str!("1/1/10000 BC")),
        TestAction::assert_eq("dtfUtc.format(d9999)", js_str!("1/1/9999")),
        TestAction::assert_eq("dtfUtc.format(d10000)", js_str!("1/1/10000")),
        // ECMAScript minimum and maximum timestamps
        TestAction::assert_eq("dtfUtc.format(dMin)", js_str!("4/20/271822 BC")),
        TestAction::assert_eq("dtfUtc.format(dMax)", js_str!("9/13/275760")),
        // Leap days in ordinary and extended years (year-width-agnostic for ordinary years)
        TestAction::assert("dtfUtc.format(new Date(Date.UTC(2020, 1, 29))).startsWith('2/29/')"),
        TestAction::assert("dtfUtc.format(new Date(Date.UTC(2000, 1, 29))).startsWith('2/29/')"),
        TestAction::assert_eq(
            "dtfUtc.format(new Date(Date.UTC(10000, 1, 29)))",
            js_str!("2/29/10000"),
        ),
        TestAction::assert_eq(
            "dtfUtc.format(new Date(Date.UTC(-10000, 1, 29)))",
            js_str!("2/29/10001 BC"),
        ),
        // Timezone-induced year-boundary crossings
        TestAction::assert_eq(
            "dtfTokyo.format(new Date('9999-12-31T23:00:00Z'))",
            js_str!("1/1/10000"),
        ),
        TestAction::assert_eq(
            "dtfNy.format(new Date(Date.UTC(10000, 0, 1, 0, 0, 0)))",
            js_str!("12/31/9999"),
        ),
        // formatToParts & formatRange
        TestAction::assert_eq("yearPart10000", js_str!("10000")),
        TestAction::assert(
            "dtfUtc.formatRange(new Date(Date.UTC(9999, 11, 31)), d10000).includes('10000')",
        ),
        // Date.prototype.toLocale*
        TestAction::assert_eq(
            "d10000.toLocaleDateString('en-US', { timeZone: 'UTC' })",
            js_str!("1/1/10000"),
        ),
        TestAction::assert("d10000.toLocaleString('en-US', { timeZone: 'UTC' }).includes('10000')"),
        TestAction::assert(
            "typeof d10000.toLocaleTimeString('en-US', { timeZone: 'UTC' }) === 'string'",
        ),
        // Non-Gregorian calendars at extended year
        TestAction::assert(
            "typeof new Intl.DateTimeFormat('en-US-u-ca-japanese', { timeZone: 'UTC' }).format(d10000) === 'string'",
        ),
        TestAction::assert(
            "typeof new Intl.DateTimeFormat('en-US-u-ca-hebrew', { timeZone: 'UTC' }).format(d10000) === 'string'",
        ),
        TestAction::assert(
            "typeof new Intl.DateTimeFormat('en-US-u-ca-islamic-civil', { timeZone: 'UTC' }).format(d10000) === 'string'",
        ),
        // Invalid timestamps
        TestAction::assert_eq(
            "new Date(NaN).toLocaleDateString('en-US')",
            js_str!("Invalid Date"),
        ),
        TestAction::assert_native_error(
            "dtfUtc.format(NaN)",
            JsNativeErrorKind::Range,
            "formatted date cannot be NaN",
        ),
        TestAction::assert_native_error(
            "dtfUtc.format(Infinity)",
            JsNativeErrorKind::Range,
            "formatted date cannot be NaN",
        ),
        TestAction::assert_native_error(
            "dtfUtc.format(8640000000000001)",
            JsNativeErrorKind::Range,
            "formatted date cannot be NaN",
        ),
    ]);
}
