use crate::{builtins::options::get_option, realm::Realm, string::StaticJsStrings};
use icu_calendar::types::Weekday;
use icu_locale::{
    extensions::unicode::Value, extensions_unicode_key as key, extensions_unicode_value as value,
    preferences::extensions::unicode::keywords::CollationCaseFirst,
};

#[cfg(all(test, feature = "intl_bundled"))]
mod tests;

mod utils;
pub(crate) use utils::*;

mod options;
use options::FirstDayOfWeek;

use crate::{
    Context, JsArgs, JsExpect, JsNativeError, JsResult, JsString, JsValue,
    builtins::{
        Array, BuiltInBuilder, BuiltInConstructor, BuiltInObject, IntrinsicObject, OrdinaryObject,
    },
    context::intrinsics::{Intrinsics, StandardConstructor, StandardConstructors},
    js_string,
    object::{JsObject, internal_methods::get_prototype_from_constructor},
    property::Attribute,
    symbol::JsSymbol,
};

use super::options::coerce_options_to_object;

#[derive(Debug, Clone)]
pub(crate) struct Locale;

impl IntrinsicObject for Locale {
    fn init(realm: &Realm) {
        let base_name = BuiltInBuilder::callable(realm, Self::base_name)
            .name(js_string!("get baseName"))
            .build();

        let calendar = BuiltInBuilder::callable(realm, Self::calendar)
            .name(js_string!("get calendar"))
            .build();

        let case_first = BuiltInBuilder::callable(realm, Self::case_first)
            .name(js_string!("get caseFirst"))
            .build();

        let collation = BuiltInBuilder::callable(realm, Self::collation)
            .name(js_string!("get collation"))
            .build();

        let first_day_of_week = BuiltInBuilder::callable(realm, Self::first_day_of_week)
            .name(js_string!("get firstDayOfWeek"))
            .build();

        let hour_cycle = BuiltInBuilder::callable(realm, Self::hour_cycle)
            .name(js_string!("get hourCycle"))
            .build();

        let numeric = BuiltInBuilder::callable(realm, Self::numeric)
            .name(js_string!("get numeric"))
            .build();

        let numbering_system = BuiltInBuilder::callable(realm, Self::numbering_system)
            .name(js_string!("get numberingSystem"))
            .build();

        let language = BuiltInBuilder::callable(realm, Self::language)
            .name(js_string!("get language"))
            .build();

        let script = BuiltInBuilder::callable(realm, Self::script)
            .name(js_string!("get script"))
            .build();

        let region = BuiltInBuilder::callable(realm, Self::region)
            .name(js_string!("get region"))
            .build();

        let variants = BuiltInBuilder::callable(realm, Self::variants)
            .name(js_string!("get variants"))
            .build();

        BuiltInBuilder::from_standard_constructor::<Self>(realm)
            .property(
                JsSymbol::to_string_tag(),
                js_string!("Intl.Locale"),
                Attribute::CONFIGURABLE,
            )
            .method(Self::maximize, js_string!("maximize"), 0)
            .method(Self::minimize, js_string!("minimize"), 0)
            .method(Self::to_string, js_string!("toString"), 0)
            .method(Self::get_week_info, js_string!("getWeekInfo"), 0)
            .method(Self::get_text_info, js_string!("getTextInfo"), 0)
            .method(
                Self::get_numbering_systems,
                js_string!("getNumberingSystems"),
                0,
            )
            .method(Self::get_calendars, js_string!("getCalendars"), 0)
            .method(Self::get_collations, js_string!("getCollations"), 0)
            .method(Self::get_hour_cycles, js_string!("getHourCycles"), 0)
            .method(Self::get_time_zones, js_string!("getTimeZones"), 0)
            .accessor(
                js_string!("baseName"),
                Some(base_name),
                None,
                Attribute::CONFIGURABLE,
            )
            .accessor(
                js_string!("calendar"),
                Some(calendar),
                None,
                Attribute::CONFIGURABLE,
            )
            .accessor(
                js_string!("caseFirst"),
                Some(case_first),
                None,
                Attribute::CONFIGURABLE,
            )
            .accessor(
                js_string!("collation"),
                Some(collation),
                None,
                Attribute::CONFIGURABLE,
            )
            .accessor(
                js_string!("firstDayOfWeek"),
                Some(first_day_of_week),
                None,
                Attribute::CONFIGURABLE,
            )
            .accessor(
                js_string!("hourCycle"),
                Some(hour_cycle),
                None,
                Attribute::CONFIGURABLE,
            )
            .accessor(
                js_string!("numeric"),
                Some(numeric),
                None,
                Attribute::CONFIGURABLE,
            )
            .accessor(
                js_string!("numberingSystem"),
                Some(numbering_system),
                None,
                Attribute::CONFIGURABLE,
            )
            .accessor(
                js_string!("language"),
                Some(language),
                None,
                Attribute::CONFIGURABLE,
            )
            .accessor(
                js_string!("script"),
                Some(script),
                None,
                Attribute::CONFIGURABLE,
            )
            .accessor(
                js_string!("region"),
                Some(region),
                None,
                Attribute::CONFIGURABLE,
            )
            .accessor(
                js_string!("variants"),
                Some(variants),
                None,
                Attribute::CONFIGURABLE,
            )
            .build();
    }

    fn get(intrinsics: &Intrinsics) -> JsObject {
        Self::STANDARD_CONSTRUCTOR(intrinsics.constructors()).constructor()
    }
}

impl BuiltInObject for Locale {
    const NAME: JsString = StaticJsStrings::LOCALE;
}

impl BuiltInConstructor for Locale {
    const CONSTRUCTOR_ARGUMENTS: usize = 1;
    const PROTOTYPE_STORAGE_SLOTS: usize = 35;
    const CONSTRUCTOR_STORAGE_SLOTS: usize = 0;

    const STANDARD_CONSTRUCTOR: fn(&StandardConstructors) -> &StandardConstructor =
        StandardConstructors::locale;

    /// Constructor [`Intl.Locale ( tag [ , options ] )`][spec].
    ///
    /// Constructor for `Locale` objects.
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/proposal-intl-locale-info/#sec-Intl.Locale
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale
    fn constructor(
        new_target: &JsValue,
        args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. If NewTarget is undefined, throw a TypeError exception.
        if new_target.is_undefined() {
            return Err(JsNativeError::typ()
                .with_message("cannot call `Intl.Locale` constructor without `new`")
                .into());
        }

        let tag = args.get_or_undefined(0);
        let options = args.get_or_undefined(1);

        // 2. Let localeExtensionKeys be %Locale%.[[LocaleExtensionKeys]].
        // 3. Let internalSlotsList be « [[InitializedLocale]], [[Locale]], [[Calendar]], [[Collation]], [[FirstDayOfWeek]], [[HourCycle]], [[NumberingSystem]] ».
        // 4. If relevantExtensionKeys contains "kf", then
        //     a. Append [[CaseFirst]] as the last element of internalSlotsList.
        // 5. If relevantExtensionKeys contains "kn", then
        //     a. Append [[Numeric]] as the last element of internalSlotsList.
        // 6. Let locale be ? OrdinaryCreateFromConstructor(NewTarget, "%Locale.prototype%", internalSlotsList).
        let prototype =
            get_prototype_from_constructor(new_target, StandardConstructors::locale, context)?;

        // 7. If Type(tag) is not String or Object, throw a TypeError exception.
        let mut tag = locale_from_value(tag, context)?;

        // 10. Set options to ? CoerceOptionsToObject(options).
        let options = &coerce_options_to_object(options, context)?;

        // 11. Set tag to ? UpdateLanguageId(tag, options).

        // Abstract operation [`UpdateLanguageId ( tag, options )`][https://tc39.es/ecma402/#sec-updatelanguageid]
        {
            // 1. Let baseName be GetLocaleBaseName(tag).
            // 2. Let language be ? GetOption(options, "language", string, empty, GetLocaleLanguage(baseName)).
            // 3. If language cannot be matched by the unicode_language_subtag Unicode locale nonterminal, throw a RangeError exception.
            let language = get_option(options, js_string!("language"), context)?;

            // 4. Let script be ? GetOption(options, "script", string, empty, GetLocaleScript(baseName)).
            // 5. If script is not undefined, then
            //        a. If script cannot be matched by the unicode_script_subtag Unicode locale nonterminal, throw a RangeError exception.
            let script = get_option(options, js_string!("script"), context)?;

            // 6. Let region be ? GetOption(options, "region", string, empty, GetLocaleRegion(baseName)).
            // 7. If region is not undefined, then
            //        a. If region cannot be matched by the unicode_region_subtag Unicode locale nonterminal, throw a RangeError exception.
            let region = get_option(options, js_string!("region"), context)?;

            // 8. Let variants be ? GetOption(options, "variants", string, empty, GetLocaleVariants(baseName)).
            // 9. If variants is not undefined, then
            let variants = get_option(options, js_string!("variants"), context)?;

            // 10. Let allExtensions be the suffix of tag following baseName.
            // 11. Let newTag be language.
            if let Some(language) = language {
                tag.id.language = language;
            }
            // 12. If script is not undefined, set newTag to the string-concatenation of newTag, "-", and script.
            if let Some(script) = script {
                tag.id.script = Some(script);
            }
            // 13. If region is not undefined, set newTag to the string-concatenation of newTag, "-", and region.
            if let Some(region) = region {
                tag.id.region = Some(region);
            }
            // 14. If variants is not undefined, set newTag to the string-concatenation of newTag, "-", and variants.
            if let Some(variants) = variants {
                tag.id.variants = variants;
            }
            // 15. Set newTag to the string-concatenation of newTag and allExtensions.
            // 16. Return newTag.
        }

        // 14. Let opt be a new Record.
        // 15. Let calendar be ? GetOption(options, "calendar", string, empty, undefined).
        // 16. If calendar is not undefined, then
        //     a. If calendar cannot be matched by the type Unicode locale nonterminal, throw a RangeError exception.
        // 17. Set opt.[[ca]] to calendar.
        let ca = get_option(options, js_string!("calendar"), context)?;

        // 18. Let collation be ? GetOption(options, "collation", string, empty, undefined).
        // 19. If collation is not undefined, then
        //     a. If collation does not match the Unicode Locale Identifier type nonterminal, throw a RangeError exception.
        // 20. Set opt.[[co]] to collation.
        let co = get_option(options, js_string!("collation"), context)?;

        // 21. Let fw be ? GetOption(options, "firstDayOfWeek", string, empty, undefined).
        // 22. If fw is not undefined, apply WeekdayToString and validate the Unicode locale type.
        // 23. Set opt.[[fw]] to fw.
        let fw = get_option::<FirstDayOfWeek>(options, js_string!("firstDayOfWeek"), context)?;

        // 24. Let hc be ? GetOption(options, "hourCycle", string, « "h11", "h12", "h23", "h24" », undefined).
        // 25. Set opt.[[hc]] to hc.
        // ICU4X's HourCycle has no h24 variant. Preserve all four values in the locale.
        let hc = match get_option::<JsString>(options, js_string!("hourCycle"), context)?
            .map(|s| s.to_std_string_escaped())
            .as_deref()
        {
            Some("h11") => Some(value!("h11")),
            Some("h12") => Some(value!("h12")),
            Some("h23") => Some(value!("h23")),
            Some("h24") => Some(value!("h24")),
            Some(_) => {
                return Err(JsNativeError::range()
                    .with_message("unknown hourCycle option")
                    .into());
            }
            None => None,
        };

        // 26. Let kf be ? GetOption(options, "caseFirst", string, « "upper", "lower", "false" », undefined).
        // 27. Set opt.[[kf]] to kf.
        let kf = get_option::<CollationCaseFirst>(options, js_string!("caseFirst"), context)?;

        // 28. Let kn be ? GetOption(options, "numeric", boolean, empty, undefined).
        // 29. If kn is not undefined, set kn to ! ToString(kn).
        // 30. Set opt.[[kn]] to kn.
        let kn = get_option::<bool>(options, js_string!("numeric"), context)?;

        // 31. Let numberingSystem be ? GetOption(options, "numberingSystem", string, empty, undefined).
        // 32. If numberingSystem is not undefined, then
        //     a. If numberingSystem does not match the Unicode Locale Identifier type nonterminal, throw a RangeError exception.
        // 33. Set opt.[[nu]] to numberingSystem.
        let nu = get_option(options, js_string!("numberingSystem"), context)?;

        // 34. Let r be MakeLocaleRecord(tag, opt, localeExtensionKeys).
        // 35. Set locale.[[Locale]] to r.[[locale]].
        if let Some(mut ca) = ca {
            // 36. Set locale.[[Calendar]] to r.[[ca]].
            canonicalize_calendar(&mut ca);
            tag.extensions.unicode.keywords.set(key!("ca"), ca);
        }
        if let Some(co) = co {
            // 37. Set locale.[[Collation]] to r.[[co]].
            tag.extensions.unicode.keywords.set(key!("co"), co);
        }
        if let Some(FirstDayOfWeek(fw)) = fw {
            // 38. Set locale.[[FirstDayOfWeek]] to r.[[fw]].
            tag.extensions.unicode.keywords.set(key!("fw"), fw);
        }
        if let Some(hc) = hc {
            // 39. Set locale.[[HourCycle]] to r.[[hc]].
            tag.extensions.unicode.keywords.set(key!("hc"), hc);
        }
        if let Some(kf) = kf {
            // 40. If localeExtensionKeys contains "kf", then
            //     a. Set locale.[[CaseFirst]] to r.[[kf]].
            tag.extensions.unicode.keywords.set(key!("kf"), kf.into());
        }
        if let Some(kn) = kn {
            // 41. If localeExtensionKeys contains "kn", then
            //     a. If SameValue(r.[[kn]], "true") is true or r.[[kn]] is the empty String, then
            //         i. Set locale.[[Numeric]] to true.
            //     b. Else,
            //         i. Set locale.[[Numeric]] to false.
            tag.extensions.unicode.keywords.set(
                key!("kn"),
                if kn { value!("true") } else { value!("false") },
            );
        }
        if let Some(nu) = nu {
            // 42. Set locale.[[NumberingSystem]] to r.[[nu]].
            tag.extensions.unicode.keywords.set(key!("nu"), nu);
        }

        context
            .intl_provider()
            .locale_canonicalizer()?
            .canonicalize(&mut tag);

        let locale =
            JsObject::from_proto_and_data_with_shared_shape(context.root_shape(), prototype, tag);

        // 43. Return locale.
        Ok(locale.into())
    }
}

impl Locale {
    /// [`Intl.Locale.prototype.getTextInfo ( )`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/proposal-intl-locale-info/#sec-Intl.Locale.prototype.getTextInfo
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/getTextInfo
    pub(crate) fn get_text_info(
        this: &JsValue,
        _: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`Locale.prototype.getTextInfo` can only be called on a `Locale` object",
                )
            })?;

        // 3. Let info be OrdinaryObjectCreate(%Object.prototype%).
        let info = context
            .intrinsics()
            .templates()
            .ordinary_object()
            .create(OrdinaryObject, vec![]);

        // 4. Let dir be LocaleDirection(loc).
        // ICU infers a missing script from likely subtags. Default to LTR for unknown scripts.
        let directionality = context.intl_provider().locale_directionality()?;
        let dir = if directionality.is_right_to_left(&loc.id) {
            js_string!("rtl")
        } else {
            js_string!("ltr")
        };

        // 5. If dir is not undefined, then
        //     a. Perform ! CreateDataPropertyOrThrow(info, "direction", dir).
        info.create_data_property_or_throw(js_string!("direction"), dir, context)
            .js_expect("operation must not fail per the spec")?;

        // 6. Return info.
        Ok(info.into())
    }

    /// [`Intl.Locale.prototype.maximize ( )`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.maximize
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/maximize
    pub(crate) fn maximize(
        this: &JsValue,
        _: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let mut loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ()
                    .with_message("`Locale.maximize` can only be called on a `Locale` object")
            })?
            .clone();

        // 3. Let maximal be the result of the Add Likely Subtags algorithm applied to loc.[[Locale]]. If an error is signaled, set maximal to loc.[[Locale]].
        context
            .intl_provider()
            .locale_expander()?
            .maximize(&mut loc.id);

        // 4. Return ! Construct(%Locale%, maximal).
        let prototype = context.intrinsics().constructors().locale().prototype();
        Ok(
            JsObject::from_proto_and_data_with_shared_shape(context.root_shape(), prototype, loc)
                .into(),
        )
    }

    /// [`Intl.Locale.prototype.minimize ( )`][spec]
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.minimize
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/minimize
    pub(crate) fn minimize(
        this: &JsValue,
        _: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let mut loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`Locale.prototype.minimize` can only be called on a `Locale` object",
                )
            })?
            .clone();

        // 3. Let minimal be the result of the Remove Likely Subtags algorithm applied to loc.[[Locale]]. If an error is signaled, set minimal to loc.[[Locale]].
        context
            .intl_provider()
            .locale_expander()?
            .minimize(&mut loc.id);

        // 4. Return ! Construct(%Locale%, minimal).
        let prototype = context.intrinsics().constructors().locale().prototype();
        Ok(
            JsObject::from_proto_and_data_with_shared_shape(context.root_shape(), prototype, loc)
                .into(),
        )
    }

    /// [`Intl.Locale.prototype.toString ( )`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.toString
    /// [spec]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/toString
    pub(crate) fn to_string(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`Locale.prototype.toString` can only be called on a `Locale` object",
                )
            })?;

        // 3. Return loc.[[Locale]].
        Ok(js_string!(loc.to_string()).into())
    }

    /// [`Intl.Locale.prototype.getTimeZones ( )`][spec].
    ///
    /// [spec]: https://tc39.es/proposal-intl-locale-info/#sec-Intl.Locale.prototype.getTimeZones
    pub(crate) fn get_time_zones(
        this: &JsValue,
        _: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`Locale.prototype.getTimeZones` can only be called on a `Locale` object",
                )
            })?;

        // 3. Let region be GetLocaleRegion(loc.[[Locale]]).
        // 4. If region is undefined, return undefined.
        let Some(region) = loc.id.region else {
            return Ok(JsValue::undefined());
        };

        // 5. Return TimeZonesOfLocale(loc).
        Ok(time_zones_of_locale(region, context).into())
    }

    /// [`Intl.Locale.prototype.getHourCycles ( )`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/proposal-intl-locale-info/#sec-Intl.Locale.prototype.getHourCycles
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/getHourCycles
    pub(crate) fn get_hour_cycles(
        this: &JsValue,
        _: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`Locale.prototype.getHourCycles` can only be called on a `Locale` object",
                )
            })?;

        // 3. Return HourCyclesOfLocale(loc).
        Ok(hour_cycles_of_locale(&loc, context)?.into())
    }

    /// [`Intl.Locale.prototype.getCollations ( )`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/proposal-intl-locale-info/#sec-Intl.Locale.prototype.getCollations
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/getCollations
    pub(crate) fn get_collations(
        this: &JsValue,
        _: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`Locale.prototype.getCollations` can only be called on a `Locale` object",
                )
            })?;

        // 3. Return CollationsOfLocale(loc).
        Ok(collations_of_locale(&loc, context).into())
    }

    /// [`Intl.Locale.prototype.getCalendars ( )`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/proposal-intl-locale-info/#sec-Intl.Locale.prototype.getCalendars
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/getCalendars
    pub(crate) fn get_calendars(
        this: &JsValue,
        _: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`Locale.prototype.getCalendars` can only be called on a `Locale` object",
                )
            })?;

        // 3. Return CalendarsOfLocale(loc).
        Ok(calendars_of_locale(&loc, context)?.into())
    }

    /// [`Intl.Locale.prototype.getNumberingSystems ( )`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/proposal-intl-locale-info/#sec-Intl.Locale.prototype.getNumberingSystems
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/getNumberingSystems
    pub(crate) fn get_numbering_systems(
        this: &JsValue,
        _: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`Locale.prototype.getNumberingSystems` can only be called on a `Locale` object",
                )
            })?;

        // 3. Return NumberingSystemsOfLocale(loc).
        Ok(numbering_systems_of_locale(&loc, context).into())
    }

    /// [`Intl.Locale.prototype.getWeekInfo ( )`][spec].
    ///
    /// [spec]: https://tc39.es/proposal-intl-locale-info/#sec-Intl.Locale.prototype.getWeekInfo
    pub(crate) fn get_week_info(
        this: &JsValue,
        _: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`Locale.prototype.getWeekInfo` can only be called on a `Locale` object",
                )
            })?;

        // 3. Let info be OrdinaryObjectCreate(%Object.prototype%).
        let info = context
            .intrinsics()
            .templates()
            .ordinary_object()
            .create(OrdinaryObject, vec![]);

        // 4. Let wi be WeekInfoOfLocale(loc).
        let wi = week_info_of_locale(&loc, context.intl_provider())?;

        // 5. Let we be CreateArrayFromList(wi.[[Weekend]]).
        // ICU's weekend iterator starts on the locale's first day. Use ISO order instead.
        let weekend = Array::create_array_from_list(
            (1..=7)
                .filter(|&day| wi.weekend.contains(Weekday::from_days_since_sunday(day)))
                .map(JsValue::from),
            context,
        );

        // 6. Perform ! CreateDataPropertyOrThrow(info, "firstDay", wi.[[FirstDay]]).
        info.create_data_property_or_throw(js_string!("firstDay"), wi.first_weekday as u8, context)
            .js_expect("operation must not fail per the spec")?;
        // 7. Perform ! CreateDataPropertyOrThrow(info, "weekend", we).
        info.create_data_property_or_throw(js_string!("weekend"), weekend, context)
            .js_expect("operation must not fail per the spec")?;

        // 8. Return info.
        Ok(info.into())
    }

    /// [`get Intl.Locale.prototype.baseName`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/baseName
    /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.baseName
    pub(crate) fn base_name(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`get Locale.prototype.baseName` can only be called on a `Locale` object",
                )
            })?;

        // 3. Let locale be loc.[[Locale]].
        // 4. Return the substring of locale corresponding to the unicode_language_id production.
        Ok(js_string!(loc.id.to_string()).into())
    }

    /// [`get Intl.Locale.prototype.calendar`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/calendar
    /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.calendar
    pub(crate) fn calendar(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`get Locale.prototype.calendar` can only be called on a `Locale` object",
                )
            })?;

        // 3. Return loc.[[Calendar]].
        Ok(loc
            .extensions
            .unicode
            .keywords
            .get(&key!("ca"))
            .map_or_default(|v| js_string!(v.to_string()).into()))
    }

    /// [`get Intl.Locale.prototype.caseFirst`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/calendar
    /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.calendar
    pub(crate) fn case_first(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`get Locale.prototype.caseFirst` can only be called on a `Locale` object",
                )
            })?;

        // 3. Return loc.[[CaseFirst]].
        Ok(loc
            .extensions
            .unicode
            .keywords
            .get(&key!("kf"))
            .map_or_default(|v| js_string!(v.to_string()).into()))
    }

    /// [`get Intl.Locale.prototype.collation`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/collation
    /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.collation
    pub(crate) fn collation(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`get Locale.prototype.collation` can only be called on a `Locale` object",
                )
            })?;

        // 3. Return loc.[[Collation]].
        Ok(loc
            .extensions
            .unicode
            .keywords
            .get(&key!("co"))
            .map_or_default(|v| js_string!(v.to_string()).into()))
    }

    /// [`get Intl.Locale.prototype.firstDayOfWeek`][spec].
    ///
    /// [spec]: https://tc39.es/proposal-intl-locale-info/#sec-Intl.Locale.prototype.firstDayOfWeek
    pub(crate) fn first_day_of_week(
        this: &JsValue,
        _: &[JsValue],
        _: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`get Locale.prototype.firstDayOfWeek` can only be called on a `Locale` object",
                )
            })?;

        // 3. Return loc.[[FirstDayOfWeek]].
        Ok(loc
            .extensions
            .unicode
            .keywords
            .get(&key!("fw"))
            .map_or_default(|v| js_string!(v.to_string()).into()))
    }

    /// [`get Intl.Locale.prototype.hourCycle`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/hourCycle
    /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.hourCycle
    pub(crate) fn hour_cycle(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`get Locale.prototype.hourCycle` can only be called on a `Locale` object",
                )
            })?;

        // 3. Return loc.[[HourCycle]].
        Ok(loc
            .extensions
            .unicode
            .keywords
            .get(&key!("hc"))
            .map_or_default(|v| js_string!(v.to_string()).into()))
    }

    /// [`get Intl.Locale.prototype.numeric`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/numeric
    /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.numeric
    pub(crate) fn numeric(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`get Locale.prototype.numeric` can only be called on a `Locale` object",
                )
            })?;

        // 3. Return loc.[[Numeric]].
        let kn = loc
            .extensions
            .unicode
            .keywords
            .get(&key!("kn"))
            .is_some_and(Value::is_empty);

        Ok(JsValue::from(kn))
    }

    /// [`get Intl.Locale.prototype.numberingSystem`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/numeric
    /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.numeric
    pub(crate) fn numbering_system(
        this: &JsValue,
        _: &[JsValue],
        _: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`get Locale.prototype.numberingSystem` can only be called on a `Locale` object",
                )
            })?;

        // 3. Return loc.[[NumberingSystem]].
        Ok(loc
            .extensions
            .unicode
            .keywords
            .get(&key!("nu"))
            .map_or_default(|v| js_string!(v.to_string()).into()))
    }

    /// [`get Intl.Locale.prototype.language`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/language
    /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.language
    pub(crate) fn language(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`get Locale.prototype.language` can only be called on a `Locale` object",
                )
            })?;

        // 3. Let locale be loc.[[Locale]].
        // 4. Assert: locale matches the unicode_locale_id production.
        // 5. Return the substring of locale corresponding to the unicode_language_subtag production of the unicode_language_id.
        Ok(js_string!(loc.id.language.to_string()).into())
    }

    /// [`get Intl.Locale.prototype.script`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/script
    /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.script
    pub(crate) fn script(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`get Locale.prototype.script` can only be called on a `Locale` object",
                )
            })?;

        // 3. Let locale be loc.[[Locale]].
        // 4. Assert: locale matches the unicode_locale_id production.
        // 5. If the unicode_language_id production of locale does not contain the ["-" unicode_script_subtag] sequence, return undefined.
        // 6. Return the substring of locale corresponding to the unicode_script_subtag production of the unicode_language_id.
        Ok(loc
            .id
            .script
            .map_or_default(|sc| js_string!(sc.to_string()).into()))
    }

    /// [`get Intl.Locale.prototype.region`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/region
    /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.region
    pub(crate) fn region(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let object = this.as_object();
        let loc = object
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`get Locale.prototype.region` can only be called on a `Locale` object",
                )
            })?;

        // 3. Let locale be loc.[[Locale]].
        // 4. Assert: locale matches the unicode_locale_id production.
        // 5. If the unicode_language_id production of locale does not contain the ["-" unicode_region_subtag] sequence, return undefined.
        // 6. Return the substring of locale corresponding to the unicode_region_subtag production of the unicode_language_id.
        Ok(loc
            .id
            .region
            .map_or_default(|sc| js_string!(sc.to_string()).into()))
    }

    /// [`get Intl.Locale.prototype.variants`][spec].
    ///
    /// More information:
    ///  - [MDN documentation][mdn]
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Intl/Locale/variants
    /// [spec]: https://tc39.es/ecma402/#sec-Intl.Locale.prototype.variants
    pub(crate) fn variants(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
        // 1. Let loc be the this value.
        // 2. Perform ? RequireInternalSlot(loc, [[InitializedLocale]]).
        let loc = this.as_object();
        let loc = loc
            .as_ref()
            .and_then(|o| o.downcast_ref::<icu_locale::Locale>())
            .ok_or_else(|| {
                JsNativeError::typ().with_message(
                    "`get Locale.prototype.variants` can only be called on a `Locale` object",
                )
            })?;

        // 3. Return GetLocaleVariants(loc.[[Locale]]).

        // Abstract operation `GetLocaleVariants ( locale )`
        // <https://tc39.es/ecma402/#sec-getlocalevariants>

        // 1. Let baseName be GetLocaleBaseName(locale).
        // 2. NOTE: Each subtag in baseName that is preceded by "-" is either a unicode_script_subtag,
        //    unicode_region_subtag, or unicode_variant_subtag, but any substring matched by unicode_variant_subtag
        //    is strictly longer than any prefix thereof which could also be matched by one of the other productions.
        // 3. Let variants be the longest suffix of baseName that starts with a "-" followed by a substring
        //    that is matched by the unicode_variant_subtag Unicode locale nonterminal. If there is no such
        //    suffix, return undefined.
        if loc.id.variants.is_empty() {
            return Ok(JsValue::undefined());
        }

        // 4. Return the substring of variants from 1.
        Ok(js_string!(loc.id.variants.to_string()).into())
    }
}
