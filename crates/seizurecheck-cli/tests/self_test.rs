//! `seizurecheck --self-test` as a user runs it. The clips and their expected verdicts are checked
//! in `src/self_test/tests.rs`.

mod support;

use std::process::Command;

use support::{seizurecheck_as_given, stderr, stdout};

#[test]
fn the_self_test_gives_every_expected_verdict() {
    let directory = tempfile::Builder::new().tempdir().expect("a directory");
    let output = Command::new(env!("CARGO_BIN_EXE_seizurecheck"))
        .arg("--self-test")
        .current_dir(directory.path())
        .output()
        .expect("the seizurecheck binary starts");

    assert_eq!(
        stdout(&output),
        "Self-test: 72 of 72 cases gave the expected verdict.\n"
    );
    assert_eq!(stderr(&output), "");
    assert_eq!(output.status.code(), Some(0));
    let left = std::fs::read_dir(directory.path()).expect("the directory");
    assert_eq!(left.count(), 0, "the self-test left a file");
}

#[test]
fn the_self_test_with_a_file_checks_nothing() {
    for arguments in [["--self-test", "video.mp4"], ["video.mp4", "--self-test"]] {
        let output = seizurecheck_as_given(arguments);

        assert_eq!(output.status.code(), Some(3));
        assert_eq!(stdout(&output), "");
        assert!(
            stderr(&output).contains("--self-test takes no other argument"),
            "{}",
            stderr(&output)
        );
    }
}

/// `std::env::temp_dir` reads `TMPDIR` on Unix only.
#[cfg(unix)]
#[test]
fn a_self_test_without_a_place_for_its_clips_could_not_finish() {
    let output = Command::new(env!("CARGO_BIN_EXE_seizurecheck"))
        .arg("--self-test")
        .env("TMPDIR", "/dev/null")
        .output()
        .expect("the seizurecheck binary starts");

    assert_eq!(output.status.code(), Some(3));
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).starts_with("seizurecheck: the self-test could not run: "),
        "{}",
        stderr(&output)
    );
}
