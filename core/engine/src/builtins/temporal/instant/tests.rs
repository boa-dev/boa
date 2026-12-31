use crate::{TestAction, js_string, run_test_actions};

#[cfg(feature = "intl_bundled")]
#[test]
fn to_locale_string_uses_locale_and_options() {
    run_test_actions([TestAction::assert_eq(
        "Temporal.Instant.fromEpochMilliseconds(0).toLocaleString('en-US')",
        js_string!("1/1/1970, 12:00:00\u{202f}AM"),
    )]);
}
