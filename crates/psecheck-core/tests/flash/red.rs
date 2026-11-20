//! Red flashes: pairs of opposing transitions between a saturated red and a
//! colour far enough from it on the CIE 1976 u'v' diagram, counted apart from
//! luminance flashes within the same limits.
//!
//! The rule sets share one definition: a red share of at least 0.8 of the
//! linear light, and a distance of more than 0.2, or of 0.2 or more under
//! the Trace Center 2024 proposal, compared on the exact fractions u' and v'
//! are.

use psecheck_core::analysis::{Bounds, Failure, FrameTime, Verdict};
use psecheck_core::frame::{TimeBase, Timestamp};
use psecheck_core::rule_set::FlashKind::{Luminance, Red};
use psecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, OFCOM_ANNEX_1, RULE_SETS, RuleSet, TRACE_2024,
    WCAG_2_3_1,
};
use psecheck_testgen::{ColourEncoding, FRAME_RATES, FrameRate, PAL};

use crate::support::{
    ALL_FAIL, ALL_PASS, AT_MILLISECONDS, BLACK, BROADCAST, CONTENTS, Content, Fail, GREY, Pass,
    RED, Video, WHITE, all_fail_for, analyse, broadcast_verdicts, changing_at_milliseconds,
    interpretation_ids, kinds_at_milliseconds, kinds_under, repeated, toggling,
    verdicts_at_milliseconds,
};

const THIRTY: (u32, u32) = (30, 1);

/// (25, 134, 134) is 37.96 cd/m2 and 0.3165 from the red primary.
pub const CYAN: [u16; 3] = [25, 134, 134];

/// (204, 78, 78) has a red share of 0.7985, so it is no saturated red. It is
/// 37.67 cd/m2 and 0.1115 from the red primary.
pub const NEARLY_RED: [u16; 3] = [204, 78, 78];

/// (205, 78, 78) has a red share of 0.8003 and is 37.96 cd/m2. The cyan is
/// 0.2058 away and as bright, so only the colour changes.
pub const JUST_RED: [u16; 3] = [205, 78, 78];

/// (197, 96, 37), red share 0.8047, and (194, 66, 217): 0.20000023 apart, 40.74 and
/// 40.75 cd/m2.
pub const JUST_OVER_0_2: ([u16; 3], [u16; 3]) = ([197, 96, 37], [194, 66, 217]);

/// (210, 96, 56), red share 0.8046, and (197, 73, 230): 0.19999620 apart, 44.71 and
/// 44.70 cd/m2.
pub const JUST_UNDER_0_2: ([u16; 3], [u16; 3]) = ([210, 96, 56], [197, 73, 230]);

/// Seven changes between two colours within a quarter of a second, over the
/// whole frame. The video fails when the change is a transition.
fn flashing(bit_depth: u8, first: [u16; 3], other: [u16; 3]) -> Video {
    Video {
        bit_depth,
        ..Video::full_frame(THIRTY, toggling(first, other, &[2, 3, 4, 5, 6, 7, 8], 40))
    }
}

#[test]
fn the_red_share_and_the_distance_hold_at_25_frames_per_second() {
    // A red transition compares the colours of two frames, so the frame rate
    // cannot move these limits. The colours are those of the tests below.
    let at_25 = |first, other| {
        Video {
            frame_rate: PAL.pair(),
            ..flashing(8, first, other)
        }
        .verdicts()
    };
    assert_eq!(at_25(JUST_RED, CYAN), ALL_FAIL);
    assert_eq!(at_25(NEARLY_RED, CYAN), ALL_PASS);
    assert_eq!(at_25(JUST_OVER_0_2.0, JUST_OVER_0_2.1), ALL_FAIL);
    assert_eq!(at_25(JUST_UNDER_0_2.0, JUST_UNDER_0_2.1), ALL_PASS);
}

// The red share.

#[test]
fn a_red_share_just_above_0_8_is_a_saturated_red() {
    let video = flashing(8, JUST_RED, CYAN);
    assert_eq!(video.verdicts(), ALL_FAIL);
    assert_eq!(video.kinds(), all_fail_for(&[Red]));
}

#[test]
fn a_red_share_just_below_0_8_is_no_saturated_red() {
    // (204, 78, 78) has a red share of 0.7985. The cyan is 0.2050 away.
    assert_eq!(flashing(8, NEARLY_RED, CYAN).verdicts(), ALL_PASS);
}

#[test]
fn a_red_share_of_exactly_0_8_is_a_saturated_red() {
    // 16-bit sRGB (6,478, 1,042, 1,042): the light of the red component is
    // exactly four times the light of the other two together. The cyan
    // (0, 2,000, 2,000) is 0.2087 away, and both are below 1 cd/m2.
    let video = flashing(16, [6_478, 1_042, 1_042], [0, 2_000, 2_000]);
    assert_eq!(video.kinds(), all_fail_for(&[Red]));
}

#[test]
fn a_red_share_one_code_value_below_0_8_is_no_saturated_red() {
    // 16-bit sRGB (6,477, 1,042, 1,042) has a red share of 0.79996.
    let video = flashing(16, [6_477, 1_042, 1_042], [0, 2_000, 2_000]);
    assert_eq!(video.verdicts(), ALL_PASS);
}

// The chromaticity distance, compared on the exact fractions u' and v' are. The two pairs
// below are the nearest to 0.2 on each side among the 8-bit colours once u' and v' are rounded
// to 1/65,536: 171,798,692 and 171,798,688 square units, around the limit of 171,798,691.84.
// Their exact distances are on the same sides.

#[test]
fn a_distance_just_above_0_2_is_a_red_transition() {
    let (red, other) = JUST_OVER_0_2;
    let video = flashing(8, red, other);
    assert_eq!(video.verdicts(), ALL_FAIL);
    assert_eq!(video.kinds(), all_fail_for(&[Red]));
}

#[test]
fn a_distance_just_below_0_2_is_no_red_transition() {
    let (red, other) = JUST_UNDER_0_2;
    assert_eq!(flashing(8, red, other).verdicts(), ALL_PASS);
}

/// The kinds of flash `rule_set` fails for with a chromaticity distance of
/// `units` / 65,535 in place of 0.2, compared the way its own text says. The
/// whole frame changes seven times between (246, 20, 54), a saturated red,
/// and (160, 115, 83): 0.18562241 apart, between 12,164 / 65,535 and
/// 12,165 / 65,535, and both 40.72 cd/m2.
fn kinds_at_a_distance_of(mut rule_set: RuleSet, units: u16) -> Vec<FlashKind> {
    rule_set.red_flash.chromaticity_distance.numerator = units;
    rule_set.red_flash.chromaticity_distance.denominator = 65_535;
    let video = flashing(8, [246, 20, 54], [160, 115, 83]);
    kinds_under(&video.definition(), &rule_set)
}

#[test]
fn a_distance_is_compared_exactly_under_either_comparison() {
    // Two colours of a video are exactly as far apart as a limit only by
    // chance: their distance is a fraction whose denominator is near 2^100.
    // `tests/rule_set.rs` checks the two comparisons at the limit itself.
    for rule_set in [TRACE_2024, WCAG_2_3_1] {
        assert_eq!(kinds_at_a_distance_of(rule_set, 12_164), [Red]);
        assert_eq!(kinds_at_a_distance_of(rule_set, 12_165), []);
    }
}

// Black.

#[test]
fn a_saturated_red_against_black_is_a_red_transition() {
    // (139, 50, 50) has a red share of 0.8019 and is 16.00 cd/m2, so black
    // is no luminance transition away. Black has no place on the diagram.
    let video = flashing(8, [139, 50, 50], BLACK);
    assert_eq!(video.verdicts(), ALL_FAIL);
    assert_eq!(video.kinds(), all_fail_for(&[Red]));
}

#[test]
fn a_saturated_red_against_the_darkest_grey_is_measured_on_the_diagram() {
    // (1, 1, 1) is 0.06 cd/m2 and has the chromaticity of white, 0.1487 from
    // (139, 50, 50).
    assert_eq!(flashing(8, [139, 50, 50], [1, 1, 1]).verdicts(), ALL_PASS);
}

#[test]
fn a_verdict_that_counted_red_against_black_says_so() {
    let against_black = flashing(8, [139, 50, 50], BLACK);
    let against_grey = flashing(8, RED, GREY);
    for rule_set in RULE_SETS {
        assert!(
            interpretation_ids(&against_black, &rule_set).contains(&"red-against-black-counts"),
            "{}",
            rule_set.standard
        );
        assert!(
            !interpretation_ids(&against_grey, &rule_set).contains(&"red-against-black-counts"),
            "{}",
            rule_set.standard
        );
    }
}

// The count.

#[test]
fn three_red_flashes_within_a_second_pass() {
    let colours = toggling(GREY, RED, &[2, 4, 6, 8, 10, 12], 72);
    assert_eq!(Video::full_frame(THIRTY, colours).verdicts(), ALL_PASS);
}

#[test]
fn a_seventh_red_transition_within_the_second_fails() {
    let colours = toggling(GREY, RED, &[2, 4, 6, 8, 10, 12, 14], 72);
    let video = Video::full_frame(THIRTY, colours);
    assert_eq!(video.verdicts(), ALL_FAIL);
    assert_eq!(video.kinds(), all_fail_for(&[Red]));
}

#[test]
fn a_seventh_red_transition_exactly_one_second_after_the_first_passes() {
    // A transition every 5 frames is 6 in a second, however long it goes on.
    let changes: Vec<usize> = (1..60).map(|transition| transition * 5).collect();
    let colours = toggling(GREY, RED, &changes, 310);
    assert_eq!(Video::full_frame(THIRTY, colours).verdicts(), ALL_PASS);
}

/// Red transitions of `content` over the whole frame at the frames of
/// `changes`, and then still frames for more than two seconds.
fn red_changing_at(content: Content, frame_rate: FrameRate, changes: &[usize]) -> Video {
    let frames = changes.last().expect("a change") + 3 * frame_rate.one_second;
    let colours = toggling(content.against_red, content.red, changes, frames);
    Video::of(content, frame_rate.pair(), colours)
}

#[test]
fn six_red_transitions_in_a_row_pass_and_seven_fail_at_every_frame_rate() {
    for content in CONTENTS {
        for frame_rate in FRAME_RATES {
            let at = format!("{content:?} at {frame_rate:?}");
            let six = red_changing_at(content, frame_rate, &[2, 3, 4, 5, 6, 7]);
            assert_eq!(six.verdicts(), ALL_PASS, "{at}");
            let seven = red_changing_at(content, frame_rate, &[2, 3, 4, 5, 6, 7, 8]);
            assert_eq!(seven.kinds(), all_fail_for(&[Red]), "{at}");
        }
    }
}

#[test]
fn seven_red_transitions_spanning_one_second_pass_and_one_frame_less_fail() {
    for content in CONTENTS {
        for frame_rate in FRAME_RATES {
            let at = format!("{content:?} at {frame_rate:?}");
            let spanning =
                |span: usize| red_changing_at(content, frame_rate, &[2, 3, 4, 5, 6, 7, 2 + span]);
            assert_eq!(spanning(frame_rate.one_second).verdicts(), ALL_PASS, "{at}");
            assert_eq!(
                spanning(frame_rate.one_second - 1).kinds(),
                all_fail_for(&[Red]),
                "{at}"
            );
        }
    }
}

#[test]
fn at_variable_frame_times_the_seventh_red_transition_one_second_after_the_first_passes() {
    for content in CONTENTS {
        let seven_ending_at = |last: i64| {
            let (colours, times) = changing_at_milliseconds(
                (content.against_red, content.red),
                &[100, 150, 233, 250, 317, 400, last],
                &[],
                3_000,
            );
            (
                Video::of(content, AT_MILLISECONDS, colours).definition(),
                times,
            )
        };
        let (passing, times) = seven_ending_at(1_100);
        assert_eq!(
            verdicts_at_milliseconds(&passing, &times),
            ALL_PASS,
            "{content:?}"
        );
        let (failing, times) = seven_ending_at(1_099);
        assert_eq!(
            kinds_at_milliseconds(&failing, &times),
            all_fail_for(&[Red]),
            "{content:?}"
        );
    }
}

#[test]
fn a_pixel_that_starts_red_counts_like_one_that_starts_grey() {
    let colours = toggling(RED, GREY, &[2, 4, 6, 8, 10, 12, 14], 72);
    assert_eq!(Video::full_frame(THIRTY, colours).verdicts(), ALL_FAIL);
    let colours = toggling(RED, GREY, &[2, 4, 6, 8, 10, 12], 72);
    assert_eq!(Video::full_frame(THIRTY, colours).verdicts(), ALL_PASS);
}

#[test]
fn transitions_into_red_that_are_never_left_by_a_transition_are_one_run() {
    // Cyan, red and two frames of nearly red, twelve times. Every change
    // into the red is a transition. The red is left through a colour 0.1115
    // away, which is none, and the cyan comes 66.7 ms after the first frame
    // of nearly red, too late to count as a change away from the red. So the
    // twelve transitions have one direction and count once.
    let colours = repeated(&[CYAN, RED, NEARLY_RED, NEARLY_RED], 12);
    assert_eq!(Video::full_frame(THIRTY, colours).verdicts(), ALL_PASS);
}

// The area.

/// Seven red transitions within a quarter of a second on the first
/// `area_pixels` pixels of an eight by eight frame.
fn red_flashing_area(area_pixels: usize) -> Video {
    Video {
        width: 8,
        height: 8,
        bit_depth: 8,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate: THIRTY,
        background: GREY,
        area_pixels,
        colours: toggling(GREY, RED, &[2, 3, 4, 5, 6, 7, 8], 12),
    }
}

#[test]
fn a_red_flash_area_of_exactly_a_quarter_of_the_frame_passes() {
    // Under the rule sets that measure the whole frame. `red_windows.rs` has
    // the area limits of the two that measure windows.
    assert_eq!(
        broadcast_verdicts(&red_flashing_area(16).definition()),
        [Pass; 3]
    );
}

#[test]
fn a_red_flash_area_one_pixel_above_a_quarter_of_the_frame_fails() {
    let video = red_flashing_area(17);
    assert_eq!(video.verdicts(), ALL_FAIL);
    assert_eq!(video.kinds(), all_fail_for(&[Red]));
}

#[test]
fn a_red_flash_area_of_a_quarter_passes_and_one_pixel_more_fails_at_25_frames_per_second() {
    // A count of pixels at one frame, as for the luminance flash area in
    // `area.rs`: the frame rate can't move it, and this checks it at 25
    // frames per second on every kind of content.
    for content in CONTENTS {
        let flashing = |area_pixels| {
            let colours = toggling(content.against_red, content.red, &[2, 3, 4, 5, 6, 7, 8], 12);
            Video {
                width: 8,
                height: 8,
                area_pixels,
                background: content.against_red,
                ..Video::of(content, PAL.pair(), colours)
            }
        };
        assert_eq!(
            broadcast_verdicts(&flashing(16).definition()),
            [Pass; 3],
            "{content:?}"
        );
        assert_eq!(flashing(17).kinds(), all_fail_for(&[Red]), "{content:?}");
    }
}

// Red and luminance, each with a count of its own.

#[test]
fn a_red_flash_without_a_luminance_change_fails_for_red_alone() {
    assert_eq!(flashing(8, GREY, RED).kinds(), all_fail_for(&[Red]));
}

#[test]
fn a_luminance_flash_without_red_fails_for_luminance_alone() {
    assert_eq!(
        flashing(8, BLACK, WHITE).kinds(),
        all_fail_for(&[Luminance])
    );
}

#[test]
fn a_flash_between_black_and_red_fails_for_both_kinds() {
    // The red primary is 42.52 cd/m2 above black, and black is far from
    // every red.
    let video = flashing(8, BLACK, RED);
    assert_eq!(video.verdicts(), ALL_FAIL);
    assert_eq!(video.kinds(), all_fail_for(&[Luminance, Red]));
}

#[test]
fn a_flash_between_white_and_red_fails_for_both_kinds() {
    // White is 157.48 cd/m2 above the red primary and 0.2587 away from it.
    assert_eq!(
        flashing(8, WHITE, RED).kinds(),
        all_fail_for(&[Luminance, Red])
    );
}

/// Grey with `luminance_flashes` flashes to white and `red_flashes` flashes
/// to the red primary in turn, each flash two frames long, all within one
/// second.
fn white_and_red_flashes(luminance_flashes: usize, red_flashes: usize) -> Video {
    let mut colours = vec![GREY; 2];
    for flash in 0..luminance_flashes.max(red_flashes) {
        if flash < luminance_flashes {
            colours.extend([WHITE, GREY]);
        }
        if flash < red_flashes {
            colours.extend([RED, GREY]);
        }
    }
    assert!(colours.len() < 30, "the flashes fit in one second");
    colours.resize(72, GREY);
    Video::full_frame(THIRTY, colours)
}

#[test]
fn red_and_luminance_transitions_do_not_add_up_to_one_count() {
    // Six luminance transitions and six red transitions within twelve
    // frames: twelve transitions of the pixel, and neither kind is above six.
    assert_eq!(white_and_red_flashes(3, 3).verdicts(), ALL_PASS);
}

#[test]
fn a_fourth_red_flash_next_to_three_luminance_flashes_fails_for_red_alone() {
    assert_eq!(white_and_red_flashes(3, 4).kinds(), all_fail_for(&[Red]));
}

#[test]
fn a_fourth_luminance_flash_next_to_three_red_flashes_fails_for_luminance_alone() {
    assert_eq!(
        white_and_red_flashes(4, 3).kinds(),
        all_fail_for(&[Luminance])
    );
}

// The 66 ms of a red transition. Red, then frames of nearly red, then cyan,
// then as many frames of nearly red. Nearly red is too close to the red for a
// transition and is no saturated red itself, and the cyan is far enough. So
// the cyan frame has a red transition when it comes at most 66 ms after the
// first frame of nearly red, which is where the change away from red starts.

/// Red, `between` frames of nearly red, cyan and `between` frames of nearly
/// red, fifteen times over.
fn red_over_nearly_red_to_cyan(frame_rate: (u32, u32), between: usize) -> Video {
    let mut cycle = vec![RED];
    cycle.resize(1 + between, NEARLY_RED);
    cycle.push(CYAN);
    cycle.resize(2 + 2 * between, NEARLY_RED);
    Video::full_frame(frame_rate, repeated(&cycle, 15))
}

#[test]
fn a_red_transition_counts_up_to_66_ms_after_its_first_frame_and_one_frame_later_does_not() {
    for frame_rate in FRAME_RATES {
        // The cyan is the last frame of the change away from red: it comes
        // 33.3 ms after the first frame of nearly red at 30 frames per
        // second, 50 ms at 60, 58.3 ms at 120. Each cycle has two red
        // transitions, 12 to 15 of them a second.
        let between = frame_rate.most_frames_of_a_change() - 1;
        let video = red_over_nearly_red_to_cyan(frame_rate.pair(), between);
        assert_eq!(video.verdicts(), ALL_FAIL, "{frame_rate:?}");
        assert_eq!(video.kinds(), all_fail_for(&[Red]), "{frame_rate:?}");
        // One frame more of nearly red: 66.7 ms at 30, 60 and 120, 83.3 ms
        // at 24.
        assert_eq!(
            red_over_nearly_red_to_cyan(frame_rate.pair(), between + 1).verdicts(),
            ALL_PASS,
            "{frame_rate:?}"
        );
    }
}

#[test]
fn at_variable_frame_times_a_red_transition_counts_66_ms_after_its_first_frame_and_not_67() {
    // Red, then eight times over, 250 ms apart: nearly red, the cyan 66 or
    // 67 ms after it, nearly red 33 ms later and the red 66 or 67 ms after
    // that. Each change away from a colour takes 66 or 67 ms from its first
    // frame, and with 66 ms there are eight red transitions a second.
    let each_change_takes = |milliseconds: i64| {
        let (colours, times): (Vec<[u16; 3]>, Vec<i64>) = core::iter::once((RED, 0))
            .chain((0..8).flat_map(|cycle| {
                [
                    (NEARLY_RED, 33),
                    (CYAN, 33 + milliseconds),
                    (NEARLY_RED, 66 + milliseconds),
                    (RED, 66 + 2 * milliseconds),
                ]
                .map(|(colour, after)| (colour, 250 * cycle + after))
            }))
            .unzip();
        (
            Video::full_frame(AT_MILLISECONDS, colours).definition(),
            times,
        )
    };
    let (failing, times) = each_change_takes(66);
    assert_eq!(
        kinds_at_milliseconds(&failing, &times),
        all_fail_for(&[Red])
    );
    let (passing, times) = each_change_takes(67);
    assert_eq!(verdicts_at_milliseconds(&passing, &times), ALL_PASS);
}

#[test]
fn at_10_frames_per_second_the_frame_before_is_still_compared() {
    let colours = toggling(GREY, RED, &[1, 2, 3, 4, 5, 6, 7], 12);
    let video = Video::full_frame((10, 1), colours);
    assert_eq!(video.kinds(), all_fail_for(&[Red]));
    let six = toggling(GREY, RED, &[1, 2, 3, 4, 5, 6], 12);
    assert_eq!(Video::full_frame((10, 1), six).verdicts(), ALL_PASS);
}

// Fast flashes.

#[test]
fn fast_red_flashes_merge_under_iso_and_the_proposal() {
    // Red and grey frames in turn at 144 frames per second for a second and
    // a half: same-direction transitions are 13.9 ms apart.
    let changes: Vec<usize> = (1..216).collect();
    let video = Video::full_frame((144, 1), toggling(GREY, RED, &changes, 216));
    // ISO merges within 1/65 s and the Trace Center 2024 proposal within
    // 15 ms.
    assert_eq!(video.verdicts(), [Fail, Fail, Fail, Pass, Pass]);
    assert!(interpretation_ids(&video, &ISO_9241_391).contains(&"fast-flashes-merge"));
    assert!(!interpretation_ids(&video, &OFCOM_ANNEX_1).contains(&"fast-flashes-merge"));
}

#[test]
fn red_flashes_at_120_frames_per_second_do_not_merge() {
    // Same-direction transitions are 16.7 ms apart, more than the 15 ms of
    // the proposal and the 15.4 ms of ISO.
    let changes: Vec<usize> = (1..180).collect();
    let video = Video::full_frame((120, 1), toggling(GREY, RED, &changes, 180));
    assert_eq!(video.kinds(), all_fail_for(&[Red]));
    assert!(!interpretation_ids(&video, &ISO_9241_391).contains(&"fast-flashes-merge"));
    assert!(!interpretation_ids(&video, &TRACE_2024).contains(&"fast-flashes-within-15-ms-merge"));
}

// What a failure reports.

fn frame_at(frame: u64) -> FrameTime {
    FrameTime {
        frame,
        timestamp: Timestamp {
            pts: i64::try_from(frame).expect("a small frame number"),
            time_base: TimeBase::new(1, 30).expect("a time base"),
        },
    }
}

#[test]
fn a_red_failure_says_when_where_and_how_much() {
    // Eight of thirty pixels, the top row and two pixels of the second.
    // The seventh transition is at frame 8. The first, at frame 2, is one
    // second old at frame 32.
    let video = Video {
        width: 6,
        height: 5,
        bit_depth: 8,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate: THIRTY,
        background: GREY,
        area_pixels: 8,
        colours: toggling(GREY, RED, &[2, 3, 4, 5, 6, 7, 8], 60),
    };
    let analysis = analyse(&video.definition(), &BROADCAST);
    let clauses = ["Annex 1, Guideline 1", "Annex 1, paragraph 3", "5.2.3"];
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
            ..
        } = failure;
        assert_eq!(kind, Red);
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
    }
}

#[test]
fn failures_of_both_kinds_come_in_the_order_they_began() {
    // Seven luminance transitions from frame 2 on, seven red transitions
    // from frame 42 on, and seven of both kinds at once from frame 82 on.
    // The first part ends on black, so the change to grey at frame 40 goes
    // up and the change from red to black at frame 82 starts a run of its
    // own.
    let mut colours = toggling(WHITE, BLACK, &[2, 3, 4, 5, 6, 7, 8], 40);
    colours.extend(toggling(GREY, RED, &[2, 3, 4, 5, 6, 7, 8], 40));
    colours.extend(toggling(RED, BLACK, &[2, 3, 4, 5, 6, 7, 8], 40));
    let analysis = analyse(
        &Video::full_frame(THIRTY, colours).definition(),
        &[ITU_R_BT1702_3],
    );
    let failures: Vec<_> = analysis.results[0]
        .failures
        .iter()
        .map(|failure| (failure.kind, failure.start.frame))
        .collect();
    assert_eq!(
        failures,
        [(Luminance, 8), (Red, 48), (Luminance, 88), (Red, 88)]
    );
}

fn assert_only_red(video: &Video) {
    let mut kinds = kinds_under(&video.definition(), &WCAG_2_3_1);
    kinds.dedup();
    assert_eq!(kinds, [Red]);
}

#[test]
fn wcag_counts_a_slow_single_channel_red_oscillation() {
    // Only blue changes. Red and magenta are 0.2419 apart in u'v', and their
    // relative luminances differ by 0.0722. Each monotone leg takes 133 ms.
    let blue = [
        0, 49, 71, 88, 103, 117, 129, 141, 153, 165, 177, 189, 201, 214, 227, 241, 255,
    ];
    let cycle: Vec<_> = blue
        .iter()
        .chain(blue[1..16].iter().rev())
        .map(|&b| [255, 0, b])
        .collect();
    let video = Video::full_frame((120, 1), repeated(&cycle, 8));
    assert_only_red(&video);
}

#[test]
fn a_single_channel_red_excursion_must_cross_the_distance_limit_and_repeat() {
    let ramp = |peak: u16| (0..=16).map(move |n| [255, 0, n * peak / 16]);
    let triangle = |peak| {
        let leg: Vec<_> = ramp(peak).collect();
        let cycle: Vec<_> = leg.iter().chain(leg[1..16].iter().rev()).copied().collect();
        Video::full_frame((120, 1), repeated(&cycle, 8))
    };
    // The adjacent blue codes give distances of 0.199127 and 0.200298 from red.
    assert_eq!(
        kinds_under(&triangle(216).definition(), &WCAG_2_3_1),
        Vec::<FlashKind>::new()
    );
    assert_only_red(&triangle(217));
    let fade = Video::full_frame((120, 1), ramp(255).collect());
    assert_eq!(
        kinds_under(&fade.definition(), &WCAG_2_3_1),
        Vec::<FlashKind>::new()
    );
}

#[test]
fn wcag_counts_the_two_red_readings_independently() {
    // Four slow legs followed by two qualifying changes at frames 65 and 66.
    // Comparing frame 67 with frame 64 across both intervening turns adds a
    // seventh event only if events from the two readings share a counter.
    let leg = [
        120, 85, 68, 56, 48, 42, 36, 31, 27, 23, 20, 16, 13, 9, 6, 3, 0,
    ];
    let mut reds = vec![leg[0]];
    for _ in 0..2 {
        reds.extend(&leg[1..]);
        reds.extend(leg[..16].iter().rev());
    }
    reds.extend([0, 53, 13]);
    let video = Video::full_frame((120, 1), reds.iter().map(|&r| [r, 13, 0]).collect());
    assert_eq!(
        kinds_under(&video.definition(), &WCAG_2_3_1),
        Vec::<FlashKind>::new()
    );
}

#[test]
fn a_slow_red_excursion_does_not_hide_a_later_seven_change_burst() {
    let blue = [
        0, 49, 71, 88, 103, 117, 129, 141, 153, 165, 177, 189, 201, 214, 227, 241, 255,
    ];
    let mut colours: Vec<_> = blue.iter().map(|&b| [255, 0, b]).collect();
    // Both green and blue change on the way back to red.
    for i in 1..32 {
        colours.push([255, i % 2 + 1, (255 * (32 - i) + 16) / 32]);
    }
    colours.resize(130, [255, 0, 0]);
    colours.extend([255, 0, 255, 0, 255, 0, 255].map(|b| [255, 0, b]));
    let video = Video::full_frame((120, 1), colours);
    assert_eq!(kinds_under(&video.definition(), &WCAG_2_3_1), vec![Red]);
}

#[test]
fn a_paused_red_excursion_does_not_count_twice() {
    let blue = [
        0, 49, 71, 88, 103, 117, 129, 141, 153, 165, 177, 189, 201, 214, 227, 241,
    ];
    let mut colours: Vec<_> = blue.iter().map(|&b| [255, 0, b]).collect();
    colours.extend(std::iter::repeat_n([255, 0, 241], 160));
    colours.extend([255, 0, 255, 0, 255, 0, 255].map(|b| [255, 0, b]));
    let video = Video::full_frame((120, 1), colours);
    assert_eq!(
        kinds_under(&video.definition(), &WCAG_2_3_1),
        Vec::<FlashKind>::new()
    );
}

#[test]
fn slow_red_excursions_need_the_same_pixels_on_each_date() {
    // A 10-degree window holds 850 pixels. Each 12 by 12 patch is below a
    // quarter. Together the patches exceed it in either relative phase.
    let ramp = [0, 61, 88, 110, 129, 147, 165, 183, 201, 220];
    for (offset, opposed, expected) in [
        (0, false, vec![Red]),
        (0, true, vec![Red]),
        (63, false, vec![]),
    ] {
        let layers = [0, 1].map(|patch| {
            let left = 74 + patch * 12;
            let region = crate::support::mask(192, 108, |x, y| {
                (left..left + 12).contains(&x) && (45..57).contains(&y)
            });
            let colours = (0_usize..128)
                .map(|frame| {
                    let delay = if patch == 1 { offset } else { 0 };
                    let time = frame.saturating_sub(delay).min(63);
                    let phase = 9 - (time % 18).abs_diff(9);
                    let blue = ramp[if patch == 1 && opposed {
                        9 - phase
                    } else {
                        phase
                    }];
                    [255, 0, blue]
                })
                .collect();
            (region, colours)
        });
        let definition = crate::support::layered((120, 1), layers.into());
        assert_eq!(
            kinds_under(&definition, &WCAG_2_3_1),
            expected,
            "delay {offset}, opposed {opposed}"
        );
    }
}
