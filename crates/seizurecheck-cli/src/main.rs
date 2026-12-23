//! The `seizurecheck` command: find flashes in videos that can trigger seizures.
//!
//! `seizurecheck <file>` decodes the file, analyses it under the selected rule sets, prints one
//! verdict per rule set and writes the reports asked for. It exits with 0 when every selected
//! rule set passes, 1 when at least one fails, 2 when it refuses the file, and 3 when the run
//! could not finish: a file that was not analysed in full must never exit with 0 or 1. The codes
//! are martinfrancois's decisions in `docs/adr/0027-command-defaults-exit-codes-and-report.md` and
//! `docs/adr/0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md`.

mod arguments;
mod decoder;
mod displays;
mod mapping;
mod marks;
mod memory;
mod no_verdict;
mod presentation;
mod progress;
mod quantity;
mod run;
mod self_test;
mod stills;
mod summary;
mod terminal;
mod time_range;
mod timecode;

use std::io::Write as _;
use std::panic::{self, UnwindSafe};
use std::process::ExitCode;

use no_verdict::EXIT_UNFINISHED;

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    guarded(|| run::main(&arguments))
}

/// Runs `command` and gives its exit code. A panic is a mistake in seizurecheck, and it ends the
/// run with code 3: the check did not finish, so there is no verdict. The default hook has
/// printed where the panic happened by then.
fn guarded(command: impl FnOnce() -> u8 + UnwindSafe) -> ExitCode {
    if let Ok(code) = panic::catch_unwind(command) {
        ExitCode::from(code)
    } else {
        let _ = writeln!(
            std::io::stderr(),
            "seizurecheck: an internal error stopped the check. There is no verdict, and no report \
             was written."
        );
        ExitCode::from(EXIT_UNFINISHED)
    }
}

#[cfg(test)]
mod tests {
    use std::process::ExitCode;

    use super::guarded;

    #[test]
    fn a_panic_ends_the_run_with_code_3() {
        assert_eq!(guarded(|| panic!("a mistake")), ExitCode::from(3));
    }

    #[test]
    fn an_exit_code_passes_through() {
        assert_eq!(guarded(|| 1), ExitCode::from(1));
    }
}
