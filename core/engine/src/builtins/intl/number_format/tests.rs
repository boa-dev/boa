use crate::builtins::intl::number_format::RoundingIncrement;
use fixed_decimal::RoundingIncrement::*;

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

#[cfg(feature = "intl_bundled")]
#[test]
fn currency_fraction_digits() {
    use crate::{TestAction, js_string, run_test_actions};

    run_test_actions([
        TestAction::run(
            r#"
            function digits(currency, options) {
                const nf = new Intl.NumberFormat("en", { style: "currency", currency, ...options });
                const { minimumFractionDigits, maximumFractionDigits } = nf.resolvedOptions();
                return [minimumFractionDigits, maximumFractionDigits].join(",");
            }
            "#,
        ),
        TestAction::assert_eq("digits('USD')", js_string!("2,2")),
        TestAction::assert_eq("digits('jpy')", js_string!("0,0")),
        TestAction::assert_eq("digits('KWD')", js_string!("3,3")),
        TestAction::assert_eq("digits('CLF')", js_string!("4,4")),
        TestAction::assert_eq("digits('XTS')", js_string!("2,2")),
        TestAction::assert_eq(
            "digits('USD', { maximumFractionDigits: 1 })",
            js_string!("1,1"),
        ),
        TestAction::assert_eq(
            "digits('JPY', { notation: 'scientific' })",
            js_string!("0,3"),
        ),
        TestAction::assert_eq("digits('KWD', { notation: 'compact' })", js_string!("0,0")),
    ]);
}
