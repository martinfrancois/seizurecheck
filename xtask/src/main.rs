//! Repository maintenance tasks for psecheck, run with `cargo xtask <task>`.

mod adr;
mod dist;
mod ffmpeg;
mod footage;
mod release;
mod results;
mod smoke;

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

/// Exit code for a call that names no known task, as `sysexits.h` defines it.
const EXIT_USAGE: u8 = 64;

fn main() -> ExitCode {
    match env::args().nth(1).as_deref() {
        Some("check-adr") => check_adr(),
        Some("fetch-ffmpeg") => fetch_ffmpeg(),
        Some(task @ ("dist" | "checksums" | "smoke-test" | "reference-results")) => {
            release::run(task, repository(), env::args().skip(2).collect())
        }
        Some("real-footage") => real_footage(env::args().skip(2).collect()),
        _ => {
            eprintln!("usage: cargo xtask <task>");
            eprintln!();
            eprintln!("  check-adr     check the shape of every decision record in docs/adr/");
            eprintln!(
                "  fetch-ffmpeg  download, check and unpack the FFmpeg libraries pinned in {}",
                ffmpeg::PIN_FILE
            );
            eprintln!("{}", release::USAGE);
            eprintln!(
                "  real-footage  run the clips of {} through psecheck and compare the verdicts with {}",
                footage::LIST_FILE,
                footage::RESULTS_FILE
            );
            eprintln!("{REAL_FOOTAGE_USAGE}");
            ExitCode::from(EXIT_USAGE)
        }
    }
}

const REAL_FOOTAGE_USAGE: &str = "
cargo xtask real-footage [--offline] [--record] [harmless|flashing|CLIP...]

  The directory named by PSECHECK_FOOTAGE keeps the clips. Missing clips are downloaded and
  checked by digest; with --offline they are skipped. --record writes what psecheck said into
  the results file instead of comparing. Without a selection every clip is checked.";

fn repository() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the xtask crate sits one level below the repository root")
}

fn check_adr() -> ExitCode {
    let directory = repository().join(adr::DIRECTORY);

    let violations = match adr::violations_in(&directory) {
        Ok(violations) => violations,
        Err(error) => {
            eprintln!("cannot read {}: {error}", directory.display());
            return ExitCode::FAILURE;
        }
    };
    if violations.is_empty() {
        println!(
            "every decision record in {} has the expected shape",
            adr::DIRECTORY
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

fn fetch_ffmpeg() -> ExitCode {
    match fetched_ffmpeg() {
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

fn fetched_ffmpeg() -> Result<String, String> {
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
#[derive(Debug, Default)]
struct FootageRun {
    offline: bool,
    record: bool,
    selection: Vec<String>,
}

fn footage_run(arguments: Vec<String>) -> Result<FootageRun, String> {
    let mut run = FootageRun::default();
    for argument in arguments {
        match argument.as_str() {
            "--offline" => run.offline = true,
            "--record" => run.record = true,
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
            &pinned.recorded(&clips, &observed.clips).to_text(),
        )?;
        println!(
            "recorded {} clip(s) in {}",
            observed.clips.len(),
            footage::RESULTS_FILE
        );
    } else {
        let differences = pinned.differences(&clips, &observed.clips);
        for difference in &differences {
            eprintln!("changed  {difference}");
        }
        if !differences.is_empty() {
            matched = false;
            eprintln!(
                "The verdicts differ from {}. Find out why, then record them with --record and say in the pull request which clips changed.",
                footage::RESULTS_FILE
            );
        }
    }
    for problem in list.unexplained(&clips, &observed.clips) {
        matched = false;
        eprintln!("finding  {problem}");
    }
    println!(
        "{} checked, {} skipped, {} error(s)",
        observed.clips.len(),
        observed.skipped,
        observed.problems.len()
    );
    Ok(matched)
}

/// What a run of the selected clips gave.
struct Observed {
    clips: BTreeMap<String, footage::Observation>,
    skipped: usize,
    problems: Vec<String>,
}

/// Puts each clip in the cache and runs psecheck on it, one clip at a time: one analysis of a
/// large file can take several GiB of memory.
fn observe(
    selected: &[&footage::Clip],
    cache: &Path,
    run: &FootageRun,
) -> Result<Observed, String> {
    let mut psecheck: Option<PathBuf> = None;
    let mut observed = Observed {
        clips: BTreeMap::new(),
        skipped: 0,
        problems: Vec::new(),
    };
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
            Ok(footage::Present::At(path)) => {
                // Built once, and only when a clip is there to run.
                let program = if let Some(program) = &psecheck {
                    program.clone()
                } else {
                    let built = footage::build_psecheck(repository())?;
                    psecheck = Some(built.clone());
                    built
                };
                let start = Instant::now();
                match footage::run_psecheck(&program, &path, &clip.name) {
                    Ok(observation) => {
                        println!(
                            "checked  {} in {:.1} s: {}",
                            clip.name,
                            start.elapsed().as_secs_f64(),
                            footage::describe(&observation)
                        );
                        observed.clips.insert(clip.name.clone(), observation);
                    }
                    Err(problem) => observed.problems.push(format!("{}: {problem}", clip.name)),
                }
            }
        }
    }
    Ok(observed)
}
