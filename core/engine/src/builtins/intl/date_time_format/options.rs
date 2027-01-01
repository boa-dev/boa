//! Intl.DateTimeFormat options module

use crate::{
    Context, JsNativeError, JsObject, JsResult, JsValue,
    builtins::{
        intl::{
            ServicePreferences, ToJsValue, date_time_format::FormatType,
            locale::validate_extension, options::get_number_option,
        },
        options::{OptionType, get_option},
    },
    context::icu::IntlProvider,
    js_error, js_string,
};
use boa_string::JsString;
use icu_calendar::cal::{
    Buddhist, ChineseTraditional, Coptic, Ethiopian, Gregorian, Hebrew, Hijri, Indian, Japanese,
    KoreanTraditional, Persian, Roc, hijri,
};
use icu_datetime::{
    DateTimeFormatterPreferences,
    fieldbag::{
        DateTimeFieldBag,
        field::{
            Day, DayPeriod, Era, FractionalSecondDigits, Hour, HourKind, Minute, Month, Second,
            TimeZoneName, Weekday, Year,
        },
    },
    fieldsets::builder::DateFields,
    options::{Length, SubsecondDigits, TimePrecision},
    preferences::{CalendarAlgorithm, HourCycle as IcuHourCycle},
    provider::fields::components,
    scaffold::CldrCalendar,
};

use icu_decimal::provider::DecimalSymbolsV1;
use icu_locale::extensions::unicode::Value;
use icu_provider::{
    DataMarker, DataMarkerAttributes, DryDataProvider,
    prelude::icu_locale_core::{
        LanguageIdentifier, extensions::unicode, preferences::LocalePreferences,
    },
};

#[derive(Clone, Copy, Debug)]
pub(crate) enum HourCycle {
    H11,
    H12,
    H23,
    H24,
}

impl OptionType for HourCycle {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_ref() {
            "h11" => Ok(Self::H11),
            "h12" => Ok(Self::H12),
            "h23" => Ok(Self::H23),
            "h24" => Ok(Self::H24),
            _ => Err(js_error!(RangeError: "unknown hourCycle option")),
        }
    }
}

impl From<HourCycle> for IcuHourCycle {
    fn from(hc: HourCycle) -> Self {
        match hc {
            HourCycle::H11 => IcuHourCycle::H11,
            HourCycle::H12 => IcuHourCycle::H12,
            // According to https://github.com/tc39/ecma402/issues/1002#issuecomment-3190537710
            // the target is to make h24 fallback to h23, so we do the same here.
            HourCycle::H23 | HourCycle::H24 => IcuHourCycle::H23,
        }
    }
}

impl From<HourCycle> for Value {
    fn from(hc: HourCycle) -> Self {
        IcuHourCycle::from(hc).into()
    }
}

impl ToJsValue for HourCycle {
    fn to_js_value(&self) -> JsResult<JsValue> {
        Ok(js_string!(IcuHourCycle::from(*self).as_str()).into())
    }
}

pub(super) enum FormatMatcher {
    Basic,
    BestFit,
}

impl OptionType for FormatMatcher {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_ref() {
            "basic" => Ok(Self::Basic),
            "best fit" => Ok(Self::BestFit),
            _ => Err(js_error!(RangeError: "unknown formatMatcher option")),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum FieldStyle {
    Full,
    Long,
    Medium,
    Short,
}

impl OptionType for FieldStyle {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_ref() {
            "full" => Ok(Self::Full),
            "long" => Ok(Self::Long),
            "medium" => Ok(Self::Medium),
            "short" => Ok(Self::Short),
            _ => Err(js_error!(RangeError: "unknown style option")),
        }
    }
}

impl FieldStyle {
    pub(super) fn to_js_string(self) -> JsString {
        match self {
            FieldStyle::Full => js_string!("full"),
            FieldStyle::Long => js_string!("long"),
            FieldStyle::Medium => js_string!("medium"),
            FieldStyle::Short => js_string!("short"),
        }
    }
}

impl From<FieldStyle> for Length {
    fn from(value: FieldStyle) -> Self {
        match value {
            FieldStyle::Full | FieldStyle::Long => Length::Long,
            FieldStyle::Medium => Length::Medium,
            FieldStyle::Short => Length::Short,
        }
    }
}

impl From<FieldStyle> for DateFields {
    fn from(value: FieldStyle) -> Self {
        match value {
            FieldStyle::Full => DateFields::YMDE,
            FieldStyle::Long | FieldStyle::Medium | FieldStyle::Short => DateFields::YMD,
        }
    }
}

impl From<FieldStyle> for TimePrecision {
    fn from(value: FieldStyle) -> Self {
        match value {
            FieldStyle::Full | FieldStyle::Long | FieldStyle::Medium => TimePrecision::Second,
            FieldStyle::Short => TimePrecision::Minute,
        }
    }
}

impl OptionType for CalendarAlgorithm {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        let s = value.to_string(context)?.to_std_string_escaped();
        Value::try_from_str(&s)
            .ok()
            .and_then(|v| CalendarAlgorithm::try_from(&v).ok())
            .ok_or_else(|| {
                JsNativeError::range()
                    .with_message(format!("provided calendar `{s}` is invalid"))
                    .into()
            })
    }
}

// ==== Formatting options ====
//
// This section includes formatting options that act as an intermediary between
// user space and ICU4X's datetimeformat composite fields.

pub(crate) fn parse_dt_field_bag(
    options: &JsObject,
    context: &mut Context,
) -> JsResult<DateTimeFieldBag> {
    let mut bag = DateTimeFieldBag::default();
    // Below is adapted and inlined from Step 24 of `CreateDateTimeFormat`
    bag.weekday = get_option::<Weekday>(options, js_string!("weekday"), context)?;
    bag.era = get_option::<Era>(options, js_string!("era"), context)?;
    bag.year = get_option::<Year>(options, js_string!("year"), context)?;
    bag.month = get_option::<Month>(options, js_string!("month"), context)?;
    bag.day = get_option::<Day>(options, js_string!("day"), context)?;
    bag.day_period = get_option::<DayPeriod>(options, js_string!("dayPeriod"), context)?;
    bag.hour = get_option::<Hour>(options, js_string!("hour"), context)?;
    bag.minute = get_option::<Minute>(options, js_string!("minute"), context)?;
    bag.second = get_option::<Second>(options, js_string!("second"), context)?;
    bag.fractional_second_digits =
        get_number_option::<i32>(options, js_string!("fractionalSecondDigits"), 1, 3, context)?
            .map(|n| match n {
                1 => FractionalSecondDigits::F1,
                2 => FractionalSecondDigits::F2,
                _ => FractionalSecondDigits::F3,
            });
    bag.time_zone_name = get_option::<TimeZoneName>(options, js_string!("timeZoneName"), context)?;

    Ok(bag)
}

pub(crate) fn dt_field_bag_needs_defaults(bag: &DateTimeFieldBag, required: FormatType) -> bool {
    if required != FormatType::Time
        && (bag.weekday.is_some() || bag.year.is_some() || bag.month.is_some() || bag.day.is_some())
    {
        return false;
    }
    if required != FormatType::Date
        && (bag.day_period.is_some()
            || bag.hour.is_some()
            || bag.minute.is_some()
            || bag.second.is_some()
            || bag.fractional_second_digits.is_some())
    {
        return false;
    }
    true
}

// ==== Format Options ====

impl OptionType for Weekday {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_ref() {
            "narrow" => Ok(Self::Narrow),
            "short" => Ok(Self::Short),
            "long" => Ok(Self::Long),
            _ => Err(js_error!(RangeError: "unknown weekDay option")),
        }
    }
}

impl ToJsValue for Weekday {
    fn to_js_value(&self) -> JsResult<JsValue> {
        Ok(match self {
            Weekday::Narrow => js_string!("narrow"),
            Weekday::Short => js_string!("short"),
            Weekday::Long => js_string!("long"),
            _ => return Err(js_error!(RangeError: "unknown weekDay option")),
        }
        .into())
    }
}

impl OptionType for Era {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_ref() {
            "narrow" => Ok(Self::Narrow),
            "short" => Ok(Self::Short),
            "long" => Ok(Self::Long),
            _ => Err(js_error!(RangeError: "unknown era option")),
        }
    }
}

impl ToJsValue for Era {
    fn to_js_value(&self) -> JsResult<JsValue> {
        Ok(match self {
            Era::Narrow => js_string!("narrow"),
            Era::Short => js_string!("short"),
            Era::Long => js_string!("long"),
            _ => return Err(js_error!(RangeError: "unknown era option")),
        }
        .into())
    }
}

impl OptionType for Year {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_ref() {
            "2-digit" => Ok(Self::TwoDigit),
            "numeric" => Ok(Self::Numeric),
            _ => Err(js_error!(RangeError: "unknown year option")),
        }
    }
}

impl ToJsValue for Year {
    fn to_js_value(&self) -> JsResult<JsValue> {
        Ok(match self {
            Self::TwoDigit => js_string!("2-digit"),
            Self::Numeric => js_string!("numeric"),
            _ => return Err(js_error!(RangeError: "unknown year option")),
        }
        .into())
    }
}

impl OptionType for Month {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_ref() {
            "2-digit" => Ok(Self::TwoDigit),
            "numeric" => Ok(Self::Numeric),
            "narrow" => Ok(Self::Narrow),
            "short" => Ok(Self::Short),
            "long" => Ok(Self::Long),
            _ => Err(js_error!(RangeError: "unknown month option")),
        }
    }
}

impl ToJsValue for Month {
    fn to_js_value(&self) -> JsResult<JsValue> {
        Ok(match self {
            Self::TwoDigit => js_string!("2-digit"),
            Self::Numeric => js_string!("numeric"),
            Self::Narrow => js_string!("narrow"),
            Self::Short => js_string!("short"),
            Self::Long => js_string!("long"),
            _ => return Err(js_error!(RangeError: "unknown month option")),
        }
        .into())
    }
}

impl OptionType for Day {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_ref() {
            "2-digit" => Ok(Self::TwoDigit),
            "numeric" => Ok(Self::Numeric),
            _ => Err(js_error!(RangeError: "unknown day option")),
        }
    }
}

impl ToJsValue for Day {
    fn to_js_value(&self) -> JsResult<JsValue> {
        Ok(match self {
            Self::TwoDigit => js_string!("2-digit"),
            Self::Numeric => js_string!("numeric"),
            _ => return Err(js_error!(RangeError: "unknown day option")),
        }
        .into())
    }
}

impl OptionType for DayPeriod {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_ref() {
            "narrow" => Ok(Self::FlexibleNarrow),
            "short" => Ok(Self::FlexibleShort),
            "long" => Ok(Self::FlexibleLong),
            _ => Err(js_error!(RangeError: "unknown dayPeriod option")),
        }
    }
}

impl ToJsValue for DayPeriod {
    fn to_js_value(&self) -> JsResult<JsValue> {
        Ok(match self {
            Self::FlexibleNarrow => js_string!("narrow"),
            Self::FlexibleShort => js_string!("short"),
            Self::FlexibleLong => js_string!("long"),
            _ => return Err(js_error!(RangeError: "unknown dayPeriod option")),
        }
        .into())
    }
}

impl OptionType for Hour {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_ref() {
            "2-digit" => Ok(Self::TwoDigit),
            "numeric" => Ok(Self::Numeric),
            _ => Err(js_error!(RangeError: "unknown hour option")),
        }
    }
}

impl ToJsValue for Hour {
    fn to_js_value(&self) -> JsResult<JsValue> {
        Ok(match self {
            Self::TwoDigit => js_string!("2-digit"),
            Self::Numeric => js_string!("numeric"),
            _ => return Err(js_error!(RangeError: "unknown hour option")),
        }
        .into())
    }
}

impl OptionType for Minute {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_ref() {
            "2-digit" => Ok(Self::TwoDigit),
            "numeric" => Ok(Self::Numeric),
            _ => Err(js_error!(RangeError: "unknown minute option")),
        }
    }
}

impl ToJsValue for Minute {
    fn to_js_value(&self) -> JsResult<JsValue> {
        Ok(match self {
            Self::TwoDigit => js_string!("2-digit"),
            Self::Numeric => js_string!("numeric"),
            _ => return Err(js_error!(RangeError: "unknown minute option")),
        }
        .into())
    }
}

impl OptionType for Second {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_ref() {
            "2-digit" => Ok(Self::TwoDigit),
            "numeric" => Ok(Self::Numeric),
            _ => Err(js_error!(RangeError: "unknown second option")),
        }
    }
}

impl ToJsValue for Second {
    fn to_js_value(&self) -> JsResult<JsValue> {
        Ok(match self {
            Self::TwoDigit => js_string!("2-digit"),
            Self::Numeric => js_string!("numeric"),
            _ => return Err(js_error!(RangeError: "unknown second option")),
        }
        .into())
    }
}

impl OptionType for TimeZoneName {
    fn from_value(value: JsValue, context: &mut Context) -> JsResult<Self> {
        match value.to_string(context)?.to_std_string_escaped().as_ref() {
            "short" => Ok(Self::ShortSpecific),
            "long" => Ok(Self::LongSpecific),
            "shortOffset" => Ok(Self::ShortOffset),
            "longOffset" => Ok(Self::LongOffset),
            "shortGeneric" => Ok(Self::ShortGeneric),
            "longGeneric" => Ok(Self::LongGeneric),
            _ => Err(js_error!(RangeError: "unknown timeZoneName option")),
        }
    }
}

impl ToJsValue for TimeZoneName {
    fn to_js_value(&self) -> JsResult<JsValue> {
        Ok(match self {
            Self::ShortSpecific => js_string!("short"),
            Self::LongSpecific => js_string!("long"),
            Self::ShortOffset => js_string!("shortOffset"),
            Self::LongOffset => js_string!("longOffset"),
            Self::ShortGeneric => js_string!("shortGeneric"),
            Self::LongGeneric => js_string!("longGeneric"),
            _ => return Err(js_error!(RangeError: "unknown timeZoneName option")),
        }
        .into())
    }
}

impl ToJsValue for FractionalSecondDigits {
    fn to_js_value(&self) -> JsResult<JsValue> {
        Ok(match self {
            FractionalSecondDigits::F1 => 1,
            FractionalSecondDigits::F2 => 2,
            FractionalSecondDigits::F3 => 3,
            _ => {
                return Err(js_error!(RangeError:
                    "unknown fractionalSecondDigits option",
                ));
            }
        }
        .into())
    }
}

// The below handles the [[RelevantExtensionKeys]] of DateTimeFormatters
// internal slots.
//
// See https://tc39.es/ecma402/#sec-intl.datetimeformat-internal-slots
impl ServicePreferences for DateTimeFormatterPreferences {
    fn validate(&mut self, id: &LanguageIdentifier, provider: &IntlProvider) {
        // Handle LDML unicode key "nu", Numbering system
        self.numbering_system = self.numbering_system.take().filter(|nu| {
            let attr = DataMarkerAttributes::from_str_or_panic(nu.as_str());
            validate_extension::<DecimalSymbolsV1>(id, attr, provider)
        });

        // Handle LDML unicode key "ca", Calendar algorithm
        self.calendar_algorithm = self.calendar_algorithm.take().filter(|ca| match ca {
            CalendarAlgorithm::Buddhist => has_calendar_data_for_locale::<Buddhist>(id, provider),
            CalendarAlgorithm::Chinese => {
                has_calendar_data_for_locale::<ChineseTraditional>(id, provider)
            }
            CalendarAlgorithm::Coptic => has_calendar_data_for_locale::<Coptic>(id, provider),
            CalendarAlgorithm::Dangi => {
                has_calendar_data_for_locale::<KoreanTraditional>(id, provider)
            }
            CalendarAlgorithm::Ethiopic => has_calendar_data_for_locale::<Ethiopian>(id, provider),
            CalendarAlgorithm::Gregory => has_calendar_data_for_locale::<Gregorian>(id, provider),
            CalendarAlgorithm::Hebrew => has_calendar_data_for_locale::<Hebrew>(id, provider),
            CalendarAlgorithm::Indian => has_calendar_data_for_locale::<Indian>(id, provider),
            CalendarAlgorithm::Japanese => has_calendar_data_for_locale::<Japanese>(id, provider),
            CalendarAlgorithm::Persian => has_calendar_data_for_locale::<Persian>(id, provider),
            CalendarAlgorithm::Roc => has_calendar_data_for_locale::<Roc>(id, provider),
            // All Hijri calendars should use the same locale data, even if they use
            // different algorithms.
            CalendarAlgorithm::Hijri(_) => {
                has_calendar_data_for_locale::<Hijri<hijri::TabularAlgorithm>>(id, provider)
            }
            CalendarAlgorithm::Iso8601 => true,
            _ => false,
        });

        // NOTE (nekevss): issue: this will not support `H24` as ICU4X does
        // not currently support it.
        //
        // track: https://github.com/unicode-org/icu4x/issues/6597
        // Handle LDML unicode key "hc", Hour cycle
        // No need to validate hour_cycle since it only affects formatting
        // behaviour.
    }

    impl_service_preferences!(numbering_system, calendar_algorithm, hour_cycle);
}

fn has_calendar_data_for_locale<C: CldrCalendar>(
    id: &LanguageIdentifier,
    provider: &IntlProvider,
) -> bool
where
    IntlProvider: DryDataProvider<C::YearNamesV1>,
{
    use icu_datetime::provider::semantic_skeletons::marker_attrs;
    use icu_provider::prelude::{
        DataIdentifierBorrowed, DataRequest, DataRequestMetadata,
        icu_locale_core::preferences::LocalePreferences,
    };

    let info = <C::YearNamesV1 as DataMarker>::INFO;
    let locale = info.make_locale(LocalePreferences::from(id));
    let req = DataRequest {
        id: DataIdentifierBorrowed::for_marker_attributes_and_locale(marker_attrs::ABBR, &locale),
        metadata: {
            let mut md = DataRequestMetadata::default();
            md.silent = true;
            md
        },
    };

    let Ok(md) = DryDataProvider::dry_load(provider, req) else {
        return false;
    };

    md.locale.is_none_or(|loc| !loc.is_unknown())
}

pub(crate) fn components_bag_to_datetime_fieldbag(
    components: &components::Bag,
) -> DateTimeFieldBag {
    let mut format_options = DateTimeFieldBag::default();

    format_options.hour_kind = match components.hour_cycle {
        Some(IcuHourCycle::H11 | IcuHourCycle::H12) => Some(HourKind::Clock12),
        Some(IcuHourCycle::H23) => Some(HourKind::Clock24),
        _ => None,
    };

    format_options.era = match components.era {
        Some(components::Text::Long) => Some(Era::Long),
        Some(components::Text::Short) => Some(Era::Short),
        Some(components::Text::Narrow) => Some(Era::Narrow),
        _ => None,
    };

    format_options.year = match components.year {
        Some(components::Year::Numeric | components::Year::NumericWeekOf) => Some(Year::Numeric),
        Some(components::Year::TwoDigit | components::Year::TwoDigitWeekOf) => Some(Year::TwoDigit),
        _ => None,
    };

    format_options.month = match components.month {
        Some(components::Month::Long) => Some(Month::Long),
        Some(components::Month::Narrow) => Some(Month::Narrow),
        Some(components::Month::Numeric) => Some(Month::Numeric),
        Some(components::Month::Short) => Some(Month::Short),
        Some(components::Month::TwoDigit) => Some(Month::TwoDigit),
        _ => None,
    };

    format_options.day = match components.day {
        Some(components::Day::NumericDayOfMonth) => Some(Day::Numeric),
        Some(components::Day::TwoDigitDayOfMonth) => Some(Day::TwoDigit),
        _ => None,
    };

    // TODO: currently unused by ICU4X
    format_options.day_period = None;

    format_options.weekday = match components.weekday {
        Some(components::Text::Long) => Some(Weekday::Long),
        Some(components::Text::Narrow) => Some(Weekday::Narrow),
        Some(components::Text::Short) => Some(Weekday::Short),
        _ => None,
    };

    format_options.hour = match components.hour {
        Some(components::Numeric::Numeric) => Some(Hour::Numeric),
        Some(components::Numeric::TwoDigit) => Some(Hour::TwoDigit),
        _ => None,
    };

    format_options.minute = match components.minute {
        Some(components::Numeric::Numeric) => Some(Minute::Numeric),
        Some(components::Numeric::TwoDigit) => Some(Minute::TwoDigit),
        _ => None,
    };

    format_options.second = match components.second {
        Some(components::Numeric::Numeric) => Some(Second::Numeric),
        Some(components::Numeric::TwoDigit) => Some(Second::TwoDigit),
        _ => None,
    };

    format_options.fractional_second_digits = match components.subsecond {
        Some(SubsecondDigits::S1) => Some(FractionalSecondDigits::F1),
        Some(SubsecondDigits::S2) => Some(FractionalSecondDigits::F2),
        Some(SubsecondDigits::S3) => Some(FractionalSecondDigits::F3),
        _ => None,
    };

    format_options.time_zone_name = match components.time_zone_name {
        Some(components::TimeZoneName::LongGeneric) => Some(TimeZoneName::LongGeneric),
        Some(components::TimeZoneName::LongOffset) => Some(TimeZoneName::LongOffset),
        Some(components::TimeZoneName::LongSpecific) => Some(TimeZoneName::LongSpecific),
        Some(components::TimeZoneName::ShortGeneric) => Some(TimeZoneName::ShortGeneric),
        Some(components::TimeZoneName::ShortOffset) => Some(TimeZoneName::ShortOffset),
        Some(components::TimeZoneName::ShortSpecific) => Some(TimeZoneName::ShortSpecific),
        _ => None,
    };

    format_options
}
