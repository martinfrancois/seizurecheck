//! Repository maintenance tasks for psecheck, run with `cargo xtask <task>`.

mod adr;

use std::env;
use std::path::Path;
use std::process::ExitCode;

/// Exit code for a call that names no known task, as `sysexits.h` defines it.
const EXIT_USAGE: u8 = 64;

fn main() -> ExitCode {
    if env::args().nth(1).as_deref() == Some("check-adr") {
        return check_adr();
    }
    eprintln!("usage: cargo xtask check-adr");
    eprintln!();
    eprintln!("  check-adr  check the shape of every decision record in docs/adr/");
    ExitCode::from(EXIT_USAGE)
}

fn check_adr() -> ExitCode {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the xtask crate sits one level below the repository root");
    let directory = repository.join(adr::DIRECTORY);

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
