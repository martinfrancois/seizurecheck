//! Runs the built `psecheck` binary and checks what a user sees.

use std::process::{Command, Output};

fn psecheck(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_psecheck"))
        .args(arguments)
        .output()
        .expect("the psecheck binary starts")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("psecheck writes UTF-8")
}

fn assert_not_analysed(output: &Output) {
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(text(&output.stdout), "");
    assert!(
        text(&output.stderr).contains("analysis is not implemented yet"),
        "stderr was: {}",
        text(&output.stderr)
    );
}

#[test]
fn version_flag_prints_the_name_and_version() {
    let output = psecheck(&["--version"]);

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        text(&output.stdout),
        concat!("psecheck ", env!("CARGO_PKG_VERSION"), "\n")
    );
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn a_run_without_arguments_exits_with_2_and_says_analysis_is_missing() {
    assert_not_analysed(&psecheck(&[]));
}

#[test]
fn a_video_path_is_never_reported_as_a_pass() {
    assert_not_analysed(&psecheck(&["video.mp4"]));
}

#[test]
fn version_flag_with_more_arguments_is_not_a_version_request() {
    assert_not_analysed(&psecheck(&["--version", "video.mp4"]));
}
