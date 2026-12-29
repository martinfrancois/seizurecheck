//! Runs the built `seizurecheck` binary and checks the JSON and HTML reports it writes.

#[path = "../../seizurecheck-report/tests/schema_check/mod.rs"]
mod schema_check;
mod support;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use base64::Engine as _;
use serde_json::Value;
use sha3::{Digest as _, Sha3_256};

use support::{
    Apng, BLACK, ColourChunks, GAMMA_OF_2_2, GREY, Picture, WHITE, alternating, assert_refused,
    chunks, fixture, interpretation_ids, json, json_file, labelled_values, row_of, rows_of,
    rule_set, rule_set_ids, scratch, seizurecheck, seizurecheck_in, stderr, stdout, write_apng,
    write_ycbcr_greys,
};

/// Where the summary of a test build points for what a pass does not cover.
const WHAT_A_PASS_DOES_NOT_COVER: &str =
    "https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md";

fn shared_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| scratch("reports-shared"))
}

/// The whole frame of 64 by 36 pixels switches between black and white on every frame at 20
/// frames per second. Shared across read-only tests.
fn flashing_video() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let path = shared_dir().join("flashing.apng");
        let frames = alternating(
            &Picture::filled(64, 36, BLACK),
            &Picture::filled(64, 36, WHITE),
            20,
        );
        write_apng(&path, 20, frames.iter());
        path
    })
}

#[test]
fn a_passing_video_reports_counts_rising_to_the_limit_then_falling() {
    let directory = scratch("passing_counts_rise_and_fall");
    let video = directory.join("six-transitions.apng");
    let mut animation = Apng::create_playing(&video, 64, 36, 60, 30, 1);
    for frame in 0..60 {
        let colour = if (frame.min(18) / 3) % 2 == 0 {
            BLACK
        } else {
            WHITE
        };
        animation.push(&Picture::filled(64, 36, colour));
    }
    animation.finish();
    let output = seizurecheck([
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--to".as_ref(),
        "2".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        video.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&output);
    let itu = rule_set(&report, "itu-r-bt1702-3");
    let counts = itu["transition_counts"]
        .as_array()
        .expect("count stretches");
    assert_eq!(
        counts
            .iter()
            .map(|stretch| stretch["count"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [1, 2, 3, 4, 5, 6, 5, 4, 3, 2, 1]
    );
    assert_eq!(itu["transition_counts_scope"], "whole_video");
    assert!(counts.iter().all(|stretch| stretch["lower_bound"] == false));
    let starts: Vec<_> = counts
        .iter()
        .map(|stretch| stretch["start"]["seconds"].as_f64().unwrap())
        .collect();
    let ends: Vec<_> = counts
        .iter()
        .map(|stretch| stretch["until"]["seconds"].as_f64().unwrap())
        .collect();
    assert_eq!(
        starts,
        [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 1.1, 1.2, 1.3, 1.4, 1.5]
    );
    assert_eq!(
        ends,
        [0.2, 0.3, 0.4, 0.5, 0.6, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6]
    );

    let clipped = json(&seizurecheck([
        "--from".as_ref(),
        "0.3".as_ref(),
        "--to".as_ref(),
        "0.6".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        video.as_os_str(),
    ]));
    let counts = rule_set(&clipped, "itu-r-bt1702-3")["transition_counts"]
        .as_array()
        .expect("clipped counts");
    assert_eq!(
        counts
            .iter()
            .map(|stretch| stretch["count"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [3, 4, 5, 6]
    );
    assert_eq!(counts[0]["start"]["seconds"], 0.3);
    assert_eq!(counts.last().unwrap()["until"]["numerator"], 18);
    assert_eq!(counts.last().unwrap()["until"]["denominator"], 30);
    let fractional = seizurecheck([
        "--from".as_ref(),
        "0.3".as_ref(),
        "--to".as_ref(),
        "0.61".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        video.as_os_str(),
    ]);
    // NHK scene changes fail; the ITU-R result remains a pass.
    assert_eq!(fractional.status.code(), Some(1), "{}", stderr(&fractional));
    let fractional = json(&fractional);
    assert_eq!(rule_set(&fractional, "itu-r-bt1702-3")["verdict"], "pass");
    let counts = rule_set(&fractional, "itu-r-bt1702-3")["transition_counts"]
        .as_array()
        .unwrap();
    assert_eq!(counts.last().unwrap()["until"]["seconds"], 0.61);
}

#[test]
fn isolated_pixel_transitions_do_not_make_an_area_qualified_count() {
    let directory = scratch("isolated_pixel_counts");
    let video = directory.join("one-pixel.apng");
    let dark = Picture::filled(64, 36, BLACK);
    let light = dark.clone().with_rectangle((20, 10, 1, 1), WHITE);
    let frames = alternating(&dark, &light, 20);
    write_apng(&video, 20, frames.iter());
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&output);
    for entry in report["rule_sets"].as_array().expect("rule sets") {
        assert_eq!(
            entry["transition_counts"],
            serde_json::json!([]),
            "{}",
            entry["id"]
        );
    }
}

fn schema_errors(report: &Value) -> Vec<String> {
    let schema: Value =
        serde_json::from_str(&seizurecheck_report::json_schema()).expect("the schema is JSON");
    let mut errors = Vec::new();
    schema_check::check(&schema, &schema, report, "", &mut errors);
    errors
}

#[test]
fn json_to_standard_output_replaces_the_summary() {
    let video = flashing_video();

    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let report = json(&output);
    assert_eq!(report["schema_version"], "5.0");
    assert_eq!(schema_errors(&report), Vec::<String>::new());
    assert_eq!(report["video"]["width"], 64);
    assert_eq!(report["video"]["height"], 36);
    assert_eq!(
        report["not_covered"],
        serde_json::json!([{
            "id": "moving-flashes",
            "text": "some flashes on an object that moves across the picture"
        }])
    );
    assert_eq!(
        report["what_a_pass_does_not_cover"],
        "docs/what-a-pass-does-not-cover.md"
    );
    let pattern_rules: Vec<&serde_json::Value> = report["rule_sets"]
        .as_array()
        .expect("a list of rule sets")
        .iter()
        .map(|entry| &entry["pattern_rule"])
        .collect();
    // WCAG, the Trace proposal, ISO, ITU-R, Ofcom and NHK/JBA, in the order of RULE_SETS.
    assert_eq!(pattern_rules, [false, false, true, true, true, true]);
    // Each rule set carries the short name the summary gives it.
    let short_names: Vec<&serde_json::Value> = report["rule_sets"]
        .as_array()
        .expect("a list of rule sets")
        .iter()
        .map(|entry| &entry["short_name"])
        .collect();
    assert_eq!(
        short_names,
        [
            "WCAG 2.2 SC 2.3.1",
            "Trace 2024 proposal",
            "ISO 9241-391:2016",
            "ITU-R BT.1702-3",
            "Ofcom 2017",
            "NHK/JBA 2020"
        ]
    );
    // The reports keep the edition the summary leaves out.
    assert_eq!(report["rule_sets"][4]["edition"], "issue of 18 July 2017");
}

/// An example report of the report crate. The README names the HTML one.
fn example_report(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../seizurecheck-report/tests/data")
        .join(name)
}

/// The sentences of an HTML report that say what seizurecheck does not check, up to the link to the
/// page of what a pass does not cover, whose Git reference depends on the build.
fn not_checked_sentences(html: &str) -> &str {
    let start = html
        .find("<p class=\"not-covered\">")
        .expect("a paragraph on what a pass does not cover");
    let end = start
        + html[start..]
            .find(" The page <a ")
            .expect("a link to the page");
    &html[start..end]
}

/// The example reports are written from fixtures of the report crate, not by the command, so they
/// can drift from what the command says it does not check.
#[test]
fn the_example_reports_name_what_the_command_does_not_check_in_a_video_without_fields() {
    let directory = scratch("the_example_reports_name_what_the_command_does_not_check");
    let video = flashing_video();
    let json_path = directory.join("report.json");
    let html_path = directory.join("report.html");

    let output = seizurecheck([
        "--json".as_ref(),
        json_path.as_os_str(),
        "--html".as_ref(),
        html_path.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        json_file(&example_report("example-report.json"))["not_covered"],
        json_file(&json_path)["not_covered"]
    );
    let html = fs::read_to_string(&html_path).expect("the HTML report exists");
    let example = fs::read_to_string(example_report("example-report.html"))
        .expect("the example HTML report exists");
    assert_eq!(
        not_checked_sentences(&example),
        not_checked_sentences(&html)
    );
}

#[test]
fn an_interlaced_file_names_flashes_between_its_fields_as_not_checked() {
    // A raw MPEG-2 file has no source time for the field model, so only the frames
    // are measured.
    let video = fixture("mpeg2-field-pictures-top-first.m2v");
    let report = json(&seizurecheck([
        "--rule-set".as_ref(),
        "ofcom-2017".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        video.as_os_str(),
    ]));
    assert_eq!(
        support::not_checked(&report),
        ["moving-flashes", "flashes-between-fields"]
    );
    assert_eq!(
        report["what_a_pass_does_not_cover"],
        "docs/what-a-pass-does-not-cover.md"
    );

    let summary = stdout(&seizurecheck([
        "--no-html".as_ref(),
        "--rule-set".as_ref(),
        "ofcom-2017".as_ref(),
        video.as_os_str(),
    ]));
    assert_eq!(
        labelled_values(&summary, "Not checked"),
        [format!(
            "some flashes on an object that moves across the picture or flashes between the two fields \
             of an interlaced frame; a pass says nothing about them {WHAT_A_PASS_DOES_NOT_COVER}"
        )],
        "{summary}"
    );
}

#[test]
fn the_reports_identify_the_file_by_name_size_and_sha3_256() {
    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("h264-420-8-bt709.mp4").as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let input = &json(&output)["input"];
    assert_eq!(input["name"], "h264-420-8-bt709.mp4");
    assert_eq!(input["size_bytes"], 3695);
    assert_eq!(
        input["sha3_256"],
        "ce4661e160b913cba3597035371e7276bb0cd64acd73cdd8acd4ef6958192c85"
    );
    assert_eq!(
        json(&output)["video"]["colour"],
        serde_json::json!({
            "primaries": "bt709",
            "transfer": "bt709",
            "matrix": "bt709",
            "range": "limited",
        })
    );
}

/// A broadcast delivery's QC record states the format and the frame count, so the reports give
/// them for the file they checked: here 25 frames of MPEG-2 4:2:2 in MXF at 25 frames per
/// second, top field first, as `generate.sh` writes `mpeg2-field-patch-tff.mxf`.
#[test]
fn the_reports_state_the_frame_count_and_format_of_an_interlaced_mxf_file() {
    let directory = scratch("the_reports_state_the_frame_count_and_format_of_an_interlaced_mxf");
    let json_path = directory.join("report.json");
    let html_path = directory.join("report.html");

    let output = seizurecheck([
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--json".as_ref(),
        json_path.as_os_str(),
        "--html".as_ref(),
        html_path.as_os_str(),
        fixture("mpeg2-field-patch-tff.mxf").as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json_file(&json_path);
    assert_eq!(schema_errors(&report), Vec::<String>::new());
    let video = &report["video"];
    assert_eq!(video["frames"], 25);
    assert_eq!(
        video["frame_rate"],
        serde_json::json!({"frames_per_second": 25, "numerator": 25, "denominator": 1})
    );
    assert_eq!(video["scan"], "top_field_first");
    assert_eq!(video["codec"], "mpeg2video");
    assert_eq!(video["container"], "mxf");
    assert_eq!(video["stream"], 0);
    // The stored pictures the fields were measured from are the same 25 pictures.
    let source = &report["presentation"]["source_video"];
    assert_eq!(source["frames"], 25);
    assert_eq!(source["scan"], "top_field_first");
    assert_eq!(
        labelled_values(&stdout(&output), "Video"),
        [
            "25 frames over 0:01.00, 100×64, 25 fps, top field first, mpeg2video in mxf, \
             timecode 00:00:00:00 in the container"
        ]
    );
    let html = fs::read_to_string(&html_path).expect("the HTML report exists");
    assert!(
        html.contains("100 x 64 pixels, 25 frames, 0:01.00 long"),
        "{html}"
    );
    assert!(
        html.contains(
            "mpeg2video in mxf, video stream 0; 25 frames per second, top field first; timecode \
             00:00:00:00 in the container"
        ),
        "{html}"
    );
}

/// A file whose frames leave the grid of every rate it states has no frame rate to give, and the
/// reports say so rather than give the average FFmpeg states.
#[test]
fn the_reports_give_no_frame_rate_for_frames_off_the_grid_of_every_stated_rate() {
    let output = seizurecheck([
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        fixture("h264-vfr.mkv").as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let video = &json(&output)["video"];
    assert_eq!(video["frames"], 5);
    assert_eq!(video["frame_rate"], Value::Null);
    assert_eq!(video["scan"], "progressive");
    assert_eq!(video["codec"], "h264");
    assert_eq!(video["container"], "matroska,webm");

    let summary = stdout(&seizurecheck([
        "--no-html".as_ref(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        fixture("h264-vfr.mkv").as_os_str(),
    ]));
    assert_eq!(
        labelled_values(&summary, "Video"),
        ["5 frames over 0:00.44, 16×8, no constant frame rate, progressive, h264 in matroska,webm"]
    );
}

/// Without a frame rate no time has a frame number or a timecode, those of a failure included.
#[test]
fn no_time_has_a_frame_or_a_timecode_without_a_constant_frame_rate() {
    fn times<'a>(value: &'a Value, found: &mut Vec<&'a Value>) {
        match value {
            Value::Object(fields) => {
                if fields.contains_key("frame") && fields.contains_key("timecode") {
                    found.push(value);
                }
                fields.values().for_each(|field| times(field, found));
            }
            Value::Array(entries) => entries.iter().for_each(|entry| times(entry, found)),
            _ => {}
        }
    }
    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("vfr-seventh-transition-999-ms-after-the-first.mkv").as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    assert_eq!(report["video"]["frame_rate"], Value::Null);
    let failure = &rule_set(&report, "itu-r-bt1702-3")["failures"][0];
    let mut found = Vec::new();
    times(failure, &mut found);
    assert!(found.contains(&&failure["start"]), "{failure}");
    times(&report, &mut found);
    for time in found {
        assert_eq!(time["frame"], Value::Null, "{time}");
        assert_eq!(time["timecode"], Value::Null, "{time}");
    }
}

/// A rate that is not a whole number reads to two decimals in the summary and in full in the
/// JSON report: 30,000/1,001 frames per second in MP4, whose time base holds it exactly.
#[test]
fn the_reports_give_a_fractional_frame_rate_exactly() {
    let output = seizurecheck([
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        fixture("h264-ntsc.mp4").as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let video = &json(&output)["video"];
    assert_eq!(video["frames"], 9);
    assert_eq!(video["frame_rate"]["numerator"], 30_000);
    assert_eq!(video["frame_rate"]["denominator"], 1001);
}

/// FFmpeg gives an MPEG-1 elementary stream at 25 frames per second an `r_frame_rate` of 50, on
/// whose grid every step spans two slots. The rate the file states, 25, is the one its frames
/// follow.
#[test]
fn the_reports_give_the_stated_rate_where_frames_skip_every_other_slot_of_ffmpeg_s_rate() {
    let output = seizurecheck([
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        fixture("accepted-zeros-for-the-last-picture.m1v").as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let video = &json(&output)["video"];
    assert_eq!(
        video["frame_rate"],
        serde_json::json!({"frames_per_second": 25, "numerator": 25, "denominator": 1})
    );
    assert_eq!(video["codec"], "mpeg1video");
}

/// A frame lost from a constant rate leaves a slot of its grid empty, and the frames still sit
/// on that grid, so the rate holds.
#[test]
fn a_frame_missing_from_a_constant_rate_keeps_the_frame_rate() {
    let output = seizurecheck([
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        fixture("h264-missing-frame.mkv").as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let video = &json(&output)["video"];
    assert_eq!(video["frames"], 8);
    assert_eq!(
        video["frame_rate"],
        serde_json::json!({"frames_per_second": 25, "numerator": 25, "denominator": 1})
    );
    assert_eq!(video["empty_frame_slots"]["count"], 1);
}

fn assert_h264_beside_a_made_up_set_gets_a_verdict_on_its_own_colours(file: &str, stated: bool) {
    // FFmpeg's MXF reader makes up a sequence parameter set that states the full range and
    // BT.709 for these streams, and the copies of the ffmpeg program carry it on. The stream's
    // own sets replace it before the first slice. Why:
    // `docs/adr/0340-a-sequence-parameter-set-ffmpeg-made-up-counts-only-once-a-slice-uses-it.md`.
    let bt709 = serde_json::json!({
        "primaries": "bt709",
        "transfer": "bt709",
        "matrix": "bt709",
        "range": "limited",
    });
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), fixture(file).as_os_str()]);

    assert_eq!(output.status.code(), Some(0), "{file}: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(report["video"]["colour"], bt709, "{file}");
    assert_eq!(
        rule_set_ids(&report),
        [
            "wcag-2-2-sc-2-3-1",
            "trace-2024",
            "iso-9241-391-2016",
            "itu-r-bt1702-3",
            "ofcom-2017",
            "nhk-jba-2020"
        ],
        "{file}"
    );
    // What the report says the file leaves out: nothing, or all four.
    let left_out: &[&str] = if stated {
        &[]
    } else {
        &[
            "The file does not state its colour primaries, transfer function, matrix and \
           range, so seizurecheck took them from its rule for files without colour tags.",
        ]
    };
    for entry in report["rule_sets"].as_array().expect("a list") {
        assert_eq!(entry["verdict"], "pass", "{file}: {}", entry["id"]);
        assert_eq!(
            titles_of(entry, "colour-without-a-tag"),
            left_out,
            "{file}: {}",
            entry["id"]
        );
        assert!(
            titles_of(entry, "avc-intra-without-parameter-sets").is_empty(),
            "{file}: {}",
            entry["id"]
        );
    }
}

#[test]
fn h264_long_gop_mxf_beside_a_made_up_set_gets_a_verdict_on_its_own_colours() {
    assert_h264_beside_a_made_up_set_gets_a_verdict_on_its_own_colours("h264-long-gop.mxf", true);
}

#[test]
fn h264_long_gop_copied_mp4_beside_a_made_up_set_gets_a_verdict_on_its_own_colours() {
    assert_h264_beside_a_made_up_set_gets_a_verdict_on_its_own_colours(
        "h264-long-gop-copied-from-mxf.mp4",
        true,
    );
}

#[test]
fn avc_intra_100_mxf_beside_a_made_up_set_gets_a_verdict_on_its_own_colours() {
    assert_h264_beside_a_made_up_set_gets_a_verdict_on_its_own_colours("avc-intra-100.mxf", false);
}

#[test]
fn avc_intra_50_mov_beside_a_made_up_set_gets_a_verdict_on_its_own_colours() {
    assert_h264_beside_a_made_up_set_gets_a_verdict_on_its_own_colours("avc-intra-50.mov", false);
}

/// The titles of the interpretations of one verdict of `report` whose id is `id`.
fn titles_of<'a>(entry: &'a Value, id: &str) -> Vec<&'a str> {
    entry["interpretations"]
        .as_array()
        .expect("a list")
        .iter()
        .filter(|interpretation| interpretation["id"] == id)
        .map(|interpretation| interpretation["title"].as_str().expect("a title"))
        .collect()
}

#[test]
fn avc_intra_without_parameter_sets_is_measured_at_the_narrow_range_and_says_so() {
    for (file, left_out) in [
        (
            "avc-intra-50-without-parameter-sets.mov",
            "The file does not state its colour primaries, transfer function, matrix and range, \
             so seizurecheck took them from its rule for files without colour tags.",
        ),
        (
            "avc-intra-50-without-parameter-sets-in-a-narrow-range-container.mxf",
            "The file does not state its colour primaries, transfer function and matrix, so \
             seizurecheck took them from its rule for files without colour tags.",
        ),
    ] {
        let output = seizurecheck(["--json".as_ref(), "-".as_ref(), fixture(file).as_os_str()]);

        assert_eq!(output.status.code(), Some(0), "{file}: {}", stderr(&output));
        let report = json(&output);
        assert_eq!(report["video"]["colour"]["range"], "limited", "{file}");
        for entry in report["rule_sets"].as_array().expect("a list") {
            assert_eq!(
                titles_of(entry, "avc-intra-without-parameter-sets"),
                [
                    "The AVC-Intra stream carries no parameter sets. FFmpeg decodes it with a set \
                  that states the full range, which players that use FFmpeg show. seizurecheck \
                  measured the narrow range, which AVC-Intra pictures have as a rule."
                ],
                "{file}: {}",
                entry["id"]
            );
            assert_eq!(
                titles_of(entry, "colour-without-a-tag"),
                [left_out],
                "{file}: {}",
                entry["id"]
            );
        }
    }
}

#[test]
fn avc_intra_without_parameter_sets_in_a_container_of_the_full_range_gets_no_verdict() {
    let name = "unproven-avc-intra-50-without-parameter-sets-copied.mp4";
    let output = seizurecheck([fixture(name).as_os_str()]);

    support::assert_refused(&output);
    assert!(
        stderr(&output).contains(
            "the container states the full range, and the AVC-Intra stream carries no parameter \
             sets of its own"
        ),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_full_range_avc_intra_states_is_not_followed_and_the_report_says_so() {
    let untagged = |left_out| {
        format!(
            "The file does not state its colour {left_out}, so seizurecheck took them from its \
             rule for files without colour tags."
        )
    };
    // The file does state a range, so the rule for files without colour tags does not name it.
    for (file, left_out) in [
        (
            "avc-intra-50-full-range.mov",
            Some("primaries, transfer function and matrix"),
        ),
        ("avc-intra-50-with-the-set-of-the-table.ts", None),
    ] {
        let output = seizurecheck(["--json".as_ref(), "-".as_ref(), fixture(file).as_os_str()]);

        assert_eq!(output.status.code(), Some(0), "{file}: {}", stderr(&output));
        let report = json(&output);
        assert_eq!(report["video"]["colour"]["range"], "limited", "{file}");
        for entry in report["rule_sets"].as_array().expect("a list") {
            assert_eq!(
                titles_of(entry, "avc-intra-full-range-not-followed"),
                [
                    "The parameter set of the AVC-Intra stream states the full range, as such \
                     sets do although the picture has the narrow range as a rule. Players that \
                     follow it show the full range. seizurecheck measured the narrow range."
                ],
                "{file}: {}",
                entry["id"]
            );
            assert_eq!(
                titles_of(entry, "avc-intra-without-parameter-sets"),
                [] as [&str; 0],
                "{file}: {}",
                entry["id"]
            );
            assert_eq!(
                titles_of(entry, "colour-without-a-tag"),
                left_out.map(untagged).into_iter().collect::<Vec<_>>(),
                "{file}: {}",
                entry["id"]
            );
        }
    }
}

#[test]
fn h264_in_mxf_whose_own_parameter_sets_describe_the_colours_in_two_ways_gets_no_verdict() {
    let output = seizurecheck([fixture("unproven-colour-description-after-none.mxf").as_os_str()]);

    support::assert_refused(&output);
    assert!(
        stderr(&output).contains(
            "the sequence parameter sets of the H.264 stream describe the colours in two ways \
             (none, then narrow range, primaries 1, transfer function 1, matrix 1)"
        ),
        "{}",
        stderr(&output)
    );
}

#[test]
fn mp4_and_matroska_that_state_another_transfer_function_than_their_stream_get_no_verdict() {
    // The stream says sRGB and the container BT.709. A player that follows the container shows
    // other light levels than one that follows the stream.
    for name in [
        "unproven-srgb-in-the-stream-only.mp4",
        "unproven-srgb-in-the-stream-only.mkv",
    ] {
        let output = seizurecheck([fixture(name).as_os_str()]);

        support::assert_refused(&output);
        assert!(
            stderr(&output).contains(
                "the container states the colours with transfer function bt709 and the stream \
                 with transfer function iec61966-2-1, and players differ in which of the two \
                 they show"
            ),
            "{name}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn each_entry_names_the_photometric_model_its_verdict_measured_with() {
    let tagged = json(&seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("h264-420-8-bt709.mp4").as_os_str(),
    ]));
    let model = |id| rule_set(&tagged, id)["photometric_model"].clone();

    // The core picks the model from the content and the rule set; every SDR model has white at
    // 200 cd/m2.
    assert_eq!(
        model("itu-r-bt1702-3"),
        serde_json::json!({ "curve": "bt1886", "peak_cd_m2": 200, "stated_gamma": null })
    );
    assert_eq!(
        model("ofcom-2017"),
        serde_json::json!({ "curve": "ofcom_table", "peak_cd_m2": 200, "stated_gamma": null })
    );
}

/// The rule sets that measure SDR video on the BT.1886 display, in the report's order.
const BT1886_RULE_SETS: [&str; 4] = [
    "itu-r-bt1702-3",
    "wcag-2-2-sc-2-3-1",
    "trace-2024",
    "nhk-jba-2020",
];

/// The rule sets that measure SDR video with the curve fitted to Ofcom's voltage table.
const OFCOM_TABLE_RULE_SETS: [&str; 2] = ["ofcom-2017", "iso-9241-391-2016"];

/// The JSON report of an animated PNG of 160 by 96 pixels whose whole frame switches between
/// black and the grey `level` on every frame, 30 frames at 10 frames per second: five flashes
/// a second, with the colour chunks `colour`.
fn report_of_black_against_grey(test: &str, level: u8, colour: ColourChunks) -> Value {
    flash_between_greys(test, [0, level], colour).1
}

/// The same animated PNG between the greys `levels`, and its JSON report.
fn flash_between_greys(test: &str, levels: [u8; 2], colour: ColourChunks) -> (PathBuf, Value) {
    let video = video_between_greys(test, levels, colour);
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);
    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{}",
        stderr(&output)
    );
    let report = json(&output);
    (video, report)
}

/// The animated PNG of [`flash_between_greys`], not analysed.
fn video_between_greys(test: &str, levels: [u8; 2], colour: ColourChunks) -> PathBuf {
    let [dark, bright] = levels;
    let video = scratch(test).join(format!("{dark}-against-{bright}.png"));
    alternating_png(video, [dark; 3], [bright; 3], colour)
}

fn alternating_png(
    video: PathBuf,
    dark: [u8; 3],
    bright: [u8; 3],
    colour: ColourChunks,
) -> PathBuf {
    let pictures = alternating(
        &Picture::filled(160, 96, dark),
        &Picture::filled(160, 96, bright),
        30,
    );
    let mut animation = Apng::create_stating(&video, 160, 96, 30, 10, 0, colour);
    for picture in &pictures {
        animation.push(picture);
    }
    animation.finish();
    video
}

/// The colour chunks of the PNG file at `path`, sorted by name, and the value of its `gAMA`
/// chunk.
fn colour_chunks(path: &Path) -> (Vec<String>, Option<u32>) {
    let chunks = chunks(path);
    let mut types: Vec<String> = chunks
        .iter()
        .map(|(kind, _)| kind.clone())
        .filter(|kind| ["cHRM", "cICP", "gAMA", "iCCP", "sRGB"].contains(&kind.as_str()))
        .collect();
    types.sort();
    let gamma = chunks
        .iter()
        .find(|(kind, _)| kind == "gAMA")
        .map(|(_, data)| u32::from_be_bytes(data[..].try_into().expect("four bytes")));
    (types, gamma)
}

/// Every interpretation that names the display one kind of content is measured on.
const DISPLAY_INTERPRETATIONS: [&str; 11] = [
    "srgb-content-on-a-200-cd-m2-screen",
    "sdr-video-on-a-bt1886-display",
    "sdr-video-is-television-on-a-bt1886-display",
    "sdr-video-on-the-ofcom-table",
    "gamma-2-2-content-on-a-gamma-2-2-display",
    "gamma-2-2-content-on-the-ofcom-table",
    "gamma-2-8-content-on-a-gamma-2-8-display",
    "gamma-2-8-content-on-the-ofcom-table",
    "png-gamma-content-on-a-power-of-its-gamma",
    "pq-at-its-absolute-luminance",
    "hlg-on-a-1000-cd-m2-display",
];

/// The interpretations of `entry` that name a display, in the report's order.
fn display_interpretations(entry: &Value) -> Vec<String> {
    interpretation_ids(entry)
        .into_iter()
        .filter(|id| DISPLAY_INTERPRETATIONS.contains(&id.as_str()))
        .collect()
}

/// The verdict of each rule set of `ids`, in that order.
fn verdicts<'a>(report: &'a Value, ids: &[&str]) -> Vec<&'a str> {
    ids.iter()
        .map(|id| rule_set(report, id)["verdict"].as_str().expect("a verdict"))
        .collect()
}

/// The grey 94 is 22.4 cd/m2 on the sRGB curve, 22.3 cd/m2 on a display with a gamma of 2.2
/// and 18.2 cd/m2 on the BT.1886 display. A PNG whose `gAMA` chunk states 1 / 2.2 is measured
/// with the power it states, and FFmpeg tags it with transfer code 4, with or without a `cHRM`
/// chunk, so it is measured with a gamma of 2.2, on a television and on the sRGB curve too. Its
/// flash from black fails wherever the same pixels fail without a colour chunk or with an
/// `sRGB` chunk.
#[test]
fn a_png_that_states_a_gamma_of_2_2_fails_the_flash_its_srgb_twins_fail() {
    let test = "a_png_that_states_a_gamma_of_2_2_fails_the_flash_its_srgb_twins_fail";
    let no_chunks: &[&str] = &[];
    for (colour, chunks, gamma, transfer, primaries) in [
        (ColourChunks::None, no_chunks, None, "iec61966-2-1", "bt709"),
        (
            ColourChunks::Srgb,
            &["sRGB"][..],
            None,
            "iec61966-2-1",
            "bt709",
        ),
        (
            ColourChunks::Gamma {
                scaled: GAMMA_OF_2_2,
                bt709: false,
            },
            &["gAMA"][..],
            Some(45_455),
            "png-gamma-0.45455",
            "bt709",
        ),
        (
            ColourChunks::Gamma {
                scaled: GAMMA_OF_2_2,
                bt709: true,
            },
            &["cHRM", "gAMA"][..],
            Some(45_455),
            "png-gamma-0.45455",
            "bt709",
        ),
    ] {
        let (video, report) = flash_between_greys(test, [0, 94], colour);
        let (written, written_gamma) = colour_chunks(&video);
        assert_eq!(written, chunks, "{colour:?}");
        assert_eq!(written_gamma, gamma, "{colour:?}");
        assert_eq!(
            report["video"]["colour"],
            serde_json::json!({
                "primaries": primaries,
                "transfer": transfer,
                "matrix": "rgb",
                "range": "full",
            }),
            "{colour:?}"
        );
        assert_eq!(
            verdicts(&report, &BT1886_RULE_SETS),
            ["fail"; 4],
            "{colour:?}"
        );
        assert_eq!(
            verdicts(&report, &OFCOM_TABLE_RULE_SETS),
            ["fail"; 2],
            "{colour:?}"
        );
        // A verdict lists the display of its own kind of content and of no other. WCAG and
        // the Trace proposal name the sRGB curve themselves, so they list none for it. The Trace
        // proposal names the BT.1886 display for SDR television, and lists the reading that the
        // television's signal is SDR television. A PNG that states a gamma lists the power it
        // states, then each display it was measured on again.
        let srgb_screen: &[&str] = &["srgb-content-on-a-200-cd-m2-screen"];
        let png_power = "png-gamma-content-on-a-power-of-its-gamma";
        let gamma_display = "gamma-2-2-content-on-a-gamma-2-2-display";
        let television = "sdr-video-on-a-bt1886-display";
        let sdr_tv = "sdr-video-is-television-on-a-bt1886-display";
        let ofcom_table = "gamma-2-2-content-on-the-ofcom-table";
        let srgb = "srgb-content-on-a-200-cd-m2-screen";
        for (id, untagged, stated_gamma) in [
            (
                "itu-r-bt1702-3",
                srgb_screen,
                &[png_power, gamma_display, television, srgb][..],
            ),
            ("ofcom-2017", srgb_screen, &[png_power, ofcom_table, srgb]),
            (
                "wcag-2-2-sc-2-3-1",
                no_chunks,
                &[png_power, gamma_display, television],
            ),
            (
                "iso-9241-391-2016",
                srgb_screen,
                &[png_power, ofcom_table, srgb],
            ),
            ("trace-2024", no_chunks, &[png_power, gamma_display, sdr_tv]),
            (
                "nhk-jba-2020",
                srgb_screen,
                &[png_power, gamma_display, television, srgb],
            ),
        ] {
            let expected = if gamma.is_some() {
                stated_gamma
            } else {
                untagged
            };
            assert_eq!(
                display_interpretations(rule_set(&report, id)),
                expected,
                "{colour:?} {id}"
            );
        }
    }
}

/// The photometric model of a PNG that states the gamma `scaled`, as the JSON report writes it.
fn png_model(scaled: u32) -> Value {
    serde_json::json!({ "curve": "png_gamma", "peak_cd_m2": 200, "stated_gamma": scaled })
}

/// FFmpeg gives transfer code 4 to every `gAMA` value from 45,356 to 45,554. With 45,554 the
/// file states an exponent of 2.1952, where the greys 12 and 90 are 20.09 cd/m2 apart: a
/// transition. At 2.2 they are 19.99 cd/m2 apart, on the television 16.29 and on the sRGB curve
/// 19.75, so only the power the file states counts the flash, and it fails there. See
/// <https://github.com/martinfrancois/seizurecheck/issues/505>.
#[test]
fn a_gama_value_beside_1_over_2_2_is_measured_with_the_exponent_it_states() {
    let (video, report) = flash_between_greys(
        "a_gama_value_beside_1_over_2_2_is_measured_with_the_exponent_it_states",
        [12, 90],
        ColourChunks::Gamma {
            scaled: 45_554,
            bt709: false,
        },
    );

    assert_eq!(
        colour_chunks(&video),
        (vec!["gAMA".to_owned()], Some(45_554))
    );
    assert_eq!(report["video"]["colour"]["transfer"], "png-gamma-0.45554");
    assert_eq!(verdicts(&report, &BT1886_RULE_SETS), ["fail"; 4]);
    for id in BT1886_RULE_SETS {
        let entry = rule_set(&report, id);
        assert_eq!(entry["photometric_model"], png_model(45_554), "{id}");
        assert_eq!(
            entry["also_measured_with"],
            serde_json::json!([sdr_model("gamma22"), sdr_model("bt1886"), sdr_model("srgb")]),
            "{id}"
        );
        assert_eq!(entry["verdict_under_lenient_readings"], "fail", "{id}");
        let measured_with = failures_measured_with(&report, id);
        assert!(!measured_with.is_empty(), "{id}");
        assert!(
            measured_with
                .iter()
                .all(|model| *model == png_model(45_554)),
            "{id}: {measured_with:?}"
        );
    }
}

/// Runs the command on `video` and asserts that it gives no verdict for the reason `reason`.
fn assert_refused_because(video: &Path, reason: &str, case: &str) {
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);
    assert_refused(&output);
    assert!(
        stderr(&output).contains(reason),
        "{case}: {}",
        stderr(&output)
    );
}

/// FFmpeg has no transfer tag for a `gAMA` chunk of 55,556, the 1 / 1.8 that older Macintosh
/// software wrote, and hands the frames on as if the file stated no transfer function. Read as
/// sRGB, the grey 80 is 16.04 cd/m2, and a flash between it and black passes every rule set. A
/// viewer that follows the chunk shows the grey at 24.82 cd/m2, so the file fails, with or
/// without a `cHRM` chunk, and with the chunk after a `PLTE` chunk. So does a file with the
/// 50,994 and the `cHRM` chunk that FFmpeg 4 and 5 wrote, where the grey is 20.6 cd/m2. Each is
/// measured on the sRGB curve as well. The same pictures without the chunk, and with the 45,455
/// that FFmpeg has a tag for, pass. See <https://github.com/martinfrancois/seizurecheck/issues/521>.
#[test]
fn a_png_that_states_a_gamma_ffmpeg_names_no_transfer_function_for_fails_at_that_exponent() {
    let test =
        "a_png_that_states_a_gamma_ffmpeg_names_no_transfer_function_for_fails_at_that_exponent";
    let gamma = |scaled, bt709| ColourChunks::Gamma { scaled, bt709 };
    let after_a_palette = ColourChunks::Chunks(&[(b"PLTE", &[0; 3]), (b"gAMA", GAMMA_OF_1_8)]);
    for (colour, written, scaled) in [
        (gamma(55_556, false), &["gAMA"][..], 55_556),
        (gamma(55_556, true), &["cHRM", "gAMA"][..], 55_556),
        (gamma(50_994, true), &["cHRM", "gAMA"][..], 50_994),
        (after_a_palette, &["gAMA"][..], 55_556),
    ] {
        let (video, report) = flash_between_greys(test, [0, 80], colour);
        let (chunks, gamma) = colour_chunks(&video);
        assert_eq!(chunks, written);
        assert_eq!(gamma, Some(scaled));
        assert_eq!(
            report["video"]["colour"]["transfer"],
            format!("png-gamma-0.{scaled}"),
            "{colour:?}"
        );
        assert_eq!(
            verdicts(&report, &BT1886_RULE_SETS),
            ["fail"; 4],
            "{colour:?}"
        );
        assert_eq!(
            verdicts(&report, &OFCOM_TABLE_RULE_SETS),
            ["fail"; 2],
            "{colour:?}"
        );
        for id in BT1886_RULE_SETS.iter().chain(&OFCOM_TABLE_RULE_SETS) {
            let entry = rule_set(&report, id);
            assert_eq!(
                entry["photometric_model"],
                png_model(scaled),
                "{colour:?} {id}"
            );
            assert_eq!(
                entry["also_measured_with"],
                serde_json::json!([sdr_model("srgb")]),
                "{colour:?} {id}"
            );
            assert!(
                interpretation_ids(entry)
                    .contains(&"stated-png-gamma-also-as-other-viewers-show-it".to_owned()),
                "{colour:?} {id}"
            );
        }
        for id in BT1886_RULE_SETS.iter().chain(&OFCOM_TABLE_RULE_SETS) {
            assert_eq!(
                rule_set(&report, id)["verdict_under_lenient_readings"],
                "fail",
                "{colour:?} {id}"
            );
            let measured_with = failures_measured_with(&report, id);
            assert!(
                measured_with
                    .iter()
                    .all(|model| *model == png_model(scaled)),
                "{colour:?} {id}: {measured_with:?}"
            );
        }
    }

    for (colour, transfer) in [
        (ColourChunks::None, "iec61966-2-1"),
        (
            ColourChunks::Gamma {
                scaled: GAMMA_OF_2_2,
                bt709: false,
            },
            "png-gamma-0.45455",
        ),
    ] {
        let (_, report) = flash_between_greys(test, [0, 80], colour);
        assert_eq!(
            report["video"]["colour"]["transfer"], transfer,
            "{colour:?}"
        );
        assert_eq!(
            verdicts(&report, &BT1886_RULE_SETS),
            ["pass"; 4],
            "{colour:?}"
        );
        assert_eq!(
            verdicts(&report, &OFCOM_TABLE_RULE_SETS),
            ["pass"; 2],
            "{colour:?}"
        );
    }
}

/// Viewers that pass over the `gAMA` chunk show the sRGB curve, where the grey 90 is 20.4
/// cd/m2 and a flash from black counts. A PNG that states 33,333, a power of 3.0, shows the grey
/// at 8.8 cd/m2. So the file fails on the sRGB curve alone, and under the lenient reading, the
/// power the file states alone, it passes.
#[test]
fn a_png_that_states_a_gamma_fails_where_viewers_that_pass_over_it_see_a_flash() {
    let (_, report) = flash_between_greys(
        "a_png_that_states_a_gamma_fails_where_viewers_that_pass_over_it_see_a_flash",
        [0, 90],
        ColourChunks::Gamma {
            scaled: 33_333,
            bt709: false,
        },
    );

    assert_eq!(report["video"]["colour"]["transfer"], "png-gamma-0.33333");
    assert_eq!(verdicts(&report, &BT1886_RULE_SETS), ["fail"; 4]);
    assert_eq!(verdicts(&report, &OFCOM_TABLE_RULE_SETS), ["fail"; 2]);
    for id in BT1886_RULE_SETS.iter().chain(&OFCOM_TABLE_RULE_SETS) {
        let entry = rule_set(&report, id);
        assert_eq!(entry["verdict_under_lenient_readings"], "pass", "{id}");
        let measured_with = failures_measured_with(&report, id);
        assert!(!measured_with.is_empty(), "{id}");
        assert!(
            measured_with
                .iter()
                .all(|model| *model == sdr_model("srgb")),
            "{id}: {measured_with:?}"
        );
        for failure in entry["failures"].as_array().expect("a list of failures") {
            assert!(
                failure["rests_on"]
                    .as_array()
                    .expect("a list")
                    .contains(&Value::from(
                        "stated-png-gamma-also-as-other-viewers-show-it"
                    )),
                "{id}: {failure}"
            );
        }
    }
}

/// The summary says how the file was measured, and each failure names the power the PNG states,
/// with its exponent.
#[test]
fn the_summary_names_the_power_a_png_states_and_its_other_displays() {
    let video = video_between_greys(
        "the_summary_names_the_power_a_png_states_and_its_other_displays",
        [0, 80],
        ColourChunks::Gamma {
            scaled: 55_556,
            bt709: false,
        },
    );

    let output = seizurecheck(["--no-html".as_ref(), video.as_os_str()]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = stdout(&output);
    assert!(
        labelled_values(&summary, "Note").contains(
            &"Measured with the power the PNG states, a gamma of 0.55556, and on the sRGB curve \
              of viewers that pass over its gAMA chunk; a rule set fails when either fails."
                .to_owned()
        ),
        "{summary}"
    );
    let (_, words) = row_of(&summary, "WCAG 2.2 SC 2.3.1", "luminance flashes");
    assert!(
        words.starts_with(
            "luminance flashes on a display with a power of 1.8, for the gamma 0.55556 the PNG \
             states:"
        ),
        "{summary}"
    );
}

/// What the command does with a `gAMA` value.
#[derive(Clone, Copy, Debug)]
enum Read {
    /// A verdict, with this name of the transfer function in the report.
    As(&'static str),
    /// No verdict, for this reason.
    Not(&'static str),
}

/// `populate_avctx_color_fields` in FFmpeg's `libavcodec/pngdec.c` gives a transfer code to a
/// `gAMA` value above 45,355 and below 45,555 (code 4), above 35,614 and below 35,814 (code
/// 5), above 38,362 and below 38,562 (code 17) and above 99,900 and below 100,100 (code 8).
/// seizurecheck refuses the last two by name. Every other value, inside the first two ranges and
/// just outside each of the four, is measured with the power it states.
#[test]
fn a_gama_value_is_measured_unless_ffmpeg_names_an_unsupported_transfer_function_for_it() {
    let directory = scratch(
        "a_gama_value_is_measured_unless_ffmpeg_names_an_unsupported_transfer_function_for_it",
    );
    let smpte428 = "unsupported transfer function smpte428";
    let linear = "unsupported transfer function linear";
    for (scaled, read) in [
        (45_355, Read::As("png-gamma-0.45355")),
        (45_356, Read::As("png-gamma-0.45356")),
        (45_554, Read::As("png-gamma-0.45554")),
        (45_555, Read::As("png-gamma-0.45555")),
        (35_614, Read::As("png-gamma-0.35614")),
        (35_615, Read::As("png-gamma-0.35615")),
        (35_813, Read::As("png-gamma-0.35813")),
        (35_814, Read::As("png-gamma-0.35814")),
        (38_362, Read::As("png-gamma-0.38362")),
        (38_363, Read::Not(smpte428)),
        (38_561, Read::Not(smpte428)),
        (38_562, Read::As("png-gamma-0.38562")),
        (99_900, Read::As("png-gamma-0.99900")),
        (99_901, Read::Not(linear)),
        (100_099, Read::Not(linear)),
        (100_100, Read::As("png-gamma-1.00100")),
    ] {
        let video = directory.join(format!("{scaled}.png"));
        let colour = ColourChunks::Gamma {
            scaled,
            bt709: false,
        };
        let mut animation = Apng::create_stating(&video, 16, 8, 2, 10, 0, colour);
        animation.push(&Picture::filled(16, 8, BLACK));
        animation.push(&Picture::filled(16, 8, GREY));
        animation.finish();
        assert_eq!(colour_chunks(&video).1, Some(scaled));
        match read {
            Read::As(transfer) => {
                let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);
                assert!(
                    matches!(output.status.code(), Some(0 | 1)),
                    "{scaled}: {}",
                    stderr(&output)
                );
                assert_eq!(
                    json(&output)["video"]["colour"]["transfer"],
                    transfer,
                    "{scaled}"
                );
            }
            Read::Not(reason) => assert_refused_because(&video, reason, &scaled.to_string()),
        }
    }
}

/// A `gAMA` chunk of 0 states no gamma: the PNG specification calls it meaningless, and FFmpeg,
/// libpng and Chromium pass over it. So the file is read as one without colour chunks, as sRGB,
/// where the grey 94 is 22.4 cd/m2 and its flash from black fails every rule set.
#[test]
fn a_gama_chunk_of_zero_states_nothing_and_the_png_is_read_as_srgb() {
    let (video, report) = flash_between_greys(
        "a_gama_chunk_of_zero_states_nothing_and_the_png_is_read_as_srgb",
        [0, 94],
        ColourChunks::Chunks(&[(b"gAMA", &[0, 0, 0, 0])]),
    );

    assert_eq!(colour_chunks(&video), (vec!["gAMA".to_owned()], Some(0)));
    assert_eq!(report["video"]["colour"]["transfer"], "iec61966-2-1");
    assert_eq!(verdicts(&report, &BT1886_RULE_SETS), ["fail"; 4]);
    assert_eq!(verdicts(&report, &OFCOM_TABLE_RULE_SETS), ["fail"; 2]);
}

/// The `gAMA` value 55,556 as the data of its chunk.
const GAMMA_OF_1_8: &[u8] = &55_556_u32.to_be_bytes();

/// The `gAMA` value of 1 / 2.2 as the data of its chunk.
const GAMMA_OF_2_2_DATA: &[u8] = &GAMMA_OF_2_2.to_be_bytes();

// Every chunk names its profile "sRGB". Only the profile bytes tell them apart.
// Source and licence in tests/support/icc/README.md.
const SRGB_PROFILE: &[u8] = include_bytes!("support/icc/sRGB-v4.iccp");
/// The sRGB curve in a table and not in a formula.
const SRGB_TABLE_PROFILE: &[u8] = include_bytes!("support/icc/sRGB-v2-magic.iccp");
const P3_PROFILE: &[u8] = include_bytes!("support/icc/DisplayP3-v4.iccp");
const LINEAR_PROFILE: &[u8] = include_bytes!("support/icc/scRGB-v2.iccp");

/// The profile named x decompresses to a single zero byte.
const ONE_BYTE_PROFILE: &[u8] = &[
    b'x', 0, 0, 0x78, 0x01, 0x01, 0x01, 0x00, 0xfe, 0xff, 0x00, 0x00, 0x01, 0x00, 0x01,
];

/// FFmpeg gives the second picture a transfer of bt470m for this gamma, even
/// though the header's colour description applies to the whole animation.
#[test]
fn an_animated_png_keeps_its_header_colours_beside_gamma_2_2() {
    let test = "an_animated_png_keeps_its_header_colours_beside_gamma_2_2";
    for colour in [
        ColourChunks::Chunks(&[(b"sRGB", &[0]), (b"gAMA", GAMMA_OF_2_2_DATA)]),
        ColourChunks::Chunks(&[(b"cICP", &[1, 13, 0, 1]), (b"gAMA", GAMMA_OF_2_2_DATA)]),
        ColourChunks::Chunks(&[(b"iCCP", SRGB_PROFILE), (b"gAMA", GAMMA_OF_2_2_DATA)]),
    ] {
        let (_, report) = flash_between_greys(test, [0, 94], colour);
        assert_eq!(
            report["video"]["colour"]["transfer"], "iec61966-2-1",
            "{colour:?}"
        );
        assert_eq!(verdicts(&report, &BT1886_RULE_SETS), ["fail"; 4]);
        assert_eq!(verdicts(&report, &OFCOM_TABLE_RULE_SETS), ["fail"; 2]);
    }
}

/// An `sRGB`, a `cICP` or an `iCCP` chunk comes before a `gAMA` chunk in the order of the PNG
/// specification (Third Edition, 4.3). All three here state the sRGB transfer function.
/// Each of the files states 55,556 in its `gAMA` chunk and flashes between black and the grey
/// 80, which passes as sRGB and would count at an exponent of 1.8.
#[test]
fn a_chunk_that_comes_before_the_gama_chunk_decides_how_the_png_is_read() {
    let test = "a_chunk_that_comes_before_the_gama_chunk_decides_how_the_png_is_read";
    for (colour, written) in [
        (
            ColourChunks::Chunks(&[(b"sRGB", &[0]), (b"gAMA", GAMMA_OF_1_8)]),
            &["gAMA", "sRGB"][..],
        ),
        (
            // Primaries 1 are BT.709, transfer function 13 is sRGB, and the range is full.
            ColourChunks::Chunks(&[(b"cICP", &[1, 13, 0, 1]), (b"gAMA", GAMMA_OF_1_8)]),
            &["cICP", "gAMA"][..],
        ),
        (
            ColourChunks::Chunks(&[(b"iCCP", SRGB_PROFILE), (b"gAMA", GAMMA_OF_1_8)]),
            &["gAMA", "iCCP"][..],
        ),
    ] {
        let (video, report) = flash_between_greys(test, [0, 80], colour);
        let (chunks, gamma) = colour_chunks(&video);
        assert_eq!(chunks, written);
        assert_eq!(gamma, Some(55_556));
        assert_eq!(
            report["video"]["colour"]["transfer"], "iec61966-2-1",
            "{written:?}"
        );
        assert_eq!(
            verdicts(&report, &BT1886_RULE_SETS),
            ["pass"; 4],
            "{written:?}"
        );
    }
}

#[test]
fn the_png_icc_profile_supplies_the_colours_of_every_frame() {
    let test = "the_png_icc_profile_supplies_the_colours_of_every_frame";
    for (colour, primaries) in [
        (ColourChunks::Chunks(&[(b"iCCP", SRGB_PROFILE)]), "bt709"),
        (
            ColourChunks::Chunks(&[(b"iCCP", SRGB_TABLE_PROFILE)]),
            "bt709",
        ),
        (ColourChunks::Chunks(&[(b"iCCP", P3_PROFILE)]), "smpte432"),
        (
            ColourChunks::Chunks(&[(b"iCCP", P3_PROFILE), (b"gAMA", GAMMA_OF_2_2_DATA)]),
            "smpte432",
        ),
        // A usable cICP chunk takes precedence even over an unsupported profile.
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 13, 0, 1]), (b"iCCP", LINEAR_PROFILE)]),
            "bt709",
        ),
    ] {
        let report = report_of_black_against_grey(test, 94, colour);
        assert_eq!(
            report["video"]["colour"],
            serde_json::json!({
                "primaries": primaries, "transfer": "iec61966-2-1", "matrix": "rgb", "range": "full"
            })
        );
        for entry in report["rule_sets"].as_array().expect("a list of rule sets") {
            assert!(
                !interpretation_ids(entry)
                    .iter()
                    .any(|id| id == "colour-without-a-tag")
            );
        }
    }
}

#[test]
fn a_cicp_chunk_can_state_narrow_range_beside_an_icc_profile() {
    let colour = ColourChunks::Chunks(&[(b"cICP", &[1, 13, 0, 0]), (b"iCCP", SRGB_PROFILE)]);
    let report = report_of_black_against_grey("narrow_range_beside_an_icc_profile", 94, colour);
    assert_eq!(report["video"]["colour"]["range"], "limited");
}

/// Green at code 105 is just above the flash threshold in sRGB and just below it in P3.
#[test]
fn the_png_icc_profile_decides_whether_green_flashes_count() {
    let dir = scratch("the_png_icc_profile_decides_whether_green_flashes_count");
    for (colour, expected, code) in [
        (ColourChunks::Chunks(&[(b"iCCP", SRGB_PROFILE)]), "fail", 1),
        (ColourChunks::Chunks(&[(b"iCCP", P3_PROFILE)]), "pass", 0),
    ] {
        let video = alternating_png(
            dir.join(format!("{expected}.png")),
            BLACK,
            [0, 105, 0],
            colour,
        );
        let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);
        assert_eq!(output.status.code(), Some(code), "{}", stderr(&output));
        let report = json(&output);
        assert_eq!(verdicts(&report, &BT1886_RULE_SETS), [expected; 4]);
        assert_eq!(verdicts(&report, &OFCOM_TABLE_RULE_SETS), [expected; 2]);
    }
}

#[test]
fn an_animated_png_refuses_an_invalid_cicp_even_without_a_profile() {
    let dir = scratch("an_animated_png_refuses_an_invalid_cicp_even_without_a_profile");
    for (colour, reason) in [
        (
            ColourChunks::Chunks(&[
                (b"cICP", &[1, 13, 0, 1]),
                (b"cICP", &[12, 13, 0, 1]),
                (b"gAMA", GAMMA_OF_2_2_DATA),
            ]),
            "the PNG has more than one cICP chunk before its picture data",
        ),
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 13, 0])]),
            "the cICP chunk of the PNG holds 3 bytes, where a colour description takes 4",
        ),
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 13, 1, 1])]),
            "the cICP chunk of the PNG states matrix 1, where PNG requires the identity matrix (0)",
        ),
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 13, 0, 2])]),
            "the cICP chunk of the PNG states range 2, where PNG allows only 0 or 1",
        ),
    ] {
        let video = alternating_png(dir.join("green.png"), BLACK, [0, 105, 0], colour);
        assert_refused_because(&video, reason, "cICP without a profile");
    }
}

#[test]
fn an_animated_png_refuses_an_invalid_srgb_chunk() {
    const LINEAR: &[u8] = &100_000_u32.to_be_bytes();
    let test = "an_animated_png_refuses_an_invalid_srgb_chunk";
    for (colour, reason) in [
        (
            ColourChunks::Chunks(&[(b"sRGB", &[]), (b"gAMA", LINEAR)]),
            "the sRGB chunk of the PNG holds 0 bytes, where a rendering intent takes 1",
        ),
        (
            ColourChunks::Chunks(&[(b"sRGB", &[4])]),
            "the sRGB chunk of the PNG states rendering intent 4, where PNG allows 0 to 3",
        ),
        (
            ColourChunks::Chunks(&[(b"sRGB", &[0]), (b"sRGB", &[1])]),
            "the PNG has more than one sRGB chunk before its picture data",
        ),
    ] {
        assert_refused_because(&video_between_greys(test, [0, 80], colour), reason, "sRGB");
    }
}

#[test]
fn an_animated_png_refuses_a_second_profile_after_the_default_image() {
    let dir = scratch("an_animated_png_refuses_a_second_profile_after_the_default_image");
    let video = |name, late| {
        alternating_png(
            dir.join(name),
            BLACK,
            [0, 105, 0],
            ColourChunks::SeparateDefault {
                profile: SRGB_PROFILE,
                late,
            },
        )
    };
    let control = video("header.png", None);
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), control.as_os_str()]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    assert_eq!(verdicts(&report, &BT1886_RULE_SETS), ["fail"; 4]);
    assert_eq!(verdicts(&report, &OFCOM_TABLE_RULE_SETS), ["fail"; 2]);
    assert_refused_because(
        &video("late.png", Some(P3_PROFILE)),
        "the animated PNG has an iCCP chunk after the default image and before the first animation frame",
        "late Display P3 profile",
    );
}

/// The profile that the data of an `iCCP` chunk holds. Each file keeps it in one zlib block that is
/// stored as it is, between the 13 bytes of the name and the headers and a checksum.
fn profile_in(chunk: &[u8]) -> &[u8] {
    &chunk[13..chunk.len() - 4]
}

/// Writes a copy of an animated WebP fixture that embeds `profile`.
fn webp_with_profile(target: &Path, fixture_name: &str, profile: &[u8]) {
    const HAS_A_PROFILE: u8 = 0x20;
    let mut file = fs::read(fixture(fixture_name)).expect("read the fixture");
    assert_eq!(&file[12..16], b"VP8X");
    assert_eq!(
        profile.len() % 2,
        0,
        "a chunk of odd length needs a padding byte"
    );
    file[20] |= HAS_A_PROFILE;
    let length = u32::try_from(profile.len()).expect("a short profile");
    let chunk = [b"ICCP", &length.to_le_bytes()[..], profile].concat();
    file.splice(30..30, chunk);
    let riff = u32::try_from(file.len() - 8).expect("a short file");
    file[4..8].copy_from_slice(&riff.to_le_bytes());
    fs::write(target, file).expect("write the copy");
}

/// Writes a copy of `untagged-flash.avif` whose sample entry holds a `colr` box for each of
/// `colours`, a type and its data.
fn avif_with_colours(target: &Path, colours: &[(&[u8; 4], &[u8])]) {
    // Where the boxes around the end of the sample entry start in the fixture: moov, trak, mdia,
    // minf, stbl, stsd and av01.
    const AROUND: [usize; 7] = [293, 409, 557, 644, 708, 716, 732];
    const END_OF_ENTRY: usize = 872;
    /// Where the pictures start: the `iloc` box of the first picture and the `stco` box say it.
    const PICTURES: u32 = 1072;

    let mut file = fs::read(fixture("untagged-flash.avif")).expect("read the fixture");
    let added: Vec<u8> = colours
        .iter()
        .flat_map(|(kind, data)| {
            let length = u32::try_from(12 + data.len()).expect("a short box");
            [&length.to_be_bytes()[..], b"colr", &kind[..], data].concat()
        })
        .collect();
    let longer = u32::try_from(added.len()).expect("a few boxes");
    let mut add_at = |at: usize| {
        let field = &mut file[at..at + 4];
        let value = u32::from_be_bytes(field.try_into().expect("four bytes")) + longer;
        field.copy_from_slice(&value.to_be_bytes());
    };
    AROUND.into_iter().for_each(&mut add_at);
    let places: Vec<usize> = fs::read(fixture("untagged-flash.avif"))
        .expect("read the fixture")
        .windows(4)
        .enumerate()
        .filter_map(|(at, bytes)| (bytes == PICTURES.to_be_bytes()).then_some(at))
        .collect();
    assert_eq!(places.len(), 2, "{places:?}");
    places.into_iter().for_each(&mut add_at);
    file.splice(END_OF_ENTRY..END_OF_ENTRY, added);
    fs::write(target, file).expect("write the copy");
}

/// The files of the test below without a profile are sRGB by the rule for untagged images, so only
/// Display P3 shows that the profile is read, and only the notes show that sRGB is stated.
#[test]
fn an_animated_webp_or_avif_is_measured_with_the_colours_of_its_icc_profile() {
    let dir = scratch("an_animated_webp_or_avif_is_measured_with_the_colours_of_its_icc_profile");
    for (chunk, primaries) in [
        (SRGB_PROFILE, "bt709"),
        (SRGB_TABLE_PROFILE, "bt709"),
        (P3_PROFILE, "smpte432"),
    ] {
        let profile = profile_in(chunk);
        let lossless = dir.join("lossless.webp");
        webp_with_profile(&lossless, "untagged-flash-lossless.webp", profile);
        let lossy = dir.join("lossy.webp");
        webp_with_profile(&lossy, "untagged-flash-lossy.webp", profile);
        let general = dir.join("prof.avif");
        avif_with_colours(&general, &[(b"prof", profile)]);
        let restricted = dir.join("ricc.avif");
        avif_with_colours(&restricted, &[(b"rICC", profile)]);

        // What the pictures leave out beside the primaries and the transfer function.
        for (video, matrix, range, left_out) in [
            (&lossless, "rgb", "full", Some("range")),
            (&lossy, "bt601", "limited", None),
            (&restricted, "bt601", "full", Some("matrix")),
            (&general, "bt601", "full", Some("matrix")),
        ] {
            let case = format!("{primaries} in {}", video.display());
            let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);
            assert_eq!(output.status.code(), Some(1), "{case}: {}", stderr(&output));
            let report = json(&output);
            assert_eq!(
                report["video"]["colour"],
                serde_json::json!({
                    "primaries": primaries,
                    "transfer": "iec61966-2-1",
                    "matrix": matrix,
                    "range": range,
                }),
                "{case}"
            );
            let left_out = left_out.map(|tags| {
                format!(
                    "The file does not state its colour {tags}, so seizurecheck took them from its \
                     rule for animated images without colour tags, which reads them as sRGB."
                )
            });
            for rule_set in report["rule_sets"].as_array().expect("a list") {
                let note = rule_set["interpretations"]
                    .as_array()
                    .expect("a list")
                    .iter()
                    .find(|interpretation| interpretation["id"] == "colour-without-a-tag")
                    .map(|interpretation| interpretation["title"].as_str().expect("a title"));
                assert_eq!(note, left_out.as_deref(), "{case}: {}", rule_set["id"]);
            }
        }
    }
}

#[test]
fn an_animated_webp_or_avif_with_an_unsupported_icc_profile_gets_no_verdict() {
    let dir = scratch("an_animated_webp_or_avif_with_an_unsupported_icc_profile_gets_no_verdict");
    let srgb = profile_in(SRGB_PROFILE);
    let linear = profile_in(LINEAR_PROFILE);
    let named = "the image has an unsupported ICC profile named \"cRGB\"";

    let webp = dir.join("linear.webp");
    webp_with_profile(&webp, "untagged-flash-lossless.webp", linear);
    assert_refused_because(&webp, named, "WebP");
    // FFmpeg hands on neither a word about the first file nor a profile of the second.
    let mut file = fs::read(&webp).expect("read the copy");
    file[20] &= !0x20;
    fs::write(&webp, &file).expect("write the copy");
    let unannounced = "the image has an ICC profile, and its header says that it has none";
    assert_refused_because(&webp, unannounced, "an unannounced profile");
    file[20] |= 0x20;
    let length = 8 + linear.len();
    file[30..].rotate_left(length);
    fs::write(&webp, &file).expect("write the copy");
    let after = "the image has an ICC profile, and it stands after the pictures";
    assert_refused_because(&webp, after, "a profile after the pictures");
    for (colours, reason) in [
        (&[(b"prof", linear)][..], named),
        (&[(b"rICC", linear)][..], named),
        (
            &[(b"rICC", srgb), (b"prof", srgb)][..],
            "the file has more than one ICC profile",
        ),
    ] {
        let avif = dir.join("linear.avif");
        avif_with_colours(&avif, colours);
        assert_refused_because(&avif, reason, &format!("{} colr", colours.len()));
    }
}

/// Writes a copy of a video fixture whose sample entry holds a `colr` box for each of `colours`, a type
/// and its data. The `moov` box of the fixture stands after its pictures, so no place in it changes, and
/// its first track is the video.
fn video_with_colours(target: &Path, fixture_name: &str, colours: &[(&[u8; 4], &[u8])]) {
    /// The version, the flags and the count of an `stsd` box.
    const BEFORE_THE_ENTRY: usize = 8;

    let mut file = fs::read(fixture(fixture_name)).expect("read the fixture");
    let size_at = |file: &[u8], at: usize| {
        u32::from_be_bytes(file[at..at + 4].try_into().expect("four bytes"))
    };
    let end_of =
        |file: &[u8], at: usize| at + usize::try_from(size_at(file, at)).expect("a short box");
    let mut around = Vec::new();
    let mut inside = 0..file.len();
    for kind in [b"moov", b"trak", b"mdia", b"minf", b"stbl", b"stsd"] {
        let mut at = inside.start;
        while file[at + 4..at + 8] != *kind {
            at = end_of(&file, at);
            assert!(at < inside.end, "no box {}", kind.escape_ascii());
        }
        around.push(at);
        inside = at + 8..end_of(&file, at);
    }
    around.push(inside.start + BEFORE_THE_ENTRY);
    let end_of_entry = end_of(&file, inside.start + BEFORE_THE_ENTRY);
    let added: Vec<u8> = colours
        .iter()
        .flat_map(|(kind, data)| {
            let length = u32::try_from(12 + data.len()).expect("a short box");
            [&length.to_be_bytes()[..], b"colr", &kind[..], data].concat()
        })
        .collect();
    let longer = u32::try_from(added.len()).expect("a few boxes");
    for at in around {
        let size = size_at(&file, at) + longer;
        file[at..at + 4].copy_from_slice(&size.to_be_bytes());
    }
    file.splice(end_of_entry..end_of_entry, added);
    fs::write(target, file).expect("write the copy");
}

/// The matrix and the range of the two files, which hold no colour tags, come from the rule for videos.
/// The MPEG-2 file states its range.
#[test]
fn a_video_is_measured_with_the_colours_of_its_icc_profile() {
    let dir = scratch("a_video_is_measured_with_the_colours_of_its_icc_profile");
    for (name, left_out) in [
        ("times-flash-before-a-repeat.mp4", "matrix and range"),
        ("timecode-10h-flash.mov", "matrix"),
    ] {
        for (chunk, primaries) in [
            (SRGB_PROFILE, "bt709"),
            (SRGB_TABLE_PROFILE, "bt709"),
            (P3_PROFILE, "smpte432"),
        ] {
            for kind in [b"prof", b"rICC"] {
                let video = dir.join(name);
                video_with_colours(&video, name, &[(kind, profile_in(chunk))]);
                let case = format!("{primaries} in {}, {}", kind.escape_ascii(), name);
                let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);
                let report = json(&output);
                assert_eq!(
                    report["video"]["colour"],
                    serde_json::json!({
                        "primaries": primaries,
                        "transfer": "iec61966-2-1",
                        "matrix": "bt601",
                        "range": "limited",
                    }),
                    "{case}: {}",
                    stderr(&output)
                );
                for rule_set in report["rule_sets"].as_array().expect("a list") {
                    let note = rule_set["interpretations"]
                        .as_array()
                        .expect("a list")
                        .iter()
                        .find(|interpretation| interpretation["id"] == "colour-without-a-tag")
                        .map(|interpretation| interpretation["title"].as_str().expect("a title"))
                        .expect("a note");
                    let start = format!("The file does not state its colour {left_out}, so ");
                    assert!(note.starts_with(&start), "{case}: {note}");
                }
            }
        }
    }
}

#[test]
fn a_video_with_an_icc_profile_that_does_not_settle_its_colours_gets_no_verdict() {
    let dir = scratch("a_video_with_an_icc_profile_that_does_not_settle_its_colours");
    let untagged = "times-flash-before-a-repeat.mp4";
    // Its stream and its `colr` box state BT.709.
    let tagged = "portrait-flash-stored-upright.mp4";
    let [srgb, p3, linear] = [SRGB_PROFILE, P3_PROFILE, LINEAR_PROFILE].map(profile_in);
    let other = "and its container states other colours: ";
    for (name, colours, reason) in [
        (
            untagged,
            &[(b"prof", linear)][..],
            "the video has an unsupported ICC profile named \"cRGB\"",
        ),
        (
            tagged,
            &[(b"rICC", linear)][..],
            "the video has an unsupported ICC profile named \"cRGB\"",
        ),
        (tagged, &[(b"prof", p3)][..], other),
        (tagged, &[(b"prof", srgb)][..], other),
        (
            untagged,
            &[(b"prof", srgb), (b"rICC", srgb)][..],
            "the file has more than one ICC profile",
        ),
    ] {
        let video = dir.join("profile.mp4");
        video_with_colours(&video, name, colours);
        assert_refused_because(&video, reason, name);
    }
}

fn still_with_profile(test: &str, colour: ColourChunks) -> PathBuf {
    let path = scratch(test).join("profile.png");
    let mut still = Apng::create_stating(&path, 160, 96, 1, 10, 0, colour);
    still.push(&Picture::filled(160, 96, GREY));
    still.finish();
    path
}

#[test]
fn a_still_png_states_its_colours_with_an_icc_profile() {
    use seizurecheck_core::colour::{Primaries, Transfer};
    use seizurecheck_decode::VideoFile;

    let test = "a_still_png_states_its_colours_with_an_icc_profile";
    for (colour, primaries) in [
        (
            ColourChunks::Chunks(&[(b"iCCP", SRGB_PROFILE)]),
            Primaries::Bt709,
        ),
        (
            ColourChunks::Chunks(&[(b"iCCP", P3_PROFILE)]),
            Primaries::P3D65,
        ),
    ] {
        let video = VideoFile::open(still_with_profile(test, colour)).expect("a still PNG");
        assert_eq!(video.info().tagged.primaries, Some(primaries));
        assert_eq!(video.info().tagged.transfer, Some(Transfer::Srgb));
    }
}

#[test]
fn the_refusal_explains_why_the_png_icc_profile_cannot_be_used() {
    let test = "the_refusal_explains_why_the_png_icc_profile_cannot_be_used";
    for (colour, reason) in [
        (
            ColourChunks::Chunks(&[(b"iCCP", LINEAR_PROFILE)]),
            "the PNG has an unsupported ICC profile named \"sRGB\"",
        ),
        (
            ColourChunks::Chunks(&[(b"iCCP", ONE_BYTE_PROFILE), (b"gAMA", GAMMA_OF_2_2_DATA)]),
            "the PNG has an unsupported ICC profile named \"x\"",
        ),
        (
            ColourChunks::Chunks(&[(b"iCCP", LINEAR_PROFILE), (b"iCCP", SRGB_PROFILE)]),
            "the PNG has more than one iCCP chunk before its picture data",
        ),
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 13, 0]), (b"iCCP", SRGB_PROFILE)]),
            "the cICP chunk of the PNG holds 3 bytes, where a colour description takes 4",
        ),
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 13, 0, 1, 0]), (b"iCCP", SRGB_PROFILE)]),
            "the cICP chunk of the PNG holds 5 bytes, where a colour description takes 4",
        ),
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 13, 1, 1]), (b"iCCP", SRGB_PROFILE)]),
            "the cICP chunk of the PNG states matrix 1, where PNG requires the identity matrix (0)",
        ),
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 13, 0, 2]), (b"iCCP", SRGB_PROFILE)]),
            "the cICP chunk of the PNG states range 2, where PNG allows only 0 or 1",
        ),
        (
            ColourChunks::Chunks(&[
                (b"cICP", &[12, 13, 0, 1]),
                (b"iCCP", SRGB_PROFILE),
                (b"cICP", &[1, 13, 0, 1]),
            ]),
            "the PNG has more than one cICP chunk before its picture data",
        ),
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 2, 0, 1]), (b"iCCP", SRGB_PROFILE)]),
            "the cICP chunk leaves the colour description incomplete and FFmpeg withholds the \
             ICC profile named \"sRGB\"",
        ),
    ] {
        assert_refused_because(&still_with_profile(test, colour), reason, "still");
        assert_refused_because(
            &video_between_greys(test, [0, 94], colour),
            reason,
            "animated",
        );
    }
}

/// A `cICP` chunk comes before a `gAMA` chunk, also where it states no transfer function (code
/// 2) or one FFmpeg does not know (code 200). FFmpeg then gives the frames no transfer tag, and
/// Chromium goes on to the `gAMA` chunk when it cannot use the `cICP` chunk. So the gamma stands,
/// also the 45,455 that FFmpeg has a tag for when the chunk stands alone, and the file is
/// measured with its power and on the sRGB curve. The grey 80 counts against black at 1 / 1.8
/// and on no display of 45,455.
#[test]
fn a_cicp_chunk_without_a_transfer_function_leaves_the_stated_gamma_in_place() {
    let test = "a_cicp_chunk_without_a_transfer_function_leaves_the_stated_gamma_in_place";
    for (colour, transfer, verdict) in [
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 2, 0, 1]), (b"gAMA", GAMMA_OF_1_8)]),
            "png-gamma-0.55556",
            "fail",
        ),
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 200, 0, 1]), (b"gAMA", GAMMA_OF_1_8)]),
            "png-gamma-0.55556",
            "fail",
        ),
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 2, 0, 1]), (b"gAMA", GAMMA_OF_2_2_DATA)]),
            "png-gamma-0.45455",
            "pass",
        ),
    ] {
        let (_, report) = flash_between_greys(test, [0, 80], colour);
        assert_eq!(
            report["video"]["colour"]["transfer"], transfer,
            "{colour:?}"
        );
        assert_eq!(
            verdicts(&report, &BT1886_RULE_SETS),
            [verdict; 4],
            "{colour:?}"
        );
        assert_eq!(
            rule_set(&report, "itu-r-bt1702-3")["also_measured_with"],
            serde_json::json!([sdr_model("srgb")]),
            "{colour:?}"
        );
    }
}

/// A `cICP` chunk that names a display gamma of 2.2 comes before a `gAMA` chunk of 1 / 1.8, so
/// the file states the display gamma, as FFmpeg's tag says, and is measured on that display and
/// on a television. The grey 80 counts on neither.
#[test]
fn a_cicp_chunk_that_names_a_display_gamma_takes_the_place_of_the_gamma() {
    let (_, report) = flash_between_greys(
        "a_cicp_chunk_that_names_a_display_gamma_takes_the_place_of_the_gamma",
        [0, 80],
        ColourChunks::Chunks(&[(b"cICP", CICP_GAMMA_2_2), (b"gAMA", GAMMA_OF_1_8)]),
    );

    assert_eq!(report["video"]["colour"]["transfer"], "bt470m");
    assert_eq!(verdicts(&report, &BT1886_RULE_SETS), ["pass"; 4]);
    assert_eq!(
        rule_set(&report, "itu-r-bt1702-3")["also_measured_with"],
        serde_json::json!([sdr_model("bt1886")])
    );
}

/// A gamma takes four bytes. FFmpeg reads the first four bytes of a longer `gAMA` chunk, here
/// 45,455, and takes a shorter one as 0, and libpng passes over both.
#[test]
fn a_png_with_a_gama_chunk_that_is_not_four_bytes_long_gets_no_verdict() {
    let test = "a_png_with_a_gama_chunk_that_is_not_four_bytes_long_gets_no_verdict";
    for (colour, length) in [
        (
            ColourChunks::Chunks(&[(b"gAMA", &[0, 0, 0xb1, 0x8f, 7])]),
            5,
        ),
        (ColourChunks::Chunks(&[(b"gAMA", &[0, 0xb1, 0x8f])]), 3),
    ] {
        let video = video_between_greys(test, [0, 80], colour);
        assert_refused_because(
            &video,
            &format!("the gAMA chunk of the PNG holds {length} bytes, where a gamma takes 4"),
            &format!("{colour:?}"),
        );
    }
}

/// The PNG specification allows one `gAMA` chunk. With two, FFmpeg reads the last and libpng
/// the first, so the transfer tag of the frames says nothing about what a browser shows.
#[test]
fn a_png_with_two_gama_chunks_gets_no_verdict() {
    let test = "a_png_with_two_gama_chunks_gets_no_verdict";
    for colour in [
        ColourChunks::Chunks(&[(b"gAMA", GAMMA_OF_1_8), (b"gAMA", GAMMA_OF_2_2_DATA)]),
        ColourChunks::Chunks(&[(b"gAMA", GAMMA_OF_2_2_DATA), (b"gAMA", GAMMA_OF_1_8)]),
        ColourChunks::Chunks(&[(b"gAMA", GAMMA_OF_2_2_DATA), (b"gAMA", GAMMA_OF_2_2_DATA)]),
    ] {
        let video = video_between_greys(test, [0, 80], colour);
        assert_refused_because(
            &video,
            "the PNG has more than one gAMA chunk before its picture data",
            &format!("{colour:?}"),
        );
    }

    // A still picture, which FFmpeg reads with another reader and decoder.
    let still = scratch(test).join("still.png");
    let colour = ColourChunks::Chunks(&[(b"gAMA", GAMMA_OF_1_8), (b"gAMA", GAMMA_OF_2_2_DATA)]);
    let mut picture = Apng::create_stating(&still, 160, 96, 1, 10, 0, colour);
    picture.push(&Picture::filled(160, 96, GREY));
    picture.finish();
    assert_eq!(colour_chunks(&still).0, ["gAMA", "gAMA"]);
    assert!(chunks(&still).iter().all(|(kind, _)| kind != "acTL"));
    assert_refused_because(
        &still,
        "the PNG has more than one gAMA chunk before its picture data",
        "a still picture",
    );
}

/// On a display with a gamma of 2.2 and white at 200 cd/m2 the grey 89 is 19.74 cd/m2 and the
/// grey 90 is 20.23 cd/m2, so a flash from black counts from 90 on. On the BT.1886 display it
/// would count from 98 on. Ofcom's curve, which SDR video shares, has black at 0.07 cd/m2 and
/// puts the grey 85 at 19.98 cd/m2 and 86 at 20.46 cd/m2, so there the flash counts from 86 on.
#[test]
fn a_stated_gamma_of_2_2_counts_a_flash_from_black_at_the_grey_90_and_ofcom_s_curve_at_86() {
    let test = "a_stated_gamma_of_2_2_puts_the_flash_limit_between_two_greys";
    let report = |level| {
        report_of_black_against_grey(
            test,
            level,
            ColourChunks::Chunks(&[(b"cICP", CICP_GAMMA_2_2)]),
        )
    };

    assert_eq!(verdicts(&report(89), &BT1886_RULE_SETS), ["pass"; 4]);
    assert_eq!(verdicts(&report(90), &BT1886_RULE_SETS), ["fail"; 4]);
    assert_eq!(verdicts(&report(85), &OFCOM_TABLE_RULE_SETS), ["pass"; 2]);
    assert_eq!(verdicts(&report(86), &OFCOM_TABLE_RULE_SETS), ["fail"; 2]);
}

/// The report of a file that states a display gamma of 2.2 names that transfer function by
/// FFmpeg's name for code 4, the model each verdict was measured with, and the interpretation
/// behind the model. The rule sets that measure SDR video on the BT.1886 display measure the file
/// on that display of a television as well, and list its interpretation after the stated one's.
#[test]
fn a_stated_gamma_of_2_2_is_reported_with_its_model_under_each_rule_set() {
    let report = report_of_black_against_grey(
        "a_stated_gamma_of_2_2_is_reported_with_its_model_under_each_rule_set",
        94,
        ColourChunks::Chunks(&[(b"cICP", CICP_GAMMA_2_2)]),
    );

    assert_eq!(report["video"]["colour"]["transfer"], "bt470m");
    for id in BT1886_RULE_SETS {
        let entry = rule_set(&report, id);
        assert_eq!(
            entry["photometric_model"],
            serde_json::json!({ "curve": "gamma22", "peak_cd_m2": 200, "stated_gamma": null }),
            "{id}"
        );
        // The Trace proposal names the BT.1886 display for SDR television itself, and lists the
        // reading that the television's signal is SDR television.
        let expected: &[&str] = if id == "trace-2024" {
            &[
                "gamma-2-2-content-on-a-gamma-2-2-display",
                "sdr-video-is-television-on-a-bt1886-display",
            ]
        } else {
            &[
                "gamma-2-2-content-on-a-gamma-2-2-display",
                "sdr-video-on-a-bt1886-display",
            ]
        };
        assert_eq!(display_interpretations(entry), expected, "{id}");
    }
    for id in OFCOM_TABLE_RULE_SETS {
        let entry = rule_set(&report, id);
        assert_eq!(
            entry["photometric_model"],
            serde_json::json!({ "curve": "ofcom_table", "peak_cd_m2": 200, "stated_gamma": null }),
            "{id}"
        );
        assert_eq!(
            display_interpretations(entry),
            ["gamma-2-2-content-on-the-ofcom-table"],
            "{id}"
        );
    }
}

/// The data of a `cICP` chunk that states BT.709 primaries, ITU-T H.273 transfer code 4, an
/// assumed display gamma of 2.2, R'G'B' and full range. FFmpeg tags the frames with code 4.
const CICP_GAMMA_2_2: &[u8] = &[1, 4, 0, 1];

/// The same with transfer code 5, an assumed display gamma of 2.8.
const CICP_GAMMA_2_8: &[u8] = &[1, 5, 0, 1];

/// The rule sets whose texts count a change only while its darker state is below 160 cd/m2.
const BELOW_160_RULE_SETS: [&str; 2] = ["itu-r-bt1702-3", "wcag-2-2-sc-2-3-1"];

/// The photometric model with `curve` and white at 200 cd/m2, as the JSON report writes it.
fn sdr_model(curve: &str) -> Value {
    serde_json::json!({ "curve": curve, "peak_cd_m2": 200, "stated_gamma": null })
}

/// The `measured_with` of each failure of the entry `id` of `report`, in the report's order.
fn failures_measured_with(report: &Value, id: &str) -> Vec<Value> {
    rule_set(report, id)["failures"]
        .as_array()
        .expect("a list of failures")
        .iter()
        .map(|failure| failure["measured_with"].clone())
        .collect()
}

/// A file that states a display gamma of 2.2 reaches a viewer on two displays: one that follows
/// the tag, and a television, which shows every SDR signal through the BT.1886 display, a 2.4
/// power. On the television the grey 232 is 159.41 cd/m2 and the grey 233 is 161.06 cd/m2; at
/// the 2.2 power the file states they are 162.45 and 163.99 cd/m2. ITU-R and WCAG count a
/// change from white (200 cd/m2) only while the darker state is below 160 cd/m2, so a flash
/// between 232 and white is a transition on the television alone, and a flash between 233 and
/// white on neither display. See <https://github.com/martinfrancois/seizurecheck/issues/494>.
#[test]
fn a_stated_display_gamma_of_2_2_is_also_measured_on_a_television() {
    let test = "a_stated_display_gamma_of_2_2_is_also_measured_on_a_television";
    let colour = ColourChunks::Chunks(&[(b"cICP", CICP_GAMMA_2_2)]);
    let (_, fails) = flash_between_greys(test, [232, 255], colour);
    let (_, passes) = flash_between_greys(test, [233, 255], colour);

    assert_eq!(fails["video"]["colour"]["transfer"], "bt470m");
    assert_eq!(verdicts(&fails, &BELOW_160_RULE_SETS), ["fail"; 2]);
    assert_eq!(verdicts(&passes, &BELOW_160_RULE_SETS), ["pass"; 2]);
    for id in BT1886_RULE_SETS {
        let entry = rule_set(&fails, id);
        assert_eq!(entry["photometric_model"], sdr_model("gamma22"), "{id}");
        assert_eq!(
            entry["also_measured_with"],
            serde_json::json!([sdr_model("bt1886")]),
            "{id}"
        );
        assert!(
            interpretation_ids(entry)
                .contains(&"stated-display-gamma-also-on-a-television".to_owned()),
            "{id}"
        );
    }
    for id in BELOW_160_RULE_SETS {
        let measured_with = failures_measured_with(&fails, id);
        assert!(!measured_with.is_empty(), "{id}");
        assert!(
            measured_with
                .iter()
                .all(|model| *model == sdr_model("bt1886")),
            "{id}: {measured_with:?}"
        );
    }
    // The Trace proposal and NHK/JBA also count a contrast from 160 cd/m2 on, so the flash fails
    // them on both displays, and each failure names its own.
    for id in ["trace-2024", "nhk-jba-2020"] {
        let measured_with = failures_measured_with(&fails, id);
        assert!(measured_with.contains(&sdr_model("gamma22")), "{id}");
        assert!(measured_with.contains(&sdr_model("bt1886")), "{id}");
    }
    // Ofcom's curve stands for both displays, so these rule sets measure the file once.
    for id in OFCOM_TABLE_RULE_SETS {
        let entry = rule_set(&fails, id);
        assert_eq!(entry["photometric_model"], sdr_model("ofcom_table"), "{id}");
        assert_eq!(entry["also_measured_with"], serde_json::json!([]), "{id}");
        assert!(
            failures_measured_with(&fails, id)
                .iter()
                .all(Value::is_null),
            "{id}"
        );
    }
}

/// A file that states a display gamma of 2.8 reaches a viewer that follows the tag, such as
/// Chromium, and a television. At the 2.8 power the grey 235 is 159.11 cd/m2 and the grey 236
/// 161.02 cd/m2; on the television's 2.4 power they are 164.40 and 166.08 cd/m2. So a flash
/// between 235 and white fails ITU-R and WCAG on the display the file states alone, and a flash
/// between 236 and white passes both.
#[test]
fn a_stated_display_gamma_of_2_8_is_measured_with_that_power_and_on_a_television() {
    let test = "a_stated_display_gamma_of_2_8_is_measured_with_that_power_and_on_a_television";
    let colour = ColourChunks::Chunks(&[(b"cICP", CICP_GAMMA_2_8)]);
    let (_, fails) = flash_between_greys(test, [235, 255], colour);
    let (_, passes) = flash_between_greys(test, [236, 255], colour);

    assert_eq!(fails["video"]["colour"]["transfer"], "bt470bg");
    assert_eq!(verdicts(&fails, &BELOW_160_RULE_SETS), ["fail"; 2]);
    assert_eq!(verdicts(&passes, &BELOW_160_RULE_SETS), ["pass"; 2]);
    for id in BT1886_RULE_SETS {
        let entry = rule_set(&fails, id);
        assert_eq!(entry["photometric_model"], sdr_model("gamma28"), "{id}");
        assert_eq!(
            entry["also_measured_with"],
            serde_json::json!([sdr_model("bt1886")]),
            "{id}"
        );
        assert!(
            display_interpretations(entry)
                .contains(&"gamma-2-8-content-on-a-gamma-2-8-display".to_owned()),
            "{id}"
        );
    }
    for id in BELOW_160_RULE_SETS {
        let measured_with = failures_measured_with(&fails, id);
        assert!(!measured_with.is_empty(), "{id}");
        assert!(
            measured_with
                .iter()
                .all(|model| *model == sdr_model("gamma28")),
            "{id}: {measured_with:?}"
        );
    }
    for id in OFCOM_TABLE_RULE_SETS {
        let entry = rule_set(&fails, id);
        assert_eq!(entry["photometric_model"], sdr_model("ofcom_table"), "{id}");
        assert_eq!(entry["also_measured_with"], serde_json::json!([]), "{id}");
        assert_eq!(
            display_interpretations(entry),
            ["gamma-2-8-content-on-the-ofcom-table"],
            "{id}"
        );
    }
}

/// A flash that fails today on the display the file states still fails, and the summary names
/// the display each failure was measured on. Black against the grey 94 is 22.3 cd/m2 at the
/// 2.2 power the file states and 18.2 cd/m2 on a television, so it fails on the first alone.
#[test]
fn the_summary_names_the_display_of_each_failure_of_a_file_measured_on_two() {
    let video = video_between_greys(
        "the_summary_names_the_display_of_each_failure_of_a_file_measured_on_two",
        [0, 94],
        ColourChunks::Chunks(&[(b"cICP", CICP_GAMMA_2_2)]),
    );

    let output = seizurecheck(["--no-html".as_ref(), video.as_os_str()]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = stdout(&output);
    assert!(
        labelled_values(&summary, "Note").contains(
            &"Measured on the display the file states, a gamma of 2.2, and on the BT.1886 \
              display of a television; a rule set fails when either fails."
                .to_owned()
        ),
        "{summary}"
    );
    let (_, words) = row_of(&summary, "WCAG 2.2 SC 2.3.1", "luminance flashes");
    assert!(
        words.starts_with("luminance flashes on a display with a gamma of 2.2:"),
        "{summary}"
    );
    assert!(!summary.contains("on a BT.1886 display"), "{summary}");
}

/// The case of <https://github.com/martinfrancois/seizurecheck/issues/494> as a television
/// signal: full-range Y'CbCr greys that flash five times a second for three seconds. Tagged
/// with code 4, the greys 232 and 255 fail ITU-R and WCAG on the television alone; tagged with
/// code 5, the greys 235 and 255 fail them at the 2.8 power alone, 159.11 against 164.40 cd/m2
/// on the television.
#[test]
fn a_ycbcr_file_that_states_a_display_gamma_fails_on_the_display_that_counts_its_flash() {
    let directory = scratch(
        "a_ycbcr_file_that_states_a_display_gamma_fails_on_the_display_that_counts_its_flash",
    );
    for (transfer, dark, counted_on) in [(4, 232, "bt1886"), (5, 235, "gamma28")] {
        let video = directory.join(format!("code-{transfer}.mkv"));
        let lumas: Vec<u8> = (0..30)
            .map(|index| if index % 2 == 0 { dark } else { 255 })
            .collect();
        write_ycbcr_greys(&video, (160, 96), 10, &lumas, transfer);

        let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);

        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        let report = json(&output);
        assert_eq!(
            report["video"]["colour"]["range"], "full",
            "code {transfer}"
        );
        assert_eq!(
            verdicts(&report, &BELOW_160_RULE_SETS),
            ["fail"; 2],
            "code {transfer}"
        );
        for id in BELOW_160_RULE_SETS {
            let measured_with = failures_measured_with(&report, id);
            assert!(!measured_with.is_empty(), "code {transfer} {id}");
            assert!(
                measured_with
                    .iter()
                    .all(|model| *model == sdr_model(counted_on)),
                "code {transfer} {id}: {measured_with:?}"
            );
        }
    }
}

/// All fifteen woven frames are identical. The two fields of each give five flashes a second.
#[test]
fn interlaced_gamma_counts_the_flash_on_the_display_that_sees_it() {
    for (transfer, counted_on) in [(4, "bt1886"), (5, "gamma28")] {
        let video = fixture(&format!("h264-field-gamma-{transfer}.mp4"));
        let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);
        let report = json(&output);
        assert_eq!(
            report["presentation"]["samples"],
            30,
            "code {transfer}: {} {}",
            report["not_covered"],
            stderr(&output)
        );
        assert_eq!(
            output.status.code(),
            Some(1),
            "code {transfer}: {}",
            stderr(&output)
        );
        for id in BELOW_160_RULE_SETS {
            let result = rule_set(&report, id);
            assert_eq!(result["verdict"], "fail", "code {transfer} {id}");
            assert_eq!(
                result["verdict_under_lenient_readings"],
                if transfer == 4 { "pass" } else { "fail" }
            );
            let locations = report["presentation"]["failures"].as_array().unwrap();
            let location = locations.iter().find(|f| f["rule_set"] == id).unwrap();
            assert_eq!(location["first"]["sample"], 7);
            assert_eq!(location["first"]["picture"], 3);
            assert_eq!(location["last"]["sample"], 29);
            assert_eq!(location["last"]["picture"], 14);
            let failures = result["failures"].as_array().unwrap();
            assert_eq!(failures.len(), 1);
            for failure in failures {
                assert_eq!(failure["kind"], "luminance_flash");
                assert_eq!(failure["found_in"], "fields");
                assert_eq!(failure["measured_with"], sdr_model(counted_on));
            }
        }
    }
}

/// The case of <https://github.com/martinfrancois/seizurecheck/issues/473>: the whole frame
/// changes every 3 frames at 25 frames a second for 3 seconds between full-range black and the
/// grey 92, 0.361 of the range. Tagged BT.709, the grey is 17.32 cd/m2 on the BT.1886 display the
/// Trace proposal names for SDR television, so the proposal passes the file, and both reports
/// name the reading that the file is SDR television. Tagged sRGB, the grey is 21.40 cd/m2 on the
/// sRGB curve, over the 20 cd/m2 the proposal asks for, so it fails, and neither names it.
#[test]
fn a_trace_verdict_on_bt709_video_names_its_television_reading() {
    const TELEVISION: &str = "sdr-video-is-television-on-a-bt1886-display";
    let directory = scratch("a_trace_verdict_on_bt709_video_names_its_television_reading");
    let lumas: Vec<u8> = (0..75)
        .map(|index| if index / 3 % 2 == 0 { 0 } else { 92 })
        .collect();
    for (transfer, exit_code, verdict, named) in [(1, 0, "pass", true), (13, 1, "fail", false)] {
        let video = directory.join(format!("code-{transfer}.mkv"));
        let html_path = directory.join(format!("code-{transfer}.html"));
        write_ycbcr_greys(&video, (160, 96), 25, &lumas, transfer);

        let output = seizurecheck([
            "--rule-set".as_ref(),
            "trace-2024".as_ref(),
            "--json".as_ref(),
            "-".as_ref(),
            "--html".as_ref(),
            html_path.as_os_str(),
            video.as_os_str(),
        ]);

        assert_eq!(
            output.status.code(),
            Some(exit_code),
            "code {transfer}: {}",
            stderr(&output)
        );
        let report = json(&output);
        let entry = rule_set(&report, "trace-2024");
        assert_eq!(entry["verdict"], verdict, "code {transfer}");
        assert_eq!(
            interpretation_ids(entry).contains(&TELEVISION.to_owned()),
            named,
            "code {transfer}"
        );
        let html = fs::read_to_string(&html_path).expect("the HTML report exists");
        assert_eq!(html.contains(TELEVISION), named, "code {transfer}");
    }
}

#[test]
fn every_rule_set_is_reported_in_seizurecheck_s_order_once() {
    let video = flashing_video();

    let all = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);
    let two = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        "--rule-set".as_ref(),
        "ofcom-2017,itu-r-bt1702-3".as_ref(),
        "--rule-set".as_ref(),
        "ofcom-2017".as_ref(),
        video.as_os_str(),
    ]);

    assert_eq!(
        rule_set_ids(&json(&all)),
        [
            "wcag-2-2-sc-2-3-1",
            "trace-2024",
            "iso-9241-391-2016",
            "itu-r-bt1702-3",
            "ofcom-2017",
            "nhk-jba-2020"
        ]
    );
    assert_eq!(rule_set_ids(&json(&two)), ["itu-r-bt1702-3", "ofcom-2017"]);
}

#[test]
fn a_failure_carries_its_measurements_area_and_the_lower_bound() {
    let video = flashing_video();

    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);

    let report = json(&output);
    let itu = rule_set(&report, "itu-r-bt1702-3");
    assert_eq!(itu["name"], "ITU-R BT.1702-3");
    assert_eq!(itu["kind"], "standard");
    assert_eq!(itu["verdict"], "fail");
    assert_eq!(itu["window"], Value::Null);
    assert_eq!(itu["transition_counts_scope"], "whole_video");
    assert_eq!(
        itu["count_limits"],
        serde_json::json!([
            { "kind": "luminance_flash", "limit": 6, "effect": "fails" },
            { "kind": "red_flash", "limit": 6, "effect": "fails" },
        ])
    );
    let failure = &itu["failures"][0];
    assert_eq!(failure["kind"], "luminance_flash");
    assert_eq!(failure["clause"], "Annex 1, Guideline 1");
    assert_eq!(
        failure["measurements"],
        serde_json::json!([{
            "quantity": "transitions_in_one_second",
            "measured": 20,
            "lower_bound": false,
            "limit": 6,
            "comparison": "more_than",
        }])
    );
    assert_eq!(failure["area"]["pixels"], 2304);
    assert_eq!(
        failure["area"]["region"],
        serde_json::json!({ "type": "whole_frame" })
    );
    assert_eq!(failure["area"]["region_pixels"], 2304);
    assert_eq!(failure["area"]["share"], 1);
    assert_eq!(failure["area"]["limit"], 0.25);
    assert_eq!(failure["area"]["comparison"], "more_than");
    assert_eq!(failure["rests_on_interpretation"], false);
    let stretches = itu["transition_counts"].as_array().expect("a list");
    assert_eq!(
        stretches
            .iter()
            .map(|stretch| stretch["count"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        (1..=20).collect::<Vec<_>>()
    );
    assert_eq!(stretches[6]["start"], failure["start"]);
    assert!(stretches.iter().all(|stretch| {
        stretch["kind"] == "luminance_flash" && stretch["lower_bound"] == false
    }));

    let trace = rule_set(&report, "trace-2024");
    assert_eq!(trace["kind"], "proposal");
    assert_eq!(trace["failures"][0]["area"]["limit"], 0);
    let iso = rule_set(&report, "iso-9241-391-2016");
    assert_eq!(iso["name"], "ISO 9241-391:2016");
    assert_eq!(iso["kind"], "standard");
}

#[test]
fn a_rule_set_with_windows_gives_its_window_and_the_share_of_it() {
    let video = flashing_video();

    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        video.as_os_str(),
    ]);

    let report = json(&output);
    let wcag = rule_set(&report, "wcag-2-2-sc-2-3-1");
    // 341 by 256 CSS pixels on a 1920 by 1080 display, scaled to a frame of 64 by 36 by 1/30:
    // a field of 11.37 by 8.53 pixels, 96.996 in all, in a window of 12 by 9 that holds every
    // pixel the field reaches into. The whole window flashes. The limit, more than a quarter of
    // the field's 96 whole pixels, is 24 of the window's 108.
    assert_eq!(
        wcag["window"],
        serde_json::json!({ "width": 12, "height": 9, "field_pixels": 96 })
    );
    let area = &wcag["failures"][0]["area"];
    assert_eq!(area["region"]["type"], "window");
    assert_eq!(area["region_pixels"], 108);
    assert_eq!(area["pixels"], 108);
    assert_eq!(area["share"], 1);
    assert_eq!(area["limit"], 24.0 / 108.0);
}

/// The Trace Center 2024 proposal tests the area of each transition before it counts it, so a
/// failure of it has no area limit: any pixel over the count fails, and the summary says so in
/// place of "max 0%".
#[test]
fn a_trace_failure_says_that_any_pixel_over_the_count_fails() {
    let video = flashing_video();

    let output = seizurecheck([
        "--no-html".as_ref(),
        "--rule-set".as_ref(),
        "trace-2024".as_ref(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = stdout(&output);
    let (_, words) = row_of(&summary, "Trace 2024 proposal", "luminance flashes");
    assert!(
        words.contains(" of the frame (any pixel over the count fails)"),
        "{summary}"
    );
    assert!(!summary.contains("max 0%"), "{summary}");
}

#[test]
fn a_window_larger_than_its_field_reads_the_limit_the_field_sets() {
    let video = flashing_video();

    let output = seizurecheck([
        "--no-html".as_ref(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        video.as_os_str(),
    ]);

    let summary = stdout(&output);
    let (_, words) = row_of(&summary, "WCAG 2.2 SC 2.3.1", "luminance flashes");
    assert!(
        words.contains(", 100% of a 12×9 px window (max 22.222222%)"),
        "{summary}"
    );
}

/// The evidence notes are in the HTML and JSON reports only, under each rule set, where a reader
/// sees which limit each is about.
#[test]
fn the_evidence_notes_are_in_the_reports_and_not_in_the_summary() {
    let directory = scratch("the_evidence_notes_are_in_the_reports_and_not_in_the_summary");
    let video = flashing_video();

    let output = seizurecheck_in(&directory, [video.as_os_str()]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(!stdout(&output).contains("Evidence"), "{}", stdout(&output));
    let html = fs::read_to_string(directory.join("flashing.apng.seizurecheck.html"))
        .expect("the automatic HTML report exists");
    assert!(html.contains("<h3>Evidence behind the limits</h3>"));
}

#[test]
fn every_rule_set_lists_its_evidence_notes() {
    let video = flashing_video();

    let report = json(&seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        video.as_os_str(),
    ]));

    for entry in report["rule_sets"].as_array().expect("a list") {
        assert_eq!(
            entry["evidence_notes"][0]["id"], "red-distance-has-thin-evidence",
            "{}",
            entry["id"]
        );
    }
}

#[test]
fn a_stated_viewing_condition_is_recorded() {
    let video = flashing_video();

    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        "--screen".as_ref(),
        "23in".as_ref(),
        "--distance".as_ref(),
        "71.1cm".as_ref(),
        video.as_os_str(),
    ]);
    let sides = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        "--screen".as_ref(),
        "50.9x28.6cm".as_ref(),
        "--distance".as_ref(),
        "711mm".as_ref(),
        video.as_os_str(),
    ]);
    let range = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        "--screen".as_ref(),
        "509x286mm".as_ref(),
        "--distance".as_ref(),
        "50cm..1.5m".as_ref(),
        video.as_os_str(),
    ]);
    let default = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);

    // 23 inches are 584.2 mm. A 64 by 36 frame has the shape 16:9, so its picture is 584.2 mm
    // times 64 / sqrt(64^2 + 36^2) = 509.1744 mm wide and 286.4106 mm high, each rounded up to
    // a micrometre.
    assert_eq!(
        json(&output)["viewing_condition"],
        serde_json::json!({
            "source": "stated",
            "screen": "23in",
            "screen_diagonal_mm": 584.2,
            "screen_width_mm": 509.175,
            "screen_height_mm": 286.411,
            "distance": "71.1cm",
            "viewing_distance_mm": 711,
            "farthest_viewing_distance_mm": null,
        })
    );
    assert_eq!(
        json(&sides)["viewing_condition"],
        serde_json::json!({
            "source": "stated",
            "screen": "50.9x28.6cm",
            "screen_diagonal_mm": null,
            "screen_width_mm": 509,
            "screen_height_mm": 286,
            "distance": "711mm",
            "viewing_distance_mm": 711,
            "farthest_viewing_distance_mm": null,
        })
    );
    assert_eq!(
        json(&range)["viewing_condition"],
        serde_json::json!({
            "source": "stated",
            "screen": "509x286mm",
            "screen_diagonal_mm": null,
            "screen_width_mm": 509,
            "screen_height_mm": 286,
            "distance": "50cm..1.5m",
            "viewing_distance_mm": 500,
            "farthest_viewing_distance_mm": 1500,
        })
    );
    assert_eq!(
        json(&default)["viewing_condition"],
        serde_json::json!({
            "source": "default",
            "display_width_css_px": 1920,
            "display_height_css_px": 1080,
            "pattern_nearest_viewing_distance_picture_heights": 3,
            "pattern_farthest_viewing_distance_picture_heights": 9,
        })
    );
}

/// A white band across the whole width of a black 1920 by 1080 frame, shown on every second
/// frame at 10 frames per second: 5 flashes a second for 1.2 s.
fn flashing_band(rows: u32) -> PathBuf {
    let path = shared_dir().join(format!("band-{rows}-rows.apng"));
    let black = Picture::filled(1920, 1080, BLACK);
    let band = black.clone().with_rectangle((0, 500, 1920, rows), WHITE);
    write_apng(&path, 10, alternating(&black, &band, 12).iter());
    path
}

fn wide_band_video() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| flashing_band(96))
}

fn narrow_band_video() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| flashing_band(84))
}

/// The WCAG verdict, window and failures of a run with `options`, clipped to the single 1.2 s
/// pass of the band animation so the APNG loop tail is not re-analysed.
fn wcag_band(video: &Path, options: &[&str]) -> (Value, Value, Value) {
    let mut arguments: Vec<&std::ffi::OsStr> = [
        "--json",
        "-",
        "--rule-set",
        "wcag-2-2-sc-2-3-1",
        "--to",
        "1.2",
    ]
    .iter()
    .chain(options)
    .map(std::ffi::OsStr::new)
    .collect();
    arguments.push(video.as_os_str());
    let report = json(&seizurecheck(arguments));
    let wcag = rule_set(&report, "wcag-2-2-sc-2-3-1");
    (
        wcag["verdict"].clone(),
        wcag["window"].clone(),
        wcag["failures"].clone(),
    )
}

/// The flashing pixels and the window of the only failure.
fn only_area(failures: &Value) -> (Value, Value) {
    assert_eq!(failures.as_array().map(Vec::len), Some(1), "{failures}");
    let area = &failures[0]["area"];
    (area["pixels"].clone(), area["region"].clone())
}

/// A window of `size` whose top left corner is at `y` on the left edge of the frame.
fn window_at(y: u32, (width, height, _): (u32, u32, u64)) -> Value {
    serde_json::json!({ "type": "window", "x": 0, "y": y, "width": width, "height": height })
}

/// A window and its field as the report gives them.
fn size((width, height, field_pixels): (u32, u32, u64)) -> Value {
    serde_json::json!({ "width": width, "height": height, "field_pixels": field_pixels })
}

/// The display of 96 pixels per inch that WCAG's CSS pixel stands for: 1920 by 1080 pixels on
/// 508 by 286 mm, seen from 711 mm. Under WCAG technique G176 its 10 by 7.5 degree field is
/// 0.1745 and 0.1309 times 711 mm, 468.9 by 351.8 pixels of the frame, 164,948.9 in all, in a
/// window of 469 by 352, and a quarter of it is 41,237.2 pixels. A full-width band covers 469
/// pixels of each of its rows, so 87 rows pass and 88 fail. By default the window is 341 by 256
/// and a band over 64 rows fails. The band covers rows 500 on, so the first window in row order
/// that holds all its rows starts on row 500 + rows - height.
const STATED_96_PPI: [&str; 4] = ["--screen", "508x286mm", "--distance", "711mm"];
const STATED_RECTANGLE: (u32, u32, u64) = (469, 352, 164_948);
const DEFAULT_BLOCK: (u32, u32, u64) = (341, 256, 87_296);

#[test]
fn equal_field_areas_keep_the_window_that_held_all_nine_flashing_pixels() {
    let path = scratch("equal_field_areas").join("square.apng");
    let black = Picture::filled(192, 108, BLACK);
    let square = black.clone().with_rectangle((0, 0, 3, 3), WHITE);
    write_apng(&path, 10, alternating(&black, &square, 12).iter());

    // Both WCAG fields round to five pixels. Only the second window holds all nine.
    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--to".as_ref(),
        "1.2".as_ref(),
        "--screen".as_ref(),
        "1920x1080mm".as_ref(),
        "--distance".as_ref(),
        "150mm".as_ref(),
        path.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let report = json(&output);
    let wcag = rule_set(&report, "wcag-2-2-sc-2-3-1");
    assert_eq!(wcag["verdict"], "fail");
    assert_eq!(wcag["window"], size((3, 2, 5)));
    assert_eq!(wcag["other_windows"], serde_json::json!([size((3, 3, 5))]));
    let failures = &wcag["failures"];
    assert_eq!(only_area(failures), (9.into(), window_at(0, (3, 3, 5))));
    assert_eq!(failures[0]["area"]["region_pixels"], 9, "{failures}");
    assert_eq!(failures[0]["area"]["limit"], 5.0 / 36.0, "{failures}");
}

#[test]
fn a_96_row_band_fails_wcag_on_a_stated_96_ppi_screen() {
    let (verdict, window, failures) = wcag_band(wide_band_video(), &STATED_96_PPI);
    assert_eq!((verdict, window), ("fail".into(), size(STATED_RECTANGLE)));
    assert_eq!(
        only_area(&failures),
        (45_024.into(), window_at(244, STATED_RECTANGLE)),
        "{failures}"
    );
    assert_eq!(failures[0]["area"]["region_pixels"], 165_088, "{failures}");
    assert_eq!(
        failures[0]["area"]["limit"],
        164_948.0 / 4.0 / 165_088.0,
        "{failures}"
    );
}

#[test]
fn a_96_row_band_fails_wcag_on_the_default_display() {
    let (verdict, window, failures) = wcag_band(wide_band_video(), &[]);
    assert_eq!((verdict, window), ("fail".into(), size(DEFAULT_BLOCK)));
    assert_eq!(
        only_area(&failures),
        (32_736.into(), window_at(340, DEFAULT_BLOCK)),
        "{failures}"
    );
}

#[test]
fn an_84_row_band_passes_wcag_on_a_stated_96_ppi_screen() {
    let (verdict, window, failures) = wcag_band(narrow_band_video(), &STATED_96_PPI);
    assert_eq!(
        (verdict, window, failures),
        ("pass".into(), size(STATED_RECTANGLE), serde_json::json!([]))
    );
}

#[test]
fn an_84_row_band_fails_wcag_on_the_default_display() {
    let (verdict, window, failures) = wcag_band(narrow_band_video(), &[]);
    assert_eq!((verdict, window), ("fail".into(), size(DEFAULT_BLOCK)));
    assert_eq!(
        only_area(&failures),
        (28_644.into(), window_at(328, DEFAULT_BLOCK)),
        "{failures}"
    );
}

#[test]
fn a_flash_on_the_frame_before_a_repeated_time_is_counted() {
    // Frame 9 repeats the time of frame 8, and seizurecheck places it one frame on, so frame 8, the
    // only black frame between white ones, is analysed for one frame duration. A player that
    // keeps the repeated time shows frame 8 for no time and 5 transitions in that second. The
    // analysis counts 7, more than the 6 of ITU-R BT.1702-3.
    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("times-flash-before-a-repeat.mp4").as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    let itu = rule_set(&report, "itu-r-bt1702-3");
    assert_eq!(itu["verdict"], "fail");
    let failure = &itu["failures"][0];
    assert_eq!(failure["kind"], "luminance_flash");
    assert_eq!(failure["measurements"][0]["measured"], 7);
    assert!(
        interpretation_ids(itu).contains(&"frame-times-from-the-decoding-times".to_owned()),
        "{itu}"
    );
}

#[test]
fn a_flash_on_the_frame_before_a_near_repeat_is_counted() {
    // Frame 8 repeats the time of frame 7, and its decoding time is one tick later, so players
    // show frame 7, the only black frame between white ones, for one tick. seizurecheck places frame
    // 8 one frame on and analyses frame 7 for one frame duration, which gives 7 transitions in
    // one second, more than the 6 of ITU-R BT.1702-3. Without frame 7 the second holds 5.
    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("times-flash-before-a-near-repeat.mp4").as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    let itu = rule_set(&report, "itu-r-bt1702-3");
    assert_eq!(itu["verdict"], "fail");
    let failure = &itu["failures"][0];
    assert_eq!(failure["kind"], "luminance_flash");
    assert_eq!(failure["measurements"][0]["measured"], 7);
    let placed = itu["interpretations"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|entry| entry["id"] == "frame-times-from-the-decoding-times")
        .expect("the placed frames are listed");
    assert!(
        placed["title"]
            .as_str()
            .expect("a title")
            .starts_with("2 frames had a stored time"),
        "{placed}"
    );
}

#[test]
fn a_flash_in_a_frame_an_edit_list_shows_in_part_is_counted() {
    // The edit list starts halfway through frame 0, a white frame before seven frames that are
    // black and white in turn. Players show frame 0 for 20 ms, which gives 7 transitions in one
    // second, more than the 6 of ITU-R BT.1702-3. FFmpeg's reader leaves frame 0 out, and the
    // second then holds 6.
    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("edit-list-starting-and-ending-inside-a-frame.mp4").as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    let itu = rule_set(&report, "itu-r-bt1702-3");
    assert_eq!(itu["verdict"], "fail");
    let failure = &itu["failures"][0];
    assert_eq!(failure["kind"], "luminance_flash");
    assert_eq!(failure["measurements"][0]["measured"], 7);
}

/// The five rule sets whose flash limit is six transitions in any one second. Under NHK/JBA
/// the same changes are scene changes, which have a limit of their own.
const FLASH_LIMIT_OF_SIX: [&str; 5] = [
    "itu-r-bt1702-3",
    "ofcom-2017",
    "wcag-2-2-sc-2-3-1",
    "iso-9241-391-2016",
    "trace-2024",
];

#[test]
fn a_file_with_a_variable_frame_rate_passes_a_second_and_fails_a_millisecond_less() {
    // Seven transitions of the whole frame between black and white, the first at 100 ms and
    // the next five 17 to 50 ms after the frame before. The seventh comes 1,000 ms after the
    // first in one file and 999 ms in the other, which puts seven in one second. Matroska stores
    // the times in milliseconds, so the decoder hands them over as they are.
    let run_on = |name: &str| {
        let output = seizurecheck([
            "--json".as_ref(),
            "-".as_ref(),
            "--rule-set".as_ref(),
            FLASH_LIMIT_OF_SIX.join(",").as_ref(),
            fixture(name).as_os_str(),
        ]);
        let report = json(&output);
        let verdicts: Vec<(&str, Value)> = FLASH_LIMIT_OF_SIX
            .iter()
            .map(|&id| (id, rule_set(&report, id)["verdict"].clone()))
            .collect();
        (output.status.code(), verdicts, report)
    };

    let (code, passed, _) = run_on("vfr-seventh-transition-1000-ms-after-the-first.mkv");
    assert_eq!(code, Some(0));
    assert!(
        passed.iter().all(|(_, verdict)| verdict == "pass"),
        "{passed:?}"
    );

    let (code, failed, report) = run_on("vfr-seventh-transition-999-ms-after-the-first.mkv");
    assert_eq!(code, Some(1));
    assert!(
        failed.iter().all(|(_, verdict)| verdict == "fail"),
        "{failed:?}"
    );
    let failure = &rule_set(&report, FLASH_LIMIT_OF_SIX[0])["failures"][0];
    assert_eq!(failure["kind"], "luminance_flash");
    assert_eq!(failure["measurements"][0]["measured"], 7);
}

#[test]
fn what_the_decoder_decided_is_listed_as_an_interpretation() {
    for (file, interpretation) in [
        ("apng-rgb-8.apng", "animated-image-repeated-as-a-loop"),
        ("apng-rgb-8.apng", "colour-without-a-tag"),
        (
            "gif-transparent.gif",
            "transparent-pixels-on-a-white-backdrop",
        ),
        ("h264-no-timestamps.h264", "frames-without-a-stored-time"),
        (
            "times-step-back-after-key-frames.mp4",
            "frame-times-from-the-decoding-times",
        ),
        ("field-order-changes.m2v", "frames-in-another-field-order"),
        ("two-video-streams.mkv", "one-of-several-video-streams"),
        (
            "h264-rotated-90-sar-4-3.mp4",
            "picture-turned-as-the-file-asks",
        ),
        (
            "h264-rotated-90-sar-4-3.mp4",
            "picture-stretched-to-square-pixels",
        ),
    ] {
        let output = seizurecheck(["--json".as_ref(), "-".as_ref(), fixture(file).as_os_str()]);

        assert!(
            matches!(output.status.code(), Some(0 | 1)),
            "{file}: {}",
            stderr(&output)
        );
        let report = json(&output);
        for entry in report["rule_sets"].as_array().expect("a list") {
            assert!(
                interpretation_ids(entry).contains(&interpretation.to_owned()),
                "{file}: {} lacks {interpretation}",
                entry["id"]
            );
        }
    }
    let tagged = json(&seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("h264-420-8-bt709.mp4").as_os_str(),
    ]));
    for entry in tagged["rule_sets"].as_array().expect("a list") {
        let ids = interpretation_ids(entry);
        assert!(!ids.contains(&"colour-without-a-tag".to_owned()), "{ids:?}");
        assert!(
            !ids.contains(&"animated-image-repeated-as-a-loop".to_owned()),
            "{ids:?}"
        );
    }
}

/// The rule sets in the order of the cases below.
const EVERY_RULE_SET: [&str; 6] = [
    "wcag-2-2-sc-2-3-1",
    "trace-2024",
    "iso-9241-391-2016",
    "itu-r-bt1702-3",
    "ofcom-2017",
    "nhk-jba-2020",
];

/// Check one second of the animation. Each file stores the picture upright.
fn assert_shape_verdicts(path: &Path, screen: &[&str], expected: [&str; 6]) {
    let arguments = ["--no-html", "--json", "-", "--to", "1"]
        .into_iter()
        .chain(screen.iter().copied())
        .map(std::ffi::OsStr::new)
        .chain([path.as_os_str()]);
    let output = seizurecheck(arguments);
    let code = i32::from(expected.contains(&"fail"));
    assert_eq!(output.status.code(), Some(code), "{}", stderr(&output));
    let report = json(&output);
    assert_eq!(
        verdicts(&report, &EVERY_RULE_SET),
        expected,
        "{} {screen:?}",
        path.display()
    );
}

fn flashing_rows(path: &Path, width: u32, height: u32, rows: u32) {
    let black = Picture::filled(width, height, BLACK);
    let lit = black.clone().with_rectangle((0, 0, width, rows), WHITE);
    let mut video = Apng::create(path, width, height, 10, 10);
    for _ in 0..5 {
        video.push(&black);
        video.push(&lit);
    }
    video.finish();
}

#[test]
fn a_whole_frame_flash_counts_in_the_part_of_the_window_the_picture_fills() {
    let directory = scratch("whole_frame_flashes_by_shape");
    for (width, height) in [
        (64, 36),
        (640, 480),
        (1080, 1920),
        (1080, 1080),
        (1080, 1350),
        (1920, 804),
        (4, 4),
        (15, 7),
        (5, 5),
        (100, 1080),
        (16, 577),
        (1920, 1),
    ] {
        let path = directory.join(format!("{width}x{height}.apng"));
        flashing_rows(&path, width, height, height);
        let expected = match (width, height) {
            // The strip covers 25,600 pixels of a WCAG window and 41,600 of a Trace window.
            (100, 1080) => ["fail", "pass", "fail", "fail", "fail", "fail"],
            // Neither narrow picture fills a quarter of either window. The whole frame flashes.
            (16, 577) | (1920, 1) => ["pass", "pass", "fail", "fail", "fail", "fail"],
            _ => ["fail"; 6],
        };
        assert_shape_verdicts(&path, &[], expected);
    }
}

/// An upright phone with the viewer 30 cm away.
const PHONE: [&str; 4] = ["--screen", "70x150mm", "--distance", "300mm"];

#[test]
fn a_portrait_flash_fills_a_quarter_of_the_default_wcag_window_but_less_on_the_phone() {
    let path = scratch("phone_flash").join("band.apng");
    flashing_rows(&path, 1080, 1920, 114);
    // The WCAG window is 455 rows high by default and 605 on the phone.
    assert_shape_verdicts(&path, &[], ["fail", "pass", "pass", "pass", "pass", "pass"]);
    assert_shape_verdicts(&path, &PHONE, ["pass"; 6]);
}

#[test]
fn fine_portrait_stripes_enter_the_pattern_band_on_the_phone() {
    let path = scratch("phone_pattern").join("stripes.apng");
    let mut stripes = Picture::filled(1080, 1920, BLACK);
    // Each pair is two white columns and three black. Each row holds 216 pairs.
    for pair in stripes.rgb.as_chunks_mut::<15>().0 {
        pair[..2 * 3].fill(255);
    }
    let mut video = Apng::create(&path, 1080, 1920, 2, 2);
    video.push(&stripes);
    video.push(&stripes);
    video.finish();
    assert_shape_verdicts(&path, &[], ["pass"; 6]);
    assert_shape_verdicts(
        &path,
        &PHONE,
        ["pass", "pass", "fail", "fail", "fail", "fail"],
    );
}

/// The interpretation a report of a file that asks for a turn names, and only such a report.
const TURNED: &str = "picture-turned-as-the-file-asks";

/// The JSON report of `file` checked with `options`, the command's exit code and the still frames
/// of its HTML report. The report must name the file by its name, size and SHA3-256 digest.
fn reports_of(directory: &Path, file: &str, options: &[&str]) -> (Value, Option<i32>, Vec<String>) {
    let html = directory.join(format!("{file}.html"));
    let mut arguments: Vec<&std::ffi::OsStr> = options.iter().map(std::ffi::OsStr::new).collect();
    let path = fixture(file);
    arguments.extend([
        "--json".as_ref(),
        "-".as_ref(),
        "--html".as_ref(),
        html.as_os_str(),
        path.as_os_str(),
    ]);
    let output = seizurecheck(arguments);
    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{file}: {}",
        stderr(&output)
    );
    let report = json(&output);
    let bytes = fs::read(&path).expect("the fixture is readable");
    let mut digest = String::new();
    for byte in Sha3_256::digest(&bytes) {
        write!(digest, "{byte:02x}").expect("a string takes any text");
    }
    assert_eq!(
        (
            &report["input"]["name"],
            &report["input"]["size_bytes"],
            &report["input"]["sha3_256"]
        ),
        (
            &Value::from(file),
            &Value::from(bytes.len()),
            &Value::from(digest)
        ),
        "{file}"
    );
    let page = fs::read_to_string(&html).expect("the HTML report exists");
    let stills = page
        .split("data:image/png;base64,")
        .skip(1)
        .map(|rest| rest.split('"').next().expect("an image").to_owned())
        .collect();
    (report, output.status.code(), stills)
}

/// `report` without the file it names and without the interpretation that the picture was
/// turned, which every entry must hold and every failure must name among the readings whose
/// lenient verdict was not evaluated.
fn as_upright(mut report: Value, file: &str) -> Value {
    report["input"] = Value::Null;
    let interpretations = report["interpretation_count"].as_u64().expect("a count");
    report["interpretation_count"] = (interpretations - 1).into();
    for entry in report["rule_sets"].as_array_mut().expect("a list") {
        let id = entry["id"].clone();
        let interpretations = entry["interpretations"].as_array_mut().expect("a list");
        let before = interpretations.len();
        interpretations.retain(|interpretation| interpretation["id"] != TURNED);
        assert_eq!(
            interpretations.len() + 1,
            before,
            "{file}: {id} names {TURNED} once"
        );
        for failure in entry["failures"].as_array_mut().expect("a list") {
            let readings = failure["lenient_readings_not_evaluated"]
                .as_array_mut()
                .expect("a list");
            let before = readings.len();
            readings.retain(|reading| reading != TURNED);
            assert_eq!(readings.len() + 1, before, "{file}: {id} {failure}");
        }
    }
    report
}

/// A phone video stored on its side gets the verdicts, findings, windows, positions and still
/// frames of the same pictures stored upright, in MP4 and in MOV, and when the turn is stated in
/// a display orientation message of the H.264 stream's first picture instead of the container's
/// display matrix. The pictures are 540 by 960 as
/// shown and 960 by 540 as stored on their side, which the default display shows at 8/9 and at
/// 1/2 of their pixels. Under the default viewing condition the flashing block of 14,400 pixels
/// is under a quarter of the WCAG window of the picture as shown, 303 by 227, and over a quarter
/// of the 170 by 128 one of the picture as stored, and stripes of a period of 2 pixels are finer
/// than the band of the picture as shown, 2.9 pixels, and inside the one of the picture as
/// stored, 1.63. On a stated screen 480 by 270 mm seen from 600 mm, stripes of a period of 70
/// pixels are inside the band of the picture as shown, which reaches to 90.8 pixels, and outside
/// the one of the picture as stored, 51.1, so they fail as shown and passed as stored. From
/// 200 mm the block fails WCAG and Trace in both, in windows that must sit at the same place.
fn assert_picture_stored_on_its_side_matches_upright(
    test_name: &str,
    picture: &str,
    options: &[&str],
    verdicts_as_shown: [&str; 6],
) {
    let directory = scratch(test_name);
    let upright_file = format!("portrait-{picture}-stored-upright.mp4");
    let exit_code = Some(i32::from(verdicts_as_shown.contains(&"fail")));
    let (upright, code, upright_stills) = reports_of(&directory, &upright_file, options);
    assert_eq!(
        verdicts(&upright, &EVERY_RULE_SET),
        verdicts_as_shown,
        "{upright_file}"
    );
    assert_eq!(code, exit_code, "{upright_file}");
    // Still frames for each failure, so a fail compares stills.
    let failures = stills_of_report(&upright);
    let page = fs::read_to_string(directory.join(format!("{upright_file}.html")))
        .expect("the HTML report exists");
    assert_eq!(stills_in(&page), failures, "{upright_file}");
    assert_eq!(failures == 0, !verdicts_as_shown.contains(&"fail"));
    assert_eq!(
        (&upright["video"]["width"], &upright["video"]["height"]),
        (&540.into(), &960.into())
    );
    for entry in upright["rule_sets"].as_array().expect("a list") {
        assert!(
            !interpretation_ids(entry).contains(&TURNED.to_owned()),
            "{upright_file}"
        );
    }
    let mut upright = upright;
    upright["input"] = Value::Null;
    for file in [
        format!("portrait-{picture}-stored-on-its-side.mp4"),
        format!("portrait-{picture}-stored-on-its-side.mov"),
        format!("portrait-{picture}-stored-on-its-side-with-a-display-orientation.mp4"),
    ] {
        let (turned, code, stills) = reports_of(&directory, &file, options);
        assert_eq!(code, exit_code, "{file}");
        assert_eq!(as_upright(turned, &file), upright, "{file} {options:?}");
        assert_eq!(stills, upright_stills, "{file} {options:?}");
    }
}

#[test]
fn a_portrait_flash_stored_on_its_side_is_judged_as_upright() {
    assert_picture_stored_on_its_side_matches_upright(
        "portrait_flash_on_its_side",
        "flash",
        &[],
        ["pass", "pass", "pass", "pass", "pass", "pass"],
    );
}

#[test]
fn portrait_fine_stripes_stored_on_their_side_are_judged_as_upright() {
    assert_picture_stored_on_its_side_matches_upright(
        "portrait_fine_stripes_on_its_side",
        "fine-stripes",
        &[],
        ["pass", "pass", "pass", "pass", "pass", "pass"],
    );
}

#[test]
fn portrait_coarse_stripes_stored_on_their_side_are_judged_as_upright() {
    let far = ["--screen", "480x270mm", "--distance", "600mm"];
    assert_picture_stored_on_its_side_matches_upright(
        "portrait_coarse_stripes_on_its_side",
        "coarse-stripes",
        &far,
        ["pass", "pass", "pass", "fail", "fail", "fail"],
    );
}

#[test]
fn a_portrait_flash_seen_close_stored_on_its_side_is_judged_as_upright() {
    let near = ["--screen", "480x270mm", "--distance", "200mm"];
    assert_picture_stored_on_its_side_matches_upright(
        "portrait_flash_near_on_its_side",
        "flash",
        &near,
        ["fail", "fail", "pass", "pass", "pass", "pass"],
    );
}

/// The interpretation of a turned file names what a player does to the stored picture, worked
/// out by hand for each display matrix the `ffmpeg` program writes: `-display_rotation` turns
/// counter-clockwise, and `-display_hflip` with a turn of 90 degrees gives the turn the other way
/// with the rows mirrored.
#[test]
fn the_interpretation_of_a_turned_file_says_how_the_picture_is_turned() {
    for (file, words) in [
        ("display-rotation-0-hflip.mp4", "mirrored left to right"),
        (
            "display-rotation-90.mp4",
            "turned by 90 degrees counter-clockwise",
        ),
        (
            "display-rotation-90-hflip.mp4",
            "turned by 90 degrees clockwise and mirrored top to bottom",
        ),
        ("display-rotation-180.mp4", "turned by 180 degrees"),
        ("display-rotation-180-hflip.mp4", "mirrored top to bottom"),
        ("display-rotation-270.mp4", "turned by 90 degrees clockwise"),
        (
            "display-rotation-270-hflip.mp4",
            "turned by 90 degrees counter-clockwise and mirrored top to bottom",
        ),
    ] {
        let report = json(&seizurecheck([
            "--json".as_ref(),
            "-".as_ref(),
            fixture(file).as_os_str(),
        ]));
        let entries = report["rule_sets"].as_array().expect("a list");
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry["id"].as_str().expect("an id"))
                .collect::<Vec<_>>(),
            EVERY_RULE_SET,
            "{file}"
        );
        for entry in entries {
            let interpretations = entry["interpretations"].as_array().expect("a list");
            let turned: Vec<_> = interpretations
                .iter()
                .filter(|interpretation| interpretation["id"] == TURNED)
                .collect();
            assert_eq!(turned.len(), 1, "{file}");
            assert!(
                turned[0]["title"]
                    .as_str()
                    .expect("a title")
                    .starts_with(&format!("The file asks for its picture to be {words}, ")),
                "{file}: {}",
                turned[0]["title"]
            );
            assert!(
                !interpretation_ids(entry)
                    .contains(&"picture-stretched-to-square-pixels".to_owned()),
                "{file}"
            );
        }
    }
}

#[test]
fn dolby_vision_whose_base_layer_is_compatible_with_nothing_gets_no_verdict() {
    // Profile 5, in MP4 and in Matroska. Why:
    // `docs/adr/0342-a-dolby-vision-video-whose-base-layer-is-compatible-with-nothing-gets-no-verdict.md`.
    for file in [
        "unproven-dolby-vision-profile-5.mp4",
        "unproven-dolby-vision-profile-5.mkv",
    ] {
        let output = seizurecheck([fixture(file).as_os_str()]);

        support::assert_refused(&output);
        assert!(
            stderr(&output).contains(
                "seizurecheck does not read the layout of the video at frame 1: the Dolby Vision \
                 configuration of the video, as FFmpeg reads it, has profile 5 and a base layer \
                 that is compatible with nothing (`dv_bl_signal_compatibility_id` 0): \
                 seizurecheck does not apply the processing of Dolby Vision and does not \
                 measure such a base layer"
            ),
            "{file}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn dolby_vision_profile_5_without_a_configuration_gets_no_verdict() {
    let path = fixture("unproven-dolby-vision-profile-5.hevc");
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), path.as_os_str()]);
    support::assert_refused(&output);
    let message = stderr(&output);
    assert!(message.contains("frame 3"), "{message}");
    assert!(message.contains("Dolby Vision profile 5"), "{message}");
}

#[test]
fn dolby_vision_with_an_hdr10_base_layer_gets_a_verdict_on_that_base_layer() {
    let hdr10 = serde_json::json!({
        "primaries": "bt2020",
        "transfer": "smpte2084",
        "matrix": "bt2020nc",
        "range": "limited",
    });
    for file in [
        "dolby-vision-profile-8-hdr10.hevc",
        "dolby-vision-profile-8-hdr10.mp4",
        "dolby-vision-profile-8-hdr10.mkv",
    ] {
        let output = seizurecheck(["--json".as_ref(), "-".as_ref(), fixture(file).as_os_str()]);

        assert_eq!(output.status.code(), Some(0), "{file}: {}", stderr(&output));
        let report = json(&output);
        assert_eq!(report["video"]["colour"], hdr10, "{file}");
        assert_eq!(
            rule_set_ids(&report),
            [
                "wcag-2-2-sc-2-3-1",
                "trace-2024",
                "iso-9241-391-2016",
                "itu-r-bt1702-3",
                "ofcom-2017",
                "nhk-jba-2020"
            ],
            "{file}"
        );
        for entry in report["rule_sets"].as_array().expect("a list") {
            assert_eq!(entry["verdict"], "pass", "{file}: {}", entry["id"]);
        }
    }
}

#[test]
fn an_animated_image_that_states_it_plays_once_is_still_analysed_as_a_loop() {
    let path = scratch("an_animated_image_that_states_it_plays_once").join("once.apng");
    let mut apng = Apng::create_playing(&path, 16, 8, 2, 10, 1);
    apng.push(&Picture::filled(16, 8, BLACK));
    apng.push(&Picture::filled(16, 8, WHITE));
    apng.finish();

    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), path.as_os_str()]);

    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{}",
        stderr(&output)
    );
    for entry in json(&output)["rule_sets"].as_array().expect("a list") {
        let looped = entry["interpretations"]
            .as_array()
            .expect("a list of interpretations")
            .iter()
            .find(|interpretation| interpretation["id"] == "animated-image-repeated-as-a-loop")
            .unwrap_or_else(|| panic!("{} lacks animated-image-repeated-as-a-loop", entry["id"]));
        assert!(
            looped["title"].as_str().expect("a title").starts_with(
                "The file is an animated image that states it plays once, and a reload plays it \
                 again, so its frames were analysed as a loop"
            ),
            "{looped}"
        );
    }
}

/// Writes a GIF that loops for ever, 16 by 8 pixels, whose frames are each of one colour, white
/// where `true`, for the hundredths of a second given.
fn write_gif(path: &Path, frames: &[(bool, u8)]) {
    let mut gif = b"GIF89a\x10\0\x08\0\x80\0\0\0\0\0\xff\xff\xff".to_vec();
    gif.extend(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\0\0\0");
    for &(white, hundredths) in frames {
        gif.extend([0x21, 0xf9, 4, 0, hundredths, 0, 0, 0]);
        gif.extend(b"\x2c\0\0\0\0\x10\0\x08\0\0");
        // LZW in codes of 3 bits: 4 clears the table, before it asks for longer codes, and 5 ends.
        let pair = [4, u8::from(white), u8::from(white)];
        let codes = std::iter::repeat_n(pair, 64).flatten().chain([5]);
        let bits: Vec<u8> = codes
            .flat_map(|code| (0..3).map(move |bit| (code >> bit) & 1))
            .collect();
        let data: Vec<u8> = bits
            .chunks(8)
            .map(|byte| byte.iter().rev().fold(0, |byte, bit| (byte << 1) | bit))
            .collect();
        gif.extend([2, u8::try_from(data.len()).expect("one block")]);
        gif.extend(data);
        gif.push(0);
    }
    gif.push(0x3b);
    fs::write(path, gif).expect("the test input is written");
}

/// Eight frames of 3 s. One showing changes four times at its start and three times at its end, too
/// few for a failure. The change back to the first frame joins the two into eight within a second.
const FAILS_AT_THE_SEAM: [(bool, u8); 8] = [
    (true, 10),
    (false, 10),
    (true, 10),
    (false, 10),
    (true, 220),
    (false, 10),
    (true, 10),
    (false, 20),
];

#[test]
fn a_looping_gif_gives_its_own_length_and_the_pass_of_a_failure() {
    let path = scratch("a_looping_gif_gives_its_own_length").join("seam.gif");
    write_gif(&path, &FAILS_AT_THE_SEAM);
    let html_path = path.with_file_name("seam.html");

    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), path.as_os_str()]);
    let shown = seizurecheck(["--html".as_ref(), html_path.as_os_str(), path.as_os_str()]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    assert_eq!(report["video"]["duration"]["seconds"], 3);
    assert_eq!(report["video"]["loop_duration"]["seconds"], 8.6);
    assert_eq!(report["video"]["duration"]["pass"], Value::Null);
    let failure = &rule_set(&report, "wcag-2-2-sc-2-3-1")["failures"][0];
    for (time, seconds, in_the_file) in [("start", 3.3, 0.3), ("end", 3.4, 0.4)] {
        let time = &failure[time];
        assert_eq!(time["seconds"].as_f64(), Some(seconds), "{failure}");
        assert_eq!(time["pass"]["number"], 2, "{failure}");
        assert_eq!(time["pass"]["seconds"].as_f64(), Some(in_the_file));
    }

    assert_eq!(shown.status.code(), Some(1), "{}", stderr(&shown));
    let summary = stdout(&shown);
    let words = summary.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        words.contains("0:03.00 long, analysed as a loop over 0:08.60, "),
        "{summary}"
    );
    assert!(
        words.contains("in the second pass, 0:00.30 to 0:00.40 of the file"),
        "{summary}"
    );
    let html = fs::read_to_string(&html_path).expect("the HTML report");
    for words in [
        "16 x 8 pixels, 0:03.00 long, analysed as a loop to 0:08.60, ",
        "0:03.30 (second pass, 0:00.30 of the file) to 0:03.40 (second pass, 0:00.40 of the file)",
    ] {
        assert!(html.contains(words), "{words}");
    }
}

#[test]
fn a_time_range_of_a_looping_gif_gives_the_length_of_the_file_once_a_whole_pass_was_read() {
    let path = scratch("a_time_range_of_a_looping_gif").join("seam.gif");
    write_gif(&path, &FAILS_AT_THE_SEAM);

    for (to, length) in [("0.4", None), ("4", Some(3.0))] {
        let output = seizurecheck([
            "--json".as_ref(),
            "-".as_ref(),
            "--to".as_ref(),
            to.as_ref(),
            path.as_os_str(),
        ]);

        let video = &json(&output)["video"];
        assert_eq!(video["duration"]["seconds"].as_f64(), length, "to {to}");
        assert_eq!(video["loop_duration"], Value::Null, "to {to}");
    }
}

#[test]
fn a_video_has_no_length_of_a_loop_and_its_times_no_pass() {
    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("timecode-10h-flash.mov").as_os_str(),
    ]);

    let report = json(&output);
    assert_eq!(report["video"]["loop_duration"], Value::Null);
    let failure = &rule_set(&report, "itu-r-bt1702-3")["failures"][0];
    assert!(failure["start"]["seconds"].is_number(), "{report}");
    assert_eq!(failure["start"]["pass"], Value::Null);
}

#[test]
fn animated_png_delays_no_time_base_holds_are_listed_as_rounded() {
    // 65,521 and 65,519 are prime, so no time base of 32 bits holds both delays.
    let path = scratch("animated_png_delays_no_time_base_holds").join("rounded.apng");
    let file = fs::File::create(&path).expect("the test input is created");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), 16, 8);
    encoder.set_color(png::ColorType::Rgb);
    encoder
        .set_animated(2, 0)
        .expect("an animation of two frames");
    let mut writer = encoder.write_header().expect("the PNG header is written");
    for (picture, (numerator, denominator)) in [
        (Picture::filled(16, 8, BLACK), (65_520, 65_521)),
        (Picture::filled(16, 8, WHITE), (65_518, 65_519)),
    ] {
        writer
            .set_frame_delay(numerator, denominator)
            .expect("a frame delay");
        writer
            .write_image_data(&picture.rgb)
            .expect("the frame is written");
    }
    writer.finish().expect("the PNG file is complete");

    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), path.as_os_str()]);

    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{}",
        stderr(&output)
    );
    for entry in json(&output)["rule_sets"].as_array().expect("a list") {
        let rounded = entry["interpretations"]
            .as_array()
            .expect("a list of interpretations")
            .iter()
            .find(|interpretation| interpretation["id"] == "frame-delays-rounded")
            .unwrap_or_else(|| panic!("{} lacks frame-delays-rounded", entry["id"]));
        assert!(
            rounded["title"]
                .as_str()
                .expect("a title")
                .starts_with("2 frame delays of the animated PNG were rounded to 1/100,000 s"),
            "{rounded}"
        );
    }
}

#[test]
fn an_animated_png_frame_that_states_a_delay_of_0_lasts_100_ms() {
    let path = scratch("animated_png_delay_of_0").join("zero.apng");
    let file = fs::File::create(&path).expect("the test input is created");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), 16, 8);
    encoder.set_color(png::ColorType::Rgb);
    encoder
        .set_animated(2, 0)
        .expect("an animation of two frames");
    let mut writer = encoder.write_header().expect("the PNG header is written");
    for picture in [Picture::filled(16, 8, BLACK), Picture::filled(16, 8, WHITE)] {
        writer.set_frame_delay(0, 100).expect("a frame delay");
        writer
            .write_image_data(&picture.rgb)
            .expect("the frame is written");
    }
    writer.finish().expect("the PNG file is complete");

    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), path.as_os_str()]);

    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{}",
        stderr(&output)
    );
    let report = json(&output);
    // A pass of two frames of 100 ms, then the loop tail of 5 s.
    assert_eq!(report["video"]["duration"]["seconds"], 0.2);
    assert_eq!(report["video"]["loop_duration"]["seconds"], 5.2);
    for entry in report["rule_sets"].as_array().expect("a list") {
        let shown = entry["interpretations"]
            .as_array()
            .expect("a list of interpretations")
            .iter()
            .find(|interpretation| interpretation["id"] == "short-frame-delays-shown-for-100-ms")
            .unwrap_or_else(|| panic!("{} lacks short-frame-delays-shown-for-100-ms", entry["id"]));
        assert!(
            shown["title"]
                .as_str()
                .expect("a title")
                .starts_with("2 frame delays of the animated image were 0 or so short"),
            "{shown}"
        );
    }
}

#[test]
fn every_verdict_names_the_short_frame_delays_shown_for_100_ms() {
    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("gif-delays-of-10-ms.gif").as_os_str(),
    ]);

    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{}",
        stderr(&output)
    );
    for entry in json(&output)["rule_sets"].as_array().expect("a list") {
        let shown = entry["interpretations"]
            .as_array()
            .expect("a list of interpretations")
            .iter()
            .find(|interpretation| interpretation["id"] == "short-frame-delays-shown-for-100-ms")
            .unwrap_or_else(|| panic!("{} lacks short-frame-delays-shown-for-100-ms", entry["id"]));
        assert!(
            shown["title"]
                .as_str()
                .expect("a title")
                .starts_with("3 frame delays of the animated image were 0 or so short"),
            "{shown}"
        );
    }
}

#[test]
fn every_verdict_lists_the_zero_bytes_read_as_stuffing() {
    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("mpeg1-zero-stuffing-after-the-last-slice.m1v").as_os_str(),
    ]);

    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{}",
        stderr(&output)
    );
    for entry in json(&output)["rule_sets"].as_array().expect("a list") {
        let stuffing = entry["interpretations"]
            .as_array()
            .expect("a list of interpretations")
            .iter()
            .find(|interpretation| interpretation["id"] == "zero-bytes-read-as-stuffing")
            .unwrap_or_else(|| panic!("{} lacks zero-bytes-read-as-stuffing", entry["id"]));
        // The other reading refuses the file, which seizurecheck does not evaluate.
        assert_eq!(stuffing["lenient_reading"], "not_evaluated");
        assert!(
            stuffing["title"].as_str().expect("a title").starts_with(
                "The zero bytes after the last slice of 1 picture of the MPEG video were read \
                 as stuffing, in the packet that starts at byte 452"
            ),
            "{stuffing}"
        );
    }
}

#[test]
fn b_pictures_shown_to_predict_backward_in_a_closed_group_rest_on_no_interpretation() {
    // The two B pictures the streams start with predict only from the I picture after them, as
    // their group's mark says. No picture depends on the one before the group, so the decoder
    // adds no interpretation of its own beyond the colours and the frame times of an elementary
    // stream.
    for name in [
        "mpeg1-b-pictures-predicting-backward-in-a-closed-group.m1v",
        "mpeg2-b-pictures-predicting-backward-in-a-closed-group.m2v",
    ] {
        let output = seizurecheck(["--json".as_ref(), "-".as_ref(), fixture(name).as_os_str()]);

        assert_eq!(output.status.code(), Some(0), "{name}: {}", stderr(&output));
        for entry in json(&output)["rule_sets"].as_array().expect("a list") {
            let ids: Vec<&str> = entry["interpretations"]
                .as_array()
                .expect("a list of interpretations")
                .iter()
                .map(|interpretation| interpretation["id"].as_str().expect("an id"))
                .collect();
            assert!(
                ids.ends_with(&["colour-without-a-tag", "frames-without-a-stored-time"]),
                "{name}, {}: {ids:?}",
                entry["id"]
            );
            assert!(
                !ids.contains(&"closed-gop-flag-taken-at-its-word"),
                "{name}, {}: {ids:?}",
                entry["id"]
            );
        }
    }
}

#[test]
fn what_was_left_out_of_a_cut_mpeg_recording_is_an_interpretation_of_every_verdict() {
    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("cut-at-both-ends.ts").as_os_str(),
    ]);

    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{}",
        stderr(&output)
    );
    let titles = [
        (
            "start-of-a-cut-recording-left-out",
            "The MPEG video starts inside a sequence, as a recording cut out of a longer stream \
             does. seizurecheck left out the first packet of the video, up to its first sequence \
             header, and did not analyse it: the file does not hold what decoding it takes. A \
             player may show pictures from it. The times of this report count from the first \
             frame analysed.",
        ),
        (
            "b-pictures-before-the-first-i-picture-left-out",
            "1 B picture of the MPEG video is shown before the first I picture that was decoded \
             and predicts from a picture before it, which the file does not hold or seizurecheck \
             left out. FFmpeg does not decode it, so seizurecheck did not analyse it. A player may \
             show it.",
        ),
        (
            "cut-last-picture-left-out",
            "The last picture the MPEG video stores stops before its last row, as in a \
             recording that stops inside a picture. seizurecheck left it out and did not analyse \
             it. A player may show the part of it the file holds. If it is a B picture, a \
             player shows it before the last frame analysed.",
        ),
    ];
    // The first packet states a time three frames before the first frame analysed.
    let length = &json(&output)["video"]["start_left_out"]["length"];
    assert_eq!(length["seconds"], 0.12, "{length}");
    for entry in json(&output)["rule_sets"].as_array().expect("a list") {
        let interpretations = entry["interpretations"]
            .as_array()
            .expect("a list of interpretations");
        for (id, title) in titles {
            let found = interpretations
                .iter()
                .find(|interpretation| interpretation["id"] == id)
                .unwrap_or_else(|| panic!("{} lacks {id}", entry["id"]));
            // The other reading analyses what was left out, which seizurecheck does not decode.
            assert_eq!(found["lenient_reading"], "not_evaluated");
            assert_eq!(found["title"], title);
        }
    }
}

#[test]
fn what_was_left_out_of_an_h264_recording_that_starts_inside_a_stream_is_said() {
    let fixture = fixture("h264-open-groups-cut-inside.ts");
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), fixture.as_os_str()]);
    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{}",
        stderr(&output)
    );
    for entry in json(&output)["rule_sets"].as_array().expect("a list") {
        let ids = interpretation_ids(entry);
        for id in [
            "start-before-the-first-random-access-picture-left-out",
            "leading-pictures-left-out",
        ] {
            assert!(
                ids.iter().any(|found| found == id),
                "{}: {ids:?}",
                entry["id"]
            );
        }
    }

    let length = &json(&output)["video"]["start_left_out"]["length"];
    assert_eq!(length["seconds"], 0.44, "{length}");

    let output = seizurecheck([fixture.as_os_str()]);
    let summary = stdout(&output)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        summary.contains(
            "Left out the first 0:00.44 of the video, which predicts from pictures the file does \
             not hold, as in a recording cut out of a longer stream. The verdicts say nothing \
             about it. They cover only frames after it, and the times count from the first of those."
        ),
        "{summary}"
    );
}

/// One file for each identifier, with everything its report names. The list is what a program
/// reads, so nothing may be missing from it.
#[test]
fn the_report_lists_everything_a_pass_does_not_cover() {
    let moving = "moving-flashes";
    for (name, options, expected) in [
        // An ordinary file.
        ("h264-420-8-bt709.mp4", &[][..], &[moving][..]),
        (
            "mpeg2-field-pictures-top-first.m2v",
            &[],
            &[moving, "flashes-between-fields", "unstated-length"],
        ),
        (
            "prores-field-patch-tff.mov",
            &[],
            &[moving, "other-field-order"],
        ),
        (
            "cut-before-a-group-header.mkv",
            &[],
            &[moving, "start-left-out"],
        ),
        (
            "hevc-joined-behind-the-end-of-the-edit.mp4",
            &[],
            &[moving, "dropped-pictures"],
        ),
        (
            "cut-at-both-ends.ts",
            &[],
            &[
                moving,
                "start-left-out",
                "empty-frame-slots",
                "unstated-length",
                "last-picture-left-out",
            ],
        ),
        (
            "h264-missing-frame.mkv",
            &[],
            &[moving, "empty-frame-slots"],
        ),
        (
            "two-video-streams.mkv",
            &[],
            &[moving, "other-video-streams"],
        ),
        (
            "h264-420-8-bt709.mp4",
            &["--to", "0.1"],
            &[moving, "outside-the-time-range"],
        ),
        (
            "h264-420-8-bt709.mp4",
            &["--from", "0.1"],
            &[moving, "outside-the-time-range"],
        ),
        // The file is 0.36 s long, so each of these ranges is the whole of it.
        ("h264-420-8-bt709.mp4", &["--from", "0"], &[moving]),
        ("h264-420-8-bt709.mp4", &["--to", "0.36"], &[moving]),
        ("h264-420-8-bt709.mp4", &["--to", "1"], &[moving]),
    ] {
        let mut arguments = vec!["--json".into(), "-".into(), fixture(name).into_os_string()];
        arguments.extend(options.iter().map(Into::into));
        let output = seizurecheck(arguments);
        let report = json(&output);
        assert_eq!(support::not_covered_ids(&report), expected, "{name}");
        assert_eq!(schema_errors(&report), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn the_summary_says_that_a_cut_last_picture_was_left_out() {
    let summary_of = |name: &str| {
        stdout(&seizurecheck([fixture(name).as_os_str()]))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let words = "Left out the last picture of the video, which the file holds only in part. A player \
                 may show that part, and the verdicts say nothing about it.";
    let cut = summary_of("cut-at-both-ends.ts");
    assert!(cut.contains(words), "{cut}");
    let whole = summary_of("h264-420-8-bt709.mp4");
    assert!(!whole.contains("Left out"), "{whole}");
}

#[test]
fn a_second_video_stream_has_no_lenient_reading() {
    // Another stream is another video, not another reading of this one.
    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("two-video-streams.mkv").as_os_str(),
    ]);

    for entry in json(&output)["rule_sets"].as_array().expect("a list") {
        let stream = entry["interpretations"]
            .as_array()
            .expect("a list of interpretations")
            .iter()
            .find(|interpretation| interpretation["id"] == "one-of-several-video-streams")
            .unwrap_or_else(|| panic!("{} lacks one-of-several-video-streams", entry["id"]));
        assert_eq!(stream["lenient_reading"], "none");
    }
}

#[test]
fn the_summary_names_a_second_video_stream() {
    let output = seizurecheck([
        "--no-html".as_ref(),
        fixture("two-video-streams.mkv").as_os_str(),
    ]);

    assert!(
        stdout(&output).contains("The file has 2 video streams"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn json_and_html_go_to_files_and_the_summary_to_standard_output() {
    let directory = scratch("json_and_html_go_to_files_and_the_summary_to_standard_output");
    let video = flashing_video();
    let json_path = directory.join("report.json");
    let html_path = directory.join("report.html");

    let output = seizurecheck([
        "--json".as_ref(),
        json_path.as_os_str(),
        "--html".as_ref(),
        html_path.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(stdout(&output).contains("ITU-R BT.1702-3"));
    let report = json_file(&json_path);
    assert_eq!(schema_errors(&report), Vec::<String>::new());
    let html = fs::read_to_string(&html_path).expect("the HTML report exists");
    assert!(html.starts_with("<!DOCTYPE html>"), "{}", &html[..40]);
    for forbidden in [
        "<script",
        "<video",
        "<audio",
        "@keyframes",
        "animation",
        "<iframe",
    ] {
        assert!(
            !html.contains(forbidden),
            "the HTML report holds {forbidden}"
        );
    }
    assert_eq!(stills_in(&html), stills_of_report(&report));
}

#[test]
fn a_still_frame_is_scaled_to_960_pixels_and_outlines_the_flash_area() {
    let directory = scratch("a_still_frame_is_scaled_to_960_pixels_and_outlines_the_flash_area");
    let video = directory.join("square.apng");
    // 1000 by 600 of 1920 by 1080 pixels: 28.9% of the frame flashes.
    let grey = Picture::filled(1920, 1080, GREY);
    let frames = alternating(
        &grey.clone().with_rectangle((400, 200, 1000, 600), BLACK),
        &grey.with_rectangle((400, 200, 1000, 600), WHITE),
        20,
    );
    write_apng(&video, 20, frames.iter());
    drop(frames);
    let html_path = directory.join("report.html");

    let output = seizurecheck([
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--to".as_ref(),
        "1.0".as_ref(),
        "--html".as_ref(),
        html_path.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let html = fs::read_to_string(&html_path).expect("the HTML report exists");
    // The first and the last frame of the one failure, its marked picture between them, and the
    // frame under the flash map.
    assert_eq!(stills_in(&html), 2);
    assert_eq!(html.matches("data:image/png;base64,").count(), 4);
    assert!(
        html.contains(r#"<svg viewBox="0 0 960 540""#),
        "no 960 x 540 still"
    );
    assert!(
        html.contains(r#"<rect class="outline-outer" x="200" y="100" width="500" height="300"/>"#),
        "the outline is not around the square"
    );
    let still = decode_still(&html);
    assert_eq!((still.width, still.height), (960, 540));
    // The first frame of the failure, inside the square and outside it.
    let inside = still.pixel(500, 270);
    assert!(inside == BLACK || inside == WHITE, "{inside:?}");
    assert_eq!(still.pixel(100, 50), GREY);
    // Every pixel of the square flashed, and none around it.
    let marked = decode_nth_still(&html, 1);
    assert_eq!((marked.width, marked.height), (960, 540));
    for (column, row, over) in [
        (200, 100, true),
        (699, 399, true),
        (199, 100, false),
        (700, 399, false),
        (500, 99, false),
    ] {
        let pixel = marked.pixel(column, row);
        assert_eq!(pixel == WHITE, over, "{column}, {row}: {pixel:?}");
    }
    assert!(
        html.contains("in white: 600,000 pixels, 28.9% of the frame, each with at least 7"),
        "the caption does not count the pixels of the video"
    );
}

/// The grey of the corner block of frame `index` in
/// `a_failure_longer_than_a_second_shows_its_first_and_its_last_frame`, one step lighter each
/// frame, so a still shows which frame it is.
fn frame_marker(index: u8) -> [u8; 3] {
    let level = 20 + 2 * index;
    [level; 3]
}

#[test]
fn a_failure_longer_than_a_second_shows_its_first_and_its_last_frame() {
    let directory = scratch("a_failure_longer_than_a_second_shows_its_first_and_its_last_frame");
    let video = directory.join("flash-then-rest.apng");
    // Two seconds of a flashing square over 42% of the frame, then two seconds at rest. The
    // 16 by 16 corner block gets lighter by 2 every frame and never flashes.
    let grey = Picture::filled(160, 96, GREY);
    let frames: Vec<Picture> = (0u8..80)
        .map(|index| {
            let square = if index < 40 && index % 2 == 1 {
                WHITE
            } else {
                BLACK
            };
            grey.clone()
                .with_rectangle((30, 16, 100, 64), square)
                .with_rectangle((0, 0, 16, 16), frame_marker(index))
        })
        .collect();
    write_apng(&video, 20, frames.iter());
    let html_path = directory.join("report.html");

    let output = seizurecheck([
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        "--html".as_ref(),
        html_path.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    let failure = &rule_set(&report, "itu-r-bt1702-3")["failures"][0];
    // An animated image has no frame numbers, so the times give the frames: the failure runs
    // from frame 7 to frame 53, past frame 40, where the square stops flashing.
    assert_eq!(
        (
            &failure["start"]["numerator"],
            &failure["start"]["denominator"]
        ),
        (&Value::from(35_000), &Value::from(100_000)),
        "{failure}"
    );
    assert_eq!(
        (&failure["end"]["numerator"], &failure["end"]["denominator"]),
        (&Value::from(265_000), &Value::from(100_000)),
        "{failure}"
    );
    let html = fs::read_to_string(&html_path).expect("the HTML report exists");
    let card = html
        .split("<article class=\"card failure\">")
        .nth(1)
        .and_then(|card| card.split("</article>").next())
        .expect("a failure card");
    assert_eq!(card.matches("data:image/png;base64,").count(), 3, "{card}");
    assert!(
        card.contains("First frame at 0:00.35, flash area outlined"),
        "{card}"
    );
    assert!(
        card.contains("Last frame at 0:02.65, flash area outlined"),
        "{card}"
    );
    let first = decode_nth_still(card, 0);
    let marked = decode_nth_still(card, 1);
    let last = decode_nth_still(card, 2);
    assert_eq!(first.pixel(4, 4), frame_marker(7));
    assert_eq!(last.pixel(4, 4), frame_marker(53));
    // The square flashed and is white. The rest of the first frame is there, darkened.
    let caption = "The first frame, 0:00.35, darkened, with the pixels over the limit in white: \
                   6,400 pixels, 41.6% of the frame, each with at least 7 luminance transitions in \
                   the second up to this frame";
    assert!(
        card.contains(&format!("aria-label=\"{caption}\""))
            && card.contains(&format!("<figcaption>{caption}</figcaption>")),
        "{card}"
    );
    for row in 0..96 {
        for column in 0..160 {
            let flashed = (30..130).contains(&column) && (16..80).contains(&row);
            let pixel = marked.pixel(column, row);
            assert_eq!(pixel == WHITE, flashed, "{column}, {row}: {pixel:?}");
            assert!(flashed || pixel[0] <= 0x59, "{column}, {row}: {pixel:?}");
        }
    }
    let darkened = u16::from(frame_marker(7)[0]) * 0x59 / 255;
    assert_eq!(marked.pixel(4, 4).map(u16::from), [darkened; 3]);
    // Every picture outlines the same flash area.
    assert_eq!(
        card.matches(r#"<rect class="outline-outer" x="30" y="16" width="100" height="64"/>"#)
            .count(),
        3,
        "{card}"
    );
}

/// The cards of the failures in `html`, in order.
fn failure_cards(html: &str) -> Vec<&str> {
    html.split("<article class=\"card failure\">")
        .skip(1)
        .filter_map(|card| card.split("</article>").next())
        .collect()
}

#[test]
fn the_first_three_failures_have_a_marked_picture_and_the_next_one_says_why_not() {
    let directory = scratch("the_first_three_failures_have_a_marked_picture");
    let video = directory.join("four-bursts.apng");
    // Four bursts of half a second, two seconds apart, each on a larger part of the frame. The
    // animation starts over, so the first two bursts are checked twice.
    let grey = Picture::filled(160, 96, GREY);
    let frames: Vec<Picture> = (0u32..200)
        .map(|index| {
            let (burst, frame) = (index / 50, index % 50);
            let square = if frame < 10 && frame % 2 == 1 {
                WHITE
            } else {
                BLACK
            };
            grey.clone()
                .with_rectangle((0, 0, 60 + 20 * burst, 80), square)
        })
        .collect();
    write_apng(&video, 20, frames.iter());
    let html_path = directory.join("report.html");

    let output = seizurecheck([
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--html".as_ref(),
        html_path.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let html = fs::read_to_string(&html_path).expect("the HTML report exists");
    let cards = failure_cards(&html);
    assert_eq!(cards.len(), 6, "{html}");
    let why_not = "No pixels are marked: seizurecheck marks them for the first 3 failures of each \
                   rule set whose pixels it can mark.";
    for (card, pixels) in cards.iter().zip(["4,800", "6,400", "8,000"]) {
        assert!(
            card.contains(&format!("in white: {pixels} pixels")),
            "{card}"
        );
        assert!(!card.contains("No pixels are marked"), "{card}");
    }
    for card in &cards[3..] {
        assert!(card.contains(why_not), "{card}");
        assert!(!card.contains("in white:"), "{card}");
    }
}

#[test]
fn a_picture_held_for_long_before_the_flashes_is_part_of_the_second_count() {
    let directory = scratch("a_picture_held_for_long_before_the_flashes");
    let video = directory.join("held.apng");
    // The change from the held picture is the first transition of the failure, and the picture
    // came on longer ago than the second count looks back.
    let mut apng = Apng::create(&video, 160, 96, 32, 20);
    let grey = Picture::filled(160, 96, GREY);
    let square = |colour| grey.clone().with_rectangle((0, 0, 100, 80), colour);
    apng.push_for(&square(BLACK), (10, 1));
    for index in 0..30 {
        let flashes = index < 8 && index % 2 == 0;
        apng.push(&square(if flashes { WHITE } else { BLACK }));
    }
    apng.push_for(&square(BLACK), (10, 1));
    apng.finish();
    let html_path = directory.join("report.html");

    let output = seizurecheck([
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--html".as_ref(),
        html_path.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let html = fs::read_to_string(&html_path).expect("the HTML report exists");
    let card = failure_cards(&html)[0];
    assert!(card.contains("First frame at 0:10.30"), "{card}");
    assert!(card.contains("in white: 8,000 pixels"), "{card}");
}

/// The first failure of a rectangle in the corner that flashes after a strip beside it, two pixels
/// away, rose slightly long before. That rise is part of the strip's first transition, and the
/// second count does not see it.
fn card_of_flashes_beside_a_strip(
    rule_set: &str,
    (width, height): (u32, u32),
    (strip_columns, strip_rows): (u32, u32),
) -> String {
    let directory = scratch(&format!("beside_a_strip_{rule_set}_{strip_columns}"));
    let video = directory.join("strip.apng");
    let picture = |square, strip| {
        Picture::filled(160, 96, BLACK)
            .with_rectangle((0, 0, width, height), square)
            .with_rectangle((width + 2, 0, strip_columns, strip_rows), strip)
    };
    let mut apng = Apng::create(&video, 160, 96, 32, 20);
    apng.push_for(&picture(BLACK, BLACK), (1, 1));
    for _ in 0..10 {
        apng.push_for(&picture(BLACK, [80; 3]), (1, 1));
    }
    apng.push(&picture(WHITE, [115; 3]));
    for index in 1..20 {
        let colour = if index % 2 == 0 { WHITE } else { BLACK };
        apng.push(&picture(colour, colour));
    }
    apng.push(&picture(BLACK, BLACK));
    apng.finish();
    first_failure_card(&directory, &video, rule_set)
}

/// The card of the first failure of `video` in the HTML report of `rule_set`.
fn first_failure_card(directory: &Path, video: &Path, rule_set: &str) -> String {
    let html_path = directory.join("report.html");

    let output = seizurecheck([
        "--rule-set".as_ref(),
        rule_set.as_ref(),
        "--html".as_ref(),
        html_path.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let html = fs::read_to_string(&html_path).expect("the HTML report exists");
    failure_cards(&html)[0].to_owned()
}

#[test]
fn a_second_count_close_to_the_check_marks_its_pixels_and_gives_both_counts() {
    let card = card_of_flashes_beside_a_strip("itu-r-bt1702-3", (100, 80), (1, 80));

    assert!(
        card.contains(
            "in white. The check counted 8,080 pixels over the limit, a second count 8,000. The \
             white pixels are all 8,000 of the second count, 52% of the frame, each with at least 7 luminance transitions"
        ),
        "{card}"
    );
    assert!(!card.contains("No pixels are marked"), "{card}");
    // The outline is that of the check on every picture, so it holds the strip.
    let outlines: Vec<&str> = card
        .split("<rect class=\"outline-outer\"")
        .skip(1)
        .filter_map(|outline| outline.split_once('>').map(|(rectangle, _)| rectangle))
        .collect();
    assert_eq!(outlines.len(), 3, "{card}");
    assert!(outlines.iter().all(|&outline| outline == outlines[0]));
    assert!(outlines[0].contains("width=\"103\""), "{}", outlines[0]);
}

/// ITU-R counts luminance transitions in two ways, and the larger count is the flash area. The
/// first column of the square fails only the count within 66 ms, as a slow rise before the burst
/// takes the place of its first transition in the other one. The strip fails only that other count,
/// and only when the frames long before are counted. So the second count misses the strip, and the
/// flash area stays as large.
#[test]
fn a_second_count_as_large_with_another_rectangle_says_so() {
    let directory = scratch("a_second_count_as_large_with_another_rectangle");
    let video = directory.join("two-readings.apng");
    let picture = |square, column, strip| {
        Picture::filled(160, 96, BLACK)
            .with_rectangle((0, 0, 100, 80), square)
            .with_rectangle((0, 0, 1, 80), column)
            .with_rectangle((102, 0, 1, 80), strip)
    };
    let mut apng = Apng::create(&video, 160, 96, 32, 20);
    apng.push_for(&picture(BLACK, BLACK, BLACK), (1, 1));
    apng.push_for(&picture(BLACK, BLACK, [80; 3]), (9, 1));
    for level in [38, 56, 68, 79, 89, 96, 103, 110] {
        apng.push(&picture(BLACK, [level; 3], [80; 3]));
    }
    apng.push_for(&picture(BLACK, [110; 3], [80; 3]), (18, 20));
    apng.push(&picture(WHITE, WHITE, [115; 3]));
    for index in 1..20 {
        let colour = if index % 2 == 0 { WHITE } else { BLACK };
        apng.push(&picture(colour, colour, colour));
    }
    apng.push(&picture(BLACK, BLACK, BLACK));
    apng.finish();

    let card = first_failure_card(&directory, &video, "itu-r-bt1702-3");

    assert!(
        card.contains(
            "in white. The check counted 8,000 pixels over the limit, a second count as many, which \
             may not all be the same pixels. The white pixels are all 8,000 of the second count, \
             52% of the frame, each with at least 7 luminance transitions"
        ),
        "{card}"
    );
}

#[test]
fn a_close_second_count_of_a_window_says_so() {
    // The window of WCAG is 341 by 256 pixels of a frame of 1920 by 1080, so here it holds the
    // whole rectangle and the strip.
    let card = card_of_flashes_beside_a_strip("wcag-2-2-sc-2-3-1", (20, 16), (1, 6));

    assert!(
        card.contains(
            "in white. The check counted 326 pixels over the limit in the window with the most of \
             them, a second count 320. The white pixels are all 320 of the second count, 2% of \
             the frame, each with at least 7 luminance transitions"
        ),
        "{card}"
    );
}

#[test]
fn a_second_count_far_from_the_check_marks_nothing_and_gives_both_counts() {
    let card = card_of_flashes_beside_a_strip("itu-r-bt1702-3", (100, 80), (3, 80));

    assert!(
        card.contains(
            "No pixels are marked: seizurecheck could not count the frames before this failure a \
             second time with the same result. The check counted 8,240 pixels over the limit, the \
             second count 8,000."
        ),
        "{card}"
    );
    assert!(!card.contains("in white"), "{card}");
}

/// The key frame of the flashing pictures does not repeat the header that crops them, so a seek to it would give
/// the second count the pictures with the crop before.
#[test]
fn a_failure_after_a_change_of_the_crop_has_its_pixels_marked() {
    for (name, pixels) in [
        ("h264-crop-in-a-header-that-is-not-repeated.flv", "12,288"),
        (
            "h264-moved-crop-in-a-header-that-is-not-repeated.flv",
            "3,072",
        ),
    ] {
        assert_marks(name, pixels);
    }
}

/// Asserts that the report marks `pixels` pixels for the first failure of a fixture against ITU-R BT.1702-3.
fn assert_marks(name: &str, pixels: &str) {
    let directory = scratch(name);
    let html_path = directory.join("report.html");

    let output = seizurecheck([
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--html".as_ref(),
        html_path.as_os_str(),
        support::fixture(name).as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let html = fs::read_to_string(&html_path).expect("the HTML report exists");
    let card = failure_cards(&html)[0];
    let marked = format!("in white: {pixels} pixels");
    assert!(card.contains(&marked), "{name}: {card}");
}

#[test]
fn a_failure_for_scene_changes_says_that_no_pixels_are_marked() {
    let directory = scratch("a_failure_for_scene_changes_says_that_no_pixels_are_marked");
    let html_path = directory.join("report.html");

    let output = seizurecheck([
        "--rule-set".as_ref(),
        "nhk-jba-2020".as_ref(),
        "--html".as_ref(),
        html_path.as_os_str(),
        flashing_video().as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let html = fs::read_to_string(&html_path).expect("the HTML report exists");
    let scene_changes: Vec<&str> = failure_cards(&html)
        .into_iter()
        .filter(|card| card.contains("<h3>Scene changes"))
        .collect();
    assert_ne!(scene_changes.len(), 0, "{html}");
    for card in scene_changes {
        assert!(
            card.contains(
                "No pixels are marked: scene changes are counted over the whole picture."
            ),
            "{card}"
        );
        assert!(!card.contains("in white:"), "{card}");
    }
}

/// How many still frames `html` shows. A marked picture has another caption.
fn stills_in(html: &str) -> usize {
    ["First frame at ", "Last frame at ", "Frame at "]
        .iter()
        .map(|caption| html.matches(&format!("<figcaption>{caption}")).count())
        .sum()
}

fn decode_still(html: &str) -> Picture {
    decode_nth_still(html, 0)
}

/// How many still frames the HTML report holds for `failures`: one for a failure of one frame,
/// and two, its first and its last frame, for a longer one.
fn stills_of<'a>(failures: impl IntoIterator<Item = &'a Value>) -> usize {
    failures
        .into_iter()
        .map(|failure| {
            if failure["start"] == failure["end"] {
                1
            } else {
                2
            }
        })
        .sum()
}

/// The still frames of every failure of `report`, as [`stills_of`] counts them.
fn stills_of_report(report: &Value) -> usize {
    stills_of(
        report["rule_sets"]
            .as_array()
            .expect("a list")
            .iter()
            .flat_map(|entry| entry["failures"].as_array().expect("a list")),
    )
}

/// The still of failure `n`, counted from 0 in the order of the report, as a picture.
fn decode_nth_still(html: &str, n: usize) -> Picture {
    let address = html
        .split("data:image/png;base64,")
        .nth(n + 1)
        .expect("a still");
    let end = address.find('"').expect("the end of the address");
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&address[..end])
        .expect("base64");
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .expect("a PNG");
    let mut rgb = vec![0; reader.output_buffer_size().expect("a size")];
    let info = reader.next_frame(&mut rgb).expect("one frame");
    assert_eq!(info.color_type, png::ColorType::Rgb);
    rgb.truncate(info.buffer_size());
    Picture {
        width: info.width,
        height: info.height,
        rgb,
    }
}

impl Picture {
    fn pixel(&self, column: u32, row: u32) -> [u8; 3] {
        let at = usize::try_from((row * self.width + column) * 3).expect("in the picture");
        [self.rgb[at], self.rgb[at + 1], self.rgb[at + 2]]
    }
}

#[test]
fn the_test_inputs_decode_to_the_samples_they_were_written_with() {
    let directory = scratch("the_test_inputs_decode_to_the_samples_they_were_written_with");
    let path = directory.join("pattern.apng");
    let pictures: Vec<Picture> = (0u8..3)
        .map(|index| {
            let rgb = (0..16 * 8 * 3)
                .map(|sample: u32| {
                    u8::try_from((sample * 7 + u32::from(index) * 50) % 256).expect("a byte")
                })
                .collect();
            Picture {
                width: 16,
                height: 8,
                rgb,
            }
        })
        .collect();
    write_apng(&path, 20, pictures.iter());

    let options = seizurecheck_decode::Options {
        loop_tail: std::time::Duration::ZERO,
        ..seizurecheck_decode::Options::default()
    };
    let video = seizurecheck_decode::VideoFile::open_with(&path, &options).expect("the file opens");
    let mut row = Vec::new();
    let mut decoded = 0;
    for (frame, picture) in video.zip(&pictures) {
        let frame = frame.expect("a frame");
        let mut samples = Vec::new();
        for index in 0..8 {
            seizurecheck_core::conversion::rgb_row(&frame, index, &mut row);
            samples.extend(
                row.iter()
                    .flat_map(|pixel| pixel.map(|value| u8::try_from(value).expect("8 bits"))),
            );
        }
        assert_eq!(samples, picture.rgb);
        decoded += 1;
    }
    assert_eq!(decoded, 3);
}

#[test]
fn the_reports_name_the_sequence_timing_of_h264_in_a_transport_stream() {
    let html = scratch("h264-field-clock").join("fields.html");
    let output = seizurecheck([
        fixture("h264-field-patch-tff.ts").as_os_str(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        "--html".as_ref(),
        html.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    assert_eq!(report["presentation"]["interval_origin"], "h264_vui");
    let html = fs::read_to_string(html).unwrap();
    assert!(html.contains("Duration provenance: H.264 sequence timing"));
}

#[test]
fn the_still_of_a_failure_found_in_the_fields_shows_its_source_field() {
    for (name, field, inside) in [
        ("ffv1-field-patch-tff.avi", "bottom", BLACK),
        ("ffv1-field-patch-bff.avi", "top", WHITE),
    ] {
        let directory = scratch(&format!("field-presentation-{field}"));
        let html_path = directory.join("report.html");
        let file = fixture(name);
        let output = seizurecheck([
            file.as_os_str(),
            "--rule-set".as_ref(),
            "wcag-2-2-sc-2-3-1".as_ref(),
            "--json".as_ref(),
            "-".as_ref(),
            "--html".as_ref(),
            html_path.as_os_str(),
        ]);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        let report = support::json(&output);
        let failure = &report["presentation"]["failures"][0];
        assert_eq!(failure["first"]["sample"], 7);
        assert_eq!(failure["first"]["picture"], 3);
        assert_eq!(failure["first"]["field"], field);
        assert_eq!(failure["first"]["time"]["numerator"], 7);
        assert_eq!(failure["first"]["time"]["denominator"], 50);
        // A field names the frame it belongs to, the second field too.
        assert_eq!(failure["first"]["time"]["frame"], 3);
        assert_eq!(failure["last"]["sample"], 49);
        assert_eq!(failure["last"]["time"]["frame"], 24);
        assert_eq!(failure["still"], failure["first"]);
        assert_eq!(support::not_checked(&report), ["moving-flashes"]);
        let html = std::fs::read_to_string(html_path).unwrap();
        assert!(html.contains("spatial-bob-repeat"));
        assert!(html.contains("25 source pictures; 50 presentation samples"));
        assert!(html.contains("Duration provenance: AVI stream header"));
        assert!(html.contains(&format!(
            "First frame at 0:00.14 (frame 3), flash area outlined; source picture 3, {field} \
             field, presentation sample 7"
        )));
        // The last still names the source picture and field of the last failing sample.
        assert!(
            html.contains(", presentation sample 49; indices start at 0"),
            "{html}"
        );
        let still = decode_still(&html);
        assert_eq!((still.width, still.height), (100, 64));
        for row in 0..64 {
            assert_eq!(still.pixel(50, row), inside);
            assert_eq!(still.pixel(5, row), BLACK);
        }
    }
}

#[test]
fn the_html_report_names_the_measurement_of_each_failure() {
    let directory = scratch("found-in-html");
    let html_path = directory.join("report.html");
    let output = seizurecheck([
        fixture("ffv1-field-patch-tff.avi").as_os_str(),
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--html".as_ref(),
        html_path.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let html = fs::read_to_string(html_path).unwrap();
    let frames = "Found in the frames as decoded, both fields woven into one picture.";
    let fields = "Found in the fields, each shown on its own.";
    // The stationary pattern is found in the frames, the luminance flash in the fields.
    let cards: Vec<&str> = html
        .split("<article class=\"card failure\">")
        .skip(1)
        .collect();
    assert_eq!(cards.len(), 2);
    for card in cards {
        let card = card.split("</article>").next().unwrap();
        if card.contains("Stationary pattern") {
            assert!(card.contains(frames) && !card.contains(fields), "{card}");
        } else {
            assert!(card.contains("Luminance flashes"), "{card}");
            assert!(card.contains(fields) && !card.contains(frames), "{card}");
        }
    }
}

#[test]
fn the_html_report_says_where_the_fields_stopped() {
    let directory = scratch("fields-stopped-part-way");
    let html_path = directory.join("report.html");
    let output = seizurecheck([
        fixture("mpeg2-field-patch-missing-a-late-pts.ts").as_os_str(),
        "--html".as_ref(),
        html_path.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = stdout(&output);
    assert!(
        summary.contains("The fields were measured up to 0:00.72 only, where the model stopped"),
        "{summary}"
    );
    let html = fs::read_to_string(html_path).unwrap();
    assert!(html.contains("The fields were measured up to 0:00.72 only"));
}

#[test]
fn a_file_the_field_model_refuses_at_its_first_picture_is_measured_as_frames() {
    // The second picture has no time, so the model cannot prove how long the first one lasts.
    let output = seizurecheck([
        fixture("mpeg2-field-patch-missing-pts.ts").as_os_str(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    // The woven comb of the frames fails the pattern rules.
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    assert!(report["presentation"].is_null());
    assert_eq!(
        support::not_checked(&report),
        ["moving-flashes", "flashes-between-fields"]
    );
    let failures = report["rule_sets"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|rule_set| rule_set["failures"].as_array().unwrap());
    assert!(
        failures
            .into_iter()
            .all(|failure| failure["found_in"].is_null())
    );
}

#[test]
fn the_fields_are_clipped_at_field_boundaries_without_counting_prefetch() {
    let file = fixture("ffv1-field-patch-tff.avi");
    // Each range holds the start of a frame, as the frames are measured over the same range:
    // the first begins on the bottom field of picture 3 and ends after the top field of 4.
    for (from, to, first, last, picture, field, samples, pictures) in [
        ("0.14", "0.17", 7, 8, 3, "bottom", 9, 5),
        ("0.16", "0.17", 8, 8, 4, "top", 9, 5),
    ] {
        let output = seizurecheck([
            file.as_os_str(),
            "--rule-set".as_ref(),
            "wcag-2-2-sc-2-3-1".as_ref(),
            "--from".as_ref(),
            from.as_ref(),
            "--to".as_ref(),
            to.as_ref(),
            "--json".as_ref(),
            "-".as_ref(),
        ]);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        let report = json(&output);
        let failure = &report["presentation"]["failures"][0];
        assert_eq!(failure["first"]["sample"], first);
        assert_eq!(failure["last"]["sample"], last);
        assert_eq!(failure["first"]["picture"], picture);
        assert_eq!(failure["first"]["field"], field);
        // The Ended sample and peeked next sample have both been decoded by now.
        // Neither contributes to the offered prefix represented by these counts.
        assert_eq!(report["presentation"]["samples"], samples);
        assert_eq!(report["presentation"]["source_pictures"], pictures);
        assert!(report["video"]["duration"].is_null());
    }
}

#[test]
fn every_pattern_failure_found_in_the_fields_names_its_source_field() {
    let directory = scratch("field-presentation-pattern");
    let html_path = directory.join("report.html");
    let file = fixture("ffv1-field-stripes-tff.avi");
    let output = seizurecheck([
        file.as_os_str(),
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--screen".as_ref(),
        "100x64mm".as_ref(),
        "--distance".as_ref(),
        "1000mm".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        "--html".as_ref(),
        html_path.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    let result = rule_set(&report, "itu-r-bt1702-3");
    let failures = result["failures"].as_array().unwrap();
    assert_ne!(failures.as_slice(), [] as [serde_json::Value; 0]);
    assert!(
        failures
            .iter()
            .all(|failure| failure["kind"] == "stationary_pattern")
    );
    let in_fields: Vec<(usize, &serde_json::Value)> = failures
        .iter()
        .enumerate()
        .filter(|(_, failure)| failure["found_in"] == "fields")
        .collect();
    assert_ne!(in_fields.len(), 0);
    let first_in_fields = in_fields[0].0;
    let identities = report["presentation"]["failures"].as_array().unwrap();
    assert_eq!(identities.len(), in_fields.len());
    for ((index, failure), identity) in in_fields.into_iter().zip(identities) {
        assert_eq!(identity["rule_set"], "itu-r-bt1702-3");
        assert_eq!(identity["failure"], index);
        assert_eq!(identity["first"]["time"], failure["start"]);
        assert_eq!(identity["last"]["time"], failure["end"]);
        assert_eq!(identity["still"], identity["first"]);
    }
    let html = fs::read_to_string(html_path).unwrap();
    assert_eq!(stills_in(&html), stills_of(failures));
    assert!(html.contains("source picture"));
    // The still of a failure found in the fields replays the fields.
    let still = decode_nth_still(&html, first_in_fields);
    for row in 0..64 {
        assert_eq!(still.pixel(2, row), WHITE);
        assert_eq!(still.pixel(7, row), BLACK);
    }
}

/// A grey frame of 64 by 36 pixels that never changes, shown twice at 20 frames per second.
/// Shared across read-only tests.
fn still_video() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let path = shared_dir().join("grey.apng");
        let grey = Picture::filled(64, 36, GREY);
        write_apng(&path, 20, [grey.clone(), grey].iter());
        path
    })
}

/// The whole summary of a video that passes every rule set: the answer and the exit code first,
/// one line per rule set by its short name in seizurecheck's order, and the footer of labelled
/// lines, on one screen. The editions, the analysis versions and the interpretations are in the
/// reports only.
#[test]
fn the_summary_of_a_pass_starts_with_the_answer_and_fits_one_screen() {
    let directory = scratch("the_summary_of_a_pass_starts_with_the_answer_and_fits_one_screen");
    let video = still_video();

    let output = seizurecheck_in(&directory, [video.as_os_str()]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let summary = stdout(&output);
    assert_eq!(summary, PASS_SUMMARY);
    assert_eq!(summary.lines().count(), 17);
    // Every line but a web address fits a terminal 100 columns wide.
    for line in summary.lines().filter(|line| !line.contains("https://")) {
        assert!(line.chars().count() <= 100, "{line}");
    }
}

/// A development build links `main`; a release links its tag.
const PASS_SUMMARY: &str = concat!(
    "✔ Passes 6 of 6 rule sets  exit code 0\n",
    "\n",
    "✔ WCAG 2.2 SC 2.3.1    pass\n",
    "✔ Trace 2024 proposal  pass\n",
    "✔ ISO 9241-391:2016    pass\n",
    "✔ ITU-R BT.1702-3      pass\n",
    "✔ Ofcom 2017           pass\n",
    "✔ NHK/JBA 2020         pass\n",
    "\n",
    "Video        0:00.10 long, analysed as a loop over 0:05.10, 102 frames measured, 64×36, no constant\n",
    "             frame rate, progressive, apng in apng\n",
    "Screen       assumed 1920×1080 full screen, patterns seen from 3–9 screen heights away\n",
    "             set yours (example): --screen 23in --distance 71cm\n",
    "Not checked  some flashes on an object that moves across the picture; a pass says nothing about them\n",
    "             https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md\n",
    "Report       grey.apng.seizurecheck.html\n",
    "Help         https://github.com/martinfrancois/seizurecheck/blob/main/docs/reading-the-output.md\n",
);

/// The whole summary of a video that fails two rule sets: under each its first failure with the
/// time span and each measured value against its limit, then its warning, in aligned columns
/// that wrap between the parts of a failure.
#[test]
fn the_summary_of_a_fail_names_each_failure_under_its_rule_set() {
    let directory = scratch("the_summary_of_a_fail_names_each_failure_under_its_rule_set");
    let video = flashing_video();

    let output = seizurecheck_in(
        &directory,
        [
            "--rule-set".as_ref(),
            "itu-r-bt1702-3,ofcom-2017".as_ref(),
            video.as_os_str(),
        ],
    );

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), FAIL_SUMMARY);
}

const FAIL_SUMMARY: &str = concat!(
    "✘ Fails 2 of 2 rule sets                                                               exit code 1\n",
    "\n",
    "✘ ITU-R BT.1702-3  fail  0:00.35–0:05.95  luminance flashes: 20 transitions a second (max 6),\n",
    "                                          100% of the frame (max 25%)\n",
    "                                          from 0:00.35 of the file in the first pass to 0:00.95 in\n",
    "                                          the sixth pass\n",
    "                         0:00.20–0:05.95  warning: flashing near the limits for a long stretch, on\n",
    "                                          100% of the frame (limit 25%); changes no verdict\n",
    "                                          from 0:00.20 of the file in the first pass to 0:00.95 in\n",
    "                                          the sixth pass\n",
    "✘ Ofcom 2017       fail  0:00.35–0:05.95  luminance flashes: 20 transitions a second (max 6),\n",
    "                                          100% of the frame (max 25%)\n",
    "                                          from 0:00.35 of the file in the first pass to 0:00.95 in\n",
    "                                          the sixth pass\n",
    "                         0:00.20–0:05.95  warning: flashing near the limits for a long stretch, on\n",
    "                                          100% of the frame (limit 25%); changes no verdict\n",
    "                                          from 0:00.20 of the file in the first pass to 0:00.95 in\n",
    "                                          the sixth pass\n",
    "\n",
    "Video        0:01.00 long, analysed as a loop over 0:06.00, 120 frames measured, 64×36, no constant\n",
    "             frame rate, progressive, apng in apng\n",
    "Screen       assumed 1920×1080 full screen, patterns seen from 3–9 screen heights away\n",
    "             set yours (example): --screen 23in --distance 71cm\n",
    "Not checked  some flashes on an object that moves across the picture; a pass says nothing about them\n",
    "             https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md\n",
    "Report       flashing.apng.seizurecheck.html\n",
    "Help         https://github.com/martinfrancois/seizurecheck/blob/main/docs/reading-the-output.md\n",
);

/// The first line is the answer: a symbol and the words for a fail or a pass, how many rule sets
/// fail of how many, and the exit code; one rule set takes the singular.
#[test]
fn the_first_line_gives_the_answer_and_the_exit_code() {
    let flashing = flashing_video();
    let grey = still_video();

    for (arguments, answer, exit) in [
        (
            vec!["--no-html".as_ref(), flashing.as_os_str()],
            "✘ Fails 6 of 6 rule sets",
            1,
        ),
        (
            vec!["--no-html".as_ref(), grey.as_os_str()],
            "✔ Passes 6 of 6 rule sets",
            0,
        ),
        (
            vec![
                "--no-html".as_ref(),
                "--rule-set".as_ref(),
                "ofcom-2017".as_ref(),
                flashing.as_os_str(),
            ],
            "✘ Fails 1 of 1 rule set",
            1,
        ),
        (
            vec![
                "--no-html".as_ref(),
                "--rule-set".as_ref(),
                "ofcom-2017".as_ref(),
                grey.as_os_str(),
            ],
            "✔ Passes 1 of 1 rule set",
            0,
        ),
    ] {
        let output = seizurecheck(&arguments);

        assert_eq!(output.status.code(), Some(exit));
        let summary = stdout(&output);
        let first = summary.lines().next().expect("a first line");
        let (words, code) = first.rsplit_once("  ").expect("two columns");
        assert_eq!(words.trim_end(), answer, "{summary}");
        assert_eq!(code, format!("exit code {exit}"), "{summary}");
    }
}

/// Without `--html` a run that prints the summary writes the HTML report into the working
/// directory, under the file's name with `.seizurecheck.html` added, and the summary's line
/// labelled "Report" gives its path.
#[test]
fn a_run_writes_the_html_report_without_being_asked_and_names_it() {
    let directory = scratch("a_run_writes_the_html_report_without_being_asked");
    let video = flashing_video();
    let working = directory.join("working");
    fs::create_dir(&working).expect("the working directory is created");

    let json_path = directory.join("report.json");

    let output = seizurecheck_in(
        &working,
        ["--json".as_ref(), json_path.as_os_str(), video.as_os_str()],
    );

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        labelled_values(&stdout(&output), "Report"),
        ["flashing.apng.seizurecheck.html"]
    );
    let html = fs::read_to_string(working.join("flashing.apng.seizurecheck.html"))
        .expect("the automatic HTML report exists");
    assert!(html.starts_with("<!DOCTYPE html>"), "{}", &html[..40]);
    assert_eq!(stills_in(&html), stills_of_report(&json_file(&json_path)));
    assert_eq!(entries(&working), ["flashing.apng.seizurecheck.html"]);
}

/// The names in `directory`, sorted.
fn entries(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .expect("the directory is read")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// `--html PATH` chooses where the report goes, and the summary names that path.
#[test]
fn the_summary_names_the_path_html_chose() {
    let directory = scratch("the_summary_names_the_path_html_chose");
    let video = flashing_video();
    let working = directory.join("working");
    fs::create_dir(&working).expect("the working directory is created");
    let html = directory.join("chosen.html");

    let output = seizurecheck_in(
        &working,
        ["--html".as_ref(), html.as_os_str(), video.as_os_str()],
    );

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        labelled_values(&stdout(&output), "Report"),
        [html.display().to_string()]
    );
    assert!(html.exists());
    assert_eq!(entries(&working), Vec::<String>::new());
}

/// A path with a space at its start and two in a row stays as it was given, since without them
/// it names another file.
#[test]
fn the_summary_keeps_the_spaces_of_the_path() {
    let directory = scratch("the_summary_keeps_the_spaces_of_the_path");
    let video = flashing_video();
    let working = directory.join("working");
    fs::create_dir(&working).expect("the working directory is created");

    let output = seizurecheck_in(
        &working,
        [
            "--html".as_ref(),
            " chosen  report.html".as_ref(),
            video.as_os_str(),
        ],
    );

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        labelled_values(&stdout(&output), "Report"),
        [" chosen  report.html"]
    );
    assert!(working.join(" chosen  report.html").exists());
}

/// `--no-html` writes no HTML report, and the summary says so; with `--html` it is refused.
#[test]
fn no_html_writes_no_report_and_takes_no_html() {
    let directory = scratch("no_html_writes_no_report_and_takes_no_html");
    let video = flashing_video();
    let working = directory.join("working");
    fs::create_dir(&working).expect("the working directory is created");

    let output = seizurecheck_in(&working, ["--no-html".as_ref(), video.as_os_str()]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        labelled_values(&stdout(&output), "Report"),
        ["not written, as --no-html asked; run again with --json - to list every failure"]
    );
    assert_eq!(entries(&working), Vec::<String>::new());

    let html = directory.join("report.html");
    let both = seizurecheck_in(
        &working,
        [
            "--no-html".as_ref(),
            "--html".as_ref(),
            html.as_os_str(),
            video.as_os_str(),
        ],
    );
    assert_eq!(both.status.code(), Some(3), "{}", stderr(&both));
    assert_eq!(stdout(&both), "");
    assert!(stderr(&both).contains("--no-html"), "{}", stderr(&both));
    assert!(!html.exists());
}

/// A run whose standard output is the JSON report prints no summary, so it writes no report it
/// was not asked for.
#[test]
fn json_on_standard_output_writes_no_html_report_unasked() {
    let directory = scratch("json_on_standard_output_writes_no_html_report_unasked");
    let video = flashing_video();
    let working = directory.join("working");
    fs::create_dir(&working).expect("the working directory is created");

    let output = seizurecheck_in(
        &working,
        ["--json".as_ref(), "-".as_ref(), video.as_os_str()],
    );

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(entries(&working), Vec::<String>::new());
}

/// Runs the command in `working` with `temporary` as the directory for temporary files.
fn seizurecheck_with_temporary(
    working: &Path,
    temporary: &Path,
    video: &Path,
) -> std::process::Output {
    // Under the umask 022 a report shaped by the umask alone would be readable by others, so the
    // check of the report's permissions sees the difference.
    let mut command = if cfg!(unix) {
        let mut shell = std::process::Command::new("sh");
        shell.args([
            "-c",
            "umask 022 && exec \"$@\"",
            "sh",
            env!("CARGO_BIN_EXE_seizurecheck"),
        ]);
        shell
    } else {
        std::process::Command::new(env!("CARGO_BIN_EXE_seizurecheck"))
    };
    command
        .current_dir(working)
        .env("TMPDIR", temporary)
        .env("TMP", temporary)
        .env("TEMP", temporary)
        .env_remove("NO_COLOR")
        .args(["--threads", "1"])
        .arg(video)
        .output()
        .expect("the seizurecheck binary starts")
}

/// A working directory that takes no report sends it to the directory for temporary files. Here
/// a directory stands at the report's name, so the report can't be moved there.
#[test]
fn a_working_directory_that_takes_no_report_sends_it_to_the_temporary_directory() {
    let directory = scratch("a_working_directory_that_takes_no_report_sends_it_to_the_temporary");
    let video = flashing_video();
    let working = directory.join("working");
    let temporary = directory.join("temporary");
    fs::create_dir_all(working.join("flashing.apng.seizurecheck.html"))
        .expect("a directory at the report's name");
    fs::create_dir(&temporary).expect("the temporary directory is created");

    let output = seizurecheck_with_temporary(&working, &temporary, video);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = temporary.join("flashing.apng.seizurecheck.html");
    assert_eq!(
        labelled_values(&stdout(&output), "Report"),
        [report.display().to_string()]
    );
    assert!(
        fs::read_to_string(&report)
            .expect("the report is in the temporary directory")
            .starts_with("<!DOCTYPE html>")
    );
    assert_eq!(entries(&working), ["flashing.apng.seizurecheck.html"]);
    // A temporary directory is often shared, and the report shows the video's frames.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::metadata(&report)
            .expect("the report")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

/// When neither directory takes the report, the summary says so and why, and the run keeps its
/// verdict and exit code: the report was not asked for.
#[test]
fn a_report_no_directory_takes_keeps_the_verdict() {
    let directory = scratch("a_report_no_directory_takes_keeps_the_verdict");
    let video = flashing_video();
    let working = directory.join("working");
    let temporary = directory.join("temporary");
    for blocked in [&working, &temporary] {
        fs::create_dir_all(blocked.join("flashing.apng.seizurecheck.html"))
            .expect("a directory at the report's name");
    }

    let output = seizurecheck_with_temporary(&working, &temporary, video);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let values = labelled_values(&stdout(&output), "Report");
    assert_eq!(values.len(), 1, "{values:?}");
    let report = &values[0];
    assert!(
        report
            .starts_with("not written, as no directory took it (flashing.apng.seizurecheck.html: "),
        "{report}"
    );
    assert!(
        report.ends_with(
            "); give one with --html PATH; run again with --json - to list every failure"
        ),
        "{report}"
    );
    assert_eq!(entries(&working), ["flashing.apng.seizurecheck.html"]);
    assert_eq!(entries(&temporary), ["flashing.apng.seizurecheck.html"]);
}

/// `bursts` bursts of flashing of the whole frame, 1 s each at 20 frames per second, each after
/// black: 5 s before the first, 3 s before each other one. The 5 s of the loop tail repeat that
/// black, so ITU-R BT.1702-3 fails once per burst, from about 5, 9, 13 and 17 s.
fn bursts(directory: &Path, bursts: usize) -> PathBuf {
    let path = directory.join(format!("{bursts}-bursts.apng"));
    let black = Picture::filled(64, 36, BLACK);
    let burst = alternating(&black, &Picture::filled(64, 36, WHITE), 20);
    let frames: Vec<Picture> = std::iter::repeat_n(&black, 40)
        .chain((0..bursts).flat_map(|_| std::iter::repeat_n(&black, 60).chain(&burst)))
        .cloned()
        .collect();
    write_apng(&path, 20, frames.iter());
    path
}

/// A rule set that fails many times shows its count of failures, its first failure in time, and
/// how many more the report holds, so a long film does not fill the screen. The JSON report keeps
/// every failure.
#[test]
fn a_rule_set_that_fails_more_than_once_shows_its_first_failure_and_counts_the_rest() {
    let directory = scratch("a_rule_set_that_fails_more_than_once_shows_its_first_failure");
    let video = bursts(&directory, 4);
    let report = json(&seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        video.as_os_str(),
    ]));
    let failures = report["rule_sets"][0]["failures"]
        .as_array()
        .expect("a list");
    assert_eq!(failures.len(), 4, "{failures:#?}");

    let output = seizurecheck_in(
        &directory,
        [
            "--rule-set".as_ref(),
            "itu-r-bt1702-3".as_ref(),
            video.as_os_str(),
        ],
    );

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = stdout(&output);
    let rows = rows_of(&summary, "ITU-R BT.1702-3");
    assert_eq!(rows.len(), 1, "{summary}");
    let (span, words) = &rows[0];
    assert!(span.starts_with("0:05."), "{summary}");
    assert!(words.ends_with("  +3 more failures"), "{summary}");
    assert_eq!(
        labelled_values(&summary, "Report"),
        ["4-bursts.apng.seizurecheck.html"],
        "{summary}"
    );
}

/// Without an HTML report the summary cannot point to one, so it says how to list every failure.
#[test]
fn without_an_html_report_the_rest_of_the_failures_are_one_option_away() {
    let directory = scratch("without_an_html_report_the_rest_of_the_failures_are_one_option_away");
    let video = bursts(&directory, 2);

    let output = seizurecheck_in(
        &directory,
        [
            "--no-html".as_ref(),
            "--rule-set".as_ref(),
            "itu-r-bt1702-3".as_ref(),
            video.as_os_str(),
        ],
    );

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = stdout(&output);
    let rows = rows_of(&summary, "ITU-R BT.1702-3");
    assert_eq!(rows.len(), 1, "{summary}");
    assert!(rows[0].1.ends_with("  +1 more failure"), "{summary}");
    assert_eq!(
        labelled_values(&summary, "Report"),
        ["not written, as --no-html asked; run again with --json - to list every failure"],
        "{summary}"
    );
}

/// A single failure is shown, with no line about more.
#[test]
fn a_rule_set_that_fails_once_shows_that_failure_and_nothing_more() {
    let directory = scratch("a_rule_set_that_fails_once_shows_that_failure_and_nothing_more");
    let video = bursts(&directory, 1);

    let output = seizurecheck_in(
        &directory,
        [
            "--no-html".as_ref(),
            "--rule-set".as_ref(),
            "itu-r-bt1702-3".as_ref(),
            video.as_os_str(),
        ],
    );

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = stdout(&output);
    let rows = rows_of(&summary, "ITU-R BT.1702-3");
    assert_eq!(rows.len(), 1, "{summary}");
    assert!(rows[0].0.starts_with("0:05."), "{summary}");
    assert!(!summary.contains("more failure"), "{summary}");
}

/// A report path in a directory that does not exist is refused before the file to check is read:
/// the input path does not exist either, and the refusal names the report, not the input.
#[test]
fn a_report_in_a_missing_directory_is_refused_before_the_file_is_read() {
    let directory = scratch("a_report_in_a_missing_directory_is_refused_before_the_file_is_read");
    let missing_directory = directory.join("no-such-directory");
    let missing_input = directory.join("missing.mp4");
    for (option, report_name) in [("--json", "report.json"), ("--html", "report.html")] {
        let report = missing_directory.join(report_name);

        let output = seizurecheck([
            option.as_ref(),
            report.as_os_str(),
            missing_input.as_os_str(),
        ]);

        assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
        assert_eq!(stdout(&output), "");
        assert_eq!(
            stderr(&output),
            format!(
                "seizurecheck: {option} {}: the directory {} does not exist. Nothing was \
                 checked. There is no verdict.\n",
                report.display(),
                missing_directory.display()
            )
        );
        assert!(
            !stderr(&output).contains("missing.mp4"),
            "{}",
            stderr(&output)
        );
        assert!(!missing_directory.exists());
    }
}

/// A report path under a regular file, where no file can be created, is refused before the file
/// to check is read, for both report options and without naming a side file. Checking under a
/// regular file stands in for a directory without write permission, which root can write into
/// all the same.
#[test]
fn a_report_under_a_regular_file_is_refused_before_the_file_is_read() {
    let directory = scratch("a_report_under_a_regular_file_is_refused_before_the_file_is_read");
    let regular_file = directory.join("file.txt");
    fs::write(&regular_file, "kept\n").expect("the regular file is written");
    let missing_input = directory.join("missing.mp4");
    for (option, report_name) in [("--json", "report.json"), ("--html", "report.html")] {
        let report = regular_file.join(report_name);

        let output = seizurecheck([
            option.as_ref(),
            report.as_os_str(),
            missing_input.as_os_str(),
        ]);

        assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
        assert_eq!(stdout(&output), "");
        let message = stderr(&output);
        assert!(
            message.starts_with(&format!(
                "seizurecheck: {option} {}: cannot create a file in {}: ",
                report.display(),
                regular_file.display()
            )),
            "{message}"
        );
        assert!(
            message.ends_with(". Nothing was checked. There is no verdict.\n"),
            "{message}"
        );
        assert!(!message.contains("missing.mp4"), "{message}");
        assert!(!message.contains(".seizurecheck-partial"), "{message}");
        assert_eq!(
            fs::read_to_string(&regular_file).expect("the regular file is readable"),
            "kept\n"
        );
    }
}

/// The words of `summary`, each line's run of spaces and each wrap one space.
fn words(summary: &str) -> String {
    summary.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The JSON report, the summary and the HTML report of a check of the fixture `name` under
/// ITU-R BT.1702-3, and the exit code.
fn timecode_reports_of(name: &str) -> (Option<i32>, Value, String, String) {
    let directory = scratch(&format!("reports_of_{}", name.replace(['.', '-'], "_")));
    let json_path = directory.join("report.json");
    let html_path = directory.join("report.html");
    let output = seizurecheck([
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--json".as_ref(),
        json_path.as_os_str(),
        "--html".as_ref(),
        html_path.as_os_str(),
        fixture(name).as_os_str(),
    ]);
    let report = json_file(&json_path);
    assert_eq!(schema_errors(&report), Vec::<String>::new());
    (
        output.status.code(),
        report,
        stdout(&output),
        fs::read_to_string(&html_path).expect("the HTML report exists"),
    )
}

/// A failure in a file that states the timecode of its first frame gives the timecode and the
/// frame of its first and last frames in all three reports. `ffprobe` 8.1.2 gives the MXF file
/// the format tag `timecode=10:00:00:00`, the MOV file the same tag on its video stream and its
/// `tmcd` track, both an `r_frame_rate` of 25/1 and a first frame at 0 s. The flash starts at
/// 1 s, frame 25, and the limit breaks at frame 44, 1.76 s in: 10:00:01:19.
#[test]
fn a_failure_gives_the_timecode_and_frame_the_container_s_start_timecode_counts_to() {
    for name in ["timecode-10h-flash.mxf", "timecode-10h-flash.mov"] {
        let (code, report, summary, html) = timecode_reports_of(name);

        assert_eq!(code, Some(1), "{name}");
        assert_eq!(
            report["video"]["timecode"],
            serde_json::json!({
                "start": "10:00:00:00",
                "source": "container",
                "frames_per_second": 25,
                "drop_frame": false
            }),
            "{name}"
        );
        let failure = &report["rule_sets"][0]["failures"][0];
        assert_eq!(failure["start"]["frame"], 44, "{name}");
        assert_eq!(failure["start"]["timecode"], "10:00:01:19", "{name}");
        let last = failure["end"]["frame"].as_u64().expect("a frame");
        let end = format!("10:00:{:02}:{:02}", last / 25, last % 25);
        assert_eq!(failure["end"]["timecode"], end.as_str(), "{name}");
        let frames = format!(
            "timecode 10:00:01:19–{end}, frames 44–{last} ({} frames)",
            last - 43
        );
        assert!(words(&summary).contains(&frames), "{summary}");
        assert!(
            labelled_values(&summary, "Video")
                .join(" ")
                .ends_with(", timecode 10:00:00:00 in the container"),
            "{summary}"
        );
        let heading = format!(
            "10:00:01:19 (0:01.76, frame 44) to {end} (0:0{}.{:02}, frame {last}), {} frames",
            last * 4 / 100,
            last * 4 % 100,
            last - 43
        );
        assert!(html.contains(&heading), "{heading}\n{html}");
    }
}

/// At 29.97 frames a second in drop frame, the timecode leaves out the labels 00 and 01 at the
/// start of each minute but every tenth. `ffprobe` 8.1.2 gives the MOV file the tag
/// `timecode=00:00:59;00` and an `r_frame_rate` of 30000/1001. The limit breaks at frame 53,
/// 1.768 s in, after the minute turns: 1770 + 53 frames from 00:00:00;00 is 00:01:00;25.
#[test]
fn a_drop_frame_timecode_leaves_out_the_labels_at_the_turn_of_the_minute() {
    let (code, report, summary, html) = timecode_reports_of("timecode-drop-frame-flash.mov");

    assert_eq!(code, Some(1));
    assert_eq!(report["video"]["timecode"]["drop_frame"], true);
    assert_eq!(report["video"]["timecode"]["frames_per_second"], 30);
    let start = &report["rule_sets"][0]["failures"][0]["start"];
    assert_eq!(start["frame"], 53);
    assert_eq!(start["timecode"], "00:01:00;25");
    assert!(
        words(&summary).contains("timecode 00:01:00;25–"),
        "{summary}"
    );
    assert!(html.contains("00:01:00;25 (0:01.76, frame 53)"), "{html}");
}

/// A transport stream states its timecode only in the group of pictures headers of its MPEG-2
/// video. Its first frame is at 1.44 s of the stream's clock, which is time 0 of the report.
#[test]
fn a_timecode_the_stream_states_counts_from_the_first_frame() {
    let (code, report, _, _) = timecode_reports_of("timecode-gop-flash.ts");

    assert_eq!(code, Some(1));
    assert_eq!(report["video"]["timecode"]["source"], "stream");
    assert_eq!(report["video"]["timecode"]["start"], "10:00:00:00");
    let start = &report["rule_sets"][0]["failures"][0]["start"];
    assert_eq!(start["frame"], 44);
    assert_eq!(start["timecode"], "10:00:01:19");
}

/// Every time of a video with a frame rate has a frame, and a file that states no timecode
/// gives none.
#[test]
fn a_file_without_a_timecode_gives_frames_and_no_timecode() {
    let (_, report, summary, html) = timecode_reports_of("h264-missing-frame.mkv");

    assert_eq!(report["video"]["timecode"], Value::Null);
    let first = &report["video"]["empty_frame_slots"]["first"];
    assert_eq!(first["timecode"], Value::Null);
    assert!(first["frame"].is_u64(), "{first}");
    assert!(!summary.contains("timecode"), "{summary}");
    assert!(!html.contains("timecode"), "{html}");
}

#[test]
fn red_transition_luminances_reach_both_reports() {
    let directory = scratch("red_transition_luminances");
    let video = directory.join("red.apng");
    let html = directory.join("report.html");
    let frames = alternating(
        &Picture::filled(64, 36, [255, 0, 0]),
        &Picture::filled(64, 36, BLACK),
        20,
    );
    write_apng(&video, 20, frames.iter());
    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        "--html".as_ref(),
        html.as_os_str(),
        video.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    assert_eq!(schema_errors(&report), Vec::<String>::new());
    for entry in report["rule_sets"].as_array().expect("rule sets") {
        let failure = entry["failures"]
            .as_array()
            .expect("failures")
            .iter()
            .find(|failure| failure["kind"] == "red_flash")
            .expect("red flash failure");
        assert_eq!(
            failure["red_transition"],
            serde_json::json!({
                "status": "measured",
                "red_cd_m2": 42.520_141_601_562_5,
                "other_cd_m2": 0
            }),
            "{}",
            entry["id"]
        );
    }
    let html = fs::read_to_string(html).expect("HTML report");
    assert!(html.contains("42.520142 cd/m² at saturated red and 0 cd/m² at the other colour"));
}

#[test]
fn the_pictures_that_ffmpeg_does_not_return_of_a_vvc_video_are_said() {
    let summary_of = |name: &str| {
        let output = seizurecheck([fixture(name).as_os_str()]);
        assert!(
            matches!(output.status.code(), Some(0 | 1)),
            "{name}: {}",
            stderr(&output)
        );
        stdout(&output)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let joined = summary_of("vvc-joined-without-the-pictures-that-wait.mp4");
    // The new sequence starts at frame 24 of the whole video.
    let words = "Left out 4 pictures that FFmpeg dropped at 0:00.96, where the video goes on with a new \
                 sequence, as a file has where it joins two recordings. They predict from pictures \
                 before that place or still waited to be shown when it came. The number can include \
                 pictures that the stream marks as not to be shown, a mark seizurecheck does not \
                 read. A player may show them, and the verdicts say nothing about them.";
    assert!(joined.contains(words), "{joined}");
    let from_inside = summary_of("vvc-from-a-clean-random-access-picture.ts");
    assert!(
        from_inside.contains("which predicts from pictures the file does not hold"),
        "{from_inside}"
    );
    assert!(!summary_of("vvc.mp4").contains("Left out"));
}

#[test]
fn the_pictures_dropped_where_a_file_joins_two_recordings_are_said() {
    let id = "pictures-dropped-at-a-sequence-start";
    let joined = fixture("hevc-joined-after-an-end-of-sequence.hevc");
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), joined.as_os_str()]);
    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{}",
        stderr(&output)
    );
    let report = json(&output);
    let dropped = &report["video"]["dropped_pictures"];
    assert_eq!(dropped["count"], 5, "{dropped}");
    assert_eq!(dropped["places"], 1, "{dropped}");
    // Frames 0 to 6 come before the join.
    assert_eq!(dropped["first"]["seconds"], 0.28, "{dropped}");
    assert_eq!(dropped["last"], dropped["first"], "{dropped}");
    for entry in report["rule_sets"].as_array().expect("a list") {
        let interpretation = entry["interpretations"]
            .as_array()
            .expect("a list of interpretations")
            .iter()
            .find(|interpretation| interpretation["id"] == id)
            .unwrap_or_else(|| panic!("{} lacks {id}", entry["id"]));
        assert_eq!(
            interpretation["title"],
            "FFmpeg dropped 5 pictures of the video at the start of a sequence inside it, as a file \
             has where it joins two recordings: pictures that predict from pictures before that \
             place, or that still waited to be shown when it came. seizurecheck did not analyse \
             them. A player may show them."
        );
    }

    let summary_of = |file: &std::path::Path| {
        stdout(&seizurecheck([file.as_os_str()]))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let summary = summary_of(&joined);
    assert!(
        summary.contains(
            "Left out 5 pictures that FFmpeg dropped at 0:00.28, where the video goes on with a new \
             sequence, as a file has where it joins two recordings. They predict from pictures \
             before that place or still waited to be shown when it came. A player may show them, and \
             the verdicts say nothing about them."
        ),
        "{summary}"
    );

    // The checked part starts after the join.
    let range = ["--from".as_ref(), "0.4".as_ref(), joined.as_os_str()];
    let summary = stdout(&seizurecheck(range));
    let summary = summary.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        summary.contains(
            "the verdicts say nothing about them. The count starts at the start of the video, not at \
             the start of the time range."
        ),
        "{summary}"
    );

    let whole = fixture("hevc-open-groups.ts");
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), whole.as_os_str()]);
    let report = json(&output);
    assert!(report["video"]["dropped_pictures"].is_null());
    for entry in report["rule_sets"].as_array().expect("a list") {
        assert!(!interpretation_ids(entry).iter().any(|found| found == id));
    }
    assert!(!summary_of(&whole).contains("Left out"));
}

/// The JSON and the HTML report on one second of 64 by 36 pixels at 20 frames per second that
/// shows `one` and `other` in turn.
fn both_reports(test: &str, one: &Picture, other: &Picture) -> (Value, String) {
    let directory = scratch(test);
    let video = directory.join("video.apng");
    let mut animation = Apng::create_playing(&video, 64, 36, 20, 20, 1);
    for picture in alternating(one, other, 20) {
        animation.push(&picture);
    }
    animation.finish();
    let [json_path, html_path] = ["report.json", "report.html"].map(|name| directory.join(name));
    let output = seizurecheck([
        "--json".as_ref(),
        json_path.as_os_str(),
        "--html".as_ref(),
        html_path.as_os_str(),
        // The last of the 20 frames: an animated image is analysed as a loop.
        "--to".as_ref(),
        "0.95".as_ref(),
        video.as_os_str(),
    ]);
    assert!(output.status.code() < Some(2), "{}", stderr(&output));
    let html = fs::read_to_string(&html_path).expect("the HTML report");
    (json_file(&json_path), html)
}

#[test]
fn a_flash_map_shows_the_corner_that_flashed_over_a_frame_of_the_video() {
    let black = Picture::filled(64, 36, BLACK);
    // More than a quarter of the picture, and less.
    for (width, height, verdict) in [(40, 20, "fail"), (16, 8, "pass")] {
        let corner = black.clone().with_rectangle((0, 0, width, height), WHITE);
        let (report, html) = both_reports(&format!("flash_map_{verdict}"), &black, &corner);

        let itu = rule_set(&report, "itu-r-bt1702-3");
        assert_eq!(itu["verdict"], verdict);
        let map = &itu["flash_map"];
        assert_eq!(map["cell_pixels"], 2);
        assert_eq!([&map["columns"], &map["rows"]], [32, 18]);
        assert_eq!(map["red_transitions"], Value::Null);
        // 19 changes of the 4 pixels of a cell.
        let expected: Vec<Value> = (0..18)
            .flat_map(|row| (0..32).map(move |column| (column, row)))
            .map(|(column, row)| {
                let flashed = column < width / 2 && row < height / 2;
                Value::from(if flashed { 76 } else { 0 })
            })
            .collect();
        assert_eq!(map["luminance_transitions"], Value::Array(expected));

        assert!(html.contains("<h3>Flash map</h3>"));
        assert_eq!(html.matches("<image id=\"map-frame\"").count(), 1);
    }
}

#[test]
fn a_video_without_transitions_has_no_flash_map() {
    let grey = Picture::filled(64, 36, GREY);
    let (report, html) = both_reports("no_flash_map", &grey, &grey);

    for rule_set in report["rule_sets"].as_array().expect("rule sets") {
        assert_eq!(rule_set["flash_map"], Value::Null, "{}", rule_set["id"]);
    }
    assert!(!html.contains("Flash map"));
}
