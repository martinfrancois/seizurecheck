//! Compares what the whole command `seizurecheck` costs between two release builds, on a real clip
//! and with both reports, and fails on a clear slowdown.
//!
//! `benchmark.rs` measures the analysis of pictures prepared in memory. This module adds what a
//! film costs around that: the decoder, the queues between the threads, the reports and the memory
//! allocator of the release archives. It reads three costs of each run:
//!
//! - the time,
//! - the processor time of all threads together, which shows added work in any thread,
//! - the processor time of the busiest thread, which shows work that the other threads wait for.
//!   It grows even where the work of all threads together does not.
//!
//! The kernel counts processor time in `/proc`, so the comparison runs on Linux alone.
//!
//! See `docs/adr/0606-the-speed-check-also-measures-the-whole-command-on-a-real-clip.md`.

use std::collections::BTreeMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use tempfile::TempDir;

use crate::benchmark::{
    self, CONFIRM_BLOCKS, Comparison, INITIAL_BLOCKS, format_percent, is_too_slow, limit_percent,
    median_block,
};
use crate::{dist, ffmpeg};

/// The clip of the footage list that is measured: eight seconds of a film by day, at 24 pictures a
/// second. The command gets no time range, because it checks a part of a file in another way than a
/// whole one.
///
/// The clip passes under all six rule sets. For a failure the HTML report counts frames once more,
/// at most three times for a rule set. That is little for a film and much for a clip.
pub const CLIP: &str = "tears-of-steel-bridge-daylight.mov";

/// The threads each run gets, on any machine: the command picks its queues, workers and memory by
/// this number, and a film is checked on a machine with about as many.
const THREADS: &str = "24";

/// The memory each run may take, in gigabytes. The command analyses pictures of a film side by
/// side only where this covers its estimate, about 17 GB at 1080p under all six rule sets. A short
/// clip fills a small part of it.
const MEMORY_GB: u32 = 20;

/// How often the threads of a run are read. The busiest thread can use this much more before the
/// run ends.
const SAMPLED_EVERY: Duration = Duration::from_millis(5);

/// One second has this many of the ticks that Linux counts the processor time of processes in. It is
/// the same on every architecture Rust's standard library runs on.
const TICKS_PER_SECOND: u64 = 100;

/// What a run cost, in microseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Cost {
    time: u64,
    processor: u64,
    busiest_thread: u64,
}

impl Cost {
    fn plus(self, other: Self) -> Self {
        Self {
            time: self.time + other.time,
            processor: self.processor + other.processor,
            busiest_thread: self.busiest_thread + other.busiest_thread,
        }
    }
}

/// A cost that has a limit.
struct Quantity {
    name: &'static str,
    of: fn(Cost) -> u64,
    limit: (u64, u64),
}

/// The limits for the head, against the base. Other work on the machine changes the time most, so
/// its limit is the widest.
const QUANTITIES: [Quantity; 3] = [
    Quantity {
        name: "time",
        of: |cost| cost.time,
        limit: (125, 100),
    },
    Quantity {
        name: "processor time",
        of: |cost| cost.processor,
        limit: (110, 100),
    },
    Quantity {
        name: "processor time of the busiest thread",
        of: |cost| cost.busiest_thread,
        limit: (115, 100),
    },
];

/// The rule sets that are measured: all six, and Ofcom alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum RuleSets {
    AllSix,
    Ofcom,
}

impl RuleSets {
    const ALL: [Self; 2] = [Self::AllSix, Self::Ofcom];

    fn name(self) -> &'static str {
        match self {
            Self::AllSix => "all six",
            Self::Ofcom => "Ofcom",
        }
    }
}

/// Which of the two programs a run is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Base,
    Head,
}

/// The options of a run. The pinned baseline has other names for two of them than the head, so
/// `help`, what the program itself prints, decides.
fn options(help: &str, rule_sets: RuleSets) -> Vec<String> {
    let mut options = vec!["--threads".to_owned(), THREADS.to_owned()];
    if help.contains("--memory-mb") {
        options.extend(["--memory-mb".to_owned(), (MEMORY_GB * 1000).to_string()]);
    } else {
        options.extend(["--memory".to_owned(), format!("{MEMORY_GB}GB")]);
    }
    if rule_sets == RuleSets::Ofcom {
        options.extend(
            if help.contains("--rule-set") {
                ["--rule-set", "ofcom"]
            } else {
                ["--standard", "ofcom-annex-1"]
            }
            .map(str::to_owned),
        );
    }
    options
}

/// Builds the command of `base_ref` and of `repository` as for a release archive, and compares the
/// two on the clip at `clip`.
pub fn compare_against_ref(
    repository: &Path,
    base_ref: &str,
    clip: &Path,
) -> Result<Comparison, String> {
    benchmark::beside_a_checkout_of(repository, base_ref, |base, base_target| {
        let base = built(base, Some(base_target))?;
        compare(&base, &built(repository, None)?, clip)
    })
}

/// Builds the archive of `checkout` for musl, the one that people download, and gives the program
/// in it. Each checkout builds with its own tasks, its own toolchain and its own FFmpeg.
fn built(checkout: &Path, target_directory: Option<&Path>) -> Result<PathBuf, String> {
    let target = format!("{}-unknown-linux-musl", env::consts::ARCH);
    // The CI container has the target for the head's toolchain alone.
    ffmpeg::run(
        Command::new("rustup")
            .args(["target", "add", &target])
            .env_remove("RUSTUP_TOOLCHAIN")
            .current_dir(checkout),
    )?;
    let mut command = Command::new("cargo");
    command
        .args(["xtask", "dist", "--target", &target])
        .env_remove("RUSTUP_TOOLCHAIN")
        .current_dir(checkout);
    if let Some(directory) = target_directory {
        command
            .env("CARGO_TARGET_DIR", directory)
            .env(ffmpeg::DIRECTORY_VARIABLE, directory.join("ffmpeg"));
    }
    ffmpeg::run(&mut command)?;
    let targets =
        target_directory.map_or_else(|| dist::target_directory(checkout), Path::to_path_buf);
    Ok(targets.join(target).join("release").join(dist::PROGRAM))
}

/// Compares the programs at `base` and `head` on the clip at `clip`.
pub fn compare(base: &Path, head: &Path, clip: &Path) -> Result<Comparison, String> {
    if !cfg!(target_os = "linux") {
        return Err("the whole command is measured on Linux alone".to_owned());
    }
    let reports = TempDir::new().map_err(|error| format!("cannot create a directory: {error}"))?;
    let help = |program: &Path| -> Result<String, String> {
        let output = Command::new(program)
            .arg("--help")
            .output()
            .map_err(|error| format!("cannot run {}: {error}", program.display()))?;
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let helps = [help(base)?, help(head)?];
    compare_runs(|side, rule_sets| {
        let (program, help) = match side {
            Side::Base => (base, &helps[0]),
            Side::Head => (head, &helps[1]),
        };
        let mut command = Command::new(program);
        command
            .args(options(help, rule_sets))
            .arg("--json")
            .arg(reports.path().join("report.json"))
            .arg("--html")
            .arg(reports.path().join("report.html"))
            .arg(clip);
        cost_of(command)
    })
}

/// Runs balanced ABBA blocks of `run` for each choice of rule sets, as `benchmark.rs` does for its
/// examples: a cost over its limit after the first blocks is confirmed with more before it counts.
fn compare_runs(
    mut run: impl FnMut(Side, RuleSets) -> Result<Cost, String>,
) -> Result<Comparison, String> {
    let mut histories: BTreeMap<RuleSets, Vec<(Cost, Cost)>> = BTreeMap::new();
    // The first run of each program reads it and the clip from the disk.
    for side in [Side::Base, Side::Head] {
        run(side, RuleSets::Ofcom)?;
    }
    let mut block = |rule_sets| -> Result<(Cost, Cost), String> {
        let base = run(Side::Base, rule_sets)?;
        let head = run(Side::Head, rule_sets)?.plus(run(Side::Head, rule_sets)?);
        Ok((base.plus(run(Side::Base, rule_sets)?), head))
    };
    for number in 1..=INITIAL_BLOCKS {
        eprintln!("ABBA block {number} of {INITIAL_BLOCKS}");
        for rule_sets in RuleSets::ALL {
            let costs = block(rule_sets)?;
            histories.entry(rule_sets).or_default().push(costs);
        }
    }
    for (&rule_sets, history) in &mut histories {
        if QUANTITIES.iter().any(|quantity| breaks(quantity, history)) {
            eprintln!(
                "confirming {} with {CONFIRM_BLOCKS} extra ABBA blocks",
                rule_sets.name()
            );
            for _ in 0..CONFIRM_BLOCKS {
                history.push(block(rule_sets)?);
            }
        }
    }
    Ok(judged(&histories))
}

/// The costs of the base and the head in the block with the median ratio of the two.
fn median(quantity: &Quantity, history: &[(Cost, Cost)]) -> (u64, u64) {
    let costs: Vec<_> = history
        .iter()
        .map(|&(base, head)| ((quantity.of)(base), (quantity.of)(head)))
        .collect();
    median_block(&costs)
}

fn breaks(quantity: &Quantity, history: &[(Cost, Cost)]) -> bool {
    let (base, head) = median(quantity, history);
    is_too_slow(base, head, quantity.limit)
}

fn judged(histories: &BTreeMap<RuleSets, Vec<(Cost, Cost)>>) -> Comparison {
    let mut table = String::from(
        "| Whole command | Cost | ABBA blocks | Base, s per run | Head, s per run | Head / base \
         | Blocks, lowest to highest | Limit |\n\
         | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |\n",
    );
    let mut too_slow = Vec::new();
    for (rule_sets, history) in histories {
        for quantity in &QUANTITIES {
            let (base, head) = median(quantity, history);
            let slower = is_too_slow(base, head, quantity.limit);
            let ratio = format_percent(head, base, quantity.limit, slower);
            let [lowest, highest] = spread(quantity, history);
            let limit = limit_percent(quantity.limit);
            writeln!(
                table,
                "| {}, {THREADS} threads | {} | {} | {} | {} | {ratio}{} | {lowest} to {highest} \
                 | <= {limit} |",
                rule_sets.name(),
                quantity.name,
                history.len(),
                seconds(base / 2),
                seconds(head / 2),
                if slower { ", too slow" } else { "" },
            )
            .expect("writing to a String cannot fail");
            if slower {
                too_slow.push(format!(
                    "{} under {} ({ratio}, limit {limit})",
                    quantity.name,
                    rule_sets.name()
                ));
            }
        }
    }
    let too_slow = (!too_slow.is_empty()).then(|| {
        format!(
            "the head's command costs more than its limit: {}",
            too_slow.join("; ")
        )
    });
    Comparison { table, too_slow }
}

/// The lowest and the highest ratio of the head to the base over the blocks.
fn spread(quantity: &Quantity, history: &[(Cost, Cost)]) -> [String; 2] {
    let mut ratios: Vec<_> = history
        .iter()
        .map(|&(base, head)| {
            let (base, head) = ((quantity.of)(base), (quantity.of)(head));
            (
                u128::from(head) * 1000 / u128::from(base.max(1)),
                format_percent(head, base, quantity.limit, false),
            )
        })
        .collect();
    ratios.sort_unstable();
    [ratios.first(), ratios.last()].map(|ratio| ratio.expect("at least one block").1.clone())
}

/// Microseconds as seconds with two decimals.
fn seconds(microseconds: u64) -> String {
    let hundredths = (microseconds + 5_000) / 10_000;
    format!("{}.{:02}", hundredths / 100, hundredths % 100)
}

/// Runs `command` to its end and gives what it cost. A clip can pass or fail, so exit code 1 is as
/// good as 0. Any other means that the command gave no verdict.
fn cost_of(mut command: Command) -> Result<Cost, String> {
    let program = PathBuf::from(command.get_program());
    let ended_before = ticks_of_ended_children()?;
    let started = Instant::now();
    let mut child = command
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|error| format!("cannot run {}: {error}", program.display()))?;
    let mut threads = BTreeMap::new();
    let status = ended(&mut child, &mut threads)
        .map_err(|error| format!("cannot wait for {}: {error}", program.display()))?;
    let time = started.elapsed();
    if !status.success() {
        return Err(format!(
            "{} ended with {status}, but {CLIP} passes under every rule set",
            program.display()
        ));
    }
    let processor = ticks_of_ended_children()? - ended_before;
    let busiest = threads.values().copied().max().unwrap_or(0);
    Ok(Cost {
        time: u64::try_from(time.as_micros()).unwrap_or(u64::MAX),
        processor: microseconds(processor),
        busiest_thread: busiest / 1_000,
    })
}

/// Waits for `child` and keeps the newest processor time of each of its threads in `threads`, in
/// nanoseconds.
fn ended(child: &mut Child, threads: &mut BTreeMap<u64, u64>) -> std::io::Result<ExitStatus> {
    let tasks = PathBuf::from(format!("/proc/{}/task", child.id()));
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        // The threads and the process can end between two reads.
        for task in fs::read_dir(&tasks).into_iter().flatten().flatten() {
            let id = task.file_name().to_str().and_then(|id| id.parse().ok());
            // The first number of this file is the time the thread ran.
            let ran = fs::read_to_string(task.path().join("schedstat"))
                .ok()
                .and_then(|stat| stat.split_whitespace().next()?.parse().ok());
            if let (Some(id), Some(ran)) = (id, ran) {
                threads.insert(id, ran);
            }
        }
        thread::sleep(SAMPLED_EVERY);
    }
}

/// The place of the user time of the children that ended and were waited for in a `stat` file of
/// `/proc`, counted from the state. Their system time follows it.
const ENDED_CHILDREN: usize = 13;

fn ticks_of_ended_children() -> Result<u64, String> {
    fs::read_to_string("/proc/self/stat")
        .ok()
        .and_then(|stat| ticks(&stat))
        .ok_or_else(|| "cannot read the processor time from /proc/self/stat".to_owned())
}

/// The user and the system time of the ended children in a `stat` file. The name of the program
/// stands before the state in brackets and can hold any character, also a bracket.
fn ticks(stat: &str) -> Option<u64> {
    let (_, after_the_name) = stat.rsplit_once(')')?;
    let mut fields = after_the_name.split_whitespace().skip(ENDED_CHILDREN);
    let user: u64 = fields.next()?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    Some(user + system)
}

fn microseconds(ticks: u64) -> u64 {
    ticks * 1_000_000 / TICKS_PER_SECOND
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: u64 = 1_000_000;

    fn cost(time: u64, processor: u64, busiest_thread: u64) -> Cost {
        Cost {
            time,
            processor,
            busiest_thread,
        }
    }

    #[test]
    fn each_program_gets_the_options_its_help_names() {
        let old = "--standard <ID>\n--memory-mb <MEGABYTES>\n";
        let new = "--rule-set <ID>\n--memory <SIZE>\n";
        assert_eq!(
            options(old, RuleSets::Ofcom),
            [
                "--threads",
                "24",
                "--memory-mb",
                "20000",
                "--standard",
                "ofcom-annex-1"
            ]
        );
        assert_eq!(
            options(new, RuleSets::Ofcom),
            ["--threads", "24", "--memory", "20GB", "--rule-set", "ofcom"]
        );
        assert_eq!(
            options(new, RuleSets::AllSix),
            ["--threads", "24", "--memory", "20GB"]
        );
    }

    #[test]
    fn the_processor_time_is_read_past_a_name_with_brackets_and_spaces() {
        let stat = "17 (a) b (c) R 1 17 17 0 -1 4194560 9 8 7 6 120 30 400 50 20 0 3 0 99";
        assert_eq!(ticks(stat), Some(450));
        assert_eq!(ticks("17 (a) R 1"), None);
    }

    /// The loss of version 0.7.0: the threads together take little longer, and one of them a third.
    #[test]
    fn more_work_of_the_busiest_thread_alone_is_too_slow() {
        let base = cost(10 * SECOND, 100 * SECOND, 8 * SECOND);
        let head = cost(12 * SECOND, 105 * SECOND, 10 * SECOND);
        let mut runs = 0;
        let comparison = compare_runs(|side, _| {
            runs += 1;
            Ok(if side == Side::Base { base } else { head })
        })
        .expect("runs without errors");
        // Two runs before the blocks, and both choices of rule sets are confirmed.
        assert_eq!(runs, 2 + 2 * 4 * (INITIAL_BLOCKS + CONFIRM_BLOCKS));
        let reason = comparison.too_slow.expect("too slow");
        assert_eq!(
            reason,
            "the head's command costs more than its limit: processor time of the busiest thread \
             under all six (125.0%, limit 115%); processor time of the busiest thread under Ofcom \
             (125.0%, limit 115%)"
        );
        assert!(
            comparison.table.contains(
                "| Ofcom, 24 threads | processor time | 5 | 100.00 | 105.00 | 105.0% \
                 | 105.0% to 105.0% | <= 110% |\n"
            ),
            "{}",
            comparison.table
        );
    }

    #[test]
    fn a_single_slow_block_is_confirmed_and_passes() {
        let base = cost(10 * SECOND, 100 * SECOND, 8 * SECOND);
        let mut runs = 0;
        let comparison = compare_runs(|_, _| {
            runs += 1;
            Ok(base)
        })
        .expect("runs without errors");
        assert_eq!(runs, 2 + 2 * 4 * INITIAL_BLOCKS);
        assert_eq!(comparison.too_slow, None);

        let mut heads = 0;
        let comparison = compare_runs(|side, _| {
            heads += usize::from(side == Side::Head);
            // Two of the first three blocks of a choice of rule sets are disturbed.
            let disturbed = side == Side::Head && heads > 1 && heads <= 9;
            Ok(if disturbed {
                cost(20 * SECOND, 130 * SECOND, 12 * SECOND)
            } else {
                base
            })
        })
        .expect("runs without errors");
        assert_eq!(comparison.too_slow, None);
        assert!(
            comparison.table.contains("100.0% to 130.0%"),
            "{}",
            comparison.table
        );
    }

    #[test]
    fn a_failed_run_ends_the_comparison() {
        let error = compare_runs(|_, _| Err("no verdict".to_owned()))
            .err()
            .expect("an error");
        assert_eq!(error, "no verdict");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_run_costs_what_its_threads_used() {
        let shell = |body: &str| {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", body]);
            cost_of(command)
        };
        let busy = shell("n=0; while [ $n -lt 400000 ]; do n=$((n + 1)); done").expect("a pass");
        assert!(busy.time > 0, "{busy:?}");
        assert!(busy.processor > 0, "{busy:?}");
        assert!(busy.busiest_thread > 0, "{busy:?}");
        let error = shell("exit 1").expect_err("a failure costs the report more work");
        assert!(error.contains("/bin/sh"), "{error}");
    }
}
