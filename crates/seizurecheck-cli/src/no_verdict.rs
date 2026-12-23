//! Why a run gives no verdict. Every path that can't finish the check ends in a [`NoVerdict`],
//! and it ends the run with one of two exit codes: the file is refused, or the run could not
//! finish and says nothing about the file. Why:
//! `docs/adr/0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md`.

use std::fmt;
use std::path::Path;

use seizurecheck_core::analysis::AnalysisError;
use seizurecheck_decode::{DecodeError, PresentationDecodeError};

use crate::terminal;

/// The exit code of a run in which every selected rule set passes.
pub const EXIT_PASS: u8 = 0;

/// The exit code of a run in which at least one selected rule set fails.
pub const EXIT_FAIL: u8 = 1;

/// The exit code of a run that refuses the file: what is in it can't be analysed in full, so
/// the same check gives the same answer on every machine and somebody has to supply another file.
pub const EXIT_REFUSED: u8 = 2;

/// The exit code of a run that could not finish for a reason outside the file's content, such as
/// a mistake in the arguments or a report that can't be written. The file may well be fine.
pub const EXIT_UNFINISHED: u8 = 3;

/// Whose fault it is that there is no verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cause {
    /// The file's content.
    Refused,
    /// Anything else.
    Unfinished,
}

/// Why there is no verdict, in words for standard error.
#[derive(Debug)]
pub struct NoVerdict {
    cause: Cause,
    message: String,
}

impl NoVerdict {
    /// The file `path` is refused: `reason` is about its content.
    pub fn refused(path: &Path, reason: impl fmt::Display) -> Self {
        Self::about(path, Cause::Refused, reason)
    }

    /// The run could not finish checking the file `path`, for a `reason` that is not its content.
    pub fn unfinished(path: &Path, reason: impl fmt::Display) -> Self {
        Self::about(path, Cause::Unfinished, reason)
    }

    /// The analysis of the file `path` ended with `error`. An error the core adds later counts as
    /// an unfinished run until it is listed here, so it never blames a file by accident.
    pub fn analysis(path: &Path, error: AnalysisError) -> Self {
        let cause = match error {
            AnalysisError::Format(_)
            | AnalysisError::HlgWithCinemaWhite
            | AnalysisError::TooManyPixels
            | AnalysisError::FormatChanged { .. }
            | AnalysisError::TimeBaseChanged { .. }
            | AnalysisError::TimestampNotIncreasing { .. }
            | AnalysisError::TooManyFrames
            | AnalysisError::NoFrames => Cause::Refused,
            _ => Cause::Unfinished,
        };
        Self::about(path, cause, error)
    }

    /// Decoding the file `path` ended with `error`. As with [`Self::analysis`], an error the
    /// decoder adds later counts as an unfinished run until it is listed here.
    pub fn decoding(path: &Path, error: &PresentationDecodeError) -> Self {
        let cause = match error {
            PresentationDecodeError::Decode(
                DecodeError::Open { .. }
                | DecodeError::OpenStep { .. }
                | DecodeError::NoVideoStream { .. }
                | DecodeError::UnsupportedCodec { .. }
                | DecodeError::UnsupportedPixelFormat { .. }
                | DecodeError::UnsupportedColour { .. }
                | DecodeError::UnsupportedConstantLuminanceTransfer { .. }
                | DecodeError::Damaged { .. }
                | DecodeError::NotRead { .. }
                | DecodeError::Changed { .. }
                | DecodeError::Timestamp { .. }
                | DecodeError::NoFrameRate
                | DecodeError::Frame { .. },
            )
            | PresentationDecodeError::UnprovedSource(_) => Cause::Refused,
            _ => Cause::Unfinished,
        };
        Self::about(path, cause, error)
    }

    fn about(path: &Path, cause: Cause, reason: impl fmt::Display) -> Self {
        let mut message = format!("{}: {reason}", path.display());
        if !message.ends_with('.') {
            message.push('.');
        }
        message.push_str(" There is no verdict.");
        Self { cause, message }
    }

    /// The file `path` has fewer than two frames.
    pub fn still(path: &Path) -> Self {
        Self {
            cause: Cause::Refused,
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
            cause: Cause::Unfinished,
            message: format!("{reason}. There is no verdict, and no report was written."),
        }
    }

    /// The run ended for `reason` before the file to check was read.
    pub fn before_checking(reason: impl fmt::Display) -> Self {
        Self {
            cause: Cause::Unfinished,
            message: format!("{reason}. Nothing was checked. There is no verdict."),
        }
    }

    /// Whether the run refuses the file for its content.
    pub fn refuses_the_file(&self) -> bool {
        self.cause == Cause::Refused
    }

    /// The exit code the run ends with.
    pub fn exit_code(&self) -> u8 {
        match self.cause {
            Cause::Refused => EXIT_REFUSED,
            Cause::Unfinished => EXIT_UNFINISHED,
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

    use seizurecheck_core::analysis::AnalysisError;
    use seizurecheck_decode::{DecodeError, Position, PresentationDecodeError};

    use super::{EXIT_REFUSED, EXIT_UNFINISHED, NoVerdict};

    #[test]
    fn an_analysis_blames_the_file_only_for_its_content() {
        let path = Path::new("clip.mp4");
        for (error, code) in [
            (AnalysisError::HlgWithCinemaWhite, EXIT_REFUSED),
            (AnalysisError::TooManyPixels, EXIT_REFUSED),
            (AnalysisError::FormatChanged { frame: 3 }, EXIT_REFUSED),
            (AnalysisError::NoFrameInTheTimeRange, EXIT_UNFINISHED),
            (AnalysisError::ThreadsNotStarted, EXIT_UNFINISHED),
        ] {
            assert_eq!(
                NoVerdict::analysis(path, error).exit_code(),
                code,
                "{error}"
            );
        }
    }

    #[test]
    fn a_decoder_blames_the_file_only_for_its_content() {
        let path = Path::new("clip.mp4");
        let position = Position {
            frame: 3,
            byte: None,
        };
        let message = || "reading the file failed: Input/output error".to_owned();
        for (error, code) in [
            (
                PresentationDecodeError::Decode(DecodeError::Damaged {
                    position,
                    message: message(),
                }),
                EXIT_REFUSED,
            ),
            (
                PresentationDecodeError::Decode(DecodeError::NoFrameRate),
                EXIT_REFUSED,
            ),
            (
                PresentationDecodeError::Decode(DecodeError::Interrupted { message: message() }),
                EXIT_UNFINISHED,
            ),
            (
                PresentationDecodeError::AlreadyReadSource { picture: 3 },
                EXIT_UNFINISHED,
            ),
        ] {
            assert_eq!(
                NoVerdict::decoding(path, &error).exit_code(),
                code,
                "{error}"
            );
        }
    }

    #[test]
    fn a_decoder_message_that_ends_with_a_period_keeps_just_one() {
        assert_eq!(
            NoVerdict::refused(Path::new("clip.nut"), "nut: read_timestamp failed.").to_string(),
            "seizurecheck: clip.nut: nut: read_timestamp failed. There is no verdict."
        );
    }

    #[test]
    fn a_reason_and_a_file_name_with_control_characters_print_as_escapes() {
        let path = Path::new("dir\u{1b}[2K/a\nb.mp4");
        let reason = "Error reading frame \u{1b}]0;title\u{7}\r\u{9b}8m, skipped";

        assert_eq!(
            NoVerdict::refused(path, reason).to_string(),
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
