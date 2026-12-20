//! Why a run gives no verdict. Every path that can't finish the check ends in a [`NoVerdict`],
//! and a [`NoVerdict`] always ends the run with exit code 2.

use std::fmt;
use std::path::Path;

use crate::terminal;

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
        let mut message = format!("{}: {reason}", path.display());
        if !message.ends_with('.') {
            message.push('.');
        }
        message.push_str(" There is no verdict.");
        Self { message }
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

    /// The run ended for `reason` before the file to check was read.
    pub fn before_checking(reason: impl fmt::Display) -> Self {
        Self {
            message: format!("{reason}. Nothing was checked. There is no verdict."),
        }
    }
}

impl fmt::Display for NoVerdict {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The message names the file and may quote FFmpeg, and both can hold control characters.
        write!(formatter, "seizurecheck: {}", terminal::line(&self.message))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::NoVerdict;

    #[test]
    fn a_decoder_message_that_ends_with_a_period_keeps_just_one() {
        assert_eq!(
            NoVerdict::file(Path::new("clip.nut"), "nut: read_timestamp failed.").to_string(),
            "seizurecheck: clip.nut: nut: read_timestamp failed. There is no verdict."
        );
    }

    #[test]
    fn a_reason_and_a_file_name_with_control_characters_print_as_escapes() {
        let path = Path::new("dir\u{1b}[2K/a\nb.mp4");
        let reason = "Error reading frame \u{1b}]0;title\u{7}\r\u{9b}8m, skipped";

        assert_eq!(
            NoVerdict::file(path, reason).to_string(),
            "seizurecheck: dir\\u{1b}[2K/a\\nb.mp4: Error reading frame \\u{1b}]0;title\\u{7}\\r\
             \\u{9b}8m, skipped. There is no verdict."
        );
        assert_eq!(
            NoVerdict::still(path).to_string(),
            "seizurecheck: dir\\u{1b}[2K/a\\nb.mp4: the file holds one picture, and a still image \
             gets no verdict: a flash needs pictures that change."
        );
        assert_eq!(
            NoVerdict::run(reason).to_string(),
            "seizurecheck: Error reading frame \\u{1b}]0;title\\u{7}\\r\\u{9b}8m, skipped. There is \
             no verdict, and no report was written."
        );
        assert_eq!(
            NoVerdict::before_checking(format!(
                "--json {}: the directory is missing",
                path.display()
            ))
            .to_string(),
            "seizurecheck: --json dir\\u{1b}[2K/a\\nb.mp4: the directory is missing. Nothing was \
             checked. There is no verdict."
        );
    }
}
