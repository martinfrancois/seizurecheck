//! One line of progress on standard error, updated in place, and only when standard error is a
//! terminal: a log file or a pipe gets nothing.

use std::io::{self, IsTerminal as _, Write};
use std::time::{Duration, Instant};

use crate::terminal;

/// How often the line changes at most.
const INTERVAL: Duration = Duration::from_millis(250);

/// Erases the current line of a terminal and returns to its start.
const CLEAR_LINE: &str = "\r\x1b[2K";

/// The progress line of one run, on the terminal `out`.
#[derive(Debug)]
pub struct Progress<W: Write = io::Stderr> {
    out: W,
    shown: bool,
    enabled: bool,
    name: String,
    /// The frames the file says it has, when that is known.
    expected: Option<u64>,
    last: Option<Instant>,
}

impl Progress {
    /// A progress line on standard error for the file `name`, which has `expected` frames when
    /// that is known.
    pub fn new(name: &str, expected: Option<u64>) -> Self {
        let out = io::stderr();
        let enabled = out.is_terminal();
        Progress::on(out, enabled, name, expected)
    }
}

impl<W: Write> Progress<W> {
    /// A progress line on `out`, shown only when `enabled`.
    fn on(out: W, enabled: bool, name: &str, expected: Option<u64>) -> Self {
        Self {
            out,
            shown: false,
            enabled,
            name: name.to_owned(),
            expected,
            last: None,
        }
    }

    /// Says that `frames` frames are analysed.
    pub fn analysed(&mut self, frames: u64) {
        if !self.enabled || self.last.is_some_and(|last| last.elapsed() < INTERVAL) {
            return;
        }
        self.last = Some(Instant::now());
        let line = match self.expected {
            Some(expected) if expected >= frames && expected > 0 => format!(
                "seizurecheck: analysing {}: frame {frames} of {expected} ({}%)",
                self.name,
                frames * 100 / expected
            ),
            _ => format!("seizurecheck: analysing {}: frame {frames}", self.name),
        };
        self.show(&line);
    }

    /// Says what the command does now, for a step without frames to count.
    pub fn step(&mut self, what: &str) {
        if self.enabled {
            self.show(&format!("seizurecheck: {what}"));
        }
    }

    /// Replaces the line with `line`, whose file name can hold control characters.
    fn show(&mut self, line: &str) {
        // Progress is a courtesy: a terminal that can't take it changes nothing.
        let _ = write!(self.out, "{CLEAR_LINE}{}", terminal::line(line));
        let _ = self.out.flush();
        self.shown = true;
    }

    /// Removes the line, so that what follows starts on a clean line.
    pub fn clear(&mut self) {
        if self.shown {
            let _ = write!(self.out, "{CLEAR_LINE}");
            let _ = self.out.flush();
            self.shown = false;
        }
    }
}

impl<W: Write> Drop for Progress<W> {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::Progress;

    #[test]
    fn a_file_name_with_control_characters_reaches_the_terminal_as_escapes() {
        let mut terminal = Vec::new();

        let mut progress = Progress::on(
            &mut terminal,
            true,
            "a\u{1b}]0;title\u{7}\r\n.mp4",
            Some(10),
        );
        progress.analysed(3);
        drop(progress);

        assert_eq!(
            String::from_utf8(terminal).expect("UTF-8"),
            "\r\u{1b}[2Kseizurecheck: analysing a\\u{1b}]0;title\\u{7}\\r\\n.mp4: frame 3 of 10 \
             (30%)\r\u{1b}[2K"
        );
    }
}
