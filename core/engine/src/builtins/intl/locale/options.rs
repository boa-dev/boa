use icu_locale::{
    extensions::unicode::{Value, value},
    subtags::{Language, Region, Script, Variant, Variants},
};

use crate::{Context, JsNativeError, builtins::options::OptionType};

impl OptionType for Value {
    fn from_value(value: crate::JsValue, context: &mut Context) -> crate::JsResult<Self> {
        parse_unicode_type(&value.to_string(context)?.to_std_string_escaped())
    }
}

pub(super) struct FirstDayOfWeek(pub(super) Value);

impl OptionType for FirstDayOfWeek {
    fn from_value(value: crate::JsValue, context: &mut Context) -> crate::JsResult<Self> {
        let fw = value.to_string(context)?.to_std_string_escaped();
        // WeekdayToString maps digits and leaves other Unicode types unchanged.
        let day = match fw.as_str() {
            "0" | "7" => value!("sun"),
            "1" => value!("mon"),
            "2" => value!("tue"),
            "3" => value!("wed"),
            "4" => value!("thu"),
            "5" => value!("fri"),
            "6" => value!("sat"),
            other => parse_unicode_type(other)?,
        };
        Ok(Self(day))
    }
}

fn parse_unicode_type(val: &str) -> crate::JsResult<Value> {
    let value = val
        .parse::<Value>()
        .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;

    if val.split('-').any(|subtag| subtag.len() < 3) {
        return Err(JsNativeError::range()
            .with_message("nonterminal `type` must be at least 3 characters long")
            .into());
    }

    Ok(value)
}

impl OptionType for Language {
    fn from_value(value: crate::JsValue, context: &mut Context) -> crate::JsResult<Self> {
        value
            .to_string(context)?
            .to_std_string_escaped()
            .parse::<Self>()
            .map_err(|e| JsNativeError::range().with_message(e.to_string()).into())
    }
}

impl OptionType for Script {
    fn from_value(value: crate::JsValue, context: &mut Context) -> crate::JsResult<Self> {
        value
            .to_string(context)?
            .to_std_string_escaped()
            .parse::<Self>()
            .map_err(|e| JsNativeError::range().with_message(e.to_string()).into())
    }
}

impl OptionType for Region {
    fn from_value(value: crate::JsValue, context: &mut Context) -> crate::JsResult<Self> {
        value
            .to_string(context)?
            .to_std_string_escaped()
            .parse::<Self>()
            .map_err(|e| JsNativeError::range().with_message(e.to_string()).into())
    }
}

impl OptionType for Variants {
    fn from_value(value: crate::JsValue, context: &mut Context) -> crate::JsResult<Self> {
        let variants = value.to_string(context)?.to_std_string_escaped();
        // a. If variants is the empty String, throw a RangeError exception.
        if variants.is_empty() {
            return Err(JsNativeError::range()
                .with_message("locale variants cannot be empty")
                .into());
        }

        // b. Let lowerVariants be the ASCII-lowercase of variants.
        // c. Let variantSubtags be StringSplitToList(lowerVariants, "-").
        let variants = variants.split('-');

        // d. For each element variant of variantSubtags, do
        let mut v = Vec::with_capacity(variants.size_hint().0);
        for variant in variants {
            //        i. If variant cannot be matched by the unicode_variant_subtag Unicode locale nonterminal, throw a RangeError exception.
            let variant = variant
                .parse::<Variant>()
                .map_err(|e| JsNativeError::range().with_message(e.to_string()))?;

            // e. If variantSubtags contains any duplicate elements, throw a RangeError exception.
            let Err(index) = v.binary_search(&variant) else {
                return Err(JsNativeError::range()
                    .with_message("locale variants cannot have duplicate subtags")
                    .into());
            };
            v.insert(index, variant);
        }

        Ok(Variants::from_vec_unchecked(v))
    }
}
