//! Currency patterns for an amount already rounded by ECMA-402.
//!
//! ICU4X's `CurrencyFormatter` applies its own precision and writes the currency
//! as unannotated text. Use its data directly to preserve both digit options
//! and the currency field in `formatToParts`.

use std::fmt;

use fixed_decimal::{Decimal, Sign};
use icu_decimal::{AbstractFormatter, DecimalFormatterPreferences};
use icu_experimental::dimension::provider::currency::{
    essentials::CurrencyEssentialsV1, extended::CurrencyExtendedDataV1,
    patterns::CurrencyPatternsDataV1, symbols::CurrencySymbolsV1,
};
use icu_locale::Locale;
use icu_plurals::PluralRules;
use icu_provider::prelude::*;
use tinystr::TinyAsciiStr;
use writeable::{Part, PartsWrite, Writeable, adapters::WithPart};

use super::{Currency, CurrencyDisplay, CurrencySign};
use crate::context::icu::IntlProvider;

#[derive(Debug)]
pub(super) enum CurrencyFormat {
    Symbol {
        patterns: DataPayload<CurrencyEssentialsV1>,
        symbol: Option<DataPayload<CurrencySymbolsV1>>,
        code: TinyAsciiStr<3>,
        accounting: bool,
    },
    Name {
        patterns: DataPayload<CurrencyPatternsDataV1>,
        names: Option<DataPayload<CurrencyExtendedDataV1>>,
        code: TinyAsciiStr<3>,
        rules: PluralRules,
    },
}

impl CurrencyFormat {
    pub(super) fn try_new(
        provider: &IntlProvider,
        locale: &Locale,
        currency: Currency,
        display: CurrencyDisplay,
        sign: CurrencySign,
    ) -> Result<Self, DataError> {
        let prefs = DecimalFormatterPreferences::from(locale);
        let data_locale = CurrencyEssentialsV1::make_locale(prefs.locale_preferences);
        let request = DataRequest {
            id: DataIdentifierBorrowed::for_locale(&data_locale),
            ..Default::default()
        };
        let code = currency.0.iso_code();
        if display == CurrencyDisplay::Name {
            let attributes = DataMarkerAttributes::from_str_or_panic(code.as_str());
            let names = DataProvider::<CurrencyExtendedDataV1>::load(
                provider,
                DataRequest {
                    id: DataIdentifierBorrowed::for_marker_attributes_and_locale(
                        attributes,
                        &data_locale,
                    ),
                    ..request
                },
            )
            .allow_identifier_not_found()?
            .map(|response| response.payload);
            return Ok(Self::Name {
                patterns: provider.load(request)?.payload,
                names,
                code,
                rules: PluralRules::try_new_cardinal_unstable(provider, locale.into())?,
            });
        }

        let load_symbol = |width| {
            let mut buffer = TinyAsciiStr::EMPTY;
            let attributes = CurrencySymbolsV1::make_attributes(currency.0, width, &mut buffer);
            DataProvider::<CurrencySymbolsV1>::load(
                provider,
                DataRequest {
                    id: DataIdentifierBorrowed::for_marker_attributes_and_locale(
                        attributes,
                        &data_locale,
                    ),
                    ..request
                },
            )
            .allow_identifier_not_found()
        };
        let symbol = match display {
            CurrencyDisplay::Code => None,
            CurrencyDisplay::NarrowSymbol => match load_symbol(CurrencySymbolsV1::NARROW)? {
                None => load_symbol(CurrencySymbolsV1::SHORT)?,
                symbol => symbol,
            },
            _ => load_symbol(CurrencySymbolsV1::SHORT)?,
        }
        .map(|response| response.payload);

        // Only non-default numbering systems carry an attribute in CLDR.
        let patterns = if let Some(id) = prefs.nu_id(&data_locale) {
            DataProvider::<CurrencyEssentialsV1>::load(provider, DataRequest { id, ..request })
                .allow_identifier_not_found()?
        } else {
            None
        };
        Ok(Self::Symbol {
            patterns: match patterns {
                Some(response) => response.payload,
                None => provider.load(request)?.payload,
            },
            symbol,
            code,
            accounting: sign == CurrencySign::Accounting,
        })
    }

    pub(super) fn write_to_parts<F: AbstractFormatter, S: PartsWrite + ?Sized>(
        &self,
        formatter: &F,
        value: &Decimal,
        sink: &mut S,
    ) -> fmt::Result {
        let number = formatter.format_unsigned(value.absolute.clone());
        let mut sign = value.sign;
        let (pattern, label) = match self {
            Self::Symbol {
                patterns,
                symbol,
                code,
                accounting,
            } => {
                let patterns = patterns.get();
                let (label, starts, ends) =
                    symbol.as_ref().map_or((code.as_str(), true, true), |data| {
                        let symbol = data.get();
                        (
                            symbol.as_str(),
                            symbol.starts_with_letter(),
                            symbol.ends_with_letter(),
                        )
                    });
                // An explicit negative pattern already includes the sign or parentheses.
                let negative = if sign != Sign::Negative {
                    None
                } else if *accounting {
                    patterns.get_negative_accounting(starts, ends)
                } else {
                    patterns.get_negative(starts, ends)
                };
                let pattern = if let Some(pattern) = negative {
                    sign = Sign::None;
                    pattern
                } else if *accounting {
                    patterns.get_positive_accounting(starts, ends)
                } else {
                    patterns.get_positive(starts, ends)
                };
                (pattern, label)
            }
            Self::Name {
                patterns,
                names,
                code,
                rules,
            } => {
                let operands = F::plural_operands(&number);
                let label = names
                    .as_ref()
                    .map_or(code.as_str(), |names| names.get().get(operands, rules));
                (patterns.get().get(operands, rules), label)
            }
        };
        let currency = WithPart {
            part: Part {
                category: "decimal",
                value: "currency",
            },
            writeable: label,
        };
        formatter
            .format_sign(pattern.interpolate((number, currency)), sign)
            .write_to_parts(sink)
    }
}
