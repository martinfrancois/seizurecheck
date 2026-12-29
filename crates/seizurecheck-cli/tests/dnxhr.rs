//! Runs the built `seizurecheck` binary on `DNxHR` files, from the file to the verdict. In both the
//! whole picture changes between two levels at frames 2, 6, 10, 14, 18, 22 and 26 at 25 frames
//! a second, seven transitions in 0.96 s, so every rule set fails it at the seventh.

mod support;

use support::{fixture, json, seizurecheck, seizurecheck_as_given, stderr};

#[test]
fn a_dnxhr_file_that_flashes_fails_every_rule_set_at_the_seventh_transition() {
    for (name, transfer, container) in [
        ("dnxhr-lb-flash.mxf", "bt709", "mxf"),
        // Between 32 and 92 cd/m2. The curve of BT.709 would read the same levels as 22 and 38
        // cd/m2 on a display of 200 cd/m2, less than a flash, so this verdict rests on the PQ tag.
        (
            "dnxhr-hqx-flash-bt2020-pq.mov",
            "smpte2084",
            "mov,mp4,m4a,3gp,3g2,mj2",
        ),
    ] {
        let output = seizurecheck([fixture(name).as_os_str(), "--json".as_ref(), "-".as_ref()]);
        assert_eq!(output.status.code(), Some(1), "{name}: {}", stderr(&output));
        let report = json(&output);
        let video = &report["video"];
        assert_eq!(video["codec"], "dnxhd", "{name}");
        assert_eq!(video["container"], container, "{name}");
        assert_eq!(video["frames"], 30, "{name}");
        assert_eq!(video["colour"]["transfer"], transfer, "{name}");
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
            assert_eq!(flash["start"]["frame"], 26, "{name} {id}");
        }
    }
}

/// The failure is frame 26 alone, so it ends there. Its count holds until frame 27 is shown. A cut
/// at the wrong one of the two leaves the failing frame in. ADR 0631.
#[test]
fn a_count_goes_to_the_frame_after_the_last_failing_one() {
    let output = seizurecheck([
        fixture("dnxhr-lb-flash.mxf").as_os_str(),
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    let rule_set = &report["rule_sets"][0];
    let failure = &rule_set["failures"][0];
    assert_eq!(failure["start"]["frame"], 26, "{failure}");
    assert_eq!(failure["end"]["frame"], 26, "{failure}");
    let over_the_limit = rule_set["transition_counts"]
        .as_array()
        .expect("the counts")
        .iter()
        .find(|stretch| stretch["start"]["frame"] == 26)
        .expect("a count at the failing frame");
    assert_eq!(over_the_limit["until"]["frame"], 27, "{over_the_limit}");
    assert_eq!(over_the_limit.get("end"), None);
}

/// A range that ends with the failing frame says nothing about the frame after it, so the count
/// stops at the end of the range, inside the failing frame.
#[test]
fn a_count_that_goes_on_at_the_end_of_a_range_stops_at_that_end() {
    let output = seizurecheck([
        fixture("dnxhr-lb-flash.mxf").as_os_str(),
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--to".as_ref(),
        "26f".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    let rule_set = &report["rule_sets"][0];
    assert_eq!(rule_set["failures"][0]["end"]["frame"], 26, "{rule_set}");
    let counts = rule_set["transition_counts"].as_array().expect("a list");
    let last = counts.last().expect("a count at the failing frame");
    assert_eq!(last["start"]["frame"], 26, "{last}");
    assert_eq!(last["until"], report["time_range"]["to"]);
    assert_eq!(last["until"]["frame"], 26, "{last}");
}

/// `FFmpeg` logs an error for the first picture of this file while it opens it, once in a process,
/// so the test runs the command and not the library.
#[test]
fn a_dnxhr_file_with_rgb_is_not_called_damaged() {
    for threads in ["1", "4"] {
        let output = seizurecheck_as_given([
            "--threads".as_ref(),
            threads.as_ref(),
            fixture("dnxhr-444-rgb.mov").as_os_str(),
        ]);
        let message = stderr(&output);
        assert_eq!(output.status.code(), Some(2), "{threads}: {message}");
        assert!(message.contains("4:4:4 chroma"), "{threads}: {message}");
        assert!(!message.contains("damaged"), "{threads}: {message}");
    }
}
