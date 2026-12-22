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

#[cfg(feature = "intl_bundled")]
#[test]
fn currency_format() {
    use crate::{TestAction, js_string, run_test_actions};

    run_test_actions([
        TestAction::run(
            r#"
            function money(locale, currency, options) {
                return new Intl.NumberFormat(locale, { style: "currency", currency, ...options });
            }
            "#,
        ),
        TestAction::assert_eq(
            "(1234.5).toLocaleString('en-US', { style: 'currency', currency: 'usd' })",
            js_string!("$1,234.50"),
        ),
        TestAction::assert_eq("money('en', 'JPY').format(1.5)", js_string!("¥2")),
        TestAction::assert_eq(
            "(42n).toLocaleString('en', { style: 'currency', currency: 'USD' })",
            js_string!("$42.00"),
        ),
        TestAction::assert_native_error(
            "money('en', 'US1')",
            crate::JsNativeErrorKind::Range,
            "provided string was not a valid currency",
        ),
        TestAction::assert_eq(
            "money('de-DE', 'EUR').format(-1234.5)",
            js_string!("-1.234,50\u{a0}€"),
        ),
        TestAction::assert_eq(
            "money('en', 'CAD', { currencyDisplay: 'narrowSymbol' }).format(5)",
            js_string!("$5.00"),
        ),
        TestAction::assert_eq(
            "money('en', 'XAF', { currencyDisplay: 'narrowSymbol' }).format(3)",
            js_string!("FCFA\u{a0}3"),
        ),
        TestAction::assert_eq("money('en', 'CAD').format(5)", js_string!("CA$5.00")),
        TestAction::assert_eq("money('en', 'zzz').format(2)", js_string!("ZZZ\u{a0}2.00")),
        TestAction::assert_eq(
            "money('en', 'USD', { currencyDisplay: 'code', signDisplay: 'always', useGrouping: false, minimumFractionDigits: 3 }).format(1234)",
            js_string!("+USD\u{a0}1234.000"),
        ),
        TestAction::assert_eq(
            "money('en', 'USD', { currencySign: 'accounting', signDisplay: 'never' }).format(-1)",
            js_string!("$1.00"),
        ),
        TestAction::run(
            "const names = money('en', 'USD', { currencyDisplay: 'name', maximumFractionDigits: 0 });",
        ),
        TestAction::assert_eq("names.format(1.2)", js_string!("1 US dollar")),
        TestAction::assert_eq("names.format(1.8)", js_string!("2 US dollars")),
    ]);
}

#[cfg(feature = "intl_bundled")]
#[test]
fn currency_format_to_parts() {
    use crate::{TestAction, js_string, run_test_actions};

    run_test_actions([
        TestAction::run(
            r#"
            function parts(locale, currency, options, x) {
                const nf = new Intl.NumberFormat(locale, { style: "currency", currency, ...options });
                const parts = nf.formatToParts(x);
                if (parts.map(p => p.value).join("") !== nf.format(x)) throw Error("parts mismatch");
                return parts.map(p => p.type + ":" + p.value).join("|");
            }
            "#,
        ),
        TestAction::assert_eq(
            "parts('en', 'USD', { currencySign: 'accounting' }, -1234.5)",
            js_string!(
                "literal:(|currency:$|integer:1|group:,|integer:234|decimal:.|fraction:50|literal:)"
            ),
        ),
        TestAction::assert_eq(
            "parts('nl', 'EUR', {}, -3)",
            js_string!("currency:€|literal:\u{a0}|minusSign:-|integer:3|decimal:,|fraction:00"),
        ),
        TestAction::assert_eq(
            "parts('de', 'EUR', {}, -5)",
            js_string!("minusSign:-|integer:5|decimal:,|fraction:00|literal:\u{a0}|currency:€"),
        ),
        TestAction::assert_eq(
            "parts('en', 'USD', { currencyDisplay: 'name' }, 2)",
            js_string!("integer:2|decimal:.|fraction:00|literal: |currency:US dollars"),
        ),
    ]);
}
