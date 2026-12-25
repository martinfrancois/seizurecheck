//! Compares the speed of the analysis between two builds of the speed examples of
//! `seizurecheck-core` (`film_speed`, `analysis_speed` and `pattern_speed`) and fails on a
//! slowdown beyond each measurement's budget.
//!
//! Each block executes one complete balanced ABBA quartet on the same machine (`base`, `head`,
//! `head`, `base`) and aggregates its paired ratio `(head₁ + head₂) / (base₁ + base₂)` so
//! systematic first-slot or second-slot execution-order bias cancels cleanly. A measurement is
//! judged by the median block ratio across `INITIAL_BLOCKS` complete ABBA blocks; any measurement
//! that exceeds its budget after those blocks automatically runs `CONFIRM_BLOCKS` additional
//! complete ABBA blocks before failing.
//!
//! See `docs/adr/0127-the-benchmark-fails-when-the-head-takes-a-quarter-longer-than-the-base.md`
//! and `docs/adr/0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md`.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

use serde::Deserialize;
use tempfile::TempDir;

/// The single source of truth for the pinned baseline commit whose full 1080p *Dominion* timings
/// anchor the regression gate.
pub const BASELINE_FILE: &str = "docs/performance-baseline.toml";

/// Initial complete ABBA blocks run for every selected measurement (each block runs `base`,
/// `head`, `head`, `base`, i.e., 6 balanced executions of each build).
pub(crate) const INITIAL_BLOCKS: usize = 3;

/// Additional complete ABBA blocks run only when a measurement's initial median block ratio
/// exceeds its budget (bringing confirmed runs to 5 complete ABBA blocks, 10 balanced executions
/// of each build).
pub(crate) const CONFIRM_BLOCKS: usize = 2;

/// Frames per run of `analysis_speed` and `pattern_speed`.
const MICRO_FRAMES: u32 = 30;

/// Frames per run of `film_speed` (9.6 s of 1080p25 across panning micro-texture, active
/// flash/red bursts and two separated periodic stripe stretches).
const FILM_FRAMES: u32 = 240;

/// Minimum thread count for `film_speed` so `ParallelAnalyzer` always enables its bounded pass
/// and parallel replay fast path (`count >= 4`).
const FILM_MIN_THREADS: usize = 4;

/// All-six core feature-film slowdown limit: `105/100` (+5%, ADR 0405).
const FILM_ALL6_LIMIT: (u64, u64) = (105, 100);

/// Ofcom-only core feature-film slowdown limit: `115/100` (+15%, inside the 24.0% margin from
/// 12m05.83s to 15m00s, ADR 0405).
const FILM_OFCOM_LIMIT: (u64, u64) = (115, 100);

/// Microbenchmark slowdown limit: `5/4` (+25%, ADR 0127).
const MICRO_LIMIT: (u64, u64) = (5, 4);

/// Peak RSS growth limit for `film_speed` relative to the base build: `115/100` (+15%). It counts for
/// a base given with `--base` or as a directory. The programs of the pinned baseline print no peak, so
/// only the ceilings in [`BASELINE_FILE`] hold the head there.
const FILM_MEMORY_LIMIT: (u64, u64) = (115, 100);

/// Where `seizurecheck-core` keeps the speed examples. The pinned baseline takes them from the commit
/// that `programs` in [`BASELINE_FILE`] names, never from `head`, so that a change to the library's
/// interface can't stop them from compiling. Why:
/// `docs/adr/0604-the-pinned-baseline-is-measured-with-programs-written-for-it.md`.
const EXAMPLES_DIR: &str = "crates/seizurecheck-core/examples";

/// Which subset of measurements to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suite {
    /// Both `film_speed` feature-film gates and all 10 `analysis_speed`/`pattern_speed` cases.
    All,
    /// Only the two `film_speed` 1080p25 `ParallelAnalyzer` gates (`all six` and `Ofcom`).
    Film,
}

/// A key with a spelling mistake is an error, because it could be a ceiling that then holds nothing.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BaselineFile {
    commit: String,
    programs: Option<String>,
    #[serde(default)]
    film_all6_max_peak_kib: Option<u64>,
    #[serde(default)]
    film_ofcom_max_peak_kib: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default)]
struct MemoryCeilings {
    film_all6_max_peak_kib: Option<u64>,
    film_ofcom_max_peak_kib: Option<u64>,
}

impl MemoryCeilings {
    fn for_measurement(self, measurement: &Measurement) -> Option<u64> {
        if measurement.example != Example::Film {
            return None;
        }
        match measurement.arguments {
            ["all six"] => self.film_all6_max_peak_kib,
            ["Ofcom"] => self.film_ofcom_max_peak_kib,
            _ => None,
        }
    }
}

fn read_memory_ceilings(repository: &Path) -> Result<MemoryCeilings, String> {
    let path = repository.join(BASELINE_FILE);
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let parsed: BaselineFile =
        toml::from_str(&text).map_err(|error| format!("{BASELINE_FILE}: invalid TOML: {error}"))?;
    Ok(MemoryCeilings {
        film_all6_max_peak_kib: parsed.film_all6_max_peak_kib,
        film_ofcom_max_peak_kib: parsed.film_ofcom_max_peak_kib,
    })
}

/// Gives an error when `block` has no peak of the head where a ceiling holds it. Without this, a
/// change to what `film_speed` prints would switch the ceiling off and nobody would see it. Only
/// Linux gives the peak.
fn check_the_peak_was_read(
    measurement: &Measurement,
    block: &AbbaBlock,
    ceilings: MemoryCeilings,
) -> Result<(), String> {
    if cfg!(target_os = "linux")
        && block.head_peak_kb.is_none()
        && ceilings.for_measurement(measurement).is_some()
    {
        return Err(format!(
            "{} {} of the head printed no peak memory, and {BASELINE_FILE} sets a ceiling for it",
            measurement.example.program(),
            measurement.arguments.join(" "),
        ));
    }
    Ok(())
}

/// Reads and validates the 40-character lowercase hex baseline commit from [`BASELINE_FILE`].
pub fn pinned_baseline_commit(repository: &Path) -> Result<String, String> {
    let path = repository.join(BASELINE_FILE);
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    parse_baseline_commit(&text).map_err(|problem| format!("{BASELINE_FILE}: {problem}"))
}

fn parse_baseline_commit(text: &str) -> Result<String, String> {
    let parsed: BaselineFile =
        toml::from_str(text).map_err(|error| format!("invalid TOML: {error}"))?;
    full_sha("commit", &parsed.commit)
}

/// The commit whose speed examples measure the commit `base`, a full hash: the one `programs` in
/// [`BASELINE_FILE`] names for the pinned baseline, and `None`, its own examples, for any other.
fn programs_for(repository: &Path, base: &str) -> Result<Option<String>, String> {
    if base != pinned_baseline_commit(repository)? {
        return Ok(None);
    }
    let path = repository.join(BASELINE_FILE);
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    parse_programs_commit(&text)
        .map(Some)
        .map_err(|problem| format!("{BASELINE_FILE}: {problem}"))
}

fn parse_programs_commit(text: &str) -> Result<String, String> {
    let parsed: BaselineFile =
        toml::from_str(text).map_err(|error| format!("invalid TOML: {error}"))?;
    full_sha("programs", &parsed.programs.unwrap_or_default())
}

fn full_sha(name: &str, value: &str) -> Result<String, String> {
    let commit = value.trim();
    let valid_sha = commit.len() == 40
        && commit
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    if !valid_sha {
        return Err(format!(
            "{name} must be a 40-character lowercase hex SHA, got {commit:?}"
        ));
    }
    Ok(commit.to_owned())
}

/// A speed example of `seizurecheck-core`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Example {
    /// `film_speed`, exercising `ParallelAnalyzer` + `PlanarYCbCr8` batching, bit-sliced counters,
    /// lazy red-share, quantized pattern bounding and multi-stretch parallel pattern replay.
    Film,
    /// `analysis_speed`, whose time per frame is that of the whole single-frame analysis.
    Analysis,
    /// `pattern_speed`, whose time compared is the pattern check's own part of the time per frame,
    /// so that a slowdown of the pattern check is not hidden by the stages before it.
    Pattern,
}

impl Example {
    /// The name of the example's Cargo target.
    fn program(self) -> &'static str {
        match self {
            Self::Film => "film_speed",
            Self::Analysis => "analysis_speed",
            Self::Pattern => "pattern_speed",
        }
    }

    /// Executable filename on the current host platform.
    fn executable(self) -> String {
        format!("{}{}", self.program(), env::consts::EXE_SUFFIX)
    }

    /// Frames passed via `--frames` for each run of this example.
    fn frames(self) -> u32 {
        match self {
            Self::Film => FILM_FRAMES,
            Self::Analysis | Self::Pattern => MICRO_FRAMES,
        }
    }
}

/// Which printed timing value on a benchmark line is compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Metric {
    /// Whole per-frame time printed immediately after `": "`.
    Total,
    /// Isolated pattern-check delta printed after `", the pattern check "` in `pattern_speed`.
    PatternDelta,
}

impl Metric {
    fn time_after(self) -> &'static str {
        match self {
            Self::Total => ": ",
            Self::PatternDelta => ", the pattern check ",
        }
    }
}

/// One measurement: an example, the arguments that choose what it analyses at 1920 by 1080,
/// metric selector, thread count and slowdown budget `(numerator, denominator)`.
struct Measurement {
    example: Example,
    arguments: &'static [&'static str],
    metric: Metric,
    threads: usize,
    limit: (u64, u64),
}

impl Measurement {
    /// The analysis threads on a machine with `processors` processors.
    fn threads(&self, processors: usize) -> usize {
        match self.example {
            // `ParallelAnalyzer` enables its bounded + replay fast path only at `threads >= 4`.
            Example::Film => self.threads.max(FILM_MIN_THREADS),
            Example::Analysis | Example::Pattern => self.threads.min(processors.max(1)),
        }
    }
}

/// What is measured. The first two entries guard the 1080p25 feature-film `ParallelAnalyzer` fast
/// paths for all six rule sets and Ofcom alone (ADR 0405). The remaining ten entries are the
/// microbenchmarks of ADR 0127.
const MEASUREMENTS: [Measurement; 12] = [
    Measurement {
        example: Example::Film,
        arguments: &["all six"],
        metric: Metric::Total,
        threads: 4,
        limit: FILM_ALL6_LIMIT,
    },
    Measurement {
        example: Example::Film,
        arguments: &["Ofcom"],
        metric: Metric::Total,
        threads: 4,
        limit: FILM_OFCOM_LIMIT,
    },
    Measurement {
        example: Example::Analysis,
        arguments: &["all six", "--content", "sRGB", "--picture", "still"],
        metric: Metric::Total,
        threads: 1,
        limit: MICRO_LIMIT,
    },
    Measurement {
        example: Example::Analysis,
        arguments: &["all six", "--content", "sRGB", "--picture", "flashing"],
        metric: Metric::Total,
        threads: 1,
        limit: MICRO_LIMIT,
    },
    Measurement {
        example: Example::Analysis,
        arguments: &["all six", "--content", "SDR video", "--picture", "pan"],
        metric: Metric::Total,
        threads: 1,
        limit: MICRO_LIMIT,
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
        metric: Metric::Total,
        threads: 1,
        limit: MICRO_LIMIT,
    },
    Measurement {
        example: Example::Analysis,
        arguments: &["all six", "--content", "sRGB", "--picture", "still"],
        metric: Metric::Total,
        threads: 4,
        limit: MICRO_LIMIT,
    },
    Measurement {
        example: Example::Analysis,
        arguments: &["all six", "--content", "SDR video", "--picture", "pan"],
        metric: Metric::Total,
        threads: 4,
        limit: MICRO_LIMIT,
    },
    // Uniform grey's pattern check is now < 0.1 ms/frame (below flash-pass noise), so compare
    // total time with the pattern check rather than subtracting two separate runs.
    Measurement {
        example: Example::Pattern,
        arguments: &["--picture", "uniform grey"],
        metric: Metric::Total,
        threads: 1,
        limit: MICRO_LIMIT,
    },
    Measurement {
        example: Example::Pattern,
        arguments: &["--picture", "stripes, period 20 pixels"],
        metric: Metric::PatternDelta,
        threads: 1,
        limit: MICRO_LIMIT,
    },
    Measurement {
        example: Example::Pattern,
        arguments: &["--picture", "binary noise per pixel"],
        metric: Metric::PatternDelta,
        threads: 1,
        limit: MICRO_LIMIT,
    },
    Measurement {
        example: Example::Pattern,
        arguments: &["--picture", "binary noise per pixel"],
        metric: Metric::PatternDelta,
        threads: 4,
        limit: MICRO_LIMIT,
    },
];

/// What a comparison found.
pub struct Comparison {
    /// The table of the results, in Markdown.
    pub table: String,
    /// Why the head build fails the comparison, if it does.
    pub too_slow: Option<String>,
}

/// Runs the selected benchmark suite against two pre-built example directories without baseline
/// memory ceilings.
#[cfg(all(test, unix))]
fn compare_suite(base: &Path, head: &Path, suite: Suite) -> Result<Comparison, String> {
    let base_bins = directory_executables(base, suite);
    let head_bins = directory_executables(head, suite);
    compare_executables(&base_bins, &head_bins, suite, MemoryCeilings::default())
}

/// Runs the selected benchmark suite against two pre-built example directories, also enforcing any
/// optional peak-RSS ceilings configured in `repository/docs/performance-baseline.toml`.
pub fn compare_suite_with_baseline(
    base: &Path,
    head: &Path,
    suite: Suite,
    repository: &Path,
) -> Result<Comparison, String> {
    let base_bins = directory_executables(base, suite);
    let head_bins = directory_executables(head, suite);
    let ceilings = read_memory_ceilings(repository)?;
    compare_executables(&base_bins, &head_bins, suite, ceilings)
}

fn directory_executables(directory: &Path, suite: Suite) -> BTreeMap<String, PathBuf> {
    let examples: &[Example] = match suite {
        Suite::Film => &[Example::Film],
        Suite::All => &[Example::Film, Example::Analysis, Example::Pattern],
    };
    examples
        .iter()
        .map(|example| {
            (
                example.program().to_owned(),
                directory.join(example.executable()),
            )
        })
        .collect()
}

fn compare_executables(
    base_bins: &BTreeMap<String, PathBuf>,
    head_bins: &BTreeMap<String, PathBuf>,
    suite: Suite,
    memory_ceilings: MemoryCeilings,
) -> Result<Comparison, String> {
    let processors = thread::available_parallelism().map_or(1, usize::from);
    let selected: Vec<&Measurement> = MEASUREMENTS
        .iter()
        .filter(|measurement| match suite {
            Suite::All => true,
            Suite::Film => measurement.example == Example::Film,
        })
        .collect();

    // One untimed warmup on `film_speed` stabilizes CPU clocks and allocator caches before
    // paired ABBA timing starts.
    for measurement in &selected {
        if measurement.example == Example::Film {
            let threads = measurement.threads(processors);
            let base_bin = lookup_executable(base_bins, measurement.example)?;
            let head_bin = lookup_executable(head_bins, measurement.example)?;
            let base_warm = run_example(base_bin, measurement, threads)?;
            let head_warm = run_example(head_bin, measurement, threads)?;
            verify_matching_digest(measurement, &base_warm, &head_warm)?;
        }
    }

    let mut blocks: Vec<Vec<(u64, u64)>> = vec![Vec::with_capacity(INITIAL_BLOCKS); selected.len()];
    let mut mem_blocks: Vec<Vec<(Option<u64>, u64)>> =
        vec![Vec::with_capacity(INITIAL_BLOCKS); selected.len()];
    for block in 0..INITIAL_BLOCKS {
        eprintln!("ABBA block {} of {INITIAL_BLOCKS}", block + 1);
        for ((measurement, history), mem_history) in
            selected.iter().zip(&mut blocks).zip(&mut mem_blocks)
        {
            let threads = measurement.threads(processors);
            let base_bin = lookup_executable(base_bins, measurement.example)?;
            let head_bin = lookup_executable(head_bins, measurement.example)?;
            let res = run_abba_block(base_bin, head_bin, measurement, threads)?;
            check_the_peak_was_read(measurement, &res, memory_ceilings)?;
            history.push((res.base_us, res.head_us));
            if let Some(head_kb) = res.head_peak_kb {
                mem_history.push((res.base_peak_kb, head_kb));
            }
        }
    }

    // Any measurement that exceeds its budget after the initial blocks gets extra complete ABBA
    // confirmation blocks before failing.
    for ((measurement, history), mem_history) in
        selected.iter().zip(&mut blocks).zip(&mut mem_blocks)
    {
        let (base_sum, head_sum) = median_block(history);
        let mem_over = measurement.example == Example::Film
            && !mem_history.is_empty()
            && memory_exceeds_budget(mem_history, memory_ceilings.for_measurement(measurement));
        if is_too_slow(base_sum, head_sum, measurement.limit) || mem_over {
            let threads = measurement.threads(processors);
            let base_bin = lookup_executable(base_bins, measurement.example)?;
            let head_bin = lookup_executable(head_bins, measurement.example)?;
            eprintln!(
                "confirming {} {} ({} threads) with {CONFIRM_BLOCKS} extra ABBA blocks",
                measurement.example.program(),
                measurement.arguments.join(" "),
                threads
            );
            for _ in 0..CONFIRM_BLOCKS {
                let res = run_abba_block(base_bin, head_bin, measurement, threads)?;
                check_the_peak_was_read(measurement, &res, memory_ceilings)?;
                history.push((res.base_us, res.head_us));
                if let Some(head_kb) = res.head_peak_kb {
                    mem_history.push((res.base_peak_kb, head_kb));
                }
            }
        }
    }

    let mut table = String::new();
    let mut too_slow = Vec::new();
    append_speed_table(&mut table, &mut too_slow, &selected, &blocks, processors);
    append_memory_table(
        &mut table,
        &mut too_slow,
        &selected,
        &mem_blocks,
        processors,
        memory_ceilings,
    );

    let too_slow = (!too_slow.is_empty()).then(|| {
        format!(
            "the head build exceeded its benchmark limit on: {}",
            too_slow.join("; ")
        )
    });
    Ok(Comparison { table, too_slow })
}

fn append_speed_table(
    table: &mut String,
    too_slow: &mut Vec<String>,
    selected: &[&Measurement],
    blocks: &[Vec<(u64, u64)>],
    processors: usize,
) {
    table.push_str(
        "| Example | Arguments | Threads | ABBA blocks | Base, ms per frame | Head, ms per frame \
         | Head / base | Limit |\n| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |\n",
    );
    for (measurement, history) in selected.iter().zip(blocks) {
        let (base_sum, head_sum) = median_block(history);
        let slower = is_too_slow(base_sum, head_sum, measurement.limit);
        let example = measurement.example.program();
        let arguments = measurement.arguments.join(" ");
        let threads = measurement.threads(processors);
        let ratio_text = format_percent(head_sum, base_sum, measurement.limit, slower);
        writeln!(
            table,
            "| {example} | {arguments} | {threads} | {} | {} | {} | {ratio_text}{} | <= {} |",
            history.len(),
            milliseconds(base_sum.div_ceil(2)),
            milliseconds(head_sum.div_ceil(2)),
            if slower { ", too slow" } else { "" },
            limit_percent(measurement.limit),
        )
        .expect("writing to a String cannot fail");
        if slower {
            too_slow.push(format!(
                "{example} {arguments} on {threads} threads ({ratio_text}, limit {})",
                limit_percent(measurement.limit),
            ));
        }
    }
}

fn format_mib(kib: u64) -> String {
    let tenths = (u128::from(kib) * 10 + 512) / 1024;
    format!("{}.{}", tenths / 10, tenths % 10)
}

fn median_memory(history: &[(Option<u64>, u64)]) -> (Option<u64>, u64) {
    let paired: Vec<(u64, u64)> = history
        .iter()
        .filter_map(|&(b, h)| b.map(|base| (base, h)))
        .collect();
    if paired.len() == history.len() {
        let (base_kb, head_kb) = median_block(&paired);
        return (Some(base_kb), head_kb);
    }
    let mut heads: Vec<u64> = history.iter().map(|&(_, h)| h).collect();
    heads.sort_unstable();
    (None, heads[heads.len() / 2])
}

fn memory_exceeds_budget(history: &[(Option<u64>, u64)], ceiling: Option<u64>) -> bool {
    let (base_kb, head_kb) = median_memory(history);
    let over_ratio = base_kb.is_some_and(|b| is_too_slow(b, head_kb, FILM_MEMORY_LIMIT));
    let over_ceiling = ceiling.is_some_and(|cap| head_kb > cap);
    over_ratio || over_ceiling
}

fn append_memory_table(
    table: &mut String,
    too_slow: &mut Vec<String>,
    selected: &[&Measurement],
    mem_blocks: &[Vec<(Option<u64>, u64)>],
    processors: usize,
    memory_ceilings: MemoryCeilings,
) {
    let mut mem_rows = Vec::new();
    for (measurement, mem_history) in selected.iter().zip(mem_blocks) {
        if measurement.example != Example::Film || mem_history.is_empty() {
            continue;
        }
        let (base_kb, head_kb) = median_memory(mem_history);
        let ceiling = memory_ceilings.for_measurement(measurement);
        if base_kb.is_none() && ceiling.is_none() {
            continue;
        }
        let over_ratio = base_kb.is_some_and(|b| is_too_slow(b, head_kb, FILM_MEMORY_LIMIT));
        let over_ceiling = ceiling.is_some_and(|cap| head_kb > cap);
        let over = over_ratio || over_ceiling;
        let example = measurement.example.program();
        let arguments = measurement.arguments.join(" ");
        let threads = measurement.threads(processors);
        let head_mib = format_mib(head_kb);
        let (base_cell, ratio_text, limit_text) = match (base_kb, ceiling) {
            (Some(b), Some(cap)) => (
                format!("{} MiB", format_mib(b)),
                format_percent(head_kb, b, FILM_MEMORY_LIMIT, over_ratio),
                format!(
                    "<= {}, <= {} MiB",
                    limit_percent(FILM_MEMORY_LIMIT),
                    format_mib(cap),
                ),
            ),
            (Some(b), None) => (
                format!("{} MiB", format_mib(b)),
                format_percent(head_kb, b, FILM_MEMORY_LIMIT, over_ratio),
                format!("<= {}", limit_percent(FILM_MEMORY_LIMIT)),
            ),
            (None, Some(cap)) => (
                String::from("n/a"),
                String::from("n/a"),
                format!("<= {} MiB", format_mib(cap)),
            ),
            (None, None) => unreachable!("skipped above"),
        };
        mem_rows.push(format!(
            "| {example} | {arguments} | {threads} | {base_cell} | {head_mib} MiB | \
             {ratio_text}{} | {limit_text} |",
            if over { ", too much memory" } else { "" },
        ));
        if over {
            too_slow.push(format!(
                "{example} {arguments} peak memory on {threads} threads ({head_mib} MiB vs \
                 {base_cell}, {ratio_text}, limit {limit_text})",
            ));
        }
    }
    if !mem_rows.is_empty() {
        table.push_str(
            "\n| Example | Arguments | Threads | Base peak RSS | Head peak RSS | Head / base | Limit |\n\
             | --- | --- | ---: | ---: | ---: | ---: | ---: |\n",
        );
        for row in mem_rows {
            table.push_str(&row);
            table.push('\n');
        }
    }
}

fn lookup_executable(
    executables: &BTreeMap<String, PathBuf>,
    example: Example,
) -> Result<&Path, String> {
    executables
        .get(example.program())
        .map(PathBuf::as_path)
        .ok_or_else(|| format!("missing built executable for example {}", example.program()))
}

struct WorktreeCleanup<'a> {
    repository: &'a Path,
    worktree: PathBuf,
}

impl Drop for WorktreeCleanup<'_> {
    fn drop(&mut self) {
        let _ = Command::new("git")
            .current_dir(self.repository)
            .args(["worktree", "remove", "--force"])
            .arg(&self.worktree)
            .status();
    }
}

/// Checks out `base_ref` in a temporary detached worktree and gives `compare` that checkout and a
/// directory for its builds. Both are gone afterwards.
pub fn beside_a_checkout_of(
    repository: &Path,
    base_ref: &str,
    compare: impl FnOnce(&Path, &Path) -> Result<Comparison, String>,
) -> Result<Comparison, String> {
    let temp =
        TempDir::new().map_err(|error| format!("cannot create temporary directory: {error}"))?;
    let base_worktree = temp.path().join("base");
    let base_target = temp.path().join("base-target");

    let status = Command::new("git")
        .current_dir(repository)
        .args(["worktree", "add", "--detach"])
        .arg(&base_worktree)
        .arg(base_ref)
        .status()
        .map_err(|error| format!("cannot run git worktree add: {error}"))?;
    if !status.success() {
        return Err(format!(
            "git worktree add --detach for {base_ref:?} failed with {status}; \
             if this is a shallow clone, fetch the baseline commit first: \
             git fetch origin {base_ref}"
        ));
    }

    let _cleanup = WorktreeCleanup {
        repository,
        worktree: base_worktree.clone(),
    };
    compare(&base_worktree, &base_target)
}

/// Checks out `base_ref`, with the speed examples that [`programs_for`] names, builds the release
/// examples for both revisions, and compares them.
pub fn compare_against_ref(
    repository: &Path,
    base_ref: &str,
    suite: Suite,
) -> Result<Comparison, String> {
    beside_a_checkout_of(repository, base_ref, |base, base_target| {
        if let Some(programs) = programs_for(repository, &checked_out_commit(base)?)? {
            stage_programs(base, &programs)?;
        }

        let examples: &[&str] = match suite {
            Suite::Film => &["film_speed"],
            Suite::All => &["film_speed", "analysis_speed", "pattern_speed"],
        };
        let base_bins = build_release_examples(base, Some(base_target), examples)?;
        let head_bins = build_release_examples(repository, None, examples)?;

        let memory_ceilings = read_memory_ceilings(repository)?;
        compare_executables(&base_bins, &head_bins, suite, memory_ceilings)
    })
}

fn build_release_examples(
    checkout: &Path,
    target_dir: Option<&Path>,
    examples: &[&str],
) -> Result<BTreeMap<String, PathBuf>, String> {
    let mut command = Command::new("cargo");
    // Let rustup resolve each checkout's own `rust-toolchain.toml`, matching `.github/workflows/benchmark.yml`.
    command
        .current_dir(checkout)
        .env_remove("RUSTUP_TOOLCHAIN")
        .args([
            "build",
            "--release",
            "--locked",
            "--message-format=json-render-diagnostics",
            "-p",
            "seizurecheck-core",
        ])
        .stderr(Stdio::inherit());
    for example in examples {
        command.args(["--example", example]);
    }
    if let Some(dir) = target_dir {
        command.env("CARGO_TARGET_DIR", dir);
    }
    let output = command
        .output()
        .map_err(|error| format!("cannot run cargo build in {}: {error}", checkout.display()))?;
    if !output.status.success() {
        return Err(format!(
            "cargo build --release failed in {} with {}",
            checkout.display(),
            output.status
        ));
    }
    let parsed = parse_example_executables(&String::from_utf8_lossy(&output.stdout));
    for example in examples {
        if !parsed.contains_key(*example) {
            return Err(format!(
                "cargo build in {} produced no executable for example {example}",
                checkout.display()
            ));
        }
    }
    Ok(parsed)
}

/// Extracts `example_name -> executable_path` from Cargo's `--message-format=json` output.
fn parse_example_executables(messages: &str) -> BTreeMap<String, PathBuf> {
    let mut executables = BTreeMap::new();
    for line in messages.lines() {
        let Ok(message) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if message["reason"] != "compiler-artifact" {
            continue;
        }
        let is_example = message["target"]["kind"]
            .as_array()
            .is_some_and(|kinds| kinds.iter().any(|kind| kind == "example"));
        if !is_example {
            continue;
        }
        if let (Some(name), Some(path)) = (
            message["target"]["name"].as_str(),
            message["executable"].as_str(),
        ) {
            executables.insert(name.to_owned(), PathBuf::from(path));
        }
    }
    executables
}

/// The full hash of the commit that `checkout` holds, whatever name it was checked out by.
fn checked_out_commit(checkout: &Path) -> Result<String, String> {
    let output = Command::new("git")
        .current_dir(checkout)
        .args(["rev-parse", "HEAD"])
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("cannot run git rev-parse: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git rev-parse HEAD failed in {} with {}",
            checkout.display(),
            output.status
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Puts the speed examples of the commit `programs` into the checkout `base_worktree`.
fn stage_programs(base_worktree: &Path, programs: &str) -> Result<(), String> {
    let status = Command::new("git")
        .current_dir(base_worktree)
        .args(["checkout", "--quiet", programs, "--", EXAMPLES_DIR])
        .status()
        .map_err(|error| format!("cannot run git checkout: {error}"))?;
    if !status.success() {
        return Err(format!(
            "cannot take {EXAMPLES_DIR} from {programs}, the programs of the baseline ({status}); \
             if this is a shallow clone, fetch that commit first: git fetch origin {programs}"
        ));
    }
    Ok(())
}

struct AbbaBlock {
    base_us: u64,
    head_us: u64,
    base_peak_kb: Option<u64>,
    head_peak_kb: Option<u64>,
}

/// Runs one complete balanced ABBA block (`base`, `head`, `head`, `base`) and returns
/// `(base₁ + base₂, head₁ + head₂)` in microseconds plus peak RSS in KiB after checking matching
/// input digests.
fn run_abba_block(
    base: &Path,
    head: &Path,
    measurement: &Measurement,
    threads: usize,
) -> Result<AbbaBlock, String> {
    let base_first = run_example(base, measurement, threads)?;
    let head_first = run_example(head, measurement, threads)?;
    let head_second = run_example(head, measurement, threads)?;
    let base_second = run_example(base, measurement, threads)?;
    verify_matching_digest(measurement, &base_first, &head_first)?;
    verify_matching_digest(measurement, &base_second, &head_second)?;
    Ok(AbbaBlock {
        base_us: base_first
            .microseconds
            .saturating_add(base_second.microseconds),
        head_us: head_first
            .microseconds
            .saturating_add(head_second.microseconds),
        base_peak_kb: match (base_first.peak_memory_kb, base_second.peak_memory_kb) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        },
        head_peak_kb: match (head_first.peak_memory_kb, head_second.peak_memory_kb) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        },
    })
}

struct ExampleRun {
    microseconds: u64,
    input_digest: String,
    peak_memory_kb: Option<u64>,
}

fn verify_matching_digest(
    measurement: &Measurement,
    base: &ExampleRun,
    head: &ExampleRun,
) -> Result<(), String> {
    if base.input_digest != head.input_digest {
        return Err(format!(
            "workload input digest mismatch for {} {}: base {} != head {}. Both sides have to \
             analyse the same pictures: when the pictures change on purpose, name programs for the \
             baseline that draw the same ones in {BASELINE_FILE}",
            measurement.example.program(),
            measurement.arguments.join(" "),
            base.input_digest,
            head.input_digest
        ));
    }
    Ok(())
}

/// Returns the block `(base_sum, head_sum)` at the median `head_sum / base_sum` ratio.
pub(crate) fn median_block(blocks: &[(u64, u64)]) -> (u64, u64) {
    assert!(!blocks.is_empty(), "at least one ABBA block");
    let mut ordered = blocks.to_vec();
    ordered.sort_by(|&(b1, h1), &(b2, h2)| compare_ratios((h1, b1), (h2, b2)));
    ordered[ordered.len() / 2]
}

/// Exact rational comparison of `num1 / den1` against `num2 / den2`.
fn compare_ratios((num1, den1): (u64, u64), (num2, den2): (u64, u64)) -> Ordering {
    let lhs = u128::from(num1) * u128::from(den2.max(1));
    let rhs = u128::from(num2) * u128::from(den1.max(1));
    lhs.cmp(&rhs)
}

/// Whether `head` exceeds `limit` (`numerator / denominator`) of `base`.
pub(crate) fn is_too_slow(base: u64, head: u64, (numerator, denominator): (u64, u64)) -> bool {
    u128::from(head) * u128::from(denominator) > u128::from(base) * u128::from(numerator)
}

/// Runs `program` on `threads` threads and parses its time per frame and required SHA3-256 input
/// digest.
fn run_example(
    program: &Path,
    measurement: &Measurement,
    threads: usize,
) -> Result<ExampleRun, String> {
    let output = Command::new(program)
        .args(measurement.arguments)
        .args([
            "--threads",
            &threads.to_string(),
            "--frames",
            &measurement.example.frames().to_string(),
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
    let microseconds = parse_microseconds(&text, measurement.metric)
        .ok_or_else(|| format!("{} printed no time per frame: {text}", program.display()))?;
    let input_digest = parse_input_digest(&text).ok_or_else(|| {
        format!(
            "{} printed no valid SHA3-256 input digest: {text}",
            program.display()
        )
    })?;
    let peak_memory_kb = parse_peak_memory_kb(&text);
    Ok(ExampleRun {
        microseconds,
        input_digest,
        peak_memory_kb,
    })
}

/// Parses an optional `, peak memory <N> kB` reading printed by `film_speed` or `analysis_speed`.
fn parse_peak_memory_kb(text: &str) -> Option<u64> {
    let (_, after) = text.split_once(", peak memory ")?;
    let (number, _) = after.split_once(" kB")?;
    number.trim().parse().ok()
}

/// Parses the required trailing `, input <64-hex>` SHA3-256 workload digest printed by a speed
/// example.
fn parse_input_digest(text: &str) -> Option<String> {
    let (_, after) = text.rsplit_once(", input ")?;
    let token = after.split_whitespace().next()?;
    let valid_hex = token.len() == 64
        && token
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    valid_hex.then(|| token.to_owned())
}

/// The time an example prints in `text` that is compared, in microseconds: the first number of
/// milliseconds after [`Metric::time_after`], supporting one or two decimal digits.
fn parse_microseconds(text: &str, metric: Metric) -> Option<u64> {
    let (_, after) = text.split_once(metric.time_after())?;
    let (milliseconds, _) = after.split_once(" ms")?;
    let (whole, frac) = milliseconds.split_once('.')?;
    let whole: u64 = whole.parse().ok()?;
    let scale = match frac.len() {
        1 => 100,
        2 => 10,
        _ => return None,
    };
    let frac: u64 = frac.parse().ok()?;
    whole.checked_mul(1_000)?.checked_add(frac * scale)
}

/// Microseconds formatted as milliseconds with two decimals.
fn milliseconds(microseconds: u64) -> String {
    format!(
        "{}.{:02}",
        microseconds / 1_000,
        (microseconds % 1_000) / 10
    )
}

/// `part / whole` formatted as a percentage, using 1 decimal place normally, increasing precision
/// up to 3 decimals when rounding a threshold breach would display a value equal to the limit,
/// and falling back to `>{limit}%` if even 3 decimals still round down to the limit.
pub(crate) fn format_percent(part: u64, whole: u64, limit: (u64, u64), slower: bool) -> String {
    let whole = u128::from(whole.max(1));
    let part = u128::from(part);
    let limit_whole = (u128::from(limit.0) * 100) / u128::from(limit.1.max(1));
    for (decimals, scale) in [(1_u32, 10_u128), (2, 100), (3, 1_000)] {
        let scaled = (part * 100 * scale + whole / 2) / whole;
        let would_obscure_breach = slower && scaled <= limit_whole * scale;
        if !would_obscure_breach {
            let integer = scaled / scale;
            let frac = scaled % scale;
            return match decimals {
                1 => format!("{integer}.{frac}%"),
                2 => format!("{integer}.{frac:02}%"),
                _ => format!("{integer}.{frac:03}%"),
            };
        }
    }
    format!(">{limit_whole}%")
}

/// Limit ratio formatted as a whole percentage (for example `(105, 100)` -> `"105%"`).
pub(crate) fn limit_percent((numerator, denominator): (u64, u64)) -> String {
    let denominator = u128::from(denominator.max(1));
    let whole = (u128::from(numerator) * 100 + denominator / 2) / denominator;
    format!("{whole}%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_compared_is_read_from_every_examples_line() {
        let film = "1080p25 film, all six: 14.37 ms per frame, 69.6 frames per second, \
                    6 failed, 2 replay stretches\n";
        let analysis = "sRGB, still, all six: 25.42 ms per frame, 39.4 frames per second, 0 failed, \
                        peak memory 684788 kB\n";
        let pattern = "binary noise per pixel: 149.55 ms per frame with the pattern check, the \
                       pattern check 120.12 ms of it, memory 72 MB\n";
        let uniform = "uniform grey: 1.24 ms per frame with the pattern check, the pattern check \
                       0.04 ms of it, memory 30 MiB\n";
        assert_eq!(parse_microseconds(film, Metric::Total), Some(14_370));
        assert_eq!(parse_microseconds(analysis, Metric::Total), Some(25_420));
        assert_eq!(
            parse_microseconds(pattern, Metric::PatternDelta),
            Some(120_120)
        );
        assert_eq!(parse_microseconds(uniform, Metric::Total), Some(1_240));
        assert_eq!(parse_microseconds("nothing measured", Metric::Total), None);
        assert_eq!(
            parse_microseconds("a: 1.250 ms per frame", Metric::Total),
            None
        );
        assert_eq!(parse_peak_memory_kb(analysis), Some(684_788));
        assert_eq!(
            parse_peak_memory_kb(
                "1080p25 film, all six: 14.37 ms per frame, peak memory 1234567 kB, input deadbeef"
            ),
            Some(1_234_567)
        );
        assert_eq!(parse_peak_memory_kb(film), None);
    }

    #[test]
    fn slowdown_limits_enforce_exact_boundaries() {
        assert!(!is_too_slow(200_000, 210_000, FILM_ALL6_LIMIT));
        assert!(is_too_slow(200_000, 210_001, FILM_ALL6_LIMIT));
        assert!(!is_too_slow(200_000, 230_000, FILM_OFCOM_LIMIT));
        assert!(is_too_slow(200_000, 230_001, FILM_OFCOM_LIMIT));
        assert!(!is_too_slow(200_000, 250_000, MICRO_LIMIT));
        assert!(is_too_slow(200_000, 250_001, MICRO_LIMIT));
    }

    #[test]
    fn abba_block_median_ignores_two_noisy_outlier_blocks() {
        let blocks = [
            (20_000, 28_000),
            (20_000, 20_000),
            (20_000, 30_000),
            (20_000, 20_100),
            (20_000, 19_900),
        ];
        let (base_med, head_med) = median_block(&blocks);
        assert_eq!((base_med, head_med), (20_000, 20_100));
        assert!(!is_too_slow(base_med, head_med, FILM_ALL6_LIMIT));
    }

    #[test]
    fn median_orders_blocks_by_ratio() {
        let blocks = [
            (10_000, 12_000), // 120%
            (20_000, 20_000), // 100%
            (30_000, 33_000), // 110%
        ];
        assert_eq!(median_block(&blocks), (30_000, 33_000));
    }

    #[test]
    fn format_percent_increases_precision_near_threshold_breach() {
        // 21020 / 20010 = 105.0475%: breaches 105%, must not print misleading "105.0%".
        assert!(is_too_slow(20_010, 21_020, FILM_ALL6_LIMIT));
        assert_eq!(
            format_percent(21_020, 20_010, FILM_ALL6_LIMIT, true),
            "105.05%"
        );
        // 105200 / 100190 = 105.000499%: breaches 105% even though 3 decimals round to 105.000%.
        assert!(is_too_slow(100_190, 105_200, FILM_ALL6_LIMIT));
        assert_eq!(
            format_percent(105_200, 100_190, FILM_ALL6_LIMIT, true),
            ">105%"
        );
        // Normal ratios stay at one decimal place.
        assert_eq!(
            format_percent(20_000, 20_000, FILM_ALL6_LIMIT, false),
            "100.0%"
        );
        assert_eq!(
            format_percent(21_200, 20_000, FILM_ALL6_LIMIT, true),
            "106.0%"
        );
    }

    /// Runs git in `directory` with an identity of its own and gives what it prints.
    fn git(directory: &Path, arguments: &[&str]) -> String {
        let output = Command::new("git")
            .current_dir(directory)
            // Git sets these for a hook, and they would name the real repository.
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.org"])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(arguments)
            .output()
            .expect("git runs");
        assert!(output.status.success(), "git {arguments:?}: {output:?}");
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    #[test]
    fn the_baseline_gets_the_programs_of_the_commit_named_for_it_and_none_of_the_head() {
        let temp = TempDir::new().expect("temp dir");
        let repository = temp.path().join("repository");
        let examples = repository.join(EXAMPLES_DIR);
        fs::create_dir_all(&examples).expect("examples");
        let commit = |analysis: &str, film: Option<&str>| {
            fs::write(examples.join("analysis_speed.rs"), analysis).expect("write analysis");
            if let Some(film) = film {
                fs::write(examples.join("film_speed.rs"), film).expect("write film");
            }
            git(&repository, &["add", "."]);
            git(&repository, &["commit", "--quiet", "-m", "programs"]);
            git(&repository, &["rev-parse", "HEAD"])
        };
        git(&repository, &["init", "--quiet"]);
        // Git for Windows writes other line ends by default.
        git(&repository, &["config", "core.autocrlf", "false"]);
        let baseline = commit("// of the baseline\n", None);
        let programs = commit("// for the baseline\n", Some("// film for the baseline\n"));
        commit("// of the head\n", Some("// film of the head\n"));

        let base = temp.path().join("base");
        let checkout = base.to_str().expect("a path in UTF-8");
        git(
            &repository,
            &[
                "worktree",
                "add",
                "--quiet",
                "--detach",
                checkout,
                &baseline[..12],
            ],
        );
        assert_eq!(checked_out_commit(&base), Ok(baseline));
        stage_programs(&base, &programs).expect("the programs are there");
        let staged = |name: &str| {
            fs::read_to_string(base.join(EXAMPLES_DIR).join(name)).expect("a staged program")
        };
        assert_eq!(staged("analysis_speed.rs"), "// for the baseline\n");
        assert_eq!(staged("film_speed.rs"), "// film for the baseline\n");

        let problem = stage_programs(&base, &"0".repeat(40)).expect_err("no such commit");
        assert!(problem.contains("git fetch origin 0000"), "{problem}");
    }

    #[test]
    fn only_the_pinned_baseline_gets_other_programs_than_its_own() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let commit = pinned_baseline_commit(&repository).expect("a baseline");
        let programs = programs_for(&repository, &commit).expect("its programs");
        assert!(programs.is_some());
        assert_eq!(programs_for(&repository, &"0".repeat(40)), Ok(None));

        assert!(parse_programs_commit("commit = \"main\"\n").is_err());
        let short = "commit = \"main\"\nprograms = \"a01530df\"\n";
        assert!(parse_programs_commit(short).is_err());
    }

    #[test]
    fn baseline_commit_parser_accepts_full_hex_sha_and_rejects_short_refs() {
        let sha = "6643b6bfccc817b0e73c6d04fe9c36ad2356a53b";
        assert_eq!(
            parse_baseline_commit(&format!("commit = \"{sha}\"\n")),
            Ok(sha.to_owned())
        );
        assert!(parse_baseline_commit("commit = \"main\"\n").is_err());
        assert!(parse_baseline_commit("commit = \"6643b6bf\"\n").is_err());
        assert!(
            pinned_baseline_commit(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .parent()
                    .expect("root")
            )
            .is_ok()
        );
    }

    #[test]
    fn cargo_json_parser_reads_custom_target_dir_and_target_triple_examples() {
        let json = concat!(
            "{\"reason\":\"compiler-artifact\",\"target\":{\"kind\":[\"lib\"],\"name\":\"seizurecheck-core\"},\"executable\":null}\n",
            "{\"reason\":\"compiler-artifact\",\"target\":{\"kind\":[\"example\"],\"name\":\"film_speed\"},\"executable\":\"/custom-target/x86_64-unknown-linux-gnu/release/examples/film_speed\"}\n",
            "{\"reason\":\"compiler-artifact\",\"target\":{\"kind\":[\"example\"],\"name\":\"analysis_speed\"},\"executable\":\"/custom-target/x86_64-unknown-linux-gnu/release/examples/analysis_speed\"}\n",
            "{\"reason\":\"compiler-artifact\",\"target\":{\"kind\":[\"example\"],\"name\":\"pattern_speed\"},\"executable\":\"/custom-target/x86_64-unknown-linux-gnu/release/examples/pattern_speed\"}\n",
            "{\"reason\":\"build-finished\",\"success\":true}\n"
        );
        let parsed = parse_example_executables(json);
        assert_eq!(
            parsed.get("film_speed"),
            Some(&PathBuf::from(
                "/custom-target/x86_64-unknown-linux-gnu/release/examples/film_speed"
            ))
        );
        assert_eq!(
            parsed.get("analysis_speed"),
            Some(&PathBuf::from(
                "/custom-target/x86_64-unknown-linux-gnu/release/examples/analysis_speed"
            ))
        );
        assert_eq!(
            parsed.get("pattern_speed"),
            Some(&PathBuf::from(
                "/custom-target/x86_64-unknown-linux-gnu/release/examples/pattern_speed"
            ))
        );
    }

    /// The task run on two directories of stand-in examples that print controlled `base` and
    /// `head` timings.
    #[cfg(unix)]
    mod the_task {
        use std::env;
        use std::fs;
        use std::os::unix::fs::PermissionsExt as _;
        use std::path::{Path, PathBuf};
        use std::process::Command;

        use super::super::{BASELINE_FILE, Suite, compare_suite, compare_suite_with_baseline};

        const MOCK_DIGEST: &str =
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        const OTHER_DIGEST: &str =
            "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

        struct Scratch(PathBuf);

        impl Scratch {
            fn new(test: &str) -> Self {
                let path = env::temp_dir().join(format!(
                    "seizurecheck-benchmark-{}-{test}",
                    std::process::id()
                ));
                let _ = fs::remove_dir_all(&path);
                fs::create_dir_all(&path).expect("the temporary directory can be written");
                Self(path)
            }

            fn write_script(path: &Path, body: &str) {
                // A shell writes the script so this process never holds it open (avoids ETXTBSY).
                let written = Command::new("/bin/sh")
                    .args(["-c", "printf '%s' \"$1\" > \"$2\"", "sh"])
                    .arg(body)
                    .arg(path)
                    .status()
                    .expect("a shell starts");
                assert!(
                    written.success(),
                    "the shell did not write {}: {written}",
                    path.display()
                );
                fs::set_permissions(path, fs::Permissions::from_mode(0o755))
                    .expect("the stand-in can be made runnable");
            }

            fn build(&self, name: &str, film_ms: &str, micro_ms: &str) -> PathBuf {
                let directory = self.0.join(name);
                fs::create_dir_all(&directory).expect("the build directory can be written");
                let scripts = [
                    (
                        "film_speed",
                        format!(
                            "#!/bin/sh\necho '1080p25 film, mock: {film_ms} ms per frame, \
                             10.0 frames per second, 1 failed, 2 replay stretches, \
                             input {MOCK_DIGEST}'\n"
                        ),
                    ),
                    (
                        "analysis_speed",
                        format!(
                            "#!/bin/sh\necho 'a: {micro_ms} ms per frame, 1.0 frames, \
                             input {MOCK_DIGEST}'\n"
                        ),
                    ),
                    (
                        "pattern_speed",
                        format!(
                            "#!/bin/sh\necho 'b: {micro_ms} ms per frame with the pattern check, \
                             the pattern check {micro_ms} ms of it, memory 1 MB, \
                             input {MOCK_DIGEST}'\n"
                        ),
                    ),
                ];
                for (program, body) in scripts {
                    Self::write_script(&directory.join(program), &body);
                }
                directory
            }

            /// Builds a mock pair where every odd/even pair slot incurs a deterministic 10%
            /// execution-order penalty (`penalize_first = true` penalizes slot 0 & 2 of each ABBA
            /// quartet; `false` penalizes slot 1 & 3), while `head` has `head_pct`% of `base`.
            fn build_order_biased_film(
                &self,
                tag: &str,
                head_pct: u64,
                penalize_first: bool,
            ) -> (PathBuf, PathBuf) {
                let base_dir = self.0.join(format!("{tag}-base"));
                let head_dir = self.0.join(format!("{tag}-head"));
                fs::create_dir_all(&base_dir).expect("base dir");
                fs::create_dir_all(&head_dir).expect("head dir");
                let slot_file = self.0.join(format!("{tag}-slot"));
                let make_script = |is_head: bool| {
                    let mult = if is_head { head_pct } else { 100 };
                    let target_rem = usize::from(!penalize_first);
                    format!(
                        "#!/bin/sh\n\
                         key=$(printf '%s' \"$1\" | tr ' ' '_')\n\
                         f='{slot}'\"-$key\"\n\
                         n=0\n\
                         [ -f \"$f\" ] && n=$(cat \"$f\")\n\
                         printf '%s' \"$((n + 1))\" > \"$f\"\n\
                         if [ \"$n\" -lt 2 ]; then\n\
                           ms=10.00\n\
                         else\n\
                           rem=$(((n - 2) % 2))\n\
                           base=$((1000 * {mult} / 100))\n\
                           if [ \"$rem\" -eq {target_rem} ]; then\n\
                             val=$((base * 110 / 100))\n\
                           else\n\
                             val=$base\n\
                           fi\n\
                           ms=$(printf '%d.%02d' $((val / 100)) $((val % 100)))\n\
                         fi\n\
                         echo \"1080p25 film, mock: $ms ms per frame, 10.0 frames per second, 1 failed, 2 replay stretches, input {MOCK_DIGEST}\"\n",
                        slot = slot_file.display(),
                    )
                };
                Self::write_script(&base_dir.join("film_speed"), &make_script(false));
                Self::write_script(&head_dir.join("film_speed"), &make_script(true));
                (base_dir, head_dir)
            }
        }

        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        #[test]
        fn a_head_within_limits_passes_with_a_row_for_every_measurement() {
            let scratch = Scratch::new("passes");
            let comparison = compare_suite(
                &scratch.build("base", "10.00", "8.0"),
                &scratch.build("head", "10.50", "10.0"),
                Suite::All,
            )
            .expect("both builds run");
            assert!(comparison.too_slow.is_none(), "{:?}", comparison.too_slow);
            assert_eq!(
                comparison
                    .table
                    .matches("| 3 | 10.00 | 10.50 | 105.0% |")
                    .count(),
                2
            );
            assert_eq!(
                comparison
                    .table
                    .matches("| 3 | 8.00 | 10.00 | 125.0% |")
                    .count(),
                10
            );
        }

        #[test]
        fn a_head_above_limits_confirms_over_five_abba_blocks_and_fails() {
            let scratch = Scratch::new("fails");
            let comparison = compare_suite(
                &scratch.build("base", "10.00", "8.0"),
                &scratch.build("head", "11.60", "10.1"),
                Suite::All,
            )
            .expect("both builds run");
            let reason = comparison.too_slow.expect("the head is too slow");
            assert_eq!(reason.matches("film_speed").count(), 2, "{reason}");
            assert_eq!(reason.matches("analysis_speed").count(), 6, "{reason}");
            assert_eq!(reason.matches("pattern_speed").count(), 4, "{reason}");
            assert_eq!(comparison.table.matches("| 5 |").count(), 12);
        }

        #[test]
        fn complete_abba_blocks_cancel_deterministic_first_and_second_slot_order_bias() {
            let scratch = Scratch::new("order-bias");

            // 0% actual slowdown under +10% second-slot penalty: must report exact 100.0% and pass.
            let (base, head) = scratch.build_order_biased_film("zero-second", 100, false);
            let cmp = compare_suite(&base, &head, Suite::Film).expect("runs");
            assert!(cmp.too_slow.is_none(), "{}\n{:?}", cmp.table, cmp.too_slow);
            assert_eq!(
                cmp.table.matches("| 3 | 10.50 | 10.50 | 100.0% |").count(),
                2
            );

            // 8% actual slowdown under +10% first-slot penalty: must catch all-six (> 105%), pass Ofcom (<= 115%).
            let (base, head) = scratch.build_order_biased_film("all6-first", 108, true);
            let cmp = compare_suite(&base, &head, Suite::Film).expect("runs");
            let reason = cmp.too_slow.expect("all-six 8% slowdown must be caught");
            assert!(
                reason.contains("all six") && !reason.contains("Ofcom"),
                "{reason}"
            );
            assert!(
                cmp.table
                    .contains("| 5 | 10.50 | 11.34 | 108.0%, too slow | <= 105% |"),
                "{}",
                cmp.table
            );
            assert!(
                cmp.table
                    .contains("| 3 | 10.50 | 11.34 | 108.0% | <= 115% |"),
                "{}",
                cmp.table
            );

            // 18% actual slowdown under +10% first-slot penalty: must catch both all-six and Ofcom (> 115%).
            let (base, head) = scratch.build_order_biased_film("ofcom-first", 118, true);
            let cmp = compare_suite(&base, &head, Suite::Film).expect("runs");
            let reason = cmp.too_slow.expect("both 18% slowdowns must be caught");
            assert!(
                reason.contains("all six") && reason.contains("Ofcom"),
                "{reason}"
            );
            assert!(
                cmp.table.contains("118.0%, too slow | <= 115% |"),
                "{}",
                cmp.table
            );
        }

        #[test]
        fn adaptive_confirmation_recovers_from_transient_initial_jitter() {
            let scratch = Scratch::new("jitter");
            let base = scratch.build("base", "10.00", "8.0");
            let head = scratch.0.join("head");
            fs::create_dir_all(&head).expect("head dir");
            let counter_prefix = scratch.0.join("calls");
            // Per selection (`$1`): call 1 is warmup; calls 2..=5 spike slow (blocks 1 and 2 of
            // the initial 3 ABBA blocks -> triggers 2 confirmation blocks); calls 6..=11 run at
            // 10.00 ms (final 5-block median is 10.00 ms -> passes without flaking).
            let script = format!(
                "#!/bin/sh\n\
                 key=$(printf '%s' \"$1\" | tr ' ' '_')\n\
                 c='{p}'\"-$key\"\n\
                 n=0\n\
                 [ -f \"$c\" ] && n=$(cat \"$c\")\n\
                 n=$((n + 1))\n\
                 printf '%s' \"$n\" > \"$c\"\n\
                 if [ \"$n\" -ge 2 ] && [ \"$n\" -le 5 ]; then ms=12.00; else ms=10.00; fi\n\
                 echo \"1080p25 film, mock: $ms ms per frame, 10.0 frames per second, 1 failed, 2 replay stretches, input {MOCK_DIGEST}\"\n",
                p = counter_prefix.display()
            );
            Scratch::write_script(&head.join("film_speed"), &script);

            let comparison = compare_suite(&base, &head, Suite::Film).expect("both builds run");
            assert!(
                comparison.too_slow.is_none(),
                "transient jitter must recover in confirmation blocks: {:?}",
                comparison.too_slow
            );
            assert_eq!(
                comparison
                    .table
                    .matches("| 5 | 10.00 | 10.00 | 100.0% |")
                    .count(),
                2,
                "{}",
                comparison.table
            );
        }

        #[test]
        fn compare_suite_fails_when_input_digests_differ_or_are_missing_or_malformed() {
            let scratch = Scratch::new("digest-checks");
            let write_pair = |tag: &str, base_line: &str, head_line: &str| {
                let base = scratch.0.join(format!("{tag}-base"));
                let head = scratch.0.join(format!("{tag}-head"));
                fs::create_dir_all(&base).expect("base dir");
                fs::create_dir_all(&head).expect("head dir");
                Scratch::write_script(
                    &base.join("film_speed"),
                    &format!("#!/bin/sh\necho \"{base_line}\"\n"),
                );
                Scratch::write_script(
                    &head.join("film_speed"),
                    &format!("#!/bin/sh\necho \"{head_line}\"\n"),
                );
                (base, head)
            };

            // Differing valid SHA3-256 digests fail loudly.
            let (base, head) = write_pair(
                "mismatch",
                &format!(
                    "1080p25 film, mock: 10.00 ms per frame, 100.0 frames per second, input {MOCK_DIGEST}"
                ),
                &format!(
                    "1080p25 film, mock: 10.00 ms per frame, 100.0 frames per second, input {OTHER_DIGEST}"
                ),
            );
            let error = compare_suite(&base, &head, Suite::Film)
                .err()
                .expect("mismatched input digests must fail");
            assert!(error.contains("workload input digest mismatch"), "{error}");

            // Missing digests on BOTH builds must fail rather than comparing None == None.
            let (base, head) = write_pair(
                "missing",
                "1080p25 film, mock: 10.00 ms per frame, 100.0 frames per second",
                "1080p25 film, mock: 10.00 ms per frame, 100.0 frames per second",
            );
            let error = compare_suite(&base, &head, Suite::Film)
                .err()
                .expect("missing input digests on both builds must fail");
            assert!(error.contains("no valid SHA3-256 input digest"), "{error}");

            // Malformed (too-short / non-hex) digests on BOTH builds must fail.
            let (base, head) = write_pair(
                "malformed",
                "1080p25 film, mock: 10.00 ms per frame, 100.0 frames per second, input deadbeef",
                "1080p25 film, mock: 10.00 ms per frame, 100.0 frames per second, input deadbeef",
            );
            let error = compare_suite(&base, &head, Suite::Film)
                .err()
                .expect("malformed input digests on both builds must fail");
            assert!(error.contains("no valid SHA3-256 input digest"), "{error}");
        }

        #[test]
        fn a_head_with_excess_peak_memory_fails_on_film_suite() {
            let scratch = Scratch::new("peak-memory");
            let write_mem = |dir_name: &str, kb: u64| {
                let dir = scratch.0.join(dir_name);
                fs::create_dir_all(&dir).expect("dir");
                Scratch::write_script(
                    &dir.join("film_speed"),
                    &format!(
                        "#!/bin/sh\necho '1080p25 film, mock: 10.00 ms per frame, \
                         100.0 frames per second, 1 failed, 2 replay stretches, \
                         peak memory {kb} kB, input {MOCK_DIGEST}'\n"
                    ),
                );
                dir
            };
            let base = write_mem("base", 2_000_000);
            let head_ok = write_mem("head-ok", 2_200_000);
            let head_high = write_mem("head-high", 2_400_000);

            let ok = compare_suite(&base, &head_ok, Suite::Film).expect("runs");
            assert!(ok.too_slow.is_none(), "{}\n{:?}", ok.table, ok.too_slow);
            assert!(ok.table.contains("Base peak RSS"), "{}", ok.table);

            let bad = compare_suite(&base, &head_high, Suite::Film).expect("runs");
            let reason = bad.too_slow.expect("20% memory regression must fail");
            assert!(reason.contains("peak memory"), "{reason}");
            assert!(bad.table.contains("too much memory"), "{}", bad.table);
        }

        #[test]
        fn baseline_memory_ceilings_fail_even_when_head_to_base_ratio_is_within_limit() {
            let scratch = Scratch::new("peak-memory-ceiling");
            let repo = scratch.0.join("repo");
            fs::create_dir_all(repo.join("docs")).expect("docs dir");
            fs::write(
                repo.join(BASELINE_FILE),
                format!(
                    "commit = \"{}\"\nfilm_all6_max_peak_kib = 2500000\nfilm_ofcom_max_peak_kib = 2500000\n",
                    "a".repeat(40)
                ),
            )
            .expect("write baseline");

            let write_mem = |dir_name: &str, kb: u64| {
                let dir = scratch.0.join(dir_name);
                fs::create_dir_all(&dir).expect("dir");
                Scratch::write_script(
                    &dir.join("film_speed"),
                    &format!(
                        "#!/bin/sh\necho '1080p25 film, mock: 10.00 ms per frame, \
                         100.0 frames per second, 1 failed, 2 replay stretches, \
                         peak memory {kb} kB, input {MOCK_DIGEST}'\n"
                    ),
                );
                dir
            };
            // Head is 100% of base (ratio passes <= 115%), but exceeds the 2,500,000 KiB ceiling.
            let base = write_mem("base", 2_600_000);
            let head = write_mem("head", 2_600_000);

            let cmp = compare_suite_with_baseline(&base, &head, Suite::Film, &repo).expect("runs");
            let reason = cmp.too_slow.expect("ceiling breach must fail");
            assert!(reason.contains("peak memory"), "{reason}");
            assert!(cmp.table.contains("too much memory"), "{}", cmp.table);
            assert!(cmp.table.contains("<= 2441.4 MiB"), "{}", cmp.table);

            // Ceiling is also enforced when an older base binary omits `peak memory`.
            let base_no_mem = scratch.0.join("base-no-mem");
            fs::create_dir_all(&base_no_mem).expect("dir");
            Scratch::write_script(
                &base_no_mem.join("film_speed"),
                &format!(
                    "#!/bin/sh\necho '1080p25 film, mock: 10.00 ms per frame, \
                     100.0 frames per second, 1 failed, 2 replay stretches, input {MOCK_DIGEST}'\n"
                ),
            );
            let cmp_no_base =
                compare_suite_with_baseline(&base_no_mem, &head, Suite::Film, &repo).expect("runs");
            let reason = cmp_no_base
                .too_slow
                .expect("ceiling breach without base peak memory must fail");
            assert!(reason.contains("peak memory"), "{reason}");
            assert!(
                cmp_no_base.table.contains("| n/a |"),
                "{}",
                cmp_no_base.table
            );

            // The other way round, a head without the reading would switch the ceiling off.
            let no_reading = compare_suite_with_baseline(&base, &base_no_mem, Suite::Film, &repo);
            if cfg!(target_os = "linux") {
                let Err(error) = no_reading else {
                    panic!("a head without its peak memory must end the comparison");
                };
                assert!(error.contains("printed no peak memory"), "{error}");
            } else {
                assert!(no_reading.is_ok(), "no other system gives the reading");
            }
        }

        #[test]
        fn ceilings_that_cannot_be_read_end_the_comparison() {
            let scratch = Scratch::new("unread-ceilings");
            let repo = scratch.0.join("repo");
            fs::create_dir_all(repo.join("docs")).expect("docs dir");
            let compare =
                || match compare_suite_with_baseline(&scratch.0, &scratch.0, Suite::Film, &repo) {
                    Ok(_) => panic!("the comparison ran without its ceilings"),
                    Err(error) => error,
                };
            assert!(compare().contains("cannot read"), "{}", compare());
            for ceiling in [
                "film_all6_max_peak_kib = \"a lot\"",
                "film_all6_max_peak = 1",
            ] {
                let commit = "a".repeat(40);
                let text = format!("commit = \"{commit}\"\n{ceiling}\n");
                fs::write(repo.join(BASELINE_FILE), text).expect("write baseline");
                assert!(compare().contains("invalid TOML"), "{}", compare());
            }
        }

        #[test]
        fn a_build_without_the_examples_is_a_failed_run() {
            let scratch = Scratch::new("missing");
            let problem = compare_suite(
                &scratch.0,
                &scratch.build("head", "10.00", "1.0"),
                Suite::All,
            )
            .err()
            .expect("the base has no examples");
            assert!(problem.starts_with("cannot run "), "{problem}");
        }
    }
}
