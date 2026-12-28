//! Red flashes: pairs of opposing transitions between a saturated red and a
//! colour far enough from it on the CIE 1976 u'v' diagram, counted apart from
//! luminance flashes within the same limits.
//!
//! The rule sets share one definition: a red share of at least 0.8 of the
//! linear light, and a distance of more than 0.2, or of 0.2 or more under
//! the Trace Center 2024 proposal, compared on the exact fractions u' and v'
//! are.

use seizurecheck_core::analysis::{Bounds, Failure, FrameTime, Verdict};
use seizurecheck_core::frame::{TimeBase, Timestamp};
use seizurecheck_core::rule_set::FlashKind::{Luminance, Red};
use seizurecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RULE_SETS, RuleSet,
    TRACE_2024, WCAG_2_3_1,
};
use seizurecheck_testgen::{ColourEncoding, FRAME_RATES, FrameRate, PAL};

use crate::support::{
    ALL_FAIL, ALL_PASS, AT_MILLISECONDS, BLACK, BROADCAST, CONTENTS, Content, Fail, GREY, Pass,
    RED, Video, WHITE, all_fail_for, analyse, analyse_at_milliseconds, broadcast_verdicts,
    changing_at_milliseconds, interpretation_ids, kinds_at_milliseconds, kinds_under, repeated,
    toggling, verdicts_at_milliseconds,
};

const THIRTY: (u32, u32) = (30, 1);

/// The five verdicts when only the Trace Center's proposal, with its 66 ms, passes.
const ONLY_THE_PROPOSAL_PASSES: [Verdict; 5] = [Fail, Fail, Fail, Fail, Pass];

/// The rule sets that read gradual red changes beside the sampled one: WCAG through its
/// fine-pattern test, the others per pixel.
const GRADUAL_RED: [RuleSet; 5] = [
    WCAG_2_3_1,
    ITU_R_BT1702_3,
    OFCOM_ANNEX_1,
    ISO_9241_391,
    NHK_JBA_2020,
];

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

// The two pairs of colours that `docs/what-a-pass-does-not-cover.md` gives for red flashes that
// only the formula of WCAG 2.0, a change of more than 20 in (R - G - B) x 320, counts.

#[test]
fn a_saturated_red_and_a_brown_as_bright_and_0_19_apart_pass() {
    // (246, 20, 54) has a red share of 0.955. (160, 115, 83) is 0.1856 away, and both are
    // 40.72 cd/m2. (R - G - B) x 320 is 281 and 30, a change of 251.
    assert_eq!(
        flashing(8, [246, 20, 54], [160, 115, 83]).verdicts(),
        ALL_PASS
    );
}

#[test]
fn two_saturated_reds_pass() {
    // (255, 54, 54) has a red share of 0.931 and is 0.0433 from the red primary, 42.52 and 48.33
    // cd/m2. (R - G - B) x 320 is 320 and 296, a change of 24.
    assert_eq!(flashing(8, RED, [255, 54, 54]).verdicts(), ALL_PASS);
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
    // twelve transitions have one direction and count once under the
    // proposal.
    //
    // The other rule sets have no such 66 ms between the turning points of
    // the red share: the red is a peak, the cyan the next valley, and the
    // change between them counts, 15 red transitions a second.
    let colours = repeated(&[CYAN, RED, NEARLY_RED, NEARLY_RED], 12);
    assert_eq!(
        Video::full_frame(THIRTY, colours.clone()).verdicts(),
        ONLY_THE_PROPOSAL_PASSES
    );
    assert_eq!(gradual_kinds(THIRTY, colours), [Red]);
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
fn under_the_proposal_a_red_transition_counts_up_to_66_ms_after_its_first_frame_and_one_frame_later_does_not()
 {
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
        // at 24. The other rule sets still count the change from the red to
        // the cyan, which are turning points of the red share however far
        // apart.
        assert_eq!(
            red_over_nearly_red_to_cyan(frame_rate.pair(), between + 1).verdicts(),
            ONLY_THE_PROPOSAL_PASSES,
            "{frame_rate:?}"
        );
    }
}

#[test]
fn under_the_proposal_at_variable_frame_times_a_red_transition_counts_66_ms_after_its_first_frame_and_not_67()
 {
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
    // With 67 ms only the proposal passes. The others count each change
    // between the red and the cyan whatever time it takes.
    let (slower, times) = each_change_takes(67);
    assert_eq!(
        verdicts_at_milliseconds(&slower, &times),
        ONLY_THE_PROPOSAL_PASSES
    );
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
    // 15 ms. The plain ISO count still fails during the onset.
    assert_eq!(video.verdicts(), [Fail, Fail, Fail, Fail, Pass]);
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
    let analysis = analyse(&video.definition(), &[WCAG_2_3_1]);
    assert_eq!(
        analysis.results[0].failures[0].red_transition,
        Some(seizurecheck_core::analysis::RedTransition::GradualOnly)
    );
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
    // A 10-degree field holds 872.96 pixels. Each 12 by 12 patch is below a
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

/// The green and blue codes of one leg of a gradual flash that keeps red at
/// 255: from the red primary to (255, 60, 225), which is 0.2074 away in
/// u'v', 0.0867 brighter in relative luminance, and has a red share of
/// 0.556. Green rises early and blue late, so the path bends, and both
/// change at every step. The steps are 0.013 long, so two samples on
/// opposite sides of the saturated-red test up to eight steps apart are at
/// most 0.1073 apart.
const CURVED_LEG: [[u16; 2]; 17] = [
    [0, 0],
    [29, 13],
    [38, 43],
    [42, 63],
    [45, 80],
    [47, 95],
    [49, 108],
    [50, 120],
    [51, 132],
    [53, 144],
    [54, 155],
    [55, 166],
    [56, 178],
    [57, 189],
    [58, 201],
    [59, 213],
    [60, 225],
];

/// A gradual flash along `leg` and back: `legs` legs of `frames` frames
/// each, starting at the red primary. A leg of fewer than 16 frames leaves
/// samples out, and a longer one holds some for a second frame.
fn flash_along(leg: &[[u16; 2]; 17], frames: usize, legs: usize) -> Vec<[u16; 3]> {
    (0..=legs * frames)
        .map(|position| {
            let step = (16 * (position % frames) + frames / 2) / frames;
            let [green, blue] = leg[if (position / frames).is_multiple_of(2) {
                step
            } else {
                16 - step
            }];
            [255, green, blue]
        })
        .collect()
}

/// The kinds of flash WCAG fails for on a full frame, each kind once. Each
/// other rule set of [`GRADUAL_RED`] must fail for red exactly when WCAG
/// does: on a full frame its per-pixel reading and WCAG's fine-pattern test
/// keep the same pixels.
fn gradual_kinds(frame_rate: (u32, u32), colours: Vec<[u16; 3]>) -> Vec<FlashKind> {
    let definition = Video::full_frame(frame_rate, colours).definition();
    let mut kinds = kinds_under(&definition, &WCAG_2_3_1);
    kinds.dedup();
    for rule_set in &GRADUAL_RED[1..] {
        assert_eq!(
            kinds_under(&definition, rule_set).contains(&Red),
            kinds.contains(&Red),
            "{}",
            rule_set.standard
        );
    }
    kinds
}

#[test]
fn a_gradual_red_flash_along_a_curved_path_counts_without_the_66_ms() {
    // Legs of 16 frames at 120 frames per second are 3.75 flashes a second.
    // Green and blue move together, so no leg lies on one RGB axis, and no
    // comparison within 66 ms reaches 0.2.
    let gradual = flash_along(&CURVED_LEG, 16, 16);
    assert_eq!(gradual_kinds((120, 1), gradual.clone()), [Red]);
    // The proposal keeps its 66 ms and passes.
    assert_eq!(
        Video::full_frame((120, 1), gradual).verdicts(),
        ONLY_THE_PROPOSAL_PASSES
    );
    // The same two colours in turn, one frame each, fail all five for red.
    let [green, blue] = CURVED_LEG[16];
    let abrupt = toggling(RED, [255, green, blue], &[2, 3, 4, 5, 6, 7, 8], 40);
    assert_eq!(
        Video::full_frame(THIRTY, abrupt).kinds(),
        all_fail_for(&[Red])
    );
}

#[test]
fn a_gradual_red_flash_counts_when_seven_legs_fit_a_second_at_every_frame_rate() {
    // The red reading between turning points has no limit of time of its
    // own. What the frame rate moves is how many frames seven legs may take.
    for frame_rate in FRAME_RATES {
        let fits = (frame_rate.one_second - 1) / 7;
        for (frames, expected) in [(fits, vec![Red]), (fits + 1, vec![])] {
            assert_eq!(
                gradual_kinds(frame_rate.pair(), flash_along(&CURVED_LEG, frames, 16)),
                expected,
                "legs of {frames} frames at {frame_rate:?}"
            );
        }
    }
}

#[test]
fn a_gradual_red_flash_counts_when_seven_legs_fit_a_second_at_variable_frame_times() {
    // Frame 1 is the last held red, the turning point of the first leg.
    // Seven legs of eight frames follow, 14 ms apart, and end at 1100 ms.
    let colours: Vec<_> = core::iter::once(RED)
        .chain(flash_along(&CURVED_LEG, 8, 7))
        .collect();
    let video = Video::full_frame(AT_MILLISECONDS, colours).definition();
    for (origin, expected) in [(99, Pass), (100, Pass), (101, Fail)] {
        let times: Vec<_> = [0, origin]
            .into_iter()
            .chain((1..=56).map(|step| 1100 - 14 * (56 - step)))
            .collect();
        let analysis = analyse_at_milliseconds(&video, &times, &GRADUAL_RED);
        for result in &analysis.results {
            assert_eq!(
                result.verdict, expected,
                "origin {origin} ms under {}",
                result.rule_set.standard
            );
        }
    }
}

#[test]
fn a_gradual_red_excursion_must_end_more_than_0_2_from_its_turning_point() {
    // (255, 60, 218) is 0.19993 from the red primary and (255, 60, 219) is
    // 0.20100. The distance is one between two colours, so the frame rate
    // does not move this limit.
    let ending_at = |blue: u16| {
        let mut leg = CURVED_LEG;
        leg[16] = [60, blue];
        gradual_kinds((120, 1), flash_along(&leg, 16, 16))
    };
    assert_eq!(ending_at(218), []);
    assert_eq!(ending_at(219), [Red]);
}

#[test]
fn one_gradual_red_fade_and_six_gradual_red_changes_pass() {
    let held = |legs: usize| {
        let mut colours = flash_along(&CURVED_LEG, 16, legs);
        let last = colours[colours.len() - 1];
        colours.resize(colours.len() + 240, last);
        colours
    };
    assert_eq!(gradual_kinds((120, 1), held(1)), []);
    assert_eq!(gradual_kinds((120, 1), held(6)), []);
    assert_eq!(gradual_kinds((120, 1), held(7)), [Red]);
}

#[test]
fn gradual_red_changes_that_take_a_second_each_pass() {
    // Eight drifts along the curved leg, each a second long, are eight red
    // transitions with no two inside one second.
    assert_eq!(
        gradual_kinds((120, 1), flash_along(&CURVED_LEG, 120, 8)),
        []
    );
}

#[test]
fn a_small_reversal_inside_a_gradual_red_leg_does_not_hide_the_leg() {
    // Each rise steps back once, from the seventh sample to the sixth, and
    // each fall steps forward once. The red share turns there, and neither
    // turn is a red transition.
    let rise = [0, 1, 2, 3, 4, 5, 6, 5, 8, 9, 10, 11, 12, 13, 14, 15];
    let colour = |index: usize| {
        let [green, blue] = CURVED_LEG[index];
        [255, green, blue]
    };
    let cycle: Vec<_> = rise
        .iter()
        .chain(&[16])
        .chain(rise[1..].iter().rev())
        .map(|&index| colour(index))
        .collect();
    assert_eq!(gradual_kinds((120, 1), repeated(&cycle, 8)), [Red]);
}

#[test]
fn a_gradual_red_flash_whose_farthest_red_is_not_its_share_peak_passes() {
    // One limit this reading keeps. The dark yellow (59, 52, 0) has a red
    // share of 0.560. The path goes to (128, 0, 64), share 0.808 and 0.2028
    // away, on to (96, 32, 0), share 0.890 and 0.1418 away, and back the
    // same way: 3.75 times a second at 120 frames per second, with every
    // comparison within 66 ms below 0.2. The peak of the share is the red
    // that is too close to the yellow, so no fall from it counts. Comparing
    // every red of the excursion with the yellow would count seven.
    const VALLEY: [u16; 3] = [59, 52, 0];
    const FAR_RED: [u16; 3] = [128, 0, 64];
    let rise = [
        [65, 47, 6],
        [72, 43, 12],
        [78, 38, 17],
        [84, 33, 23],
        [90, 28, 29],
        [97, 24, 35],
        [103, 19, 41],
        [109, 14, 47],
        [115, 9, 52],
        [122, 5, 58],
        FAR_RED,
        [122, 6, 51],
        [115, 13, 38],
        [109, 19, 26],
        [102, 26, 13],
        [96, 32, 0],
    ];
    let cycle: Vec<_> = core::iter::once(VALLEY)
        .chain(rise)
        .chain(rise[..15].iter().rev().copied())
        .collect();
    assert_eq!(
        Video::full_frame((120, 1), repeated(&cycle, 8)).verdicts(),
        ALL_PASS
    );
    // The yellow and the far red in turn, one frame each, fail for red.
    let abrupt = toggling(VALLEY, FAR_RED, &[2, 3, 4, 5, 6, 7, 8], 40);
    assert_eq!(
        Video::full_frame(THIRTY, abrupt).kinds(),
        all_fail_for(&[Red])
    );
}

/// The first colour of [`FOUR_LEGS`] and the lowest red share of the cycle.
const FIRST_RED: [u16; 3] = [255, 0, 90];
const YELLOW: [u16; 3] = [143, 143, 0];

/// A cycle whose red share turns four times, in legs of eight steps that are
/// straight in linear light: from the red (255, 0, 90), share 0.907, to the
/// magenta (255, 0, 248), 0.1876 away, to the red (255, 93, 0), share 0.901
/// and 0.2060 from the magenta, to the yellow (143, 143, 0), 0.1650 away, and
/// back to the first red, 0.2287 from the yellow. Neighbouring turns are red
/// transitions in one direction only.
const FOUR_LEGS: [[u16; 3]; 32] = [
    FIRST_RED,
    [255, 0, 125],
    [255, 0, 151],
    [255, 0, 173],
    [255, 0, 191],
    [255, 0, 207],
    [255, 0, 222],
    [255, 0, 235],
    [255, 0, 248],
    [255, 31, 234],
    [255, 46, 218],
    [255, 57, 201],
    [255, 66, 182],
    [255, 74, 160],
    [255, 81, 133],
    [255, 87, 96],
    [255, 93, 0],
    [245, 101, 0],
    [233, 108, 0],
    [222, 115, 0],
    [209, 121, 0],
    [195, 127, 0],
    [180, 133, 0],
    [163, 138, 0],
    YELLOW,
    [163, 135, 30],
    [180, 125, 44],
    [195, 115, 55],
    [209, 104, 64],
    [222, 90, 71],
    [233, 74, 78],
    [245, 52, 84],
];

/// The order in which a flash goes through [`FOUR_LEGS`].
#[derive(Clone, Copy, Debug)]
enum Order {
    /// Neighbouring turns are red transitions to a red only.
    AsListed,
    /// Neighbouring turns are red transitions from a red only.
    Reversed,
}

/// `legs` legs of `frames` frames each through [`FOUR_LEGS`], after ten
/// frames of the first red and before 30 of the colour they end at.
fn through_four_colours(order: Order, frames: usize, legs: usize) -> Vec<[u16; 3]> {
    let held = |frame: usize| frame.clamp(10, 10 + legs * frames) - 10;
    (0..40 + legs * frames)
        .map(|frame| {
            let step = (8 * held(frame) + frames / 2) / frames % 32;
            FOUR_LEGS[match order {
                Order::AsListed => step,
                Order::Reversed => (32 - step) % 32,
            }]
        })
        .collect()
}

#[test]
fn a_gradual_red_flash_whose_share_turns_four_times_a_cycle_fails() {
    // 3.75 cycles a second. The first red and the yellow are a red transition
    // apart both ways, and the turns between them are none that lead back.
    for order in [Order::AsListed, Order::Reversed] {
        let gradual = through_four_colours(order, 8, 56);
        assert_eq!(gradual_kinds((120, 1), gradual.clone()), [Red], "{order:?}");
        // The proposal keeps its 66 ms and passes.
        assert_eq!(
            Video::full_frame((120, 1), gradual).verdicts(),
            ONLY_THE_PROPOSAL_PASSES,
            "{order:?}"
        );
    }
    // The first red and the yellow in turn, one frame each, fail for red.
    let abrupt = toggling(YELLOW, FIRST_RED, &[2, 3, 4, 5, 6, 7, 8], 40);
    assert_eq!(gradual_kinds(THIRTY, abrupt), [Red]);
}

#[test]
fn a_red_flash_through_four_colours_counts_when_thirteen_legs_fit_a_second() {
    // Seven transitions are three cycles and the leg between the yellow and
    // the first red.
    for frame_rate in FRAME_RATES {
        let fits = (frame_rate.one_second - 1) / 13;
        for order in [Order::AsListed, Order::Reversed] {
            for (frames, expected) in [(fits, vec![Red]), (fits + 1, vec![])] {
                assert_eq!(
                    gradual_kinds(frame_rate.pair(), through_four_colours(order, frames, 56)),
                    expected,
                    "legs of {frames} frames at {frame_rate:?}, {order:?}"
                );
            }
        }
    }
}

#[test]
fn three_cycles_through_four_colours_pass() {
    // Twelve legs make six transitions at most. In the listed order the first
    // legs make one that starts too early, so seven inside a second take
    // twenty legs.
    for order in [Order::AsListed, Order::Reversed] {
        for (legs, expected) in [(4, vec![]), (12, vec![]), (20, vec![Red])] {
            assert_eq!(
                gradual_kinds((120, 1), through_four_colours(order, 8, legs)),
                expected,
                "{legs} legs, {order:?}"
            );
        }
    }
}

#[test]
fn a_red_flash_through_four_colours_must_reach_0_2_between_the_first_red_and_the_yellow() {
    // The yellow (168, 137, 0) is 0.1992 from the first red and (168, 139, 0)
    // is 0.2015. No other pair comes to 0.2 that
    // did not in the cycle above.
    let near = [
        [246, 100, 0],
        [237, 106, 0],
        [227, 112, 0],
        [217, 118, 0],
        [206, 123, 0],
        [195, 128, 0],
        [182, 132, 0],
        [168, 137, 0],
        [182, 129, 30],
        [195, 120, 44],
        [206, 110, 55],
        [217, 99, 64],
        [227, 86, 71],
        [237, 71, 78],
        [246, 49, 84],
    ];
    let far = [
        [246, 100, 0],
        [237, 107, 0],
        [227, 113, 0],
        [217, 119, 0],
        [206, 124, 0],
        [195, 129, 0],
        [182, 134, 0],
        [168, 139, 0],
        [182, 131, 30],
        [195, 122, 44],
        [206, 112, 55],
        [217, 101, 64],
        [227, 88, 71],
        [237, 72, 78],
        [246, 50, 84],
    ];
    for (legs_of_the_yellow, expected) in [(near, vec![]), (far, vec![Red])] {
        let mut cycle = FOUR_LEGS;
        cycle[17..].copy_from_slice(&legs_of_the_yellow);
        let mut colours = repeated(&cycle, 14);
        assert_eq!(gradual_kinds((120, 1), colours.clone()), expected);
        // The other way round the magenta follows the second red, 0.2060 from
        // it, and has a lower share than these yellows. Those two alone make a
        // red flash.
        colours.reverse();
        assert_eq!(gradual_kinds((120, 1), colours), [Red], "reversed");
    }
}

#[test]
fn a_frame_without_light_starts_a_flash_through_four_colours_over() {
    // A black frame every 64 frames leaves room for four transitions.
    for order in [Order::AsListed, Order::Reversed] {
        let mut colours = through_four_colours(order, 8, 56);
        for black in colours.iter_mut().skip(20).step_by(64) {
            *black = [0; 3];
        }
        assert_eq!(gradual_kinds((120, 1), colours), [], "{order:?}");
    }
}

/// A red with a red share of 0.900, above the reds the two flashes below
/// start from and less than 0.2 from their other colours.
const PURER_RED: [u16; 3] = [96, 30, 0];

/// One frame of blue and 20 of `PURER_RED` before `flash`, so the pixel has
/// a red transition into a red of higher share than any the flash shows.
fn after_a_purer_red(flash: impl IntoIterator<Item = [u16; 3]>) -> Vec<[u16; 3]> {
    core::iter::once([0, 0, 255])
        .chain([PURER_RED; 20])
        .chain(flash)
        .collect()
}

#[test]
fn a_flash_along_one_component_counts_after_a_red_of_higher_share() {
    // Only green changes, between (96, 0, 33), share 0.885, and
    // (96, 98, 33), which are 0.2244 apart. (96, 98, 33) is 0.1665 from the
    // purer red, which stays the peak of the red share for the whole video.
    // The reading along one component measures each leg from its own first
    // colour, so seven legs of 16 frames at 120 frames per second count.
    let flash = |frames: u16| {
        let legs = (0..=7 * frames).map(move |position| {
            let step = position % frames;
            let green = if (position / frames).is_multiple_of(2) {
                step
            } else {
                frames - step
            };
            [96, 98 * green / frames, 33]
        });
        after_a_purer_red(core::iter::repeat_n([96, 0, 33], 19).chain(legs))
    };
    assert_eq!(gradual_kinds((120, 1), flash(16)), [Red]);
    // Seven legs of 18 frames do not fit in a second.
    assert_eq!(gradual_kinds((120, 1), flash(18)), []);
}

#[test]
fn a_gradual_red_flash_counts_after_a_red_of_higher_share() {
    // Green and blue both change, from (96, 0, 31), share 0.895, to
    // (96, 94, 51), which is 0.2187 away and 0.1628 from the purer red. The
    // fall from the purer red to that colour is no red transition, so the
    // first leg does not count. The rise back is one, measured from the
    // lowest share since the peak, and so is every leg after it.
    const LEG: [[u16; 2]; 17] = [
        [0, 31],
        [11, 31],
        [22, 31],
        [32, 32],
        [41, 32],
        [50, 33],
        [57, 34],
        [64, 35],
        [70, 36],
        [76, 37],
        [81, 39],
        [85, 40],
        [88, 42],
        [91, 44],
        [93, 46],
        [94, 49],
        [94, 51],
    ];
    let flash = |legs| {
        let colours = flash_along(&LEG, 16, legs);
        after_a_purer_red(
            colours
                .into_iter()
                .map(|[_, green, blue]| [96, green, blue]),
        )
    };
    assert_eq!(gradual_kinds((120, 1), flash(8)), [Red]);
    assert_eq!(gradual_kinds((120, 1), flash(7)), []);
}

#[test]
fn the_qualifying_red_pair_can_reach_past_the_preceding_frame() {
    // Nearly red is too close to the red primary to qualify. A sample of
    // adjacent frames would give the wrong endpoint on every change.
    let video = red_over_nearly_red_to_cyan(THIRTY, 1);
    let direct = Video::full_frame(THIRTY, repeated(&[RED, CYAN], 15));
    let first_pair = |video: &Video| {
        analyse(&video.definition(), &[TRACE_2024]).results[0].failures[0].red_transition
    };
    assert!(matches!(
        first_pair(&direct),
        Some(seizurecheck_core::analysis::RedTransition::Measured { .. })
    ));
    assert_eq!(first_pair(&video), first_pair(&direct));
}

#[test]
fn a_red_failure_with_two_different_pairs_does_not_pick_one() {
    use crate::support::{layered, mask};
    let video = layered(
        THIRTY,
        vec![
            (mask(64, 36, |_, y| y < 18), repeated(&[RED, GREY], 15)),
            (mask(64, 36, |_, y| y >= 18), repeated(&[RED, CYAN], 15)),
        ],
    );
    let analysis = analyse(&video, &[ITU_R_BT1702_3]);
    assert_eq!(
        analysis.results[0].failures[0].red_transition,
        Some(seizurecheck_core::analysis::RedTransition::NoCommonPair)
    );
}

#[test]
fn an_unrelated_red_change_cannot_describe_a_failure_after_expiry() {
    use crate::support::{layered, mask};
    let video = layered(
        (144, 1),
        vec![
            (
                mask(16, 8, |x, _| x < 8),
                toggling(GREY, RED, &(1..=130).collect::<Vec<_>>(), 150),
            ),
            (
                mask(16, 8, |x, y| x == 15 && y == 7),
                toggling(BLACK, RED, &[145], 150),
            ),
        ],
    );
    let analysis = analyse(&video, &[ISO_9241_391]);
    let failure = analysis.results[0]
        .failures
        .iter()
        .find(|f| f.kind == Red && f.start.frame == 145)
        .expect("the held patch drops from 130 changes to 129");
    assert_eq!(
        failure.red_transition,
        Some(seizurecheck_core::analysis::RedTransition::NoCommonPair)
    );
}

#[test]
fn replacing_an_expired_start_does_not_hide_the_new_red_pair() {
    use crate::support::{layered, mask};
    let video = layered(
        (130, 1),
        vec![
            (
                mask(16, 8, |x, _| x < 8),
                toggling(GREY, RED, &(1..=131).collect::<Vec<_>>(), 132),
            ),
            (
                mask(16, 8, |x, _| x >= 8),
                toggling(GREY, RED, &(125..=131).collect::<Vec<_>>(), 132),
            ),
        ],
    );
    let analysis = analyse(&video, &[ISO_9241_391]);
    let failure = analysis.results[0]
        .failures
        .iter()
        .find(|f| f.kind == Red && f.start.frame == 131)
        .expect("the second patch has seven changes");
    assert!(matches!(
        failure.red_transition,
        Some(seizurecheck_core::analysis::RedTransition::Measured { .. })
    ));
}

#[test]
fn two_expiries_and_one_new_start_return_below_the_iso_upper_bound() {
    // At 1015 ms the changes at 7 and 14 ms both leave the second.
    let times: Vec<i64> = (0..=130).map(|i| i * 7).chain([1015]).collect();
    let video = Video::full_frame(
        AT_MILLISECONDS,
        toggling(GREY, RED, &(1..=131).collect::<Vec<_>>(), times.len()),
    );
    let analysis = analyse_at_milliseconds(&video.definition(), &times, &[ISO_9241_391]);
    let failure = analysis.results[0]
        .failures
        .iter()
        .find(|f| f.kind == Red && f.start.frame == 131)
        .expect("two expired runs and one new run leave 129");
    assert_eq!(
        failure.red_transition,
        Some(seizurecheck_core::analysis::RedTransition::NoCommonPair)
    );
}
