use crate::builtins::intl::number_format::RoundingIncrement;
use fixed_decimal::RoundingIncrement::*;

#[cfg(feature = "intl_bundled")]
#[test]
fn compact_format_to_parts() {
    use crate::{TestAction, js_string, run_test_actions};

    run_test_actions([
        TestAction::run(
            r#"
            function parts(locale, compactDisplay, value) {
                const nf = new Intl.NumberFormat(locale, { notation: "compact", compactDisplay });
                return nf.formatToParts(value).map(p => p.type + "=" + p.value).join("|");
            }
            "#,
        ),
        TestAction::assert_eq(
            "parts('en-US', 'short', -9876)",
            js_string!("minusSign=-|integer=9|decimal=.|fraction=9|compact=K"),
        ),
        TestAction::assert_eq(
            "parts('en-US', 'long', 999500)",
            js_string!("integer=1|literal= |compact=million"),
        ),
        TestAction::assert_eq(
            "parts('de-DE', 'short', 987654321)",
            js_string!("integer=988|literal=\u{a0}|compact=Mio."),
        ),
        TestAction::assert_eq(
            "parts('de-DE', 'short', 98765)",
            js_string!("integer=98|group=.|integer=765"),
        ),
        TestAction::assert_eq(
            "parts('en-US', 'long', -Infinity)",
            js_string!("minusSign=-|infinity=∞"),
        ),
        TestAction::assert_eq("parts('zh-TW', 'short', NaN)", js_string!("nan=非數值")),
    ]);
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
