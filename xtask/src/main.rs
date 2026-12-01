//! Repository maintenance tasks for psecheck, run with `cargo xtask <task>`.

mod adr;
mod benchmark;
mod dist;
mod ffmpeg;
mod footage;
mod release;
mod results;
mod smoke;
mod test_memory;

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
        Some("fetch-ffmpeg") => fetch_ffmpeg(),
        Some(task @ ("dist" | "checksums" | "smoke-test" | "reference-results")) => {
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
                "  fetch-ffmpeg  download, check and unpack the FFmpeg libraries pinned in {}",
                ffmpeg::PIN_FILE
            );
            eprintln!("{}", release::USAGE);
            eprintln!(
                "  real-footage  run the clips of {} through psecheck and compare the verdicts and report digests with {}",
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
cargo xtask real-footage [--offline] [--record] [--whole-file] [--jobs N] [--program PATH]
                         [harmless|flashing|CLIP...]

  The directory named by PSECHECK_FOOTAGE keeps the clips. Missing clips are downloaded and
  checked by digest; with --offline they are skipped. --record writes what psecheck said into
  the results file instead of comparing. Without a selection every clip is checked.
  A clip with time ranges in the list is checked in those ranges; --whole-file checks every
  clip whole instead, as before a release. --jobs N checks up to N files side by side (default
  4, or one per processor when there are fewer), each on an equal share of the processors; a
  file with frames larger than 1080p is checked alone, on all of them. --program PATH checks
  that program, such as the one of a release archive, in place of building one.";

const BENCHMARK_USAGE: &str = "
cargo xtask benchmark <base directory> <head directory>

  Each directory holds an `analysis_speed` and a `pattern_speed` built with
  `cargo build --release --locked -p psecheck-core \\
    --example analysis_speed --example pattern_speed`,
  as in docs/performance.md.";

fn benchmark(arguments: &[String]) -> ExitCode {
    let [base, head] = arguments else {
        eprintln!("{BENCHMARK_USAGE}");
        return ExitCode::from(EXIT_USAGE);
    };
    match benchmark::compare(Path::new(base), Path::new(head)) {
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

fn repository() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the xtask crate sits one level below the repository root")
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
    let pin_file = repository().join(ffmpeg::PIN_FILE);
    let text = fs::read_to_string(&pin_file)
        .map_err(|error| format!("cannot read {}: {error}", pin_file.display()))?;
    let pin =
        ffmpeg::Pin::parse(&text).map_err(|problem| format!("{}: {problem}", ffmpeg::PIN_FILE))?;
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
struct FootageRun {
    offline: bool,
    record: bool,
    whole_file: bool,
    /// The files side by side, when the run names a number.
    jobs: Option<NonZeroUsize>,
    /// A program built before, which the run checks in place of building its own.
    program: Option<PathBuf>,
    selection: Vec<String>,
}

fn footage_run(arguments: Vec<String>) -> Result<FootageRun, String> {
    let mut run = FootageRun {
        offline: false,
        record: false,
        whole_file: false,
        jobs: None,
        program: None,
        selection: Vec::new(),
    };
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--offline" => run.offline = true,
            "--record" => run.record = true,
            "--whole-file" => run.whole_file = true,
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
                    return Err("--program: give the path of a psecheck program".to_owned());
                }
                run.program = Some(PathBuf::from(path));
            }
            option if option.starts_with('-') => {
                return Err(format!("unknown option {option}"));
            }
            _ => run.selection.push(argument),
        }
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

/// Runs the selected clips and says whether everything matched.
fn checked_footage(run: &FootageRun) -> Result<bool, String> {
    let cache = env::var_os(footage::CACHE_VARIABLE)
        .map(PathBuf::from)
        .ok_or_else(|| {
            format!(
                "{} is not set. Set it to a directory outside the checkout that keeps the clips; docs/reference-set/real-footage.md says how.",
                footage::CACHE_VARIABLE
            )
        })?;
    fs::create_dir_all(&cache).map_err(|error| ffmpeg::cannot("create", &cache, &error))?;

    let list = footage::List::parse(&footage::read(&repository().join(footage::LIST_FILE))?)
        .map_err(|problem| format!("{}: {problem}", footage::LIST_FILE))?;
    let manifest = list.manifest();
    let footage::Present::At(manifest_path) =
        footage::ensure(&manifest, &cache, run.offline, ffmpeg::download)?
    else {
        println!(
            "skipped every clip: the media manifest {} is not in {} and the run is offline",
            manifest.name,
            cache.display()
        );
        return Ok(true);
    };
    let clips = list.clips(&footage::read(&manifest_path)?)?;
    let selected = footage::selected(&clips, &run.selection)?;

    let results_path = repository().join(footage::RESULTS_FILE);
    let pinned = footage::Results::parse(&footage::read(&results_path)?)
        .map_err(|problem| format!("{}: {problem}", footage::RESULTS_FILE))?;

    let observed = observe(&selected, &cache, run)?;
    let mut matched = observed.problems.is_empty();
    for problem in &observed.problems {
        eprintln!("error    {problem}");
    }
    if run.record {
        footage::write(
            &results_path,
            &pinned.recorded(&clips, &observed.results).to_text(),
        )?;
        println!(
            "recorded {} clip(s) in {}",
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
        "{} checked, {} skipped, {} error(s)",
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

/// Puts each clip in the cache, then runs psecheck on what the run checks of each, side by side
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
        match footage::ensure(clip, cache, run.offline, ffmpeg::download) {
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
        None => footage::build_psecheck(repository())?,
    };
    let processors = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    let jobs = run
        .jobs
        .unwrap_or_else(|| footage::default_jobs(processors));
    let threads_beside_others = footage::threads_per_job(processors, jobs);
    let parts: Vec<(footage::Part<'_>, &Path)> = present
        .iter()
        .flat_map(|(clip, path)| {
            clip.parts(run.whole_file)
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
            let threads = if part.alone() {
                processors
            } else {
                threads_beside_others
            };
            let start = Instant::now();
            (
                footage::run_psecheck(&program, path, part, threads),
                start.elapsed(),
            )
        },
        |(part, _), (outcome, took)| match outcome {
            Ok((observation, report_digest)) => {
                println!(
                    "checked  {} in {:.1} s: {}",
                    part.name(),
                    took.as_secs_f64(),
                    footage::describe(&observation)
                );
                observed.results.insert(part, observation, report_digest);
            }
            Err(problem) => observed
                .problems
                .push(format!("{}: {problem}", part.name())),
        },
    );
    Ok(observed)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use regex::Regex;
    use yaml_rust2::{Yaml, YamlLoader};

    use super::{footage_run, repository};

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

    #[test]
    fn the_footage_task_checks_a_program_it_is_given_in_place_of_its_own() {
        let words = |text: &str| text.split_whitespace().map(str::to_owned).collect();
        let run = footage_run(words("--whole-file --program /tmp/psecheck harmless"))
            .expect("valid options");
        assert_eq!(run.program, Some(PathBuf::from("/tmp/psecheck")));
        assert!(run.whole_file);
        assert_eq!(run.selection, ["harmless"]);
        assert_eq!(
            footage_run(words("--program")).map(|run| run.program),
            Err("--program: give the path of a psecheck program".to_owned())
        );
        assert_eq!(footage_run(words("")).map(|run| run.program), Ok(None));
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
        let steps = workflow["jobs"]["check"]["steps"]
            .as_vec()
            .expect("the check job has steps");
        let footage: Vec<(&str, &str)> = steps
            .iter()
            .filter_map(|step| Some((step["if"].as_str()?, step["run"].as_str()?)))
            .filter(|(_, run)| run.contains("cargo xtask real-footage --whole-file"))
            .collect();
        // One step in the CI container on Linux, one with the runner's Rust elsewhere, both only
        // when a run by hand asks for footage.
        assert_eq!(footage.len(), 2, "{footage:?}");
        for (condition, _) in &footage {
            assert!(
                condition.contains("github.event_name == 'workflow_dispatch'")
                    && condition.contains("inputs.footage != 'none'"),
                "{condition}"
            );
        }
        assert!(footage.iter().any(|(condition, run)| {
            condition.contains("runner.os == 'Linux'")
                && run.contains("ci/run cargo xtask real-footage")
        }));
        assert!(footage.iter().any(|(condition, run)| {
            condition.contains("runner.os != 'Linux'") && !run.contains("ci/run")
        }));
    }

    #[test]
    fn ci_run_passes_every_variable_a_test_reads_into_the_container() {
        // The tests run through `ci/run`, so a variable it leaves out never reaches them, and
        // `PSECHECK_WRITE_SCHEMA=1 ci/run cargo test` would check the schema without writing it.
        let variable = Regex::new(r#""(PSECHECK_[A-Z0-9_]+)""#).expect("a valid expression");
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
}
