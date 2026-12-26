//! The `Analyzer` itself: what it refuses, what a failure reports, and which
//! interpretations a verdict lists.

use std::path::Path;

use seizurecheck_core::analysis::{
    Analysis, AnalysisError, Analyzer, Bounds, Failure, FrameTime, NotChecked, ParallelAnalyzer,
    ParallelOptions, Verdict,
};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameError, FrameFormat, Pixels, TimeBase,
    Timestamp,
};
use seizurecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, OFCOM_ANNEX_1, RULE_SETS, RuleSet, RuleSetId,
    TRACE_2024, WCAG_2_3_1,
};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::ColourEncoding;

use crate::support::{
    ALL_FAIL, ALL_PASS, BLACK, BROADCAST, Fail, Pass, Video, WHITE, WITHOUT_A_TIER, analyse,
    analyse_with_patterns, grey, interpretation_ids, toggling,
};

fn srgb_format(width: u32, height: u32) -> FrameFormat {
    FrameFormat {
        width,
        height,
        bit_depth: BitDepth::new(8).expect("8 bits"),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer: Transfer::Srgb,
            matrix: Matrix::Identity,
            range: Range::Full,
        },
        field_order: FieldOrder::Progressive,
    }
}

fn time(pts: i64, frames_per_second: u32) -> Timestamp {
    Timestamp {
        pts,
        time_base: TimeBase::new(1, frames_per_second).expect("a time base"),
    }
}

/// A two by two frame of one 8-bit sRGB grey.
fn grey_frame(code: u16, timestamp: Timestamp) -> Frame {
    Frame::new(
        srgb_format(2, 2),
        timestamp,
        Pixels::PackedRgb(vec![code; 12]),
    )
    .expect("a valid frame")
}

fn analyzer() -> Analyzer {
    Analyzer::new(
        &WITHOUT_A_TIER,
        ViewingCondition::Default,
        srgb_format(2, 2),
    )
    .expect("sRGB content")
}

#[test]
fn pq_and_hlg_content_gets_a_verdict_under_every_rule_set() {
    for transfer in [Transfer::Pq, Transfer::Hlg] {
        let mut format = srgb_format(2, 2);
        format.bit_depth = BitDepth::new(10).expect("10 bits");
        format.colour.primaries = Primaries::Bt2020;
        format.colour.transfer = transfer;
        format.colour.range = Range::Narrow;
        let mut analyzer = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format)
            .expect("PQ and HLG have photometric models");
        let frame = Frame::new(format, time(0, 25), Pixels::PackedRgb(vec![552; 12]))
            .expect("a valid frame");
        analyzer.push(&frame).expect("the first frame");
        let analysis = analyzer.finish().expect("one frame");
        assert_eq!(analysis.results.len(), 6, "{transfer}");
        for result in &analysis.results {
            assert_eq!(result.verdict, Verdict::Pass, "{transfer}");
        }
    }
}

#[test]
fn a_format_without_pixels_is_refused() {
    let error = Analyzer::new(&RULE_SETS, ViewingCondition::Default, srgb_format(0, 2))
        .expect_err("no pixels");
    assert_eq!(error, AnalysisError::Format(FrameError::EmptyFrame));
}

#[test]
fn a_video_without_frames_gets_no_verdict() {
    assert_eq!(analyzer().finish(), Err(AnalysisError::NoFrames));
}

#[test]
fn a_single_frame_passes() {
    let mut analyzer = analyzer();
    analyzer
        .push(&grey_frame(255, time(0, 30)))
        .expect("the first frame");
    let analysis = analyzer.finish().expect("one frame");
    assert_eq!(analysis.frames, 1);
    assert_eq!(analysis.format, srgb_format(2, 2));
    for result in &analysis.results {
        assert_eq!(result.verdict, Verdict::Pass);
        assert_eq!(result.failures, []);
    }
}

#[test]
fn a_frame_of_another_format_is_refused() {
    let mut analyzer = analyzer();
    analyzer
        .push(&grey_frame(0, time(0, 30)))
        .expect("the first frame");
    let other = Frame::new(
        srgb_format(4, 1),
        time(1, 30),
        Pixels::PackedRgb(vec![0; 12]),
    )
    .expect("a valid frame");
    assert_eq!(
        analyzer.push(&other),
        Err(AnalysisError::FormatChanged { frame: 1 })
    );
}

#[test]
fn an_analysis_whose_threads_did_not_start_says_why() {
    let error = AnalysisError::ThreadsNotStarted {
        reason: "Resource temporarily unavailable (os error 11)".to_owned(),
    };
    assert_eq!(
        error.to_string(),
        "the system did not start the threads for the analysis: Resource temporarily unavailable \
         (os error 11)"
    );
}

#[test]
fn a_message_counts_the_refused_frame_from_1() {
    for (error, words) in [
        (
            AnalysisError::FormatChanged { frame: 0 },
            "frame 1 has another size",
        ),
        (
            AnalysisError::TimeBaseChanged { frame: 0 },
            "frame 1 has another time base",
        ),
        (
            AnalysisError::TimestampNotIncreasing { frame: 0 },
            "the timestamp of frame 1 is not after",
        ),
    ] {
        assert!(error.to_string().starts_with(words), "{error}");
    }
}

#[test]
fn a_timestamp_that_does_not_rise_is_refused() {
    let mut analyzer = analyzer();
    analyzer
        .push(&grey_frame(0, time(5, 30)))
        .expect("the first frame");
    assert_eq!(
        analyzer.push(&grey_frame(0, time(5, 30))),
        Err(AnalysisError::TimestampNotIncreasing { frame: 1 })
    );
    assert_eq!(
        analyzer.push(&grey_frame(0, time(4, 30))),
        Err(AnalysisError::TimestampNotIncreasing { frame: 1 })
    );
    // A refused frame changes nothing: the next frame in order is frame 1.
    analyzer
        .push(&grey_frame(0, time(6, 30)))
        .expect("a later frame");
    assert_eq!(analyzer.finish().expect("two frames").frames, 2);
}

#[test]
fn another_time_base_is_refused() {
    let mut analyzer = analyzer();
    analyzer
        .push(&grey_frame(0, time(0, 30)))
        .expect("the first frame");
    assert_eq!(
        analyzer.push(&grey_frame(0, time(1, 25))),
        Err(AnalysisError::TimeBaseChanged { frame: 1 })
    );
}

#[test]
fn timestamps_at_both_ends_of_their_range_are_analysed() {
    let time_base = TimeBase::new(u32::MAX, 1).expect("a time base");
    let mut analyzer = analyzer();
    for (code, pts) in [(0, i64::MIN), (255, 0), (0, i64::MAX)] {
        analyzer
            .push(&grey_frame(code, Timestamp { pts, time_base }))
            .expect("rising timestamps");
    }
    let analysis = analyzer.finish().expect("three frames");
    assert_eq!(analysis.frames, 3);
    assert_eq!(analysis.results[0].verdict, Verdict::Pass);
}

/// Six by five pixels at 30 frames per second. The first eight pixels, all
/// of row 0 and two of row 1, change at the given frames.
fn eight_of_thirty_pixels(changes: &[usize], frames: usize) -> Video {
    Video {
        width: 6,
        height: 5,
        bit_depth: 8,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate: (30, 1),
        background: BLACK,
        area_pixels: 8,
        colours: toggling(BLACK, WHITE, changes, frames),
    }
}

fn frame_at(frame: u64) -> FrameTime {
    FrameTime {
        frame,
        timestamp: time(i64::try_from(frame).expect("a small frame number"), 30),
    }
}

#[test]
fn a_failure_says_when_where_and_how_much() {
    // The seventh transition is at frame 8. The first, at frame 2, is one
    // second old at frame 32, so frame 31 is the last with seven in a second.
    let video = eight_of_thirty_pixels(&[2, 3, 4, 5, 6, 7, 8], 60);
    let analysis = analyse(&video.definition(), &BROADCAST);
    assert_eq!(analysis.frames, 60);
    let clauses = ["Annex 1, Guideline 1", "Annex 1, paragraph 3.1.1", "5.2.1"];
    for (result, clause) in analysis.results.iter().zip(clauses) {
        assert_eq!(result.verdict, Verdict::Fail);
        let [failure] = result.failures[..] else {
            panic!("one failure expected, found {:?}", result.failures);
        };
        let Failure {
            kind,
            clause: broken,
            start,
            end,
            transitions,
            area_pixels,
            region_pixels,
            bounds,
            window,
            ..
        } = failure;
        assert_eq!(kind, FlashKind::Luminance);
        assert_eq!(broken, clause);
        assert_eq!(start, frame_at(8));
        assert_eq!(end, frame_at(31));
        assert_eq!(transitions, 7);
        assert_eq!(area_pixels, 8);
        assert_eq!(region_pixels, 30);
        assert_eq!(
            bounds,
            Bounds {
                left: 0,
                top: 0,
                right: 6,
                bottom: 2,
            }
        );
        // These rule sets measure the whole frame.
        assert_eq!(window, None);
        assert_eq!(result.window, None);
    }
}

#[test]
fn flashing_that_stops_and_starts_again_is_two_failures() {
    let changes = [2, 3, 4, 5, 6, 7, 8, 102, 103, 104, 105, 106, 107, 108];
    let video = eight_of_thirty_pixels(&changes, 150);
    let analysis = analyse(&video.definition(), &[OFCOM_ANNEX_1]);
    let spans: Vec<(u64, u64)> = analysis.results[0]
        .failures
        .iter()
        .map(|failure| (failure.start.frame, failure.end.frame))
        .collect();
    assert_eq!(spans, [(8, 31), (108, 131)]);
}

#[test]
fn a_failure_that_lasts_to_the_end_of_the_video_is_reported() {
    let video = eight_of_thirty_pixels(&[2, 3, 4, 5, 6, 7, 8], 10);
    let analysis = analyse(&video.definition(), &[ITU_R_BT1702_3]);
    let [failure] = analysis.results[0].failures[..] else {
        panic!("one failure expected");
    };
    assert_eq!((failure.start.frame, failure.end.frame), (8, 9));
}

#[test]
fn results_come_in_the_order_the_rule_sets_were_selected() {
    let video = Video::full_frame((30, 1), vec![BLACK; 3]);
    // With the pattern rules, so that each result carries the rule set as it was selected.
    let analysis = analyse_with_patterns(&video.definition(), &[ISO_9241_391, ITU_R_BT1702_3]);
    let ids: Vec<RuleSetId> = analysis
        .results
        .iter()
        .map(|result| result.rule_set.id)
        .collect();
    assert_eq!(ids, [RuleSetId::Iso9241_391, RuleSetId::ItuRBt1702]);
    assert_eq!(
        analysis
            .result(RuleSetId::ItuRBt1702)
            .map(|result| result.rule_set),
        Some(ITU_R_BT1702_3)
    );
    assert!(analysis.result(RuleSetId::OfcomAnnex1).is_none());
}

#[test]
fn a_verdict_lists_the_interpretations_it_relied_on() {
    let video = Video::full_frame((30, 1), vec![BLACK; 3]);
    assert_eq!(
        interpretation_ids(&video, &ITU_R_BT1702_3),
        [
            "srgb-content-on-a-200-cd-m2-screen",
            "guideline-1-decides-the-bright-image-boundary",
            "transitions-within-66-ms-or-between-turning-points",
            "red-transitions-run-between-turning-points",
            "runs-in-a-half-open-second",
            "pacing-follows-from-the-count",
            "flash-area-is-counted-per-pixel",
            "the-whole-frame-is-analysed",
            "red-flash-by-the-iso-definition",
            "red-on-linear-light-counted-apart",
        ]
    );
    // Ofcom has no rule for bright images, and reads its 9 frames as a time.
    assert_eq!(
        interpretation_ids(&video, &OFCOM_ANNEX_1),
        [
            "srgb-content-on-a-200-cd-m2-screen",
            "transitions-within-66-ms-or-between-turning-points",
            "red-transitions-run-between-turning-points",
            "runs-in-a-half-open-second",
            "ofcom-pacing-follows-from-the-count",
            "nine-frames-are-360-ms",
            "flash-area-is-counted-per-pixel",
            "the-whole-frame-is-analysed",
            "red-flash-by-the-iso-definition",
            "red-on-linear-light-counted-apart",
        ]
    );
    // ISO 9241-391 has no pacing allowance, and the red flash definition is
    // its own.
    assert_eq!(
        interpretation_ids(&video, &ISO_9241_391),
        [
            "srgb-content-on-a-200-cd-m2-screen",
            "transitions-within-66-ms-or-between-turning-points",
            "red-transitions-run-between-turning-points",
            "runs-in-a-half-open-second",
            "flash-area-is-counted-per-pixel",
            "the-whole-frame-is-analysed",
            "red-on-linear-light-counted-apart",
        ]
    );
    // WCAG and the Trace Center 2024 proposal define their limits on sRGB
    // content and measure windows of the frame.
    assert_eq!(
        interpretation_ids(&video, &WCAG_2_3_1),
        [
            "red-transition-within-66-ms",
            "luminance-extrema-ignore-subcritical-reversals",
            "runs-in-a-half-open-second",
            "wcag-concurrent-flash-area",
            "window-scales-with-the-frame",
            "red-on-linear-light-counted-apart",
        ]
    );
    assert_eq!(
        interpretation_ids(&video, &TRACE_2024),
        [
            "transition-within-66-ms",
            "runs-in-a-half-open-second",
            "transitions-pass-a-synchrony-gate",
            "window-scales-with-the-frame",
            "red-on-linear-light-counted-apart",
        ]
    );
}

#[test]
fn sdr_video_lists_the_display_each_rule_set_assumes() {
    let mut video = Video::full_frame((25, 1), vec![grey(16); 3]);
    video.colour_encoding = ColourEncoding::Bt709Video;
    assert_eq!(
        interpretation_ids(&video, &ITU_R_BT1702_3)[0],
        "sdr-video-on-a-bt1886-display"
    );
    assert_eq!(
        interpretation_ids(&video, &OFCOM_ANNEX_1)[0],
        "sdr-video-on-the-ofcom-table"
    );
    assert_eq!(
        interpretation_ids(&video, &ISO_9241_391)[0],
        "sdr-video-on-the-ofcom-table"
    );
    assert_eq!(
        interpretation_ids(&video, &WCAG_2_3_1)[0],
        "sdr-video-on-a-bt1886-display"
    );
    // The proposal names the BT.1886 display for SDR television itself, but not that a file
    // with a television transfer function is SDR television.
    assert_eq!(
        interpretation_ids(&video, &TRACE_2024)[0],
        "sdr-video-is-television-on-a-bt1886-display"
    );
}

/// The interpretations of an HDR verdict: the PQ or HLG display under every
/// rule set, the HDR limits Ofcom and ISO take from ITU-R for lack of a rule
/// of their own, and the HDR limits WCAG's Understanding page gives.
#[test]
fn hdr_content_lists_its_display_and_the_hdr_rule_of_each_rule_set() {
    for (encoding, display) in [
        (ColourEncoding::Bt2100Pq, "pq-at-its-absolute-luminance"),
        (ColourEncoding::Bt2100Hlg, "hlg-on-a-1000-cd-m2-display"),
    ] {
        let mut video = Video::full_frame((25, 1), vec![grey(64); 3]);
        video.bit_depth = 10;
        video.background = grey(64);
        video.colour_encoding = encoding;
        let ids = |rule_set| interpretation_ids(&video, &rule_set);
        assert_eq!(
            ids(ITU_R_BT1702_3)[..3],
            [
                display,
                "guideline-1-decides-the-bright-image-boundary",
                "transitions-within-66-ms-or-between-turning-points"
            ]
        );
        assert_eq!(ids(TRACE_2024)[..2], [display, "transition-within-66-ms"]);
        for rule_set in [OFCOM_ANNEX_1, ISO_9241_391] {
            assert_eq!(
                ids(rule_set)[..3],
                [
                    display,
                    "hdr-limits-from-itu-r",
                    "transitions-within-66-ms-or-between-turning-points"
                ]
            );
        }
        assert_eq!(
            ids(WCAG_2_3_1)[..3],
            [
                display,
                "hdr-limits-of-the-understanding-page",
                "red-transition-within-66-ms"
            ]
        );
        for rule_set in RULE_SETS {
            for sdr in [
                "srgb-content-on-a-200-cd-m2-screen",
                "sdr-video-on-a-bt1886-display",
                "sdr-video-is-television-on-a-bt1886-display",
                "sdr-video-on-the-ofcom-table",
                "gamma-2-2-content-on-a-gamma-2-2-display",
                "gamma-2-2-content-on-the-ofcom-table",
                "gamma-2-8-content-on-a-gamma-2-8-display",
                "gamma-2-8-content-on-the-ofcom-table",
                "png-gamma-content-on-a-power-of-its-gamma",
            ] {
                assert!(!ids(rule_set).contains(&sdr), "{}", rule_set.standard);
            }
        }
    }
}

#[test]
fn wcag_red_results_disclose_the_retained_trajectory_limits() {
    // Both a pass and a red-only failure need the note. A pass is not evidence
    // that the uncomputed duration-independent colour path would also pass.
    let videos = [
        (Video::full_frame((30, 1), vec![BLACK; 40]), Pass),
        (
            Video::full_frame(
                (30, 1),
                toggling(
                    crate::red::CYAN,
                    crate::red::JUST_RED,
                    &[2, 3, 4, 5, 6, 7, 8],
                    40,
                ),
            ),
            Fail,
        ),
    ];
    for (video, expected) in videos {
        let analysis = analyse(&video.definition(), &RULE_SETS);
        let result = analysis.result(RuleSetId::Wcag2_3_1).expect("WCAG result");
        assert_eq!(result.verdict, expected);
        assert!(
            result
                .failures
                .iter()
                .all(|failure| failure.kind == FlashKind::Red)
        );
        let note = result
            .interpretations
            .iter()
            .find(|note| note.id == "red-transition-within-66-ms")
            .expect("WCAG red interpretation");
        for disclosure in [
            "borrowed 66 ms limit",
            "exactly one saturated-red endpoint",
            "entering or leaving saturated red",
            "successive extrema of one linear-light RGB component",
            "successive turning points of the red share R/(R+G+B)",
            "Colours passed on the way to that turning point are not compared",
            "In the other, it changes nothing. The larger count decides.",
        ] {
            assert!(
                note.summary.contains(disclosure),
                "missing {disclosure}: {}",
                note.summary
            );
        }
        assert_eq!(
            note.record,
            "docs/adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md"
        );
        for other in analysis
            .results
            .iter()
            .filter(|other| other.rule_set.id != RuleSetId::Wcag2_3_1)
        {
            assert!(
                !other
                    .interpretations
                    .iter()
                    .any(|note| note.id == "red-transition-within-66-ms")
            );
        }
    }
}

#[test]
fn a_wcag_luminance_failure_does_not_name_the_red_transition_reading() {
    // `red-transition-within-66-ms` can decide red flash failures only, and
    // its lenient reading is not evaluated. A WCAG luminance failure must
    // therefore name it in neither list, while a red flash failure names it
    // among the readings not evaluated for it.
    let luminance = Video::full_frame((30, 1), toggling(BLACK, WHITE, &[2, 3, 4, 5, 6, 7, 8], 40));
    let red = Video::full_frame(
        (30, 1),
        toggling(
            crate::red::CYAN,
            crate::red::JUST_RED,
            &[2, 3, 4, 5, 6, 7, 8],
            40,
        ),
    );
    for (video, kind, not_evaluated) in [
        (luminance, FlashKind::Luminance, false),
        (red, FlashKind::Red, true),
    ] {
        let analysis = analyse(&video.definition(), &[WCAG_2_3_1]);
        let result = &analysis.results[0];
        assert_eq!(result.verdict, Verdict::Fail);
        assert!(!result.failures.is_empty(), "a {kind:?} failure expected");
        for failure in &result.failures {
            assert_eq!(failure.kind, kind);
            assert!(
                !result
                    .evaluated_for_flash(failure)
                    .any(|reading| reading.id == "red-transition-within-66-ms"),
                "a {kind:?} failure names the red reading as evaluated"
            );
            assert_eq!(
                result
                    .not_evaluated_for_flash(failure)
                    .any(|reading| reading.id == "red-transition-within-66-ms"),
                not_evaluated,
                "a {kind:?} failure names the red reading as not evaluated"
            );
        }
    }
}

#[test]
fn frames_further_apart_than_66_ms_rest_on_no_reading_of_their_own() {
    // The 66 ms start at the first frame that shows a change, so a change
    // between two frames takes no time at any frame rate, and one reading
    // covers a video at 10 frames per second and one at 30.
    let slow = Video::full_frame((10, 1), vec![BLACK; 3]);
    let usual = Video::full_frame((30, 1), vec![BLACK; 3]);
    for rule_set in RULE_SETS {
        let ids = interpretation_ids(&slow, &rule_set);
        let reading = match rule_set.id {
            RuleSetId::Wcag2_3_1 => "red-transition-within-66-ms",
            RuleSetId::Trace2024 => "transition-within-66-ms",
            _ => "red-transitions-run-between-turning-points",
        };
        assert!(ids.contains(&reading), "{}", rule_set.standard);
        assert_eq!(ids, interpretation_ids(&usual, &rule_set));
    }
}

#[test]
fn every_interpretation_names_a_decision_record_of_the_repository() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rule_set in RULE_SETS {
        for interpretation in rule_set.interpretations {
            assert!(
                interpretation.record.starts_with("docs/adr/"),
                "{}",
                interpretation.record
            );
            assert!(
                repository.join(interpretation.record).is_file(),
                "{} does not exist",
                interpretation.record
            );
            assert_ne!(interpretation.summary, "");
        }
    }
}

#[test]
fn y_cb_cr_frames_are_converted_and_analysed() {
    // 4:2:0 BT.709 video, narrow range: luma alternates between black and
    // white with neutral chroma, seven changes in a row.
    let format = FrameFormat {
        width: 4,
        height: 2,
        bit_depth: BitDepth::new(8).expect("8 bits"),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer: Transfer::SdrVideo,
            matrix: Matrix::Bt709,
            range: Range::Narrow,
        },
        field_order: FieldOrder::Progressive,
    };
    let mut analyzer =
        Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("SDR video");
    for pts in 0..9 {
        let luma = if pts % 2 == 0 { 16 } else { 235 };
        let pixels = Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs420,
            y: vec![luma; 8],
            cb: vec![128; 2],
            cr: vec![128; 2],
        };
        let frame = Frame::new(format, time(pts, 25), pixels).expect("a valid frame");
        analyzer.push(&frame).expect("frames in order");
    }
    let verdicts: Vec<Verdict> = analyzer
        .finish()
        .expect("nine frames")
        .results
        .iter()
        .map(|result| result.verdict)
        .collect();
    // Under the NHK/JBA guideline the changes are scene changes.
    assert_eq!(verdicts, [Fail; 6]);
}

fn sdr_video_format() -> FrameFormat {
    FrameFormat {
        colour: ColourDescription {
            transfer: Transfer::SdrVideo,
            range: Range::Narrow,
            ..srgb_format(2, 2).colour
        },
        ..srgb_format(2, 2)
    }
}

/// The photometry stages, then the detection and counting stages for
/// luminance transitions.
fn stage_counts(rule_sets: &[RuleSet], format: FrameFormat) -> (usize, usize, usize) {
    let stages = Analyzer::new(rule_sets, ViewingCondition::Default, format)
        .expect("content with a photometric model")
        .stages();
    (stages.luminance, stages.detection, stages.counting)
}

/// The detection and counting stages for red transitions.
fn red_stage_counts(rule_sets: &[RuleSet], format: FrameFormat) -> (usize, usize) {
    let stages = Analyzer::new(rule_sets, ViewingCondition::Default, format)
        .expect("content with a photometric model")
        .stages();
    (stages.red_detection, stages.red_counting)
}

#[test]
fn rule_sets_with_equal_limits_share_their_stages() {
    // sRGB content has one photometric model. ITU-R, Ofcom, ISO and WCAG
    // share a critical difference and track turning points, so they detect
    // together. ITU-R, Ofcom and ISO also detect within 66 ms, together.
    // The Trace Center 2024 proposal adds a contrast rule for bright states
    // and keeps its 66 ms. ITU-R and Ofcom count together under each
    // reading, and ISO with them until frames come closer together than its
    // merge interval. The proposal merges fast flashes at its own interval
    // and has its gate, and WCAG drops fine patterns.
    assert_eq!(stage_counts(&WITHOUT_A_TIER, srgb_format(2, 2)), (1, 3, 4));
    assert_eq!(stage_counts(&BROADCAST, srgb_format(2, 2)), (1, 2, 2));
    assert_eq!(
        stage_counts(&[ITU_R_BT1702_3, WCAG_2_3_1], srgb_format(2, 2)),
        (1, 2, 3)
    );
    assert_eq!(
        stage_counts(&[ITU_R_BT1702_3, OFCOM_ANNEX_1], srgb_format(2, 2)),
        (1, 2, 2)
    );
    assert_eq!(stage_counts(&[ISO_9241_391], srgb_format(2, 2)), (1, 2, 2));
    assert_eq!(
        stage_counts(&[OFCOM_ANNEX_1, OFCOM_ANNEX_1], srgb_format(2, 2)),
        (1, 2, 2)
    );
}

#[test]
fn sdr_video_is_measured_once_per_assumed_display() {
    // ITU-R, WCAG and the Trace Center 2024 proposal assume a BT.1886
    // display, Ofcom and ISO the Ofcom table. Ofcom and ISO share photometry,
    // detection and, until fast flashes can merge, counting, under each of
    // their two readings. ITU-R and WCAG share photometry and the detection
    // between turning points but count apart, ITU-R also detects within
    // 66 ms, and the proposal detects on its own.
    assert_eq!(stage_counts(&WITHOUT_A_TIER, sdr_video_format()), (2, 5, 6));
    assert_eq!(stage_counts(&BROADCAST, sdr_video_format()), (2, 4, 4));
    assert_eq!(
        stage_counts(&[OFCOM_ANNEX_1, ISO_9241_391], sdr_video_format()),
        (1, 2, 2)
    );
}

fn hdr_format(transfer: Transfer) -> FrameFormat {
    FrameFormat {
        bit_depth: BitDepth::new(10).expect("10 bits"),
        colour: ColourDescription {
            primaries: Primaries::Bt2020,
            transfer,
            matrix: Matrix::Identity,
            range: Range::Narrow,
        },
        ..srgb_format(2, 2)
    }
}

#[test]
fn hdr_content_is_measured_once_and_detected_per_contrast_rule() {
    // Every rule set measures PQ and HLG with the same model. ITU-R needs
    // more than 1/17 between bright states, and Ofcom and ISO take its rule,
    // so the three share one detection between turning points and one
    // within 66 ms, and a count for each. WCAG and the Trace proposal need
    // 1/17 or more: WCAG detects between turning points and the proposal
    // within 66 ms, each with its own count. Red detection does not depend
    // on the critical difference. This content is in BT.2020 primaries, so
    // the red rule runs under each of its two red tests (ADR 0334): twice
    // the four detection stages and nine counts of content in BT.709
    // primaries.
    for transfer in [Transfer::Pq, Transfer::Hlg] {
        assert_eq!(
            stage_counts(&WITHOUT_A_TIER, hdr_format(transfer)),
            (1, 4, 4)
        );
        assert_eq!(stage_counts(&BROADCAST, hdr_format(transfer)), (1, 2, 2));
        assert_eq!(
            stage_counts(&[WCAG_2_3_1, TRACE_2024], hdr_format(transfer)),
            (1, 2, 2)
        );
        assert_eq!(
            red_stage_counts(&WITHOUT_A_TIER, hdr_format(transfer)),
            (8, 18)
        );
    }
}

#[test]
fn red_transitions_share_their_stages_like_luminance_transitions() {
    // ITU-R, Ofcom, ISO and WCAG have one chromaticity distance, more than
    // 0.2. The Trace Center 2024 proposal counts 0.2 itself. Red transitions
    // are counted under the merge and admission rules of luminance
    // transitions, so the counting stages split the same way. The four
    // share a detection stage for each of the two readings of gradual red
    // changes. Each reading counts once per admission rule, area limit and
    // merge interval: once for WCAG, once for ITU-R and Ofcom together, and
    // once for ISO.
    assert_eq!(red_stage_counts(&WITHOUT_A_TIER, srgb_format(2, 2)), (4, 9));
    assert_eq!(red_stage_counts(&BROADCAST, srgb_format(2, 2)), (3, 5));
    assert_eq!(
        red_stage_counts(&[ITU_R_BT1702_3, WCAG_2_3_1], srgb_format(2, 2)),
        (3, 6)
    );
    assert_eq!(
        red_stage_counts(&[ITU_R_BT1702_3, OFCOM_ANNEX_1], srgb_format(2, 2)),
        (3, 3)
    );
    assert_eq!(red_stage_counts(&[ISO_9241_391], srgb_format(2, 2)), (3, 3));
    // The red share and the chromaticity depend on the assumed display.
    assert_eq!(
        red_stage_counts(&WITHOUT_A_TIER, sdr_video_format()),
        (7, 12)
    );
    assert_eq!(red_stage_counts(&BROADCAST, sdr_video_format()), (6, 8));
    assert_eq!(
        red_stage_counts(&[OFCOM_ANNEX_1, ISO_9241_391], sdr_video_format()),
        (3, 5)
    );
}

/// The counting stages for luminance and for red transitions of an
/// analysis of ITU-R, Ofcom and ISO after frames of one grey shown at the
/// given milliseconds.
fn counting_stages_after_frames_at(milliseconds: &[i64]) -> (usize, usize) {
    let mut analyzer = Analyzer::new(&BROADCAST, ViewingCondition::Default, srgb_format(2, 2))
        .expect("sRGB content");
    for &at in milliseconds {
        analyzer
            .push(&grey_frame(100, time(at, 1_000)))
            .expect("frames in order");
    }
    let stages = analyzer.stages();
    (stages.counting, stages.red_counting)
}

#[test]
fn iso_counts_apart_from_the_first_frame_that_comes_within_its_merge_interval() {
    // ISO merges fast flashes within 1/65 s, 15.4 ms. A run can only merge
    // into one at least that recent, so while frames are further apart than
    // that, ISO's runs are those of ITU-R and Ofcom, and the three count
    // together, once between turning points and once within 66 ms. The two
    // counts of gradual red changes of each rule set are ITU-R's and Ofcom's
    // together and ISO's apart, from the first frame.
    assert_eq!(counting_stages_after_frames_at(&[0, 16, 32, 48]), (2, 5));
    // From the first frame within 15.4 ms of the one before, ISO counts on
    // its own under each reading, starting from the runs counted together so
    // far.
    assert_eq!(counting_stages_after_frames_at(&[0, 16, 31]), (4, 6));
    assert_eq!(counting_stages_after_frames_at(&[0, 15]), (4, 6));
}

/// The command warns of the memory of a count of its own when two frames are as close as the analysis
/// says. A warning at another distance would come for nothing, or not at all.
#[test]
fn iso_counts_apart_from_the_frames_as_close_as_the_analysis_says() {
    // At 13,000 ticks a second, 1/65 s is 200 ticks.
    for (ticks, apart) in [(200, true), (201, false)] {
        let mut analyzer = ParallelAnalyzer::with_options(
            &BROADCAST,
            ViewingCondition::Default,
            srgb_format(2, 2),
            ParallelOptions::default(),
        )
        .expect("sRGB content");
        let until = analyzer.shares_a_count_until().expect("a shared count");
        let (first, second) = (time(0, 13_000), time(ticks, 13_000));
        assert_eq!(until.reaches(first, second), apart, "{ticks} ticks");
        analyzer
            .feed(|offer| {
                offer(grey_frame(100, first), Some(second)).expect("the first frame");
                offer(grey_frame(100, second), None).expect("the second frame");
            })
            .expect("a feed");
        let still_shared = (!apart).then_some(until);
        assert_eq!(
            analyzer.shares_a_count_until(),
            still_shared,
            "{ticks} ticks"
        );
    }
}

#[test]
fn iso_finds_what_it_finds_alone_also_when_it_starts_to_count_apart_late() {
    // Black and white frames 16 ms apart, then three 5 ms apart: ISO merges
    // the fast ones, ITU-R and Ofcom count each of them.
    let mut at = 0;
    let frames: Vec<(u16, i64)> = (0..14)
        .map(|frame| {
            at += if (8..11).contains(&frame) { 5 } else { 16 };
            (if frame % 2 == 0 { 0 } else { 255 }, at)
        })
        .collect();
    let results_of = |rule_sets: &[RuleSet]| {
        let mut analyzer = Analyzer::new(rule_sets, ViewingCondition::Default, srgb_format(2, 2))
            .expect("sRGB content");
        for &(code, at) in &frames {
            analyzer
                .push(&grey_frame(code, time(at, 1_000)))
                .expect("frames in order");
        }
        analyzer.finish().expect("frames")
    };
    let together = results_of(&BROADCAST);
    for (index, rule_set) in BROADCAST.iter().enumerate() {
        assert_eq!(together.results[index], results_of(&[*rule_set]).results[0]);
    }
    let iso = &together.results[2];
    assert!(
        iso.interpretations
            .iter()
            .any(|interpretation| interpretation.id == "fast-flashes-merge"),
        "{:?}",
        iso.interpretations
    );
}

/// The analysis of two by two frames of one grey each, shown at the given
/// milliseconds.
fn analysis_of_frames_at(frames: &[(u16, i64)]) -> Analysis {
    let mut analyzer = analyzer();
    for &(code, milliseconds) in frames {
        analyzer
            .push(&grey_frame(code, time(milliseconds, 1_000)))
            .expect("frames in order");
    }
    analyzer.finish().expect("at least one frame")
}

fn verdicts_of_frames_at(frames: &[(u16, i64)]) -> Vec<Verdict> {
    analysis_of_frames_at(frames)
        .results
        .iter()
        .map(|result| result.verdict)
        .collect()
}

/// Four rises from grey 108 over grey 126 to grey 142, with a fall back in
/// one frame between them. The greys are 30.0, 41.7 and 54.1 cd/m2: each
/// step is below 20 cd/m2 and the two together are above it. Grey 126 is
/// shown `first_ms` after the start of a rise and grey 142 `top_ms` after
/// grey 126.
fn rises_over_two_frames(first_ms: i64, top_ms: i64) -> Vec<(u16, i64)> {
    // The start of the next rise comes this many ms after grey 142.
    const FALL_MS: i64 = 33;
    (0..4)
        .flat_map(|rise| {
            let start = rise * (first_ms + top_ms + FALL_MS);
            [
                (108, start),
                (126, start + first_ms),
                (142, start + first_ms + top_ms),
            ]
        })
        .collect()
}

#[test]
fn a_rise_that_takes_exactly_66_ms_from_its_first_frame_is_a_transition() {
    // Four rises and the three falls between them, within 495 ms.
    assert_eq!(
        verdicts_of_frames_at(&rises_over_two_frames(33, 66)),
        ALL_FAIL
    );
}

#[test]
fn under_the_proposal_a_rise_that_takes_67_ms_from_its_first_frame_is_no_transition() {
    // Only the falls are left, and falls alone are one run. The other rule
    // sets count the rise between turning points.
    assert_eq!(
        verdicts_of_frames_at(&rises_over_two_frames(33, 67)),
        [Fail, Fail, Fail, Fail, Pass]
    );
}

#[test]
fn a_change_after_a_pause_longer_than_the_counting_window_still_counts() {
    // A still picture for two seconds, then a change at every frame. The
    // change that ends the pause is the first of seven within 600 ms.
    let seven_changes = [
        (0, 0),
        (255, 2_000),
        (0, 2_100),
        (255, 2_200),
        (0, 2_300),
        (255, 2_400),
        (0, 2_500),
        (255, 2_600),
    ];
    assert_eq!(verdicts_of_frames_at(&seven_changes), ALL_FAIL);
    // Without the last frame there are six.
    assert_eq!(verdicts_of_frames_at(&seven_changes[..7]), ALL_PASS);
}

#[test]
fn every_report_names_flashes_on_a_moving_object_as_not_checked() {
    assert_eq!(
        seizurecheck_core::analysis::not_checked(false)
            .into_iter()
            .map(NotChecked::in_words)
            .collect::<Vec<_>>(),
        ["some flashes on an object that moves across the picture"]
    );
}

#[test]
fn a_report_of_interlaced_frames_also_names_flashes_between_their_fields() {
    assert_eq!(
        seizurecheck_core::analysis::not_checked(true)
            .into_iter()
            .map(NotChecked::in_words)
            .collect::<Vec<_>>(),
        [
            "some flashes on an object that moves across the picture",
            "flashes between the two fields of an interlaced frame"
        ]
    );
}

#[test]
fn cinema_white_p3_hlg_has_no_analysis_model() {
    let mut format = srgb_format(2, 2);
    format.colour.primaries = Primaries::P3Cinema;
    format.colour.transfer = Transfer::Hlg;
    for rules in [&RULE_SETS[..], &[][..]] {
        let error = Analyzer::new(rules, ViewingCondition::Default, format)
            .expect_err("cinema-white HLG has no adopted rendering model");
        assert_eq!(error, AnalysisError::HlgWithCinemaWhite);
        assert_eq!(
            error.to_string(),
            "cannot analyse colour combination \"smpte431/arib-std-b67\": a supported display model is required"
        );
    }
}

#[test]
fn cinema_white_p3_sdr_and_pq_get_a_verdict() {
    for transfer in [Transfer::Srgb, Transfer::SdrVideo, Transfer::Pq] {
        let mut format = srgb_format(2, 2);
        format.colour.primaries = Primaries::P3Cinema;
        format.colour.transfer = transfer;
        let mut analyzer = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format)
            .expect("an adopted display model");
        let frame = Frame::new(format, time(0, 25), Pixels::PackedRgb(vec![255; 12]))
            .expect("a valid frame");
        analyzer.push(&frame).expect("the first frame");
        let result = analyzer.finish().expect("one frame");
        assert_eq!(result.results.len(), 6);
        assert_eq!(result.format, format);
        for result in result.results {
            assert_eq!(result.verdict, Verdict::Pass);
        }
    }
}
