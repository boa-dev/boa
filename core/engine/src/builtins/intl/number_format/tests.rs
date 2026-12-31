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
fn percent_style_scales_and_adds_percent_sign() {
    let mut context = Context::default();

    run_test_actions_with(
        [
            TestAction::run(indoc! {"
                const formatter = new Intl.NumberFormat('en-US', { style: 'percent' });
                const result = formatter.format(0.5);
                const rounded = formatter.format(1.234);
                const negative = formatter.format(-0.5);
                const parts = formatter.formatToParts(0.5);
                const precise = new Intl.NumberFormat('en-US', {
                    style: 'percent', maximumFractionDigits: 1,
                }).format(0.1234);
                const signed = new Intl.NumberFormat('en-US', {
                    style: 'percent', signDisplay: 'always',
                }).format(0.5);
            "}),
            TestAction::assert_eq("result", js_string!("50%")),
            TestAction::assert_eq("rounded", js_string!("123%")),
            TestAction::assert_eq("negative", js_string!("-50%")),
            TestAction::assert_eq("precise", js_string!("12.3%")),
            TestAction::assert_eq("signed", js_string!("+50%")),
            TestAction::assert_eq("parts[0].type", js_string!("integer")),
            TestAction::assert_eq("parts[0].value", js_string!("50")),
            TestAction::assert_eq("parts[1].type", js_string!("percentSign")),
            TestAction::assert_eq("parts[1].value", js_string!("%")),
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
