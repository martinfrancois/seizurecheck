//! Runs the built `seizurecheck` binary and checks what a user sees: the arguments it takes, the
//! exit codes and the summary.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::OnceLock;

use seizurecheck_testgen::workload;
use support::{
    BLACK, GREY, Picture, WHITE, alternating, assert_refused, assert_unfinished, fixture,
    labelled_values, scratch, seizurecheck, seizurecheck_as_given, seizurecheck_in,
    seizurecheck_with, seizurecheck_without_a_reader, stderr, stdout, summary_verdicts, write_apng,
    write_ycbcr,
};

/// The identifiers `--rule-set` takes, written out so that a renamed identifier fails here: a
/// script that names a rule set breaks when its identifier changes.
const IDENTIFIERS: [&str; 6] = [
    "wcag-2-2-sc-2-3-1",
    "trace-2024",
    "iso-9241-391-2016",
    "itu-r-bt1702-3",
    "ofcom-2017",
    "nhk-jba-2020",
];

/// The short names of the rule sets, in the order of `IDENTIFIERS`.
const SHORT_NAMES: [&str; 6] = [
    "WCAG 2.2 SC 2.3.1",
    "Trace 2024 proposal",
    "ISO 9241-391:2016",
    "ITU-R BT.1702-3",
    "Ofcom 2017",
    "NHK/JBA 2020",
];

fn shared_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| scratch("cli-shared"))
}

/// Two frames of one grey: nothing changes, shared across read-only tests.
fn still_video() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let path = shared_dir().join("grey.apng");
        let grey = Picture::filled(64, 36, GREY);
        write_apng(&path, 20, [grey.clone(), grey].iter());
        path
    })
}

/// Writes a fresh flashing video in `directory`, for tests that pass the video path as an output.
fn write_flashing_video(directory: &Path) -> PathBuf {
    let path = directory.join("flashing.apng");
    let frames = alternating(
        &Picture::filled(64, 36, BLACK),
        &Picture::filled(64, 36, WHITE),
        20,
    );
    write_apng(&path, 20, frames.iter());
    path
}

/// The whole frame switches between black and white on every frame at 20 frames per second:
/// 20 transitions in each second, 10 flashes. Shared across read-only tests.
fn flashing_video() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| write_flashing_video(shared_dir()))
}

/// A square of 120 by 120 pixels flashes 10 times per second on a grey frame of 640 by 360. It
/// covers 6.25% of the frame, within the limit of ITU-R BT.1702-3, and the whole of every WCAG
/// window around its centre, which is 113 by 85 pixels on this frame. Shared across read-only
/// tests.
fn small_flash_video() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let path = shared_dir().join("small-flash.apng");
        let grey = Picture::filled(640, 360, GREY);
        let frames = alternating(
            &grey.clone().with_rectangle((260, 120, 120, 120), BLACK),
            &grey.with_rectangle((260, 120, 120, 120), WHITE),
            20,
        );
        write_apng(&path, 20, frames.iter());
        path
    })
}

#[test]
fn version_flag_prints_the_name_and_version() {
    let output = seizurecheck_as_given(["--version"]);

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        concat!("seizurecheck ", env!("CARGO_PKG_VERSION"), "\n")
    );
    assert_eq!(stderr(&output), "");
}

#[test]
fn version_flag_with_a_file_checks_nothing() {
    let output = seizurecheck_as_given(["--version", "video.mp4"]);

    assert_eq!(output.status.code(), Some(3));
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).contains("--version takes no other argument"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn help_lists_every_rule_set_with_its_identifier_name_and_edition() {
    let output = seizurecheck_as_given(["--help"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let help = stdout(&output);
    assert!(
        help.contains("seizurecheck: find flashes in videos that can trigger seizures."),
        "{help}"
    );
    for (identifier, name, edition) in [
        ("itu-r-bt1702-3", "ITU-R BT.1702-3", "11/2023"),
        (
            "ofcom-2017",
            "Ofcom Guidance Notes, Section 2, Annex 1",
            "issue of 18 July 2017",
        ),
        (
            "wcag-2-2-sc-2-3-1",
            "WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1",
            "text and red flash definition of WCAG 2.2, not the WCAG 2.0 red formula",
        ),
        (
            "iso-9241-391-2016",
            "ISO 9241-391:2016",
            "first edition of 1 February 2016",
        ),
        (
            "trace-2024",
            "Trace Center 2024 proposal",
            "proposal of 17 December 2024, not a standard",
        ),
        (
            "nhk-jba-2020",
            "NHK/JBA guideline",
            "revision of 1 April 2020",
        ),
    ] {
        let line = help
            .lines()
            .find(|line| line.trim_start().starts_with(identifier))
            .unwrap_or_else(|| panic!("no line for {identifier} in:\n{help}"));
        assert!(line.contains(name), "{line}");
        assert!(line.contains(edition), "{line}");
    }
    // In seizurecheck's order, each with the short name the summary gives it.
    let listed: Vec<&str> = help
        .lines()
        .filter_map(|line| {
            IDENTIFIERS
                .into_iter()
                .find(|identifier| line.starts_with(&format!("  {identifier} ")))
        })
        .collect();
    assert_eq!(listed, IDENTIFIERS, "{help}");
    for (identifier, short_name) in IDENTIFIERS.into_iter().zip(SHORT_NAMES) {
        assert!(
            help.lines()
                .any(|line| line.starts_with(&format!("  {identifier} "))
                    && line.contains(&format!("  {short_name}: "))),
            "{identifier} without {short_name} in:\n{help}"
        );
    }
    for option in [
        "--color",
        "--rule-set",
        "--screen <SIZE>",
        "--distance <LENGTH>",
        "--shown-at <SIZE>",
        // A GIF, a banner video and a full-screen viewport.
        "300x200px",
        "640x360px",
        "2560x1440px",
        "--json",
        "--html",
        "--from",
        "--to",
        "--version",
    ] {
        assert!(help.contains(option), "{option} is missing from:\n{help}");
    }
    // Both effects of the viewing condition: the flash windows of WCAG and the Trace proposal,
    // and the band of stripe widths of the four rule sets with a pattern rule. Compare the
    // wording with whitespace folded to one space.
    let folded = help.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        folded.contains(
            "Without --shown-at, --screen and --distance, every rule set assumes the video \
             fills a display of 1920 by 1080 CSS pixels: WCAG and the Trace proposal for their \
             flash windows, and the four rule sets with a pattern rule for the band of stripe \
             widths they count, seen from 3 to 9 picture heights."
        ),
        "{help}"
    );
    assert!(
        folded.contains(
            "--shown-at, or a stated screen and distance, moves both the flash windows and the \
             band of stripe widths the pattern rules count."
        ),
        "{help}"
    );
    assert!(help.contains("FFmpeg"), "{help}");
    assert!(help.contains("LGPL"), "{help}");
    assert!(
        help.lines().any(|line| line == READING_THE_OUTPUT),
        "{help}"
    );
}

#[test]
fn help_says_what_each_exit_code_means() {
    let help = stdout(&seizurecheck_as_given(["--help"]));
    let folded = help.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        folded.contains(
            "Exit codes: 0 when every checked rule set passes, 1 when at least one fails, 2 when \
             the file is refused, for example because it is damaged or seizurecheck does not read \
             its format, and 3 when the run could not finish, for example because of a wrong \
             option, a missing file, too little memory or a report that can't be written. With 2 \
             and 3 there is no verdict."
        ),
        "{help}"
    );
}

#[test]
fn help_links_the_guide_to_recording_what_a_web_page_draws() {
    let output = seizurecheck_as_given(["--help"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let help = stdout(&output);
    let lines: Vec<&str> = help.lines().collect();
    let link = lines
        .iter()
        .position(|line| *line == RECORDING_WEB_CONTENT)
        .unwrap_or_else(|| panic!("no line {RECORDING_WEB_CONTENT} in:\n{help}"));
    assert_eq!(lines[link - 1], "Recording what a web page draws", "{help}");
}

#[test]
fn short_help_and_version_match_the_long_forms_and_refuse_a_file() {
    for (short, long) in [("-h", "--help"), ("-V", "--version")] {
        let alone = seizurecheck_as_given([short]);
        assert_eq!(alone.status.code(), Some(0), "{}", stderr(&alone));
        assert_eq!(stdout(&alone), stdout(&seizurecheck_as_given([long])));
        assert_eq!(stderr(&alone), "");
        for extra in ["video.mp4", "--no-html"] {
            let mixed = seizurecheck_as_given([short, extra]);
            assert_eq!(mixed.status.code(), Some(3));
            assert_eq!(stdout(&mixed), "");
            let message = stderr(&mixed);
            assert!(
                message.contains(&format!("{long} takes no other argument")),
                "{message}"
            );
            assert_eq!(message, stderr(&seizurecheck_as_given([long, extra])));
        }
        let file = seizurecheck_as_given(["--", short]);
        assert_eq!(file.status.code(), Some(3));
        assert!(
            stderr(&file).contains(&format!("{short}:")),
            "{}",
            stderr(&file)
        );
    }
}

/// Linux CI provides util-linux's script, which gives the command a real terminal.
#[cfg(target_os = "linux")]
#[test]
fn help_wraps_at_the_terminal_width_up_to_a_hundred_columns() {
    for (columns, expected) in [(99, 99), (100, 100), (101, 100)] {
        let output = std::process::Command::new("script")
            .env("SHELL", "/bin/sh")
            .env("PROGRAM", env!("CARGO_BIN_EXE_seizurecheck"))
            .args([
                "-qec",
                &format!(r#"stty cols {columns} rows 24 && exec "$PROGRAM" --help"#),
                "/dev/null",
            ])
            .output()
            .expect("script starts");
        assert!(output.status.success(), "{}", stderr(&output));
        let help = stdout(&output);
        let longest = help.lines().map(|line| line.chars().count()).max();
        assert_eq!(longest, Some(expected), "{columns} columns: {help}");
        assert!(
            help.lines().any(|line| line == READING_THE_OUTPUT),
            "{help}"
        );
    }
}

#[test]
fn argument_errors_point_to_help_and_suggest_a_close_option() {
    for args in [
        &[][..],
        &["--jsn", "x.json", "clip.mp4"],
        &["--rule-set", "unknown", "clip.mp4"],
    ] {
        let output = seizurecheck_as_given(args);
        assert_eq!(output.status.code(), Some(3));
        assert_eq!(stdout(&output), "");
        let message = stderr(&output);
        assert!(message.starts_with("seizurecheck: "), "{message}");
        assert!(
            message.ends_with("Run seizurecheck --help for the options.\n"),
            "{message}"
        );
        if args.first() == Some(&"--jsn") {
            assert!(
                message.contains("a similar argument exists: '--json'"),
                "{message}"
            );
        }
    }
}

#[test]
fn a_suggestion_does_not_show_incomplete_or_conflicting_options() {
    for (args, flag) in [
        (
            vec!["--scren", "27in", "--distance", "70cm", "film.mp4"],
            "--screen",
        ),
        (
            vec!["--no-html", "--htm", "report.html", "film.mp4"],
            "--html",
        ),
    ] {
        let output = seizurecheck_as_given(args);
        assert_eq!(output.status.code(), Some(3));
        let message = stderr(&output);
        assert!(
            message.contains(&format!("a similar argument exists: '{flag}'")),
            "{message}"
        );
        assert!(
            message
                .lines()
                .any(|line| line == "Usage: seizurecheck [OPTIONS] <FILE>"),
            "{message}"
        );
    }
}

#[test]
fn a_suggestion_for_a_standalone_flag_takes_no_file() {
    for (typo, flag) in [
        ("--hel", "--help"),
        ("--versio", "--version"),
        ("--self-tes", "--self-test"),
    ] {
        let output = seizurecheck_as_given([typo]);
        assert_eq!(output.status.code(), Some(3));
        let message = stderr(&output);
        assert!(
            message.contains(&format!("a similar argument exists: '{flag}'")),
            "{message}"
        );
        assert!(
            message
                .lines()
                .any(|line| line == format!("Usage: seizurecheck {flag}")),
            "{message}"
        );
    }
}

#[test]
fn help_with_a_file_checks_nothing() {
    let output = seizurecheck_as_given(["--help", "video.mp4"]);

    assert_eq!(output.status.code(), Some(3));
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).contains("--help takes no other argument"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_run_without_a_file_checks_nothing() {
    let output = seizurecheck_as_given::<[&str; 0], &str>([]);

    assert_eq!(output.status.code(), Some(3));
    assert_eq!(stdout(&output), "");
    assert!(stderr(&output).contains("Usage"), "{}", stderr(&output));
}

#[test]
fn a_run_with_two_files_checks_nothing() {
    let output = seizurecheck(["a.mp4", "b.mp4"]);

    assert_eq!(output.status.code(), Some(3));
    assert_eq!(stdout(&output), "");
    assert!(stderr(&output).contains("b.mp4"), "{}", stderr(&output));
}

#[test]
fn an_unknown_option_checks_nothing() {
    let output = seizurecheck_as_given(["--strict", "video.mp4"]);

    assert_eq!(output.status.code(), Some(3));
    assert_eq!(stdout(&output), "");
    let message = stderr(&output);
    // No tip to pass the option as a value: "--strict" is no name of a video.
    assert_eq!(
        message,
        "seizurecheck: unexpected argument '--strict' found\n\nUsage: seizurecheck [OPTIONS] \
         <FILE>\n\nRun seizurecheck --help for the options.\n"
    );
}

#[test]
fn an_unknown_rule_set_lists_the_known_identifiers() {
    let video = still_video();

    for (identifiers, suggestion) in [
        // `wcag` is part of one identifier, and one identifier is part of `ITU-R-BT1702-3-2023`.
        ("wcag", Some("wcag-2-2-sc-2-3-1")),
        ("trace-2024,ITU-R-BT1702-3-2023", Some("itu-r-bt1702-3")),
        // The names without their edition, as versions 0.6.0 to 0.7.1 had them.
        ("wcag-2-3-1", Some("wcag-2-2-sc-2-3-1")),
        ("trace", Some("trace-2024")),
        ("iso-9241-391", Some("iso-9241-391-2016")),
        ("itu-r-bt1702", Some("itu-r-bt1702-3")),
        ("ofcom", Some("ofcom-2017")),
        ("nhk-jba", Some("nhk-jba-2020")),
        // The name of a standard and the short name of a report.
        ("WCAG 2.3.1", Some("wcag-2-2-sc-2-3-1")),
        ("NHK/JBA 2020", Some("nhk-jba-2020")),
        // The other editions of WCAG that the one rule set stands for.
        ("wcag-2.0", Some("wcag-2-2-sc-2-3-1")),
        ("wcag-2.1", Some("wcag-2-2-sc-2-3-1")),
        ("wcag-2-1-sc-2-3-1", Some("wcag-2-2-sc-2-3-1")),
        // Names without separators and the beginning of a full name.
        ("bt1702", Some("itu-r-bt1702-3")),
        ("iso9241391", Some("iso-9241-391-2016")),
        ("NHK/JBA guideline", Some("nhk-jba-2020")),
        // Numbers alone name nothing.
        ("2", None),
        ("2.3.1", None),
        ("2017", None),
        ("é", None),
        // Other editions, other parts of a standard and other criteria.
        ("itu-r-bt1702-2", None),
        ("ofcom-2010-07", None),
        ("nhk-jba-2012", None),
        ("NHK/JBA guideline 2012", None),
        ("iso-9241-392", None),
        ("iso-9241-39", None),
        ("wcag-3", None),
        ("wcag-2.2.2", None),
        // Letters that an identifier has in the same order, but not together, and words that a full
        // name has, but doesn't begin with.
        ("as", None),
        ("and", None),
        ("guideline", None),
    ] {
        let output = seizurecheck([
            "--rule-set".as_ref(),
            identifiers.as_ref(),
            video.as_os_str(),
        ]);

        assert_eq!(output.status.code(), Some(3), "{identifiers}");
        assert_eq!(stdout(&output), "", "{identifiers}");
        let error = stderr(&output);
        let refused = identifiers.rsplit(',').next().expect("an identifier");
        assert!(
            error.contains(&format!(
                "--rule-set {refused}: no rule set has this identifier. "
            )),
            "{error}"
        );
        match suggestion {
            Some(suggestion) => assert!(
                error.contains(&format!("Did you mean {suggestion}? The identifiers are: ")),
                "{error}"
            ),
            None => assert!(!error.contains("Did you mean"), "{error}"),
        }
        for identifier in IDENTIFIERS {
            assert!(error.contains(identifier), "{identifier} missing: {error}");
        }
    }
}

#[test]
fn an_empty_identifier_is_refused_as_such() {
    let video = still_video();

    for identifiers in ["", "wcag-2-2-sc-2-3-1,", ",wcag-2-2-sc-2-3-1"] {
        let output = seizurecheck([
            "--rule-set".as_ref(),
            identifiers.as_ref(),
            video.as_os_str(),
        ]);

        assert_eq!(output.status.code(), Some(3), "{identifiers:?}");
        assert!(
            stderr(&output).contains(
                "--rule-set: an identifier is empty, for example because a comma has nothing \
                 before or after it. The identifiers are: wcag-2-2-sc-2-3-1, trace-2024, "
            ),
            "{identifiers:?}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn an_identifier_is_read_in_upper_and_lower_case() {
    let video = still_video();

    let output = seizurecheck([
        "--no-html".as_ref(),
        "--rule-set".as_ref(),
        "NHK-JBA-2020,Wcag-2-2-SC-2-3-1,wcag-2-2-sc-2-3-1".as_ref(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let verdicts = summary_verdicts(&stdout(&output));
    let names: Vec<&str> = verdicts.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["WCAG 2.2 SC 2.3.1", "NHK/JBA 2020"]);
}

#[test]
fn the_nhk_jba_guideline_is_offered_and_checked_without_a_selection() {
    let video = still_video();

    let selected = seizurecheck([
        "--no-html".as_ref(),
        "--rule-set".as_ref(),
        "nhk-jba-2020".as_ref(),
        video.as_os_str(),
    ]);
    let every_rule_set = seizurecheck(["--no-html".as_ref(), video.as_os_str()]);

    assert_eq!(selected.status.code(), Some(0), "{}", stderr(&selected));
    let verdicts = summary_verdicts(&stdout(&every_rule_set));
    assert_eq!(verdicts.len(), 6, "{verdicts:?}");
    assert_eq!(
        verdicts[5],
        ("NHK/JBA 2020".to_owned(), "pass".to_owned()),
        "the NHK/JBA guideline comes last: {verdicts:?}"
    );
}

#[test]
fn a_video_without_a_change_of_light_passes_every_rule_set() {
    let video = still_video();

    let output = seizurecheck(["--no-html".as_ref(), video.as_os_str()]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stderr(&output), "", "a pipe gets no progress");
    let summary = stdout(&output);
    assert!(
        summary.starts_with("✔ Passes 6 of 6 rule sets  exit code 0\n"),
        "{summary}"
    );
    // Every rule set by its short name, in seizurecheck's order.
    assert_eq!(
        summary_verdicts(&summary),
        SHORT_NAMES.map(|name| (name.to_owned(), "pass".to_owned())),
        "{summary}"
    );
    assert!(!summary.contains('\u{1b}'), "a pipe gets no colour");
    assert!(!summary.to_lowercase().contains("safe"), "{summary}");
}

#[test]
fn a_flashing_video_fails_and_the_summary_names_the_failure() {
    let video = flashing_video();

    let output = seizurecheck([
        "--no-html".as_ref(),
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = stdout(&output);
    assert!(
        summary.starts_with("✘ Fails 1 of 1 rule set  "),
        "{summary}"
    );
    assert!(
        summary
            .lines()
            .next()
            .is_some_and(|line| line.ends_with("  exit code 1"))
    );
    assert_eq!(
        summary_verdicts(&summary),
        [("ITU-R BT.1702-3".to_owned(), "fail".to_owned())]
    );
    // The time span, then each measured value against its limit: more than 6 transitions and
    // more than 25% of the frame fail.
    assert!(
        summary.contains(
            "\n✘ ITU-R BT.1702-3  fail  0:00.35–0:05.95  luminance flashes: 20 transitions a \
             second (max 6),\n                                          100% of the frame (max \
             25%)\n"
        ),
        "{summary}"
    );
}

#[test]
fn a_rule_set_that_was_not_selected_does_not_change_the_exit_code() {
    let video = small_flash_video();

    let every_rule_set = seizurecheck(["--no-html".as_ref(), video.as_os_str()]);
    let itu_only = seizurecheck([
        "--no-html".as_ref(),
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        video.as_os_str(),
    ]);

    assert_eq!(every_rule_set.status.code(), Some(1));
    let verdicts = summary_verdicts(&stdout(&every_rule_set));
    assert_eq!(
        verdicts.first(),
        Some(&("WCAG 2.2 SC 2.3.1".to_owned(), "fail".to_owned())),
        "{}",
        stdout(&every_rule_set)
    );
    assert_eq!(itu_only.status.code(), Some(0), "{}", stderr(&itu_only));
    assert!(!stdout(&itu_only).contains("WCAG"), "{}", stdout(&itu_only));
}

/// How each verdict measured the light is a fixed choice of its rule set that the user can't
/// change, so the HTML report says it under each rule set and the summary leaves it out.
#[test]
fn the_html_report_says_how_each_verdict_measured_the_light() {
    let directory = scratch("the_html_report_says_how_each_verdict_measured_the_light");

    let output = seizurecheck_in(
        &directory,
        [
            "--rule-set".as_ref(),
            "itu-r-bt1702-3,ofcom-2017".as_ref(),
            fixture("h264-420-8-bt709.mp4").as_os_str(),
        ],
    );

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(!stdout(&output).contains("Light"), "{}", stdout(&output));
    let html = std::fs::read_to_string(directory.join("h264-420-8-bt709.mp4.seizurecheck.html"))
        .expect("the automatic HTML report exists");
    let itu = html.find("<p>Light measured with a BT.1886 display, white at 200 cd/m2.</p>");
    let ofcom =
        html.find("<p>Light measured with Ofcom&#39;s voltage table, white at 200 cd/m2.</p>");
    assert!(itu.is_some() && ofcom.is_some() && itu < ofcom, "{html}");
}

/// Where the summary of a test build points for what a pass does not cover. A release build
/// points at its tag instead, see
/// `docs/adr/0161-a-release-links-the-decision-records-at-its-tag.md`.
const WHAT_A_PASS_DOES_NOT_COVER: &str =
    "https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md";
/// Where the summary and help of a test build point for how to read the output.
const READING_THE_OUTPUT: &str =
    "https://github.com/martinfrancois/seizurecheck/blob/main/docs/reading-the-output.md";
/// Where the help of a test build points for how to record what a web page draws.
const RECORDING_WEB_CONTENT: &str =
    "https://github.com/martinfrancois/seizurecheck/blob/main/docs/recording-web-content.md";

/// The summary is coloured with `--color always`, also with `NO_COLOR` set, and not on a pipe,
/// with `NO_COLOR` set or with `--color never`. A verdict is a symbol and a word either way, and
/// only the symbol takes the colour.
#[test]
fn the_summary_is_coloured_only_where_asked() {
    let video = flashing_video();
    let run = |environment: &[(&str, &str)], colour: &str| {
        let output = seizurecheck_with(
            environment,
            [
                "--no-html".as_ref(),
                "--rule-set".as_ref(),
                "ofcom-2017".as_ref(),
                "--color".as_ref(),
                colour.as_ref(),
                video.as_os_str(),
            ],
        );
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        stdout(&output)
    };

    let plain = run(&[], "auto");
    assert!(!plain.contains('\u{1b}'), "{plain}");
    assert!(plain.starts_with("✘ Fails 1 of 1 rule set "), "{plain}");
    assert!(plain.contains("\n✘ Ofcom 2017  fail  "), "{plain}");
    assert_eq!(run(&[], "never"), plain);
    // auto colours a terminal only, whatever CLICOLOR_FORCE asks for.
    assert_eq!(run(&[("CLICOLOR_FORCE", "1")], "auto"), plain);
    for coloured in [run(&[], "always"), run(&[("NO_COLOR", "1")], "always")] {
        // Red for the symbol alone, bold for the answer and the name.
        assert!(
            coloured.starts_with("\u{1b}[31m✘\u{1b}[0m \u{1b}[1mFails 1 of 1 rule set "),
            "{coloured}"
        );
        assert!(
            coloured.contains("\n\u{1b}[31m✘\u{1b}[0m \u{1b}[1mOfcom 2017\u{1b}[0m  fail  "),
            "{coloured}"
        );
        assert_eq!(anstream::adapter::strip_str(&coloured).to_string(), plain);
    }
}

#[test]
fn the_summary_names_what_is_not_checked_and_links_what_a_pass_does_not_cover() {
    // A pass and a fail: the page matters most to a reader of a pass, and a video that fails one
    // rule set can pass another.
    for (video, exit_code) in [(still_video(), 0), (flashing_video(), 1)] {
        let output = seizurecheck([video.as_os_str()]);

        assert_eq!(output.status.code(), Some(exit_code), "{}", stderr(&output));
        let name = video.file_name().expect("a name").to_string_lossy();
        assert!(
            stdout(&output).ends_with(&format!(
                "\nNot checked  some flashes on an object that moves across the picture; a pass says \
                 nothing about them\n             {WHAT_A_PASS_DOES_NOT_COVER}\nReport       \
                 {name}.seizurecheck.html\nHelp         {READING_THE_OUTPUT}\n"
            )),
            "{}",
            stdout(&output)
        );
    }
}

#[test]
fn without_a_stated_screen_the_summary_names_the_assumed_display_and_the_options() {
    let video = still_video();

    let output = seizurecheck([
        "--no-html".as_ref(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        video.as_os_str(),
    ]);

    // WCAG has no pattern rule, so the line names no distance; the second line says how to
    // state one setup, with an example.
    let summary = stdout(&output);
    assert!(
        summary.contains(
            "\nScreen       assumed 1920×1080 full screen\n             set yours (example): \
             --screen 23in --distance 71cm\n"
        ),
        "{summary}"
    );
}

#[test]
fn a_rule_set_with_a_pattern_rule_relies_on_the_assumed_viewing_distance() {
    let video = still_video();

    let output = seizurecheck([
        "--no-html".as_ref(),
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        video.as_os_str(),
    ]);

    // ITU-R measures flash areas on the whole frame, but its pattern check turns stripes into
    // cycles per degree from the viewing distance.
    let summary = stdout(&output);
    assert!(
        summary.contains(
            "\nScreen       assumed 1920×1080 full screen, patterns seen from 3–9 screen \
             heights away\n"
        ),
        "{summary}"
    );
}

#[test]
fn a_stated_screen_replaces_the_default() {
    let video = still_video().to_str().expect("a UTF-8 path");

    // Each value as given, then in millimetres where it was given otherwise or as a diagonal.
    for (screen, distance, line) in [
        (
            "23in",
            "71cm",
            "23in diagonal (509.2×286.4 mm), seen from 71cm (710 mm), as you stated",
        ),
        (
            "50.9x28.6cm",
            "0.711m",
            "50.9x28.6cm (509×286 mm), seen from 0.711m (711 mm), as you stated",
        ),
        (
            "509x286mm",
            "711mm",
            "509x286mm, seen from 711mm, as you stated",
        ),
        (
            "509x286mm",
            "50cm..1.5m",
            "509x286mm, seen from 50cm..1.5m (500–1500 mm), as you stated",
        ),
    ] {
        let output = seizurecheck([
            "--no-html",
            "--screen",
            screen,
            "--distance",
            distance,
            video,
        ]);

        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let summary = stdout(&output);
        assert!(
            summary.contains(&format!("\nScreen       {line}\nNot checked ")),
            "{summary}"
        );
        assert!(!summary.contains("set yours"), "{summary}");
    }
}

/// Each unit gives the screen and the distance in millimetres in the JSON report, with
/// decimals, a diagonal or a width and height. The 64 by 36 test video has the shape 16:9.
#[test]
fn a_screen_and_a_distance_take_each_unit() {
    let video = still_video().to_str().expect("a UTF-8 path");

    for (screen, distance, expected) in [
        (
            "509x286mm",
            "711mm",
            [None, Some(509.0), Some(286.0), Some(711.0)],
        ),
        (
            "508.5x286.25mm",
            "711.5mm",
            [None, Some(508.5), Some(286.25), Some(711.5)],
        ),
        (
            "50.9x28.6cm",
            "71.1cm",
            [None, Some(509.0), Some(286.0), Some(711.0)],
        ),
        (
            "0.509x0.286m",
            "0.7m",
            [None, Some(509.0), Some(286.0), Some(700.0)],
        ),
        (
            "20x11.25in",
            "28in",
            [None, Some(508.0), Some(285.75), Some(711.2)],
        ),
        // 584.2 mm times 16 / sqrt(16^2 + 9^2), and times 9 / the same root, rounded up to a
        // micrometre.
        (
            "23in",
            "70cm",
            [Some(584.2), Some(509.175), Some(286.411), Some(700.0)],
        ),
        (
            "584.2mm",
            "0.7m",
            [Some(584.2), Some(509.175), Some(286.411), Some(700.0)],
        ),
        // 2 m times 16 / sqrt(337) = 1743.1511 mm, and times 9 / sqrt(337) = 980.5225 mm.
        (
            "2m",
            "250cm",
            [Some(2000.0), Some(1743.152), Some(980.523), Some(2500.0)],
        ),
    ] {
        let output = seizurecheck([
            "--screen",
            screen,
            "--distance",
            distance,
            "--json",
            "-",
            video,
        ]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let report: serde_json::Value =
            serde_json::from_str(&stdout(&output)).expect("a JSON report");
        let condition = &report["viewing_condition"];
        let fields = [
            "screen_diagonal_mm",
            "screen_width_mm",
            "screen_height_mm",
            "viewing_distance_mm",
        ];
        for (field, expected) in fields.into_iter().zip(expected) {
            // Each field is written, the diagonal as null for a width and height.
            let value = condition
                .get(field)
                .unwrap_or_else(|| panic!("{field} for {screen} {distance}"));
            let found = if value.is_null() {
                None
            } else {
                Some(value.as_f64().expect("a number"))
            };
            assert_eq!(found, expected, "{field} for {screen} {distance}");
        }
        assert_eq!(condition["screen"], screen);
        assert_eq!(condition["distance"], distance);
    }
}

/// Each kind of refused value of `--screen` or `--distance`, with the reason the command gives.
const REFUSED_VALUES: &[(&str, &str, &str)] = &[
    (
        "--screen",
        "23",
        "23 has no unit; write one of mm, cm, m or in right after the number, such as 23in",
    ),
    (
        "--screen",
        "509x286",
        "509x286 has no unit; write one of mm, cm, m or in right after the number, such as \
         509x286mm",
    ),
    (
        "--distance",
        "70",
        "70 has no unit; write one of mm, cm, m or in right after the number, such as 70cm",
    ),
    (
        "--screen",
        "23inch",
        "inch is not a unit seizurecheck reads here; write one of mm, cm, m or in, such as \
         27in",
    ),
    (
        "--distance",
        "70CM",
        "CM is not a unit seizurecheck reads here; write one of mm, cm, m or in, such as 70cm",
    ),
    (
        "--distance",
        "2ft",
        "ft is not a unit seizurecheck reads here; write one of mm, cm, m or in, such as 70cm",
    ),
    (
        "--screen",
        "509mmx286mm",
        "write the unit once, after the last number, such as 509x286mm",
    ),
    (
        "--screen",
        "50,9x28,6cm",
        "write decimals with a point, such as 50.9x28.6cm",
    ),
    (
        "--distance",
        "70x80cm",
        "a distance is one length, such as 70cm",
    ),
    (
        "--distance",
        "1.5m..50cm",
        "1.5m..50cm starts at the farther distance; write the nearest first, such as 50cm..1.5m",
    ),
    (
        "--distance",
        "50cm..",
        "50cm.. is not a range of distances; write its nearest and its farthest distance, such as \
         50cm..150cm",
    ),
    (
        "--distance",
        "70 cm",
        "write the unit right after the number, with no space, such as 70cm",
    ),
    (
        "--screen",
        "509×286mm",
        "join the numbers with the letter x, such as 509x286mm",
    ),
    (
        "--screen",
        "1x2x3mm",
        "1x2x3mm is neither a diagonal, such as 27in, nor a width and height, such as \
         509x286mm",
    ),
    (
        "--screen",
        "x5in",
        "x5in is not a number with a unit, such as 27in",
    ),
    (
        "--screen",
        "0in",
        "0in: a length must be above 0, such as 27in",
    ),
    (
        "--distance",
        "0.0m",
        "0.0m: a length must be above 0, such as 70cm",
    ),
    (
        "--distance",
        "1000.001m",
        "1000.001m is longer than 1000m, the longest length seizurecheck reads",
    ),
    (
        "--screen",
        "23.0625in",
        "23.0625in is finer than a micrometre, the smallest step seizurecheck reads; write it to \
         the micrometre, such as 585.788mm",
    ),
];

/// A refusal of a value names what is wrong and gives an example to copy, and nothing is
/// checked.
#[test]
fn a_screen_or_a_distance_without_a_unit_it_reads_is_refused() {
    let video = still_video().to_str().expect("a UTF-8 path");

    for &(option, value, reason) in REFUSED_VALUES {
        let (screen, distance) = if option == "--screen" {
            (value, "70cm")
        } else {
            ("23in", value)
        };
        let output = seizurecheck(["--screen", screen, "--distance", distance, video]);
        assert_eq!(output.status.code(), Some(3), "{value}");
        assert_eq!(stdout(&output), "", "{value}");
        let value_name = if option == "--screen" {
            "SIZE"
        } else {
            "LENGTH"
        };
        assert!(
            stderr(&output).starts_with(&format!(
                "seizurecheck: invalid value '{value}' for '{option} <{value_name}>': {reason}\n"
            )),
            "{value}: {}",
            stderr(&output)
        );
    }
}

/// The screen and the distance come together: either alone is refused, naming the other with an
/// example.
#[test]
fn a_screen_needs_a_distance_and_a_distance_a_screen() {
    let video = still_video().to_str().expect("a UTF-8 path");

    for (arguments, message) in [
        (
            ["--screen", "27in"],
            "seizurecheck: --screen needs --distance, the distance from the viewer's eyes to the \
             screen, such as --distance 70cm. Run seizurecheck --help for the options.\n",
        ),
        (
            ["--distance", "70cm"],
            "seizurecheck: --distance needs --screen, the screen's diagonal or its picture's \
             width and height, such as --screen 27in. Run seizurecheck --help for the options.\n",
        ),
    ] {
        let output = seizurecheck([arguments[0], arguments[1], video]);
        assert_eq!(output.status.code(), Some(3), "{arguments:?}");
        assert_eq!(stdout(&output), "", "{arguments:?}");
        assert_eq!(stderr(&output), message, "{arguments:?}");
    }
}

/// A 300 by 200 animation whose patch of `width` by `height` pixels at the top left flashes
/// between black and white at 10 frames a second for 1.2 s: 11 transitions, more than three
/// flashes in a second.
fn flashing_patch(directory: &Path, width: u32, height: u32) -> PathBuf {
    let black = Picture::filled(300, 200, BLACK);
    let white_patch = black.clone().with_rectangle((0, 0, width, height), WHITE);
    let path = directory.join(format!("patch-{width}x{height}.apng"));
    write_apng(&path, 10, alternating(&black, &white_patch, 12).iter());
    path
}

/// Shown at 300 by 200 CSS pixels, the whole 300 by 200 animation lies in one of WCAG's 341 by
/// 256 blocks, whose quarter is 21,824 pixels: a patch of 150 by 120, 18,000 pixels, passes and
/// one of 200 by 150, 30,000 pixels, fails. By default the animation fills a 1920 by 1080
/// display and the smaller patch fails too.
#[test]
fn a_file_shown_at_a_size_on_a_page_is_measured_in_that_many_css_pixels() {
    let directory = scratch("a_file_shown_at_a_size_on_a_page_is_measured_in_that_many_css_pixels");
    for ((width, height), shown_at, code) in [
        ((150, 120), Some("300x200px"), 0),
        ((200, 150), Some("300x200px"), 1),
        ((150, 120), None, 1),
    ] {
        let video = flashing_patch(&directory, width, height);
        let video = video.to_str().expect("a UTF-8 path");
        let mut arguments = vec!["--no-html", "--rule-set", "wcag-2-2-sc-2-3-1"];
        arguments.extend(shown_at.map(|size| ["--shown-at", size]).iter().flatten());
        arguments.push(video);
        let output = seizurecheck(&arguments);
        assert_eq!(
            output.status.code(),
            Some(code),
            "{width}x{height} at {shown_at:?}: {}",
            stdout(&output)
        );
    }
}

/// The summary names the size shown at as stated, with no hint to state a screen, and the
/// pattern distances where a pattern rule relies on them. The JSON report records the size.
#[test]
fn a_size_shown_at_replaces_the_default_in_the_summary_and_the_report() {
    let video = still_video().to_str().expect("a UTF-8 path");

    for (standard, line) in [
        (
            "wcag-2-2-sc-2-3-1",
            "shown at 300×200 CSS pixels, as you stated",
        ),
        (
            "itu-r-bt1702-3",
            "shown at 300×200 CSS pixels, as you stated, patterns seen from 3,240–9,720 CSS \
             pixels\n             away",
        ),
    ] {
        let output = seizurecheck([
            "--no-html",
            "--rule-set",
            standard,
            "--shown-at",
            "300x200px",
            video,
        ]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let summary = stdout(&output);
        assert!(
            summary.contains(&format!("\nScreen       {line}\n")),
            "{summary}"
        );
        assert!(!summary.contains("set yours"), "{summary}");
    }

    let output = seizurecheck(["--shown-at", "2560x1440px", "--json", "-", video]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("a JSON report");
    assert_eq!(
        report["viewing_condition"],
        serde_json::json!({
            "source": "shown_at",
            "shown_width_css_px": 2560,
            "shown_height_css_px": 1440,
            "pattern_nearest_viewing_distance_css_px": 3240,
            "pattern_farthest_viewing_distance_css_px": 9720,
        })
    );
}

/// Each kind of refused value of `--shown-at`, with the reason the command gives, and nothing is
/// checked.
const REFUSED_SIZES: &[(&str, &str)] = &[
    (
        "300x200",
        "300x200 has no unit; write px right after the number, such as 300x200px",
    ),
    (
        "300",
        "300 has no unit; write px right after the number, such as 300x200px",
    ),
    (
        "300px",
        "300px is not a width and a height, such as 300x200px",
    ),
    (
        "300x200x100px",
        "300x200x100px is not a width and a height, such as 300x200px",
    ),
    (
        "300x200mm",
        "mm is not a unit seizurecheck reads here; write px, such as 300x200px",
    ),
    (
        "300pxx200px",
        "write the unit once, after the last number, such as 300x200px",
    ),
    (
        "0x200",
        "0x200 has no unit; write px right after the number, such as 300x200px",
    ),
    // Rounded up past the largest size, and a number below 1 with more decimals than 128 bits
    // hold.
    (
        "4294967295.1x1px",
        "4294967295.1x1px is not whole CSS pixels; round each side up, such as 300x200px",
    ),
    (
        "0.000000000000000000000000000000000000001x200px",
        "0.000000000000000000000000000000000000001x200px is not whole CSS pixels; round each \
         side up, such as 1x200px",
    ),
    (
        "640 x 360px",
        "write the unit right after the number, with no space, such as 640x360px",
    ),
    (
        "640×360px",
        "join the numbers with the letter x, such as 640x360px",
    ),
    // A comma is a decimal point to some and a thousands separator to others; neither is read.
    (
        "1,920x1,080px",
        "write decimals with a point, such as 300x200px",
    ),
    (
        "300.5x200.25px",
        "300.5x200.25px is not whole CSS pixels; round each side up, such as 301x201px",
    ),
    (
        "300x200.0001px",
        "300x200.0001px is not whole CSS pixels; round each side up, such as 300x201px",
    ),
    (
        "0x200px",
        "0x200px: a width and a height must be above 0, such as 300x200px",
    ),
    (
        "300x0.0px",
        "300x0.0px: a width and a height must be above 0, such as 300x200px",
    ),
    (
        "4294967296x1px",
        "4294967296x1px is larger than 4294967295px a side, the largest size seizurecheck reads; \
         write a smaller size, such as 300x200px",
    ),
    (
        "x200px",
        "x200px is not a number with a unit, such as 300x200px",
    ),
];

#[test]
fn a_size_shown_at_that_is_not_whole_css_pixels_is_refused() {
    let video = still_video().to_str().expect("a UTF-8 path");

    for &(value, reason) in REFUSED_SIZES {
        let output = seizurecheck(["--shown-at", value, video]);
        assert_eq!(output.status.code(), Some(3), "{value}");
        assert_eq!(stdout(&output), "", "{value}");
        assert!(
            stderr(&output).starts_with(&format!(
                "seizurecheck: invalid value '{value}' for '--shown-at <SIZE>': {reason}\n"
            )),
            "{value}: {}",
            stderr(&output)
        );
    }
}

/// The smallest and the largest size a side can have are taken.
#[test]
fn a_size_shown_at_takes_each_side_from_1_to_the_largest() {
    let video = still_video().to_str().expect("a UTF-8 path");

    for (size, side) in [("1x1px", 1_u64), ("4294967295x4294967295px", 4_294_967_295)] {
        let output = seizurecheck(["--shown-at", size, "--json", "-", video]);
        assert_eq!(output.status.code(), Some(0), "{size}: {}", stderr(&output));
        let report: serde_json::Value =
            serde_json::from_str(&stdout(&output)).expect("a JSON report");
        assert_eq!(
            [
                &report["viewing_condition"]["shown_width_css_px"],
                &report["viewing_condition"]["shown_height_css_px"],
            ],
            [&serde_json::json!(side), &serde_json::json!(side)],
            "{size}"
        );
    }
}

/// A size shown at describes a page, and a screen and a distance describe a screen seen from a
/// distance: the command takes one or the other.
#[test]
fn a_size_shown_at_takes_no_screen_or_distance() {
    let video = still_video().to_str().expect("a UTF-8 path");

    for given in [
        &["--screen", "27in", "--distance", "70cm"][..],
        &["--screen", "27in"],
        &["--distance", "70cm"],
    ] {
        let mut arguments = vec!["--shown-at", "300x200px"];
        arguments.extend(given);
        arguments.push(video);
        let output = seizurecheck(&arguments);
        assert_eq!(output.status.code(), Some(3), "{given:?}");
        assert_eq!(stdout(&output), "", "{given:?}");
        assert_eq!(
            stderr(&output),
            "seizurecheck: --shown-at is the size a web page shows the file at, and --screen \
             and --distance describe a screen seen from a distance: give one or the other. Run seizurecheck --help for the options.\n",
            "{given:?}"
        );
    }
}

#[test]
fn the_number_of_threads_changes_no_result() {
    let video = small_flash_video().to_str().expect("a UTF-8 path");

    let report_on = |threads: &str| {
        let output = seizurecheck_as_given(["--threads", threads, "--json", "-", video]);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        stdout(&output)
    };

    let on_one_thread = report_on("1");
    assert!(on_one_thread.contains("\"fail\""), "{on_one_thread}");
    assert_eq!(report_on("3"), on_one_thread);
}

/// The release check and a test below read these lines for clips that must get that far. A report
/// that held the counts would differ with the threads.
#[test]
fn the_counts_for_the_checks_of_the_project_go_to_standard_error_alone() {
    let video = small_flash_video().to_str().expect("a UTF-8 path");
    let given = ["--threads", "1", "--json", "-", video];
    let plain = seizurecheck_as_given(given);
    assert_eq!(stderr(&plain), "");
    let help = stdout(&seizurecheck_as_given(["--help"]));

    for (option, line) in [
        (
            "--count-shared-pattern-scans",
            "shared pattern scan: part of the lines first 0, unchanged lines known 0, \
             left out 0, lines of two rule sets compared 0\n",
        ),
        (
            "--count-frames-read-from-memory",
            "frames read from memory: 0\n",
        ),
    ] {
        let counted = seizurecheck_as_given([&[option][..], &given].concat());

        assert_eq!(counted.status.code(), Some(1), "{}", stderr(&counted));
        assert_eq!(stdout(&counted), stdout(&plain), "{option}");
        assert_eq!(stderr(&counted), line);
        assert!(!help.contains(option), "{help}");
    }
}

/// No clip of the real footage is sure to take the last two steps of the scan, so this generated one
/// must: `docs/adr/0497-the-release-check-sees-the-shared-pattern-scan-run.md`.
#[test]
fn a_generated_clip_takes_the_shared_pattern_scan_through_all_its_steps() {
    let video = scratch("shared_pattern_scan").join("reversing-bars.mkv");
    let (width, height) = (320, 180);
    let pictures = (0..120).map(|frame| {
        let mut picture = workload::reversing_bars(width, height, frame);
        // A little colour: a grey video never reaches the scan.
        picture.resize(width * height * 5 / 4, 124);
        picture.resize(width * height * 3 / 2, 132);
        picture
    });
    let (narrow, bt709) = (1, 1);
    write_ycbcr(&video, (320, 180), 24, (narrow, bt709), pictures);
    let video = video.to_str().expect("a UTF-8 path");
    // The memory is stated, as the program does without the scan when little happens to be free.
    let check = |threads| {
        let output = seizurecheck_as_given([
            "--memory",
            "1GB",
            "--count-shared-pattern-scans",
            "--threads",
            threads,
            "--json",
            "-",
            video,
        ]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        output
    };

    let alone = check("1");
    let shared = check("4");

    assert_eq!(stdout(&shared), stdout(&alone));
    // Each count is among the one before, so the last one stands for all four.
    let counts = stderr(&shared);
    let compared = counts
        .trim_end()
        .rsplit_once(" lines of two rule sets compared ")
        .and_then(|(_, count)| count.parse::<u64>().ok());
    assert!(compared.is_some_and(|count| count > 0), "{counts}");
}

/// The command on 12 threads keeps the latest frames in memory for the patterns and may start their
/// detailed reading late. No runner has that many processors, so nothing else here gets there:
/// `docs/adr/0501-a-check-runs-the-command-on-more-threads-than-the-runner-has.md`.
#[test]
fn stripes_that_move_back_after_a_rest_get_the_same_report_on_twelve_threads() {
    rested_stripes_get_the_same_report_on_twelve_threads(true);
}

/// The same for stripes that move on, which a reading that starts too late fails.
#[test]
fn stripes_that_move_on_after_a_rest_get_the_same_report_on_twelve_threads() {
    rested_stripes_get_the_same_report_on_twelve_threads(false);
}

/// Under all six rule sets a video in colour takes another way through the analysis than a grey one. A
/// thread beside it reads short patterns from memory while the video is still being decoded. The count
/// does not say whether it did: the last reading at the end of the video counts too, and takes the
/// patterns that this thread left. The tests of that thread in `analysis/batch.rs` of
/// `seizurecheck-core` hold that it reads.
#[test]
fn short_patterns_in_colour_get_the_same_report_on_twelve_threads() {
    let pictures =
        (0..workload::SHORT_BURSTS_FRAMES).map(|frame| (workload::short_bursts(frame), 140));
    let every_rule_set = IDENTIFIERS.join(",");
    let checks = [(every_rule_set.as_str(), Some(1))];
    let report = same_report_on_twelve_threads("short_patterns", pictures, &checks);

    let report: serde_json::Value = serde_json::from_str(&report).expect("a JSON report");
    for rule_set in report["rule_sets"].as_array().expect("the rule sets") {
        let id = rule_set["id"].as_str().expect("an identifier");
        let failures = rule_set["failures"].as_array().expect("the failures");
        let fails_for_a_pattern = failures
            .iter()
            .any(|failure| failure["pattern"].is_object());
        assert_eq!(
            fails_for_a_pattern,
            RULE_SETS_WITH_PATTERNS.contains(&id),
            "{id}"
        );
    }
}

/// The rule sets with a pattern rule.
const RULE_SETS_WITH_PATTERNS: [&str; 4] = [
    "iso-9241-391-2016",
    "itu-r-bt1702-3",
    "ofcom-2017",
    "nhk-jba-2020",
];

/// Checks the clip of [`workload::rested_stripes`] under each rule set with a pattern rule alone and
/// under all six.
fn rested_stripes_get_the_same_report_on_twelve_threads(back: bool) {
    let grey = 128;
    let pictures = (0..workload::RESTED_STRIPES_FRAMES)
        .map(|frame| (workload::rested_stripes(frame, back), grey));
    let every_rule_set = IDENTIFIERS.join(",");
    let checks: Vec<_> = RULE_SETS_WITH_PATTERNS
        .into_iter()
        .map(|rule_set| (rule_set, Some(i32::from(back))))
        .chain([(every_rule_set.as_str(), None)])
        .collect();
    same_report_on_twelve_threads(&format!("rested_stripes_{back}"), pictures, &checks);
}

/// Compares the reports of 1 and 12 threads on a clip, for each list of rule sets with the exit code it
/// must give, and returns the last report. A picture is its luma and the code value of all its chroma
/// samples. The clip is removed again, as it is large.
fn same_report_on_twelve_threads(
    name: &str,
    pictures: impl Iterator<Item = (Vec<u8>, u8)>,
    checks: &[(&str, Option<i32>)],
) -> String {
    let directory = scratch(&format!("twelve_threads_{name}"));
    let video = directory.join("clip.mkv");
    let (width, height) = workload::RESTED_STRIPES_SIZE;
    let pictures = pictures.map(|(mut picture, chroma)| {
        picture.resize(width * height * 3 / 2, chroma);
        picture
    });
    let size = [width, height].map(|side| u32::try_from(side).expect("a small picture"));
    let (narrow, bt709) = (1, 1);
    write_ycbcr(&video, size.into(), 25, (narrow, bt709), pictures);
    // The memory is stated, as the command does without the latest frames when little is free.
    let check = |threads, rule_sets: &str| {
        seizurecheck_as_given([
            "--memory",
            "4GB",
            "--count-frames-read-from-memory",
            "--threads",
            threads,
            "--rule-set",
            rule_sets,
            "--json",
            "-",
            video.to_str().expect("a UTF-8 path"),
        ])
    };

    let mut report = String::new();
    for &(rule_sets, expected) in checks {
        let reference = check("1", rule_sets);
        let threaded = check("12", rule_sets);

        if expected.is_some() {
            let messages = stderr(&reference);
            assert_eq!(reference.status.code(), expected, "{rule_sets}: {messages}");
        }
        assert_eq!(
            threaded.status.code(),
            reference.status.code(),
            "{rule_sets}"
        );
        assert_eq!(stdout(&threaded), stdout(&reference), "{rule_sets}");
        // Without this, a change of the memory estimate would turn the test into one of nothing.
        assert_eq!(frames_read_from_memory(&reference), Some(0), "{rule_sets}");
        assert!(
            frames_read_from_memory(&threaded).is_some_and(|frames| frames > 0),
            "{rule_sets}: {}",
            stderr(&threaded)
        );
        report = stdout(&reference);
    }
    fs::remove_dir_all(directory).expect("the clip is removed");
    report
}

/// What `--count-frames-read-from-memory` wrote to standard error.
fn frames_read_from_memory(output: &Output) -> Option<u64> {
    stderr(output)
        .lines()
        .find_map(|line| line.strip_prefix("frames read from memory: "))
        .and_then(|frames| frames.parse().ok())
}

#[test]
fn a_pattern_on_the_first_frame_replays_with_four_threads() {
    let video = scratch("first_frame_pattern").join("checkerboard.apng");
    let mut animation =
        support::Apng::create_stating(&video, 256, 128, 3, 25, 1, support::ColourChunks::Srgb);
    for frame in 0..3 {
        let rgb: Vec<u8> = (0..128)
            .flat_map(|y| {
                (0..256).flat_map(move |x| {
                    let white = (x / 4) % 2 == (y / 4) % 2;
                    [200 * u8::from(white) + frame; 3]
                })
            })
            .collect();
        animation.push_rgb(&rgb, (1, 25));
    }
    animation.finish();
    let report = |threads| {
        let output = seizurecheck_as_given([
            "--threads",
            threads,
            "--memory",
            "2GB",
            "--json",
            "-",
            video.to_str().unwrap(),
        ]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        stdout(&output)
    };
    assert_eq!(report("4"), report("1"));
}

#[test]
fn the_number_of_threads_is_a_whole_number_above_zero() {
    let video = still_video().to_str().expect("a UTF-8 path");

    // "-1" reads as an option, so it is refused as an unexpected argument.
    for (threads, reason) in [
        ("0", "is not a whole number of threads above 0"),
        ("-1", "unexpected argument '-1'"),
        ("2.5", "is not a whole number of threads above 0"),
        ("many", "is not a whole number of threads above 0"),
    ] {
        let output = seizurecheck_as_given(["--threads", threads, video]);
        assert_eq!(output.status.code(), Some(3), "{threads}");
        assert_eq!(stdout(&output), "", "{threads}");
        assert!(
            stderr(&output).starts_with("seizurecheck: ") && stderr(&output).contains(reason),
            "{threads}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn a_missing_file_gets_no_verdict() {
    let directory = scratch("a_missing_file_gets_no_verdict");
    let missing = directory.join("missing.mp4");

    let output = seizurecheck([missing.as_os_str()]);

    assert_unfinished(&output);
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: {}: the file does not exist. Check its folder and its name. There is no \
             verdict.\n",
            missing.display()
        )
    );
}

/// Control characters, which a terminal would act on, among them line feeds at both ends.
const CONTROLS: &str = "\na\u{1b}]0;title\u{7}\u{1b}[2K\rb\u{9b}8m\u{7f}\n";
/// The same characters as the command prints them.
const CONTROLS_ESCAPED: &str = "\\na\\u{1b}]0;title\\u{7}\\u{1b}[2K\\rb\\u{9b}8m\\u{7f}\\n";

/// Unix only: Windows refuses such a name with another error than a missing file. The command
/// runs in the scratch directory, so the message holds no other path.
#[cfg(unix)]
#[test]
fn control_characters_in_a_file_name_print_as_escapes() {
    let directory = scratch("control_characters_in_a_file_name_print_as_escapes");

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_seizurecheck"))
        .current_dir(&directory)
        .arg(CONTROLS)
        .output()
        .expect("the seizurecheck binary starts");

    assert_unfinished(&output);
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: {CONTROLS_ESCAPED}: the file does not exist. Check its folder and \
             its name. There is no verdict.\n"
        )
    );
}

/// The decoder takes only names in valid UTF-8, and the name says nothing about the video. Linux
/// only: macOS refuses to create such a file.
#[cfg(target_os = "linux")]
#[test]
fn a_video_whose_name_is_not_utf_8_is_not_refused() {
    use std::os::unix::ffi::OsStrExt as _;

    let directory = scratch("a_video_whose_name_is_not_utf_8_is_not_refused");
    let video = directory.join(std::ffi::OsStr::from_bytes(b"vid\xe9o.gif"));
    std::fs::copy(still_video(), &video).expect("the video is copied");

    let output = seizurecheck([video.as_os_str()]);

    assert_unfinished(&output);
    assert!(
        stderr(&output).contains("is not valid Unicode")
            && stderr(&output).contains("Rename it and check the file again"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn control_characters_in_a_refused_rule_set_print_as_escapes() {
    let output = seizurecheck(["--rule-set", CONTROLS, "video.mp4"]);

    assert_eq!(output.status.code(), Some(3));
    assert_eq!(stdout(&output), "");
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: --rule-set {CONTROLS_ESCAPED}: no rule set has this identifier. The \
             identifiers are: {}. Run seizurecheck --help for the options.\n",
            IDENTIFIERS.join(", ")
        )
    );
}

/// clap's refusal spans several lines, so with an argument that holds a control character it is
/// printed on one line, for a long option and for a short one.
#[test]
fn control_characters_in_an_unknown_option_print_as_escapes() {
    let long = seizurecheck_as_given([format!("--{CONTROLS}").as_str(), "video.mp4"]);
    let short = seizurecheck_as_given(["-\t", "video.mp4"]);

    assert_eq!(long.status.code(), Some(3));
    assert_eq!(stdout(&long), "");
    assert_eq!(
        stderr(&long),
        format!(
            "seizurecheck: unexpected argument '--{CONTROLS_ESCAPED}' found\\n\\nUsage: \
             seizurecheck [OPTIONS] <FILE>. Run seizurecheck --help for the options.\n"
        )
    );
    assert_eq!(short.status.code(), Some(3));
    assert_eq!(stdout(&short), "");
    assert_eq!(
        stderr(&short),
        "seizurecheck: unexpected argument '-\\t' found\\n\\nUsage: seizurecheck [OPTIONS] \
         <FILE>. Run seizurecheck --help for the options.\n"
    );
}

/// A video whose name holds control characters gets its verdict, the summary names no file but
/// its automatic report with escapes, and the JSON report gives the name with JSON escapes.
#[cfg(unix)]
#[test]
fn a_video_whose_name_holds_control_characters_is_checked_and_reported_without_them() {
    let directory =
        scratch("a_video_whose_name_holds_control_characters_is_checked_and_reported_without_them");
    let plain = flashing_video();
    let video = directory.join(format!("{CONTROLS}.apng"));
    std::fs::copy(plain, &video).expect("the video is copied");
    let itu = |path: &Path| {
        seizurecheck([
            "--rule-set".as_ref(),
            "itu-r-bt1702-3".as_ref(),
            path.as_os_str(),
        ])
    };
    let has_control_characters = |text: &str| {
        text.chars()
            .any(|character| character.is_control() && character != '\n')
    };

    let summary = itu(&video);
    let report = seizurecheck(["--json".as_ref(), "-".as_ref(), video.as_os_str()]);

    assert_eq!(summary.status.code(), Some(1), "{}", stderr(&summary));
    assert_eq!(stderr(&summary), "");
    let text = stdout(&summary);
    assert_eq!(
        summary_verdicts(&text),
        [("ITU-R BT.1702-3".to_owned(), "fail".to_owned())],
        "{text}"
    );
    assert!(!has_control_characters(&text), "{text:?}");
    // The summary names no file but the automatic report, whose name shows the control
    // characters as escapes; every other line is the one of the same video under a plain name.
    let report_line = |text: &str| {
        text.lines()
            .find(|line| line.starts_with("Report       "))
            .unwrap_or_else(|| panic!("no report line in:\n{text}"))
            .to_owned()
    };
    let other_lines = |text: &str| {
        text.lines()
            .filter(|line| !line.starts_with("Report       "))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        report_line(&text),
        format!("Report       {CONTROLS_ESCAPED}.apng.seizurecheck.html")
    );
    let plain_text = stdout(&itu(plain));
    assert_eq!(other_lines(&text), other_lines(&plain_text));
    assert_eq!(
        report_line(&plain_text),
        "Report       flashing.apng.seizurecheck.html"
    );
    assert_eq!(report.status.code(), Some(1), "{}", stderr(&report));
    let json = stdout(&report);
    assert!(
        json.contains(
            "\"name\": \"\\na\\u001b]0;title\\u0007\\u001b[2K\\rb\\u009b8m\\u007f\\n.apng\""
        ),
        "{json}"
    );
    assert!(!has_control_characters(&json), "{json:?}");
    assert_eq!(
        support::json(&report)["input"]["name"],
        format!("{CONTROLS}.apng")
    );
}

fn assert_regular_file_required(output: &std::process::Output, path: &Path) {
    assert_unfinished(output);
    let reason = stderr(output);
    assert!(reason.contains(&path.display().to_string()), "{reason}");
    for part in [
        "regular file",
        "several times",
        "pipe",
        "Save the video to a file",
    ] {
        assert!(reason.contains(part), "{reason}");
    }
}

#[test]
fn a_directory_is_not_a_regular_video_file() {
    let directory = scratch("a_directory_is_not_a_regular_video_file");
    assert_regular_file_required(&seizurecheck([&directory]), &directory);
}

#[cfg(target_os = "linux")]
fn check_standard_input(input: impl Into<std::process::Stdio>) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_seizurecheck"))
        .args(["--threads", "1", "--no-html", "/dev/stdin"])
        .stdin(input)
        .output()
        .expect("the seizurecheck binary starts")
}

#[cfg(target_os = "linux")]
#[test]
fn a_pipe_on_standard_input_keeps_all_its_bytes() {
    use std::io::{Read as _, Write as _};

    let (mut reader, mut writer) = std::io::pipe().expect("a pipe");
    writer.write_all(b"video").expect("bytes in the pipe");
    drop(writer);
    let output = check_standard_input(reader.try_clone().expect("a second handle to the pipe"));

    let mut unread = Vec::new();
    reader
        .read_to_end(&mut unread)
        .expect("the remaining bytes");
    assert_eq!(unread, b"video");
    assert_regular_file_required(&output, Path::new("/dev/stdin"));
}

#[cfg(target_os = "linux")]
#[test]
fn a_named_pipe_is_refused_without_waiting_for_a_writer() {
    use std::process::Command;

    let directory = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a pipe directory");
    let path = directory.path().join("video");
    let created = Command::new("mkfifo")
        .arg(&path)
        .status()
        .expect("mkfifo starts");
    assert!(created.success());

    // Opening the pipe for reading would wait forever, so bound the wait.
    let output = Command::new("timeout")
        .args([
            "10",
            env!("CARGO_BIN_EXE_seizurecheck"),
            "--threads",
            "1",
            "--no-html",
        ])
        .arg(&path)
        .output()
        .expect("timeout starts");
    assert_regular_file_required(&output, &path);
}

#[cfg(target_os = "linux")]
#[test]
fn a_regular_file_on_standard_input_gets_its_verdicts() {
    let file = std::fs::File::open(still_video()).expect("the video opens");
    let output = check_standard_input(file);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        summary_verdicts(&stdout(&output)),
        SHORT_NAMES.map(|name| (name.to_owned(), "pass".to_owned()))
    );
}

#[test]
fn a_file_that_is_not_a_video_gets_no_verdict() {
    let directory = scratch("a_file_that_is_not_a_video_gets_no_verdict");
    let text = directory.join("notes.txt");
    std::fs::write(&text, "not a video\n").expect("the text file is written");

    let output = seizurecheck([text.as_os_str()]);

    assert_refused(&output);
    // The path stands once, before the reason.
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: {}: cannot open the file: no readable video header. Check that this is \
             a complete video in a supported format. Invalid data found when processing input. \
             There is no verdict.\n",
            text.display()
        )
    );
}

#[test]
fn a_composition_playlist_says_what_to_check_instead() {
    let playlist = fixture("composition-playlist-of-an-imf-package.xml");
    let output = seizurecheck([playlist.as_os_str()]);

    assert_refused(&output);
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: {}: no video to analyse: the file is the composition playlist of an IMF \
             package. It names the files that hold the video, and seizurecheck opens no file that \
             nobody named. Export the whole composition as one video file and check that, or check \
             each MXF video track file of the package. A flash across the join of two track files is \
             only checked in an export. There is no verdict.\n",
            playlist.display()
        )
    );
}

#[test]
fn a_cut_h264_picture_explains_the_macroblock_error() {
    let clip = scratch("a_cut_h264_picture").join("cut.h264");
    let video = std::fs::read(fixture("h264-at-30.h264")).expect("read the H.264 stream");
    std::fs::write(&clip, &video[..766]).expect("cut the first picture short");
    let output = seizurecheck([clip.as_os_str()]);
    assert_refused(&output);
    // The pinned FFmpeg builds report different offsets for the same cut.
    // In order below, macOS, Linux and Windows all stop in the first macroblock.
    let diagnostic = stderr(&output);
    assert!(
        [
            "h264: error while decoding MB 0 0, bytestream -5",
            "h264: error while decoding MB 0 0, bytestream -19",
            "h264: error while decoding MB 0 0, bytestream -21",
        ]
        .iter()
        .any(|message| diagnostic
            == format!(
                "seizurecheck: {}: the file is damaged at frame 1: part of the H.264 picture is \
             cut or damaged. {message}. There is no verdict.\n",
                clip.display()
            )),
        "{diagnostic}"
    );
}

#[test]
fn a_file_damaged_in_its_last_frame_gets_no_verdict() {
    let output = seizurecheck([fixture("damaged-truncated-in-last-frame.mp4").as_os_str()]);

    assert_refused(&output);
}

#[test]
fn an_animated_image_that_is_cut_short_between_two_frames_gets_no_verdict() {
    for (name, reason) in [
        (
            "damaged-gif-without-its-trailer.gif",
            "the GIF ends without the trailer that ends every GIF",
        ),
        (
            "damaged-apng-cut-inside-its-iend-chunk.apng",
            "the animated PNG ends without the IEND chunk that ends every PNG",
        ),
        (
            "damaged-webp-cut-between-two-frames.webp",
            "the WebP header states a file of 1124 bytes, and the file has 152",
        ),
    ] {
        let output = seizurecheck([fixture(name).as_os_str()]);

        assert_refused(&output);
        assert!(
            stderr(&output).contains(reason),
            "{name}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn invalid_motion_codes_get_no_verdict_or_fresh_report() {
    let directory = scratch("invalid_motion_codes_get_no_verdict_or_fresh_report");
    for name in [
        "damaged-invalid-motion-code.m1v",
        "damaged-invalid-motion-code.m2v",
    ] {
        let json = directory.join(format!("{name}.json"));
        let html = directory.join(format!("{name}.html"));
        let output = seizurecheck([
            "--rule-set".as_ref(),
            "wcag-2-2-sc-2-3-1".as_ref(),
            "--json".as_ref(),
            json.as_os_str(),
            "--html".as_ref(),
            html.as_os_str(),
            fixture(name).as_os_str(),
        ]);
        assert_refused(&output);
        assert!(
            stderr(&output).contains("the file is damaged"),
            "{}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains("Invalid data found when processing input"),
            "{}",
            stderr(&output)
        );
        assert!(!json.exists(), "{name} wrote a JSON report");
        assert!(!html.exists(), "{name} wrote an HTML report");
    }
}

#[test]
fn forbidden_macroblock_syntax_gets_no_verdict_or_fresh_report() {
    let directory = scratch("forbidden_macroblock_syntax_gets_no_verdict_or_fresh_report");
    for name in [
        "damaged-dual-prime-in-a-b-picture-both.m2v",
        "damaged-dual-prime-in-a-b-picture-forward.m2v",
        "damaged-dual-prime-in-a-b-picture-backward.m2v",
        "damaged-picture-ends-in-skipped-macroblocks-p.m2v",
        "damaged-picture-ends-in-skipped-macroblocks-b.m2v",
        "damaged-picture-ends-in-skipped-macroblocks-p.m1v",
        "damaged-picture-ends-in-skipped-macroblocks-b.m1v",
        "damaged-skip-past-the-picture-end.m2v",
        "damaged-skip-past-the-picture-end.m1v",
        "damaged-skip-short-of-the-picture-end.m2v",
        "damaged-skip-over-a-row-end.m2v",
        "damaged-slice-over-a-row-end.m2v",
        "damaged-skip-after-an-intra-macroblock-in-a-b-picture.m2v",
        "damaged-macroblock-stuffing-p.m2v",
        "damaged-macroblock-stuffing-b.m2v",
        "damaged-dc-below-zero.m2v",
        "damaged-dc-below-zero-at-10-bits.m2v",
        "damaged-dc-size-9.m2v",
        "damaged-dc-size-9.m1v",
    ] {
        let json = directory.join(format!("{name}.json"));
        let html = directory.join(format!("{name}.html"));
        let output = seizurecheck([
            "--rule-set".as_ref(),
            "wcag-2-2-sc-2-3-1".as_ref(),
            "--json".as_ref(),
            json.as_os_str(),
            "--html".as_ref(),
            html.as_os_str(),
            fixture(name).as_os_str(),
        ]);
        assert_refused(&output);
        assert!(
            stderr(&output).contains("the file is damaged"),
            "{name}: {}",
            stderr(&output)
        );
        assert!(!json.exists(), "{name} wrote a JSON report");
        assert!(!html.exists(), "{name} wrote an HTML report");
    }
}

#[test]
fn the_controls_of_forbidden_macroblock_syntax_get_a_verdict() {
    for name in [
        "mpeg2-frame-prediction-in-a-b-picture-both.m2v",
        "mpeg2-frame-prediction-in-a-b-picture-forward.m2v",
        "mpeg2-frame-prediction-in-a-b-picture-backward.m2v",
        "mpeg2-dual-prime-in-a-p-picture.m2v",
        "mpeg2-dual-prime-in-a-p-picture-before-a-b-picture.m2v",
        "mpeg2-skip-inside-a-row-p.m2v",
        "mpeg2-skip-inside-a-row-b.m2v",
        "mpeg1-skip-inside-a-row-p.m1v",
        "mpeg1-skip-inside-a-row-b.m1v",
        "mpeg1-skip-over-a-row-end.m1v",
        "mpeg2-without-macroblock-stuffing-p.m2v",
        "mpeg2-without-macroblock-stuffing-b.m2v",
        "mpeg1-macroblock-stuffing-p.m1v",
        "mpeg1-macroblock-stuffing-b.m1v",
        "mpeg2-dc-edges.m2v",
        "mpeg2-dc-edges-at-10-bits.m2v",
        "mpeg1-dc-edges.m1v",
        "mpeg1-dc-below-zero.m1v",
    ] {
        let output = seizurecheck([
            "--no-html".as_ref(),
            "--rule-set".as_ref(),
            "wcag-2-2-sc-2-3-1".as_ref(),
            fixture(name).as_os_str(),
        ]);
        assert_eq!(output.status.code(), Some(0), "{name}: {}", stderr(&output));
        let summary = stdout(&output);
        assert_eq!(
            summary_verdicts(&summary),
            [("WCAG 2.2 SC 2.3.1".to_owned(), "pass".to_owned())],
            "{name}: {summary}"
        );
    }
}

#[test]
fn a_repeated_frame_time_that_cannot_be_placed_points_to_the_original_file() {
    let file = fixture("time-repeats.mkv");
    let output = seizurecheck(["--no-html".as_ref(), file.as_os_str()]);

    assert_refused(&output);
    let message = stderr(&output);
    for detail in [
        "the frame's time of 1001 ticks is not after the 1001 ticks",
        "when the frame is shown is unclear at frame 3",
        "Frame times like these often come from a cut made with stream copy (`ffmpeg -c copy`). \
         Check a time range of the original file, or cut it again and re-encode the video",
    ] {
        assert!(message.contains(detail), "{message}");
    }
}

#[test]
fn a_repeat_after_a_placed_frame_also_points_to_the_original_file() {
    let file = fixture("times-early-frame-after-a-near-repeat-at-the-end.mp4");
    let output = seizurecheck(["--no-html".as_ref(), file.as_os_str()]);
    assert_refused(&output);
    let message = stderr(&output);
    for detail in [
        "was placed at 28800 ticks",
        "this frame's time of 28800 ticks",
        "when the frames are shown is unclear at frame 10",
        "stream copy (`ffmpeg -c copy`)",
        "Check a time range of the original file",
        "re-encode the video",
    ] {
        assert!(message.contains(detail), "{message}");
    }
}

#[test]
fn a_frame_time_that_steps_back_with_no_other_time_gets_no_verdict() {
    let output = seizurecheck([fixture("times-step-back-at-a-join.mkv").as_os_str()]);

    assert_refused(&output);
    assert!(
        // The tenth frame: a message counts frames from 1.
        stderr(&output).contains("when the frame is shown is unclear at frame 10"),
        "stderr was: {}",
        stderr(&output)
    );
}

#[test]
fn a_frame_missing_from_a_constant_rate_is_named_and_the_verdict_stands() {
    let file = fixture("h264-missing-frame.mkv");
    let output = seizurecheck(["--no-html".as_ref(), file.as_os_str()]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr was: {}",
        stderr(&output)
    );
    assert_eq!(
        labelled_values(&stdout(&output), "Note"),
        [
            "The frames sit on the grid of 25 frames per second, and one slot of that grid holds \
             no frame, at 0:00.20. Each such slot lost its frame, or shows the frame before it \
             for longer. A file can lose a frame and still decode without an error, and a lost \
             frame can be one that flashes, so a pass says nothing about these slots."
        ],
        "stdout was: {}",
        stdout(&output)
    );
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), file.as_os_str()]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    let slots = &report["video"]["empty_frame_slots"];
    assert_eq!(slots["count"], 1);
    assert_eq!(slots["first"]["seconds"], 0.2);
    assert_eq!(slots["frame_rate"]["frames_per_second"], 25);
}

#[test]
fn frames_on_the_grid_of_their_rate_get_no_note() {
    let file = fixture("h264-420-8-bt709.mp4");
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), file.as_os_str()]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert!(report["video"]["empty_frame_slots"].is_null());
    assert!(
        !stdout(&seizurecheck(["--no-html".as_ref(), file.as_os_str()]))
            .contains("slot of that grid")
    );
}

#[test]
fn a_stream_cut_after_a_picture_shown_later_is_named_and_the_verdict_stands() {
    let file = fixture("cut-after-a-picture-shown-later.h264");
    let output = seizurecheck(["--no-html".as_ref(), file.as_os_str()]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr was: {}",
        stderr(&output)
    );
    assert_eq!(
        labelled_values(&stdout(&output), "Note"),
        [
            "seizurecheck has no verified total length or frame count for the selected video \
             stream. The order its frames are shown in skips 2 frames near its end, so the file \
             was cut. A pass says nothing about the missing frames or any after them."
        ],
        "stdout was: {}",
        stdout(&output)
    );
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), file.as_os_str()]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(report["video"]["unstated_length"]["missing_at_the_end"], 2);
}

#[test]
fn a_check_that_stops_before_the_end_names_no_hole() {
    let file = fixture("cut-after-a-picture-shown-later.h264");
    let output = seizurecheck([
        "--to".as_ref(),
        "0:00.20".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        file.as_os_str(),
    ]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    let unstated = &report["video"]["unstated_length"];
    assert!(unstated.is_object() && unstated["missing_at_the_end"].is_null());
}

#[test]
fn a_complete_stream_without_a_verified_length_gets_the_note() {
    let file = fixture("h264-b-pictures.h264");
    let output = seizurecheck(["--no-html".as_ref(), file.as_os_str()]);
    assert_eq!(
        labelled_values(&stdout(&output), "Note"),
        [
            "seizurecheck has no verified total length or frame count for the selected video \
             stream. A file cut at a frame boundary can look complete. A pass says nothing about \
             frames after its end."
        ],
        "stdout was: {}",
        stdout(&output)
    );
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), file.as_os_str()]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    let unstated = &report["video"]["unstated_length"];
    assert!(unstated.is_object() && unstated["missing_at_the_end"].is_null());
}

#[test]
fn a_fragment_cut_with_a_movie_duration_still_names_the_unverified_video_length() {
    let file = fixture("fragmented-with-total-duration-stops-after-second-fragment.mp4");
    let output = seizurecheck(["--no-html".as_ref(), file.as_os_str()]);
    assert!(
        stdout(&output).contains(
            "seizurecheck has no verified total length or frame count for the selected video stream."
        ),
        "stdout was: {}",
        stdout(&output)
    );

    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), file.as_os_str()]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr was: {}",
        stderr(&output)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(report["video"]["duration"]["seconds"], 0.24);
    assert_eq!(
        report["video"]["unstated_length"],
        serde_json::json!({ "missing_at_the_end": null })
    );
}

#[test]
fn a_format_that_states_its_length_gets_no_such_note() {
    let file = fixture("h264-420-8-bt709.mp4");
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), file.as_os_str()]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert!(report["video"]["unstated_length"].is_null());
    assert!(
        !stdout(&seizurecheck(["--no-html".as_ref(), file.as_os_str()]))
            .contains("no verified total length")
    );
}

#[test]
fn a_damaged_first_frame_is_frame_1() {
    let output = seizurecheck([fixture("damaged-truncated-in-first-frame.mp4").as_os_str()]);

    assert_refused(&output);
    assert!(
        stderr(&output).contains("the file is damaged at frame 1"),
        "stderr was: {}",
        stderr(&output)
    );
}

#[test]
fn a_layout_seizurecheck_does_not_read_is_not_called_damage() {
    let file = fixture("unproven-field-picture.m2v");

    let output = seizurecheck([file.as_os_str()]);

    assert_refused(&output);
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: {}: seizurecheck does not read the layout of the video at frame 1, at or \
             shortly before the packet at byte 290: a field picture whose picture coding \
             extension sets top_field_first, repeat_first_field or progressive_frame, or that \
             stands in a progressive sequence. There is no verdict.\n",
            file.display()
        )
    );
}

/// `docs/adr/0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md`.
#[test]
fn a_stream_of_field_pictures_gets_a_verdict_and_the_same_one_in_a_program_stream() {
    let verdicts = |name: &str| {
        let output = seizurecheck([fixture(name).as_os_str(), "--json".as_ref(), "-".as_ref()]);
        assert_eq!(output.status.code(), Some(1), "{name}: {}", stderr(&output));
        let report = support::json(&output);
        assert_eq!(report["video"]["duration"]["seconds"], 0.4, "{name}");
        assert!(report["presentation"].is_null(), "{name}");
        if std::path::Path::new(name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("mpg"))
        {
            assert!(stdout(&output).contains("two field pictures in a program stream"));
        }
        IDENTIFIERS.map(|id| support::rule_set(&report, id)["verdict"].clone())
    };

    // In the order of `IDENTIFIERS`.
    let expected = ["fail", "fail", "pass", "pass", "pass", "pass"];
    for name in [
        "mpeg2-field-pictures-top-first.m2v",
        "mpeg2-field-pictures-top-first.mpg",
    ] {
        assert_eq!(verdicts(name), expected, "{name}");
    }
}

#[test]
fn a_damaged_field_picture_gets_no_verdict() {
    for (name, said) in [
        (
            "damaged-field-picture-with-slices-that-overlap.m2v",
            "the file is damaged at frame 1",
        ),
        (
            "damaged-field-pictures-of-one-parity.m2v",
            "the file is damaged at frame 1",
        ),
        (
            "unproven-zeros-for-a-second-field-picture.m2v",
            "seizurecheck does not read the layout of the video at frame 1",
        ),
    ] {
        let output = seizurecheck([fixture(name).as_os_str()]);

        assert_refused(&output);
        assert!(
            stderr(&output).contains(said),
            "{name}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn a_file_coded_as_two_field_pictures_is_measured_on_the_fields() {
    // The order comes from the parity of the first coded field picture, and the timing,
    // raster and chroma rows are checked against the field model of ADR 0264.
    let output = seizurecheck([
        fixture("mpeg2-field-pictures-bottom-first.ts").as_os_str(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = support::json(&output);
    let presentation = report["presentation"].clone();
    assert_eq!(
        presentation["source_field_order"], "bottom_field_first",
        "{report}"
    );
    assert_eq!(
        presentation["field_order_origin"], "decoder_output",
        "{report}"
    );
    assert_eq!(presentation["source_pictures"], 10, "{report}");
    assert_eq!(presentation["samples"], 20, "{report}");
    assert_eq!(support::not_checked(&report), ["moving-flashes"]);
}

#[test]
fn paired_frame_and_field_picture_mpeg2_streams_report_matching_field_flashes() {
    let dir = tempfile::tempdir().unwrap();
    for (frame_fixture, field_fixture, expected_order) in [
        (
            "mpeg2-field-patch-tff.ts",
            "mpeg2-field-pictures-field-patch-tff.ts",
            "top_field_first",
        ),
        (
            "mpeg2-field-patch-bff.ts",
            "mpeg2-field-pictures-field-patch-bff.ts",
            "bottom_field_first",
        ),
    ] {
        let mut reports = Vec::new();
        for name in [frame_fixture, field_fixture] {
            let report_path = dir.path().join(format!("{name}.json"));
            let output = seizurecheck([
                "--json".as_ref(),
                report_path.as_os_str(),
                fixture(name).as_os_str(),
            ]);
            assert_eq!(output.status.code(), Some(1), "{name}: {}", stderr(&output));
            let report: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&report_path).unwrap()).unwrap();
            assert_eq!(
                report["presentation"]["model"], "spatial_bob_repeat",
                "{name}"
            );
            assert_eq!(
                report["presentation"]["source_field_order"], expected_order,
                "{name}"
            );
            assert_eq!(report["presentation"]["source_pictures"], 25, "{name}");
            assert_eq!(report["presentation"]["samples"], 50, "{name}");
            assert_eq!(
                report["presentation"]["interval_origin"], "mpeg2_sequence",
                "{name}"
            );
            assert_eq!(
                report["presentation"].get("stopped"),
                Some(&serde_json::Value::Null),
                "{name}"
            );
            assert_eq!(support::not_checked(&report), ["moving-flashes"], "{name}");
            reports.push(report);
        }
        let (frame_report, field_report) = (&reports[0], &reports[1]);
        let frame_sets = frame_report["rule_sets"].as_array().unwrap();
        let field_sets = field_report["rule_sets"].as_array().unwrap();
        assert_eq!(frame_sets.len(), field_sets.len(), "{expected_order}");
        for (frame_rs, field_rs) in frame_sets.iter().zip(field_sets) {
            assert_eq!(frame_rs["id"], field_rs["id"], "{expected_order}");
            assert_eq!(
                frame_rs["verdict"], "fail",
                "{expected_order}: {}",
                frame_rs["id"]
            );
            assert_eq!(
                field_rs["verdict"], frame_rs["verdict"],
                "{expected_order}: {}",
                field_rs["id"]
            );
            let summarize = |rs: &serde_json::Value| -> Vec<(String, String, serde_json::Value, serde_json::Value)> {
                rs["failures"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| {
                        (
                            f["kind"].as_str().unwrap_or("").to_string(),
                            f["found_in"].as_str().unwrap_or("").to_string(),
                            f["start"].clone(),
                            f["end"].clone(),
                        )
                    })
                    .collect()
            };
            let frame_failures = summarize(frame_rs);
            let field_failures = summarize(field_rs);
            assert!(
                field_failures.iter().any(|(kind, found_in, _, _)| {
                    kind == "luminance_flash" && found_in == "fields"
                }),
                "{expected_order} {}: {field_failures:?}",
                field_rs["id"]
            );
            assert_eq!(
                field_failures, frame_failures,
                "{expected_order} {}: frame={frame_failures:?} field={field_failures:?}",
                field_rs["id"]
            );
        }
    }
}

#[test]
fn the_presentation_option_is_gone() {
    let output = seizurecheck([
        fixture("mpeg2-field-patch-tff.ts").as_os_str(),
        "--presentation".as_ref(),
        "spatial-bob-repeat".as_ref(),
    ]);

    assert_eq!(output.status.code(), Some(3));
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).contains("unexpected argument '--presentation'"),
        "stderr was: {}",
        stderr(&output)
    );
}

#[test]
fn a_b_picture_that_predicts_from_before_a_group_marked_closed_gets_no_verdict() {
    let file = fixture("damaged-b-pictures-predicting-forward-in-a-closed-group.m2v");

    let output = seizurecheck([file.as_os_str()]);

    assert_refused(&output);
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: {}: the file is damaged at frame 1, at or shortly before the packet at \
             byte 1031: a B picture at the start of the stream predicts from a picture before \
             its group of pictures, which was not decoded, although the group is marked closed. \
             There is no verdict.\n",
            file.display()
        )
    );
}

/// `docs/adr/0331-a-video-whose-transparency-is-a-second-coded-picture-is-not-read.md`.
#[test]
fn a_video_with_a_coded_alpha_picture_gets_no_verdict() {
    for (name, first_packet) in [("vp9-alpha.webm", 443), ("vp8-alpha.webm", 427)] {
        let file = fixture(name);

        let output = seizurecheck([file.as_os_str()]);

        assert_refused(&output);
        assert_eq!(
            stderr(&output),
            format!(
                "seizurecheck: {}: seizurecheck does not read the layout of the video at frame \
                 1, at or shortly before the packet at byte {first_packet}: a WebM or Matroska \
                 video with transparency, stored as a second coded picture beside a frame \
                 (BlockAddID 1), which the decoder leaves out, so a verdict would be about \
                 pictures without that transparency. There is no verdict.\n",
                file.display()
            ),
            "{name}"
        );
    }

    // An opaque VP9 video in WebM keeps its verdict.
    let opaque = seizurecheck([
        "--no-html".as_ref(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        fixture("vp9-420-8.webm").as_os_str(),
    ]);
    assert_eq!(opaque.status.code(), Some(0), "{}", stderr(&opaque));
    let summary = stdout(&opaque);
    assert_eq!(
        summary_verdicts(&summary),
        [("WCAG 2.2 SC 2.3.1".to_owned(), "pass".to_owned())],
        "{summary}"
    );
}

#[test]
fn an_h264_crop_change_cannot_hide_the_flashing_half_of_the_picture() {
    let old = fixture("h264-crop-old.h264");
    let output = seizurecheck(["--json".as_ref(), "-".as_ref(), old.as_os_str()]);
    assert_refused(&output);
    let message = stderr(&output);
    assert!(message.contains("different crops"), "{message}");
    assert!(message.contains("frame 21"), "{message}");
    // The right half flashes from the first picture on, or once the crop ends.
    for name in ["h264-crop-full.h264", "h264-crop-resent.h264"] {
        let output = seizurecheck(["--json".as_ref(), "-".as_ref(), fixture(name).as_os_str()]);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        let report = support::json(&output);
        assert_eq!(
            support::rule_set(&report, "itu-r-bt1702-3")["verdict"],
            "fail",
            "{name}"
        );
    }
}

#[test]
fn a_flash_that_spans_a_change_of_the_shape_is_counted() {
    // Four frames of 64 by 48 and four of 96 by 64 pixels, with three transitions in each part.
    let name = "vp8-picture-changes-shape-partway.webm";
    let output = seizurecheck([fixture(name).as_os_str(), "--json".as_ref(), "-".as_ref()]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = support::json(&output);
    assert_eq!(report["video"]["width"], 113);
    assert_eq!(report["video"]["height"], 64);
    let verdicts: Vec<_> = report["rule_sets"]
        .as_array()
        .expect("the rule sets")
        .iter()
        .map(|rule_set| {
            let shapes = rule_set["interpretations"]
                .as_array()
                .expect("the interpretations")
                .iter()
                .filter_map(|interpretation| interpretation["id"].as_str())
                .find(|id| id.starts_with("pictures-of"));
            (
                rule_set["id"].as_str().expect("a name"),
                rule_set["verdict"].as_str().expect("a verdict"),
                shapes.expect("an interpretation of the shapes"),
            )
        })
        .collect();
    let (fitted, stretched) = (
        "pictures-of-several-shapes-fitted-into-the-screen",
        "pictures-of-several-shapes-stretched",
    );
    assert_eq!(
        verdicts,
        [
            ("wcag-2-2-sc-2-3-1", "fail", fitted),
            ("trace-2024", "fail", fitted),
            ("iso-9241-391-2016", "fail", stretched),
            ("itu-r-bt1702-3", "fail", stretched),
            ("ofcom-2017", "fail", stretched),
            ("nhk-jba-2020", "fail", stretched),
        ]
    );
}

#[test]
fn a_shape_that_changes_needs_the_shape_of_the_screen() {
    let video = fixture("vp8-picture-changes-shape-partway.webm");
    let check = |screen: &[&str]| {
        let mut arguments = vec!["--json".as_ref(), "-".as_ref(), video.as_os_str()];
        arguments.extend(screen.iter().map(AsRef::<std::ffi::OsStr>::as_ref));
        seizurecheck(arguments)
    };
    let output = check(&["--screen", "27in", "--distance", "600mm"]);
    assert_unfinished(&output);
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: {}: the shape of the picture changes within the video, and a diagonal does \
             not say which shape the screen has. State the width and height of the screen. There is no \
             verdict.\n",
            video.display()
        )
    );
    let near = &["--screen", "400x300mm", "--distance", "600mm"][..];
    let output = check(near);
    assert_unfinished(&output);
    let message = stderr(&output);
    assert!(
        message.contains("stripes can get too wide to count"),
        "{message}"
    );
    let far = &["--screen", "400x300mm", "--distance", "3m"][..];
    let page = &["--shown-at", "360x640px"][..];
    let (fitted, stretched) = (
        "pictures-of-several-shapes-fitted-into-the-screen",
        "pictures-of-several-shapes-stretched",
    );
    // WCAG has no pattern rule, so the near screen gives it a verdict.
    for (screen, size, for_wcag) in [
        (
            &[near, &["--rule-set", "wcag-2-2-sc-2-3-1"]].concat()[..],
            (96, 72),
            fitted,
        ),
        (far, (96, 72), fitted),
        (page, (96, 170), stretched),
    ] {
        let output = check(screen);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        let report = support::json(&output);
        assert_eq!(report["video"]["width"], size.0, "{screen:?}");
        assert_eq!(report["video"]["height"], size.1, "{screen:?}");
        let interpretations = &support::rule_set(&report, "wcag-2-2-sc-2-3-1")["interpretations"];
        assert!(
            interpretations
                .as_array()
                .expect("the interpretations")
                .iter()
                .any(|interpretation| interpretation["id"] == for_wcag),
            "{screen:?}"
        );
    }
}

#[test]
fn a_shape_whose_frames_do_not_fit_in_memory_gets_no_verdict() {
    let video = fixture("vp8-picture-changes-shape-partway.webm");
    // Frames of 96 by 1,999,968 and of 1,333,312 by 64 pixels.
    for shown_at in ["1x20833px", "20833x1px"] {
        let output = seizurecheck([
            "--memory".as_ref(),
            "4GB".as_ref(),
            "--rule-set".as_ref(),
            "wcag-2-2-sc-2-3-1".as_ref(),
            "--shown-at".as_ref(),
            shown_at.as_ref(),
            video.as_os_str(),
        ]);
        assert_unfinished(&output);
        let message = stderr(&output);
        assert!(message.contains("--memory allows 4.0 GB"), "{message}");
    }
    // Sides of 4,294,967,295 pixels, also where nothing says how much memory there is.
    for shown_at in ["1x4294967295px", "4294967295x1px"] {
        let output = seizurecheck(["--shown-at".as_ref(), shown_at.as_ref(), video.as_os_str()]);
        assert_unfinished(&output);
        let message = stderr(&output);
        assert!(
            message.contains("has more than 268,435,455 pixels"),
            "{message}"
        );
    }
}

/// Frames of the shape of the screen do not make these files readable, so the run must end and not
/// start again. The rule sets are read in two ways, and none of them gets a report.
#[test]
fn a_shape_that_changes_with_another_reason_to_refuse_the_file_gets_no_verdict() {
    let directory = scratch("a_shape_that_changes_with_another_reason_to_refuse_the_file");
    let report = directory.join("report.json");
    let output = seizurecheck([
        "--json".as_ref(),
        report.as_os_str(),
        "--no-html".as_ref(),
        fixture("mjpeg-pixel-shape-before-another-shape.mkv").as_os_str(),
    ]);
    assert_refused(&output);
    let message = stderr(&output);
    let reason = "states in its header that its pixels are not square";
    assert!(message.contains(reason), "{message}");
    assert!(!report.exists());
}

/// The height decides the colours of a video without tags, so this one changes its shape and its colours at the
/// same picture. Four pictures that go between black and grey come before one of stripes, which makes four scene
/// changes with the one at the change, more than NHK allows.
#[test]
fn a_shape_and_colours_that_change_together_get_a_verdict() {
    let name = "h264-untagged-picture-changes-shape-from-hd.h264";
    let output = seizurecheck(["--no-html".as_ref(), fixture(name).as_os_str()]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = String::from_utf8_lossy(&output.stdout);
    assert!(summary.contains("Fails 1 of 6 rule sets"), "{summary}");
    assert!(summary.contains("4+ scene changes a second"), "{summary}");
}

#[test]
fn a_flash_that_spans_a_change_of_the_picture_size_is_counted() {
    // Four frames of 64 by 48 and four of 96 by 72 pixels. Each part has three transitions, and only
    // the seven of both make more than three flashes in a second. The last file goes on with four
    // frames of 128 by 96 pixels.
    for (name, size, count, place) in [
        (
            "vp8-picture-grows-partway.webm",
            (96, 72),
            4,
            "0:00.00 and 0:00.30",
        ),
        (
            "vp8-picture-shrinks-partway.webm",
            (96, 72),
            4,
            "0:00.40 and 0:00.70",
        ),
        (
            "vp8-picture-grows-twice.webm",
            (128, 96),
            8,
            "0:00.00 and 0:00.70",
        ),
    ] {
        let output = seizurecheck([fixture(name).as_os_str(), "--json".as_ref(), "-".as_ref()]);
        assert_eq!(output.status.code(), Some(1), "{name}: {}", stderr(&output));
        let report = support::json(&output);
        assert_eq!(report["video"]["width"], size.0, "{name}");
        assert_eq!(report["video"]["height"], size.1, "{name}");
        let rule_sets = report["rule_sets"].as_array().expect("the rule sets");
        assert_eq!(rule_sets.len(), 6, "{name}");
        for rule_set in rule_sets {
            let id = &rule_set["id"];
            assert_eq!(rule_set["verdict"], "fail", "{name} {id}");
            let enlarged = rule_set["interpretations"]
                .as_array()
                .expect("the interpretations")
                .iter()
                .find(|interpretation| interpretation["id"] == "pictures-of-another-size-enlarged")
                .unwrap_or_else(|| panic!("{name} {id} does not name the enlarged pictures"));
            assert_eq!(
                enlarged["title"],
                format!(
                    "The picture size of the video changes. {count} frames were enlarged to the \
                     size of the largest picture the analysis read, {} by {} square pixels, by \
                     repeating whole columns and rows, between {place}. A player can show them \
                     smaller.",
                    size.0, size.1
                ),
                "{name} {id}"
            );
        }
    }
}

#[test]
fn a_larger_picture_after_a_time_range_does_not_count() {
    // The frames of 128 by 96 pixels start at 0.8 s.
    let video = fixture("vp8-picture-grows-twice.webm");
    for (to, size) in [("0.45", (96, 72)), ("0.75", (128, 96))] {
        let output = seizurecheck([
            "--rule-set".as_ref(),
            "wcag-2-2-sc-2-3-1".as_ref(),
            "--to".as_ref(),
            to.as_ref(),
            video.as_os_str(),
            "--json".as_ref(),
            "-".as_ref(),
        ]);
        let report = support::json(&output);
        assert_eq!(report["video"]["width"], size.0, "to {to}");
        assert_eq!(report["video"]["height"], size.1, "to {to}");
    }
}

#[test]
fn a_file_whose_container_states_a_crop_gets_no_verdict() {
    for name in [
        "container-crop-over-a-flashing-border.mkv",
        "container-crop-around-a-flash.mkv",
        "container-crop-around-a-flash.mp4",
    ] {
        let file = fixture(name);

        let output = seizurecheck([file.as_os_str()]);

        assert_refused(&output);
        assert_eq!(
            stderr(&output),
            format!(
                "seizurecheck: {}: the container asks a player to crop the picture, by 0 rows at the \
                 top, 0 at the bottom, 16 columns at the left and 16 at the right. Players differ \
                 on whether they crop it, so seizurecheck cannot tell which picture is shown. There \
                 is no verdict.\n",
                file.display()
            )
        );
    }
}

/// The container's display matrix turns the picture one way and a display orientation message
/// in the H.264 stream the other way.
#[test]
fn a_file_whose_pictures_ask_for_another_turn_than_its_container_gets_no_verdict() {
    let file = fixture("unproven-display-orientation-against-the-container.mp4");

    let output = seizurecheck([file.as_os_str()]);

    assert_refused(&output);
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: {}: seizurecheck does not read the layout of the video at frame 1, at or \
             shortly before the packet at byte 48: the file asks in two ways how to show the \
             picture: turned by 90 degrees clockwise, and turned by 90 degrees counter-clockwise. \
             The container's display matrix and the stream's pictures disagree, and players differ \
             on which they follow. There is no verdict.\n",
            file.display()
        )
    );
}

#[test]
fn a_file_that_asks_for_a_turn_by_45_degrees_gets_no_verdict() {
    let file = fixture("display-rotation-45.mp4");

    let output = seizurecheck([file.as_os_str()]);

    assert_refused(&output);
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: {}: the file asks a player to turn the picture by 45 degrees \
             counter-clockwise. seizurecheck turns a picture only by a multiple of 90 degrees, \
             which moves its pixels without changing them, so it cannot analyse the picture as \
             shown. There is no verdict.\n",
            file.display()
        )
    );
}

#[test]
fn a_file_that_asks_for_a_turn_by_89_6_degrees_gets_no_verdict() {
    // The `ffmpeg` program turns this picture by 90 degrees; a player that applies the whole
    // display matrix turns it by 89.6.
    let file = fixture("display-rotation-89.6.mp4");

    let output = seizurecheck([file.as_os_str()]);

    assert_refused(&output);
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: {}: the file asks a player to stretch or slant the picture, or to turn \
             it by a fraction of a degree off a quarter turn. seizurecheck turns a picture only by \
             a multiple of 90 degrees, which moves its pixels without changing them, so it cannot \
             analyse the picture as shown. There is no verdict.\n",
            file.display()
        )
    );
}

#[test]
fn the_same_flashing_border_without_a_crop_fails() {
    let output = seizurecheck([
        "--no-html".as_ref(),
        fixture("flashing-border.mkv").as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
}

#[test]
fn a_colour_without_a_reading_gets_no_verdict() {
    assert_refused(&seizurecheck([
        fixture("ffv1-unsupported-transfer.mkv").as_os_str()
    ]));
    assert_refused(&seizurecheck(
        [fixture("unsupported-monob.nut").as_os_str()],
    ));
}

#[test]
fn a_still_image_gets_no_verdict() {
    for still in ["still.png", "gif-one-frame.gif"] {
        let output = seizurecheck([fixture(still).as_os_str()]);

        assert_refused(&output);
        assert!(
            stderr(&output).contains("a still image gets no verdict"),
            "{still}: {}",
            stderr(&output)
        );
    }
}

/// A GIF of 112 bytes whose screen is 8000 by 8000 pixels. Each of its four frames draws one
/// pixel at the top left, black and white in turn, 100 ms each, so it decodes to four pictures
/// of 64 million pixels.
fn large_screen_gif(directory: &Path) -> PathBuf {
    let side = 8000_u16.to_le_bytes();
    let mut gif = b"GIF89a".to_vec();
    // The screen, a colour table of two colours, black and white.
    gif.extend([side[0], side[1], side[0], side[1], 0x80, 0, 0]);
    gif.extend([0, 0, 0, 255, 255, 255]);
    for pixel in [0, 1, 0, 1] {
        // A delay of 10 hundredths of a second.
        gif.extend([0x21, 0xF9, 4, 0, 10, 0, 0, 0]);
        // An image of 1 by 1 pixels at the top left.
        gif.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0]);
        // LZW with 3-bit codes: clear (4), the pixel, end (5), packed from the lowest bit.
        gif.extend([2, 2, 0x44 | (pixel << 3), 0x01, 0]);
    }
    gif.push(b';');
    assert_eq!(gif.len(), 112);
    let path = directory.join("screen-8000.gif");
    std::fs::write(&path, gif).expect("the GIF is written");
    path
}

#[test]
fn an_analysis_that_needs_more_memory_than_allowed_gets_no_verdict_before_it_starts() {
    let directory = scratch("an_analysis_that_needs_more_memory_than_allowed");
    let gif = large_screen_gif(&directory);
    let gif = gif.to_str().expect("a UTF-8 path");

    // 160 MB and 64,000,000 pixels at 1,115 bytes each under all six rule sets and 20 for their
    // flash maps, at 165 and 5 under WCAG alone.
    for (rule_sets, needed, enough) in [
        (None, "72.8 GB", "95GB"),
        (Some("wcag-2-2-sc-2-3-1"), "11.1 GB", "21GB"),
    ] {
        let mut arguments = vec!["--memory", "1GB"];
        arguments.extend(rule_sets.iter().flat_map(|id| ["--rule-set", id]));
        arguments.push(gif);
        let output = seizurecheck_as_given(arguments);

        assert_unfinished(&output);
        assert!(
            stderr(&output).contains(&format!(
                "screen-8000.gif: the analysis of pictures of 8000 by 8000 pixels needs about \
                 {needed} of memory under the selected rule sets, and --memory allows 1.0 GB. \
                 Allow more with --memory, such as --memory {enough}, or select fewer rule sets \
                 with --rule-set. There is no verdict."
            )),
            "{}",
            stderr(&output)
        );
    }
}

#[test]
fn the_stated_frame_rate_rounds_up_in_the_memory_estimate() {
    let directory = scratch("the_stated_frame_rate_rounds_up_in_the_memory_estimate");
    let path = directory.join("grey.apng");
    let picture = Picture::filled(32, 28, GREY);
    let run = |delay| {
        let mut video = support::Apng::create(&path, 32, 28, 4, 60);
        for _ in 0..4 {
            video.push_for(&picture, delay);
        }
        video.finish();
        seizurecheck([
            "--no-html",
            "--memory",
            "161MB",
            path.to_str().expect("a UTF-8 path"),
        ])
    };

    // At 60 frames per second the 896 pixels add 999,040 bytes to 160 MB.
    let fits = run((1, 60));
    assert_eq!(fits.status.code(), Some(0), "{}", stderr(&fits));

    // A delay of 41/2500 seconds gives just over 60 frames per second.
    // The estimate rounds up to 61, so the same pixels add 1,002,624 bytes.
    let refused = run((41, 2500));
    assert_unfinished(&refused);
    let reason = stderr(&refused);
    assert!(reason.contains("--memory allows 0.1 GB"), "{reason}");
}

/// The pictures from 0.6 s on need more than 500 MB. The decoder meets the first of them before it gives the
/// last small ones, so a range that ends there gets the whole report or none.
#[test]
fn a_range_that_ends_before_a_picture_too_large_for_the_memory_keeps_its_report() {
    let video = fixture("h264-grows-to-4096-by-2176.h264");
    let run = |memory, to, threads| {
        let output = seizurecheck_as_given([
            "--no-html".to_owned(),
            "--json=-".to_owned(),
            "--rule-set=trace-2024".to_owned(),
            format!("--memory={memory}"),
            format!("--to={to}"),
            format!("--threads={threads}"),
            video.display().to_string(),
        ]);
        if output.status.code() == Some(3) {
            assert_unfinished(&output);
            assert!(
                stderr(&output).contains("the analysis of pictures of 4096 by 2176 pixels needs"),
                "{}",
                stderr(&output)
            );
            return None;
        }
        assert!(output.status.success(), "{}", stderr(&output));
        Some(stdout(&output))
    };
    let mut refused = Vec::new();
    for threads in [1, 4] {
        for to in ["0.36", "0.44", "0.52"] {
            let whole = run("3GB", to, threads);
            assert!(whole.is_some(), "{to}");
            let limited = run("500MB", to, threads);
            if limited.is_none() {
                refused.push(to);
            } else {
                assert_eq!(limited, whole, "{to} on {threads} threads");
            }
        }
    }
    assert!(
        !refused.contains(&"0.36") && refused.contains(&"0.52"),
        "{refused:?}"
    );
}

/// The cover art of the fixture, with a header that says 8000 by 8000 pixels.
#[test]
fn cover_art_too_large_for_the_memory_gets_advice() {
    let directory = scratch("cover_art_too_large_for_the_memory_gets_advice");
    let mut bytes = fs::read(fixture("cover-art-larger-than-the-video.mp4")).expect("the fixture");
    let header = bytes
        .windows(4)
        .position(|name| name == b"IHDR")
        .expect("a PNG picture");
    let side = 8000_u32.to_be_bytes();
    // The checksum of the header, after the size and 5 other bytes.
    bytes[header + 17..header + 21].copy_from_slice(&[0x89, 0x93, 0x3A, 0xA3]);
    bytes[header + 4..header + 12].copy_from_slice(&[side, side].concat());
    let video = directory.join("video.mp4");
    fs::write(&video, bytes).expect("the video is written");

    let output = seizurecheck(["--no-html", "--memory=1GB", video.to_str().expect("UTF-8")]);

    assert_unfinished(&output);
    assert!(
        stderr(&output).contains(
            "video.mp4: a picture beside the video, such as cover art, has 8000 by 8000 pixels, which is \
             more than the memory allows to decode, and --memory allows 1.0 GB. Allow more with --memory, \
             such as --memory 2GB, or select fewer rule sets with --rule-set. There is no verdict."
        ),
        "{}",
        stderr(&output)
    );
}

#[test]
fn an_analysis_within_the_memory_allowed_gets_its_verdict() {
    let video = small_flash_video().to_str().expect("a UTF-8 path");

    // 230,400 pixels need about 0.5 GB under all six rule sets, and the largest size there is
    // allows that too.
    for memory in ["1GB", "18446744073709.551615MB"] {
        let output = seizurecheck(["--no-html", "--memory", memory, video]);

        assert_eq!(
            output.status.code(),
            Some(1),
            "{memory}: {}",
            stderr(&output)
        );
        assert_eq!(stderr(&output), "", "{memory}");
    }
}

#[test]
fn an_analysis_that_may_run_short_of_memory_warns_and_gets_its_verdict() {
    let video = small_flash_video().to_str().expect("a UTF-8 path");

    // 160 MB and 230,400 pixels at 1,115 bytes each, 416,896,000 bytes, fit in 450 MB; at the
    // 1,460 bytes of video that flashes over the whole frame, 496,384,000 bytes, they do not.
    let output = seizurecheck(["--no-html", "--memory", "450MB", video]);
    let without = seizurecheck(["--no-html", "--memory", "1GB", video]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: warning: {video}: the analysis of pictures of 640 by 360 pixels needs \
             about 0.5 GB of memory under the selected rule sets, about 0.5 GB if the video \
             flashes over much of the frame, and --memory allows 0.4 GB. The analysis starts; if \
             memory runs short, the system may end it with no verdict, no report and no message \
             from seizurecheck. To make that less likely, raise the memory limit and --memory \
             with it, such as --memory 1GB, or select fewer rule sets with --rule-set.\n"
        )
    );
    // The warning changes nothing in the verdicts.
    assert!(
        summary_verdicts(&stdout(&output))
            .iter()
            .any(|(_, verdict)| verdict == "fail"),
        "{}",
        stdout(&output)
    );
    assert_eq!(stdout(&output), stdout(&without));
}

#[test]
fn a_pair_of_close_frames_warns_of_the_memory_it_takes_once_it_is_read() {
    let directory = scratch("a_pair_of_close_frames_warns_of_the_memory_it_takes");
    let path = directory.join("video.apng");
    let grey = Picture::filled(640, 360, GREY);
    let pictures = alternating(
        &grey.clone().with_rectangle((260, 120, 120, 120), BLACK),
        &grey.with_rectangle((260, 120, 120, 120), WHITE),
        20,
    );
    // Each frame is shown for 1/20 s, only the tenth for `tenth` 1/2000 s.
    let run = |tenth: u16, memory: &str, rule_sets: &[&str]| {
        let mut video = support::Apng::create(&path, 640, 360, 20, 20);
        for (index, picture) in pictures.iter().enumerate() {
            video.push_for(picture, (if index == 9 { tenth } else { 100 }, 2_000));
        }
        video.finish();
        let mut args = vec!["--no-html", "--threads", "1", "--memory", memory];
        for rule_set in rule_sets {
            args.extend(["--rule-set", rule_set]);
        }
        args.push(path.to_str().expect("a UTF-8 path"));
        let output = seizurecheck_as_given(args);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        (stderr(&output), stdout(&output))
    };

    // 160 MB and 230,400 pixels at 1,460 bytes each, 496,384,000 bytes, fit in 520 MB. ISO 9241-391
    // merges flashes 1/65 s apart, which is between 30 and 31 of these ticks, and with such a pair of
    // frames the 1,725 bytes make 557,440,000.
    assert_eq!(run(31, "520MB", &[]).0, "");
    assert_eq!(
        run(30, "520MB", &[]).0,
        format!(
            "seizurecheck: warning: {}: two frames of the video are so close in time that ISO \
             9241-391:2016 needs a count of its own, which takes more memory. The analysis of pictures \
             of 640 by 360 pixels now needs about 0.6 GB if the video flashes over much of the \
             frame, and --memory allows 0.5 GB. The analysis goes on; if memory runs short, the \
             system may end it with no verdict, no report and no message from seizurecheck. To \
             make that less likely, raise the memory limit and --memory with it, such as --memory \
             1GB, or select fewer rule sets with --rule-set.\n",
            path.display()
        )
    );
    assert_eq!(run(30, "558MB", &[]).0, "");
    // A run that starts with a warning gives no second one.
    let warned = run(30, "450MB", &[]).0;
    assert_eq!(warned.matches("warning").count(), 1, "{warned}");
    // The warning changes nothing in the verdicts.
    assert_eq!(run(30, "520MB", &[]).1, run(30, "1GB", &[]).1);
    // The Trace proposal merges flashes within 15 ms, but it never reads the count of another rule set.
    let others = [
        "itu-r-bt1702-3",
        "ofcom-2017",
        "wcag-2-2-sc-2-3-1",
        "nhk-jba-2020",
        "trace-2024",
    ];
    assert_eq!(run(20, "520MB", &others).0, "");
}

/// The run starts again in frames of the shape of the page, which are as large as those it started with.
#[test]
fn a_shape_that_changes_at_the_same_frame_size_brings_one_memory_warning() {
    let video = scratch("a_shape_that_changes_at_the_same_frame_size").join("video.h264");
    // Pictures of 96 by 72 and 64 by 48 pixels, then of 64 by 32 and 16 by 8.
    let parts = ["h264-columns-shrink-partway.h264", "size-changes.h264"]
        .map(|name| std::fs::read(fixture(name)).expect("read the H.264 stream"));
    std::fs::write(&video, parts.concat()).expect("written");
    let output = seizurecheck_as_given([
        "--no-html".as_ref(),
        "--memory".as_ref(),
        "169MB".as_ref(),
        "--shown-at".as_ref(),
        "640x480px".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        video.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = support::json(&output);
    assert_eq!(report["video"]["width"], 96);
    assert_eq!(report["video"]["height"], 72);
    assert!(
        support::interpretation_ids(support::rule_set(&report, "ofcom-2017"))
            .contains(&"pictures-of-several-shapes-stretched".to_owned())
    );
    let warned = stderr(&output);
    assert_eq!(warned.matches("warning").count(), 1, "{warned}");
}

#[test]
fn a_stated_screen_warns_of_the_memory_its_other_fields_need() {
    let video = small_flash_video().to_str().expect("a UTF-8 path");
    let run = |memory: &str, distance: Option<&str>| {
        let mut args = vec!["--no-html", "--memory", memory];
        if let Some(distance) = distance {
            args.extend(["--screen", "509x286mm", "--distance", distance]);
        }
        args.push(video);
        let output = seizurecheck(args);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        stderr(&output)
    };

    // 230,400 pixels under all six rule sets need up to 496,384,000 bytes by default. On a stated
    // screen the one more field of WCAG and the two of the Trace proposal make it 643,840,000.
    assert_eq!(run("600MB", None), "");
    let warning = run("600MB", Some("711mm"));
    assert!(
        warning.contains(
            "needs about 0.5 GB of memory under the selected rule sets, about 0.7 GB if the video \
             flashes over much of the frame, and --memory allows 0.6 GB. The analysis starts;"
        ),
        "{warning}"
    );

    // From a range of distances, three more of WCAG and five of the Trace proposal: 894,976,000.
    assert_eq!(run("700MB", Some("711mm")), "");
    let warning = run("700MB", Some("500mm..711mm"));
    assert!(
        warning.contains(
            "needs about 0.6 GB of memory under the selected rule sets, about 0.9 GB if the video \
             flashes over much of the frame, and --memory allows 0.7 GB. The analysis starts;"
        ),
        "{warning}"
    );
}

#[test]
fn a_raw_dv_file_has_the_memory_estimate_of_the_same_pictures_in_avi() {
    // The pictures are analysed with square pixels, 768 by 576 for PAL DV and 720 by 540 for NTSC
    // DV. Under all six rule sets, 160 MB and 442,368 pixels at 1,115 bytes each make 653,240,320
    // bytes and at 1,460 bytes 805,857,280; 388,800 pixels make 593,512,000 and 727,648,000
    // bytes. Both DV systems stay at or under 60 frames per second, which adds nothing. A raw DV
    // file whose estimate counted FFmpeg's 60,000 frames per second would need about 100 GB. Each
    // file holds one picture, so an analysis that starts ends with the message for a still image.
    let cases = [
        ("dv25-pal.dv", "768 by 576", "0.7 GB", "0.9 GB"),
        ("dv25-pal.avi", "768 by 576", "0.7 GB", "0.9 GB"),
        ("dv25-ntsc.dv", "720 by 540", "0.6 GB", "0.8 GB"),
    ];
    for (name, size, needed, at_most) in cases {
        let video = fixture(name);
        let output = seizurecheck([
            "--no-html".as_ref(),
            "--memory".as_ref(),
            "660MB".as_ref(),
            video.as_os_str(),
        ]);

        assert!(
            stderr(&output).contains(&format!(
                "{}: the analysis of pictures of {size} pixels needs about {needed} of memory \
                 under the selected rule sets, about {at_most} if the video flashes over much of \
                 the frame, and --memory allows 0.6 GB. The analysis starts;",
                video.display()
            )),
            "{name}: {}",
            stderr(&output)
        );
        assert!(
            stderr(&output)
                .contains("the file holds one picture, and a still image gets no verdict"),
            "{name}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn the_memory_allowed_is_a_size_with_its_unit() {
    let video = small_flash_video().to_str().expect("a UTF-8 path");

    // 1 MB is taken, and is too little for the video.
    let output = seizurecheck_as_given(["--memory", "1MB", video]);
    assert_unfinished(&output);
    assert!(
        stderr(&output).contains("and --memory allows 0.0 GB."),
        "{}",
        stderr(&output)
    );

    for (memory, reason) in [
        (
            "4",
            "4 has no unit; write one of MB or GB right after the number, such as 4GB",
        ),
        (
            "4GiB",
            "GiB is not a unit seizurecheck reads here; write one of MB or GB, such as 4GB",
        ),
        ("0GB", "0GB: a size of memory must be above 0, such as 4GB"),
        (
            "18446744073709.551616MB",
            "18446744073709.551616MB is larger than 18446744073GB, the largest size",
        ),
    ] {
        let output = seizurecheck_as_given(["--memory", memory, video]);

        assert_eq!(output.status.code(), Some(3), "{memory}");
        assert_eq!(stdout(&output), "", "{memory}");
        assert!(
            stderr(&output).contains(reason),
            "{memory}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn an_animated_png_longer_than_ffmpeg_probes_before_its_first_frame_gets_the_verdict_of_its_frames()
{
    // Played for ever, the three frames of `apng-rgba-8.apng`, 100 ms each, fail every rule set.
    // Read as still pictures, the first file got no verdict and the second passed.
    for name in [
        "apng-with-a-text-chunk-longer-than-ffmpeg-probes.apng",
        "apng-with-a-text-chunk-longer-than-ffmpeg-probes-written-twice.apng",
    ] {
        let output = seizurecheck(["--no-html".as_ref(), fixture(name).as_os_str()]);

        assert_eq!(output.status.code(), Some(1), "{name}: {}", stderr(&output));
        let report = stdout(&output);
        let verdicts: Vec<String> = summary_verdicts(&report)
            .into_iter()
            .map(|(_, verdict)| verdict)
            .collect();
        assert_eq!(verdicts, ["fail"; 6], "{name}: {report}");
    }
}

#[test]
fn a_report_that_cannot_be_written_takes_the_verdict_away() {
    let directory = scratch("a_report_that_cannot_be_written_takes_the_verdict_away");
    let video = flashing_video();
    let unwritable = directory.join("no-such-directory").join("report.json");

    for option in ["--json", "--html"] {
        let output = seizurecheck([option.as_ref(), unwritable.as_os_str(), video.as_os_str()]);

        assert_unfinished(&output);
        assert!(!unwritable.exists());
    }
}

#[test]
fn a_report_is_never_written_over_the_file_to_check() {
    let directory = scratch("a_report_is_never_written_over_the_file_to_check");
    let video = write_flashing_video(&directory);
    let before = std::fs::read(&video).expect("the video exists");

    for option in ["--json", "--html"] {
        let output = seizurecheck([option.as_ref(), video.as_os_str(), video.as_os_str()]);

        assert_unfinished(&output);
        assert_eq!(std::fs::read(&video).expect("the video exists"), before);
    }
}

#[test]
fn both_reports_into_one_file_or_html_to_standard_output_are_refused() {
    let directory = scratch("both_reports_into_one_file_or_html_to_standard_output_are_refused");
    let video = flashing_video();
    let report = directory.join("report");

    std::fs::create_dir(directory.join("sub")).expect("the directory is created");
    let spelled_otherwise = directory.join("sub").join("..").join("report");
    let html_to_standard_output =
        seizurecheck(["--html".as_ref(), "-".as_ref(), video.as_os_str()]);

    for html in [&report, &spelled_otherwise] {
        let one_file = seizurecheck([
            "--json".as_ref(),
            report.as_os_str(),
            "--html".as_ref(),
            html.as_os_str(),
            video.as_os_str(),
        ]);
        assert_unfinished(&one_file);
        assert!(
            stderr(&one_file).contains("written to one file"),
            "{}",
            stderr(&one_file)
        );
        assert!(!report.exists());
    }
    assert_eq!(html_to_standard_output.status.code(), Some(3));
    assert_eq!(stdout(&html_to_standard_output), "");
    assert!(
        stderr(&html_to_standard_output).contains("--html"),
        "{}",
        stderr(&html_to_standard_output)
    );
}

/// `head` and a pager that is quit stop reading early. The check is finished by then, so the run
/// says nothing, keeps the reports and gives the code of the verdict:
/// `docs/adr/0520-a-reader-that-stops-early-changes-nothing-about-the-run.md`.
#[test]
fn a_reader_that_stops_early_leaves_the_exit_code_and_the_reports() {
    let directory = scratch("a_reader_that_stops_early_leaves_the_exit_code_and_the_reports");

    for (video, code) in [(still_video(), 0), (flashing_video(), 1)] {
        let json = directory.join(format!("{code}.json"));
        let html = directory.join(format!("{code}.html"));
        let summary = seizurecheck_without_a_reader(
            &directory,
            [
                "--threads=1".as_ref(),
                "--json".as_ref(),
                json.as_os_str(),
                "--html".as_ref(),
                html.as_os_str(),
                video.as_os_str(),
            ],
        );
        let json_to_standard_output = seizurecheck_without_a_reader(
            &directory,
            [
                "--threads=1".as_ref(),
                "--json=-".as_ref(),
                video.as_os_str(),
            ],
        );

        let report_unasked =
            seizurecheck_without_a_reader(&directory, ["--threads=1".as_ref(), video.as_os_str()]);
        let mut unasked = video.file_name().expect("a name").to_os_string();
        unasked.push(".seizurecheck.html");

        for output in [&summary, &json_to_standard_output, &report_unasked] {
            assert_eq!(stderr(output), "");
            assert_eq!(output.status.code(), Some(code));
        }
        assert!(json.is_file());
        assert!(html.is_file());
        assert!(directory.join(unasked).is_file());
    }
}

#[test]
fn a_reader_that_stops_early_leaves_the_exit_code_of_help_and_version() {
    let directory = scratch("a_reader_that_stops_early_leaves_the_exit_code_of_help_and_version");

    for option in ["--help", "--version"] {
        let output = seizurecheck_without_a_reader(&directory, [option]);

        assert_eq!(stderr(&output), "", "{option}");
        assert_eq!(output.status.code(), Some(0), "{option}");
    }
}

/// Every other failure to write still takes the verdict away: `/dev/full` answers each write as a
/// full disk does.
#[cfg(target_os = "linux")]
#[test]
fn standard_output_on_a_full_disk_takes_the_verdict_and_the_reports_away() {
    let directory =
        scratch("standard_output_on_a_full_disk_takes_the_verdict_and_the_reports_away");
    let json = directory.join("report.json");
    let full = std::fs::File::create("/dev/full").expect("/dev/full opens");

    let output = support::seizurecheck_to(
        full,
        &directory,
        [
            "--threads=1".as_ref(),
            "--json".as_ref(),
            json.as_os_str(),
            still_video().as_os_str(),
        ],
    );

    assert_unfinished(&output);
    assert!(
        stderr(&output).contains("cannot write to standard output"),
        "{}",
        stderr(&output)
    );
    assert!(!json.exists());
}

/// A disk that fills up while the report goes to standard output leaves its start there. The code
/// says that it is no report. `ulimit -f 1` lets a file grow to one block.
#[cfg(target_os = "linux")]
#[test]
fn a_report_cut_short_on_standard_output_comes_with_code_3() {
    let directory = scratch("a_report_cut_short_on_standard_output_comes_with_code_3");
    let standard_output = directory.join("report.json");

    let output = std::process::Command::new("sh")
        .args([
            "-c",
            "trap '' XFSZ; ulimit -f 1; exec \"$0\" \"$@\" > \"$OUT\"",
        ])
        .arg(env!("CARGO_BIN_EXE_seizurecheck"))
        .args(["--threads=1", "--no-html", "--json=-"])
        .arg(still_video())
        .env("OUT", &standard_output)
        .current_dir(&directory)
        .output()
        .expect("sh starts");

    assert_unfinished(&output);
    assert!(
        stderr(&output).contains("cannot write to standard output"),
        "{}",
        stderr(&output)
    );
    let written = std::fs::read_to_string(&standard_output).expect("the file is there");
    assert!(written.starts_with('{'), "{written}");
    assert!(serde_json::from_str::<serde_json::Value>(&written).is_err());
}

/// The names in `directory` that a run writes before it moves a report into place.
fn partial_files(directory: &Path) -> Vec<String> {
    std::fs::read_dir(directory)
        .expect("the directory is readable")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.ends_with(".seizurecheck-partial"))
        .collect()
}

#[test]
fn a_report_already_in_place_is_removed_when_a_later_one_fails() {
    let directory = scratch("a_report_already_in_place_is_removed_when_a_later_one_fails");
    let video = flashing_video();
    let json = directory.join("report.json");
    // A directory at the HTML path: writing beside it works, moving the report onto it fails,
    // after the JSON report was moved into place.
    let html = directory.join("report.html");
    std::fs::create_dir(&html).expect("the directory is created");

    let output = seizurecheck([
        "--json".as_ref(),
        json.as_os_str(),
        "--html".as_ref(),
        html.as_os_str(),
        video.as_os_str(),
    ]);

    assert_unfinished(&output);
    assert!(
        stderr(&output).contains("report.html"),
        "{}",
        stderr(&output)
    );
    assert!(
        !stderr(&output).contains(".seizurecheck-partial"),
        "{}",
        stderr(&output)
    );
    assert!(!json.exists());
    assert!(html.is_dir());
    assert_eq!(partial_files(&directory), Vec::<String>::new());
}

/// A link beside the report, at the name `.<report name>.seizurecheck-partial`, to a file the user
/// can write. The run must write neither through it nor over it.
#[cfg(unix)]
#[test]
fn a_report_is_written_to_a_new_file_and_never_through_a_link() {
    let directory = scratch("a_report_is_written_to_a_new_file_and_never_through_a_link");
    let video = flashing_video();
    let report = directory.join("report.json");
    let other = directory.join("other.txt");
    std::fs::write(&other, "kept\n").expect("the other file is written");
    let link = directory.join(".report.json.seizurecheck-partial");
    std::os::unix::fs::symlink(&other, &link).expect("the link is made");

    let output = seizurecheck([
        "--no-html".as_ref(),
        "--json".as_ref(),
        report.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        std::fs::read_to_string(&other).expect("the other file is readable"),
        "kept\n"
    );
    assert_eq!(
        std::fs::read_link(&link).expect("the link is in place"),
        other
    );
    let placed = std::fs::symlink_metadata(&report).expect("the report is in place");
    assert!(placed.is_file(), "{placed:?}");
    assert_eq!(
        support::json_file(&report)["input"]["name"],
        "flashing.apng"
    );
    assert_eq!(
        partial_files(&directory),
        vec![".report.json.seizurecheck-partial".to_owned()]
    );
}

/// The report gets the permissions any new file gets under the user's umask: 0666 less the mask,
/// in a directory without a default ACL.
#[cfg(unix)]
#[test]
fn a_report_gets_the_permissions_of_any_new_file() {
    use std::os::unix::fs::PermissionsExt as _;

    let directory = scratch("a_report_gets_the_permissions_of_any_new_file");
    let video = flashing_video();

    for (umask, mode) in [("077", 0o600), ("002", 0o664)] {
        let report = directory.join(format!("report-{umask}.json"));
        let automatic = directory.join("flashing.apng.seizurecheck.html");
        let _ = std::fs::remove_file(&automatic);
        let output = std::process::Command::new("sh")
            .current_dir(&directory)
            .args(["-c", "umask \"$1\" && shift && exec \"$@\"", "sh", umask])
            .arg(env!("CARGO_BIN_EXE_seizurecheck"))
            .args(["--threads", "1"])
            .args(["--json".as_ref(), report.as_os_str(), video.as_os_str()])
            .output()
            .expect("the shell starts");

        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        // The JSON report asked for, and the HTML report written without being asked.
        for written in [&report, &automatic] {
            let permissions = std::fs::metadata(written)
                .expect("the report is in place")
                .permissions();
            assert_eq!(permissions.mode() & 0o777, mode, "umask {umask}");
        }
    }
}

/// A link at the HTML report's path that points at the JSON report's path, where no file is yet,
/// is two entries, not one file: the rename replaces the link, and both reports are written.
#[cfg(unix)]
#[test]
fn a_link_at_a_report_path_is_replaced_by_the_report() {
    let directory = scratch("a_link_at_a_report_path_is_replaced_by_the_report");
    let video = flashing_video();
    let json = directory.join("report.json");
    let html = directory.join("report.html");
    std::os::unix::fs::symlink(&json, &html).expect("the link is made");

    let output = seizurecheck([
        "--json".as_ref(),
        json.as_os_str(),
        "--html".as_ref(),
        html.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(
        std::fs::symlink_metadata(&html)
            .expect("the HTML report")
            .is_file()
    );
    let page = std::fs::read_to_string(&html).expect("the HTML report is read");
    assert!(page.starts_with("<!DOCTYPE html>"), "{page}");
    assert!(page.trim_end().ends_with("</html>"), "{page}");
    assert!(page.contains("flashing.apng"), "{page}");
    assert_eq!(support::json_file(&json)["input"]["name"], "flashing.apng");
    assert_eq!(partial_files(&directory), Vec::<String>::new());
}

/// A report whose name is as long as most file systems allow, 255 bytes, is written. Unix only:
/// Windows limits the whole path to 260 characters unless long paths are on.
#[cfg(unix)]
#[test]
fn a_report_with_the_longest_name_is_written() {
    let directory = scratch("a_report_with_the_longest_name_is_written");
    let video = flashing_video();
    let report = directory.join(format!("{}.json", "r".repeat(250)));

    let output = seizurecheck([
        "--no-html".as_ref(),
        "--json".as_ref(),
        report.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        support::json_file(&report)["input"]["name"],
        "flashing.apng"
    );
    assert_eq!(partial_files(&directory), Vec::<String>::new());
}

/// A report path longer than 260 UTF-16 code units is written on Windows. `tempfile`'s `persist`
/// passes the paths it is given to `MoveFileExW` as they are, so the command gives it the
/// `\\?\` verbatim form that `std::fs::rename` gave the path before the side file was created
/// with `tempfile`.
#[cfg(windows)]
#[test]
fn a_report_beyond_the_windows_path_limit_is_written() {
    use std::os::windows::ffi::OsStrExt as _;

    let directory = scratch("a_report_beyond_the_windows_path_limit_is_written");
    let video = flashing_video();
    let mut directory = directory;
    while directory
        .join("report.json")
        .as_os_str()
        .encode_wide()
        .count()
        <= 260
    {
        directory.push("n".repeat(40));
    }
    std::fs::create_dir_all(&directory).expect("the directory is created");
    let report = directory.join("report.json");
    assert!(
        report.as_os_str().encode_wide().count() > 260,
        "{}",
        report.display()
    );

    let output = seizurecheck([
        "--no-html".as_ref(),
        "--json".as_ref(),
        report.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        support::json_file(&report)["input"]["name"],
        "flashing.apng"
    );
    assert_eq!(partial_files(&directory), Vec::<String>::new());
}

#[test]
fn same_length_flv_damage_leaves_no_json_report() {
    let directory = scratch("same_length_flv_damage_leaves_no_json_report");
    for name in [
        "damaged-flvmux-same-length-final-tag.flv",
        "damaged-ffmpeg-same-length-final-tag.flv",
    ] {
        let json = directory.join(format!("{name}.json"));
        assert!(!json.exists());
        let output = seizurecheck([
            "--rule-set".as_ref(),
            "wcag-2-2-sc-2-3-1".as_ref(),
            "--json".as_ref(),
            json.as_os_str(),
            fixture(name).as_os_str(),
        ]);
        assert_refused(&output);
        assert!(
            stderr(&output).contains("the FLV tag at byte"),
            "{}",
            stderr(&output)
        );
        assert!(!json.exists());
    }
}

#[test]
fn trace_focus_is_the_same_rectangle_in_json_and_the_first_frame_still() {
    let directory = scratch("trace_focus_is_the_same_rectangle_in_json_and_the_first_frame_still");
    let video = directory.join("focus.apng");
    let dark = Picture::filled(192, 108, BLACK);
    let bright = dark
        .clone()
        .with_rectangle((10, 10, 21, 21), WHITE)
        .with_rectangle((130, 60, 22, 22), WHITE);
    let frames: Vec<_> = (0..12)
        .map(|frame| {
            if frame >= 8 || (2..8).contains(&frame) && frame % 2 == 0 {
                &bright
            } else {
                &dark
            }
        })
        .collect();
    write_apng(&video, 30, frames.into_iter());
    let json = directory.join("report.json");
    let html = directory.join("report.html");
    let output = seizurecheck([
        "--rule-set".as_ref(),
        "trace-2024".as_ref(),
        "--json".as_ref(),
        json.as_os_str(),
        "--html".as_ref(),
        html.as_os_str(),
        video.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(json).unwrap()).unwrap();
    let failure = &report["rule_sets"][0]["failures"][0];
    assert_eq!(
        failure["focus"],
        serde_json::json!({"x":110,"y":40,"width":42,"height":42})
    );
    assert_eq!(failure["area"]["region"]["type"], "whole_frame");
    assert_eq!(failure["area"]["pixels"], 925);
    let html = std::fs::read_to_string(html).unwrap();
    assert!(
        html.contains(
            "<rect class=\"outline-outer\" x=\"110\" y=\"40\" width=\"42\" height=\"42\""
        )
    );
    assert!(html.contains("display focus outlined"));
}

#[test]
fn fcc_without_primaries_gets_no_verdict() {
    let output = seizurecheck([fixture("ffv1-fcc-no-primaries.mkv").as_os_str()]);
    assert_refused(&output);
    assert!(stderr(&output).contains("the FCC matrix does not identify the colour primaries. Export the video with its actual primaries stated"));
}

/// Checks `name` against WCAG 2.3.1 and asserts the flash between its fields, returning the
/// report.
fn assert_interlaced_file_fails_a_flash_between_its_fields(
    name: &str,
    origin: &str,
) -> serde_json::Value {
    let output = seizurecheck([
        fixture(name).as_os_str(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{name}: {}", stderr(&output));
    let report = support::json(&output);
    assert_eq!(
        report["presentation"]["model"], "spatial_bob_repeat",
        "{name}"
    );
    assert_eq!(report["presentation"]["source_pictures"], 25, "{name}");
    assert_eq!(report["presentation"]["samples"], 50, "{name}");
    assert_eq!(report["presentation"]["interval_origin"], origin, "{name}");
    assert_eq!(
        report["presentation"].get("stopped"),
        Some(&serde_json::Value::Null),
        "{name}"
    );
    let wcag = support::rule_set(&report, "wcag-2-2-sc-2-3-1");
    assert_eq!(wcag["verdict"], "fail", "{name}");
    let found_in: Vec<&serde_json::Value> = wcag["failures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|failure| &failure["found_in"])
        .collect();
    assert_eq!(found_in, [&serde_json::json!("fields")], "{name}");
    let other_order = match name {
        "prores-field-patch-tff.mov" => Some(BOTTOM_FIRST),
        "prores-field-patch-bff.mov" => Some(TOP_FIRST),
        _ => None,
    };
    assert_names_the_other_field_order(&report, other_order, name);
    report
}

/// Checks that a report of measured fields names the moving flashes and, where the container
/// states the other field order, `other`, and no more kinds as not checked.
fn assert_names_the_other_field_order(report: &serde_json::Value, other: Option<&str>, name: &str) {
    let mut expected = vec!["moving-flashes"];
    if let Some(words) = other {
        expected.push("other-field-order");
        let text = support::not_covered_text(report, "other-field-order");
        assert_eq!(text, words, "{name}");
    }
    assert_eq!(support::not_checked(report), expected, "{name}");
}

/// The run of the command on `file` with `threads` threads, the JSON report on standard output and
/// the HTML report in `html`.
fn on_threads(file: &Path, threads: &str, html: &Path) -> std::process::Output {
    seizurecheck_as_given([
        file.as_os_str(),
        "--threads".as_ref(),
        threads.as_ref(),
        "--html".as_ref(),
        html.as_os_str(),
        "--json".as_ref(),
        "-".as_ref(),
    ])
}

#[test]
fn prores_has_the_same_report_on_one_decoder_thread_and_on_several() {
    let html = scratch("prores_threads").join("report.html");
    let html_report = || std::fs::read(&html).expect("read the HTML report");
    for name in ["prores-bursts-at-100.mov", "prores-field-patch-tff.mov"] {
        let one = on_threads(&fixture(name), "1", &html);
        assert_eq!(one.status.code(), Some(1), "{name}: {}", stderr(&one));
        let html_on_one = html_report();
        let several = on_threads(&fixture(name), "8", &html);
        assert_eq!(
            several.status.code(),
            Some(1),
            "{name}: {}",
            stderr(&several)
        );
        assert_eq!(stdout(&several), stdout(&one), "{name}");
        assert!(html_report() == html_on_one, "{name}: the HTML reports");
    }
}

#[test]
fn damaged_prores_is_refused_alike_on_one_decoder_thread_and_on_several() {
    // Picture 200 of 349 starts at this byte with the size of its frame.
    const PICTURE_200: usize = 42_224;
    const RUNS: usize = 5;
    let video = std::fs::read(fixture("prores-bursts-at-100.mov")).expect("read the video");
    assert_eq!(video[PICTURE_200 + 4..PICTURE_200 + 8], *b"icpf");
    let folder = scratch("damaged_prores");
    let (clip, html) = (folder.join("damaged.mov"), folder.join("report.html"));
    for (offset, byte, message) in [
        // The decoder refuses the picture.
        (4, 0x00, "invalid frame header"),
        // The decoder gives the picture and only logs the damage of one slice.
        (170, 0xff, "invalid plane data size"),
    ] {
        let mut damaged = video.clone();
        damaged[PICTURE_200 + offset] = byte;
        std::fs::write(&clip, damaged).expect("write the damaged video");
        let one = on_threads(&clip, "1", &html);
        assert_refused(&one);
        assert!(stderr(&one).contains("at frame 200"), "{}", stderr(&one));
        assert!(stderr(&one).contains(message), "{}", stderr(&one));
        for _ in 0..RUNS {
            let several = on_threads(&clip, "8", &html);
            assert_refused(&several);
            assert_eq!(stderr(&several), stderr(&one));
        }
    }
}

const BOTTOM_FIRST: &str = "flashes when a player shows the bottom field first as the container \
    states (the fields were measured top field first)";
const TOP_FIRST: &str = "flashes when a player shows the top field first as the container \
    states (the fields were measured bottom field first)";

/// A copy of a fixture with the bytes right after each marker replaced.
fn with_bytes_after(name: &str, changes: &[(&[u8], &[u8])], copy: &Path) -> PathBuf {
    let mut bytes = std::fs::read(fixture(name)).unwrap();
    for (marker, value) in changes {
        let at = bytes
            .windows(marker.len())
            .position(|window| window == *marker)
            .unwrap_or_else(|| panic!("{name} holds {marker:?}"))
            + marker.len();
        bytes[at..at + value.len()].copy_from_slice(value);
    }
    std::fs::write(copy, bytes).unwrap();
    copy.to_owned()
}

/// The video line map of an MXF descriptor: tag 320D, length 16, two entries of 4 bytes.
const LINE_MAP: &[u8] = b"\x32\x0d\x00\x10\x00\x00\x00\x02\x00\x00\x00\x04";
/// The lines where the two fields of a 1080-line picture start, as FFmpeg's MXF writer states them.
const LINES_21_AND_584: &[u8] = b"\x00\x00\x00\x15\x00\x00\x02\x48";
/// The field dominance of an MXF descriptor: tag 3212, length 1.
const DOMINANCE: &[u8] = b"\x32\x12\x00\x01";

/// Checks what the summary and the reports of a file say of its field order: the one measured, and the other
/// one that the container states.
fn assert_reported_field_order(directory: &Path, path: &Path, measured: &str, other: Option<&str>) {
    let json = directory.join("report.json");
    let html = directory.join("report.html");
    let output = seizurecheck([
        path.as_os_str(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--json".as_ref(),
        json.as_os_str(),
        "--html".as_ref(),
        html.as_os_str(),
    ]);
    let name = path.display();
    assert_eq!(output.status.code(), Some(1), "{name}: {}", stderr(&output));
    let report = support::json_file(&json);
    assert_eq!(
        report["presentation"]["source_field_order"], measured,
        "{name}"
    );
    assert_names_the_other_field_order(&report, other, &name.to_string());
    let summary = stdout(&output)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let page = std::fs::read_to_string(&html).unwrap();
    for limit in [BOTTOM_FIRST, TOP_FIRST] {
        let named = other == Some(limit);
        assert_eq!(summary.contains(limit), named, "{name}: {summary}");
        assert_eq!(page.contains(limit), named, "{name}");
    }
}

#[test]
fn the_reports_name_the_other_field_order_only_when_the_container_disagrees() {
    let directory = scratch("container_field_order");
    // The MOV `fiel` atom: 2 fields, then 1 for TT, 6 for BB, 9 for TB and 14 for BT. In MXF,
    // FFmpeg 9.0.2 reads an order only from a descriptor whose video line map is not zero: lines
    // 21 and 584 put the top field first in the file, and a field dominance of 1 shows it first
    // (TT) while 2 shows it last (TB). FFmpeg's ProRes and MPEG-2 decoders flag each picture.
    let cases = [
        // FFmpeg wrote 9, bottom shown first, for pictures flagged top field first.
        (
            fixture("prores-field-patch-tff.mov"),
            "top_field_first",
            Some(BOTTOM_FIRST),
        ),
        // FFmpeg wrote 14, top shown first, for pictures flagged bottom field first.
        (
            fixture("prores-field-patch-bff.mov"),
            "bottom_field_first",
            Some(TOP_FIRST),
        ),
        (
            with_bytes_after(
                "prores-field-patch-tff.mov",
                &[(b"fiel\x02", &[1])],
                &directory.join("tt.mov"),
            ),
            "top_field_first",
            None,
        ),
        (
            with_bytes_after(
                "prores-field-patch-bff.mov",
                &[(b"fiel\x02", &[6])],
                &directory.join("bb.mov"),
            ),
            "bottom_field_first",
            None,
        ),
        // FFmpeg's MXF writer gives no line map for a picture 64 rows high, so this file states no
        // order.
        (
            fixture("mpeg2-field-patch-tff.mxf"),
            "top_field_first",
            None,
        ),
        (
            with_bytes_after(
                "mpeg2-field-patch-tff.mxf",
                &[(LINE_MAP, LINES_21_AND_584), (DOMINANCE, &[1])],
                &directory.join("tt.mxf"),
            ),
            "top_field_first",
            None,
        ),
        (
            with_bytes_after(
                "mpeg2-field-patch-tff.mxf",
                &[(LINE_MAP, LINES_21_AND_584), (DOMINANCE, &[2])],
                &directory.join("tb.mxf"),
            ),
            "top_field_first",
            Some(BOTTOM_FIRST),
        ),
    ];
    for (path, measured, other) in cases {
        assert_reported_field_order(&directory, &path, measured, other);
    }
}

/// The numbers of the `fiel` atom are those of the test before.
#[test]
fn the_reports_name_the_other_field_order_of_fields_in_coded_order() {
    let directory = scratch("container_field_order_of_fields_in_coded_order");
    let cases = [
        // Motion JPEG whose track states that the bottom field comes first, and that the top field is coded
        // first and shown second.
        (
            with_bytes_after(
                "mjpeg-field-patch-tff.mov",
                &[(b"fiel\x02", &[6])],
                &directory.join("mjpeg-bb.mov"),
            ),
            "bottom_field_first",
            None,
        ),
        (
            with_bytes_after(
                "mjpeg-field-patch-tff.mov",
                &[(b"fiel\x02", &[9])],
                &directory.join("mjpeg-tb.mov"),
            ),
            "top_field_first",
            Some(BOTTOM_FIRST),
        ),
        // The rows of uncompressed Avid video do not follow the track.
        (fixture("avui-field-patch-tff.mov"), "top_field_first", None),
        (
            with_bytes_after(
                "avui-field-patch-tff.mov",
                &[(b"fiel\x02", &[6])],
                &directory.join("avui-bb.mov"),
            ),
            "top_field_first",
            Some(BOTTOM_FIRST),
        ),
        (
            with_bytes_after(
                "avui-field-patch-tff.mov",
                &[(b"fiel\x02", &[9])],
                &directory.join("avui-tb.mov"),
            ),
            "top_field_first",
            Some(BOTTOM_FIRST),
        ),
    ];
    for (path, measured, other) in cases {
        assert_reported_field_order(&directory, &path, measured, other);
    }
}

#[test]
fn an_interlaced_ffv1_tff_avi_fails_a_flash_between_its_fields_without_an_option() {
    assert_interlaced_file_fails_a_flash_between_its_fields(
        "ffv1-field-patch-tff.avi",
        "avi_stream_header",
    );
}

#[test]
fn an_interlaced_ffv1_bff_avi_fails_a_flash_between_its_fields_without_an_option() {
    assert_interlaced_file_fails_a_flash_between_its_fields(
        "ffv1-field-patch-bff.avi",
        "avi_stream_header",
    );
}

/// The field coded first is lit and the other dark. FFmpeg puts the first one into the bottom rows of an
/// AVI file with the codec tag `MJPG`. The MOV files hold JPEG pictures, format B, and one picture for both
/// fields. `docs/adr/0623-the-fields-of-motion-jpeg-are-its-pictures-in-order.md`.
#[test]
fn interlaced_motion_jpeg_fails_a_flash_between_its_fields_without_an_option() {
    for (name, origin, order) in [
        (
            "mjpeg-field-patch-bff.avi",
            "avi_stream_header",
            "bottom_field_first",
        ),
        (
            "mjpeg-field-patch-tff.mov",
            "mp4_sample_table",
            "top_field_first",
        ),
        (
            "mjpeg-b-field-patch-tff.mov",
            "mp4_sample_table",
            "top_field_first",
        ),
        (
            "mjpeg-avid-field-patch-tff.mov",
            "mp4_sample_table",
            "top_field_first",
        ),
    ] {
        let report = assert_interlaced_file_fails_a_flash_between_its_fields(name, origin);
        let presentation = &report["presentation"];
        assert_eq!(presentation["source_field_order"], order, "{name}");
        assert_eq!(presentation["field_order_origin"], "coded_order", "{name}");
    }
}

#[test]
fn uncompressed_avid_video_fails_a_flash_between_its_fields_without_an_option() {
    for (name, origin, order) in [
        (
            "avrn-field-patch-bff.avi",
            "avi_stream_header",
            "bottom_field_first",
        ),
        (
            "avui-field-patch-tff.mov",
            "mp4_sample_table",
            "top_field_first",
        ),
        (
            "avui-field-patch-tff.avi",
            "avi_stream_header",
            "top_field_first",
        ),
    ] {
        let report = assert_interlaced_file_fails_a_flash_between_its_fields(name, origin);
        let presentation = &report["presentation"];
        assert_eq!(presentation["source_field_order"], order, "{name}");
        assert_eq!(presentation["field_order_origin"], "coded_order", "{name}");
    }
}

#[test]
fn canopus_video_fails_a_flash_between_its_fields_without_an_option() {
    for (name, origin, order) in [
        (
            "canopus-hq-field-strobe-tff.avi",
            "avi_stream_header",
            "top_field_first",
        ),
        (
            "canopus-hq-field-strobe-tff.mxf",
            "mxf_edit_rate",
            "top_field_first",
        ),
        (
            "canopus-hq-field-strobe-bff.mov",
            "mp4_sample_table",
            "bottom_field_first",
        ),
    ] {
        let report = assert_interlaced_file_fails_a_flash_between_its_fields(name, origin);
        assert_eq!(report["video"]["scan"], order, "{name}");
        let presentation = &report["presentation"];
        assert_eq!(presentation["source_field_order"], order, "{name}");
        assert_eq!(
            presentation["field_order_origin"], "picture_header",
            "{name}"
        );
    }
}

/// The two fields of the `SpeedHQ` and the `MagicYUV` file are light and dark, which no measurement of its frames finds.
#[test]
fn a_picture_that_says_no_more_than_that_it_holds_two_fields_has_its_flashes_named_as_not_checked()
{
    for (name, scan, words) in [
        (
            "aic-two-fields.mov",
            "interlaced",
            "interlaced, field order not stated",
        ),
        (
            "aic-two-fields-with-an-order.mov",
            "top_field_first",
            "top field first",
        ),
        (
            "magicyuv-two-fields.avi",
            "interlaced",
            "interlaced, field order not stated",
        ),
        (
            "speedhq-two-fields.avi",
            "interlaced",
            "interlaced, field order not stated",
        ),
    ] {
        let output = seizurecheck([fixture(name).as_os_str(), "--json".as_ref(), "-".as_ref()]);
        let report = support::json(&output);
        assert_eq!(report["video"]["scan"], scan, "{name}");
        assert_eq!(
            support::not_checked(&report),
            ["moving-flashes", "flashes-between-fields"],
            "{name}"
        );
        let text = support::not_covered_text(&report, "flashes-between-fields");
        assert!(
            text.contains(
                "The fields were not measured: seizurecheck does not read the field timing"
            ),
            "{name}: {text}"
        );
        let summary = stdout(&seizurecheck([
            fixture(name).as_os_str(),
            "--no-html".as_ref(),
        ]));
        assert!(
            summary
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .contains(&format!(" fps, {words}, ")),
            "{name}: {summary}"
        );
    }
}

#[test]
fn an_interlaced_mpeg2_tff_ts_fails_a_flash_between_its_fields_without_an_option() {
    assert_interlaced_file_fails_a_flash_between_its_fields(
        "mpeg2-field-patch-tff.ts",
        "mpeg2_sequence",
    );
}

/// The field model splits the stored rows into fields, and each field is then stretched to
/// square pixels like any picture, so the source pictures and the fields have the size a player
/// shows: 100 columns of pixels 256:225 wide become 114.
#[test]
fn an_interlaced_file_of_pixels_wider_than_square_fails_a_flash_between_its_fields_as_shown() {
    let report = assert_interlaced_file_fails_a_flash_between_its_fields(
        "mpeg2-field-patch-tff-with-wide-pixels.ts",
        "mpeg2_sequence",
    );
    for video in [&report["video"], &report["presentation"]["source_video"]] {
        assert_eq!(
            (&video["width"], &video["height"]),
            (&114.into(), &64.into())
        );
    }
}

#[test]
fn an_interlaced_mpeg2_bff_ts_fails_a_flash_between_its_fields_without_an_option() {
    assert_interlaced_file_fails_a_flash_between_its_fields(
        "mpeg2-field-patch-bff.ts",
        "mpeg2_sequence",
    );
}

#[test]
fn an_interlaced_mpeg2_b_pictures_ts_fails_a_flash_between_its_fields_without_an_option() {
    assert_interlaced_file_fails_a_flash_between_its_fields(
        "mpeg2-field-patch-b-pictures.ts",
        "mpeg2_sequence",
    );
}

#[test]
fn mpeg_ps_b_pictures_share_a_packet_and_fail_a_flash_between_their_fields() {
    assert_interlaced_file_fails_a_flash_between_its_fields(
        "mpeg2-field-patch-b-pictures.mpg",
        "mpeg2_sequence",
    );
}

#[test]
fn mpeg_ps_strobe_fails_a_luminance_flash_in_the_fields_and_a_pattern_in_the_frames() {
    let output = seizurecheck([
        fixture("mpeg2-strobe-576i25.mpg").as_os_str(),
        "--rule-set".as_ref(),
        "itu-r-bt1702-3,ofcom-2017".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = support::json(&output);
    let presentation = &report["presentation"];
    assert_eq!(presentation["interval_origin"], "mpeg2_sequence");
    assert_eq!(presentation["source_pictures"], 27);
    assert_eq!(presentation["samples"], 54);
    assert_eq!(presentation.get("stopped"), Some(&serde_json::Value::Null));
    for standard in ["itu-r-bt1702-3", "ofcom-2017"] {
        let rule_set = support::rule_set(&report, standard);
        assert_eq!(rule_set["verdict"], "fail", "{standard}");
        let failures = rule_set["failures"].as_array().unwrap();
        for (kind, source) in [
            ("luminance_flash", "fields"),
            ("stationary_pattern", "frames"),
        ] {
            assert!(
                failures
                    .iter()
                    .any(|failure| failure["kind"] == kind && failure["found_in"] == source),
                "{standard} {kind} in {source}"
            );
        }
    }
}

fn mpeg_ps_damaged_picture(fixture_name: &str, offset: usize, old: u8, new: u8) -> PathBuf {
    let mut bytes = std::fs::read(fixture(fixture_name)).unwrap();
    assert_eq!(bytes[offset], old);
    bytes[offset] = new;
    let file = scratch(&format!("mpeg_ps_{offset}")).join(fixture_name);
    std::fs::write(&file, bytes).unwrap();
    file
}

#[test]
fn mpeg_ps_keeps_the_flash_before_a_reference_with_the_wrong_time() {
    // P6 arrives before P3 is displayed. Move P6 by one tick of the 90 kHz clock.
    let file = mpeg_ps_damaged_picture("mpeg2-field-patch-timed-reference.mpg", 577, 0x71, 0x73);
    for threads in ["1", "20"] {
        let output = seizurecheck_as_given([
            file.as_os_str(),
            "--threads".as_ref(),
            threads.as_ref(),
            "--rule-set".as_ref(),
            "wcag-2-2-sc-2-3-1".as_ref(),
            "--json".as_ref(),
            "-".as_ref(),
        ]);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        let report = support::json(&output);
        let rule = support::rule_set(&report, "wcag-2-2-sc-2-3-1");
        assert_eq!(rule["verdict"], "fail");
        assert_eq!(rule["failures"][0]["found_in"], "fields");
        assert_eq!(rule["failures"][0]["start"]["seconds"], 0.14);
        assert_eq!(report["presentation"]["samples"], 12);
        assert_eq!(report["presentation"]["stopped"]["at"]["seconds"], 0.24);
        assert!(stdout(&output).contains("a PES time disagrees"));
    }
}

#[test]
fn mpeg_ps_keeps_the_flash_before_a_reference_out_of_display_order() {
    // P6 claims temporal reference 3, the place of P3, which the decoder still holds and whose
    // second field holds the flash at 0.14 s.
    let mut bytes = std::fs::read(fixture("mpeg2-field-patch-timed-reference.mpg")).unwrap();
    assert_eq!(bytes[599..605], [0, 0, 1, 0, 0x01, 0x97]);
    bytes[603..605].copy_from_slice(&[0x00, 0xd7]);
    let file = scratch("mpeg_ps_reference_order").join("mpeg2-field-patch-timed-reference.mpg");
    std::fs::write(&file, bytes).unwrap();
    let output = seizurecheck([
        file.as_os_str(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = support::json(&output);
    let rule = support::rule_set(&report, "wcag-2-2-sc-2-3-1");
    assert_eq!(rule["failures"][0]["found_in"], "fields");
    assert_eq!(rule["failures"][0]["start"]["seconds"], 0.14);
    assert_eq!(report["presentation"]["samples"], 8);
    assert_eq!(report["presentation"]["stopped"]["at"]["seconds"], 0.16);
    assert!(stdout(&output).contains("a reference picture is out of display order"));
}

#[test]
fn mpeg_ps_checks_the_marker_and_prefix_of_the_start_time() {
    for (offset, old, new) in [(42, 0xb1, 0xb0), (38, 0x31, 0x11)] {
        let file = mpeg_ps_damaged_picture("mpeg2-field-patch-four-packets.mpg", offset, old, new);
        let output = seizurecheck([
            file.as_os_str(),
            "--rule-set".as_ref(),
            "wcag-2-2-sc-2-3-1".as_ref(),
            "--json".as_ref(),
            "-".as_ref(),
        ]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        let report = support::json(&output);
        assert!(report["presentation"].is_null());
        assert!(stdout(&output).contains("video PES header"));
    }
}

#[test]
fn mpeg_ps_a_shared_picture_with_the_wrong_chroma_names_the_header_problem() {
    // P6 states a chroma layout the model does not read. B4 and B5 come after it in the file and
    // are shown before it, so they keep their fields.
    let file = mpeg_ps_damaged_picture("mpeg2-field-patch-four-packets.mpg", 610, 0x80, 0x81);
    let output = seizurecheck([
        file.as_os_str(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    let report = support::json(&output);
    assert_eq!(report["presentation"]["samples"], 12, "{}", stdout(&output));
    assert_eq!(report["presentation"]["stopped"]["at"]["seconds"], 0.24);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    assert!(
        report["presentation"]["stopped"]["reason"]
            .as_str()
            .unwrap()
            .contains("chroma")
    );
}

#[test]
fn mpeg_ps_a_b_picture_cannot_claim_a_reference_pictures_time() {
    let mut bytes = std::fs::read(fixture("mpeg2-field-patch-b-pictures.mpg")).unwrap();
    // Swap the temporal references of P3 and B1. The set of times is unchanged.
    assert_eq!((bytes[420], bytes[470]), (0xd7, 0x5f));
    bytes[420] ^= 0x80;
    bytes[470] ^= 0x80;
    let file = scratch("mpeg_ps_swapped_references").join("swapped.mpg");
    std::fs::write(&file, bytes).unwrap();
    let output = seizurecheck([
        file.as_os_str(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = support::json(&output);
    assert_eq!(
        support::rule_set(&report, "wcag-2-2-sc-2-3-1")["verdict"],
        "pass"
    );
    // Only I0 is shown before B1, which the decoder shows as soon as it has it.
    assert_eq!(report["presentation"]["samples"], 2);
    assert_eq!(report["presentation"]["stopped"]["at"]["seconds"], 0.04);
    assert!(stdout(&output).contains("a B picture is out of display order"));
}

#[test]
fn mpeg_ps_without_a_first_pes_time_reports_why_only_frames_were_measured() {
    let output = seizurecheck([
        fixture("mpeg2-field-patch-missing-first-pts.mpg").as_os_str(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = support::json(&output);
    assert_eq!(
        support::rule_set(&report, "wcag-2-2-sc-2-3-1")["verdict"],
        "pass"
    );
    assert!(report["presentation"].is_null());
    assert_eq!(
        support::not_covered_text(&report, "flashes-between-fields"),
        "flashes between the two fields of an interlaced frame. The fields were not measured: the \
         field model cannot prove the exact time of each picture (the first picture of the \
         MPEG program stream has no PES time)."
    );
}

#[test]
fn an_interlaced_mpeg2_tff_mxf_fails_a_flash_between_its_fields_without_an_option() {
    assert_interlaced_file_fails_a_flash_between_its_fields(
        "mpeg2-field-patch-tff.mxf",
        "mxf_edit_rate",
    );
}

#[test]
fn an_interlaced_prores_tff_mov_fails_a_flash_between_its_fields_without_an_option() {
    assert_interlaced_file_fails_a_flash_between_its_fields(
        "prores-field-patch-tff.mov",
        "mp4_sample_table",
    );
}

/// FFmpeg gives no average frame rate for this file, and the descriptor of the track states 25.
#[test]
fn an_interlaced_prores_tff_mxf_fails_a_flash_between_its_fields_without_an_option() {
    assert_interlaced_file_fails_a_flash_between_its_fields(
        "prores-field-patch-tff.mxf",
        "mxf_edit_rate",
    );
}

#[test]
fn an_mxf_file_without_a_frame_rate_for_whole_pictures_says_why_its_fields_are_not_measured() {
    // The start of a partition pack: key bytes 1 to 14, then its status, 3 for open and complete.
    const PARTITION: &[u8] = b"\x06\x0e\x2b\x34\x02\x05\x01\x01\x0d\x01\x02\x01\x01\x02";
    const SAMPLE_RATE: &[u8] = b"\x30\x01\x00\x08";
    let directory = scratch("mxf_frame_rate");
    let cases: [(&str, &[u8], &[u8], &str); 2] = [
        (
            "open.mxf",
            PARTITION,
            &[3],
            "the header of the MXF file gives no single, final frame rate for its video",
        ),
        (
            "50.mxf",
            SAMPLE_RATE,
            &[0, 0, 0, 50],
            "the MXF track has 50/1 pictures a second and edit units of 1/25 s, not one picture \
             per edit unit",
        ),
    ];
    for (name, marker, value, reason) in cases {
        let path = with_bytes_after(
            "prores-field-patch-tff.mxf",
            &[(marker, value)],
            &directory.join(name),
        );
        let output = seizurecheck([
            path.as_os_str(),
            "--rule-set".as_ref(),
            "wcag-2-2-sc-2-3-1".as_ref(),
        ]);
        assert_eq!(output.status.code(), Some(0), "{name}: {}", stderr(&output));
        let summary = stdout(&output)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            summary.contains(&format!(
                "The fields were not measured: the field model cannot prove the exact time of each \
                 picture ({reason})."
            )),
            "{name}: {summary}"
        );
    }
}

#[test]
fn an_interlaced_prores_bff_mov_fails_a_flash_between_its_fields_without_an_option() {
    assert_interlaced_file_fails_a_flash_between_its_fields(
        "prores-field-patch-bff.mov",
        "mp4_sample_table",
    );
}

#[test]
fn an_interlaced_h264_ts_with_b_pictures_fails_a_flash_between_its_fields() {
    assert_interlaced_file_fails_a_flash_between_its_fields("h264-field-patch-tff.ts", "h264_vui");
}

#[test]
fn an_interlaced_h264_tff_mp4_fails_a_flash_between_its_fields_without_an_option() {
    assert_interlaced_file_fails_a_flash_between_its_fields(
        "h264-field-patch-tff.mp4",
        "mp4_sample_table",
    );
}

fn assert_1080i25_strobe_fails_in_its_fields(name: &str, origin: &str) {
    let output = seizurecheck([
        fixture(name).as_os_str(),
        "--rule-set".as_ref(),
        "itu-r-bt1702-3,ofcom-2017".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{name}: {}", stderr(&output));
    let report = support::json(&output);
    assert_eq!(report["presentation"]["interval_origin"], origin, "{name}");
    assert_eq!(report["presentation"]["samples"], 54, "{name}");
    assert_eq!(
        report["presentation"]["stopped"],
        serde_json::Value::Null,
        "{name}"
    );
    for standard in ["itu-r-bt1702-3", "ofcom-2017"] {
        let rule_set = support::rule_set(&report, standard);
        assert_eq!(rule_set["verdict"], "fail", "{name} {standard}");
        let found: Vec<(&str, &str)> = rule_set["failures"]
            .as_array()
            .unwrap()
            .iter()
            .map(|failure| {
                (
                    failure["kind"].as_str().unwrap(),
                    failure["found_in"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(found, [("luminance_flash", "fields")], "{name} {standard}");
    }
}

#[test]
fn a_strobe_near_the_frame_rate_in_a_1080i25_h264_ts_fails_in_its_fields() {
    assert_1080i25_strobe_fails_in_its_fields("h264-strobe-1080i25.ts", "h264_vui");
}

/// A strobe of 24 flashes a second, sampled as a 1080i25 camera takes its fields and delivered
/// in MXF: woven into frames, most frames hold a lit field and a dark one.
#[test]
fn a_strobe_near_the_frame_rate_in_a_1080i25_mxf_file_fails_in_its_fields() {
    assert_1080i25_strobe_fails_in_its_fields("h264-strobe-1080i25.mxf", "mxf_edit_rate");
}

/// A strobe of 24 flashes a second, sampled as a 1080i25 camera takes its fields and delivered
/// in MOV: woven into frames, most frames hold a lit field and a dark one.
#[test]
fn a_strobe_near_the_frame_rate_in_a_1080i25_mov_file_fails_in_its_fields() {
    assert_1080i25_strobe_fails_in_its_fields("h264-strobe-1080i25.mov", "mp4_sample_table");
}

/// `docs/adr/0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md`.
#[test]
fn the_summary_and_the_reports_name_the_condition_the_field_model_finds_unmet() {
    let unread = "seizurecheck does not read the field timing of this file (it reads the field \
                  timing of FFV1 video in AVI, of MPEG-2 and H.264 video in an MPEG transport \
                  stream, of MPEG-2 video in an MPEG program stream, of MPEG-2, H.264, ProRes, \
                  DNxHD and Canopus HQ, HQA and HQX video in MXF, MP4 and MOV files, of Canopus HQ, \
                  HQA and HQX video in AVI, and of Motion JPEG and uncompressed Avid video in AVI, MP4 \
                  and MOV files)";
    for (name, reason) in [
        ("mpeg4-field-patch-tff.mov", unread),
        // A raw stream of field pictures has no container timing.
        ("mpeg2-field-pictures-top-first.m2v", unread),
        (
            "prores-field-patch-two-durations.mov",
            "the field model cannot prove the exact time of each picture (the sample table of the \
             video track gives some pictures 512 ticks and others 1024, and the model needs one \
             duration for all of them)",
        ),
        (
            "mpeg2-field-patch-missing-pts.ts",
            "the field model cannot prove the exact time of each picture (a packet of the video \
             holds a picture and no PES time)",
        ),
        // A display orientation message turns row 0 away from the top, as a display matrix of
        // the container does (`docs/adr/0432-a-turn-that-the-pictures-of-a-stream-state-is-applied.md`).
        (
            "h264-field-patch-tff-with-a-display-orientation.mp4",
            "the top row of the picture is not known to be the top row stored (the pictures ask a \
             player to turn or mirror them)",
        ),
    ] {
        let directory = scratch(&format!("fields-not-measured-{name}"));
        let html_path = directory.join("report.html");
        let output = seizurecheck([
            fixture(name).as_os_str(),
            "--json".as_ref(),
            "-".as_ref(),
            "--html".as_ref(),
            html_path.as_os_str(),
        ]);
        let report = support::json(&output);
        assert!(report["presentation"].is_null(), "{name}");
        assert_eq!(
            support::not_covered_text(&report, "flashes-between-fields"),
            format!(
                "flashes between the two fields of an interlaced frame. The fields were not \
                 measured: {reason}."
            ),
            "{name}"
        );
        assert_eq!(
            support::not_checked(&report),
            ["moving-flashes", "flashes-between-fields"],
            "{name}"
        );
        let html = std::fs::read_to_string(&html_path).unwrap();
        assert!(
            html.contains(&format!("The fields were not measured: {reason}.")),
            "{name}"
        );
        // The summary wraps its notes; the words are the same.
        let summary = seizurecheck([fixture(name).as_os_str(), "--no-html".as_ref()]);
        let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            words(&stdout(&summary))
                .contains(&words(&format!("The fields were not measured: {reason}."))),
            "{name}: {}",
            stdout(&summary)
        );
    }
}

/// The track of three files states that the field coded first has the other rows than those FFmpeg gives it,
/// and is shown second. FFmpeg turns the frames of the other file upside down.
#[test]
fn a_file_whose_fields_get_the_rows_of_each_other_is_measured_as_frames() {
    let directory = scratch("fields-with-the-rows-of-each-other");
    for (path, reason) in [
        (
            with_bytes_after(
                "mjpeg-field-patch-tff.mov",
                &[(b"fiel\x02", &[14])],
                &directory.join("bt.mov"),
            ),
            "the track gives the field coded first the bottom rows, and FFmpeg gives it the top ones",
        ),
        (
            fixture("mjpeg-field-colours-upside-down.avi"),
            "a comment in the pictures names a program whose pictures the decoder turns upside down",
        ),
        (
            with_bytes_after(
                "avui-field-patch-tff.mov",
                &[(b"fiel\x02", &[14])],
                &directory.join("avui-bt.mov"),
            ),
            "the track gives the field coded first the bottom rows, and FFmpeg gives it the top ones",
        ),
        (
            with_bytes_after(
                "avui-field-colours-bff.mov",
                &[(b"fiel\x02", &[9])],
                &directory.join("avui-tb-of-486-rows.mov"),
            ),
            "the track gives the field coded first the top rows, and FFmpeg gives it the bottom ones",
        ),
    ] {
        let output = seizurecheck([path.as_os_str(), "--json".as_ref(), "-".as_ref()]);
        let report = support::json(&output);
        assert_eq!(
            support::not_covered_text(&report, "flashes-between-fields"),
            format!(
                "flashes between the two fields of an interlaced frame. The fields were not \
                 measured: the top row of the picture is not known to be the top row stored \
                 ({reason})."
            )
        );
        assert_eq!(
            support::not_checked(&report),
            ["moving-flashes", "flashes-between-fields"]
        );
    }
}

#[test]
fn the_summary_names_the_measurement_of_a_failure_of_an_interlaced_file() {
    let output = seizurecheck([
        fixture("mpeg2-field-patch-tff.ts").as_os_str(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--no-html".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = stdout(&output);
    assert!(
        summary.contains("luminance flashes in the fields: "),
        "{summary}"
    );
    assert!(
        summary.contains("Measured on the frames as decoded and on the fields"),
        "{summary}"
    );
}

#[test]
fn each_failure_of_an_interlaced_file_names_the_measurement_that_found_it() {
    let output = seizurecheck([
        fixture("ffv1-field-patch-tff.avi").as_os_str(),
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = support::json(&output);
    let found: Vec<(String, String)> = support::rule_set(&report, "itu-r-bt1702-3")["failures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|failure| {
            (
                failure["kind"].as_str().unwrap().to_owned(),
                failure["found_in"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    // The woven comb of the frames is a stationary pattern; the fields flash.
    assert_eq!(
        found,
        [
            ("stationary_pattern".to_owned(), "frames".to_owned()),
            ("luminance_flash".to_owned(), "fields".to_owned()),
        ]
    );
    let identities = report["presentation"]["failures"].as_array().unwrap();
    assert_eq!(identities.len(), 1);
    assert_eq!(identities[0]["failure"], 1);
}

#[test]
fn a_progressive_file_is_measured_once_and_names_no_measurement() {
    let output = seizurecheck([
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
        flashing_video().as_os_str(),
    ]);
    // A failure that would name its measurement if the file were measured twice.
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let json = String::from_utf8(output.stdout).unwrap();
    assert!(json.contains("\"presentation\": null"));
    assert!(!json.contains("\"found_in\": \""));
    assert!(!json.contains("flashes-between-fields"));
}

#[test]
fn the_h264_strobe_fails_in_the_fields_before_a_late_missing_pes_time() {
    let check = |threads: &str| {
        let output = seizurecheck_as_given([
            fixture("h264-strobe-missing-a-late-pts.ts").as_os_str(),
            "--threads".as_ref(),
            threads.as_ref(),
            "--rule-set".as_ref(),
            "itu-r-bt1702-3,ofcom-2017".as_ref(),
            "--json".as_ref(),
            "-".as_ref(),
        ]);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        support::json(&output)
    };
    let report = check("1");
    // Extra decoder threads must not change which fields have already been measured
    // when the decoder reads the first packet without a presentation time.
    assert_eq!(report["presentation"], check("20")["presentation"]);
    assert_eq!(report["presentation"]["samples"], 38);
    assert_eq!(report["presentation"]["stopped"]["at"]["seconds"], 0.76);
    assert_eq!(
        report["presentation"]["stopped"]["reason"],
        "the field model cannot prove the exact time of each picture (a packet of the video holds \
         a picture and no PES time)"
    );
    for standard in ["itu-r-bt1702-3", "ofcom-2017"] {
        let entry = support::rule_set(&report, standard);
        assert_eq!(entry["verdict"], "fail", "{standard}");
        assert_eq!(entry["failures"][0]["found_in"], "fields", "{standard}");
    }
}

#[test]
fn h264_transport_fields_keep_the_flash_before_timestamp_wrap() {
    let output = seizurecheck([
        fixture("h264-strobe-pts-wrap.ts").as_os_str(),
        "--rule-set".as_ref(),
        "itu-r-bt1702-3,ofcom-2017".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = support::json(&output);
    assert_eq!(report["presentation"]["samples"], 38);
    assert_eq!(report["presentation"]["stopped"]["at"]["seconds"], 0.76);
    for standard in ["itu-r-bt1702-3", "ofcom-2017"] {
        let entry = support::rule_set(&report, standard);
        assert_eq!(entry["verdict"], "fail", "{standard}");
        assert_eq!(entry["failures"][0]["found_in"], "fields", "{standard}");
    }
}

/// The five bytes of a PES time with the given four-bit prefix, markers set.
fn pes_time(prefix: u8, ticks: u64) -> [u8; 5] {
    let byte = |value: u64| u8::try_from(value & 0xff).unwrap();
    [
        (prefix << 4) | byte((ticks >> 29) & 0x0e) | 1,
        byte(ticks >> 22),
        byte((ticks >> 14) & 0xfe) | 1,
        byte(ticks >> 7),
        byte((ticks << 1) & 0xfe) | 1,
    ]
}

#[test]
fn h264_transport_fields_keep_the_flash_before_a_repeated_time() {
    // The sixth packet's P picture, shown at 162000, claims 147600, the time of the P picture
    // the decoder still holds. The flash at 0.14 s is shown before either.
    let mut bytes = std::fs::read(fixture("h264-field-patch-tff.ts")).unwrap();
    let (stated, repeated) = (pes_time(3, 162_000), pes_time(3, 147_600));
    let at: Vec<_> = (0..bytes.len() - 5)
        .filter(|&at| bytes[at..at + 5] == stated)
        .collect();
    assert_eq!(at.len(), 1);
    bytes[at[0]..at[0] + 5].copy_from_slice(&repeated);
    let file = scratch("h264_repeated_time").join("h264-field-patch-tff.ts");
    std::fs::write(&file, bytes).unwrap();
    for threads in ["1", "20"] {
        let output = seizurecheck_as_given([
            file.as_os_str(),
            "--threads".as_ref(),
            threads.as_ref(),
            // The woven frames fail later, so end before they do.
            "--to".as_ref(),
            "0.18".as_ref(),
            "--rule-set".as_ref(),
            "itu-r-bt1702-3,ofcom-2017".as_ref(),
            "--json".as_ref(),
            "-".as_ref(),
        ]);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        let report = support::json(&output);
        assert_eq!(report["presentation"]["stopped"]["at"]["seconds"], 0.16);
        assert!(stdout(&output).contains("a PES time repeats"));
        for standard in ["itu-r-bt1702-3", "ofcom-2017"] {
            let entry = support::rule_set(&report, standard);
            assert_eq!(entry["verdict"], "fail", "{standard}");
            assert_eq!(entry["failures"][0]["found_in"], "fields", "{standard}");
            assert_eq!(entry["failures"][0]["start"]["seconds"], 0.14, "{standard}");
        }
    }
}

#[test]
fn fields_measured_up_to_where_the_model_stops_keep_what_they_found() {
    let output = seizurecheck([
        fixture("mpeg2-field-patch-missing-a-late-pts.ts").as_os_str(),
        "--rule-set".as_ref(),
        "wcag-2-2-sc-2-3-1".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = support::json(&output);
    let stopped = &report["presentation"]["stopped"];
    // The twentieth packet holds picture 19 without a time, which ends the interval of picture
    // 18, so the model measured the 36 fields of pictures 0 to 17 and stopped at 18/25 s.
    assert_eq!(report["presentation"]["samples"], 36);
    assert_eq!(stopped["at"]["numerator"], 64_800);
    assert_eq!(stopped["at"]["denominator"], 90_000);
    assert_eq!(stopped["at"]["frame"], 18);
    assert_eq!(
        stopped["reason"],
        "the field model cannot prove the exact time of each picture (a packet of the video holds \
         a picture and no PES time)"
    );
    let wcag = support::rule_set(&report, "wcag-2-2-sc-2-3-1");
    assert_eq!(wcag["verdict"], "fail");
    assert_eq!(wcag["failures"][0]["found_in"], "fields");
    assert_eq!(
        support::not_checked(&report),
        ["moving-flashes", "flashes-between-fields"]
    );
    let text = support::not_covered_text(&report, "flashes-between-fields");
    for part in [
        "The fields were measured up to 0:00.72",
        "(a packet of the video holds a picture and no PES time)",
    ] {
        assert!(text.contains(part), "{text}");
    }
}

#[test]
fn the_frames_keep_their_verdict_when_the_fields_do_not_fit_in_memory() {
    // At 50 frames a second the fields come 100 times a second, and each one above 60 costs 4
    // bytes a pixel, or 10 in flashing video. With the flash maps of the JSON report, 60 bytes a
    // pixel, the fields need 168.416 MB and the frames 167.392 MB.
    let json = scratch("the_fields_do_not_fit_in_memory").join("report.json");
    let output = seizurecheck([
        fixture("mpeg2-field-patch-at-50-frames.ts").as_os_str(),
        "--memory".as_ref(),
        "168MB".as_ref(),
        "--no-html".as_ref(),
        "--json".as_ref(),
        json.as_os_str(),
    ]);
    let summary = stdout(&output);
    assert!(
        summary.contains("The fields were not measured: the analysis of pictures"),
        "{summary}{}",
        stderr(&output)
    );
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(json).unwrap()).unwrap();
    assert!(report["presentation"].is_null());
    assert_eq!(
        support::not_checked(&report),
        ["moving-flashes", "flashes-between-fields"]
    );
    // The woven comb of the frames fails the pattern rules, and the field flash is not found.
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        support::summary_verdicts(&summary),
        [
            ("WCAG 2.2 SC 2.3.1", "pass"),
            ("Trace 2024 proposal", "pass"),
            ("ISO 9241-391:2016", "fail"),
            ("ITU-R BT.1702-3", "fail"),
            ("Ofcom 2017", "fail"),
            ("NHK/JBA 2020", "fail"),
        ]
        .map(|(name, verdict)| (name.to_owned(), verdict.to_owned()))
    );
    // With more memory the fields are measured and find the flash. Video that flashes over the
    // whole frame may need 170.272 MB as frames and 172.832 MB as fields: below both the user
    // reads the same warning once, between them the warning of the fields.
    for (memory, warnings) in [("170MB", 1), ("171MB", 1), ("173MB", 0)] {
        let output = seizurecheck([
            fixture("mpeg2-field-patch-at-50-frames.ts").as_os_str(),
            "--memory".as_ref(),
            memory.as_ref(),
            "--no-html".as_ref(),
        ]);
        assert!(!stdout(&output).contains("The fields were not measured"));
        assert_eq!(
            support::summary_verdicts(&stdout(&output))[0],
            ("WCAG 2.2 SC 2.3.1".to_owned(), "fail".to_owned())
        );
        assert_eq!(
            stderr(&output).matches("seizurecheck: warning:").count(),
            warnings,
            "{memory}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn a_time_range_in_which_a_field_starts_and_no_frame_does_gets_no_verdict() {
    // The frames start every 0.04 s; the bottom field of the frame from 0.12 s starts at 0.14 s.
    let output = seizurecheck([
        fixture("mpeg2-field-patch-tff.ts").as_os_str(),
        "--from".as_ref(),
        "0.14".as_ref(),
        "--to".as_ref(),
        "0.15".as_ref(),
        "--no-html".as_ref(),
    ]);
    assert_unfinished(&output);
    assert!(
        stderr(&output).contains("no frame of the video starts inside the time range"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_time_range_after_the_model_stopped_keeps_the_verdict_of_the_frames() {
    // The model stops at 0.72 s, so no field starts in the range.
    let json = scratch("a_time_range_after_the_model_stopped").join("report.json");
    let output = seizurecheck([
        fixture("mpeg2-field-patch-missing-a-late-pts.ts").as_os_str(),
        "--from".as_ref(),
        "0.80".as_ref(),
        "--to".as_ref(),
        "0.96".as_ref(),
        "--no-html".as_ref(),
        "--json".as_ref(),
        json.as_os_str(),
    ]);
    let summary = stdout(&output);
    assert!(
        summary.contains(
            "The fields were not measured: the model stopped at 0:00.72, before the time range"
        ),
        "{summary}{}",
        stderr(&output)
    );
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(json).unwrap()).unwrap();
    assert!(report["presentation"].is_null());
    assert_eq!(
        support::not_checked(&report),
        ["moving-flashes", "flashes-between-fields"]
    );
    // The woven comb of the frames fails the pattern rules; the frames found it, with no name.
    assert_eq!(output.status.code(), Some(1), "{summary}");
    let verdicts: Vec<(&str, &str)> = report["rule_sets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|rule_set| {
            (
                rule_set["id"].as_str().unwrap(),
                rule_set["verdict"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        verdicts,
        [
            ("wcag-2-2-sc-2-3-1", "pass"),
            ("trace-2024", "pass"),
            ("iso-9241-391-2016", "fail"),
            ("itu-r-bt1702-3", "fail"),
            ("ofcom-2017", "fail"),
            ("nhk-jba-2020", "fail"),
        ]
    );
    assert!(
        !serde_json::to_string(&report)
            .unwrap()
            .contains("\"found_in\":\"")
    );
}

#[test]
fn ycgco_reports_its_matrix_without_substituting_other_colour_tags() {
    let output = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("ffv1-ycgco-video.mkv").as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        report["video"]["colour"],
        serde_json::json!({
            "primaries": "bt709",
            "transfer": "bt709",
            "matrix": "ycgco",
            "range": "limited",
        })
    );
}

#[test]
fn ycgco_without_primaries_gets_no_verdict() {
    let output = seizurecheck([fixture("ffv1-ycgco-no-primaries.mkv").as_os_str()]);
    assert_refused(&output);
    assert!(stderr(&output).contains("the YCgCo matrix does not identify the colour primaries. Export the video with its actual primaries stated"));
}

#[test]
fn zero_macroblock_quantisers_get_no_verdict_or_report() {
    let directory = scratch("zero_macroblock_quantisers_get_no_verdict_or_report");
    for name in [
        "damaged-zero-quantiser-intra.m2v",
        "damaged-zero-quantiser-zero-mv.m2v",
        "damaged-zero-quantiser-motion.m2v",
    ] {
        let json = directory.join(format!("{name}.json"));
        let html = directory.join(format!("{name}.html"));
        let output = seizurecheck([
            "--rule-set".as_ref(),
            "wcag-2-2-sc-2-3-1".as_ref(),
            "--json".as_ref(),
            json.as_os_str(),
            "--html".as_ref(),
            html.as_os_str(),
            fixture(name).as_os_str(),
        ]);
        assert_refused(&output);
        assert!(
            stderr(&output).contains("the file is damaged"),
            "{}",
            stderr(&output)
        );
        assert!(!json.exists(), "{name} wrote a JSON report");
        assert!(!html.exists(), "{name} wrote an HTML report");
    }
}

#[test]
fn coefficient_refusals_get_no_verdict_or_report_with_the_right_kind() {
    let directory = scratch("coefficient_refusals_get_no_verdict_or_report_with_the_right_kind");
    for (name, damaged) in [
        ("not-read-coefficient-saturation.m2v", false),
        ("not-read-idct-arithmetic.m2v", false),
        ("damaged-coefficient-escape.m2v", true),
    ] {
        let json = directory.join(format!("{name}.json"));
        let html = directory.join(format!("{name}.html"));
        let output = seizurecheck([
            "--json".as_ref(),
            json.as_os_str(),
            "--html".as_ref(),
            html.as_os_str(),
            fixture(name).as_os_str(),
        ]);
        assert_refused(&output);
        assert_eq!(
            stderr(&output).contains("the file is damaged"),
            damaged,
            "{}",
            stderr(&output)
        );
        if !damaged {
            assert!(
                stderr(&output).contains("the video uses a feature the decoder does not support"),
                "{}",
                stderr(&output)
            );
            assert!(
                stderr(&output).contains("Not yet implemented in FFmpeg, patches welcome"),
                "{}",
                stderr(&output)
            );
        }
        assert!(!json.exists(), "{name} wrote a JSON report");
        assert!(!html.exists(), "{name} wrote an HTML report");
    }
}

#[test]
fn an_animated_image_without_colour_tags_is_measured_as_srgb() {
    // Each file changes ten times a second between black and a grey. At 0.361 of the range that is
    // 21.4 cd/m2 on the sRGB curve and 17.3 cd/m2 on a BT.1886 display, on both sides of the limit
    // of 20 cd/m2, and 10.7% and 8.7% of white, on both sides of the 10% of WCAG. Ofcom and
    // ISO 9241-391 take television from a table with 23.5 cd/m2 there. At 0.345 the table has
    // 21.4 cd/m2 and the sRGB curve 19.5 cd/m2.
    for (name, matrix, range, verdict) in [
        ("untagged-flash-lossy.webp", "bt601", "limited", "fail"),
        ("untagged-flash-lossless.webp", "rgb", "full", "fail"),
        ("untagged-flash.avif", "bt601", "full", "fail"),
        ("untagged-darker-flash.avif", "bt601", "full", "pass"),
    ] {
        let output = seizurecheck([fixture(name).as_os_str(), "--json".as_ref(), "-".as_ref()]);
        let code = i32::from(verdict != "pass");
        assert_eq!(
            output.status.code(),
            Some(code),
            "{name}: {}",
            stderr(&output)
        );
        let report = support::json(&output);
        assert_eq!(
            report["video"]["colour"],
            serde_json::json!({
                "primaries": "bt709", "transfer": "iec61966-2-1", "matrix": matrix, "range": range,
            }),
            "{name}"
        );
        let rule_sets = report["rule_sets"].as_array().expect("the rule sets");
        assert_eq!(rule_sets.len(), 6, "{name}");
        for rule_set in rule_sets {
            let id = &rule_set["id"];
            assert_eq!(rule_set["verdict"], verdict, "{name} {id}");
            if verdict == "fail" {
                let failures = rule_set["failures"].as_array().expect("the failures");
                assert_eq!(failures.len(), 1, "{name} {id}");
                assert_eq!(failures[0]["kind"], "luminance_flash", "{name} {id}");
            }
            let filled_in = rule_set["interpretations"]
                .as_array()
                .expect("the interpretations")
                .iter()
                .find(|interpretation| interpretation["id"] == "colour-without-a-tag")
                .unwrap_or_else(|| panic!("{name} {id} does not name the filled-in colours"));
            assert_eq!(
                filled_in["record"],
                "docs/adr/0562-an-animated-image-without-colour-tags-is-read-as-srgb.md",
                "{name} {id}"
            );
        }
    }
}

#[test]
fn cinema_white_p3_sdr_and_pq_report_their_independent_tags() {
    let directory = scratch("cinema_white_p3_sdr_and_pq_report_their_independent_tags");
    for (name, transfer, range) in [
        ("ffv1-dci-p3-sdr.mkv", "bt709", "limited"),
        ("ffv1-dci-p3-pq.mkv", "smpte2084", "full"),
    ] {
        let html = directory.join(format!("{name}.html"));
        let json = directory.join(format!("{name}.json"));
        let output = seizurecheck([
            "--json".as_ref(),
            json.as_os_str(),
            "--html".as_ref(),
            html.as_os_str(),
            fixture(name).as_os_str(),
        ]);
        assert_eq!(output.status.code(), Some(0), "{name}: {}", stderr(&output));
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&json).expect("JSON report"))
                .expect("valid JSON");
        assert_eq!(
            report["video"]["colour"],
            serde_json::json!({
                "primaries": "smpte431", "transfer": transfer, "matrix": "bt709", "range": range,
            }),
            "{name}"
        );
        assert_eq!(
            support::rule_set(&report, "wcag-2-2-sc-2-3-1")["verdict"],
            "pass"
        );
        let html = std::fs::read_to_string(&html).expect("HTML report");
        assert!(html.contains("smpte431"), "{name}");
        assert!(html.contains(transfer), "{name}");
    }
}

#[test]
fn cinema_white_p3_hlg_gets_no_verdict_or_fresh_report() {
    let directory = scratch("cinema_white_p3_hlg_gets_no_verdict_or_fresh_report");
    let json = directory.join("report.json");
    let html = directory.join("report.html");
    assert!(!json.exists());
    assert!(!html.exists());
    let output = seizurecheck([
        "--json".as_ref(),
        json.as_os_str(),
        "--html".as_ref(),
        html.as_os_str(),
        fixture("ffv1-dci-p3-hlg.mkv").as_os_str(),
    ]);
    assert_refused(&output);
    assert!(stderr(&output).contains(
        "cannot analyse colour combination \"smpte431/arib-std-b67\": a supported display model is required"
    ), "{}", stderr(&output));
    assert!(!json.exists());
    assert!(!html.exists());
    let stdout_json = seizurecheck([
        "--json".as_ref(),
        "-".as_ref(),
        fixture("ffv1-dci-p3-hlg.mkv").as_os_str(),
    ]);
    assert_refused(&stdout_json);
    assert!(stderr(&stdout_json).contains("smpte431/arib-std-b67"));
}

#[test]
fn bt2020_constant_reports_its_matrix_and_independent_tags() {
    let directory = scratch("bt2020_constant_reports_its_matrix_and_independent_tags");
    for (name, range) in [
        ("ffv1-bt2020-cl-10-tv-trc1.mkv", "limited"),
        ("ffv1-bt2020-cl-12-pc-trc15.mkv", "full"),
    ] {
        let html = directory.join(format!("{name}.html"));
        let output = seizurecheck([
            "--rule-set".as_ref(),
            "wcag-2-2-sc-2-3-1".as_ref(),
            "--json".as_ref(),
            "-".as_ref(),
            "--html".as_ref(),
            html.as_os_str(),
            fixture(name).as_os_str(),
        ]);
        assert_eq!(output.status.code(), Some(0), "{name}: {}", stderr(&output));
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            report["video"]["colour"],
            serde_json::json!({
                "primaries": "bt2020", "transfer": "bt709", "matrix": "bt2020c", "range": range,
            }),
            "{name}"
        );
        assert_eq!(
            support::rule_set(&report, "wcag-2-2-sc-2-3-1")["verdict"],
            "pass"
        );
        assert!(std::fs::read_to_string(html).unwrap().contains("bt2020c"));
    }
}

#[test]
fn bt2020_constant_unsupported_curves_get_no_verdict_or_report() {
    let directory = scratch("bt2020_constant_unsupported_curves_get_no_verdict_or_report");
    for (number, tag) in [
        (2, "not stated"),
        (4, "bt470m"),
        (5, "bt470bg"),
        (7, "smpte240m"),
        (13, "iec61966-2-1"),
        (16, "smpte2084"),
        (18, "arib-std-b67"),
    ] {
        let name = format!("ffv1-bt2020-cl-10-tv-trc{number}.mkv");
        let json = directory.join(format!("{number}.json"));
        let html = directory.join(format!("{number}.html"));
        let output = seizurecheck([
            "--json".as_ref(),
            json.as_os_str(),
            "--html".as_ref(),
            html.as_os_str(),
            fixture(&name).as_os_str(),
        ]);
        assert_refused(&output);
        assert!(stderr(&output).contains(&format!(
            "cannot decode constant-luminance transfer \"{tag}\": expected bt709, smpte170m, bt2020-10 or bt2020-12"
        )), "{name}: {}", stderr(&output));
        assert!(!json.exists());
        assert!(!html.exists());
    }
}
