//! Repository maintenance tasks for psecheck, run with `cargo xtask <task>`.

mod adr;
mod dist;
mod ffmpeg;
mod release;
mod results;
mod smoke;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Exit code for a call that names no known task, as `sysexits.h` defines it.
const EXIT_USAGE: u8 = 64;

fn main() -> ExitCode {
    match env::args().nth(1).as_deref() {
        Some("check-adr") => check_adr(),
        Some("fetch-ffmpeg") => fetch_ffmpeg(),
        Some(task @ ("dist" | "checksums" | "smoke-test" | "reference-results")) => {
            release::run(task, repository(), env::args().skip(2).collect())
        }
        _ => {
            eprintln!("usage: cargo xtask <task>");
            eprintln!();
            eprintln!("  check-adr     check the shape of every decision record in docs/adr/");
            eprintln!(
                "  fetch-ffmpeg  download, check and unpack the FFmpeg libraries pinned in {}",
                ffmpeg::PIN_FILE
            );
            eprintln!("{}", release::USAGE);
            ExitCode::from(EXIT_USAGE)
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
