//! Compares what the whole command `seizurecheck` costs between two release builds, on a real clip
//! and with both reports, and fails on a clear slowdown.
//!
//! `benchmark.rs` measures the analysis of pictures prepared in memory. This module adds what a
//! film costs around that: the decoder, the queues between the threads, the reports and the memory
//! allocator of the release archives. It reads three costs of each run:
//!
//! - the time,
//! - the processor time of all threads together, which shows added work in any thread,
//! - the processor time of the busiest thread, or of the three busiest under all six rule sets,
//!   which shows work that the other threads wait for.
//!   It grows even where the work of all threads together does not.
//!
//! The kernel counts processor time in `/proc`, so the comparison runs on Linux alone.
//!
//! See `docs/adr/0607-the-speed-check-also-measures-the-whole-command-on-a-real-clip.md`.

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
    self, Comparison, INITIAL_BLOCKS, format_percent, is_too_slow, limit_percent, median_block,
};
use crate::{dist, ffmpeg};

/// The clip of the footage list that is measured: eight seconds of a 1080p film at 24 pictures a
/// second, with fine detail that moves in every one of them. The command gets no time range, because
/// it checks a part of a file in another way than a whole one.
///
/// The clip passes under all six rule sets. For a failure the HTML report counts frames once more,
/// at most three times for a rule set. That is little for a film and much for a clip.
pub const CLIP: &str = "tears-of-steel-robots-bridge-1080p.mov";

/// The threads each run gets, on any machine: the command picks its queues, workers and memory by
/// this number, and a film is checked on a machine with about as many.
const THREADS: &str = "24";

/// The memory each run may take, in gigabytes. The command analyses pictures of a film side by
/// side only where this covers its estimate, about 17 GB at 1080p under all six rule sets. A short
/// clip fills a small part of it.
const MEMORY_GB: u32 = 20;

/// The blocks that confirm a cost over its limit. `benchmark.rs` runs two. Here the threads share
/// their work by chance, so the busiest ones differ more from run to run, and the median of nine
/// blocks lies closer to the true ratio than that of five.
const CONFIRM_BLOCKS: usize = 6;

/// How often the threads of a run are read. The busiest thread can use this much more before the
/// run ends.
const SAMPLED_EVERY: Duration = Duration::from_millis(5);

/// One second has this many of the ticks that Linux counts the processor time of processes in. It is
/// the same on every architecture Rust's standard library runs on.
const TICKS_PER_SECOND: u64 = 100;

/// The name of a thread as Linux keeps it, at most 15 bytes and zeros after them. A thread that the
/// program doesn't name has the name of the one that started it, mostly the program's own.
type ThreadName = [u8; 16];

/// What a run cost, in microseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Cost {
    time: u64,
    processor: u64,
    busiest_thread: u64,
    three_busiest_threads: u64,
    /// The name of the busiest thread.
    busiest: ThreadName,
}

impl Cost {
    fn plus(self, other: Self) -> Self {
        Self {
            time: self.time + other.time,
            processor: self.processor + other.processor,
            busiest_thread: self.busiest_thread + other.busiest_thread,
            three_busiest_threads: self.three_busiest_threads + other.three_busiest_threads,
            busiest: if other.busiest_thread > self.busiest_thread {
                other.busiest
            } else {
                self.busiest
            },
        }
    }
}

/// A cost that is compared. One without a limit is only shown.
struct Quantity {
    name: &'static str,
    of: fn(Cost) -> u64,
    limit: Option<(u64, u64)>,
}

const TIME: Quantity = Quantity {
    name: "time",
    of: |cost| cost.time,
    limit: Some((115, 100)),
};

const PROCESSOR: Quantity = Quantity {
    name: "processor time",
    of: |cost| cost.processor,
    limit: Some((105, 100)),
};

const BUSIEST_THREAD: Quantity = Quantity {
    name: "processor time of the busiest thread",
    of: |cost| cost.busiest_thread,
    limit: Some((110, 100)),
};

const BUSIEST_THREAD_SHOWN: Quantity = Quantity {
    limit: None,
    ..BUSIEST_THREAD
};

const THREE_BUSIEST_THREADS: Quantity = Quantity {
    name: "processor time of the three busiest threads",
    of: |cost| cost.three_busiest_threads,
    limit: Some((110, 100)),
};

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

    /// The costs of the head that are compared with the base's. Other work on the machine changes
    /// the time most, so its limit is the widest.
    ///
    /// Under all six rule sets the busiest thread of an unchanged program takes from 1% to 13% longer
    /// than the baseline's, depending on the kind of processor. The three busiest together differ
    /// less, so they have the limit there and the busiest one is only shown.
    fn quantities(self) -> &'static [Quantity] {
        match self {
            Self::AllSix => &[TIME, PROCESSOR, THREE_BUSIEST_THREADS, BUSIEST_THREAD_SHOWN],
            Self::Ofcom => &[TIME, PROCESSOR, BUSIEST_THREAD],
        }
    }
}

/// Which of the two programs a run is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Base,
    Head,
}

/// The options of a run. The pinned baseline has other names for some of them than the head, so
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
            if help.contains("ofcom-2017") {
                ["--rule-set", "ofcom-2017"]
            } else if help.contains("--rule-set") {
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

/// Only Linux tells the processor time of a thread in `/proc`.
pub fn refuse_other_systems() -> Result<(), String> {
    if cfg!(target_os = "linux") {
        Ok(())
    } else {
        Err("the whole command is measured on Linux alone".to_owned())
    }
}

/// Compares the programs at `base` and `head` on the clip at `clip`.
pub fn compare(base: &Path, head: &Path, clip: &Path) -> Result<Comparison, String> {
    refuse_other_systems()?;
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
/// examples: a cost over its limit after the first blocks is confirmed with [`CONFIRM_BLOCKS`] more
/// before it counts.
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
        if rule_sets
            .quantities()
            .iter()
            .any(|quantity| breaks(quantity, history))
        {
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
    quantity
        .limit
        .is_some_and(|limit| is_too_slow(base, head, limit))
}

fn judged(histories: &BTreeMap<RuleSets, Vec<(Cost, Cost)>>) -> Comparison {
    let mut table = String::from(
        "| Whole command | Cost | ABBA blocks | Base, s per run | Head, s per run | Head / base \
         | Blocks, lowest to highest | Limit |\n\
         | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |\n",
    );
    let mut too_slow = Vec::new();
    for (rule_sets, history) in histories {
        for quantity in rule_sets.quantities() {
            let (base, head) = median(quantity, history);
            let slower = breaks(quantity, history);
            let ratio = percent(quantity, base, head, slower);
            let [lowest, highest] = spread(quantity, history);
            let limit = quantity.limit.map(limit_percent);
            writeln!(
                table,
                "| {}, {THREADS} threads | {}{} | {} | {} | {} | {ratio}{} | {lowest} to {highest} \
                 | {} |",
                rule_sets.name(),
                quantity.name,
                if quantity.limit.is_none() {
                    format!(" (`{}`), for information", busiest_name(history))
                } else {
                    String::new()
                },
                history.len(),
                seconds(base / 2),
                seconds(head / 2),
                if slower { ", too slow" } else { "" },
                limit
                    .as_ref()
                    .map_or_else(|| "none".to_owned(), |limit| format!("<= {limit}")),
            )
            .expect("writing to a String cannot fail");
            if let (true, Some(limit)) = (slower, limit) {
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

/// The name of the thread of the head that was the busiest in the most blocks.
fn busiest_name(history: &[(Cost, Cost)]) -> String {
    let mut blocks: BTreeMap<ThreadName, usize> = BTreeMap::new();
    for (_, head) in history {
        *blocks.entry(head.busiest).or_default() += 1;
    }
    let name = blocks
        .into_iter()
        .max_by_key(|&(_, count)| count)
        .map_or(ThreadName::default(), |(name, _)| name);
    let end = name.iter().position(|&byte| byte == 0);
    String::from_utf8_lossy(&name[..end.unwrap_or(name.len())]).into_owned()
}

/// The head as a percentage of the base.
fn percent(quantity: &Quantity, base: u64, head: u64, slower: bool) -> String {
    format_percent(head, base, quantity.limit.unwrap_or((1, 1)), slower)
}

/// The lowest and the highest ratio of the head to the base over the blocks.
fn spread(quantity: &Quantity, history: &[(Cost, Cost)]) -> [String; 2] {
    let mut ratios: Vec<_> = history
        .iter()
        .map(|&(base, head)| {
            let (base, head) = ((quantity.of)(base), (quantity.of)(head));
            (
                u128::from(head) * 1000 / u128::from(base.max(1)),
                percent(quantity, base, head, false),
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

/// Runs `command` to its end and gives what it cost. The clip passes under every rule set, so any
/// exit code but 0 is an error.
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
    cost_from(time, processor, threads.into_values().collect())
        .map_err(|error| format!("{}: {error}", program.display()))
}

/// What a run cost that took `time` and `processor` ticks, with the nanoseconds and the name of each
/// thread. A kernel that tells nothing about threads gives zeros. Then both programs would cost the
/// same and every loss would pass, so zeros are an error.
fn cost_from(
    time: Duration,
    processor: u64,
    mut busiest: Vec<(u64, ThreadName)>,
) -> Result<Cost, String> {
    busiest.sort_unstable_by(|a, b| b.cmp(a));
    if processor == 0 {
        return Err("the kernel tells no processor time of the run".to_owned());
    }
    if busiest.first().is_none_or(|&(ran, _)| ran < 1_000) {
        return Err("the kernel tells no processor time of the run's threads".to_owned());
    }
    Ok(Cost {
        time: u64::try_from(time.as_micros()).unwrap_or(u64::MAX),
        processor: microseconds(processor),
        busiest_thread: busiest.first().map_or(0, |&(ran, _)| ran) / 1_000,
        three_busiest_threads: busiest.iter().take(3).map(|&(ran, _)| ran).sum::<u64>() / 1_000,
        busiest: busiest
            .first()
            .map_or(ThreadName::default(), |&(_, name)| name),
    })
}

/// Waits for `child` and keeps the newest processor time of each of its threads in `threads`, in
/// nanoseconds, with the thread's name.
fn ended(
    child: &mut Child,
    threads: &mut BTreeMap<u64, (u64, ThreadName)>,
) -> std::io::Result<ExitStatus> {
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
            let read = fs::read(task.path().join("comm"));
            if let (Some(id), Some(ran), Ok(read)) = (id, ran, read) {
                let mut name = ThreadName::default();
                for (to, from) in name.iter_mut().zip(read.trim_ascii_end()) {
                    *to = *from;
                }
                threads.insert(id, (ran, name));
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

    /// A cost where the second and third busiest threads take as long as `next_threads` together.
    fn cost(time: u64, processor: u64, busiest_thread: u64, next_threads: u64) -> Cost {
        Cost {
            time,
            processor,
            busiest_thread,
            three_busiest_threads: busiest_thread + next_threads,
            busiest: *b"window-replay\0\0\0",
        }
    }

    #[test]
    fn each_program_gets_the_options_its_help_names() {
        let old = "--standard <ID>\n--memory-mb <MEGABYTES>\n";
        let without_editions = "--rule-set <ID>\n--memory <SIZE>\n  ofcom  Ofcom: ";
        let new = "--rule-set <ID>\n--memory <SIZE>\n  ofcom-2017  Ofcom 2017: ";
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
            options(without_editions, RuleSets::Ofcom),
            ["--threads", "24", "--memory", "20GB", "--rule-set", "ofcom"]
        );
        assert_eq!(
            options(new, RuleSets::Ofcom),
            [
                "--threads",
                "24",
                "--memory",
                "20GB",
                "--rule-set",
                "ofcom-2017"
            ]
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

    /// What the limit of all threads can't show: they take a twentieth longer together, and one of
    /// them more than a third.
    #[test]
    fn more_work_of_the_busiest_thread_alone_is_too_slow() {
        let base = cost(10 * SECOND, 100 * SECOND, 8 * SECOND, 12 * SECOND);
        let head = cost(11 * SECOND, 105 * SECOND, 11 * SECOND, 12 * SECOND);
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
            "the head's command costs more than its limit: processor time of the three busiest \
             threads under all six (115.0%, limit 110%); processor time of the busiest thread \
             under Ofcom (137.5%, limit 110%)"
        );
        assert!(
            comparison.table.contains(
                "| Ofcom, 24 threads | processor time | 9 | 100.00 | 105.00 | 105.0% \
                 | 105.0% to 105.0% | <= 105% |\n"
            ),
            "{}",
            comparison.table
        );
    }

    /// On one kind of processor the busiest thread of an unchanged program takes up to 13% longer
    /// than the baseline's under all six rule sets.
    #[test]
    fn a_busier_thread_that_the_next_two_make_up_for_passes_under_all_six_alone() {
        let base = cost(10 * SECOND, 100 * SECOND, 8 * SECOND, 12 * SECOND);
        let head = cost(10 * SECOND, 100 * SECOND, 9 * SECOND, 12 * SECOND);
        let comparison = compare_runs(|side, _| Ok(if side == Side::Base { base } else { head }))
            .expect("runs without errors");
        assert_eq!(
            comparison.too_slow.as_deref(),
            Some(
                "the head's command costs more than its limit: processor time of the busiest \
                 thread under Ofcom (112.5%, limit 110%)"
            )
        );
        assert!(
            comparison.table.contains(
                "| all six, 24 threads | processor time of the busiest thread (`window-replay`), \
                 for information | 3 | 8.00 | 9.00 | 112.5% | 112.5% to 112.5% | none |\n"
            ),
            "{}",
            comparison.table
        );
    }

    #[test]
    fn a_single_slow_block_is_confirmed_and_passes() {
        let base = cost(10 * SECOND, 100 * SECOND, 8 * SECOND, 12 * SECOND);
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
            // Of each choice of rule sets, two of the first three blocks and the first two that
            // confirm them are disturbed. That is most of five blocks, but not of nine.
            let block = heads.checked_sub(2).map(|run| run / 2);
            let disturbed = side == Side::Head && matches!(block, Some(0..=3 | 6 | 7 | 12 | 13));
            Ok(if disturbed {
                cost(20 * SECOND, 130 * SECOND, 12 * SECOND, 12 * SECOND)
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
    fn more_time_alone_is_too_slow() {
        let base = cost(100 * SECOND, 100 * SECOND, 8 * SECOND, 12 * SECOND);
        let head = cost(116 * SECOND, 100 * SECOND, 8 * SECOND, 12 * SECOND);
        let comparison = compare_runs(|side, _| Ok(if side == Side::Base { base } else { head }))
            .expect("runs without errors");
        assert_eq!(
            comparison.too_slow.as_deref(),
            Some(
                "the head's command costs more than its limit: time under all six (116.0%, limit \
                 115%); time under Ofcom (116.0%, limit 115%)"
            )
        );
    }

    #[test]
    fn each_block_runs_the_base_first_and_last() {
        let same = cost(SECOND, SECOND, SECOND, SECOND);
        let mut order = Vec::new();
        compare_runs(|side, rule_sets| {
            order.push((side, rule_sets));
            Ok(same)
        })
        .expect("runs without errors");
        let sides = |runs: &[(Side, RuleSets)]| -> Vec<Side> {
            runs.iter().map(|&(side, _)| side).collect()
        };
        assert_eq!(sides(&order[..2]), [Side::Base, Side::Head]);
        for (number, block) in order[2..].chunks(4).enumerate() {
            assert_eq!(
                sides(block),
                [Side::Base, Side::Head, Side::Head, Side::Base]
            );
            let rule_sets = RuleSets::ALL[number % 2];
            assert!(block.iter().all(|&(_, of)| of == rule_sets), "{block:?}");
        }
    }

    #[test]
    fn a_kernel_that_tells_nothing_about_threads_is_an_error() {
        let second = Duration::from_secs(1);
        let name = |bytes: &[u8]| {
            let mut name = ThreadName::default();
            name[..bytes.len()].copy_from_slice(bytes);
            name
        };
        for threads in [Vec::new(), vec![(0, name(b"one")), (0, name(b"two"))]] {
            let error = cost_from(second, 100, threads).expect_err("no thread ran");
            assert!(error.contains("threads"), "{error}");
        }
        let threads = vec![
            (3_000_000, name(b"three")),
            (5_000_000, name(b"five")),
            (1_000_000, name(b"one")),
            (4_000_000, name(b"four")),
        ];
        let error = cost_from(second, 0, threads.clone()).expect_err("no ticks");
        assert!(error.contains("of the run"), "{error}");
        assert_eq!(
            cost_from(second, 100, threads),
            Ok(Cost {
                time: SECOND,
                processor: SECOND,
                busiest_thread: 5_000,
                three_busiest_threads: 12_000,
                busiest: name(b"five"),
            })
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
        assert!(
            busy.three_busiest_threads >= busy.busiest_thread,
            "{busy:?}"
        );
        assert!(busy.busiest.starts_with(b"sh\0"), "{busy:?}");
        let error = shell("exit 1").expect_err("a failure costs the report more work");
        assert!(error.contains("/bin/sh"), "{error}");
    }
}
