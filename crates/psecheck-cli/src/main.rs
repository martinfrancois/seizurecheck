//! The `psecheck` command: PSE check for video files.
//!
//! Analysis is not implemented yet. Until it is, the command answers
//! `--version` and refuses every other call with exit code 2.

use std::env;
use std::process::ExitCode;

/// The exit code for "no video was analysed". A pass exits with 0 and a fail
/// with 1, so a run that checked nothing must be neither, or a script would
/// read it as a verdict.
const EXIT_NOT_ANALYSED: u8 = 2;

fn main() -> ExitCode {
    // One flag needs no argument parser. A parser comes with the first option
    // that takes a value.
    let mut arguments = env::args_os().skip(1);
    let first = arguments.next();
    if first.is_some_and(|argument| argument == "--version") && arguments.next().is_none() {
        println!("{} {}", env!("CARGO_BIN_NAME"), env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    eprintln!(
        "{}: analysis is not implemented yet, so no video was checked",
        env!("CARGO_BIN_NAME")
    );
    ExitCode::from(EXIT_NOT_ANALYSED)
}
