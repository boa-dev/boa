#![allow(missing_docs, rustdoc::missing_crate_level_docs)]

use std::path::Path;
use std::{error::Error, fs::File};

use icu_experimental::dimension::provider::currency::{
    essentials::CurrencyEssentialsV1, extended::CurrencyExtendedDataV1,
    patterns::CurrencyPatternsDataV1, symbols::CurrencySymbolsV1,
};
use icu_provider_export::blob_exporter::BlobExporter;
use icu_provider_export::prelude::*;
use icu_provider_source::{CoverageLevel, SourceDataProvider};

/// Path to the directory where the exported data lives.
const EXPORT_PATH: &str = "core/icu_provider/data";

/// List of services used by `Intl` components.
///
/// This must be kept in sync with the list of implemented services for `Intl`.
const SERVICES: &[(&str, &[DataMarkerInfo])] = &[
    ("icu_casemap", icu_casemap::provider::MARKERS),
    ("icu_collator", icu_collator::provider::MARKERS),
    ("icu_datetime", icu_datetime::provider::MARKERS),
    ("icu_time", icu_time::provider::MARKERS),
    ("icu_decimal", icu_decimal::provider::MARKERS),
    ("icu_list", icu_list::provider::MARKERS),
    ("icu_locale", icu_locale::provider::MARKERS),
    ("icu_normalizer", icu_normalizer::provider::MARKERS),
    ("icu_plurals", icu_plurals::provider::MARKERS),
    ("icu_segmenter", icu_segmenter::provider::MARKERS),
    ("icu_calendar", icu_calendar::provider::MARKERS),
    (
        "icu_locale_fallback",
        icu_locale_fallback::provider::MARKERS,
    ),
];

fn export_for_service(
    service: &str,
    markers: &[DataMarkerInfo],
    provider: &SourceDataProvider,
    driver: ExportDriver,
) -> Result<(), Box<dyn Error>> {
    log::info!("Generating ICU4X data for service `{service}` with markers: {markers:#?}");

    let export_path = Path::new(EXPORT_PATH);
    let export_file = export_path.join(format!("{service}.postcard"));

    driver.with_markers(markers.iter().copied()).export(
        provider,
        BlobExporter::new_with_sink(Box::new(File::create(export_file)?)),
    )?;

    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    simple_logger::SimpleLogger::new()
        .env()
        .with_level(log::LevelFilter::Info)
        .init()?;

    // Removal will throw an error if the directory doesn't exist, hence
    // why we can ignore the error.
    let _unused = std::fs::remove_dir_all(EXPORT_PATH);
    std::fs::create_dir_all(EXPORT_PATH)?;

    let provider = &SourceDataProvider::new();
    let locales = provider
        .locales_for_coverage_levels([CoverageLevel::Modern])?
        .into_iter()
        .map(DataLocaleFamily::with_descendants)
        .chain([
            // test262 assumes the en-US locale does not fallback.
            // Required by https://github.com/tc39/test262/blob/a073f479f80b336256b7fc4e04700c827293e2fe/test/intl402/ListFormat/prototype/resolvedOptions/type.js
            DataLocaleFamily::single(locale!("en-US").into()),
            // test262 uses the Manx locale.
            // Required by https://github.com/tc39/test262/blob/a073f479f80b336256b7fc4e04700c827293e2fe/test/intl402/PluralRules/prototype/resolvedOptions/plural-categories-order.js
            DataLocaleFamily::with_descendants(locale!("gv").into()),
        ])
        .collect::<Vec<_>>();

    let fallbacker = LocaleFallbacker::try_new_unstable(provider)?;
    // NumberFormat resolves its locale using DecimalSymbolsV1, so currency data
    // can rely on runtime fallback for otherwise identical regional variants.
    export_for_service(
        "icu_currency",
        &[
            CurrencyEssentialsV1::INFO,
            CurrencySymbolsV1::INFO,
            CurrencyPatternsDataV1::INFO,
            CurrencyExtendedDataV1::INFO,
        ],
        provider,
        ExportDriver::new(
            locales.iter().cloned(),
            DeduplicationStrategy::Maximal.into(),
            fallbacker.clone(),
        ),
    )?;

    let driver = ExportDriver::new(locales, DeduplicationStrategy::None.into(), fallbacker)
        .with_additional_collations([String::from("search*")])
        .with_recommended_segmenter_models();

    for (service, keys) in SERVICES {
        export_for_service(service, keys, provider, driver.clone())?;
    }

    Ok(())
}
