//! One line of progress on standard error, updated in place, and only when standard error is a
//! terminal: a log file or a pipe gets nothing.

use std::io::{IsTerminal as _, Write as _};
use std::time::{Duration, Instant};

/// How often the line changes at most.
const INTERVAL: Duration = Duration::from_millis(250);

/// Erases the current line of a terminal and returns to its start.
const CLEAR_LINE: &str = "\r\x1b[2K";

/// The progress line of one run.
#[derive(Debug)]
pub struct Progress {
    shown: bool,
    enabled: bool,
    name: String,
    /// The frames the file says it has, when that is known.
    expected: Option<u64>,
    last: Option<Instant>,
}

impl Progress {
    /// A progress line for the file `name`, which has `expected` frames when that is known.
    pub fn new(name: &str, expected: Option<u64>) -> Self {
        Self {
            shown: false,
            enabled: std::io::stderr().is_terminal(),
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

    fn show(&mut self, line: &str) {
        let mut error = std::io::stderr().lock();
        // Progress is a courtesy: a terminal that can't take it changes nothing.
        let _ = write!(error, "{CLEAR_LINE}{line}");
        let _ = error.flush();
        self.shown = true;
    }

    /// Removes the line, so that what follows starts on a clean line.
    pub fn clear(&mut self) {
        if self.shown {
            let mut error = std::io::stderr().lock();
            let _ = write!(error, "{CLEAR_LINE}");
            let _ = error.flush();
            self.shown = false;
        }
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        self.clear();
    }
}
