//! Why a run gives no verdict. Every path that can't finish the check ends in a [`NoVerdict`],
//! and a [`NoVerdict`] always ends the run with exit code 2.

use std::fmt;
use std::path::Path;

/// The exit code of a run in which every selected rule set passes.
pub const EXIT_PASS: u8 = 0;

/// The exit code of a run in which at least one selected rule set fails.
pub const EXIT_FAIL: u8 = 1;

/// The exit code of a run without a verdict. A pass exits with 0 and a fail with 1, so a run that
/// could not finish its check must be neither, or a script would read it as a verdict.
pub const EXIT_NO_VERDICT: u8 = 2;

/// Why there is no verdict, in words for standard error.
#[derive(Debug)]
pub struct NoVerdict {
    message: String,
}

impl NoVerdict {
    /// The file `path` could not be checked in full because of `reason`.
    pub fn file(path: &Path, reason: impl fmt::Display) -> Self {
        Self {
            message: format!("{}: {reason}. There is no verdict.", path.display()),
        }
    }

    /// The file `path` has fewer than two frames.
    pub fn still(path: &Path) -> Self {
        Self {
            message: format!(
                "{}: the file holds one picture, and a still image gets no verdict: a flash \
                 needs pictures that change.",
                path.display()
            ),
        }
    }

    /// The run failed for `reason`, which is about no single file.
    pub fn run(reason: impl fmt::Display) -> Self {
        Self {
            message: format!("{reason}. There is no verdict, and no report was written."),
        }
    }
}

impl fmt::Display for NoVerdict {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "seizurecheck: {}", self.message)
    }
}
