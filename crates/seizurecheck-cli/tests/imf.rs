//! Runs the built `seizurecheck` binary on JPEG 2000 in MXF, as an IMF package holds its video, from
//! the file to the verdict. In both files the whole picture changes between two levels in each of 8
//! frames at 24 frames a second, seven transitions within 0.3 s, so every rule set fails the file at
//! the seventh, in the last frame.

mod support;

use support::{fixture, json, seizurecheck, stderr};

/// Checks the colours of a file that flashes, and that every rule set fails it at the last frame.
///
/// The estimate for 4320 by 2160 pixels is 10.1 GB, for a video of any length, and these 8 frames
/// take 2.4 GB. The limit lets the file start on a machine with less memory than the estimate.
fn assert_fails(name: &str, matrix: &str, transfer: &str) {
    let output = seizurecheck([
        fixture(name).as_os_str(),
        "--memory-mb".as_ref(),
        "11000".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{name}: {}", stderr(&output));
    let report = json(&output);
    let video = &report["video"];
    assert_eq!(video["codec"], "jpeg2000", "{name}");
    assert_eq!(video["container"], "mxf", "{name}");
    assert_eq!(video["frames"], 8, "{name}");
    assert_eq!(video["colour"]["matrix"], matrix, "{name}");
    assert_eq!(video["colour"]["transfer"], transfer, "{name}");
    assert_eq!(video["colour"]["range"], "limited", "{name}");
    let rule_sets = report["rule_sets"].as_array().expect("the rule sets");
    assert_eq!(rule_sets.len(), 6, "{name}");
    for rule_set in rule_sets {
        let id = &rule_set["id"];
        assert_eq!(rule_set["verdict"], "fail", "{name} {id}");
        let flash = rule_set["failures"]
            .as_array()
            .expect("the failures")
            .iter()
            .find(|failure| failure["kind"] == "luminance_flash")
            .unwrap_or_else(|| panic!("{name} {id} has no luminance flash"));
        assert_eq!(flash["start"]["frame"], 7, "{name} {id}");
    }
}

#[test]
fn a_1080_line_track_that_flashes_fails_every_rule_set() {
    assert_fails("jpeg2000-1080-422-10-flash.mxf", "bt709", "bt709");
}

#[test]
fn a_2160_line_pq_track_that_flashes_fails_every_rule_set() {
    // Between 32 and 92 cd/m2. FFmpeg alone reads the samples as R'G'B', whose colours pass.
    assert_fails(
        "jpeg2000-2160-444-12-flash-bt2020-pq.mxf",
        "bt2020nc",
        "smpte2084",
    );
}
