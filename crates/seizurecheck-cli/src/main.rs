//! The `seizurecheck` command: find flashes in videos that can trigger seizures.
//!
//! `seizurecheck <file>` decodes the file, analyses it under the selected rule sets, prints one
//! verdict per rule set and writes the reports asked for. It exits with 0 when every selected
//! rule set passes, 1 when at least one fails, and 2 when there is no verdict, whatever the
//! reason: a file that could not be analysed in full must never exit with 0 or 1. The codes are
//! martinfrancois's decision in `docs/adr/0027-command-defaults-exit-codes-and-report.md`.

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
mod stills;
mod summary;
mod terminal;
mod time_range;
mod timecode;

use std::io::Write as _;
use std::panic::{self, UnwindSafe};
use std::process::ExitCode;

use no_verdict::EXIT_NO_VERDICT;

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    guarded(|| run::main(&arguments))
}

/// Runs `command` and gives its exit code. A panic is a mistake in seizurecheck, and it ends the
/// run with code 2: the check did not finish, so there is no verdict. The default hook has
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
        ExitCode::from(EXIT_NO_VERDICT)
    }
}

#[cfg(test)]
mod tests {
    use std::process::ExitCode;

    use super::guarded;

    #[test]
    fn a_panic_ends_the_run_with_code_2() {
        assert_eq!(guarded(|| panic!("a mistake")), ExitCode::from(2));
    }

    #[test]
    fn an_exit_code_passes_through() {
        assert_eq!(guarded(|| 1), ExitCode::from(1));
    }
}
