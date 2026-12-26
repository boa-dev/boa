//! Module to read the list of test suites from disk.

use std::{
    collections::HashMap,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

use cow_utils::CowUtils;
use rustc_hash::{FxBuildHasher, FxHashMap};
use serde::Deserialize;

use crate::{Error, Harness, HarnessFile, IgnoreList, Locale, Phase, Result, Test, TestSuite};

/// Representation of the YAML metadata in Test262 tests.
#[derive(Debug, Clone, Deserialize)]
pub struct MetaData {
    /// Description of the test.
    pub description: Box<str>,
    /// ECMAScript specification identifier.
    pub esid: Option<Box<str>>,
    /// ECMAScript 5 specification identifier.
    pub es5id: Option<Box<str>>,
    /// ECMAScript 6 specification identifier.
    pub es6id: Option<Box<str>>,
    /// Additional test information.
    #[serde(default)]
    pub info: Box<str>,
    /// Features required by this test.
    #[serde(default)]
    pub features: Box<[Box<str>]>,
    /// Additional harness scripts.
    #[serde(default)]
    pub includes: Box<[Box<str>]>,
    /// Execution flags.
    #[serde(default)]
    pub flags: Box<[TestFlag]>,
    /// Expected failure, if any.
    #[serde(default)]
    pub negative: Option<Negative>,
    /// Locales required by the test.
    #[serde(default)]
    pub locale: Locale,
}

/// Negative test information structure.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Negative {
    /// Phase in which the error is expected.
    pub phase: Phase,
    /// Expected JavaScript error.
    #[serde(rename = "type")]
    pub error_type: ErrorType,
}

/// All possible error types
#[derive(Debug, Copy, Clone, Deserialize, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)] // Better than appending `rename` to all variants
pub enum ErrorType {
    /// The `Test262Error` exception.
    Test262Error,
    /// The `SyntaxError` exception.
    SyntaxError,
    /// The `ReferenceError` exception.
    ReferenceError,
    /// The `RangeError` exception.
    RangeError,
    /// The `TypeError` exception.
    TypeError,
    /// The `EvalError` exception.
    EvalError,
}

impl ErrorType {
    /// JavaScript name of the error.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Test262Error => "Test262Error",
            Self::SyntaxError => "SyntaxError",
            Self::ReferenceError => "ReferenceError",
            Self::RangeError => "RangeError",
            Self::TypeError => "TypeError",
            Self::EvalError => "EvalError",
        }
    }
}

/// Individual test flag.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TestFlag {
    /// Run only in strict mode.
    OnlyStrict,
    /// Run in non-strict mode.
    NoStrict,
    /// Parse as a module.
    Module,
    /// Run without the default harness.
    Raw,
    /// Wait for asynchronous completion.
    Async,
    /// Generated from a template.
    Generated,
    /// Requires a non-blocking agent.
    #[serde(rename = "CanBlockIsFalse")]
    CanBlockIsFalse,
    /// Requires an agent that can block.
    #[serde(rename = "CanBlockIsTrue")]
    CanBlockIsTrue,
    /// Results may vary between runs.
    #[serde(rename = "non-deterministic")]
    NonDeterministic,
}

/// Reads the Test262 defined bindings.
///
/// # Errors
/// Returns an error if the harness cannot be read or required scripts are missing.
pub fn read_harness(test262_path: &Path) -> Result<Harness> {
    let mut includes: HashMap<Box<str>, HarnessFile, FxBuildHasher> = FxHashMap::default();

    let harness_path = &test262_path.join("harness");

    read_harness_dir(harness_path, harness_path, &mut includes)?;

    let assert = includes.remove("assert.js").ok_or(Error::MissingHarness(
        "failed to load harness file `assert.js`",
    ))?;
    let sta = includes.remove("sta.js").ok_or(Error::MissingHarness(
        "failed to load harness file `sta.js`",
    ))?;
    let doneprint_handle = includes
        .remove("doneprintHandle.js")
        .ok_or(Error::MissingHarness(
            "failed to load harness file `donePrintHandle.js`",
        ))?;

    Ok(Harness {
        assert,
        sta,
        doneprint_handle,
        includes,
    })
}

fn read_harness_dir(
    harness_root: &Path,
    directory_name: &Path,
    includes: &mut HashMap<Box<str>, HarnessFile, FxBuildHasher>,
) -> Result<()> {
    for entry in fs::read_dir(directory_name)
        .map_err(|err| Error::from(err).context("error reading the harness directory"))?
    {
        let entry = entry?;
        let entry_path = entry.path();

        if entry.file_type()?.is_dir() {
            read_harness_dir(harness_root, &entry_path, includes)?;
            continue;
        }

        let key = entry_path
            .strip_prefix(harness_root)
            .map_err(|_| Error::InvalidPath("invalid harness file path"))?;

        includes.insert(key.to_string_lossy().into(), read_harness_file(entry_path)?);
    }

    Ok(())
}

fn read_harness_file(path: PathBuf) -> Result<HarnessFile> {
    let content = fs::read_to_string(path.as_path()).map_err(|err| {
        Error::from(err).context(format!(
            "error reading the harness file `{}`",
            path.display()
        ))
    })?;

    Ok(HarnessFile {
        content: content.into_boxed_str(),
        path: path.into_boxed_path(),
    })
}

/// Reads a test suite in the given path.
///
/// Set `ignore_suite` to mark every test in this directory and its children as ignored.
///
/// # Errors
/// Returns an error if a directory or test cannot be read or parsed.
pub fn read_suite(
    path: &Path,
    ignored: &dyn IgnoreList,
    mut ignore_suite: bool,
) -> Result<TestSuite> {
    let name = path
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or(Error::InvalidPath("invalid path for test suite"))?;

    ignore_suite |= ignored.contains_test(path);

    let mut suites = Vec::new();
    let mut tests = Vec::new();

    // TODO: iterate in parallel
    for entry in path
        .read_dir()
        .map_err(|err| Error::from(err).context("could not retrieve entry"))?
    {
        let entry = entry?;
        let filetype = entry
            .file_type()
            .map_err(|err| Error::from(err).context("could not retrieve file type"))?;

        if filetype.is_dir() {
            suites.push(
                read_suite(entry.path().as_path(), ignored, ignore_suite).map_err(|err| {
                    err.context(format!(
                        "error reading sub-suite {}",
                        entry.path().display()
                    ))
                })?,
            );
            continue;
        }

        let path = entry.path();

        if path.extension() != Some(OsStr::new("js")) {
            // Ignore files that aren't executable.
            continue;
        }

        if path
            .file_stem()
            .is_some_and(|stem| stem.as_encoded_bytes().ends_with(b"FIXTURE"))
        {
            // Ignore files that are fixtures.
            continue;
        }

        let mut test = read_test(&path)
            .map_err(|err| err.context(format!("error reading test {}", path.display())))?;

        if ignore_suite
            || ignored.contains_any_flag(test.flags)
            || ignored.contains_test(&test.path)
            || test
                .features
                .iter()
                .any(|feat| ignored.contains_feature(feat))
        {
            test.set_ignored();
        }
        tests.push(test);
    }

    Ok(TestSuite {
        name: name.into(),
        path: Box::from(path),
        suites: suites.into_boxed_slice(),
        tests: tests.into_boxed_slice(),
    })
}

/// Reads information about a given test case.
///
/// # Errors
/// Returns an error for invalid paths, unreadable files, malformed metadata or unknown features.
pub fn read_test(path: &Path) -> Result<Test> {
    let name = path
        .file_stem()
        .and_then(OsStr::to_str)
        .ok_or(Error::InvalidPath("invalid path for test"))?;

    let metadata = read_metadata(path)?;

    Test::new(name, path, metadata)
}

/// Reads the metadata from the input test code.
fn read_metadata(test: &Path) -> Result<MetaData> {
    let code = fs::read_to_string(test)?;

    parse_metadata(&code)
}

fn parse_metadata(code: &str) -> Result<MetaData> {
    let (_, metadata) = code.split_once("/*---").ok_or(Error::InvalidMetadata)?;
    let (metadata, _) = metadata.split_once("---*/").ok_or(Error::InvalidMetadata)?;
    let metadata = metadata.cow_replace('\r', "\n");

    serde_yaml::from_str(&metadata).map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Outcome, SpecEdition, TestFlags};

    #[test]
    fn parses_negative_test() -> Result<()> {
        let metadata = parse_metadata(
            "/*---
description: Invalid BigInt syntax
flags: [module]
features: [BigInt]
includes: [compareArray.js]
negative:
  phase: parse
  type: SyntaxError
---*/",
        )?;
        let test = Test::new("example", Path::new("example.js"), metadata)?;
        assert!(test.flags.contains(TestFlags::MODULE));
        assert!(test.features.contains("BigInt"));
        assert!(test.includes.contains("compareArray.js"));
        assert_eq!(test.edition, SpecEdition::ES11);
        assert!(matches!(
            test.expected_outcome,
            Outcome::Negative {
                phase: Phase::Parse,
                error_type: ErrorType::SyntaxError
            }
        ));
        Ok(())
    }
}
