use icu_decimal::provider::DecimalSymbolsV1;
use icu_locale::{
    Locale, extensions_unicode_key as key, extensions_unicode_value as value, locale,
    preferences::extensions::unicode::keywords::NumberingSystem,
};
use icu_plurals::provider::PluralsCardinalV1;
use icu_provider::{
    DataIdentifierBorrowed, DataLocale, DataProvider, DataRequest, DataRequestMetadata,
    DryDataProvider,
    prelude::icu_locale_core::{LanguageIdentifier, extensions::unicode},
};

use crate::{
    JsNativeErrorKind, TestAction,
    builtins::intl::{
        Service, ServicePreferences,
        locale::{default_locale, resolve_locale},
        options::{IntlOptions, LocaleMatcher},
    },
    context::icu::IntlProvider,
    js_string, run_test_actions,
};

#[test]
fn first_day_of_week() {
    run_test_actions([
        TestAction::assert("new Intl.Locale('en').firstDayOfWeek === undefined"),
        TestAction::assert("new Intl.Locale('en-u-fw-WED').firstDayOfWeek === 'wed'"),
        TestAction::assert("new Intl.Locale('en', { firstDayOfWeek: 0 }).firstDayOfWeek === 'sun'"),
        TestAction::run(indoc::indoc! {"
            const order = [];
            const locale = new Intl.Locale('en-u-fw-mon', {
                get collation() { order.push('co'); },
                get firstDayOfWeek() {
                    order.push('fw');
                    return { toString() { order.push('toString'); return '7'; } };
                },
                get hourCycle() { order.push('hc'); },
            });
        "}),
        TestAction::assert("order.join() === 'co,fw,toString,hc'"),
        TestAction::assert("locale.toString() === 'en-u-fw-sun'"),
        TestAction::assert_native_error(
            "new Intl.Locale('en', { firstDayOfWeek: 'mo' })",
            JsNativeErrorKind::Range,
            "nonterminal `type` must be at least 3 characters long",
        ),
    ]);
}

#[derive(Debug, Copy, Clone)]
struct TestPreferences {
    nu: Option<NumberingSystem>,
}

impl From<&Locale> for TestPreferences {
    fn from(value: &Locale) -> Self {
        Self {
            nu: value
                .extensions
                .unicode
                .keywords
                .get(&unicode::key!("nu"))
                .and_then(|nu| NumberingSystem::try_from(nu.clone()).ok()),
        }
    }
}

impl ServicePreferences for TestPreferences {
    fn validate(&mut self, id: &LanguageIdentifier, provider: &IntlProvider) {
        if self.nu.is_some() {
            return;
        }

        let locale = &DataLocale::from(id);
        let req = DataRequest {
            id: DataIdentifierBorrowed::for_locale(locale),
            metadata: DataRequestMetadata::default(),
        };
        let data = DataProvider::<DecimalSymbolsV1>::load(provider, req).unwrap();
        let preferred = data.payload.get().numsys();
        self.nu = Some(
            NumberingSystem::try_from(unicode::Value::try_from_str(preferred).unwrap()).unwrap(),
        );
    }

    fn as_unicode(&self) -> unicode::Unicode {
        let mut exts = unicode::Unicode::new();
        if let Some(nu) = self.nu {
            exts.keywords.set(unicode::key!("nu"), nu.into());
        }
        exts
    }

    fn extended(&self, other: &Self) -> Self {
        let mut result = *self;
        if result.nu.is_none() {
            result.nu = other.nu;
        }
        result
    }

    fn intersection(&self, other: &Self) -> Self {
        let mut inter = *self;
        if inter.nu != other.nu {
            inter.nu.take();
        }
        inter
    }
}

struct TestService;

impl Service for TestService {
    type LangMarker = PluralsCardinalV1;

    type Preferences = TestPreferences;
}

#[test]
fn locale_resolution() {
    let provider = IntlProvider::try_new_buffer(boa_icu_provider::buffer());
    let mut default = default_locale(provider.locale_canonicalizer().unwrap());
    default = <IntlProvider as DryDataProvider<<TestService as Service>::LangMarker>>::dry_load(
        &provider,
        DataRequest {
            id: DataIdentifierBorrowed::for_locale(&default.clone().into()),
            metadata: {
                let mut md = DataRequestMetadata::default();
                md.silent = true;
                md
            },
        },
    )
    .unwrap()
    .locale
    .map_or(default, DataLocale::into_locale);

    default
        .extensions
        .unicode
        .keywords
        .set(key!("nu"), value!("latn"));

    // test lookup
    let mut options = IntlOptions {
        matcher: LocaleMatcher::Lookup,
        preferences: TestPreferences {
            nu: Some(NumberingSystem::try_from(value!("latn")).unwrap()),
        },
    };
    let locale = resolve_locale::<TestService>([], &mut options, &provider).unwrap();
    assert_eq!(locale, default);

    // test best fit
    let mut options = IntlOptions {
        matcher: LocaleMatcher::BestFit,
        preferences: TestPreferences {
            nu: Some(NumberingSystem::try_from(value!("latn")).unwrap()),
        },
    };

    let locale = resolve_locale::<TestService>([], &mut options, &provider).unwrap();
    assert_eq!(locale, default);

    // requested: [es-ES]
    let mut options = IntlOptions {
        matcher: LocaleMatcher::Lookup,
        preferences: TestPreferences { nu: None },
    };

    let locale =
        resolve_locale::<TestService>([locale!("bn-Arab")], &mut options, &provider).unwrap();
    assert_eq!(locale, "bn-u-nu-beng".parse().unwrap());
}

#[test]
fn get_week_info_regions() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(
            "function checkWeek(tag, firstDay, weekend) {
                const info = new Intl.Locale(tag).getWeekInfo();
                return info.firstDay === firstDay && arrayEquals(info.weekend, weekend);
            }",
        ),
        TestAction::assert("checkWeek('fa-JP-u-sd-inka-rg-afzzzz', 6, [4, 5])"),
        TestAction::assert("checkWeek('fa-JP-u-sd-inka', 7, [6, 7])"),
        TestAction::assert("checkWeek('fa-u-sd-inka', 7, [7])"),
        TestAction::assert("checkWeek('fa', 6, [5])"),
        TestAction::assert("checkWeek('eo', 1, [6, 7])"),
        TestAction::assert("checkWeek('qaa', 1, [6, 7])"),
        TestAction::assert("checkWeek('en-US-u-rg-001zzzz', 1, [6, 7])"),
        TestAction::assert("checkWeek('en-US-u-rg-ukzzzz', 1, [6, 7])"),
        TestAction::assert("checkWeek('en-US-u-rg-zzzzzz', 7, [6, 7])"),
        TestAction::assert("checkWeek('en-u-sd-inka-extra', 7, [6, 7])"),
    ]);
}

#[test]
fn get_week_info_first_day() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run("const locale = new Intl.Locale('en-US-u-fw-wed');"),
        TestAction::assert("locale.getWeekInfo().firstDay === 3"),
        TestAction::assert(
            "new Intl.Locale(locale, { firstDayOfWeek: 0 }).getWeekInfo().firstDay === 7",
        ),
        TestAction::assert(
            "new Intl.Locale(locale, { firstDayOfWeek: '2' }).getWeekInfo().firstDay === 2",
        ),
        TestAction::assert("new Intl.Locale('en-US-u-fw-unknown').getWeekInfo().firstDay === 7"),
        TestAction::assert("new Intl.Locale('en-US-u-ca-iso8601').getWeekInfo().firstDay === 1"),
        TestAction::assert(
            "new Intl.Locale('en-US-u-ca-iso8601-rg-afzzzz').getWeekInfo().firstDay === 6",
        ),
        TestAction::run("const info = new Intl.Locale('fa-u-ca-iso8601-fw-sun').getWeekInfo();"),
        TestAction::assert("info.firstDay === 7 && arrayEquals(info.weekend, [5])"),
    ]);
}

#[test]
fn get_week_info_properties() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(
            "const method = Object.getOwnPropertyDescriptor(Intl.Locale.prototype, 'getWeekInfo');",
        ),
        TestAction::assert("method.writable && !method.enumerable && method.configurable"),
        TestAction::assert("method.value.name === 'getWeekInfo' && method.value.length === 0"),
        TestAction::run(
            "const locale = new Intl.Locale('en-US'); const info = locale.getWeekInfo();",
        ),
        TestAction::assert("Object.getPrototypeOf(info) === Object.prototype"),
        TestAction::assert("arrayEquals(Reflect.ownKeys(info), ['firstDay', 'weekend'])"),
        TestAction::run(
            "const descriptors = Object.values(Object.getOwnPropertyDescriptors(info));",
        ),
        TestAction::assert("descriptors.every(d => d.writable && d.enumerable && d.configurable)"),
        TestAction::assert("Array.isArray(info.weekend) && arrayEquals(info.weekend, [6, 7])"),
        TestAction::assert(
            "info !== locale.getWeekInfo() && info.weekend !== locale.getWeekInfo().weekend",
        ),
    ]);
}

#[test]
fn get_week_info_invalid_receiver() {
    run_test_actions(
        [
            "undefined",
            "null",
            "true",
            "''",
            "Symbol()",
            "1",
            "{}",
            "Intl.Locale",
            "Intl.Locale.prototype",
        ]
        .map(|receiver| {
            TestAction::assert_native_error(
                format!("Intl.Locale.prototype.getWeekInfo.call({receiver})"),
                JsNativeErrorKind::Type,
                "`Locale.prototype.getWeekInfo` can only be called on a `Locale` object",
            )
        }),
    );
}

#[test]
fn get_text_info_direction() {
    run_test_actions([
        TestAction::run("const direction = tag => new Intl.Locale(tag).getTextInfo().direction;"),
        TestAction::assert("direction('en') === 'ltr'"),
        TestAction::assert("direction('ar') === 'rtl'"),
        TestAction::assert("direction('he-IL') === 'rtl'"),
        TestAction::assert("direction('ar-Latn') === 'ltr'"),
        TestAction::assert("direction('en-Arab') === 'rtl'"),
        TestAction::assert("direction('ff-Adlm') === 'rtl'"),
        TestAction::assert("direction('und-Qaaa') === 'ltr'"),
    ]);
}

#[test]
fn get_text_info_result() {
    run_test_actions([
        TestAction::run("const locale = new Intl.Locale('en'); const info = locale.getTextInfo();"),
        TestAction::assert("info !== locale.getTextInfo()"),
        TestAction::assert("Object.getPrototypeOf(info) === Object.prototype"),
        TestAction::assert("Reflect.ownKeys(info).length === 1"),
        TestAction::run("const desc = Object.getOwnPropertyDescriptor(info, 'direction');"),
        TestAction::assert("desc.value === 'ltr'"),
        TestAction::assert("desc.writable && desc.enumerable && desc.configurable"),
    ]);
}

#[test]
fn get_text_info_method() {
    run_test_actions([
        TestAction::run(
            "const method = Object.getOwnPropertyDescriptor(Intl.Locale.prototype, 'getTextInfo');",
        ),
        TestAction::assert("method.writable && !method.enumerable && method.configurable"),
        TestAction::assert("method.value.length === 0"),
        TestAction::run("const desc = Object.getOwnPropertyDescriptor(method.value, 'name');"),
        TestAction::assert("desc.value === 'getTextInfo'"),
        TestAction::assert("!desc.writable && !desc.enumerable && desc.configurable"),
    ]);
}

#[test]
fn get_text_info_invalid_receiver() {
    run_test_actions(
        [
            "undefined",
            "null",
            "true",
            "''",
            "Symbol()",
            "1",
            "{}",
            "Intl.Locale",
            "Intl.Locale.prototype",
        ]
        .map(|receiver| {
            TestAction::assert_native_error(
                format!("Intl.Locale.prototype.getTextInfo.call({receiver})"),
                JsNativeErrorKind::Type,
                "`Locale.prototype.getTextInfo` can only be called on a `Locale` object",
            )
        }),
    );
}

#[test]
fn get_numbering_systems() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run("const en = new Intl.Locale('en');"),
        TestAction::assert("arrayEquals(en.getNumberingSystems(), ['latn'])"),
        TestAction::assert("en.getNumberingSystems() !== en.getNumberingSystems()"),
        TestAction::assert("arrayEquals(new Intl.Locale('bn-BD').getNumberingSystems(), ['beng'])"),
        TestAction::assert("arrayEquals(new Intl.Locale('qaa').getNumberingSystems(), ['latn'])"),
        TestAction::assert(
            "arrayEquals(new Intl.Locale('en-u-nu-arab').getNumberingSystems(), ['arab'])",
        ),
        TestAction::run(
            "const locale = new Intl.Locale('en-u-nu-arab', { numberingSystem: 'deva' });",
        ),
        TestAction::assert("arrayEquals(locale.getNumberingSystems(), ['deva'])"),
    ]);
}

#[test]
fn get_numbering_systems_properties() {
    run_test_actions([
        TestAction::run(
            "const method = Object.getOwnPropertyDescriptor(Intl.Locale.prototype, 'getNumberingSystems');",
        ),
        TestAction::assert("method.writable && !method.enumerable && method.configurable"),
        TestAction::assert("method.value.name === 'getNumberingSystems'"),
        TestAction::assert("method.value.length === 0"),
        TestAction::run("const nameDesc = Object.getOwnPropertyDescriptor(method.value, 'name');"),
        TestAction::assert("!nameDesc.writable && !nameDesc.enumerable && nameDesc.configurable"),
    ]);
}

#[test]
fn get_numbering_systems_invalid_receiver() {
    run_test_actions(
        [
            "undefined",
            "null",
            "true",
            "''",
            "Symbol()",
            "1",
            "{}",
            "Intl.Locale",
            "Intl.Locale.prototype",
        ]
        .map(|receiver| {
            TestAction::assert_native_error(
                format!("Intl.Locale.prototype.getNumberingSystems.call({receiver})"),
                JsNativeErrorKind::Type,
                "`Locale.prototype.getNumberingSystems` can only be called on a `Locale` object",
            )
        }),
    );
}

#[test]
fn get_calendars() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run("const th = new Intl.Locale('th');"),
        TestAction::assert("Array.isArray(th.getCalendars())"),
        TestAction::assert("th.getCalendars() !== th.getCalendars()"),
        TestAction::assert("arrayEquals(th.getCalendars(), ['buddhist', 'gregory'])"),
        TestAction::assert("arrayEquals(new Intl.Locale('qaa').getCalendars(), ['gregory'])"),
        TestAction::assert(
            "arrayEquals(new Intl.Locale('th-u-ca-islamic-civil').getCalendars(), ['islamic-civil'])",
        ),
        TestAction::run("const locale = new Intl.Locale('th-u-ca-gregory', { calendar: 'foo' });"),
        TestAction::assert("arrayEquals(locale.getCalendars(), ['foo'])"),
    ]);
}

#[test]
fn get_calendars_region_preference() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run("const calendars = tag => new Intl.Locale(tag).getCalendars();"),
        TestAction::assert(
            "arrayEquals(calendars('fa-JP-u-sd-inka-rg-thzzzz'), ['buddhist', 'gregory'])",
        ),
        TestAction::assert("arrayEquals(calendars('fa-JP-u-sd-inka'), ['gregory', 'japanese'])"),
        TestAction::assert("arrayEquals(calendars('fa-u-sd-inka'), ['gregory', 'indian'])"),
        TestAction::assert(
            "arrayEquals(calendars('fa'), ['persian', 'gregory', 'islamic', 'islamic-civil', 'islamic-tbla'])",
        ),
        TestAction::assert("arrayEquals(calendars('fa-001'), ['gregory'])"),
        TestAction::assert("arrayEquals(calendars('en-u-rg-764zzzz'), calendars('en-TH'))"),
        TestAction::assert("arrayEquals(calendars('th-u-rg-zzzzzz'), calendars('th'))"),
        TestAction::assert("arrayEquals(calendars('th-u-sd-inka-foo'), calendars('th'))"),
    ]);
}

#[test]
fn get_calendars_properties() {
    run_test_actions([
        TestAction::run(
            "const method = Object.getOwnPropertyDescriptor(Intl.Locale.prototype, 'getCalendars');",
        ),
        TestAction::assert("method.writable && !method.enumerable && method.configurable"),
        TestAction::assert("method.value.name === 'getCalendars'"),
        TestAction::assert("method.value.length === 0"),
        TestAction::assert(
            "['name', 'length'].every(key => {
                const desc = Object.getOwnPropertyDescriptor(method.value, key);
                return !desc.writable && !desc.enumerable && desc.configurable;
            })",
        ),
    ]);
}

#[test]
fn get_calendars_invalid_receiver() {
    run_test_actions(
        [
            "undefined",
            "null",
            "true",
            "''",
            "Symbol()",
            "1",
            "{}",
            "Intl.Locale",
            "Intl.Locale.prototype",
            "Object.create(Intl.Locale.prototype)",
        ]
        .map(|receiver| {
            TestAction::assert_native_error(
                format!("Intl.Locale.prototype.getCalendars.call({receiver})"),
                JsNativeErrorKind::Type,
                "`Locale.prototype.getCalendars` can only be called on a `Locale` object",
            )
        }),
    );
}

#[test]
fn get_collations() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run("const de = new Intl.Locale('de-AT');"),
        TestAction::assert("Array.isArray(de.getCollations())"),
        TestAction::assert("de.getCollations() !== de.getCollations()"),
        TestAction::assert("arrayEquals(de.getCollations(), ['emoji', 'eor', 'phonebk'])"),
        TestAction::assert(
            "arrayEquals(new Intl.Locale('zh-TW-u-nu-latn').getCollations(),
                         ['emoji', 'eor', 'pinyin', 'stroke', 'unihan', 'zhuyin'])",
        ),
        TestAction::assert(
            "['und', 'und-Hans', 'und-US-u-nu-latn', 'qga-DE', 'qtz-CN'].every(tag =>
                arrayEquals(new Intl.Locale(tag).getCollations(), ['emoji', 'eor']))",
        ),
    ]);
}

#[test]
fn get_collations_override() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::assert(
            "arrayEquals(new Intl.Locale('en-u-co-phonebk').getCollations(), ['phonebk'])",
        ),
        TestAction::assert(
            "arrayEquals(new Intl.Locale('und-u-co-pinyin').getCollations(), ['pinyin'])",
        ),
        TestAction::run(
            "const locale = new Intl.Locale('zh-u-co-pinyin', { collation: 'stroke' });",
        ),
        TestAction::assert("arrayEquals(locale.getCollations(), ['stroke'])"),
    ]);
}

#[test]
fn get_collations_properties() {
    run_test_actions([
        TestAction::run(
            "const method = Object.getOwnPropertyDescriptor(Intl.Locale.prototype, 'getCollations');",
        ),
        TestAction::assert("method.writable && !method.enumerable && method.configurable"),
        TestAction::assert("method.value.name === 'getCollations'"),
        TestAction::assert("method.value.length === 0"),
        TestAction::assert(
            "['name', 'length'].every(key => {
                const desc = Object.getOwnPropertyDescriptor(method.value, key);
                return !desc.writable && !desc.enumerable && desc.configurable;
            })",
        ),
    ]);
}

#[test]
fn get_collations_invalid_receiver() {
    run_test_actions(
        [
            "undefined",
            "null",
            "true",
            "''",
            "Symbol()",
            "1",
            "{}",
            "Intl.Locale",
            "Intl.Locale.prototype",
        ]
        .map(|receiver| {
            TestAction::assert_native_error(
                format!("Intl.Locale.prototype.getCollations.call({receiver})"),
                JsNativeErrorKind::Type,
                "`Locale.prototype.getCollations` can only be called on a `Locale` object",
            )
        }),
    );
}

#[test]
fn get_hour_cycles() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run("const en = new Intl.Locale('en');"),
        TestAction::assert("Array.isArray(en.getHourCycles())"),
        TestAction::assert("en.getHourCycles() !== en.getHourCycles()"),
        TestAction::assert("arrayEquals(en.getHourCycles(), ['h12'])"),
        TestAction::assert("arrayEquals(new Intl.Locale('en-CA').getHourCycles(), ['h12'])"),
        TestAction::assert("arrayEquals(new Intl.Locale('fr-CA').getHourCycles(), ['h23'])"),
        TestAction::assert("arrayEquals(new Intl.Locale('qaa').getHourCycles(), ['h23'])"),
        TestAction::assert("arrayEquals(new Intl.Locale('en-u-hc-h11').getHourCycles(), ['h11'])"),
        TestAction::run("const locale = new Intl.Locale('en-u-hc-h12', { hourCycle: 'h24' });"),
        TestAction::assert("locale.hourCycle === 'h24'"),
        TestAction::assert("arrayEquals(locale.getHourCycles(), ['h24'])"),
    ]);
}

#[test]
fn get_hour_cycles_region_preference() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run("const cycles = tag => new Intl.Locale(tag).getHourCycles();"),
        TestAction::assert("arrayEquals(cycles('en-US-u-rg-gbzzzz'), ['h23'])"),
        TestAction::assert("arrayEquals(cycles('en-US-u-sd-gbeng'), ['h12'])"),
        TestAction::assert("arrayEquals(cycles('en-u-sd-gbeng'), ['h23'])"),
        TestAction::assert("arrayEquals(cycles('en-u-sd-ukeng'), ['h23'])"),
        TestAction::assert("arrayEquals(cycles('en-US-u-rg-zzzzzz'), ['h12'])"),
        TestAction::assert("arrayEquals(cycles('en-US-u-rg-gbzzzz-foo'), ['h12'])"),
        TestAction::assert("arrayEquals(cycles('hi'), cycles('hi-IN'))"),
        TestAction::assert("arrayEquals(cycles('hi-001'), ['h23'])"),
        TestAction::assert("arrayEquals(cycles('hi-US-u-rg-001zzzz'), ['h23'])"),
    ]);
}

#[test]
fn get_hour_cycles_properties() {
    run_test_actions([
        TestAction::run(
            "const method = Object.getOwnPropertyDescriptor(Intl.Locale.prototype, 'getHourCycles');",
        ),
        TestAction::assert("method.writable && !method.enumerable && method.configurable"),
        TestAction::assert("method.value.name === 'getHourCycles'"),
        TestAction::assert("method.value.length === 0"),
        TestAction::assert(
            "['name', 'length'].every(key => {
                const desc = Object.getOwnPropertyDescriptor(method.value, key);
                return !desc.writable && !desc.enumerable && desc.configurable;
            })",
        ),
    ]);
}

#[test]
fn get_hour_cycles_invalid_receiver() {
    run_test_actions(
        [
            "undefined",
            "null",
            "true",
            "''",
            "Symbol()",
            "1",
            "{}",
            "Intl.Locale",
            "Intl.Locale.prototype",
        ]
        .map(|receiver| {
            TestAction::assert_native_error(
                format!("Intl.Locale.prototype.getHourCycles.call({receiver})"),
                JsNativeErrorKind::Type,
                "`Locale.prototype.getHourCycles` can only be called on a `Locale` object",
            )
        }),
    );
}

#[test]
fn get_time_zones() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run("const en = new Intl.Locale('en');"),
        TestAction::assert("en.getTimeZones() === undefined"),
        TestAction::assert(
            "new Intl.Locale('en-u-rg-uszzzz-tz-usnyc').getTimeZones() === undefined",
        ),
        TestAction::run("const us = new Intl.Locale('en-US'); const zones = us.getTimeZones();"),
        TestAction::assert("Array.isArray(zones) && zones !== us.getTimeZones()"),
        TestAction::assert(
            "zones.includes('America/New_York') && zones.includes('America/Los_Angeles')",
        ),
        TestAction::assert(
            "zones.every((z, i) => typeof z === 'string' && (!i || zones[i - 1] < z))",
        ),
        TestAction::assert("arrayEquals(en.maximize().getTimeZones(), zones)"),
        TestAction::assert(
            "arrayEquals(new Intl.Locale('en-US-u-rg-gbzzzz-tz-jptyo').getTimeZones(), zones)",
        ),
        TestAction::assert(
            "arrayEquals(new Intl.Locale('en-US', { region: 'IN' }).getTimeZones(), ['Asia/Kolkata'])",
        ),
        TestAction::assert("arrayEquals(new Intl.Locale('en-001').getTimeZones(), [])"),
    ]);
}

#[test]
fn get_time_zones_region_exceptions() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::assert(
            "arrayEquals(new Intl.Locale('ar-PS').getTimeZones(), ['Asia/Gaza', 'Asia/Hebron'])",
        ),
        TestAction::assert(
            "arrayEquals(new Intl.Locale('en-GM').getTimeZones(), ['Africa/Banjul'])",
        ),
        TestAction::assert(
            "arrayEquals(new Intl.Locale('fr-GP').getTimeZones(), ['America/Guadeloupe'])",
        ),
    ]);
}

#[test]
fn get_time_zones_properties() {
    run_test_actions([
        TestAction::run(
            "const method = Object.getOwnPropertyDescriptor(Intl.Locale.prototype, 'getTimeZones');",
        ),
        TestAction::assert("method.writable && !method.enumerable && method.configurable"),
        TestAction::assert("method.value.name === 'getTimeZones'"),
        TestAction::assert("method.value.length === 0"),
        TestAction::assert(
            "['name', 'length'].every(key => {
                const desc = Object.getOwnPropertyDescriptor(method.value, key);
                return !desc.writable && !desc.enumerable && desc.configurable;
            })",
        ),
    ]);
}

#[test]
fn get_time_zones_invalid_receiver() {
    run_test_actions(
        [
            "undefined",
            "null",
            "true",
            "''",
            "Symbol()",
            "1",
            "{}",
            "Intl.Locale",
            "Intl.Locale.prototype",
        ]
        .map(|receiver| {
            TestAction::assert_native_error(
                format!("Intl.Locale.prototype.getTimeZones.call({receiver})"),
                JsNativeErrorKind::Type,
                "`Locale.prototype.getTimeZones` can only be called on a `Locale` object",
            )
        }),
    );
}

#[test]
fn canonicalize_calendar_aliases() {
    for (input, canonical) in [
        ("islamicc", "islamic-civil"),
        ("ethiopic-amete-alem", "ethioaa"),
        ("islamicc-extra", "islamicc-extra"),
    ] {
        let expected_tag = js_string!(format!("en-u-ca-{canonical}"));
        run_test_actions([
            TestAction::assert_eq(
                format!("Intl.getCanonicalLocales('en-u-ca-{input}')[0]"),
                expected_tag.clone(),
            ),
            TestAction::run(format!(
                "const locale = new Intl.Locale('en-u-ca-gregory', {{ calendar: '{input}' }});"
            )),
            TestAction::assert_eq("locale.calendar", js_string!(canonical)),
            TestAction::assert_eq("locale.toString()", expected_tag),
        ]);
    }
}
