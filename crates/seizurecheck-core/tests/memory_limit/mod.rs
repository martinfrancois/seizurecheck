//! The memory that the analyses running at once in one test binary may hold together, shared by
//! the flash and the pattern tests. See
//! `docs/adr/0187-the-memory-limit-of-the-test-analyses-can-be-raised-from-the-environment.md`.

use std::env::{self, VarError};
use std::sync::OnceLock;

/// The environment variable that sets the limit, in megabytes of 1,000,000 bytes.
pub const VARIABLE: &str = "SEIZURECHECK_TEST_MEMORY_MB";

/// The limit when the variable is not set, small enough for a hosted CI runner. See
/// `docs/adr/0118-the-flash-tests-analyse-without-the-pattern-check-within-a-1-8-gb-limit.md`.
pub const DEFAULT_BYTES: u64 = 1_800_000_000;

/// The limit in bytes: `SEIZURECHECK_TEST_MEMORY_MB` megabytes, or [`DEFAULT_BYTES`] when it is not
/// set. Panics, with the value it read, on a value that is not a whole number of megabytes above
/// zero, so that a mistyped limit never runs the tests under another one.
pub fn bytes() -> u64 {
    static BYTES: OnceLock<u64> = OnceLock::new();
    *BYTES.get_or_init(|| parse(env::var(VARIABLE)))
}

/// The limit that the value of the variable sets.
fn parse(value: Result<String, VarError>) -> u64 {
    match value {
        Err(VarError::NotPresent) => DEFAULT_BYTES,
        Err(VarError::NotUnicode(value)) => {
            let value = value.to_string_lossy();
            panic!("{VARIABLE} is {value:?}, not a whole number of megabytes")
        }
        Ok(value) => bytes_of(&value).unwrap_or_else(|| {
            panic!("{VARIABLE} is {value:?}, not a whole number of megabytes above zero")
        }),
    }
}

/// The limit in bytes that a value of [`VARIABLE`] sets, or `None` for a value the tests refuse.
pub fn bytes_of(value: &str) -> Option<u64> {
    value
        .parse::<u64>()
        .ok()
        .filter(|&megabytes| megabytes > 0)
        .and_then(|megabytes| megabytes.checked_mul(1_000_000))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unset_variable_keeps_the_default_limit() {
        assert_eq!(parse(Err(VarError::NotPresent)), 1_800_000_000);
    }

    #[test]
    fn a_whole_number_of_megabytes_sets_the_limit() {
        assert_eq!(parse(Ok("3600".to_owned())), 3_600_000_000);
    }

    #[test]
    #[should_panic(expected = "SEIZURECHECK_TEST_MEMORY_MB is \"3.6\"")]
    fn a_fraction_of_a_megabyte_fails() {
        parse(Ok("3.6".to_owned()));
    }

    #[test]
    #[should_panic(expected = "SEIZURECHECK_TEST_MEMORY_MB is \"3600MB\"")]
    fn a_unit_fails() {
        parse(Ok("3600MB".to_owned()));
    }

    #[test]
    #[should_panic(expected = "SEIZURECHECK_TEST_MEMORY_MB is \"\"")]
    fn an_empty_value_fails() {
        parse(Ok(String::new()));
    }

    #[test]
    #[should_panic(expected = "SEIZURECHECK_TEST_MEMORY_MB is \"0\"")]
    fn zero_fails() {
        parse(Ok("0".to_owned()));
    }

    #[test]
    #[should_panic(expected = "SEIZURECHECK_TEST_MEMORY_MB is \"18446744073709551615\"")]
    fn more_bytes_than_fit_in_u64_fail() {
        parse(Ok(u64::MAX.to_string()));
    }
}
