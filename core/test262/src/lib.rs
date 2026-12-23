//! Parser for the ECMAScript Test262 conformance suite.
//!
//! Read individual tests, nested suites and harness scripts from a local checkout.
//! Pass `&()` to keep every test enabled.
//!
//! ```no_run
//! use std::path::Path;
//!
//! let suite = test262::read_suite(Path::new("test262/test/language"), &(), false)?;
//! println!("{} sub-suites", suite.suites.len());
//! # Ok::<(), test262::Error>(())
//! ```

use std::path::Path;

use bitflags::bitflags;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{
    Deserialize, Deserializer,
    de::{Unexpected, Visitor},
};

mod edition;
mod read;

pub use edition::SpecEdition;
pub use read::{ErrorType, MetaData, Negative, TestFlag, read_harness, read_suite, read_test};

/// Result of reading Test262 files.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors encountered while reading a Test262 checkout.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A filesystem operation failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// A required harness file is missing.
    #[error("{0}")]
    MissingHarness(&'static str),
    /// A file or directory name is invalid.
    #[error("{0}")]
    InvalidPath(&'static str),
    /// The metadata delimiters are missing.
    #[error("invalid test metadata")]
    InvalidMetadata,
    /// The metadata could not be deserialized.
    #[error(transparent)]
    Yaml(#[from] serde_yaml::Error),
    /// Features with no known edition.
    #[error("test metadata contained unknown features: {0:?}")]
    UnknownFeatures(Vec<String>),
    /// The operation that failed and its underlying error.
    #[error("{0}")]
    Context(String, #[source] Box<Self>),
}

impl Error {
    fn context(self, message: impl Into<String>) -> Self {
        Self::Context(message.into(), Box::new(self))
    }
}

/// Rules for marking tests as ignored while loading a suite.
pub trait IgnoreList {
    /// Whether to ignore a test or suite path.
    fn contains_test(&self, path: &Path) -> bool;
    /// Whether to ignore tests requiring this feature.
    fn contains_feature(&self, feature: &str) -> bool;
    /// Whether to ignore tests with any of these flags.
    fn contains_any_flag(&self, flags: TestFlags) -> bool;
}

impl IgnoreList for () {
    fn contains_test(&self, _: &Path) -> bool {
        false
    }
    fn contains_feature(&self, _: &str) -> bool {
        false
    }
    fn contains_any_flag(&self, _: TestFlags) -> bool {
        false
    }
}

/// All the harness include files.
#[derive(Debug, Clone)]
pub struct Harness {
    /// Assertion helpers from `assert.js`.
    pub assert: HarnessFile,
    /// Standard helpers from `sta.js`.
    pub sta: HarnessFile,
    /// Completion handler for asynchronous tests.
    pub doneprint_handle: HarnessFile,
    /// Additional harness scripts.
    pub includes: FxHashMap<Box<str>, HarnessFile>,
}

/// Source and location of a harness script.
#[derive(Debug, Clone)]
pub struct HarnessFile {
    /// JavaScript source text.
    pub content: Box<str>,
    /// Location on disk.
    pub path: Box<Path>,
}

/// Represents a test suite.
#[derive(Debug, Clone)]
pub struct TestSuite {
    /// Directory name.
    pub name: Box<str>,
    /// Location on disk.
    pub path: Box<Path>,
    /// Immediate child suites.
    pub suites: Box<[TestSuite]>,
    /// Tests directly in this directory.
    pub tests: Box<[Test]>,
}

/// Represents a test.
#[derive(Debug, Clone)]
pub struct Test {
    /// Name without the file extension.
    pub name: Box<str>,
    /// Location on disk.
    pub path: Box<Path>,
    /// Description of the test.
    pub description: Box<str>,
    /// ECMAScript specification identifier.
    pub esid: Option<Box<str>>,
    /// Minimum ECMAScript edition required.
    pub edition: SpecEdition,
    /// Execution flags.
    pub flags: TestFlags,
    /// Additional test information.
    pub information: Box<str>,
    /// Expected result of execution.
    pub expected_outcome: Outcome,
    /// Features required by this test.
    pub features: FxHashSet<Box<str>>,
    /// Additional harness scripts.
    pub includes: FxHashSet<Box<str>>,
    /// Locales required by the test.
    pub locale: Locale,
    /// Whether this test should be skipped.
    pub ignored: bool,
}

impl Test {
    /// Creates a new test.
    ///
    /// # Errors
    /// Returns an error if the metadata contains unknown features.
    pub fn new<N, C>(name: N, path: C, metadata: MetaData) -> Result<Self>
    where
        N: Into<Box<str>>,
        C: Into<Box<Path>>,
    {
        let edition = SpecEdition::from_test_metadata(&metadata).map_err(|feats| {
            Error::UnknownFeatures(feats.into_iter().map(String::from).collect())
        })?;

        Ok(Self {
            edition,
            name: name.into(),
            description: metadata.description,
            esid: metadata.esid,
            flags: metadata.flags.into(),
            information: metadata.info,
            features: metadata.features.into_vec().into_iter().collect(),
            expected_outcome: Outcome::from(metadata.negative),
            includes: metadata.includes.into_vec().into_iter().collect(),
            locale: metadata.locale,
            path: path.into(),
            ignored: false,
        })
    }

    /// Sets the test as ignored.
    #[inline]
    pub fn set_ignored(&mut self) {
        self.ignored = true;
    }

    /// Checks if this is a module test.
    #[inline]
    #[must_use]
    pub const fn is_module(&self) -> bool {
        self.flags.contains(TestFlags::MODULE)
    }
}

/// An outcome for a test.
#[derive(Debug, Default, Clone, Copy)]
pub enum Outcome {
    /// The test should succeed.
    #[default]
    Positive,
    /// The test should throw an error.
    Negative {
        /// Phase in which the error is expected.
        phase: Phase,
        /// Expected JavaScript error.
        error_type: ErrorType,
    },
}

impl From<Option<Negative>> for Outcome {
    fn from(neg: Option<Negative>) -> Self {
        neg.map_or_default(|neg| Self::Negative {
            phase: neg.phase,
            error_type: neg.error_type,
        })
    }
}

bitflags! {
    /// Execution modes and properties of a test.
    #[derive(Debug, Clone, Copy)]
    pub struct TestFlags: u16 {
        /// Run in strict mode.
        const STRICT = 0b0_0000_0001;
        /// Run in non-strict mode.
        const NO_STRICT = 0b0_0000_0010;
        /// Parse as a module.
        const MODULE = 0b0_0000_0100;
        /// Run without the default harness.
        const RAW = 0b0_0000_1000;
        /// Wait for asynchronous completion.
        const ASYNC = 0b0_0001_0000;
        /// Generated from a template.
        const GENERATED = 0b0_0010_0000;
        /// Requires a non-blocking agent.
        const CAN_BLOCK_IS_FALSE = 0b0_0100_0000;
        /// Requires an agent that can block.
        const CAN_BLOCK_IS_TRUE = 0b0_1000_0000;
        /// Results may vary between runs.
        const NON_DETERMINISTIC = 0b1_0000_0000;
    }
}

impl Default for TestFlags {
    fn default() -> Self {
        Self::STRICT | Self::NO_STRICT
    }
}

impl From<TestFlag> for TestFlags {
    fn from(flag: TestFlag) -> Self {
        match flag {
            TestFlag::OnlyStrict => Self::STRICT,
            TestFlag::NoStrict => Self::NO_STRICT,
            TestFlag::Module => Self::MODULE,
            TestFlag::Raw => Self::RAW,
            TestFlag::Async => Self::ASYNC,
            TestFlag::Generated => Self::GENERATED,
            TestFlag::CanBlockIsFalse => Self::CAN_BLOCK_IS_FALSE,
            TestFlag::CanBlockIsTrue => Self::CAN_BLOCK_IS_TRUE,
            TestFlag::NonDeterministic => Self::NON_DETERMINISTIC,
        }
    }
}

impl<T> From<T> for TestFlags
where
    T: AsRef<[TestFlag]>,
{
    fn from(flags: T) -> Self {
        let flags = flags.as_ref();
        if flags.is_empty() {
            Self::default()
        } else {
            let mut result = Self::empty();
            for flag in flags {
                result |= Self::from(*flag);
            }

            if !result.intersects(Self::default()) {
                result |= Self::default();
            }

            result
        }
    }
}

impl<'de> Deserialize<'de> for TestFlags {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct FlagsVisitor;

        impl<'de> Visitor<'de> for FlagsVisitor {
            type Value = TestFlags;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(formatter, "a sequence of flags")
            }

            fn visit_seq<A>(self, mut seq: A) -> std::result::Result<Self::Value, A::Error>
            where
                A: serde::de::SeqAccess<'de>,
            {
                let mut flags = TestFlags::empty();
                while let Some(elem) = seq.next_element::<TestFlag>()? {
                    flags |= elem.into();
                }
                Ok(flags)
            }
        }

        struct RawFlagsVisitor;

        impl Visitor<'_> for RawFlagsVisitor {
            type Value = TestFlags;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(formatter, "a flags number")
            }

            fn visit_u16<E>(self, v: u16) -> std::result::Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                TestFlags::from_bits(v).ok_or_else(|| {
                    E::invalid_value(Unexpected::Unsigned(v.into()), &"a valid flag number")
                })
            }
        }

        if deserializer.is_human_readable() {
            deserializer.deserialize_seq(FlagsVisitor)
        } else {
            deserializer.deserialize_u16(RawFlagsVisitor)
        }
    }
}

/// Phase for an error.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// Parsing the source.
    Parse,
    /// Resolving module dependencies.
    Resolution,
    /// Executing the test.
    Runtime,
}

/// Locale information structure.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(transparent)]
pub struct Locale {
    /// Locales required by the test.
    pub locale: Box<[Box<str>]>,
}
