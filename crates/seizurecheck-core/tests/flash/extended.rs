//! The extended-flashing warning of ITU-R BT.1702-3, Ofcom and ISO 9241-391: flashing near the
//! limit for 80% of any five seconds draws a warning and leaves the verdict alone. A frame is near
//! the limit for luminance flashes or for red flashes when its pixels with four or more runs in
//! the last second cover more than the area limit, or its pixels over the count limit cover more
//! than 1.5% of the frame, see
//! `docs/adr/0448-extended-flashing-times-red-flashes-apart-from-luminance-flashes.md` and
//! `docs/adr/0472-extended-flashing-counts-small-areas-over-the-count-limit.md`.
//!
//! The tests sit on both sides of the 4 s, of the 5 s span, of the four runs, of the area limit
//! and of the 1.5%. The times and the runs are counted, so the tests of the 4 s, the 5 s span and
//! the four runs run at every rate of `FRAME_RATES`, on every kind of content, for luminance and
//! for red flashes, and once at variable frame times. The other tests change every 7 frames at
//! 30 frames per second, so once the first second has passed every second holds 4 or 5 runs: near
//! the limit of 6, never over it.

use seizurecheck_core::analysis::{Analysis, Analyzer, Verdict, WarningKind};
use seizurecheck_core::frame::{TimeBase, Timestamp};
use seizurecheck_core::rule_set::{
    ISO_9241_391, ITU_R_BT1702_3, OFCOM_ANNEX_1, RULE_SETS, RuleSet, RuleSetId,
};
use seizurecheck_core::viewing_condition::ViewingCondition;

use seizurecheck_testgen::{FRAME_RATES, FrameRate, PAL, THIRTY};

use crate::moving_flashes::video;
use crate::support::{
    AT_MILLISECONDS, BLACK, CONTENTS, Content, GREY, RED, Video, WHITE, analyse,
    analyse_at_milliseconds, at_milliseconds, block_showing, changing_at_milliseconds, grey,
    layered, mask, small_toggling, toggling,
};

/// A kind of flash: the two colours a change of `content` goes between for it.
type Flash = fn(Content) -> ([u16; 3], [u16; 3]);

/// Luminance flashes, then red flashes, which are no luminance flashes.
const FLASHES: [(&str, Flash); 2] = [("luminance", Content::luminance), ("red", Content::red)];

/// Frames per second of every video here.
const FPS: usize = 30;

/// The pixels of the 8 by 8 frame, a quarter of which is 16.
const OVER_A_QUARTER: usize = 17;
const A_QUARTER: usize = 16;

/// `area_pixels` of an 8 by 8 frame change every 7 frames up to frame `last_change`, then stay as
/// they are until the video has lasted `seconds`. From the fourth run at frame 28 to 8 frames after
/// the last change, every second holds four runs or more: `last_change - 19` frames near the limit
/// when the video lasts past that frame. One frame later the fourth change from the end is a second
/// old.
fn near_the_limit(area_pixels: usize, last_change: usize, seconds: usize) -> Analysis {
    changing_every(7, area_pixels, last_change, seconds * FPS)
}

/// `area_pixels` of an 8 by 8 frame change every `every` frames up to frame `last_change`, then
/// stay as they are until the video has `frames` frames. With 6 frames between changes, every
/// second from frame 24 to 11 frames after the last change holds four runs or more:
/// `last_change - 12` frames near the limit.
fn changing_every(every: usize, area_pixels: usize, last_change: usize, frames: usize) -> Analysis {
    let changes: Vec<usize> = (every..=last_change).step_by(every).collect();
    analyse(
        &small_toggling(area_pixels, &changes, frames).definition(),
        &RULE_SETS,
    )
}

/// The rule sets that pass with an extended-flashing warning, each with the clause it names.
fn warned(analysis: &Analysis) -> Vec<(RuleSetId, &'static str)> {
    for result in &analysis.results {
        assert_eq!(result.verdict, Verdict::Pass, "{:?}", result.rule_set.id);
        assert!(result.failures.is_empty(), "{:?}", result.rule_set.id);
    }
    analysis
        .results
        .iter()
        .flat_map(|result| {
            result
                .warnings
                .iter()
                .filter(|warning| warning.kind == WarningKind::ExtendedFlashing)
                .map(|warning| (result.rule_set.id, warning.clause))
        })
        .collect()
}

/// The three rule sets with the warning, in the order of `RULE_SETS`, for the tests that analyse
/// only those.
const WITH_THE_WARNING: [RuleSet; 3] = [ISO_9241_391, ITU_R_BT1702_3, OFCOM_ANNEX_1];

/// The three rule sets with a warning, each with the clause of its text that names extended
/// flashing.
const BROADCAST: [(RuleSetId, &str); 3] = [
    (RuleSetId::Iso9241_391, "5.2.4"),
    (RuleSetId::ItuRBt1702, "Annex 1, Guideline 1"),
    (RuleSetId::OfcomAnnex1, "Annex 1, paragraph 2"),
];

#[test]
fn six_seconds_of_flashing_near_the_limit_over_a_quarter_draw_a_warning() {
    assert_eq!(warned(&near_the_limit(OVER_A_QUARTER, 175, 6)), BROADCAST);
}

#[test]
fn four_seconds_of_flashing_near_the_limit_draw_no_warning() {
    // The video ends at frame 119, so only frames 28 to 119 are near the limit: 92 frames.
    assert_eq!(warned(&near_the_limit(OVER_A_QUARTER, 119, 4)), []);
}

/// `area_pixels` of an 8 by 8 frame of `content` change between the colours of `flash` at the
/// frames of `changes`, in a video of `frames` frames at `frame_rate`.
fn changing_at(
    area_pixels: usize,
    (content, flash): (Content, Flash),
    frame_rate: FrameRate,
    changes: &[usize],
    frames: usize,
) -> Analysis {
    let (first, other) = flash(content);
    let video = Video {
        width: 8,
        height: 8,
        area_pixels,
        ..Video::of(
            content,
            frame_rate.pair(),
            toggling(first, other, changes, frames),
        )
    };
    analyse(&video.definition(), &RULE_SETS)
}

/// Flashing on `area_pixels` near the limit for `near` frames in a video of
/// `frames` frames.
///
/// The pixels change every `(one_second - 1) / 4` frames: 5 at 24, 6 at 25,
/// 7 at 30, 12 at 50, 14 at 60 and 29 at 120 frames per second. So every second holds
/// four to six runs once the fourth has come, and the fourth comes at frame
/// `4 * every`, inside the first second. The frames are near the limit from
/// there until the fourth change from the end, at frame `x`, has been a
/// second old: frame `x + one_second` is the first that is not, so
/// `x + one_second - 4 * every` frames are near the limit. They end before
/// frame `five_seconds - 1` when `near` is `four_seconds`, so a video one
/// frame shorter than five seconds still holds them all.
fn near_the_limit_at(
    area_pixels: usize,
    content: (Content, Flash),
    frame_rate: FrameRate,
    near: usize,
    frames: usize,
) -> Analysis {
    let every = (frame_rate.one_second - 1) / 4;
    let x = near + 4 * every - frame_rate.one_second;
    let changes: Vec<usize> = (every..x)
        .step_by(every)
        .chain((0..4).map(|change| x + change * every))
        .collect();
    changing_at(area_pixels, content, frame_rate, &changes, frames)
}

#[test]
fn four_of_five_seconds_near_the_limit_draw_a_warning_and_one_frame_less_none() {
    for (kind, flash) in FLASHES {
        for content in CONTENTS {
            for frame_rate in FRAME_RATES {
                let at = format!("{kind} on {content:?} at {frame_rate:?}");
                let ten_seconds = 2 * frame_rate.five_seconds;
                let near = |frames| {
                    warned(&near_the_limit_at(
                        OVER_A_QUARTER,
                        (content, flash),
                        frame_rate,
                        frames,
                        ten_seconds,
                    ))
                };
                assert_eq!(near(frame_rate.four_seconds), BROADCAST, "{at}");
                assert_eq!(near(frame_rate.four_seconds - 1), [], "{at}");
            }
        }
    }
}

#[test]
fn a_video_of_five_seconds_has_a_span_to_warn_in_and_one_a_frame_shorter_none() {
    for (kind, flash) in FLASHES {
        for content in CONTENTS {
            for frame_rate in FRAME_RATES {
                let at = format!("{kind} on {content:?} at {frame_rate:?}");
                let lasting = |frames| {
                    warned(&near_the_limit_at(
                        OVER_A_QUARTER,
                        (content, flash),
                        frame_rate,
                        frame_rate.four_seconds,
                        frames,
                    ))
                };
                assert_eq!(lasting(frame_rate.five_seconds), BROADCAST, "{at}");
                assert_eq!(lasting(frame_rate.five_seconds - 1), [], "{at}");
            }
        }
    }
}

#[test]
fn three_runs_a_second_are_not_near_the_limit_at_any_frame_rate() {
    // A change every third of a second, rounded up to whole frames, for ten
    // seconds: no second holds four.
    for (kind, flash) in FLASHES {
        for content in CONTENTS {
            for frame_rate in FRAME_RATES {
                let every = frame_rate.one_second.div_ceil(3);
                let ten_seconds = 2 * frame_rate.five_seconds;
                let changes: Vec<usize> = (every..ten_seconds - every).step_by(every).collect();
                assert_eq!(
                    warned(&changing_at(
                        OVER_A_QUARTER,
                        (content, flash),
                        frame_rate,
                        &changes,
                        ten_seconds
                    )),
                    [],
                    "{kind} on {content:?} at {frame_rate:?}"
                );
            }
        }
    }
}

/// The analysis of an 8 by 8 frame of `content` whose first `OVER_A_QUARTER` pixels change
/// between the colours of `flash` at the milliseconds of `changes`, with frames also at
/// `also_at`, until `end`.
fn over_a_quarter_at_milliseconds(
    (content, flash): (Content, Flash),
    changes: &[i64],
    also_at: &[i64],
    end: i64,
) -> Analysis {
    let (colours, times) = changing_at_milliseconds(flash(content), changes, also_at, end);
    let video = Video {
        width: 8,
        height: 8,
        area_pixels: OVER_A_QUARTER,
        ..Video::of(content, AT_MILLISECONDS, colours)
    };
    analyse_at_milliseconds(&video.definition(), &times, &RULE_SETS)
}

#[test]
fn at_variable_frame_times_four_of_five_seconds_near_the_limit_draw_a_warning() {
    // A change every 250 ms from 250 ms on, the fourth at 1,000 ms. The
    // fourth from the end comes at `x` and leaves the second at `x + 1,000`,
    // where a frame begins: `x` ms near the limit. The frames between come
    // 17, 33 and 50 ms apart.
    for (kind, flash) in FLASHES {
        for content in CONTENTS {
            let near_for = |x: i64| {
                let changes: Vec<i64> = (250..x)
                    .step_by(250)
                    .chain((0..4).map(|change| x + change * 250))
                    .collect();
                warned(&over_a_quarter_at_milliseconds(
                    (content, flash),
                    &changes,
                    &[x + 1_000],
                    10_000,
                ))
            };
            assert_eq!(near_for(4_000), BROADCAST, "{kind} on {content:?}");
            assert_eq!(near_for(3_999), [], "{kind} on {content:?}");
        }
    }
}

#[test]
fn at_variable_frame_times_three_runs_a_second_are_not_near_the_limit() {
    // A change every 334 ms for ten seconds: four changes span 1,002 ms, so
    // no second holds four. The frames between come 17, 33 and 50 ms apart.
    let changes: Vec<i64> = (334..10_000).step_by(334).collect();
    for (kind, flash) in FLASHES {
        for content in CONTENTS {
            assert_eq!(
                warned(&over_a_quarter_at_milliseconds(
                    (content, flash),
                    &changes,
                    &[],
                    10_000
                )),
                [],
                "{kind} on {content:?}"
            );
        }
    }
}

#[test]
fn at_variable_frame_times_a_video_that_ends_at_five_seconds_has_a_span_to_warn_in() {
    // A change every 200 ms from 200 ms on, so the frames from 800 ms to the
    // end are near the limit. The last frame lasts as long as the time
    // between the last two, so the video ends at `2 * last - before`. The
    // frames before them come 17, 33 and 50 ms apart.
    let changes: Vec<i64> = (200..4_900).step_by(200).collect();
    for (kind, flash) in FLASHES {
        for content in CONTENTS {
            let ending_at = |before: i64, last: i64| {
                let (_, times) =
                    changing_at_milliseconds(flash(content), &changes, &[before], last);
                assert_eq!(
                    times[times.len() - 2..],
                    [before, last],
                    "the last two frames"
                );
                warned(&over_a_quarter_at_milliseconds(
                    (content, flash),
                    &changes,
                    &[before],
                    last,
                ))
            };
            assert_eq!(ending_at(4_966, 4_983), BROADCAST, "{kind} on {content:?}");
            assert_eq!(ending_at(4_967, 4_983), [], "{kind} on {content:?}");
        }
    }
}

#[test]
fn a_last_frame_held_until_five_seconds_gives_the_video_a_span_to_warn_in() {
    // A change every 200 ms from 200 ms to 4,800 ms, so the frames from 800 ms to the end are
    // near the limit, and the last frame at 4,900 ms. Without a stated end it lasts as long as
    // the time before it and the video ends before 5 s. The file says when it ends.
    let content = CONTENTS[0];
    let changes: Vec<i64> = (200..4_900).step_by(200).collect();
    let (colours, times) =
        changing_at_milliseconds((content.black, content.bright), &changes, &[4_883], 4_900);
    assert_eq!(
        times[times.len() - 2..],
        [4_883, 4_900],
        "the last two frames"
    );
    let video = Video {
        width: 8,
        height: 8,
        area_pixels: OVER_A_QUARTER,
        ..Video::of(content, AT_MILLISECONDS, colours)
    };
    let definition = video.definition();
    let ending_at = |end: Option<i64>| {
        let mut frames = at_milliseconds(&definition, &times).peekable();
        let format = *frames.peek().expect("frames").format();
        let mut analyzer = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format)
            .expect("content the rule sets can measure");
        for frame in frames {
            analyzer.push(&frame).expect("frames in order");
        }
        let time_base = TimeBase::new(1, 1_000).expect("a time base");
        let analysis = match end {
            Some(pts) => analyzer.finish_at(Timestamp { pts, time_base }),
            None => analyzer.finish(),
        };
        warned(&analysis.expect("frames analysed"))
    };
    assert_eq!(ending_at(None), []);
    assert_eq!(ending_at(Some(5_000)), BROADCAST);
    assert_eq!(ending_at(Some(4_999)), []);
    // An end at or before the last frame's start is not a later end.
    assert_eq!(ending_at(Some(4_900)), []);
}

#[test]
fn six_seconds_near_the_limit_on_a_quarter_of_the_frame_draw_no_warning() {
    assert_eq!(warned(&near_the_limit(A_QUARTER, 175, 6)), []);
}

#[test]
fn the_area_of_extended_flashing_holds_at_25_frames_per_second_on_every_kind_of_content() {
    // The area is counted in one frame, so the frame rate cannot move the
    // limit. Five of ten seconds near the limit: over a quarter of the frame
    // they draw a warning, on exactly a quarter none.
    for (kind, flash) in FLASHES {
        for content in CONTENTS {
            let near_over = |area_pixels| {
                warned(&near_the_limit_at(
                    area_pixels,
                    (content, flash),
                    PAL,
                    PAL.five_seconds,
                    2 * PAL.five_seconds,
                ))
            };
            assert_eq!(
                near_over(OVER_A_QUARTER),
                BROADCAST,
                "{kind} on {content:?}"
            );
            assert_eq!(near_over(A_QUARTER), [], "{kind} on {content:?}");
        }
    }
}

#[test]
fn the_warning_spans_the_frames_near_the_limit() {
    let analysis = near_the_limit(OVER_A_QUARTER, 175, 8);
    let result = analysis
        .result(RuleSetId::ItuRBt1702)
        .expect("ITU-R BT.1702-3 is analysed");
    let [warning] = result.warnings.as_slice() else {
        panic!("one warning: {:?}", result.warnings);
    };
    // The fourth run arrives with the change at frame 28. The change at frame 154 leaves the
    // second at frame 184, so frame 183 is the last with four runs.
    assert_eq!(
        (warning.start.frame, warning.end.frame),
        (28, 183),
        "{warning:?}"
    );
    assert_eq!(
        (warning.area_pixels, warning.region_pixels),
        (17, 64),
        "{warning:?}"
    );
}

/// `OVER_A_QUARTER` of an 8 by 8 frame change every 7 frames within each of `stretches`, given
/// as the first and last change, in a video of `seconds`.
fn stretches_near_the_limit(stretches: &[(usize, usize)], seconds: usize) -> Analysis {
    let changes: Vec<usize> = stretches
        .iter()
        .flat_map(|&(first, last)| (first..=last).step_by(7))
        .collect();
    analyse(
        &small_toggling(OVER_A_QUARTER, &changes, seconds * FPS).definition(),
        &RULE_SETS,
    )
}

#[test]
fn frames_near_the_limit_more_than_five_seconds_apart_do_not_add_up() {
    // Frames 28 to 92 and 221 to 285 are near the limit: 4.33 s in all, but no five seconds
    // hold both.
    assert_eq!(
        warned(&stretches_near_the_limit(&[(7, 84), (200, 277)], 10)),
        []
    );
}

#[test]
fn flashing_that_stops_for_more_than_five_seconds_draws_two_warnings() {
    let analysis = stretches_near_the_limit(&[(7, 175), (400, 568)], 20);
    let result = analysis
        .result(RuleSetId::ItuRBt1702)
        .expect("ITU-R BT.1702-3 is analysed");
    let spans: Vec<(u64, u64)> = result
        .warnings
        .iter()
        .map(|warning| (warning.start.frame, warning.end.frame))
        .collect();
    assert_eq!(spans, [(28, 183), (421, 576)], "{:?}", result.warnings);
}

#[test]
fn the_warning_has_the_largest_flash_area_of_its_frames() {
    // 17 pixels change every 7 frames up to frame 175, and 3 more with them from frame 70 to
    // frame 140, so frames 91 to 148 have 20 pixels near the limit.
    let changes = |first: usize, last: usize| -> Vec<usize> { (first..=last).step_by(7).collect() };
    let pixels = |from: u32, to: u32| {
        mask(8, 8, move |column, row| {
            (from..to).contains(&(row * 8 + column))
        })
    };
    let video = layered(
        (30, 1),
        vec![
            (
                pixels(0, 17),
                toggling(BLACK, WHITE, &changes(7, 175), 8 * FPS),
            ),
            (
                pixels(17, 20),
                toggling(BLACK, WHITE, &changes(70, 140), 8 * FPS),
            ),
        ],
    );
    let analysis = analyse(&video, &RULE_SETS);
    let result = analysis
        .result(RuleSetId::ItuRBt1702)
        .expect("ITU-R BT.1702-3 is analysed");
    let [warning] = result.warnings.as_slice() else {
        panic!("one warning: {:?}", result.warnings);
    };
    assert_eq!(
        (warning.start.frame, warning.end.frame, warning.area_pixels),
        (28, 183, 20),
        "{warning:?}"
    );
}

#[test]
fn luminance_and_red_flashing_near_the_limit_at_once_draw_one_warning() {
    // 17 pixels change between black and white and 17 others between grey 127 and the red
    // primary, both every 7 frames up to frame 175: each kind is near the limit from frame 28 to
    // frame 183, and the two warnings are one.
    let changes: Vec<usize> = (7..=175).step_by(7).collect();
    let pixels = |from: u32, to: u32| {
        mask(8, 8, move |column, row| {
            (from..to).contains(&(row * 8 + column))
        })
    };
    let video = layered(
        (30, 1),
        vec![
            (pixels(0, 17), toggling(BLACK, WHITE, &changes, 8 * FPS)),
            (pixels(17, 34), toggling(GREY, RED, &changes, 8 * FPS)),
        ],
    );
    let analysis = analyse(&video, &RULE_SETS);
    assert_eq!(warned(&analysis), BROADCAST);
    let result = analysis
        .result(RuleSetId::ItuRBt1702)
        .expect("ITU-R BT.1702-3 is analysed");
    let [warning] = result.warnings.as_slice() else {
        panic!("one warning: {:?}", result.warnings);
    };
    assert_eq!(
        (warning.start.frame, warning.end.frame, warning.area_pixels),
        (28, 183, 17),
        "{warning:?}"
    );
    // The red pixels run through row 4, the luminance pixels end in row 2.
    assert_eq!(warning.bounds.bottom, 5, "{warning:?}");
}

/// The pixels of the 20 by 10 frame of the tests of a small area, 1.5% of which is 3.
const OVER_ONE_AND_A_HALF_PERCENT: usize = 4;
const ONE_AND_A_HALF_PERCENT: usize = 3;

/// `area_pixels` of a 20 by 10 frame of `content` change between the colours of `flash` at the
/// frames of `changes`, in a video of `frames` frames at `frame_rate`. A flash area under a
/// quarter of the frame passes the three rule sets with the warning, and only those are
/// analysed.
fn small_area_changing_at(
    area_pixels: usize,
    (content, flash): (Content, Flash),
    frame_rate: FrameRate,
    changes: &[usize],
    frames: usize,
) -> Analysis {
    let (first, other) = flash(content);
    let video = Video {
        width: 20,
        height: 10,
        area_pixels,
        ..Video::of(
            content,
            frame_rate.pair(),
            toggling(first, other, changes, frames),
        )
    };
    analyse(&video.definition(), &WITH_THE_WARNING)
}

/// A change every `every` frames from frame `every` on, in a video of `frames` frames.
fn every(every: usize, frames: usize) -> Vec<usize> {
    (every..frames).step_by(every).collect()
}

#[test]
fn five_flashes_a_second_on_five_percent_of_the_frame_warn_for_either_kind() {
    // At 30 frames per second each colour lasts three frames. The red and grey levels
    // stay within the luminance limit, so only the red count can warn on that pair.
    let frames = 10 * FPS;
    for (kind, flash) in FLASHES {
        let analysis =
            small_area_changing_at(10, (CONTENTS[0], flash), THIRTY, &every(3, frames), frames);
        assert_eq!(warned(&analysis), BROADCAST, "{kind}");
    }
}

#[test]
fn the_two_boxes_measured_with_peat_bracket_the_warning_at_five_flashes_a_second() {
    // The two centred boxes from ADR 0472 cover 1.04% and 1.99% of a 960 by 540 frame.
    let frames = 10 * FPS;
    let flashing_box = |width, height| {
        let video = block_showing(
            (960, 540),
            ((960 - width) / 2, (540 - height) / 2),
            width,
            width * height,
            toggling(WHITE, BLACK, &every(3, frames), frames),
        );
        warned(&analyse(&video, &WITH_THE_WARNING))
    };
    assert_eq!(flashing_box(96, 56), []);
    assert_eq!(flashing_box(136, 76), BROADCAST);
}

#[test]
fn ten_seconds_of_fast_flashing_on_twenty_percent_draw_a_warning_and_four_seconds_none() {
    // At 25 frames per second the white box on black changes every second frame.
    // Once the seventh change arrives, the box stays over the count limit.
    let fast = |seconds: usize| {
        let frames = seconds * 25;
        warned(&small_area_changing_at(
            40,
            (CONTENTS[0], Content::luminance),
            PAL,
            &every(2, frames),
            frames,
        ))
    };
    assert_eq!(fast(10), BROADCAST);
    assert_eq!(fast(4), []);
}

#[test]
fn three_red_flashes_a_second_on_thirty_percent_draw_a_warning() {
    // Both red and luminance change against black. The grey control isolates red.
    let frames = 6 * FPS;
    for other in [BLACK, GREY] {
        let video = block_showing(
            (20, 10),
            (7, 0),
            6,
            60,
            toggling(RED, other, &every(5, frames), frames),
        );
        assert_eq!(warned(&analyse(&video, &WITH_THE_WARNING)), BROADCAST);
    }
}

#[test]
fn six_seconds_of_fast_flashing_on_a_small_area_draw_a_warning_and_four_seconds_none() {
    // 2% of the frame changes every second frame, 15 times a second. The seventh change, at
    // frame 14, puts it over the count limit, which it stays over to the end. Six seconds hold
    // a five-second span with more than 4 s of it; a video of four seconds has no span.
    let fast = |seconds: usize| {
        let frames = seconds * FPS;
        warned(&small_area_changing_at(
            OVER_ONE_AND_A_HALF_PERCENT,
            (CONTENTS[0], Content::luminance),
            THIRTY,
            &every(2, frames),
            frames,
        ))
    };
    assert_eq!(fast(6), BROADCAST);
    assert_eq!(fast(4), []);
}

#[test]
fn the_share_over_the_count_limit_holds_at_25_frames_per_second_on_every_kind_of_content() {
    // The share is counted in one frame, so the frame rate cannot move it. A change every
    // second frame for ten seconds is over the count limit from the seventh change on: over
    // 1.5% of the frame it draws a warning, on exactly 1.5% none.
    for (kind, flash) in FLASHES {
        for content in CONTENTS {
            let ten_seconds = 2 * PAL.five_seconds;
            let fast_over = |area_pixels| {
                warned(&small_area_changing_at(
                    area_pixels,
                    (content, flash),
                    PAL,
                    &every(2, ten_seconds),
                    ten_seconds,
                ))
            };
            assert_eq!(
                fast_over(OVER_ONE_AND_A_HALF_PERCENT),
                BROADCAST,
                "{kind} on {content:?}"
            );
            assert_eq!(
                fast_over(ONE_AND_A_HALF_PERCENT),
                [],
                "{kind} on {content:?}"
            );
        }
    }
}

#[test]
fn flashing_on_a_small_area_counts_only_over_the_count_limit_at_any_frame_rate() {
    // A change every sixth of a second, rounded up to whole frames: no second holds seven runs,
    // and four runs on 2% of the frame are far under the area limit. A change every seventh of
    // a second less a frame, rounded down: every second holds seven runs or more.
    for (kind, flash) in FLASHES {
        for content in CONTENTS {
            for frame_rate in FRAME_RATES {
                let ten_seconds = 2 * frame_rate.five_seconds;
                let changing_every = |frames| {
                    warned(&small_area_changing_at(
                        OVER_ONE_AND_A_HALF_PERCENT,
                        (content, flash),
                        frame_rate,
                        &every(frames, ten_seconds),
                        ten_seconds,
                    ))
                };
                let at = format!("{kind} on {content:?} at {frame_rate:?}");
                assert_eq!(
                    changing_every(frame_rate.one_second.div_ceil(6)),
                    [],
                    "{at}"
                );
                assert_eq!(
                    changing_every((frame_rate.one_second - 1) / 7),
                    BROADCAST,
                    "{at}"
                );
            }
        }
    }
}

#[test]
fn fast_flashing_under_the_strength_limit_on_a_small_area_draws_no_warning() {
    // Grey 80 of 8-bit sRGB is about 14 cd/m2, under the 20 cd/m2 a transition needs.
    let ten_seconds = 10 * FPS;
    let video = Video {
        width: 20,
        height: 10,
        area_pixels: OVER_ONE_AND_A_HALF_PERCENT,
        ..Video::full_frame(
            (30, 1),
            toggling(BLACK, grey(80), &every(2, ten_seconds), ten_seconds),
        )
    };
    assert_eq!(warned(&analyse(&video.definition(), &WITH_THE_WARNING)), []);
}

#[test]
fn at_variable_frame_times_flashing_on_a_small_area_counts_only_over_the_count_limit() {
    // A change every 167 ms for ten seconds: seven changes span 1,002 ms, so no second holds
    // seven runs. A change every 142 ms: seven span 852 ms, and every second holds seven or
    // more. The frames between come 17, 33 and 50 ms apart.
    for (kind, flash) in FLASHES {
        for content in CONTENTS {
            let changing_every = |milliseconds: usize| {
                let changes: Vec<i64> = (167..10_000).step_by(milliseconds).collect();
                let (colours, times) =
                    changing_at_milliseconds(flash(content), &changes, &[], 10_000);
                let video = Video {
                    width: 20,
                    height: 10,
                    area_pixels: OVER_ONE_AND_A_HALF_PERCENT,
                    ..Video::of(content, AT_MILLISECONDS, colours)
                };
                warned(&analyse_at_milliseconds(
                    &video.definition(),
                    &times,
                    &WITH_THE_WARNING,
                ))
            };
            assert_eq!(changing_every(167), [], "{kind} on {content:?}");
            assert_eq!(changing_every(142), BROADCAST, "{kind} on {content:?}");
        }
    }
}

#[test]
fn a_small_flash_that_moves_draws_the_warning_only_where_each_pixel_sees_its_flashes() {
    // A patch over 10 of 200 columns changes every second frame for ten seconds. Moving 5 columns
    // a frame it leaves each pixel after two frames, and it is far too small for the count of
    // flashes that move.
    let warned_at = |step: u32| {
        let video = video((200, 20), (30, 1), 300, |frame, column, _| {
            let into_the_patch = (column + 200 - frame * step % 200) % 200;
            if into_the_patch < 10 && (frame / 2).is_multiple_of(2) {
                WHITE
            } else {
                BLACK
            }
        });
        warned(&analyse(&video, &WITH_THE_WARNING))
    };
    assert_eq!(warned_at(0), BROADCAST);
    assert_eq!(warned_at(5), []);
}
