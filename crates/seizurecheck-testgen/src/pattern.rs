//! The synthetic set of regular-pattern tests, read from its definitions and rendered to frames.
//!
//! The set is `docs/research/data/pattern-synthetic-set.json` in the repository, the one place
//! its tests and their expected verdicts are written down. `docs/research/pattern-prototype.md`
//! defines its format and says what each test shows. No published test video for patterns
//! exists, so every expected verdict is seizurecheck's own, derived in
//! `docs/architecture/pattern-model.md`.

mod format;
mod render;

pub use format::{
    Expected, ExpectedWarning, Motion, Pattern, PatternLayer, PatternTest, Shape, StatedViewing,
    Wave,
};
pub use render::{PatternError, PatternFrames};

/// The set as the repository holds it.
const SYNTHETIC_SET: &str = include_str!("../../../docs/research/data/pattern-synthetic-set.json");

/// The version of the definition format this reader knows.
const SCHEMA: u32 = 1;

/// The tests of a pattern set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternSet {
    tests: Vec<PatternTest>,
}

impl PatternSet {
    /// The synthetic set of the pattern model.
    ///
    /// # Errors
    ///
    /// [`PatternError`] when the set in the repository does not read, which a test of this crate
    /// rules out.
    pub fn synthetic() -> Result<Self, PatternError> {
        Self::parse(SYNTHETIC_SET)
    }

    /// Reads a set from its JSON text.
    ///
    /// # Errors
    ///
    /// [`PatternError`] when the text is not a set of the known format, or two tests share an id.
    pub fn parse(text: &str) -> Result<Self, PatternError> {
        let file: format::SetFile = serde_json::from_str(text)
            .map_err(|error| PatternError::new("the set", &error.to_string()))?;
        if file.schema != SCHEMA {
            return Err(PatternError::new(
                "the set",
                &format!("format version {} is not {SCHEMA}", file.schema),
            ));
        }
        for (index, test) in file.tests.iter().enumerate() {
            if file.tests[..index].iter().any(|other| other.id == test.id) {
                return Err(PatternError::new(&test.id, "the id is used twice"));
            }
        }
        Ok(Self { tests: file.tests })
    }

    /// The tests in the order of the file.
    #[must_use]
    pub fn tests(&self) -> &[PatternTest] {
        &self.tests
    }

    /// The test with this id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&PatternTest> {
        self.tests.iter().find(|test| test.id == id)
    }
}
