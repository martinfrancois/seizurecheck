//! Why a run gives no verdict. Every path that can't finish the check ends in a [`NoVerdict`],
//! and it ends the run with one of two exit codes: the file is refused, or the run could not
//! finish and says nothing about the file. Why:
//! `docs/adr/0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md`.

use std::error::Error;
use std::fmt;
use std::path::Path;

use seizurecheck_core::analysis::AnalysisError;
use seizurecheck_decode::PresentationDecodeError;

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

impl Cause {
    fn of(is_about_the_content: bool) -> Self {
        if is_about_the_content {
            Self::Refused
        } else {
            Self::Unfinished
        }
    }
}

/// Why there is no verdict, in words for a person, and whether the file is to blame.
#[derive(Debug)]
pub struct NoVerdict {
    cause: Cause,
    message: String,
}

/// `error` and each cause under it, outermost first, as "what failed: why: why". An error whose
/// [`Error::source`] gives the cause leaves it out of its own message, so a caller that prints only
/// the message loses it: `docs/adr/0581-an-error-leaves-its-cause-to-source.md`.
pub fn with_causes(error: &dyn Error) -> String {
    let mut words = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        words.push_str(": ");
        words.push_str(&error.to_string());
        cause = error.source();
    }
    words
}

impl NoVerdict {
    /// The file `path` is refused: `reason`, an error or words of the command's own, is about its
    /// content.
    pub(crate) fn refused<'a>(path: &Path, reason: impl Into<Box<dyn Error + 'a>>) -> Self {
        Self::about(path, Cause::Refused, &*reason.into())
    }

    /// The run could not finish checking the file `path`, for a `reason` that is not its content.
    pub(crate) fn unfinished<'a>(path: &Path, reason: impl Into<Box<dyn Error + 'a>>) -> Self {
        Self::about(path, Cause::Unfinished, &*reason.into())
    }

    /// The analysis of the file `path` ended with `error`.
    pub(crate) fn analysis(path: &Path, error: &AnalysisError) -> Self {
        Self::about(path, Cause::of(error.is_about_the_content()), error)
    }

    /// Decoding the file `path` ended with `error`.
    pub(crate) fn decoding(path: &Path, error: &PresentationDecodeError) -> Self {
        let is_about_the_content = match error {
            PresentationDecodeError::Decode(error) => error.is_about_the_content(),
            PresentationDecodeError::UnprovedSource(_)
            | PresentationDecodeError::TurnsProgressive => true,
            PresentationDecodeError::AlreadyReadSource { .. }
            | PresentationDecodeError::Prepare(_) => false,
        };
        Self::about(path, Cause::of(is_about_the_content), error)
    }

    fn about(path: &Path, cause: Cause, reason: &dyn Error) -> Self {
        let reason = with_causes(reason);
        let mut message = format!("{}: {reason}", path.display());
        if !message.ends_with('.') {
            message.push('.');
        }
        message.push_str(" There is no verdict.");
        Self { cause, message }
    }

    /// The file `path` has fewer than two frames.
    pub(crate) fn still(path: &Path) -> Self {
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
    #[doc(hidden)]
    pub fn run<'a>(reason: impl Into<Box<dyn Error + 'a>>) -> Self {
        let reason = with_causes(&*reason.into());
        Self {
            cause: Cause::Unfinished,
            message: format!("{reason}. There is no verdict, and no report was written."),
        }
    }

    /// The run failed for `reason`, and a report it wrote could not be removed.
    #[doc(hidden)]
    pub fn leaving_a_report(reason: impl fmt::Display) -> Self {
        Self {
            cause: Cause::Unfinished,
            message: format!("{reason}. There is no verdict, and the report is still there."),
        }
    }

    /// The run ended for `reason` before the file to check was read.
    #[doc(hidden)]
    pub fn before_checking(reason: impl fmt::Display) -> Self {
        Self {
            cause: Cause::Unfinished,
            message: format!("{reason}. Nothing was checked. There is no verdict."),
        }
    }

    /// Whether the file is refused for its content: every machine gives the same answer, so
    /// somebody has to supply another file. When this is `false`, the check could not finish for
    /// another reason, such as too little memory or a file that changed while it was read, and the
    /// file may well be fine.
    #[must_use]
    pub fn refuses_the_file(&self) -> bool {
        self.cause == Cause::Refused
    }

    /// The exit code of a run that ends with this: [`EXIT_REFUSED`] when it
    /// [refuses the file](Self::refuses_the_file), else [`EXIT_UNFINISHED`].
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self.cause {
            Cause::Refused => EXIT_REFUSED,
            Cause::Unfinished => EXIT_UNFINISHED,
        }
    }
}

impl Error for NoVerdict {}

impl fmt::Display for NoVerdict {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The message names the file and may quote FFmpeg, and both can hold control characters.
        formatter.write_str(&terminal::line(&self.message))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use seizurecheck_core::analysis::AnalysisError;
    use seizurecheck_core::frame::FrameError;
    use seizurecheck_core::presentation::PresentationError;
    use seizurecheck_decode::{DecodeError, Package, Position, PresentationDecodeError};

    use super::{EXIT_REFUSED, EXIT_UNFINISHED, NoVerdict};

    #[test]
    fn an_analysis_blames_the_file_only_for_its_content() {
        let path = Path::new("clip.mp4");
        for (error, code) in [
            (AnalysisError::HlgWithCinemaWhite, EXIT_REFUSED),
            (AnalysisError::TooManyPixels, EXIT_REFUSED),
            (AnalysisError::FormatChanged { frame: 3 }, EXIT_REFUSED),
            (AnalysisError::NoFrameInTheTimeRange, EXIT_UNFINISHED),
            (
                AnalysisError::ThreadsNotStarted {
                    reason: "Resource temporarily unavailable (os error 11)".to_owned(),
                },
                EXIT_UNFINISHED,
            ),
            (AnalysisError::Pass1BuffersReleased, EXIT_UNFINISHED),
        ] {
            assert_eq!(
                NoVerdict::analysis(path, &error).exit_code(),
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
                PresentationDecodeError::Decode(DecodeError::ShapeChanges {
                    position,
                    here: "96 by 64".to_owned(),
                    elsewhere: "64 by 48".to_owned(),
                }),
                EXIT_REFUSED,
            ),
            (
                PresentationDecodeError::Decode(DecodeError::CompositionPlaylist {
                    package: Package::Imf,
                }),
                EXIT_REFUSED,
            ),
            (
                PresentationDecodeError::Decode(DecodeError::Interrupted { message: message() }),
                EXIT_UNFINISHED,
            ),
            (PresentationDecodeError::TurnsProgressive, EXIT_REFUSED),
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
    fn an_error_is_written_with_each_cause_once() {
        let format = AnalysisError::Format(FrameError::EmptyFrame);
        let picture =
            PresentationDecodeError::Prepare(PresentationError::Frame(FrameError::EmptyFrame));

        assert_eq!(
            NoVerdict::analysis(Path::new("a.mp4"), &format).to_string(),
            "a.mp4: the format can't be analysed: a frame needs a width and a height \
             above 0. There is no verdict."
        );
        assert_eq!(
            NoVerdict::decoding(Path::new("a.mp4"), &picture).to_string(),
            "a.mp4: cannot prepare presentation \"spatial-bob-repeat\": a frame needs \
             a width and a height above 0. There is no verdict."
        );
    }

    #[test]
    fn a_decoder_message_that_ends_with_a_period_keeps_just_one() {
        assert_eq!(
            NoVerdict::refused(Path::new("clip.nut"), "nut: read_timestamp failed.").to_string(),
            "clip.nut: nut: read_timestamp failed. There is no verdict."
        );
    }

    #[test]
    fn a_reason_and_a_file_name_with_control_characters_print_as_escapes() {
        let path = Path::new("dir\u{1b}[2K/a\nb.mp4");
        let reason = "Error reading frame \u{1b}]0;title\u{7}\r\u{9b}8m, skipped";

        assert_eq!(
            NoVerdict::refused(path, reason).to_string(),
            "dir\\u{1b}[2K/a\\nb.mp4: Error reading frame \\u{1b}]0;title\\u{7}\\r\
             \\u{9b}8m, skipped. There is no verdict."
        );
        assert_eq!(
            NoVerdict::still(path).to_string(),
            "dir\\u{1b}[2K/a\\nb.mp4: the file holds one picture, and a still image \
             gets no verdict: a flash needs pictures that change."
        );
        assert_eq!(
            NoVerdict::run(reason).to_string(),
            "Error reading frame \\u{1b}]0;title\\u{7}\\r\\u{9b}8m, skipped. There is \
             no verdict, and no report was written."
        );
        assert_eq!(
            NoVerdict::leaving_a_report(reason).to_string(),
            "Error reading frame \\u{1b}]0;title\\u{7}\\r\\u{9b}8m, skipped. There is \
             no verdict, and the report is still there."
        );
        assert_eq!(
            NoVerdict::before_checking(format!(
                "--json {}: the directory is missing",
                path.display()
            ))
            .to_string(),
            "--json dir\\u{1b}[2K/a\\nb.mp4: the directory is missing. Nothing was \
             checked. There is no verdict."
        );
    }
}
