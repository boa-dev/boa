use boa_macros::js_str;
use indoc::indoc;

use crate::{JsNativeErrorKind, TestAction, run_test_actions};

#[test]
fn from_checks_era_fields() {
    run_test_actions([
        TestAction::run("const fields = { calendar: 'gregory', month: 2, day: 29, era: 'ce' };"),
        TestAction::assert_eq(
            "Temporal.PlainMonthDay.from({ ...fields, eraYear: 2023 }).day",
            28,
        ),
        TestAction::assert_native_error(
            "Temporal.PlainMonthDay.from({ ...fields, year: 2024 })",
            JsNativeErrorKind::Type,
            "Insufficient fields.",
        ),
        TestAction::assert_native_error(
            "Temporal.PlainMonthDay.from({ ...fields, year: 2024, eraYear: 2023 })",
            JsNativeErrorKind::Range,
            "Inconsistent year.",
        ),
        TestAction::assert_native_error(
            "Temporal.PlainMonthDay.from({ ...fields, monthCode: 'M02', eraYear: 999999 })",
            JsNativeErrorKind::Range,
            "Date is not within ISO date time limits.",
        ),
    ]);
}

#[test]
fn non_finite_era_year() {
    run_test_actions([
        TestAction::run("const md = new Temporal.PlainMonthDay(5, 2, 'gregory');"),
        TestAction::assert_native_error(
            "md.equals({ calendar: 'gregory', month: 5, day: 2, era: 'ce', eraYear: Infinity })",
            JsNativeErrorKind::Range,
            "number value is not a finite value.",
        ),
        TestAction::assert_native_error(
            "md.toPlainDate({ era: 'ce', eraYear: -Infinity })",
            JsNativeErrorKind::Range,
            "number value is not a finite value.",
        ),
    ]);
}

#[test]
fn to_plain_date_reads_only_calendar_year_fields() {
    run_test_actions([
        TestAction::run(indoc! {"
            const md = new Temporal.PlainMonthDay(5, 2, 'gregory');
            const keys = [];
            const fields = new Proxy({ era: 'ce', eraYear: 2024 }, {
                get(target, key) {
                    keys.push(key);
                    return target[key];
                }
            });
        "}),
        TestAction::assert_eq("md.toPlainDate(fields).year", 2024),
        TestAction::assert_eq("keys.join()", js_str!("era,eraYear,year")),
        TestAction::assert_native_error(
            "md.toPlainDate({ year: 2023, era: 'ce', eraYear: 2024 })",
            JsNativeErrorKind::Range,
            "Inconsistent year.",
        ),
    ]);
}
