//! Runs the built `seizurecheck` binary on a disk that has no room for the pictures of the HTML
//! report beside the reports, and checks that the run gives what it gives on a disk with room.
//! Why: `docs/adr/0605-the-pictures-of-the-report-leave-a-full-disk.md`.
//!
//! `SEIZURECHECK_SMALL_DISK` names a folder that is a small file system of its own. `ci/run` sets
//! it. Elsewhere, as on macOS and Windows, nothing here runs; the unit tests of the command cover
//! the pictures alone there, with a file that takes a limited number of bytes.

mod support;

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use support::{Picture, labelled_values, scratch, stderr, stdout, write_apng};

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
    Command::new(env!("CARGO_BIN_EXE_seizurecheck"))
        .current_dir(folder)
        .env("TMPDIR", folder.join("no such folder"))
        .args(["--rule-set", "itu-r-bt1702", "--threads", "4"])
        .args(arguments)
        .arg(video)
        .output()
        .expect("the program starts")
}

/// Fills the disk of `folder` with a file until about `room` bytes are left.
fn leave_room(folder: &Path, room: usize) {
    let mut ballast = fs::File::create(folder.join("ballast")).expect("a file on the small disk");
    let block = vec![1; 1 << 12];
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
    let Some(disk) = std::env::var_os("SEIZURECHECK_SMALL_DISK").map(PathBuf::from) else {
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
