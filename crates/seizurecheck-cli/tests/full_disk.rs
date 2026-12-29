//! Runs the built `seizurecheck` binary on a disk that has no room for the pictures of the HTML
//! report beside the reports, or for the summary beside the HTML report, and checks that the run
//! gives what it gives on a disk with room.
//! Why: `docs/adr/0605-the-pictures-of-the-report-leave-a-full-disk.md` and
//! `docs/adr/0606-the-report-nobody-asked-for-leaves-the-summary-its-room.md`.
//!
//! `SEIZURECHECK_SMALL_DISK` names a folder that is a small file system of its own. `ci/run` sets
//! it. Elsewhere, as on macOS and Windows, nothing here runs; the unit tests of the command cover
//! the pictures alone there, with a file that takes a limited number of bytes.

mod support;

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};

use support::{Picture, labelled_values, scratch, stderr, stdout, write_apng};

/// The bytes one block of the small disk holds.
const BLOCK: usize = 1 << 12;

/// The folder of the small disk, for one test at a time, or `None` where there is none.
fn small_disk() -> Option<(PathBuf, MutexGuard<'static, ()>)> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let disk = std::env::var_os("SEIZURECHECK_SMALL_DISK").map(PathBuf::from)?;
    let turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    Some((disk, turn))
}

/// Two reports and what a full disk may not change in them.
struct Reports {
    html: Vec<u8>,
    json: Vec<u8>,
}

/// A picture of `level` with noise on every sample, which no PNG file makes small.
fn noise(level: u8, seed: u64) -> Picture {
    let mut state = seed;
    let mut picture = Picture::filled(240, 136, [level; 3]);
    for sample in &mut picture.rgb {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *sample = level + u8::try_from(state % 40).expect("below 40");
    }
    picture
}

/// Six bursts of flashing at 20 frames per second, 1 s each, with 3 s of a dark picture before
/// each. Each is a failure with a first and a last frame, so the report holds 12 pictures.
fn video(directory: &Path) -> PathBuf {
    let path = directory.join("noise.apng");
    let dark = noise(0, 1);
    let bright = noise(215, 2);
    let mut frames = Vec::new();
    for _ in 0..6 {
        frames.extend(std::iter::repeat_n(&dark, 60));
        frames.extend([&dark, &bright].repeat(10));
    }
    write_apng(&path, 20, frames.into_iter());
    path
}

/// A run in `folder` whose folder for temporary files takes nothing.
fn run(folder: &Path, video: &Path, arguments: &[&str]) -> Output {
    run_to(Stdio::piped(), folder, video, arguments)
}

/// The same with its standard output going to `summary`.
fn run_to(summary: impl Into<Stdio>, folder: &Path, video: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_seizurecheck"))
        .current_dir(folder)
        .env("TMPDIR", folder.join("no such folder"))
        .args(["--rule-set", "itu-r-bt1702-3", "--threads", "4"])
        .args(arguments)
        .arg(video)
        .stdout(summary)
        .output()
        .expect("the program starts")
}

/// Fills the disk of `folder` with a file until about `room` bytes are left.
fn leave_room(folder: &Path, room: usize) {
    let mut ballast = fs::File::create(folder.join("ballast")).expect("a file on the small disk");
    let block = vec![1; BLOCK];
    let mut filled = 0;
    while ballast.write_all(&block).is_ok() {
        filled += block.len();
    }
    let keep = filled.checked_sub(room).expect("the disk is larger");
    ballast.set_len(keep as u64).expect("the ballast shrinks");
}

/// The names in `folder` but for the ballast, in order.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("the folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .into_string()
                .expect("a name")
        })
        .filter(|name| name != "ballast")
        .collect();
    names.sort_unstable();
    names
}

/// The three cases of issue 998, one after the other, as they share the disk.
#[test]
fn a_full_disk_costs_neither_the_verdict_nor_a_report_that_fits() {
    let Some((disk, _turn)) = small_disk() else {
        return;
    };
    let directory = scratch("a_full_disk_costs_neither_the_verdict_nor_a_report_that_fits");
    let video = video(&directory);
    let asked: &[&str] = &["--html", "r.html", "--json", "r.json"];
    let unasked: &[&str] = &["--json", "r.json"];
    let output = run(&directory, &video, asked);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let read = |folder: &Path, name: &str| fs::read(folder.join(name)).expect("a report");
    let expected = Reports {
        html: read(&directory, "r.html"),
        json: read(&directory, "r.json"),
    };
    // Four threads count the marked pixels while the report is written.
    assert!(
        String::from_utf8_lossy(&expected.html).contains("in white: "),
        "no marked picture"
    );
    let (html, json) = (expected.html.len(), expected.json.len());
    // Rounding up to whole blocks takes a little more than the bytes of the reports.
    let both = html + json + (64 << 10);

    let case = |name: &str, room: usize, arguments: &[&str]| {
        let folder = tempfile::tempdir_in(&disk).expect("a folder on the small disk");
        leave_room(folder.path(), room);
        let output = run(folder.path(), &video, arguments);
        assert_eq!(output.status.code(), Some(1), "{name}: {}", stderr(&output));
        assert_eq!(stderr(&output), "", "{name}");
        assert!(
            read(folder.path(), "r.json") == expected.json,
            "{name}: the JSON report"
        );
        (folder, output)
    };

    let (folder, _) = case("asked", both + html / 5, asked);
    assert!(
        read(folder.path(), "r.html") == expected.html,
        "the HTML report"
    );
    assert_eq!(names(folder.path()), ["r.html", "r.json"]);
    drop(folder);

    let (folder, output) = case("unasked", both + html / 5, unasked);
    let name = "noise.apng.seizurecheck.html";
    assert_eq!(labelled_values(&stdout(&output), "Report"), [name]);
    assert!(
        read(folder.path(), name) == expected.html,
        "the HTML report"
    );
    assert_eq!(names(folder.path()), [name, "r.json"]);
    drop(folder);

    let (folder, output) = case("unasked-without-room", json + html / 3, unasked);
    let report = labelled_values(&stdout(&output), "Report").concat();
    assert!(
        report.starts_with("not written, as no directory took it"),
        "{report}"
    );
    assert_eq!(names(folder.path()), ["r.json"]);
}

/// The summary goes to a file, new or with a log in it, in which it fits not at all, in part or but
/// for its end. What is already written stays, and the rest follows it.
#[test]
fn a_report_nobody_asked_for_leaves_the_summary_its_room() {
    let Some((disk, _turn)) = small_disk() else {
        return;
    };
    let directory = scratch("a_report_nobody_asked_for_leaves_the_summary_its_room");
    let video = video(&directory);
    let output = run(&directory, &video, &[]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let with_report = stdout(&output);
    let html = fs::metadata(directory.join("noise.apng.seizurecheck.html")).expect("a report");
    let html = usize::try_from(html.len()).expect("a small report");
    let without_report = stdout(&run(&directory, &video, &["--no-html"]));
    // All of the summary but its value labelled "Report".
    let around = |summary: &str| {
        let (before, after) = summary.split_once("\nReport ").expect("the report");
        let (_, help) = after.split_once("\nHelp ").expect("the help");
        (before.to_owned(), help.to_owned())
    };
    let removed = "removed again, as its disk has no room for it and this summary";

    // `fitting` bytes of the summary fit after the log, whose block has the last room.
    let case = |fitting: usize, append: bool, arguments: &[&str]| {
        let folder = tempfile::tempdir_in(&disk).expect("a folder on the small disk");
        let path = folder.path().join("out.txt");
        let mut out = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .append(append)
            .open(&path)
            .expect("a file on the small disk");
        let log = match fitting {
            0 => String::new(),
            _ => "x".repeat(BLOCK - fitting - 1) + "\n",
        };
        out.write_all(log.as_bytes()).expect("the log");
        leave_room(folder.path(), html.next_multiple_of(BLOCK));
        let output = run_to(out, folder.path(), &video, arguments);
        let held = fs::read_to_string(&path).expect("the summary");
        assert_eq!(names(folder.path()), ["out.txt"], "{}", stderr(&output));
        let summary = held.strip_prefix(&log).expect("the log stays").to_owned();
        (output, summary)
    };

    for (fitting, append) in [(0, false), (100, false), (100, true)] {
        let name = format!("{fitting} bytes fit, append {append}");
        let (output, summary) = case(fitting, append, &[]);
        assert_eq!(output.status.code(), Some(1), "{name}: {}", stderr(&output));
        assert_eq!(stderr(&output), "", "{name}");
        let report = labelled_values(&summary, "Report");
        assert_eq!(report.len(), 1, "{name}: {summary}");
        assert!(report[0].starts_with(removed), "{name}: {}", report[0]);
        assert_eq!(around(&summary), around(&without_report), "{name}");
    }

    // The path of the report is already in the file, so a line after the summary takes it back.
    for append in [false, true] {
        let (output, summary) = case(with_report.len() - 10, append, &[]);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        let after = summary.strip_prefix(&with_report).expect("the summary");
        let report = labelled_values(after, "Report");
        assert_eq!(report.len(), 1, "{after}");
        assert!(report[0].starts_with(removed), "{}", report[0]);
        assert_eq!(
            stderr(&output),
            "seizurecheck: warning: noise.apng.seizurecheck.html: the HTML report was removed \
             again, as its disk has no room for it and the summary.\n"
        );
    }

    // A report that was asked for does not go to make room.
    let (output, _) = case(0, false, &["--html", "r.html"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("cannot write to standard output"),
        "{}",
        stderr(&output)
    );
}
