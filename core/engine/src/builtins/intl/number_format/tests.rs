use crate::builtins::intl::number_format::RoundingIncrement;
use crate::{Context, TestAction, js_string, run_test_actions_with};
use fixed_decimal::RoundingIncrement::*;
use indoc::indoc;

#[cfg(feature = "intl_bundled")]
#[test]
fn format_to_parts_preserves_group_parts() {
    let mut context = Context::default();

    run_test_actions_with(
        [
            TestAction::run(indoc! {"
            const parts = new Intl.NumberFormat('en-US').formatToParts(1234567.89);
        "}),
            TestAction::assert_eq("parts.length", 7),
            TestAction::assert_eq("parts[1].type", js_string!("group")),
            TestAction::assert_eq("parts[1].value", js_string!(",")),
            TestAction::assert_eq(
                "parts[0].value + parts[2].value + parts[4].value",
                js_string!("1234567"),
            ),
        ],
        &mut context,
    );
}

#[cfg(feature = "intl_bundled")]
#[test]
fn numbering_system_option() {
    let mut context = Context::default();

    run_test_actions_with(
        [
            TestAction::run(indoc! {"
                const nf = new Intl.NumberFormat('en-US', { numberingSystem: 'arab' });
                const compact = new Intl.NumberFormat('en-US-u-nu-latn', {
                    notation: 'compact',
                    numberingSystem: 'arab',
                });
                const thai = new Intl.NumberFormat('th-u-nu-thai');
            "}),
            TestAction::assert_eq("nf.resolvedOptions().numberingSystem", js_string!("arab")),
            TestAction::assert_eq("nf.resolvedOptions().locale", js_string!("en-US")),
            TestAction::assert_eq("nf.format(123)", js_string!("١٢٣")),
            TestAction::assert_eq("compact.resolvedOptions().locale", js_string!("en-US")),
            TestAction::assert_eq("compact.format(123)", js_string!("١٢٣")),
            TestAction::assert_eq("thai.format(123)", js_string!("๑๒๓")),
        ],
        &mut context,
    );
}

#[test]
fn u16_to_rounding_increment_sunny_day() {
    #[rustfmt::skip]
    let valid_cases: [(u16, RoundingIncrement); 15] = [
        // Singles
        (1, RoundingIncrement::from_parts(MultiplesOf1, 0).unwrap()),
        (2, RoundingIncrement::from_parts(MultiplesOf2, 0).unwrap()),
        (5, RoundingIncrement::from_parts(MultiplesOf5, 0).unwrap()),
        // Tens
        (10, RoundingIncrement::from_parts(MultiplesOf1, 1).unwrap()),
        (20, RoundingIncrement::from_parts(MultiplesOf2, 1).unwrap()),
        (25, RoundingIncrement::from_parts(MultiplesOf25, 0).unwrap()),
        (50, RoundingIncrement::from_parts(MultiplesOf5, 1).unwrap()),
        // Hundreds
        (100, RoundingIncrement::from_parts(MultiplesOf1, 2).unwrap()),
        (200, RoundingIncrement::from_parts(MultiplesOf2, 2).unwrap()),
        (250, RoundingIncrement::from_parts(MultiplesOf25, 1).unwrap()),
        (500, RoundingIncrement::from_parts(MultiplesOf5, 2).unwrap()),
        // Thousands
        (1000, RoundingIncrement::from_parts(MultiplesOf1, 3).unwrap()),
        (2000, RoundingIncrement::from_parts(MultiplesOf2, 3).unwrap()),
        (2500, RoundingIncrement::from_parts(MultiplesOf25, 2).unwrap()),
        (5000, RoundingIncrement::from_parts(MultiplesOf5, 3).unwrap()),
    ];

    for (num, increment) in valid_cases {
        assert_eq!(RoundingIncrement::from_u16(num), Some(increment));
    }
}

#[test]
fn u16_to_rounding_increment_rainy_day() {
    const INVALID_CASES: [u16; 9] = [0, 4, 6, 24, 10000, 65535, 7373, 140, 1500];

    for num in INVALID_CASES {
        assert!(RoundingIncrement::from_u16(num).is_none());
    }
}
