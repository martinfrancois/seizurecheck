//! WCAG's slow red reading counts pixels that completed the same seven legs.

use core::num::NonZeroU64;

use seizurecheck_core::analysis::{Analysis, Analyzer, Failure, Verdict};
use seizurecheck_core::frame::Frame;
use seizurecheck_core::rule_set::{FlashKind::Red, ISO_9241_391, RuleSet, WCAG_2_3_1};
use seizurecheck_core::time_range::{Margins, Seconds, TimeRange};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::{ColourEncoding, Mask, VideoDefinition};

use crate::support::{
    BLACK, RED, Video, analyse, analyse_at_milliseconds, colour_of, core_frame_as, layered, mask,
    toggling,
};

const RATE: (u32, u32) = (120, 1);
// The endpoints are 0.2038 apart in u'v'. Only the ninth step exceeds 0.2
// from the starting extreme, in either direction. Eight steps stay below it.
const BLUE: [u16; 10] = [0, 61, 88, 110, 129, 147, 165, 183, 201, 220];

fn slow(frame: usize) -> [u16; 3] {
    let phase = 9 - (frame.min(63) % 18).abs_diff(9);
    [255, 0, BLUE[phase]]
}

fn patch((left, top): (u32, u32), width: u32, colours: Vec<[u16; 3]>) -> (Mask, Vec<[u16; 3]>) {
    let region = mask(192, 108, |x, y| {
        (left..left + width).contains(&x) && (top..top + 12).contains(&y)
    });
    (region, colours)
}

fn one_red(analysis: &Analysis) -> Failure {
    let result = &analysis.results[0];
    assert_eq!(result.verdict, Verdict::Fail);
    let [failure] = result.failures[..] else {
        panic!("expected one red failure, found {:?}", result.failures);
    };
    assert_eq!(failure.kind, Red);
    failure
}

fn check_patch(analysis: &Analysis, start: u64, end: u64) -> Failure {
    let failure = one_red(analysis);
    assert_eq!((failure.start.frame, failure.end.frame), (start, end));
    assert_eq!(failure.transitions, 7);
    assert_eq!((failure.area_pixels, failure.region_pixels), (288, 872));
    failure
}

#[test]
fn a_distant_fade_on_any_of_the_seven_dates_does_not_supply_the_patch_origin() {
    // The 24 by 12 patch starts at frame 140. Its entire burst takes 63 of
    // the 120 frames in a second. The distant fade starts at frame zero.
    let local = patch(
        (74, 45),
        24,
        (0_usize..204)
            .map(|i| slow(i.saturating_sub(140)))
            .collect(),
    );
    check_patch(
        &analyse(&layered(RATE, vec![local.clone()]), &[WCAG_2_3_1]),
        203,
        203,
    );
    let mut verdicts = Vec::new();
    for date in [149, 158, 167, 176, 185, 194, 203] {
        let colours = (0_usize..204)
            .map(|i| {
                let step = if i == 0 {
                    0
                } else {
                    i.saturating_sub(date - 9).clamp(1, 9)
                };
                [255, 0, BLUE[step]]
            })
            .collect();
        let video = layered(RATE, vec![local.clone(), patch((8, 4), 12, colours)]);
        let analysis = analyse(&video, &[WCAG_2_3_1]);
        verdicts.push(analysis.results[0].verdict);
        if analysis.results[0].verdict == Verdict::Fail {
            check_patch(&analysis, 203, 203);
        }
    }
    assert_eq!(verdicts, [Verdict::Fail; 7]);
}

#[test]
fn seven_shared_dates_count_only_pixels_whose_first_leg_fits() {
    // Adjacent 12 by 12 patches reach the same seven extrema, starting
    // at frame 149. Both fit in the window. Moving the first blue step of
    // one patch to frame 1 leaves only 144 pixels with seven complete legs.
    let fresh: Vec<_> = (0_usize..204)
        .map(|i| slow(i.saturating_sub(140)))
        .collect();
    for (early_step, expected) in [(false, Verdict::Fail), (true, Verdict::Pass)] {
        let mut second = fresh.clone();
        if early_step {
            second[1..=140].fill(slow(1));
        }
        let video = layered(
            RATE,
            vec![
                patch((74, 45), 12, fresh.clone()),
                patch((86, 45), 12, second),
            ],
        );
        assert_eq!(analyse(&video, &[WCAG_2_3_1]).results[0].verdict, expected);
    }
}

fn held_patch() -> VideoDefinition {
    let local = patch((74, 45), 24, (0..=120).map(slow).collect());
    let distant = patch((8, 4), 12, toggling(RED, [255, 0, 220], &[64], 121));
    layered(RATE, vec![local, distant])
}

#[test]
fn a_new_distant_event_keeps_the_completed_patch_until_its_first_origin_expires() {
    // Frame 63 completes the burst. At frame 120 its origin is one second old.
    check_patch(&analyse(&held_patch(), &[WCAG_2_3_1]), 63, 119);
}

#[test]
fn a_range_starting_after_the_distant_event_reports_the_remaining_failure() {
    let from = Seconds::new(3, NonZeroU64::new(5).expect("nonzero denominator"));
    check_patch(&analyse_from(&held_patch(), &WCAG_2_3_1, from), 72, 119);
}

fn analyse_from(video: &VideoDefinition, rule: &RuleSet, from: Seconds) -> Analysis {
    let colour = colour_of(video.colour_encoding);
    let mut frames = video
        .frames()
        .expect("a definition that renders")
        .map(|frame| core_frame_as(frame, colour))
        .peekable();
    let mut analyzer = Analyzer::new(
        std::slice::from_ref(rule),
        ViewingCondition::Default,
        *frames.peek().expect("the first frame").format(),
    )
    .expect("WCAG measures sRGB");
    analyzer
        .limit_to(
            TimeRange::new(from, None).expect("an open-ended range"),
            Margins::for_rule_sets(std::slice::from_ref(rule)),
        )
        .expect("the range starts before any frame is offered");
    while let Some(frame) = frames.next() {
        analyzer
            .offer(&frame, frames.peek().map(Frame::timestamp))
            .expect("frames in presentation order");
    }
    analyzer.finish().expect("frames inside the range")
}

fn sampled() -> Vec<[u16; 3]> {
    // Each jump takes one frame, so it starts at the frame before it. The
    // legs of `slow` start nine frames before the same dates.
    toggling(RED, [254, 1, 220], &[9, 18, 27, 36, 45, 54, 63], 64)
}

#[test]
fn groups_whose_legs_start_on_different_dates_do_not_pool_below_the_area_limit() {
    // Both 12 by 12 patches fit in one 35 by 26 window. Each group has
    // 144 pixels, below a quarter of the field's 872 pixels, even when all
    // seven dates coincide.
    let video = layered(
        RATE,
        vec![
            patch((74, 45), 12, (0..64).map(slow).collect()),
            patch((86, 45), 12, sampled()),
        ],
    );
    assert_eq!(
        analyse(&video, &[WCAG_2_3_1]).results[0].verdict,
        Verdict::Pass
    );
}

#[test]
fn overlapping_seven_date_groups_keep_their_own_areas_and_expiry_dates() {
    // A one-frame delay interleaves the dates. A nine-frame delay leaves
    // six shared dates. Only the 19 by 12 patch exceeds 218 pixels, a
    // quarter of the field's 872.
    for (delay, first_width, second_width, span) in [
        (1, 19, 12, (63, 119)),
        (1, 12, 19, (64, 120)),
        (9, 19, 12, (63, 119)),
        (9, 12, 19, (72, 128)),
    ] {
        let first = patch((74, 45), first_width, (0..130).map(slow).collect());
        let second = patch(
            (74 + first_width, 45),
            second_width,
            (0_usize..130)
                .map(|i| slow(i.saturating_sub(delay)))
                .collect(),
        );
        let analysis = analyse(&layered(RATE, vec![first, second]), &[WCAG_2_3_1]);
        let failure = one_red(&analysis);
        assert_eq!((failure.start.frame, failure.end.frame), span);
        assert_eq!((failure.area_pixels, failure.region_pixels), (228, 872));
    }
}

#[test]
fn equally_large_sampled_and_slow_areas_choose_the_first_window_in_row_order() {
    // A 35 by 26 window first covers a 24 by 12 patch eleven columns to
    // its left and fourteen rows above it, clipped at the picture edge.
    for (slow_at, sampled_at, first) in [
        ((120, 10), (40, 80), (109, 0)),
        ((120, 80), (40, 10), (29, 0)),
        ((40, 80), (120, 80), (29, 66)),
        ((120, 80), (40, 80), (29, 66)),
    ] {
        let video = layered(
            RATE,
            vec![
                patch(slow_at, 24, (0..64).map(slow).collect()),
                patch(sampled_at, 24, sampled()),
            ],
        );
        let analysis = analyse(&video, &[WCAG_2_3_1]);
        let failure = check_patch(&analysis, 63, 63);
        let window = failure.window.expect("WCAG measures a viewing window");
        assert_eq!(
            (window.left, window.top),
            first,
            "slow {slow_at:?}, sampled {sampled_at:?}"
        );
    }
}

#[test]
fn the_per_pixel_area_caveat_applies_only_to_the_sampled_failure() {
    // A frame without light has no red share, so only the sampled reading
    // counts a dark red against black. (120, 0, 0) is 0.04 in relative
    // luminance, below a general flash.
    let against_black = toggling([120, 0, 0], BLACK, &[9, 18, 27, 36, 45, 54, 63], 64);
    for (colours, expected) in [
        (against_black, true),
        (sampled(), false),
        ((0..64).map(slow).collect(), false),
    ] {
        let analysis = analyse(
            &Video::full_frame(RATE, colours).definition(),
            &[WCAG_2_3_1],
        );
        let failure = one_red(&analysis);
        let caveat = analysis.results[0]
            .not_evaluated_for_flash(&failure)
            .any(|reading| reading.id == "wcag-concurrent-flash-area");
        assert_eq!(caveat, expected);
    }
}

#[test]
fn the_first_leg_origin_must_be_inside_the_open_second_at_variable_frame_times() {
    // Frame 1 is the last held red. The seven endpoints have the same
    // timestamps in all three clips, ending at 1100 ms.
    let colours = std::iter::once(RED).chain((0..64).map(slow)).collect();
    let video = Video::full_frame(RATE, colours).definition();
    for (origin, expected) in [
        (99, Verdict::Pass),
        (100, Verdict::Pass),
        (101, Verdict::Fail),
    ] {
        let times: Vec<_> = [0, origin]
            .into_iter()
            .chain((1..=63).map(|step| 1100 - 14 * (63 - step)))
            .collect();
        let analysis = analyse_at_milliseconds(&video, &times, &[WCAG_2_3_1]);
        assert_eq!(analysis.results[0].verdict, expected, "origin {origin} ms");
        if expected == Verdict::Fail {
            let failure = one_red(&analysis);
            assert_eq!(
                (failure.start.timestamp.pts, failure.end.timestamp.pts),
                (1100, 1100)
            );
        }
    }
}

#[test]
fn four_blue_legs_and_three_green_legs_at_the_same_red_knot_add_up() {
    // Sixteen steps per leg keep all short comparisons below 0.15. At
    // fixed red 80 both axes span more than 0.24, with luminance below 0.1.
    // The red knot is a peak of the red share whichever component left it,
    // so seven legs are seven red transitions on either axis or on both.
    for (first_axis, last_axis, expected) in [
        (2, 2, Verdict::Fail),
        (1, 1, Verdict::Fail),
        (2, 1, Verdict::Fail),
    ] {
        let colours = (0_u16..=112)
            .map(|i| {
                let mut rgb = [80, 0, 0];
                let axis = if i <= 64 { first_axis } else { last_axis };
                rgb[axis] = 5 * (16 - (i % 32).abs_diff(16));
                rgb
            })
            .collect();
        let analysis = analyse(
            &Video::full_frame(RATE, colours).definition(),
            &[WCAG_2_3_1],
        );
        assert_eq!(
            analysis.results[0].verdict, expected,
            "axes {first_axis}, {last_axis}"
        );
    }
}

#[test]
fn a_frame_one_code_off_the_red_knot_does_not_hide_the_legs_on_either_side() {
    // (255, 1, 1) lowers the red share for one frame by less than a red
    // transition, so the red stays the peak the fifth leg starts from.
    for (bridge, expected) in [(RED, Verdict::Fail), ([255, 1, 1], Verdict::Fail)] {
        let colours = (0..=36)
            .map(slow)
            .chain([bridge, RED])
            .chain((37..64).map(slow))
            .collect();
        let analysis = analyse(
            &Video::full_frame(RATE, colours).definition(),
            &[WCAG_2_3_1],
        );
        assert_eq!(analysis.results[0].verdict, expected, "bridge {bridge:?}");
    }
}

#[test]
fn changing_green_codes_below_video_black_preserves_a_blue_leg() {
    // Limited-range BT.709 codes 8 and 9 both display zero green. The
    // blue ramp on this display covers the same red excursion as BLUE.
    let blue = [16, 77, 99, 117, 132, 147, 162, 176, 191, 207];
    for green in [[16, 16], [8, 9]] {
        let colours = (0_usize..64)
            .map(|i| [235, green[i % 2], blue[9 - (i % 18).abs_diff(9)]])
            .collect();
        let video = Video {
            colour_encoding: ColourEncoding::Bt709Video,
            ..Video::full_frame(RATE, colours)
        };
        let failure = one_red(&analyse(&video.definition(), &[WCAG_2_3_1]));
        assert_eq!((failure.start.frame, failure.transitions), (63, 7));
    }
}

#[test]
fn slow_red_uses_the_configured_whole_frame_area() {
    let mut rule = WCAG_2_3_1;
    rule.luminance_flash.area.region = seizurecheck_core::rule_set::Region::WholeFrame;
    let video = Video::full_frame(RATE, (0..64).map(slow).collect()).definition();
    let analysis = analyse(&video, &[rule]);
    let failure = one_red(&analysis);
    let ids: Vec<_> = analysis.results[0]
        .interpretations
        .iter()
        .map(|item| item.id)
        .collect();
    assert!(ids.contains(&"flash-area-is-counted-per-pixel"));
    assert!(!ids.contains(&"wcag-concurrent-flash-area"));
    assert_eq!(failure.window, None);
    assert_eq!(failure.area_pixels, failure.region_pixels);
}

#[test]
fn iso_counts_two_quick_returns_after_five_slow_red_legs() {
    // Each nine-step leg takes 153 ms. Only the last two changes fit the sampled
    // comparison and the return is within 1/65 s of the fifth slow crossing.
    let colours = (0..=45).map(slow).chain([RED, slow(9)]).collect();
    let video = Video::full_frame(RATE, colours).definition();
    let times: Vec<_> = (0..=45).map(|i| i * 17).chain([769, 773]).collect();
    let analysis = analyse_at_milliseconds(&video, &times, &[ISO_9241_391]);
    let failure = one_red(&analysis);
    assert_eq!((failure.start.frame, failure.end.frame), (47, 47));
}

#[test]
fn iso_excludes_the_130th_red_crossing_until_the_first_leaves_the_second() {
    // Frame 130 completes 130 changes. No more arrive. At frame 145 the first
    // crossing is a second old and the remaining 129 count again.
    let changes: Vec<_> = (1..=130).collect();
    let colours = toggling(RED, [255, 0, 220], &changes, 146);
    let video = Video::full_frame((144, 1), colours).definition();
    let analysis = analyse(&video, &[ISO_9241_391]);
    let spans: Vec<_> = analysis.results[0]
        .failures
        .iter()
        .map(|f| (f.kind, f.start.frame, f.end.frame))
        .collect();
    assert_eq!(spans, [(Red, 7, 129), (Red, 145, 145)]);
}

#[test]
fn seven_changes_within_the_fast_flash_merge_interval_count_as_two() {
    let mut rule = WCAG_2_3_1;
    rule.luminance_flash.merge_interval = seizurecheck_core::rule_set::TRACE_2024
        .luminance_flash
        .merge_interval;
    let colours = toggling(RED, [255, 0, 220], &[1, 2, 3, 4, 5, 6, 7], 8);
    let video = Video::full_frame((240, 1), colours).definition();
    assert_eq!(analyse(&video, &[rule]).results[0].verdict, Verdict::Pass);
    one_red(&analyse(&video, &[WCAG_2_3_1]));
}

#[test]
fn leaving_out_the_red_rule_removes_a_slow_red_only_failure() {
    let mut rule = WCAG_2_3_1;
    rule.interpretations = seizurecheck_core::rule_set::ITU_R_BT1702_3.interpretations;
    let video = Video::full_frame(RATE, (0..64).map(slow).collect()).definition();
    let analysis = analyse(&video, &[rule]);
    assert!(one_red(&analysis).lenient.removed_together);
    assert_eq!(
        analysis.results[0].verdict_under_lenient_readings,
        Verdict::Pass
    );
}

#[test]
fn two_in_window_origins_on_different_dates_do_not_supply_one_area() {
    let fresh: Vec<_> = (0_usize..100).map(|i| slow(i.saturating_sub(36))).collect();
    let mut early = fresh.clone();
    early[9..=36].fill(slow(1));
    let video = layered(
        RATE,
        vec![patch((74, 45), 12, fresh), patch((86, 45), 12, early)],
    );
    assert_eq!(
        analyse(&video, &[WCAG_2_3_1]).results[0].verdict,
        Verdict::Pass
    );
}

#[test]
fn a_custom_mix_of_wcag_red_and_ofcom_pacing_discloses_the_unevaluated_count() {
    use seizurecheck_core::rule_set::{Lenient, OFCOM_ANNEX_1, Stage};
    let mut rule = WCAG_2_3_1;
    rule.interpretations = OFCOM_ANNEX_1.interpretations;
    let reading = rule
        .interpretations
        .iter()
        .find(|reading| reading.id == "nine-frames-are-360-ms")
        .unwrap();
    assert!(matches!(
        OFCOM_ANNEX_1.lenient_of(reading),
        Lenient::Evaluated(_)
    ));
    let video = Video::full_frame(RATE, (0..64).map(slow).collect()).definition();
    let analysis = analyse(&video, &[rule]);
    let failure = one_red(&analysis);
    let pacing = analysis.results[0]
        .interpretations
        .iter()
        .find(|item| item.id == "leading-edge-spacing-on-synchronized-red")
        .unwrap();
    assert_eq!(
        rule.lenient_of(pacing),
        Lenient::NeedsASecondStage(Stage::Counting)
    );
    assert!(
        !analysis.results[0]
            .evaluated_for_flash(&failure)
            .any(|reading| reading.id == "nine-frames-are-360-ms")
    );
    assert!(
        analysis.results[0]
            .not_evaluated_for_flash(&failure)
            .any(|reading| reading.id == "leading-edge-spacing-on-synchronized-red")
    );
}

#[test]
fn a_fast_return_after_a_gradual_leg_discloses_the_merge() {
    let mut rule = WCAG_2_3_1;
    rule.interpretations = seizurecheck_core::rule_set::TRACE_2024.interpretations;
    rule.luminance_flash.merge_interval = seizurecheck_core::rule_set::TRACE_2024
        .luminance_flash
        .merge_interval;
    let colours = (0..=9).map(slow).chain([RED, slow(9)]).collect();
    let video = Video::full_frame(RATE, colours).definition();
    let times: Vec<_> = (0..=9).map(|i| i * 17).chain([157, 161]).collect();
    let analysis = analyse_at_milliseconds(&video, &times, &[rule]);
    assert!(
        analysis.results[0]
            .interpretations
            .iter()
            .any(|reading| reading.id == "fast-flashes-within-15-ms-merge")
    );
}

#[test]
fn close_pairs_on_opposite_sides_of_expiry_keep_the_applied_red_finding() {
    let mut rule = WCAG_2_3_1;
    rule.interpretations = seizurecheck_core::rule_set::OFCOM_ANNEX_1.interpretations;
    let mut colours = vec![RED];
    for (i, length) in [1, 1, 1, 9, 9, 9, 9, 9, 1, 1].into_iter().enumerate() {
        for step in 1..=length {
            let phase = step * 9 / length;
            colours.push([255, 0, BLUE[if i % 2 == 0 { phase } else { 9 - phase }]]);
        }
    }
    for frame in [120_u32, 121] {
        colours.resize(frame as usize + 1, RED);
        let video = Video::full_frame(RATE, colours.clone()).definition();
        let from = Seconds::new(frame.into(), NonZeroU64::new(120).expect("120 fps"));
        let analysis = analyse_from(&video, &rule, from);
        let failure = one_red(&analysis);
        assert_eq!(
            (failure.start.frame, failure.end.frame),
            (frame.into(), frame.into())
        );
        assert!(
            analysis.results[0]
                .not_evaluated_for_flash(&failure)
                .any(|reading| reading.id == "leading-edge-spacing-on-synchronized-red")
        );
    }
}
