//! The scripts of the guide that check a folder of files, run as a user runs them.

mod support;

use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use support::{
    BLACK, GREY, Picture, WHITE, alternating, fixture, json_file, scratch, stderr, stdout,
    write_apng,
};

/// The script of the section "Check a folder of files" in `docs/reading-the-output.md` in the
/// `language` of its block.
fn script(language: &str) -> String {
    let guide = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/reading-the-output.md"
    );
    // A checkout on Windows can have CR LF at the line ends.
    let text = fs::read_to_string(guide)
        .expect("the guide is readable")
        .replace("\r\n", "\n");
    let section = text
        .split_once("\n## Check a folder of files\n")
        .expect("the guide has the section")
        .1;
    section
        .split_once(&format!("\n```{language}\n"))
        .expect("the section has a script in the language")
        .1
        .split_once("```\n")
        .expect("the block of the script ends")
        .0
        .to_owned()
}

/// Runs `shell` in `directory` with the `seizurecheck` of this build on the PATH.
fn run(shell: &str, arguments: &[&str], directory: &Path) -> Output {
    let program = Path::new(env!("CARGO_BIN_EXE_seizurecheck"))
        .parent()
        .expect("the program is in a directory");
    let path = env::var_os("PATH").unwrap_or_default();
    let path = env::join_paths(std::iter::once(program.to_owned()).chain(env::split_paths(&path)))
        .expect("the directories make a PATH");
    Command::new(shell)
        .args(arguments)
        .env("PATH", path)
        .current_dir(directory)
        .output()
        .expect("the shell starts")
}

/// A video that passes. The names of the videos hold a space, which a script must quote.
fn write_passing_video(directory: &Path) {
    let grey = Picture::filled(64, 36, GREY);
    write_apng(
        &directory.join("a pass.gif"),
        20,
        [grey.clone(), grey].iter(),
    );
}

/// Runs the script of the guide in `language` as `arguments` of `shell` on a folder with one video
/// for each list, then on a folder whose only video passes, then on one without a video.
fn check_the_script(name: &str, language: &str, shell: &str, arguments: &[&str]) {
    let directory = scratch(name);
    let file = arguments.last().expect("the script is the last argument");
    fs::write(directory.join(file), script(language)).expect("the script is written");

    write_passing_video(&directory);
    let flashing = alternating(
        &Picture::filled(64, 36, BLACK),
        &Picture::filled(64, 36, WHITE),
        20,
    );
    write_apng(&directory.join("a fail.MOV"), 20, flashing.iter());
    fs::copy(
        fixture("damaged-truncated-in-last-frame.mp4"),
        directory.join("cut short.mp4"),
    )
    .expect("the damaged video is copied");
    // Reports of an earlier check, which must not look like reports of this one.
    for stale in ["cut short.mp4.json", "cut short.mp4.html"] {
        fs::write(directory.join(stale), "stale").expect("the old report is written");
    }
    // The JSON report of this video has nowhere to go, so its run cannot finish.
    fs::copy(
        directory.join("a pass.gif"),
        directory.join("no report.gif"),
    )
    .expect("the video is copied");
    fs::create_dir_all(directory.join("no report.gif.json/a file is in the way"))
        .expect("the directory is made");

    let output = run(shell, arguments, &directory);

    let listed = stdout(&output).replace("\r\n", "\n").replace("./", "");
    assert_eq!(
        listed,
        "Passes:\n  a pass.gif\nFails:\n  a fail.MOV\n\
         Refused, needs another copy or export:\n  cut short.mp4\n\
         Not finished, check again:\n  no report.gif\n",
        "{}",
        stderr(&output)
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("cut short.mp4"),
        "the reason is printed: {}",
        stderr(&output)
    );
    for video in ["a pass.gif", "a fail.MOV"] {
        let report = json_file(&directory.join(format!("{video}.json")));
        assert_eq!(report["rule_sets"].as_array().map(Vec::len), Some(6));
        assert!(directory.join(format!("{video}.html")).is_file());
    }
    assert!(!directory.join("cut short.mp4.json").exists());
    assert!(!directory.join("cut short.mp4.html").exists());

    let passing = directory.join("only a pass");
    let empty = directory.join("no video");
    for folder in [&passing, &empty] {
        fs::create_dir(folder).expect("the folder is made");
        fs::copy(directory.join(file), folder.join(file)).expect("the script is copied");
    }
    write_passing_video(&passing);
    let output = run(shell, arguments, &passing);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let output = run(shell, arguments, &empty);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
}

#[cfg(unix)]
#[test]
fn the_shell_script_sorts_a_folder_by_exit_code() {
    check_the_script(
        "the_shell_script_sorts_a_folder_by_exit_code",
        "sh",
        "sh",
        &["check-folder.sh"],
    );
}

/// Windows PowerShell, which comes with Windows, and with the command the guide gives.
#[cfg(windows)]
#[test]
fn the_powershell_script_sorts_a_folder_by_exit_code() {
    check_the_script(
        "the_powershell_script_sorts_a_folder_by_exit_code",
        "powershell",
        "powershell",
        &["-ExecutionPolicy", "Bypass", "-File", "check-folder.ps1"],
    );
}
