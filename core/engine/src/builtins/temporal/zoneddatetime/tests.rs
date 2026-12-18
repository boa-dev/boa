use indoc::indoc;

use crate::{JsNativeErrorKind, TestAction, run_test_actions};

#[test]
fn with_prefers_the_offset_by_default() {
    run_test_actions([
        TestAction::run(indoc! {"
            const noon = Temporal.ZonedDateTime.from('2000-04-02T12:00[America/Vancouver]');
            const gap = { hour: 2, minute: 30 };
        "}),
        TestAction::assert_eq("noon.with(gap).hour", 3),
        TestAction::assert("noon.with(gap).equals(noon.with(gap, { offset: 'prefer' }))"),
        TestAction::assert_native_error(
            "noon.with(gap, { offset: 'reject' })",
            JsNativeErrorKind::Range,
            "Offsets could not be determined without disambiguation",
        ),
    ]);
}
