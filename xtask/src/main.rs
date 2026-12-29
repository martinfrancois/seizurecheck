//! Repository maintenance tasks for seizurecheck, run with `cargo xtask <task>`.

mod adr;
mod benchmark;
mod command_speed;
mod dist;
mod ffmpeg;
mod footage;
mod installers;
mod release;
mod results;
mod smoke;
mod test_memory;
mod wording;

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::Instant;

/// Exit code for a call that names no known task, as `sysexits.h` defines it.
const EXIT_USAGE: u8 = 64;

fn main() -> ExitCode {
    match env::args().nth(1).as_deref() {
        Some("benchmark") => benchmark(&env::args().skip(2).collect::<Vec<_>>()),
        Some("check-adr") => check_adr(),
        Some("check-wording") => check_wording(),
        Some("demo-clips") => demo_clips(&env::args().skip(2).collect::<Vec<_>>()),
        Some("fetch-ffmpeg") => fetch_ffmpeg(),
        Some(task) if release::TASKS.contains(&task) => {
            release::run(task, repository(), env::args().skip(2).collect())
        }
        Some("real-footage") => real_footage(env::args().skip(2).collect()),
        Some("test-memory") => test_memory(),
        Some("footage-beside") => footage_beside(),
        _ => {
            eprintln!("usage: cargo xtask <task>");
            eprintln!();
            eprintln!(
                "  benchmark     compare the speed of two builds of the speed examples and fail \
                 on a clear slowdown"
            );
            eprintln!("{BENCHMARK_USAGE}");
            eprintln!(
                "  check-adr     check the shape of every decision record in docs/adr/ and that \
                 docs/README.md links each and states its status"
            );
            eprintln!(
                "  check-wording  check that no text of the repository calls a person \"the owner\""
            );
            eprintln!(
                "  demo-clips DIR  write the two clips of the README's demo into DIR: \
                 slow.apng, which passes every rule set, and fast.apng, the smoke test's video"
            );
            eprintln!(
                "  fetch-ffmpeg  download, check and unpack the FFmpeg libraries pinned in {}",
                ffmpeg::PIN_FILE
            );
            eprintln!("{}", release::USAGE);
            eprintln!(
                "  real-footage  run the clips of {} through seizurecheck and compare the verdicts and report digests with {}",
                footage::LIST_FILE,
                footage::RESULTS_FILE
            );
            eprintln!("{REAL_FOOTAGE_USAGE}");
            eprintln!(
                "  test-memory   print the value of {} that the complete check gives the flash \
                 and pattern tests on this machine",
                test_memory::VARIABLE
            );
            eprintln!(
                "  footage-beside  print `beside` when the memory of this machine holds the tests \
                 under {} and the real footage at once, `after` otherwise",
                test_memory::VARIABLE
            );
            ExitCode::from(EXIT_USAGE)
        }
    }
}

const REAL_FOOTAGE_USAGE: &str = "
cargo xtask real-footage [--offline] [--require-all] [--record] [--jobs N] [--program PATH]
                         [check|harmless|flashing|published|CLIP...]
cargo xtask real-footage --shared-pattern-scan [--offline] [--program PATH]

  The directory named by SEIZURECHECK_FOOTAGE keeps the clips. Missing clips are downloaded and
  checked by digest. --offline skips missing files unless --require-all makes their absence an
  error. --record writes the results instead of comparing them. Without a selection every clip is checked.
  check selects the harmless and the published clips and the four flashing files other than
  Tears of Steel. published selects the test clips that other makers published with the result
  they expect.
  Every clip is checked whole. A time range in the list gets its verdicts from the report of
  its whole file; a range marked own_run is also checked by a run of its own, which must agree
  with the whole file. --jobs N checks up to N files side by side (default
  4, or one per processor when there are fewer), each on an equal share of the processors; a
  file with frames larger than 1080p is checked alone, on all of them. --program PATH checks
  that program, such as the one of a release archive, in place of building one.
  --shared-pattern-scan checks the clips that the list names for the shared pattern scan, one
  after the other on 4 threads each. A clip that is missing, or whose run never knew
  of unchanged lines in that scan, is an error.";

const BENCHMARK_USAGE: &str = "
cargo xtask benchmark <base directory> <head directory> [--suite all|film]
cargo xtask benchmark --against-baseline [--suite all|film]
cargo xtask benchmark --base <git ref> [--suite all|film]
cargo xtask benchmark --suite command (--against-baseline | --base <git ref>)
cargo xtask benchmark --suite command <base program> <head program>

  Compares `film_speed`, `analysis_speed` and `pattern_speed` (or `film_speed` alone with
  --suite film) across balanced ABBA blocks with adaptive confirmation. --against-baseline
  checks out the pinned commit in docs/performance-baseline.toml in a temporary detached
  worktree, with the programs that file names for it, and compares it against the current
  checkout. --base compares a git ref in the same way, with its own programs.

  --suite command compares the whole command instead: both programs as in the release archives,
  on a real clip, with both reports. It runs on Linux alone and takes the clip from the
  directory named by SEIZURECHECK_FOOTAGE, downloading it where it is missing.";

/// What `benchmark` compares.
#[derive(Clone, Copy)]
enum Compared {
    Examples(benchmark::Suite),
    Command,
}

fn benchmark(arguments: &[String]) -> ExitCode {
    let mut compared = Compared::Examples(benchmark::Suite::All);
    let mut against_baseline = false;
    let mut base_ref: Option<String> = None;
    let mut positional: Vec<&str> = Vec::new();
    let mut iter = arguments.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--against-baseline" => against_baseline = true,
            "--base" => {
                let Some(value) = iter.next() else {
                    eprintln!("--base requires a git ref\n{BENCHMARK_USAGE}");
                    return ExitCode::from(EXIT_USAGE);
                };
                base_ref = Some(value.clone());
            }
            "--suite" => {
                let Some(value) = iter.next() else {
                    eprintln!("--suite requires `all`, `film` or `command`\n{BENCHMARK_USAGE}");
                    return ExitCode::from(EXIT_USAGE);
                };
                compared = match value.as_str() {
                    "all" => Compared::Examples(benchmark::Suite::All),
                    "film" => Compared::Examples(benchmark::Suite::Film),
                    "command" => Compared::Command,
                    other => {
                        eprintln!("unknown --suite {other:?}; expected `all`, `film` or `command`");
                        return ExitCode::from(EXIT_USAGE);
                    }
                };
            }
            other if other.starts_with('-') => {
                eprintln!("unknown option {other}\n{BENCHMARK_USAGE}");
                return ExitCode::from(EXIT_USAGE);
            }
            value => positional.push(value),
        }
    }

    let result = if against_baseline || base_ref.is_some() {
        if !positional.is_empty() || (against_baseline && base_ref.is_some()) {
            eprintln!("{BENCHMARK_USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
        let resolved = match base_ref {
            Some(reference) => reference,
            None => match benchmark::pinned_baseline_commit(repository()) {
                Ok(commit) => commit,
                Err(problem) => {
                    eprintln!("{problem}");
                    return ExitCode::FAILURE;
                }
            },
        };
        match compared {
            Compared::Examples(suite) => {
                benchmark::compare_against_ref(repository(), &resolved, suite)
            }
            Compared::Command => benchmark_clip().and_then(|clip| {
                command_speed::compare_against_ref(repository(), &resolved, &clip)
            }),
        }
    } else {
        let [base, head] = positional.as_slice() else {
            eprintln!("{BENCHMARK_USAGE}");
            return ExitCode::from(EXIT_USAGE);
        };
        let (base, head) = (Path::new(base), Path::new(head));
        match compared {
            Compared::Examples(suite) => {
                benchmark::compare_suite_with_baseline(base, head, suite, repository())
            }
            Compared::Command => {
                benchmark_clip().and_then(|clip| command_speed::compare(base, head, &clip))
            }
        }
    };

    match result {
        Ok(comparison) => {
            println!("{}", comparison.table);
            match comparison.too_slow {
                None => ExitCode::SUCCESS,
                Some(reason) => {
                    eprintln!("{reason}");
                    ExitCode::FAILURE
                }
            }
        }
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

/// Writes the clips that `docs/demo/session.sh` checks: the smoke test's video and the same
/// picture changing once a second.
fn demo_clips(arguments: &[String]) -> ExitCode {
    let [directory] = arguments else {
        eprintln!("usage: cargo xtask demo-clips DIR");
        return ExitCode::from(EXIT_USAGE);
    };
    let directory = Path::new(directory);
    for (name, frames_per_state) in [("slow.apng", smoke::SLOW), ("fast.apng", smoke::FAST)] {
        if let Err(problem) = smoke::write_video(&directory.join(name), frames_per_state) {
            eprintln!("{problem}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn repository() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the xtask crate sits one level below the repository root")
}

fn check_wording() -> ExitCode {
    let problems = match wording::violations_in(repository()) {
        Ok(problems) => problems,
        Err(error) => {
            eprintln!("cannot read the repository: {error}");
            return ExitCode::FAILURE;
        }
    };
    if problems.is_empty() {
        println!("no text calls a person \"the owner\"");
        return ExitCode::SUCCESS;
    }
    for problem in &problems {
        eprintln!("{problem}");
    }
    ExitCode::FAILURE
}

fn check_adr() -> ExitCode {
    let directory = repository().join(adr::DIRECTORY);

    let mut violations = match adr::violations_in(&directory) {
        Ok(violations) => violations,
        Err(error) => {
            eprintln!("cannot read {}: {error}", directory.display());
            return ExitCode::FAILURE;
        }
    };
    match adr::index_violations_in(repository()) {
        Ok(index_problems) => violations.extend(index_problems),
        Err(error) => {
            eprintln!("cannot read the records or {}: {error}", adr::INDEX);
            return ExitCode::FAILURE;
        }
    }
    if violations.is_empty() {
        println!(
            "every decision record in {} has the expected shape and is linked from {}",
            adr::DIRECTORY,
            adr::INDEX
        );
        return ExitCode::SUCCESS;
    }
    for violation in &violations {
        eprintln!("{violation}");
    }
    eprintln!();
    eprintln!(
        "{} problem(s) in {}. The rules are in docs/agents/specification-and-decision-records.md.",
        violations.len(),
        adr::DIRECTORY
    );
    ExitCode::FAILURE
}

/// Prints the limit alone on standard output, for `ci/check.sh` to export, and where it comes
/// from on standard error.
fn test_memory() -> ExitCode {
    let (megabytes, basis) = test_memory::of_this_machine();
    eprintln!(
        "{}={megabytes} for the flash and pattern tests ({basis})",
        test_memory::VARIABLE
    );
    println!("{megabytes}");
    ExitCode::SUCCESS
}

/// Prints `beside` or `after` alone on standard output, for `ci/check.sh` to choose when the real
/// footage runs, and what it compared on standard error.
fn footage_beside() -> ExitCode {
    let tests = env::var(test_memory::VARIABLE);
    let (room, basis) = test_memory::room_on_this_machine(&tests, footage::MOST_MEGABYTES);
    let when = if room { "beside" } else { "after" };
    eprintln!("the real footage runs {when} the tests ({basis})");
    println!("{when}");
    ExitCode::SUCCESS
}

fn fetch_ffmpeg() -> ExitCode {
    match fetch_pinned_ffmpeg() {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

/// Fetches the FFmpeg build that the pin file names for this platform, and says where it is.
fn fetch_pinned_ffmpeg() -> Result<String, String> {
    let pin = ffmpeg::Pin::read(repository())?;
    let archive = pin
        .archive(&ffmpeg::host_target())
        .map_err(|problem| format!("{}: {problem}", ffmpeg::PIN_FILE))?;
    let directory = env::var_os(ffmpeg::DIRECTORY_VARIABLE)
        .map(PathBuf::from)
        .ok_or_else(|| {
            format!(
                "{} is not set. Run this task as `cargo xtask fetch-ffmpeg`: .cargo/config.toml sets the variable for every cargo command.",
                ffmpeg::DIRECTORY_VARIABLE
            )
        })?;

    let place = format!(
        "FFmpeg build {} for {} in {}",
        archive.release,
        archive.target,
        directory.display()
    );
    match ffmpeg::fetch(&archive, &directory)? {
        ffmpeg::Fetched::AlreadyThere => Ok(format!("{place}: already there")),
        ffmpeg::Fetched::Unpacked => {
            ffmpeg::forget_bindings(repository())?;
            Ok(format!("{place}: downloaded, checked and unpacked"))
        }
    }
}

/// What `cargo xtask real-footage` was asked to do.
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag of the command line is a field of its own"
)]
struct FootageRun {
    offline: bool,
    require_all: bool,
    record: bool,
    /// The files side by side, when the run names a number.
    jobs: Option<NonZeroUsize>,
    /// A program built before, which the run checks in place of building its own.
    program: Option<PathBuf>,
    /// Whether to check the clips that must reach the shared pattern scan, and that they do.
    shared_pattern_scan: bool,
    selection: Vec<String>,
}

impl FootageRun {
    fn ensure(&self, clip: &footage::Clip, cache: &Path) -> Result<footage::Present, String> {
        let present = footage::ensure(clip, cache, self.offline, ffmpeg::download)?;
        if self.require_all && present == footage::Present::Skipped {
            return Err(format!(
                "missing {} in {}. Run without --offline to fetch it.",
                clip.name,
                cache.display()
            ));
        }
        Ok(present)
    }
}

fn footage_run(arguments: Vec<String>) -> Result<FootageRun, String> {
    let mut run = FootageRun {
        offline: false,
        require_all: false,
        record: false,
        jobs: None,
        program: None,
        shared_pattern_scan: false,
        selection: Vec::new(),
    };
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--offline" => run.offline = true,
            "--require-all" => run.require_all = true,
            "--record" => run.record = true,
            "--shared-pattern-scan" => run.shared_pattern_scan = true,
            "--jobs" => {
                let count = arguments.next().unwrap_or_default();
                run.jobs = Some(
                    count
                        .parse()
                        .map_err(|_| format!("--jobs {count}: give a whole number above 0"))?,
                );
            }
            "--program" => {
                let path = arguments.next().unwrap_or_default();
                if path.is_empty() {
                    return Err("--program: give the path of a seizurecheck program".to_owned());
                }
                run.program = Some(PathBuf::from(path));
            }
            option if option.starts_with('-') => {
                return Err(format!("unknown option {option}"));
            }
            _ => run.selection.push(argument),
        }
    }
    if run.shared_pattern_scan {
        if run.record || run.jobs.is_some() || !run.selection.is_empty() {
            return Err(
                "--shared-pattern-scan sets the clips and the jobs itself and records nothing"
                    .to_owned(),
            );
        }
        // A run that skips every clip would prove nothing and still pass.
        run.require_all = true;
        run.jobs = Some(NonZeroUsize::MIN);
    }
    Ok(run)
}

fn real_footage(arguments: Vec<String>) -> ExitCode {
    let run = match footage_run(arguments) {
        Ok(run) => run,
        Err(problem) => {
            eprintln!("{problem}");
            eprintln!("{REAL_FOOTAGE_USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    match checked_footage(&run) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

/// The clip that the whole command is measured on, downloaded where it is missing. Another system
/// than Linux is refused before the download.
fn benchmark_clip() -> Result<PathBuf, String> {
    command_speed::refuse_other_systems()?;
    let cache = footage_cache()?;
    let present =
        |clip: &footage::Clip| match footage::ensure(clip, &cache, false, ffmpeg::download)? {
            footage::Present::At(path) => Ok(path),
            footage::Present::Skipped => Err(format!("{} is missing", clip.name)),
        };
    let list = footage::List::parse(&footage::read(&repository().join(footage::LIST_FILE))?)
        .map_err(|problem| format!("{}: {problem}", footage::LIST_FILE))?;
    let manifest = footage::read(&present(&list.manifest())?)?;
    list.clips(&manifest)?
        .iter()
        .find(|clip| clip.name == command_speed::CLIP)
        .ok_or_else(|| format!("{} is not in {}", command_speed::CLIP, footage::LIST_FILE))
        .and_then(present)
}

/// The directory that keeps the clips.
fn footage_cache() -> Result<PathBuf, String> {
    let cache = env::var_os(footage::CACHE_VARIABLE)
        .map(PathBuf::from)
        .ok_or_else(|| {
            format!(
                "{} is not set. Set it to a directory outside the checkout that keeps the clips; docs/reference-set/real-footage.md says how.",
                footage::CACHE_VARIABLE
            )
        })?;
    fs::create_dir_all(&cache).map_err(|error| ffmpeg::cannot("create", &cache, &error))?;
    Ok(cache)
}

/// Runs the selected clips and says whether everything matched.
fn checked_footage(run: &FootageRun) -> Result<bool, String> {
    let cache = footage_cache()?;
    let list = footage::List::parse(&footage::read(&repository().join(footage::LIST_FILE))?)
        .map_err(|problem| format!("{}: {problem}", footage::LIST_FILE))?;
    let manifest = list.manifest();
    let footage::Present::At(manifest_path) = run.ensure(&manifest, &cache)? else {
        println!(
            "skipped every clip: the media manifest {} is not in {} and the run is offline",
            manifest.name,
            cache.display()
        );
        return Ok(true);
    };
    let clips = list.clips(&footage::read(&manifest_path)?)?;
    let selection = if run.shared_pattern_scan {
        list.shared_pattern_scan_clips()
    } else {
        &run.selection
    };
    let selected = footage::selected(&clips, selection)?;

    let results_path = repository().join(footage::RESULTS_FILE);
    let pinned = footage::Results::parse(&footage::read(&results_path)?)
        .map_err(|problem| format!("{}: {problem}", footage::RESULTS_FILE))?;

    let observed = observe(&selected, &cache, run)?;
    let mut matched = observed.problems.is_empty();
    for problem in &observed.problems {
        eprintln!("error    {problem}");
    }
    if run.record && !matched {
        // A derived range is only as current as its whole file: a partial record would pin
        // ranges beside a whole file of another run.
        eprintln!(
            "recorded nothing in {}: a record keeps the results of a run without errors",
            footage::RESULTS_FILE
        );
    } else if run.record {
        footage::write(
            &results_path,
            &pinned.recorded(&clips, &observed.results).to_text(),
        )?;
        println!(
            "recorded {} result(s) in {}",
            observed.results.clips.len(),
            footage::RESULTS_FILE
        );
    } else {
        let differences = pinned.differences(&clips, &observed.results);
        for difference in &differences {
            eprintln!("changed  {difference}");
        }
        if !differences.is_empty() {
            matched = false;
            eprintln!(
                "The verdicts or report digests differ from {}. Find out why, then record them with --record and say in the pull request which clips changed.",
                footage::RESULTS_FILE
            );
        }
    }
    for problem in list.unexplained(&clips, &observed.results.clips) {
        matched = false;
        eprintln!("finding  {problem}");
    }
    println!(
        "{} result(s), {} skipped, {} error(s)",
        observed.results.clips.len(),
        observed.skipped,
        observed.problems.len()
    );
    Ok(matched)
}

/// What a run of the selected clips gave.
struct Observed {
    results: footage::Results,
    skipped: usize,
    problems: Vec<String>,
}

/// Puts each clip in the cache, then runs seizurecheck on what the run checks of each, side by side
/// as `run.jobs` allows, each command on its share of the processors.
fn observe(
    selected: &[&footage::Clip],
    cache: &Path,
    run: &FootageRun,
) -> Result<Observed, String> {
    let mut observed = Observed {
        results: footage::Results::default(),
        skipped: 0,
        problems: Vec::new(),
    };
    let mut present = Vec::new();
    for clip in selected {
        match run.ensure(clip, cache) {
            Err(problem) if run.require_all => return Err(problem),
            Err(problem) => observed.problems.push(format!("{}: {problem}", clip.name)),
            Ok(footage::Present::Skipped) => {
                observed.skipped += 1;
                println!(
                    "skipped  {}: not in {} and the run is offline",
                    clip.name,
                    cache.display()
                );
            }
            Ok(footage::Present::At(path)) => present.push((*clip, path)),
        }
    }
    if present.is_empty() {
        return Ok(observed);
    }
    let program = match &run.program {
        Some(program) => program.clone(),
        None => footage::build_seizurecheck(repository())?,
    };
    let processors = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    let jobs = run
        .jobs
        .unwrap_or_else(|| footage::default_jobs(processors));
    let threads_beside_others = footage::threads_per_job(processors, jobs);
    let mut whole_runs = BTreeMap::new();
    let parts: Vec<(footage::Part<'_>, &Path)> = present
        .iter()
        .flat_map(|(clip, path)| {
            clip.parts()
                .into_iter()
                .map(move |part| (part, path.as_path()))
        })
        .collect();
    footage::side_by_side(
        &parts,
        jobs,
        |(part, _)| part.alone(),
        |(part, _)| part.start_order(),
        |(part, path)| {
            let threads = if run.shared_pattern_scan {
                footage::SHARED_PATTERN_SCAN_THREADS
            } else if part.alone() {
                processors
            } else {
                threads_beside_others
            };
            let start = Instant::now();
            (
                footage::run_seizurecheck(&program, path, part, threads, run.shared_pattern_scan),
                start.elapsed(),
            )
        },
        |(part, _), (outcome, took)| match outcome {
            Ok(ran) => {
                println!(
                    "checked  {} in {:.1} s: {}",
                    part.name(),
                    took.as_secs_f64(),
                    footage::describe(&ran.observation)
                );
                take_run(&mut observed, &mut whole_runs, part, ran);
            }
            Err(problem) => observed
                .problems
                .push(format!("{}: {problem}", part.name())),
        },
    );
    Ok(observed)
}

/// Adds what a run of `part` gave to `observed`. A whole file's run gives its time ranges
/// without a run of their own their verdicts, and stays in `whole_runs` for the ranges that have
/// one, whose run must agree with it. A run on a stated screen can differ from the whole file's.
/// The runs of a clip come whole file first.
fn take_run(
    observed: &mut Observed,
    whole_runs: &mut BTreeMap<String, footage::Ran>,
    part: &footage::Part<'_>,
    ran: footage::Ran,
) {
    if part.screen.is_some() {
        observed
            .results
            .insert(part, ran.observation, ran.report_digest);
        return;
    }
    if part.range.is_none() {
        for (range, derived) in footage::derived_ranges(part.clip, &ran) {
            match derived {
                Ok(range_observation) => {
                    println!(
                        "derived  {}: {}",
                        range.name(),
                        footage::describe(&range_observation)
                    );
                    observed.results.insert(&range, range_observation, None);
                }
                Err(problem) => observed
                    .problems
                    .push(format!("{}: {problem}", range.name())),
            }
        }
        observed
            .results
            .insert(part, ran.observation.clone(), ran.report_digest.clone());
        whole_runs.insert(part.clip.name.clone(), ran);
        return;
    }
    match whole_runs.get(&part.clip.name) {
        Some(whole) => match footage::range_run_difference(whole, part, &ran) {
            Ok(line) => observed.problems.extend(line),
            Err(problem) => observed
                .problems
                .push(format!("{}: {problem}", part.name())),
        },
        None => observed.problems.push(format!(
            "{}: no run of the whole file to compare the range with",
            part.name()
        )),
    }
    observed
        .results
        .insert(part, ran.observation, ran.report_digest);
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use regex::Regex;
    use yaml_rust2::{Yaml, YamlLoader};

    use super::{BTreeMap, Observed, ffmpeg, footage, footage_run, observe, repository, take_run};

    /// The Rust files under `directory`, at any depth.
    fn rust_files_under(directory: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        for entry in fs::read_dir(directory).expect("the directory is readable") {
            let path = entry.expect("the entry is readable").path();
            if path.is_dir() {
                files.extend(rust_files_under(&path));
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
        files
    }

    /// Whether a line of `run` outside a comment has `--env name` or `--env name=value`.
    fn passes(run: &str, name: &str) -> bool {
        run.lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .any(|line| {
                let words: Vec<&str> = line.split_whitespace().collect();
                words
                    .windows(2)
                    .any(|pair| pair[0] == "--env" && pair[1].split('=').next() == Some(name))
            })
    }

    /// What a run of seizurecheck gives when its report lists, under WCAG, failures from and to
    /// these seconds.
    fn ran_with_wcag_failures(failures: &[(u64, u64)]) -> footage::Ran {
        let failures: Vec<String> = failures
            .iter()
            .map(|(start, end)| {
                format!(
                    r#"{{"start": {{"numerator": {start}, "denominator": 1}}, "end": {{"numerator": {end}, "denominator": 1}}}}"#
                )
            })
            .collect();
        let verdict = if failures.is_empty() { "pass" } else { "fail" };
        let text = format!(
            r#"{{"tool_version": "0.1.0", "video": {{"duration": {{"numerator": 60, "denominator": 1}}}}, "rule_sets": [{{"id": "wcag-2-2-sc-2-3-1", "verdict": "{verdict}", "analysis_version": 16, "failures": [{}], "warnings": []}}]}}"#,
            failures.join(", ")
        );
        let code = Some(i32::from(!failures.is_empty()));
        footage::Ran {
            observation: footage::observation(code, &text, "", "/c/storm.webm", "storm.webm")
                .expect("a valid report"),
            report_digest: footage::report_digest(code, &text).expect("a valid report"),
            report: footage::report(code, &text).expect("a valid report"),
        }
    }

    fn storm_with_ranges() -> footage::Clip {
        let range = |from: &str, to: &str, own_run| footage::TimeRange {
            from: from.to_owned(),
            to: to.to_owned(),
            what: String::new(),
            own_run,
        };
        footage::Clip {
            name: "storm.webm".to_owned(),
            kind: footage::Kind::Flashing,
            urls: Vec::new(),
            sha3_256: String::new(),
            pixels: Some(1280 * 720),
            frames: None,
            time_ranges: vec![range("1", "3", true), range("40", "45", false)],
            expected: BTreeMap::new(),
            screens: Vec::new(),
        }
    }

    #[test]
    fn only_a_manual_offline_run_skips_a_missing_selected_clip() {
        let cache = tempfile::tempdir().expect("an empty cache");
        let storm = storm_with_ranges();
        let mut run = footage_run(vec!["--offline".to_owned()]).expect("valid options");
        run.program = Some(cache.path().join("seizurecheck"));

        let manual = observe(&[&storm], cache.path(), &run).expect("manual runs allow skips");
        assert_eq!(manual.skipped, 1);
        assert_eq!(manual.problems, Vec::<String>::new());
        assert!(manual.results.clips.is_empty());

        run.require_all = true;
        let Err(problem) = observe(&[&storm], cache.path(), &run) else {
            panic!("the complete check requires every selected clip");
        };
        assert!(problem.contains(&storm.name), "{problem}");
        assert!(
            problem.contains(&cache.path().display().to_string()),
            "{problem}"
        );
    }

    #[test]
    fn a_whole_file_gives_its_ranges_their_verdicts_and_a_range_run_must_agree_with_it() {
        let storm = storm_with_ranges();
        let parts = storm.parts();
        let mut observed = Observed {
            results: footage::Results::default(),
            skipped: 0,
            problems: Vec::new(),
        };
        let mut whole_runs = BTreeMap::new();
        take_run(
            &mut observed,
            &mut whole_runs,
            &parts[0],
            ran_with_wcag_failures(&[(2, 3), (42, 43)]),
        );
        take_run(
            &mut observed,
            &mut whole_runs,
            &parts[1],
            ran_with_wcag_failures(&[]),
        );
        let described: Vec<String> = [
            "storm.webm",
            "storm.webm from 1 to 3",
            "storm.webm from 40 to 45",
        ]
        .iter()
        .map(|name| {
            observed
                .results
                .clips
                .get(*name)
                .map_or_else(|| format!("{name}: nothing"), footage::describe)
        })
        .collect();
        assert_eq!(
            described,
            [
                "wcag-2-2-sc-2-3-1 fail (16)",
                "wcag-2-2-sc-2-3-1 pass (16)",
                "wcag-2-2-sc-2-3-1 fail (16)"
            ]
        );
        assert_eq!(
            observed.problems,
            [
                "storm.webm from 1 to 3: the run gives wcag-2-2-sc-2-3-1 pass (16) and the whole file wcag-2-2-sc-2-3-1 fail (16)"
            ]
        );
        // The range's run alone, as when the run of its whole file failed.
        let mut alone = Observed {
            results: footage::Results::default(),
            skipped: 0,
            problems: Vec::new(),
        };
        take_run(
            &mut alone,
            &mut BTreeMap::new(),
            &parts[1],
            ran_with_wcag_failures(&[]),
        );
        assert_eq!(
            alone.problems,
            ["storm.webm from 1 to 3: no run of the whole file to compare the range with"]
        );
    }

    #[test]
    fn the_footage_task_checks_a_program_it_is_given_in_place_of_its_own() {
        let words = |text: &str| text.split_whitespace().map(str::to_owned).collect();
        let run =
            footage_run(words("--program /tmp/seizurecheck harmless")).expect("valid options");
        assert_eq!(run.program, Some(PathBuf::from("/tmp/seizurecheck")));
        assert_eq!(run.selection, ["harmless"]);
        assert_eq!(
            footage_run(words("--program")).map(|run| run.program),
            Err("--program: give the path of a seizurecheck program".to_owned())
        );
        assert_eq!(footage_run(words("")).map(|run| run.program), Ok(None));
        assert_eq!(
            footage_run(words("--whole-file")).map(|run| run.program),
            Err("unknown option --whole-file".to_owned())
        );
    }

    #[test]
    fn a_run_for_the_shared_pattern_scan_takes_its_clips_from_the_list_and_skips_none() {
        let words = |text: &str| text.split_whitespace().map(str::to_owned).collect();
        let run = footage_run(words("--offline --shared-pattern-scan")).expect("valid options");
        assert!(run.shared_pattern_scan && run.require_all);
        assert_eq!(run.jobs.map(std::num::NonZeroUsize::get), Some(1));
        for more in ["harmless", "--jobs 2", "--record"] {
            let problem = footage_run(words(&format!("--shared-pattern-scan {more}")))
                .expect_err("the option decides this itself");
            assert!(problem.starts_with("--shared-pattern-scan "), "{problem}");
        }
    }

    /// The two clips are among the harmless ones, which every hosted run with footage downloads.
    #[test]
    fn the_real_list_has_harmless_clips_for_the_shared_pattern_scan() {
        let text = fs::read_to_string(repository().join(footage::LIST_FILE)).expect("the list");
        let list = footage::List::parse(&text).expect("a valid list");
        assert_eq!(
            list.shared_pattern_scan_clips(),
            [
                "big-buck-bunny-fade-to-black-1080p30.mp4",
                "sintel-credits-slow-fade.mkv"
            ]
        );
    }

    fn read_workflow(file: &str) -> Yaml {
        let path = repository().join(".github/workflows").join(file);
        let text = fs::read_to_string(path).expect("the workflow is readable");
        YamlLoader::load_from_str(&text)
            .expect("the workflow is YAML")
            .remove(0)
    }

    #[test]
    fn the_pr_template_reminder_tracks_the_current_headings() {
        let template = fs::read_to_string(repository().join(".github/pull_request_template.md"))
            .expect("the pull request template is readable");
        let headings: Vec<_> = template
            .lines()
            .filter_map(|line| line.strip_prefix("## "))
            .collect();
        let workflow = read_workflow("pr-template.yml");
        let required = workflow["jobs"]["guidance"]["env"]["REQUIRED_HEADINGS"]
            .as_str()
            .expect("the reminder lists the required template headings");
        assert_eq!(required.lines().collect::<Vec<_>>(), headings);
    }

    #[test]
    fn a_pull_request_signals_the_issue_audit_without_running_its_code_in_the_audit() {
        let audit = read_workflow("issue-audit.yml");
        let events = &audit["on"];
        assert!(events["pull_request_target"].is_badvalue());
        assert!(events["pull_request"].is_badvalue());

        let signal = read_workflow("pr-issue-audit.yml");
        assert!(
            signal["permissions"]
                .as_hash()
                .expect("token permissions")
                .is_empty()
        );
        let jobs = signal["jobs"].as_hash().expect("signal jobs");
        assert_eq!(jobs.len(), 1);
        let job = jobs.values().next().expect("the signal job");
        assert!(job["permissions"].is_badvalue());
        let steps = job["steps"].as_vec().expect("signal steps");
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0]["run"].as_str(), Some("true"));
        let activities: Vec<_> = signal["on"]["pull_request"]["types"]
            .as_vec()
            .expect("pull request activities")
            .iter()
            .filter_map(Yaml::as_str)
            .collect();
        assert_eq!(activities, ["opened", "edited", "reopened", "closed"]);

        let upstream = &events["workflow_run"];
        assert_eq!(upstream["types"][0].as_str(), Some("completed"));
        assert!(
            upstream["workflows"]
                .as_vec()
                .expect("upstream workflows")
                .contains(&signal["name"])
        );
        let steps = audit["jobs"]["audit"]["steps"]
            .as_vec()
            .expect("audit steps");
        let actions: Vec<_> = steps
            .iter()
            .filter(|step| !step["uses"].is_badvalue())
            .collect();
        assert_eq!(actions.len(), 1);
        assert!(
            actions[0]["uses"]
                .as_str()
                .expect("checkout action")
                .starts_with("actions/checkout@")
        );
        assert!(actions[0]["with"]["ref"].is_badvalue());
        assert!(actions[0]["with"]["repository"].is_badvalue());
    }

    #[test]
    fn a_manual_ci_run_can_check_the_real_footage_whole_on_every_platform() {
        let text = fs::read_to_string(repository().join(".github/workflows/ci.yml"))
            .expect("the CI workflow is readable");
        let workflow = &YamlLoader::load_from_str(&text).expect("the workflow is YAML")[0];
        let input = &workflow["on"]["workflow_dispatch"]["inputs"]["footage"];
        assert_eq!(input["default"].as_str(), Some("none"));
        let options: Vec<&str> = input["options"]
            .as_vec()
            .expect("the input lists its options")
            .iter()
            .filter_map(Yaml::as_str)
            .collect();
        assert_eq!(options, ["none", "harmless", "all"]);
        let steps = workflow["jobs"]["part"]["steps"]
            .as_vec()
            .expect("the part job has steps");
        let footage: Vec<(&str, &str)> = steps
            .iter()
            .filter_map(|step| Some((step["if"].as_str()?, step["run"].as_str()?)))
            .filter(|(_, run)| run.contains("cargo xtask real-footage"))
            .collect();
        // One step in the CI container on Linux, one with the runner's Rust elsewhere, both only
        // in part 0 and when a run by hand asks for footage, and one each for the shared pattern
        // scan where the runner has the memory for it.
        assert_eq!(footage.len(), 4, "{footage:?}");
        let when = "matrix.part == 0 && github.event_name == 'workflow_dispatch' && inputs.footage != 'none'";
        let run_for = |platform: &str| {
            let condition = format!("runner.os {platform} && {when}");
            footage
                .iter()
                .find_map(|(step, run)| (*step == condition).then_some(*run))
                .unwrap_or_else(|| panic!("no footage step for {condition}"))
        };
        let linux = run_for("== 'Linux'");
        assert_eq!(
            linux.lines().last(),
            Some(r#"ci/run cargo xtask real-footage ${SELECTION:+"$SELECTION"}"#)
        );
        let scan: Vec<(&str, &str)> = footage
            .iter()
            .copied()
            .filter(|(_, run)| run.contains("--shared-pattern-scan"))
            .collect();
        let linux = format!("runner.os == 'Linux' && {when}");
        let windows = format!("runner.os == 'Windows' && {when}");
        assert_eq!(
            scan,
            [
                (
                    linux.as_str(),
                    "ci/run cargo xtask real-footage --offline --shared-pattern-scan"
                ),
                (
                    windows.as_str(),
                    "cargo xtask real-footage --offline --shared-pattern-scan"
                ),
            ]
        );
        let native = run_for("!= 'Linux'");
        let commands: Vec<_> = native.lines().map(str::trim).collect();
        assert_eq!(
            commands,
            [
                "program=()",
                r#"if [[ "$RUNNER_OS" == macOS ]]; then"#,
                "cargo build --locked --release -p seizurecheck-cli",
                r#"program=(--program "$PWD/ci/macos-footage.sh")"#,
                "fi",
                r#"cargo xtask real-footage "${program[@]}" ${SELECTION:+"$SELECTION"}"#,
            ]
        );
    }

    #[test]
    fn the_later_macos_jobs_on_main_run_the_same_parts_and_steps_as_a_pull_request() {
        let text = fs::read_to_string(repository().join(".github/workflows/ci.yml"))
            .expect("the CI workflow is readable");
        let workflow = &YamlLoader::load_from_str(&text).expect("the workflow is YAML")[0];
        let jobs = &workflow["jobs"];
        let part = &jobs["part"];
        let macos = &jobs["main-macos"];
        let waits_for: Vec<_> = macos["needs"]
            .as_vec()
            .expect("the macOS jobs on main wait for other jobs")
            .iter()
            .filter_map(Yaml::as_str)
            .collect();
        assert_eq!(
            waits_for,
            ["passed-run", "docs-only", "version-only", "part"]
        );
        assert_eq!(
            macos["strategy"]["matrix"]["part"],
            part["strategy"]["matrix"]["part"]
        );
        assert_eq!(macos["steps"], part["steps"]);
        let dependencies = jobs["check"]["needs"]
            .as_vec()
            .expect("the platform check waits for both matrices");
        assert!(
            dependencies
                .iter()
                .any(|job| job.as_str() == Some("main-macos"))
        );
    }

    // Only where bash is sure to be: the script and the workflow are the same on every platform.
    #[cfg(unix)]
    #[test]
    fn the_part_jobs_run_every_part_the_check_script_names() {
        // `Check on <os>` fails a run whose matrix leaves a part out, but only on GitHub. This
        // finds it in the complete check. See
        // docs/adr/0373-the-hosted-jobs-run-the-checks-in-parts-side-by-side.md
        let parts = |platform: &[&str]| {
            let output = std::process::Command::new("bash")
                .arg(repository().join("ci/check.sh"))
                .arg("parts")
                .args(platform)
                .output()
                .expect("bash starts");
            assert!(output.status.success(), "{output:?}");
            String::from_utf8(output.stdout)
                .expect("the parts are text")
                .lines()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let listed = parts(&[]);
        assert_eq!(listed.first().map(String::as_str), Some("0"), "{listed:?}");
        let text = fs::read_to_string(repository().join(".github/workflows/ci.yml"))
            .expect("the CI workflow is readable");
        let workflow = &YamlLoader::load_from_str(&text).expect("the workflow is YAML")[0];
        let part = &workflow["jobs"]["part"]["strategy"]["matrix"];
        let matrix: Vec<String> = part["part"]
            .as_vec()
            .expect("the part job has a matrix of parts")
            .iter()
            .map(|part| match part {
                Yaml::Integer(number) => number.to_string(),
                Yaml::String(name) => name.clone(),
                other => panic!("a part is a number or a name, not {other:?}"),
            })
            .collect();
        assert_eq!(matrix, listed);
        // Every platform has the same parts, so no entry adds one for a single platform.
        assert!(part["include"].is_badvalue(), "{:?}", part["include"]);
        for os in ["ubuntu-24.04", "macos-15", "windows-2025"] {
            assert_eq!(parts(&[os]), listed, "{os}");
        }
    }

    #[test]
    fn a_push_to_main_runs_no_part_when_it_reuses_a_run_of_its_tree() {
        // The parts of a reused run must have passed, and a run that checked its own parts records
        // its tree under the name ci/passed-run.sh looks for. See
        // docs/adr/0410-a-push-to-main-reuses-the-run-that-passed-on-the-same-tree.md
        let text = fs::read_to_string(repository().join(".github/workflows/ci.yml"))
            .expect("the CI workflow is readable");
        let workflow = &YamlLoader::load_from_str(&text).expect("the workflow is YAML")[0];
        let jobs = &workflow["jobs"];
        assert_eq!(
            jobs["passed-run"]["if"].as_str(),
            Some("github.event_name == 'push'")
        );
        for job in ["part", "main-macos"] {
            let condition = jobs[job]["if"].as_str().expect("the job has a condition");
            assert!(
                condition.starts_with("${{ !cancelled() && !needs.passed-run.outputs.run "),
                "{job}: {condition}"
            );
        }
        let steps = jobs["check"]["steps"]
            .as_vec()
            .expect("the check has steps");
        let named = |name: &str| {
            steps
                .iter()
                .find(|step| {
                    step["name"]
                        .as_str()
                        .is_some_and(|step| step.starts_with(name))
                })
                .unwrap_or_else(|| panic!("no step {name}"))
        };
        assert_eq!(
            named("Check that every part passed")["env"]["RUN"].as_str(),
            Some("${{ needs.passed-run.outputs.run || github.run_id }}")
        );
        let record = named("Record that the tree passed");
        assert!(
            record["if"].as_str().is_some_and(
                |condition| condition.starts_with("${{ !needs.passed-run.outputs.run && ")
            ),
            "{:?}",
            record["if"]
        );
        assert_eq!(
            record["with"]["name"].as_str(),
            Some("passed-${{ matrix.os }}-${{ steps.tree.outputs.tree }}")
        );
        let script = fs::read_to_string(repository().join("ci/passed-run.sh"))
            .expect("the script is readable");
        assert!(script.contains("actions/artifacts?name=passed-$os-$tree&"));
    }

    #[test]
    fn a_change_of_markdown_alone_runs_its_parts_on_linux_only() {
        // The two other required checks pass without a part, and they record no tree, so a run that
        // skipped a platform never counts as a run of it. See
        // docs/adr/0464-a-change-of-markdown-alone-is-checked-on-linux-only.md
        let text = fs::read_to_string(repository().join(".github/workflows/ci.yml"))
            .expect("the CI workflow is readable");
        let workflow = &YamlLoader::load_from_str(&text).expect("the workflow is YAML")[0];
        let jobs = &workflow["jobs"];
        // A run by hand checks every platform, whatever changed. So does a pull request onto another
        // branch: pointed at main later, it brings that branch's code and starts no new run.
        assert_eq!(
            jobs["docs-only"]["if"].as_str(),
            Some(
                "github.event_name == 'push' || github.event.pull_request.base.ref == github.event.repository.default_branch"
            )
        );
        let exclude = jobs["part"]["strategy"]["matrix"]["exclude"]
            .as_str()
            .expect("the matrix excludes by an expression");
        assert!(
            exclude.contains(
                r#"needs.docs-only.outputs.docs_only == 'true' && '[{"os":"macos-15"},{"os":"windows-2025"}]'"#
            ),
            "{exclude}"
        );
        assert!(jobs["main-macos"]["if"].as_str().is_some_and(|condition| {
            condition.contains("needs.docs-only.outputs.docs_only != 'true'")
        }));
        let steps = jobs["check"]["steps"]
            .as_vec()
            .expect("the check has steps");
        for name in [
            "Check that every part passed",
            "Name the tree that passed",
            "Record that the tree passed",
        ] {
            let step = steps
                .iter()
                .find(|step| {
                    step["name"]
                        .as_str()
                        .is_some_and(|step| step.starts_with(name))
                })
                .unwrap_or_else(|| panic!("no step {name}"));
            assert!(
                step["if"].as_str().is_some_and(|condition| condition
                    .contains("(matrix.os == 'ubuntu-24.04' || needs.docs-only.outputs.docs_only != 'true')")),
                "{name}: {:?}",
                step["if"]
            );
        }
    }

    #[test]
    fn a_draft_runs_its_parts_on_linux_only() {
        // The two other required checks fail, so that nobody takes a draft for checked, and marking
        // it ready starts the run on every platform. See
        // docs/adr/0470-a-draft-pull-request-is-checked-on-linux-only.md
        let text = fs::read_to_string(repository().join(".github/workflows/ci.yml"))
            .expect("the CI workflow is readable");
        let workflow = &YamlLoader::load_from_str(&text).expect("the workflow is YAML")[0];
        let types = workflow["on"]["pull_request"]["types"]
            .as_vec()
            .expect("the workflow names the events of a pull request");
        for event in ["opened", "synchronize", "reopened", "ready_for_review"] {
            assert!(
                types.iter().any(|kind| kind.as_str() == Some(event)),
                "{event}"
            );
        }
        let jobs = &workflow["jobs"];
        let exclude = jobs["part"]["strategy"]["matrix"]["exclude"]
            .as_str()
            .expect("the matrix excludes by an expression");
        assert!(
            exclude.contains(
                r#"github.event.pull_request.draft && '[{"os":"macos-15"},{"os":"windows-2025"}]'"#
            ),
            "{exclude}"
        );
        let step = jobs["check"]["steps"]
            .as_vec()
            .expect("the check has steps")
            .iter()
            .find(|step| step["name"].as_str() == Some("Say that a draft runs on Linux only"))
            .expect("the check has a step for a draft");
        assert_eq!(
            step["if"].as_str(),
            Some(
                "${{ matrix.os != 'ubuntu-24.04' && github.event.pull_request.draft && needs.docs-only.outputs.docs_only != 'true' }}"
            )
        );
        assert!(
            step["run"]
                .as_str()
                .is_some_and(|run| run.trim_end().ends_with("exit 1"))
        );
    }

    #[test]
    fn a_release_that_changes_only_the_version_runs_no_part() {
        // The required checks pass without a part and record no tree, so such a run never counts as
        // one that checked the tree. See
        // docs/adr/0471-a-release-that-changes-only-the-version-runs-no-part.md and
        // docs/adr/0641-the-own-run-of-a-release-pull-request-skips-the-parts-too.md
        let text = fs::read_to_string(repository().join(".github/workflows/ci.yml"))
            .expect("the CI workflow is readable");
        let workflow = &YamlLoader::load_from_str(&text).expect("the workflow is YAML")[0];
        let jobs = &workflow["jobs"];
        assert_eq!(
            jobs["version-only"]["if"].as_str(),
            Some(
                "github.event_name == 'push' || github.event_name == 'workflow_dispatch' && startsWith(github.ref_name, 'release-please--') && inputs.footage == 'none' || github.event_name == 'pull_request' && startsWith(github.head_ref, 'release-please--') && github.event.pull_request.base.ref == github.event.repository.default_branch && github.event.pull_request.head.repo.full_name == github.repository"
            )
        );
        let skipped = "needs.version-only.outputs.version_only != 'true'";
        for job in ["part", "main-macos"] {
            let condition = jobs[job]["if"].as_str().expect("the job has a condition");
            assert!(condition.contains(skipped), "{job}: {condition}");
        }
        let steps = jobs["check"]["steps"]
            .as_vec()
            .expect("the check has steps");
        for name in [
            "Check that every part passed",
            "Name the tree that passed",
            "Record that the tree passed",
        ] {
            let step = steps
                .iter()
                .find(|step| {
                    step["name"]
                        .as_str()
                        .is_some_and(|step| step.starts_with(name))
                })
                .unwrap_or_else(|| panic!("no step {name}"));
            assert!(
                step["if"]
                    .as_str()
                    .is_some_and(|condition| condition.contains(skipped)),
                "{name}: {:?}",
                step["if"]
            );
        }
    }

    #[test]
    fn cargo_names_the_ffmpeg_directory_in_the_build_directory() {
        // The macOS and Windows jobs set FFMPEG_DIR themselves and the CI image sets its own, so
        // no job notices when .cargo/config.toml stops naming the directory that `cargo xtask
        // fetch-ffmpeg` and the bindings use otherwise. See
        // docs/adr/0374-the-macos-and-windows-jobs-restore-the-compiled-dependencies-from-a-cache.md
        let text = fs::read_to_string(repository().join(".cargo/config.toml"))
            .expect("the Cargo configuration is readable");
        let config: toml::Table = text.parse().expect("the Cargo configuration is TOML");
        let entry = config
            .get("env")
            .and_then(|env| env.get(ffmpeg::DIRECTORY_VARIABLE))
            .expect("the configuration sets the FFmpeg directory");
        assert_eq!(
            entry.get("value").and_then(toml::Value::as_str),
            Some("target/ffmpeg"),
            "{entry}"
        );
        assert_eq!(
            entry.get("relative").and_then(toml::Value::as_bool),
            Some(true),
            "{entry}"
        );
    }

    #[test]
    fn ci_run_passes_every_variable_a_test_reads_into_the_container() {
        // The tests run through `ci/run`, so a variable it leaves out never reaches them, and
        // `SEIZURECHECK_WRITE_SCHEMA=1 ci/run cargo test` would check the schema without writing it.
        let variable = Regex::new(r#""(SEIZURECHECK_[A-Z0-9_]+)""#).expect("a valid expression");
        let run = fs::read_to_string(repository().join("ci/run")).expect("ci/run is readable");
        let mut missing: Vec<String> = fs::read_dir(repository().join("crates"))
            .expect("the crates directory is readable")
            .map(|entry| entry.expect("the entry is readable").path().join("tests"))
            .filter(|tests| tests.is_dir())
            .flat_map(|tests| rust_files_under(&tests))
            .flat_map(|file| {
                let text = fs::read_to_string(&file).expect("the test file is readable");
                variable
                    .captures_iter(&text)
                    .map(|captures| captures[1].to_owned())
                    .collect::<Vec<_>>()
            })
            .filter(|name| !passes(&run, name))
            .collect();
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "ci/run does not pass these variables into the container: {missing:?}"
        );
    }

    #[test]
    fn the_benchmark_workflow_guards_against_the_pinned_baseline_without_congesting_main() {
        let workflow = read_workflow("benchmark.yml");
        let events = &workflow["on"];
        let pr_paths: Vec<&str> = events["pull_request"]["paths"]
            .as_vec()
            .expect("pull_request paths")
            .iter()
            .filter_map(|node| node.as_str())
            .collect();
        let push_paths: Vec<&str> = events["push"]["paths"]
            .as_vec()
            .expect("push paths")
            .iter()
            .filter_map(|node| node.as_str())
            .collect();
        let push_branches: Vec<&str> = events["push"]["branches"]
            .as_vec()
            .expect("push branches")
            .iter()
            .filter_map(|node| node.as_str())
            .collect();
        assert_eq!(push_branches, vec!["main"]);
        assert_eq!(pr_paths, push_paths);
        for required in [
            "crates/seizurecheck-core/**",
            "crates/seizurecheck-testgen/**",
            "xtask/src/benchmark.rs",
            "docs/performance-baseline.toml",
            ".github/workflows/benchmark.yml",
        ] {
            assert!(
                pr_paths.contains(&required),
                "benchmark.yml path filters must include {required}: {pr_paths:?}"
            );
        }
        assert!(!events["schedule"].is_badvalue());
        assert!(!events["workflow_dispatch"].is_badvalue());

        let group = workflow["concurrency"]["group"]
            .as_str()
            .expect("concurrency group");
        assert!(
            group.contains("github.event_name == 'pull_request'")
                && group.contains("format('pr-{0}', github.event.pull_request.number)"),
            "PR runs must cancel only superseded runs of the same PR: {group}"
        );
        assert!(
            group.contains("github.event_name == 'push'")
                && group.contains("format('push-{0}', github.ref_name)"),
            "push runs on main must share a per-branch cancellation group: {group}"
        );
        assert!(
            group.contains("github.run_id"),
            "scheduled and manual runs must keep independent run_id concurrency groups: {group}"
        );
        assert_eq!(
            workflow["concurrency"]["cancel-in-progress"].as_bool(),
            Some(true)
        );

        let steps = workflow["jobs"]["benchmark"]["steps"]
            .as_vec()
            .expect("benchmark steps");
        let runs: String = steps
            .iter()
            .filter_map(|step| step["run"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            runs.contains(super::benchmark::BASELINE_FILE),
            "benchmark.yml must read the pinned baseline commit from {}",
            super::benchmark::BASELINE_FILE
        );
        assert!(
            runs.contains("--example film_speed"),
            "benchmark.yml must build film_speed"
        );
        assert!(
            runs.contains("cp programs/crates/seizurecheck-core/examples/*.rs")
                && !runs.contains("head/crates"),
            "benchmark.yml must measure the baseline with the programs named for it, not with the \
             head's"
        );
        assert!(
            runs.contains("cargo xtask benchmark"),
            "benchmark.yml must run cargo xtask benchmark"
        );
        assert!(
            !runs.contains("${{ steps.baseline.outputs.ref }}"),
            "benchmark.yml must pass baseline ref through env rather than shell interpolation"
        );
    }

    /// A change to the command, the decoder or a report costs a film time too, and `benchmark.yml`
    /// does not run for one.
    #[test]
    fn the_whole_command_is_measured_for_every_change_that_can_cost_a_film_time() {
        let workflow = read_workflow("command-speed.yml");
        let events = &workflow["on"];
        let paths = |event: &str| -> Vec<&str> {
            events[event]["paths"]
                .as_vec()
                .expect("paths")
                .iter()
                .filter_map(|node| node.as_str())
                .collect()
        };
        assert_eq!(paths("pull_request"), paths("push"));
        for required in [
            "crates/seizurecheck-cli/**",
            "crates/seizurecheck-core/Cargo.toml",
            "crates/seizurecheck-core/src/**",
            "crates/seizurecheck-decode/**",
            "crates/seizurecheck-report/**",
            "ci/Containerfile",
            ".cargo/config.toml",
            "xtask/src/command_speed.rs",
            "xtask/src/ffmpeg.rs",
            "xtask/src/footage.rs",
            "xtask/src/main.rs",
            "docs/performance-baseline.toml",
            "docs/reference-set/real-footage.toml",
            ".github/workflows/command-speed.yml",
        ] {
            assert!(paths("push").contains(&required), "{required}");
        }
        assert!(!events["schedule"].is_badvalue());
        assert_eq!(
            workflow["concurrency"]["group"],
            read_workflow("benchmark.yml")["concurrency"]["group"],
        );

        let steps = workflow["jobs"]["command"]["steps"]
            .as_vec()
            .expect("steps");
        assert_eq!(steps[0]["with"]["fetch-depth"].as_i64(), Some(0));
        let run = steps[1]["run"].as_str().expect("a command");
        assert!(
            run.contains("cargo xtask benchmark --suite command"),
            "{run}"
        );
        assert!(run.contains("--against-baseline"), "{run}");
        assert!(run.contains("set -o pipefail"), "{run}");
        assert!(!run.contains("${{"), "{run}");
    }

    #[test]
    fn the_hosted_benchmark_takes_the_programs_from_the_commit_named_for_the_baseline() {
        let workflow = read_workflow("benchmark.yml");
        let steps = workflow["jobs"]["benchmark"]["steps"]
            .as_vec()
            .expect("benchmark steps");
        let named = Some("steps.baseline.outputs.programs != ''");
        let checkout = steps
            .iter()
            .find(|step| step["with"]["path"].as_str() == Some("programs"))
            .expect("a checkout of the programs");
        assert_eq!(
            checkout["with"]["ref"].as_str(),
            Some("${{ steps.baseline.outputs.programs }}")
        );
        assert_eq!(checkout["if"].as_str(), named);
        let copy = steps
            .iter()
            .find(|step| step["run"].as_str().is_some_and(|run| run.contains("cp ")))
            .expect("a step that copies the programs");
        assert_eq!(copy["if"].as_str(), named);
    }
}
