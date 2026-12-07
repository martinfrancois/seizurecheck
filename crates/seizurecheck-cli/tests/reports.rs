//! Runs the built `seizurecheck` binary and checks the JSON and HTML reports it writes.

#[path = "../../seizurecheck-report/tests/schema_check/mod.rs"]
mod schema_check;
mod support;

use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde_json::Value;

use support::{
    Apng, BLACK, ColourChunks, GAMMA_OF_2_2, GREY, Picture, WHITE, alternating, assert_no_verdict,
    chunks, fixture, interpretation_ids, json, json_file, rule_set, rule_set_ids, scratch,
    seizurecheck, stderr, stdout, write_apng,
};

/// The whole frame of 64 by 36 pixels switches between black and white on every frame at 20
/// frames per second.
fn flashing_video(directory: &Path) -> PathBuf {
    let path = directory.join("flashing.apng");
    let frames = alternating(
        &Picture::filled(64, 36, BLACK),
        &Picture::filled(64, 36, WHITE),
        20,
    );
    write_apng(&path, 20, frames.iter());
    path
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
        "--standard".as_ref(),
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
        .map(|stretch| stretch["end"]["seconds"].as_f64().unwrap())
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
    assert_eq!(counts.last().unwrap()["end"]["numerator"], 18);
    assert_eq!(counts.last().unwrap()["end"]["denominator"], 30);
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
    assert_eq!(counts.last().unwrap()["end"]["seconds"], 0.61);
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
    let directory = scratch("json_to_standard_output_replaces_the_summary");
    let video = flashing_video(&directory);

    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stderr(&output), "");
    let report = json(&output);
    assert_eq!(report["schema_version"], "1.0");
    assert_eq!(schema_errors(&report), Vec::<String>::new());
    assert_eq!(report["video"]["width"], 64);
    assert_eq!(report["video"]["height"], 36);
    assert_eq!(
        report["not_checked"],
        serde_json::json!(["flashes on a moving object"])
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
    // ITU-R, Ofcom, WCAG, ISO, the Trace proposal and NHK/JBA, in the order the command analyses
    // them.
    assert_eq!(pattern_rules, [true, true, false, true, false, true]);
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

/// The list of what a JSON report does not check.
fn not_checked_list(report: &Value) -> &Vec<Value> {
    report["not_checked"]
        .as_array()
        .expect("a list of what is not checked")
}

/// The example reports are written from fixtures of the report crate, not by the command, so they
/// can drift from what the command says it does not check.
#[test]
fn the_example_reports_name_what_the_command_does_not_check_in_a_video_without_fields() {
    let directory = scratch("the_example_reports_name_what_the_command_does_not_check");
    let video = flashing_video(&directory);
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
        not_checked_list(&json_file(&example_report("example-report.json"))),
        not_checked_list(&json_file(&json_path))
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
    let video = fixture("mpeg2-interlaced-tff.ts");
    let report = json(&seizurecheck([
        "--standard".as_ref(),
        "ofcom-annex-1".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        video.as_os_str(),
    ]));
    assert_eq!(
        report["not_checked"],
        serde_json::json!([
            "flashes on a moving object",
            "flashes between the two fields of an interlaced frame"
        ])
    );
    assert_eq!(
        report["what_a_pass_does_not_cover"],
        "docs/what-a-pass-does-not-cover.md"
    );

    let summary = stdout(&seizurecheck([
        "--standard".as_ref(),
        "ofcom-annex-1".as_ref(),
        video.as_os_str(),
    ]));
    assert!(
        summary.contains(
            "seizurecheck does not check flashes on a moving object or flashes between the two \
             fields of an interlaced frame yet, so a pass says nothing about them."
        ),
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

#[test]
fn h264_beside_a_parameter_set_ffmpeg_made_up_gets_a_verdict_on_its_own_colours() {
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
    for (file, stated) in [
        // P and B frames whose sets state the narrow range and BT.709.
        ("h264-long-gop.mxf", true),
        ("h264-long-gop-copied-from-mxf.mp4", true),
        // AVC-Intra of x264, whose sets describe no colours: read by the rule for a file of more
        // than 576 lines without colour tags.
        ("avc-intra-100.mxf", false),
        ("avc-intra-50.mov", false),
    ] {
        let output = seizurecheck(["--json".as_ref(), "-".as_ref(), fixture(file).as_os_str()]);

        assert_eq!(output.status.code(), Some(0), "{file}: {}", stderr(&output));
        let report = json(&output);
        assert_eq!(report["video"]["colour"], bt709, "{file}");
        assert_eq!(
            rule_set_ids(&report),
            [
                "itu-r-bt1702-3",
                "ofcom-annex-1",
                "wcag-2-3-1",
                "iso-9241-391",
                "trace-2024",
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
            let titles: Vec<&str> = entry["interpretations"]
                .as_array()
                .expect("a list")
                .iter()
                .filter(|interpretation| interpretation["id"] == "colour-without-a-tag")
                .map(|interpretation| interpretation["title"].as_str().expect("a title"))
                .collect();
            assert_eq!(titles, left_out, "{file}: {}", entry["id"]);
        }
    }
}

#[test]
fn h264_in_mxf_whose_own_parameter_sets_describe_the_colours_in_two_ways_gets_no_verdict() {
    let output = seizurecheck([fixture("unproven-colour-description-after-none.mxf").as_os_str()]);

    support::assert_no_verdict(&output);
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
        serde_json::json!({ "curve": "bt1886", "peak_cd_m2": 200 })
    );
    assert_eq!(
        model("ofcom-annex-1"),
        serde_json::json!({ "curve": "ofcom_table", "peak_cd_m2": 200 })
    );
}

/// The rule sets that measure SDR video on the BT.1886 display, in the report's order.
const BT1886_RULE_SETS: [&str; 4] = ["itu-r-bt1702-3", "wcag-2-3-1", "trace-2024", "nhk-jba-2020"];

/// The rule sets that measure SDR video with the curve fitted to Ofcom's voltage table.
const OFCOM_TABLE_RULE_SETS: [&str; 2] = ["ofcom-annex-1", "iso-9241-391"];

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
    let pictures = alternating(
        &Picture::filled(160, 96, [dark; 3]),
        &Picture::filled(160, 96, [bright; 3]),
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
const DISPLAY_INTERPRETATIONS: [&str; 7] = [
    "srgb-content-on-a-200-cd-m2-screen",
    "sdr-video-on-a-bt1886-display",
    "sdr-video-on-the-ofcom-table",
    "gamma-2-2-content-on-a-gamma-2-2-display",
    "gamma-2-2-content-on-the-ofcom-table",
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
/// and 18.2 cd/m2 on the BT.1886 display. A PNG whose `gAMA` chunk states 1 / 2.2 states the
/// second, so its flash from black fails wherever the same pixels fail without a colour chunk
/// or with an `sRGB` chunk. FFmpeg tags such a PNG with transfer code 4, with or without a
/// `cHRM` chunk.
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
            "bt470m",
            "bt709",
        ),
        (
            ColourChunks::Gamma {
                scaled: GAMMA_OF_2_2,
                bt709: true,
            },
            &["cHRM", "gAMA"][..],
            Some(45_455),
            "bt470m",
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
        // the Trace proposal name the sRGB curve themselves, so they list none for it.
        let srgb_screen: &[&str] = &["srgb-content-on-a-200-cd-m2-screen"];
        let gamma_display: &[&str] = &["gamma-2-2-content-on-a-gamma-2-2-display"];
        let ofcom_table: &[&str] = &["gamma-2-2-content-on-the-ofcom-table"];
        for (id, srgb, gamma_2_2) in [
            ("itu-r-bt1702-3", srgb_screen, gamma_display),
            ("ofcom-annex-1", srgb_screen, ofcom_table),
            ("wcag-2-3-1", no_chunks, gamma_display),
            ("iso-9241-391", srgb_screen, ofcom_table),
            ("trace-2024", no_chunks, gamma_display),
            ("nhk-jba-2020", srgb_screen, gamma_display),
        ] {
            let expected = if transfer == "bt470m" {
                gamma_2_2
            } else {
                srgb
            };
            assert_eq!(
                display_interpretations(rule_set(&report, id)),
                expected,
                "{colour:?} {id}"
            );
        }
    }
}

/// A known limit: FFmpeg gives transfer code 4 to every `gAMA` value from 45,356 to 45,554,
/// and seizurecheck measures all of them with a power of exactly 2.2. With the value 45,370
/// the file states an exponent of 2.2041, where the greys 225 and 238 are 20.004 cd/m2 apart.
/// At 2.2 they are 19.975 cd/m2 apart, so the flash is not counted. See
/// <https://github.com/martinfrancois/seizurecheck/issues/505>, whose fix changes this test.
#[test]
fn a_gama_value_beside_1_over_2_2_is_measured_with_exactly_2_2() {
    let (video, report) = flash_between_greys(
        "a_gama_value_beside_1_over_2_2_is_measured_with_exactly_2_2",
        [225, 238],
        ColourChunks::Gamma {
            scaled: 45_370,
            bt709: false,
        },
    );

    assert_eq!(
        colour_chunks(&video),
        (vec!["gAMA".to_owned()], Some(45_370))
    );
    assert_eq!(report["video"]["colour"]["transfer"], "bt470m");
    assert_eq!(verdicts(&report, &BT1886_RULE_SETS), ["pass"; 4]);
}

/// Why a PNG that states the gamma `gamma`, and whose frames FFmpeg gives no transfer tag, gets
/// no verdict.
fn gamma_without_a_transfer_tag(gamma: &str) -> String {
    format!(
        "the gAMA chunk of the PNG states a gamma of {gamma}, and FFmpeg gives the frames no \
         transfer function to measure it with"
    )
}

/// Runs the command on `video` and asserts that it gives no verdict for the reason `reason`.
fn assert_no_verdict_because(video: &Path, reason: &str, case: &str) {
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);
    assert_no_verdict(&output);
    assert!(
        stderr(&output).contains(reason),
        "{case}: {}",
        stderr(&output)
    );
}

/// FFmpeg has no transfer tag for a `gAMA` chunk of 55,556, the 1 / 1.8 that older Macintosh
/// software wrote, and hands the frames on as if the file stated no transfer function. Read as
/// sRGB, the grey 80 is 16.04 cd/m2, and a flash between it and black passes every rule set. A
/// viewer that follows the chunk shows the grey at 24.82 cd/m2. So the file gets no verdict,
/// with or without a `cHRM` chunk, and with the chunk after a `PLTE` chunk. So does a file with
/// the 50,994 and the `cHRM` chunk that FFmpeg 4 and 5 wrote. The same pictures without the
/// chunk, and with the 45,455 that FFmpeg has a tag for, keep their verdicts.
#[test]
fn a_png_that_states_a_gamma_ffmpeg_gives_no_transfer_tag_gets_no_verdict() {
    let test = "a_png_that_states_a_gamma_ffmpeg_gives_no_transfer_tag_gets_no_verdict";
    let gamma = |scaled, bt709| ColourChunks::Gamma { scaled, bt709 };
    let after_a_palette = ColourChunks::Chunks(&[(b"PLTE", &[0; 3]), (b"gAMA", GAMMA_OF_1_8)]);
    for (colour, written, scaled, reason) in [
        (gamma(55_556, false), &["gAMA"][..], 55_556, "0.55556"),
        (
            gamma(55_556, true),
            &["cHRM", "gAMA"][..],
            55_556,
            "0.55556",
        ),
        (
            gamma(50_994, true),
            &["cHRM", "gAMA"][..],
            50_994,
            "0.50994",
        ),
        (after_a_palette, &["gAMA"][..], 55_556, "0.55556"),
    ] {
        let video = video_between_greys(test, [0, 80], colour);
        let (chunks, gamma) = colour_chunks(&video);
        assert_eq!(chunks, written);
        assert_eq!(gamma, Some(scaled));
        assert_no_verdict_because(
            &video,
            &gamma_without_a_transfer_tag(reason),
            &format!("{colour:?}"),
        );
    }

    for (colour, transfer) in [
        (ColourChunks::None, "iec61966-2-1"),
        (
            ColourChunks::Gamma {
                scaled: GAMMA_OF_2_2,
                bt709: false,
            },
            "bt470m",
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

/// The message names the gamma and the first frame of the animated PNG, whose packet starts
/// at byte 69, after the signature and the `IHDR`, `acTL` and `gAMA` chunks.
#[test]
fn the_refusal_of_a_stated_gamma_names_the_value_and_the_place() {
    let video = video_between_greys(
        "the_refusal_of_a_stated_gamma_names_the_value_and_the_place",
        [0, 80],
        ColourChunks::Gamma {
            scaled: 55_556,
            bt709: false,
        },
    );

    let output = seizurecheck([video.as_os_str()]);

    assert_no_verdict(&output);
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: {}: seizurecheck does not read the layout of the video at frame 1, at \
             or shortly before the packet at byte 69: the gAMA chunk of the PNG states a gamma of \
             0.55556, and FFmpeg gives the frames no transfer function to measure it with. There \
             is no verdict.\n",
            video.display()
        )
    );
}

/// What the command does with a `gAMA` value.
#[derive(Clone, Copy, Debug)]
enum Read {
    /// A verdict, with this name of the transfer function in the report.
    As(&'static str),
    /// No verdict, for this reason.
    Not(&'static str),
    /// No verdict, because the frames carry no transfer tag for the gamma, written like this.
    NoTag(&'static str),
}

/// `populate_avctx_color_fields` in FFmpeg's `libavcodec/pngdec.c` gives a transfer code to a
/// `gAMA` value above 45,355 and below 45,555 (code 4), above 35,614 and below 35,814 (code
/// 5), above 38,362 and below 38,562 (code 17) and above 99,900 and below 100,100 (code 8).
/// seizurecheck measures the first two and refuses the other two by name. The values just
/// outside each range get no verdict either, because FFmpeg hands them on without a tag.
#[test]
fn a_gama_value_beside_the_ranges_ffmpeg_has_a_code_for_gets_no_verdict() {
    let directory = scratch("a_gama_value_beside_the_ranges_ffmpeg_has_a_code_for_gets_no_verdict");
    let smpte428 = "unsupported transfer function smpte428";
    let linear = "unsupported transfer function linear";
    for (scaled, read) in [
        (45_355, Read::NoTag("0.45355")),
        (45_356, Read::As("bt470m")),
        (45_554, Read::As("bt470m")),
        (45_555, Read::NoTag("0.45555")),
        (35_614, Read::NoTag("0.35614")),
        (35_615, Read::As("bt709")),
        (35_813, Read::As("bt709")),
        (35_814, Read::NoTag("0.35814")),
        (38_362, Read::NoTag("0.38362")),
        (38_363, Read::Not(smpte428)),
        (38_561, Read::Not(smpte428)),
        (38_562, Read::NoTag("0.38562")),
        (99_900, Read::NoTag("0.99900")),
        (99_901, Read::Not(linear)),
        (100_099, Read::Not(linear)),
        (100_100, Read::NoTag("1.00100")),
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
            Read::Not(reason) => assert_no_verdict_because(&video, reason, &scaled.to_string()),
            Read::NoTag(gamma) => assert_no_verdict_because(
                &video,
                &gamma_without_a_transfer_tag(gamma),
                &scaled.to_string(),
            ),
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

/// A zlib stream that holds the one byte 0: a stand-in for an ICC profile, which FFmpeg
/// decompresses and does not parse.
const PROFILE: &[u8] = &[
    b'x', 0, 0, 0x78, 0x01, 0x01, 0x01, 0x00, 0xfe, 0xff, 0x00, 0x00, 0x01, 0x00, 0x01,
];

/// An `sRGB`, a `cICP` or an `iCCP` chunk comes before a `gAMA` chunk in the order of the PNG
/// specification (Third Edition, 4.3), in FFmpeg and in the browsers. The first two give the
/// frames a transfer tag. A profile is not read, so such a file is read as sRGB
/// (<https://github.com/martinfrancois/seizurecheck/issues/435>, whose fix changes that row).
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
            ColourChunks::Chunks(&[(b"iCCP", PROFILE), (b"gAMA", GAMMA_OF_1_8)]),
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

/// A `cICP` chunk comes before a `gAMA` chunk, also where it states no transfer function (code
/// 2) or one FFmpeg does not know (code 200). FFmpeg then gives the frames no transfer tag, and
/// Chromium goes on to the `gAMA` chunk when it cannot use the `cICP` chunk. So the gamma stands
/// and the file gets no verdict, with 55,556 and with the 45,455 that FFmpeg has a tag for when
/// the chunk stands alone.
#[test]
fn a_cicp_chunk_without_a_transfer_function_leaves_the_stated_gamma_in_place() {
    let test = "a_cicp_chunk_without_a_transfer_function_leaves_the_stated_gamma_in_place";
    for (colour, gamma) in [
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 2, 0, 1]), (b"gAMA", GAMMA_OF_1_8)]),
            "0.55556",
        ),
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 200, 0, 1]), (b"gAMA", GAMMA_OF_1_8)]),
            "0.55556",
        ),
        (
            ColourChunks::Chunks(&[(b"cICP", &[1, 2, 0, 1]), (b"gAMA", GAMMA_OF_2_2_DATA)]),
            "0.45455",
        ),
    ] {
        let video = video_between_greys(test, [0, 80], colour);
        assert_no_verdict_because(
            &video,
            &gamma_without_a_transfer_tag(gamma),
            &format!("{colour:?}"),
        );
    }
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
        assert_no_verdict_because(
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
        assert_no_verdict_because(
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
    assert_no_verdict_because(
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
            ColourChunks::Gamma {
                scaled: GAMMA_OF_2_2,
                bt709: false,
            },
        )
    };

    assert_eq!(verdicts(&report(89), &BT1886_RULE_SETS), ["pass"; 4]);
    assert_eq!(verdicts(&report(90), &BT1886_RULE_SETS), ["fail"; 4]);
    assert_eq!(verdicts(&report(85), &OFCOM_TABLE_RULE_SETS), ["pass"; 2]);
    assert_eq!(verdicts(&report(86), &OFCOM_TABLE_RULE_SETS), ["fail"; 2]);
}

/// The report of a file that states a display gamma of 2.2 names that transfer function by
/// FFmpeg's name for code 4, the model each verdict was measured with, and the interpretation
/// behind the model.
#[test]
fn a_stated_gamma_of_2_2_is_reported_with_its_model_under_each_rule_set() {
    let report = report_of_black_against_grey(
        "a_stated_gamma_of_2_2_is_reported_with_its_model_under_each_rule_set",
        94,
        ColourChunks::Gamma {
            scaled: GAMMA_OF_2_2,
            bt709: false,
        },
    );

    assert_eq!(report["video"]["colour"]["transfer"], "bt470m");
    for id in BT1886_RULE_SETS {
        let entry = rule_set(&report, id);
        assert_eq!(
            entry["photometric_model"],
            serde_json::json!({ "curve": "gamma22", "peak_cd_m2": 200 }),
            "{id}"
        );
        assert_eq!(
            display_interpretations(entry),
            ["gamma-2-2-content-on-a-gamma-2-2-display"],
            "{id}"
        );
    }
    for id in OFCOM_TABLE_RULE_SETS {
        let entry = rule_set(&report, id);
        assert_eq!(
            entry["photometric_model"],
            serde_json::json!({ "curve": "ofcom_table", "peak_cd_m2": 200 }),
            "{id}"
        );
        assert_eq!(
            display_interpretations(entry),
            ["gamma-2-2-content-on-the-ofcom-table"],
            "{id}"
        );
    }
}

#[test]
fn every_rule_set_is_reported_in_seizurecheck_s_order_once() {
    let directory = scratch("every_rule_set_is_reported_in_seizurecheck_s_order_once");
    let video = flashing_video(&directory);

    let all = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);
    let two = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        "--standard".as_ref(),
        "ofcom-annex-1,itu-r-bt1702-3".as_ref(),
        "--standard".as_ref(),
        "ofcom-annex-1".as_ref(),
        video.as_os_str(),
    ]);

    assert_eq!(
        rule_set_ids(&json(&all)),
        [
            "itu-r-bt1702-3",
            "ofcom-annex-1",
            "wcag-2-3-1",
            "iso-9241-391",
            "trace-2024",
            "nhk-jba-2020"
        ]
    );
    assert_eq!(
        rule_set_ids(&json(&two)),
        ["itu-r-bt1702-3", "ofcom-annex-1"]
    );
}

#[test]
fn a_failure_carries_its_measurements_area_and_the_lower_bound() {
    let directory = scratch("a_failure_carries_its_measurements_area_and_the_lower_bound");
    let video = flashing_video(&directory);

    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);

    let report = json(&output);
    let itu = rule_set(&report, "itu-r-bt1702-3");
    assert_eq!(itu["name"], "ITU-R BT.1702-3");
    assert_eq!(itu["kind"], "standard");
    assert_eq!(itu["verdict"], "fail");
    assert_eq!(itu["provisional"], false);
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
            "measured": 7,
            "lower_bound": true,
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
        [1, 2, 3, 4, 5, 6, 7]
    );
    let capped = stretches.last().expect("a saturated count");
    assert_eq!(capped["kind"], "luminance_flash");
    assert_eq!(capped["lower_bound"], true);
    assert_eq!(capped["start"], failure["start"]);
    assert!(
        stretches[..6]
            .iter()
            .all(|stretch| stretch["lower_bound"] == false)
    );

    let trace = rule_set(&report, "trace-2024");
    assert_eq!(trace["kind"], "proposal");
    assert_eq!(trace["failures"][0]["area"]["limit"], 0);
    let iso = rule_set(&report, "iso-9241-391");
    assert_eq!(iso["provisional"], true);
}

#[test]
fn a_rule_set_with_windows_gives_its_window_and_the_share_of_it() {
    let directory = scratch("a_rule_set_with_windows_gives_its_window_and_the_share_of_it");
    let video = flashing_video(&directory);

    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        "--standard".as_ref(),
        "wcag-2-3-1".as_ref(),
        video.as_os_str(),
    ]);

    let report = json(&output);
    let wcag = rule_set(&report, "wcag-2-3-1");
    // 341 by 256 CSS pixels on a 1920 by 1080 display, scaled to a frame of 64 by 36 by 1/30
    // and rounded down.
    assert_eq!(
        wcag["window"],
        serde_json::json!({ "width": 11, "height": 8 })
    );
    let area = &wcag["failures"][0]["area"];
    assert_eq!(area["region"]["type"], "window");
    assert_eq!(area["region_pixels"], 88);
    assert_eq!(area["pixels"], 88);
    assert_eq!(area["share"], 1);
}

#[test]
fn a_window_of_11_pixels_reads_an_11_x_8_pixel_window() {
    let directory = scratch("a_window_of_11_pixels_reads_an_11_x_8_pixel_window");
    let video = flashing_video(&directory);

    let output = seizurecheck([
        "--standard".as_ref(),
        "wcag-2-3-1".as_ref(),
        video.as_os_str(),
    ]);

    let summary = stdout(&output);
    assert!(
        summary.contains("Flash area: 100% of an 11 x 8 pixel window at column 0, row 0"),
        "{summary}"
    );
}

#[test]
fn the_summary_heads_the_evidence_notes_by_the_rule_sets_that_fail() {
    let directory = scratch("the_summary_heads_the_evidence_notes_by_the_rule_sets_that_fail");
    let video = flashing_video(&directory);

    let summary = stdout(&seizurecheck([video.as_os_str()]));

    // The note on the red distance comes with every rule set that fails, also when only its
    // luminance flash limit failed.
    assert!(
        summary.contains("\nEvidence behind the limits of the rule sets that fail:\n"),
        "{summary}"
    );
}

#[test]
fn every_rule_set_lists_its_evidence_notes() {
    let directory = scratch("every_rule_set_lists_its_evidence_notes");
    let video = flashing_video(&directory);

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
    let directory = scratch("a_stated_viewing_condition_is_recorded");
    let video = flashing_video(&directory);

    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        "--screen-mm".as_ref(),
        "509x286".as_ref(),
        "--viewing-distance-mm".as_ref(),
        "711".as_ref(),
        video.as_os_str(),
    ]);
    let default = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);

    assert_eq!(
        json(&output)["viewing_condition"],
        serde_json::json!({
            "source": "stated",
            "screen_width_mm": 509,
            "screen_height_mm": 286,
            "viewing_distance_mm": 711,
        })
    );
    assert_eq!(
        json(&default)["viewing_condition"],
        serde_json::json!({
            "source": "default",
            "display_width_css_px": 1920,
            "display_height_css_px": 1080,
            "pattern_nearest_viewing_distance_picture_heights": 3.2,
            "pattern_farthest_viewing_distance_picture_heights": 9,
        })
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
    "ofcom-annex-1",
    "wcag-2-3-1",
    "iso-9241-391",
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
            "--standard".as_ref(),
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
            "rotation-and-pixel-shape-not-applied",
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

#[test]
fn dolby_vision_whose_base_layer_is_compatible_with_nothing_gets_no_verdict() {
    // Profile 5, in MP4 and in Matroska. Why:
    // `docs/adr/0342-a-dolby-vision-video-whose-base-layer-is-compatible-with-nothing-gets-no-verdict.md`.
    for file in [
        "unproven-dolby-vision-profile-5.mp4",
        "unproven-dolby-vision-profile-5.mkv",
    ] {
        let output = seizurecheck([fixture(file).as_os_str()]);

        support::assert_no_verdict(&output);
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
fn dolby_vision_with_an_hdr10_base_layer_gets_a_verdict_on_that_base_layer() {
    let hdr10 = serde_json::json!({
        "primaries": "bt2020",
        "transfer": "smpte2084",
        "matrix": "bt2020nc",
        "range": "limited",
    });
    for file in [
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
                "itu-r-bt1702-3",
                "ofcom-annex-1",
                "wcag-2-3-1",
                "iso-9241-391",
                "trace-2024",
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
    assert_eq!(report["video"]["duration"]["seconds"], 5.2);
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
    let output = seizurecheck([fixture("two-video-streams.mkv").as_os_str()]);

    assert!(
        stdout(&output).contains("The file has 2 video streams"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn json_and_html_go_to_files_and_the_summary_to_standard_output() {
    let directory = scratch("json_and_html_go_to_files_and_the_summary_to_standard_output");
    let video = flashing_video(&directory);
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
    let failures: usize = report["rule_sets"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|entry| entry["failures"].as_array().expect("a list").len())
        .sum();
    assert_eq!(html.matches("data:image/png;base64,").count(), failures);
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
        "--standard".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--html".as_ref(),
        html_path.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let html = fs::read_to_string(&html_path).expect("the HTML report exists");
    assert_eq!(html.matches("data:image/png;base64,").count(), 1);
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
}

fn decode_still(html: &str) -> Picture {
    let start = html.find("data:image/png;base64,").expect("a still") + 22;
    let end = start + html[start..].find('"').expect("the end of the address");
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&html[start..end])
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
fn field_presentation_replays_the_reported_source_field() {
    for (name, field, inside) in [
        ("ffv1-field-patch-tff.avi", "bottom", BLACK),
        ("ffv1-field-patch-bff.avi", "top", WHITE),
    ] {
        let directory = scratch(&format!("field-presentation-{field}"));
        let html_path = directory.join("report.html");
        let file = fixture(name);
        let output = seizurecheck([
            file.as_os_str(),
            "--standard".as_ref(),
            "wcag-2-3-1".as_ref(),
            "--presentation".as_ref(),
            "spatial-bob-repeat".as_ref(),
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
        assert_eq!(failure["last"]["sample"], 49);
        assert_eq!(failure["still"], failure["first"]);
        assert_eq!(
            report["not_checked"],
            serde_json::json!(["flashes on a moving object"])
        );
        let html = std::fs::read_to_string(html_path).unwrap();
        assert!(html.contains("spatial-bob-repeat"));
        assert!(html.contains("25 source pictures; 50 presentation samples"));
        assert!(html.contains("Duration provenance: AVI stream header"));
        assert!(html.contains(&format!("source picture 3, {field} field")));
        let still = decode_still(&html);
        assert_eq!((still.width, still.height), (100, 64));
        for row in 0..64 {
            assert_eq!(still.pixel(50, row), inside);
            assert_eq!(still.pixel(5, row), BLACK);
        }
    }
}

#[test]
fn field_presentation_refuses_unknown_source_without_fresh_reports() {
    let directory = scratch("field-presentation-unknown");
    let json_path = directory.join("report.json");
    let html_path = directory.join("report.html");
    for name in ["raw-rgb24.nut", "mpeg2-field-patch-missing-pts.ts"] {
        let file = fixture(name);
        let output = seizurecheck([
            file.as_os_str(),
            "--presentation".as_ref(),
            "spatial-bob-repeat".as_ref(),
            "--json".as_ref(),
            json_path.as_os_str(),
            "--html".as_ref(),
            html_path.as_os_str(),
        ]);
        support::assert_no_verdict(&output);
        assert!(stderr(&output).contains("exact source timing"));
        assert!(!json_path.exists());
        assert!(!html_path.exists());
    }
}

#[test]
fn field_presentation_clips_at_field_boundaries_without_counting_prefetch() {
    let file = fixture("ffv1-field-patch-tff.avi");
    for (from, to, first, picture, field, samples, pictures) in [
        ("0.14", "0.15", 7, 3, "bottom", 8, 4),
        ("0.16", "0.17", 8, 4, "top", 9, 5),
    ] {
        let output = seizurecheck([
            file.as_os_str(),
            "--standard".as_ref(),
            "wcag-2-3-1".as_ref(),
            "--presentation".as_ref(),
            "spatial-bob-repeat".as_ref(),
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
        assert_eq!(failure["last"]["sample"], first);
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
fn field_presentation_maps_every_reported_pattern_failure() {
    let directory = scratch("field-presentation-pattern");
    let html_path = directory.join("report.html");
    let file = fixture("ffv1-field-stripes-tff.avi");
    let output = seizurecheck([
        file.as_os_str(),
        "--standard".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--screen-mm".as_ref(),
        "100x64".as_ref(),
        "--viewing-distance-mm".as_ref(),
        "1000".as_ref(),
        "--presentation".as_ref(),
        "spatial-bob-repeat".as_ref(),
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
    let identities = report["presentation"]["failures"].as_array().unwrap();
    assert_eq!(identities.len(), failures.len());
    for (index, (failure, identity)) in failures.iter().zip(identities).enumerate() {
        assert_eq!(identity["rule_set"], "itu-r-bt1702-3");
        assert_eq!(identity["failure"], index);
        assert_eq!(identity["first"]["time"], failure["start"]);
        assert_eq!(identity["last"]["time"], failure["end"]);
        assert_eq!(identity["still"], identity["first"]);
    }
    let html = fs::read_to_string(html_path).unwrap();
    assert_eq!(
        html.matches("data:image/png;base64,").count(),
        failures.len()
    );
    assert!(html.contains("source picture"));
    let still = decode_still(&html);
    for row in 0..64 {
        assert_eq!(still.pixel(2, row), WHITE);
        assert_eq!(still.pixel(7, row), BLACK);
    }
}
