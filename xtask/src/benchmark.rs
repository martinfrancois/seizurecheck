//! Compares the speed of the analysis between two builds of the speed examples of
//! `seizurecheck-core`, `analysis_speed` and `pattern_speed`, and fails on a clear slowdown.
//!
//! Each round runs every measurement of the list with the base build and then with the head
//! build, so that both see the same load on the machine. Other work on the machine slows a run
//! down and never speeds it up, so the fastest time of each build over the rounds is the one
//! compared. The reasons for the limit are in
//! `docs/adr/0127-the-benchmark-fails-when-the-head-takes-a-quarter-longer-than-the-base.md`.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::thread;

/// How many times each build runs each measurement.
const ROUNDS: usize = 3;

/// The frames of one run of an example.
const FRAMES: u32 = 30;

/// A head build is too slow when it takes more than 5/4 of the base build's time on any
/// measurement, for the reasons in ADR 0127.
const SLOWDOWN_LIMIT: (u64, u64) = (5, 4);

/// A speed example of `seizurecheck-core`.
#[derive(Clone, Copy)]
enum Example {
    /// `analysis_speed`, whose time per frame is that of the whole analysis.
    Analysis,
    /// `pattern_speed`, whose time compared is the pattern check's own part of the time per frame,
    /// so that a slowdown of the pattern check is not hidden by the stages before it.
    Pattern,
}

impl Example {
    /// The name of the example's program.
    fn program(self) -> &'static str {
        match self {
            Self::Analysis => "analysis_speed",
            Self::Pattern => "pattern_speed",
        }
    }

    /// The text in the example's line just before the time in milliseconds that is compared.
    fn time_after(self) -> &'static str {
        match self {
            Self::Analysis => ": ",
            Self::Pattern => ", the pattern check ",
        }
    }
}

/// One measurement: an example, the arguments that choose what it analyses at 1920 by 1080, and
/// the most analysis threads, fewer on a machine with fewer processors, as ADR 0128 asks.
struct Measurement {
    example: Example,
    arguments: &'static [&'static str],
    threads: usize,
}

impl Measurement {
    /// The analysis threads on a machine with `processors` processors.
    fn threads(&self, processors: usize) -> usize {
        self.threads.min(processors)
    }
}

/// What is measured. `analysis_speed` runs all six rule sets: the stages before counting on a
/// still picture, counting on flashes, the conversion of Y'CbCr on the pan, red transitions on
/// HDR content, and the bands on four threads. `pattern_speed` times the pattern check of ITU-R
/// BT.1702-3 on three frames of the cost table in `docs/architecture/pattern-model.md`: the flat
/// frame, the stripes and the noise frame.
const MEASUREMENTS: [Measurement; 10] = [
    Measurement {
        example: Example::Analysis,
        arguments: &["all six", "--content", "sRGB", "--picture", "still"],
        threads: 1,
    },
    Measurement {
        example: Example::Analysis,
        arguments: &["all six", "--content", "sRGB", "--picture", "flashing"],
        threads: 1,
    },
    Measurement {
        example: Example::Analysis,
        arguments: &["all six", "--content", "SDR video", "--picture", "pan"],
        threads: 1,
    },
    Measurement {
        example: Example::Analysis,
        arguments: &[
            "all six",
            "--content",
            "PQ 10 bit",
            "--picture",
            "flashing red",
        ],
        threads: 1,
    },
    Measurement {
        example: Example::Analysis,
        arguments: &["all six", "--content", "sRGB", "--picture", "still"],
        threads: 4,
    },
    Measurement {
        example: Example::Analysis,
        arguments: &["all six", "--content", "SDR video", "--picture", "pan"],
        threads: 4,
    },
    Measurement {
        example: Example::Pattern,
        arguments: &["--picture", "uniform grey"],
        threads: 1,
    },
    Measurement {
        example: Example::Pattern,
        arguments: &["--picture", "stripes, period 20 pixels"],
        threads: 1,
    },
    Measurement {
        example: Example::Pattern,
        arguments: &["--picture", "binary noise per pixel"],
        threads: 1,
    },
    Measurement {
        example: Example::Pattern,
        arguments: &["--picture", "binary noise per pixel"],
        threads: 4,
    },
];

/// What a comparison found.
pub struct Comparison {
    /// The table of the results, in Markdown.
    pub table: String,
    /// Why the head build fails the comparison, if it does.
    pub too_slow: Option<String>,
}

/// Runs the measurements with the examples built in the directories `base` and `head`, or says
/// why a run failed.
pub fn compare(base: &Path, head: &Path) -> Result<Comparison, String> {
    let processors = thread::available_parallelism().map_or(1, usize::from);
    let mut fastest = vec![(u64::MAX, u64::MAX); MEASUREMENTS.len()];
    for round in 1..=ROUNDS {
        eprintln!("round {round} of {ROUNDS}");
        for (measurement, (base_time, head_time)) in MEASUREMENTS.iter().zip(&mut fastest) {
            let threads = measurement.threads(processors);
            *base_time = (*base_time).min(microseconds_per_frame(base, measurement, threads)?);
            *head_time = (*head_time).min(microseconds_per_frame(head, measurement, threads)?);
        }
    }
    let mut table = String::from(
        "| Example | Arguments | Threads | Base, ms per frame | Head, ms per frame \
         | Head / base |\n| --- | --- | --- | --- | --- | --- |\n",
    );
    let mut too_slow = Vec::new();
    for (measurement, &(base_time, head_time)) in MEASUREMENTS.iter().zip(&fastest) {
        let slower = is_too_slow(base_time, head_time);
        let example = measurement.example.program();
        let arguments = measurement.arguments.join(" ");
        let threads = measurement.threads(processors);
        writeln!(
            table,
            "| {example} | {arguments} | {threads} | {} | {} | {}{} |",
            milliseconds(base_time),
            milliseconds(head_time),
            percent(head_time, base_time),
            if slower { ", too slow" } else { "" }
        )
        .expect("writing to a String cannot fail");
        if slower {
            too_slow.push(format!("{example} {arguments} on {threads} threads"));
        }
    }
    let too_slow = (!too_slow.is_empty()).then(|| {
        format!(
            "the head build takes more than {}/{} of the base build's time on: {}",
            SLOWDOWN_LIMIT.0,
            SLOWDOWN_LIMIT.1,
            too_slow.join("; ")
        )
    });
    Ok(Comparison { table, too_slow })
}

/// Whether `head` microseconds per frame is more than the limit allows against `base`.
fn is_too_slow(base: u64, head: u64) -> bool {
    let (numerator, denominator) = SLOWDOWN_LIMIT;
    head * denominator > base * numerator
}

/// The time per frame one run of `measurement`'s example in `directory` reports on `threads`
/// threads, in microseconds.
fn microseconds_per_frame(
    directory: &Path,
    measurement: &Measurement,
    threads: usize,
) -> Result<u64, String> {
    let program = directory.join(measurement.example.program());
    let output = Command::new(&program)
        .args(measurement.arguments)
        .args([
            "--threads",
            &threads.to_string(),
            "--frames",
            &FRAMES.to_string(),
        ])
        .output()
        .map_err(|error| format!("cannot run {}: {error}", program.display()))?;
    let text = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        return Err(format!(
            "{} failed with {}: {}{}",
            program.display(),
            output.status,
            text,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    parse_microseconds(&text, measurement.example)
        .ok_or_else(|| format!("{} printed no time per frame: {text}", program.display()))
}

/// The time `example` prints in `text` that is compared, in microseconds: the first number of
/// milliseconds after the example's [`Example::time_after`]. Both examples print one decimal.
fn parse_microseconds(text: &str, example: Example) -> Option<u64> {
    let (_, after) = text.split_once(example.time_after())?;
    let (milliseconds, _) = after.split_once(" ms")?;
    let (whole, tenths) = milliseconds.split_once('.')?;
    let one_digit = tenths.len() == 1;
    let whole: u64 = whole.parse().ok()?;
    let tenths: u64 = tenths.parse().ok()?;
    one_digit.then_some(whole * 1_000 + tenths * 100)
}

/// Microseconds as milliseconds with one decimal.
fn milliseconds(microseconds: u64) -> String {
    format!("{}.{}", microseconds / 1_000, microseconds % 1_000 / 100)
}

/// `part` as a whole percentage of `whole`.
fn percent(part: u64, whole: u64) -> String {
    format!("{}%", (part * 100 + whole / 2) / whole.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_compared_is_read_from_either_examples_line() {
        let analysis = "sRGB, still, all six: 25.4 ms per frame, 39.4 frames per second, 0 failed, \
                        peak memory 684788 kB\n";
        let pattern = "binary noise per pixel: 149.5 ms per frame with the pattern check, the \
                       pattern check 120.1 ms of it, memory 72 MB\n";
        assert_eq!(
            parse_microseconds(analysis, Example::Analysis),
            Some(25_400)
        );
        assert_eq!(parse_microseconds(pattern, Example::Pattern), Some(120_100));
        assert_eq!(
            parse_microseconds("nothing measured", Example::Analysis),
            None
        );
        assert_eq!(
            parse_microseconds("a: 1.25 ms per frame", Example::Analysis),
            None
        );
        assert_eq!(
            parse_microseconds("a: 1.05 ms per frame", Example::Analysis),
            None
        );
    }

    #[test]
    fn a_quarter_slower_is_the_most_a_head_build_may_be() {
        assert!(!is_too_slow(100_000, 125_000));
        assert!(is_too_slow(100_000, 125_001));
    }

    /// The task run on two directories of stand-in examples that print `base` and `head`
    /// milliseconds for every measurement.
    #[cfg(unix)]
    mod the_task {
        use std::env;
        use std::fs;
        use std::os::unix::fs::PermissionsExt as _;
        use std::path::PathBuf;
        use std::process::Command;

        use super::super::compare;

        /// A directory of its own for one test, removed when the value is dropped.
        struct Scratch(PathBuf);

        impl Scratch {
            fn new(test: &str) -> Self {
                let path = env::temp_dir().join(format!(
                    "seizurecheck-benchmark-{}-{test}",
                    std::process::id()
                ));
                fs::create_dir_all(&path).expect("the temporary directory can be written");
                Self(path)
            }

            /// A directory with both examples as scripts that print `milliseconds` the way the
            /// real ones do.
            fn build(&self, name: &str, milliseconds: &str) -> PathBuf {
                let directory = self.0.join(name);
                fs::create_dir_all(&directory).expect("the build directory can be written");
                let lines = [
                    (
                        "analysis_speed",
                        format!("a: {milliseconds} ms per frame, 1.0 frames"),
                    ),
                    (
                        "pattern_speed",
                        format!(
                            "b: 999.9 ms per frame with the pattern check, the pattern check \
                             {milliseconds} ms of it, memory 1 MB"
                        ),
                    ),
                ];
                for (program, line) in lines {
                    let path = directory.join(program);
                    // A child that another test forks holds this process's open files until it
                    // runs its program. Running the stand-in in that window fails with "Text file
                    // busy" (https://github.com/rust-lang/rust/issues/114554). A shell writes it,
                    // so this process never holds it open.
                    let written = Command::new("/bin/sh")
                        .args(["-c", "printf '%s' \"$1\" > \"$2\"", "sh"])
                        .arg(format!("#!/bin/sh\necho '{line}'\n"))
                        .arg(&path)
                        .status()
                        .expect("a shell starts");
                    assert!(
                        written.success(),
                        "the shell did not write {}: {written}",
                        path.display()
                    );
                    fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
                        .expect("the stand-in can be made runnable");
                }
                directory
            }
        }

        impl Drop for Scratch {
            fn drop(&mut self) {
                // A directory that stays behind does not make a test wrong.
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        #[test]
        fn a_head_a_quarter_slower_passes_with_a_row_for_every_measurement() {
            let scratch = Scratch::new("passes");
            let comparison = compare(
                &scratch.build("base", "8.0"),
                &scratch.build("head", "10.0"),
            )
            .expect("both builds run");
            assert!(comparison.too_slow.is_none());
            assert_eq!(
                comparison.table.matches("| 8.0 | 10.0 | 125% |").count(),
                10
            );
        }

        #[test]
        fn a_head_more_than_a_quarter_slower_fails_on_every_measurement() {
            let scratch = Scratch::new("fails");
            let comparison = compare(
                &scratch.build("base", "8.0"),
                &scratch.build("head", "10.1"),
            )
            .expect("both builds run");
            let reason = comparison.too_slow.expect("the head is too slow");
            assert_eq!(reason.matches("pattern_speed").count(), 4, "{reason}");
            assert_eq!(reason.matches("analysis_speed").count(), 6, "{reason}");
        }

        #[test]
        fn a_build_without_the_examples_is_a_failed_run() {
            let scratch = Scratch::new("missing");
            let problem = compare(&scratch.0, &scratch.build("head", "1.0"))
                .err()
                .expect("the base has no examples");
            assert!(problem.starts_with("cannot run "), "{problem}");
        }
    }
}
