//! One line for the whole check, only on terminal standard error.

use std::fmt::Write as _;
use std::io::{self, IsTerminal as _, Write};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use seizurecheck_cli::{Progress, terminal};

const CLEAR_LINE: &str = "\r\x1b[2K";
const INTERVAL: Duration = Duration::from_millis(250);

/// One counter per pass, shared by all its workers.
pub struct ProgressLine<W: Write = io::Stderr>(Option<Mutex<Line<W>>>);

struct Line<W: Write> {
    out: W,
    stage: String,
    since: Instant,
    frames: u64,
    total: Option<u64>,
    start: u64,
    end: u64,
    counted: bool,
}

impl ProgressLine {
    /// Keep showing elapsed time during a slow read, render or write.
    pub fn during<T>(check: impl FnOnce(&Self) -> T) -> T {
        let out = io::stderr();
        if !out.is_terminal() {
            return check(&Self(None));
        }
        let progress = Self::on(out);
        thread::scope(|scope| {
            let (stop, stopped) = mpsc::channel::<()>();
            let display = &progress;
            // A terminal must not make a check fail when no extra thread is available.
            let _timer = thread::Builder::new().spawn_scoped(scope, move || {
                while stopped.recv_timeout(INTERVAL) == Err(mpsc::RecvTimeoutError::Timeout) {
                    display.update(Line::draw);
                }
            });
            let result = check(&progress);
            drop(stop);
            result
        })
    }
}

impl<W: Write> ProgressLine<W> {
    fn on(out: W) -> Self {
        Self(Some(Mutex::new(Line {
            out,
            stage: String::new(),
            since: Instant::now(),
            frames: 0,
            total: None,
            start: 0,
            end: 0,
            counted: false,
        })))
    }

    fn update(&self, change: impl FnOnce(&mut Line<W>)) {
        if let Some(line) = &self.0 {
            change(
                &mut line
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
        }
    }

    /// Stop redrawing before a diagnostic or standard output.
    pub fn clear(&self) {
        self.update(Line::clear);
    }
}

impl<W: Write + Send> Progress for ProgressLine<W> {
    /// Retries take part of the remaining estimate.
    fn pass(&self, stage: &str, total: Option<u64>, end: u64) {
        self.update(|line| {
            let start = line.estimate();
            // A retry must leave room for output. See docs/adr/0418-estimate-progress-across-passes.md.
            let end = if end <= start {
                start + 97_u64.saturating_sub(start).div_ceil(2)
            } else {
                end
            };
            line.begin(stage, start, end, true, total.filter(|&n| n != 0));
        });
    }

    fn step(&self, stage: &str, percent: u64) {
        self.update(|line| {
            let start = line.estimate().max(percent);
            line.begin(stage, start, start, false, None);
        });
    }

    /// Workers can finish out of order.
    fn frame(&self) {
        self.update(|line| {
            line.frames = line.frames.saturating_add(1);
            if line.frames == 1 {
                line.draw();
            }
        });
    }

    /// Written with or without a progress line, as standard error can go to a file.
    fn warn(&self, message: &str) {
        self.clear();
        let _ = writeln!(
            io::stderr(),
            "{}",
            terminal::line(&format!("seizurecheck: warning: {message}"))
        );
    }
}

impl<W: Write> Line<W> {
    fn begin(&mut self, stage: &str, start: u64, end: u64, counted: bool, total: Option<u64>) {
        stage.clone_into(&mut self.stage);
        self.since = Instant::now();
        self.frames = 0;
        self.total = total;
        self.start = start;
        self.end = end;
        self.counted = counted;
        self.draw();
    }

    fn estimate(&self) -> u64 {
        let Some(total) = self.total else {
            return self.start;
        };
        let part = u128::from(self.frames.min(total)) * u128::from(self.end - self.start);
        self.start + u64::try_from(part / u128::from(total)).expect("a percentage fits in u64")
    }

    fn draw(&mut self) {
        if self.stage.is_empty() {
            return;
        }
        let mut text = terminal::line(&self.stage).into_owned();
        if self.counted {
            let noun = if self.frames == 1 { "frame" } else { "frames" };
            let _ = write!(text, ", {} {noun}", self.frames);
        }
        if !self.counted || self.total.is_some_and(|total| self.frames <= total) {
            let percent = self.estimate();
            if percent == 100 {
                text.push_str(" (100%)");
            } else {
                let _ = write!(text, " (~{percent}% overall)");
            }
        }
        let seconds = self.since.elapsed().as_secs();
        if seconds > 0 {
            let _ = write!(text, ", {seconds}s");
        }
        let _ = write!(self.out, "{CLEAR_LINE}seizurecheck: {text}");
        let _ = self.out.flush();
    }

    fn clear(&mut self) {
        if !self.stage.is_empty() {
            self.stage.clear();
            let _ = write!(self.out, "{CLEAR_LINE}");
            let _ = self.out.flush();
        }
    }
}

impl<W: Write> Drop for Line<W> {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use seizurecheck_cli::Progress as _;

    use super::{Line, ProgressLine};

    fn output(run: impl FnOnce(&ProgressLine<&mut Vec<u8>>)) -> String {
        let mut terminal = Vec::new();
        run(&ProgressLine::on(&mut terminal));
        String::from_utf8(terminal).expect("UTF-8")
    }

    #[test]
    fn the_last_frame_does_not_finish_the_check() {
        let text = output(|progress| {
            progress.pass("analysing", Some(10), 65);
            for _ in 0..10 {
                progress.frame();
            }
            progress.update(Line::draw);
        });
        assert!(text.contains("10 frames (~65% overall)"), "{text:?}");
        assert!(!text.contains("100%"), "{text:?}");
    }

    #[test]
    fn a_file_name_with_control_characters_reaches_the_terminal_as_escapes() {
        let text = output(|progress| progress.step("opening a\u{1b}]0;title\u{7}\r\n.mp4", 0));
        assert!(text.contains("a\\u{1b}]0;title\\u{7}\\r\\n.mp4"));
        assert!(text.ends_with(super::CLEAR_LINE));
    }

    #[test]
    fn retries_and_fields_share_the_estimate_and_only_completion_reaches_100() {
        let text = output(|progress| {
            for (stage, end) in [
                ("frames", 65),
                ("replay", 80),
                ("retry", 80),
                ("fallback", 65),
                ("fields", 93),
            ] {
                progress.pass(stage, Some(2), end);
                progress.frame();
                progress.frame();
                progress.update(Line::draw);
            }
            progress.step("writing", 98);
            progress.clear();
            progress.step("complete", 100);
        });
        let estimates: Vec<u64> = text
            .split('~')
            .skip(1)
            .map(|s| s.split_once('%').unwrap().0.parse().unwrap())
            .collect();
        assert!(estimates.is_sorted(), "{text:?}");
        assert!(estimates.contains(&80));
        assert_eq!(text.matches("100%").count(), 1);
        assert!(text.contains("complete (100%)"));
    }

    #[test]
    fn an_unknown_or_exceeded_count_hides_the_estimate_until_the_next_step() {
        for total in [None, Some(0), Some(1)] {
            let text = output(|progress| {
                progress.pass("replay", total, 80);
                progress.frame();
                progress.frame();
                progress.update(Line::draw);
                progress.step("writing", 98);
            });
            assert!(text.contains("replay, 2 frames\r"), "{text:?}");
            assert!(text.contains("writing (~98% overall)"));
        }
    }
}
