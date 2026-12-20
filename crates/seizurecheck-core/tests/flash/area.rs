//! The area limit of ITU-R BT.1702-3, Ofcom and ISO 9241-391: the flash area
//! must be more than a quarter of the frame. `windows.rs` has the area limits
//! of WCAG 2.3.1 and the Trace Center 2024 proposal.

use seizurecheck_testgen::{ColourEncoding, Layer, Mask, PAL, Rational, VideoDefinition};

use crate::support::{
    BLACK, BroadcastVerdicts, CONTENTS, Fail, Pass, Video, WHITE, broadcast_verdicts, toggling,
};

const ALL_PASS: BroadcastVerdicts = [Pass; 3];
const ALL_FAIL: BroadcastVerdicts = [Fail; 3];

/// Seven transitions within a quarter of a second on the first `area_pixels`
/// pixels of a frame.
fn flashing_area(width: u32, height: u32, area_pixels: usize) -> BroadcastVerdicts {
    let video = Video {
        width,
        height,
        bit_depth: 8,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate: (30, 1),
        background: BLACK,
        area_pixels,
        colours: toggling(BLACK, WHITE, &[2, 3, 4, 5, 6, 7, 8], 12),
    };
    broadcast_verdicts(&video.definition())
}

#[test]
fn exactly_a_quarter_of_the_frame_passes() {
    assert_eq!(flashing_area(8, 8, 16), ALL_PASS);
}

#[test]
fn one_pixel_more_than_a_quarter_of_the_frame_fails() {
    assert_eq!(flashing_area(8, 8, 17), ALL_FAIL);
}

// The flash area is a count of the pixels that each exceed the count limit
// at one frame, so the frame rate can't move its limit, and the content
// changes only which changes are transitions. The tests at 30 frames per
// second decide it; this one checks it at 25 on every kind of content.

#[test]
fn a_quarter_of_the_frame_passes_and_one_pixel_more_fails_at_25_frames_per_second() {
    for content in CONTENTS {
        let flashing = |area_pixels| {
            let colours = toggling(content.black, content.bright, &[2, 3, 4, 5, 6, 7, 8], 12);
            let video = Video {
                width: 8,
                height: 8,
                area_pixels,
                ..Video::of(content, PAL.pair(), colours)
            };
            broadcast_verdicts(&video.definition())
        };
        assert_eq!(flashing(16), ALL_PASS, "{content:?}");
        assert_eq!(flashing(17), ALL_FAIL, "{content:?}");
    }
}

#[test]
fn a_frame_without_an_exact_quarter_is_measured_in_whole_pixels() {
    // A quarter of 30 pixels is 7.5.
    assert_eq!(flashing_area(6, 5, 7), ALL_PASS);
    assert_eq!(flashing_area(6, 5, 8), ALL_FAIL);
}

#[test]
fn a_quarter_of_a_1920_by_1080_frame_is_518_400_pixels() {
    assert_eq!(flashing_area(1920, 1080, 518_400), ALL_PASS);
    assert_eq!(flashing_area(1920, 1080, 518_401), ALL_FAIL);
}

/// Eight by eight pixels with two areas that each show their own colours.
/// Area one is the first `first_pixels` pixels in row order, area two the
/// `second_pixels` after them.
fn two_areas(
    first_pixels: usize,
    first_colours: Vec<[u16; 3]>,
    second_pixels: usize,
    second_colours: Vec<[u16; 3]>,
) -> VideoDefinition {
    let mask = |from: usize, count: usize| {
        let covered = (0..64)
            .map(|pixel| (from..from + count).contains(&pixel))
            .collect();
        Mask::new(8, 8, covered).expect("one value per pixel")
    };
    VideoDefinition {
        width: 8,
        height: 8,
        bit_depth: 8,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate: Rational {
            numerator: 30,
            denominator: 1,
        },
        lead_in: 0,
        background: BLACK,
        layers: vec![
            Layer {
                mask: mask(0, first_pixels),
                colours: first_colours.into_iter().map(Some).collect(),
            },
            Layer {
                mask: mask(first_pixels, second_pixels),
                colours: second_colours.into_iter().map(Some).collect(),
            },
        ],
    }
}

#[test]
fn two_areas_that_flash_out_of_step_add_up() {
    // 10 and 10 of 64 pixels. Neither area is over a quarter. Each pixel sees
    // seven transitions, the two areas at different frames.
    let even = toggling(BLACK, WHITE, &[2, 4, 6, 8, 10, 12, 14], 20);
    let odd = toggling(BLACK, WHITE, &[3, 5, 7, 9, 11, 13, 15], 20);
    assert_eq!(broadcast_verdicts(&two_areas(10, even, 10, odd)), ALL_FAIL);
}

#[test]
fn two_areas_under_a_quarter_together_pass() {
    let even = toggling(BLACK, WHITE, &[2, 4, 6, 8, 10, 12, 14], 20);
    let odd = toggling(BLACK, WHITE, &[3, 5, 7, 9, 11, 13, 15], 20);
    assert_eq!(broadcast_verdicts(&two_areas(8, even, 8, odd)), ALL_PASS);
}

#[test]
fn transitions_of_different_pixels_do_not_add_up_to_a_count() {
    // The frame as a whole changes eight times in half a second, but no
    // pixel sees more than four transitions.
    let first = toggling(BLACK, WHITE, &[2, 4, 6, 8], 20);
    let second = toggling(BLACK, WHITE, &[9, 11, 13, 15], 20);
    assert_eq!(
        broadcast_verdicts(&two_areas(32, first, 32, second)),
        ALL_PASS
    );
}

#[test]
fn a_flashing_area_next_to_a_slower_one_counts_alone() {
    // 17 pixels flash seven times, 40 more only four times.
    let fast = toggling(BLACK, WHITE, &[2, 4, 6, 8, 10, 12, 14], 20);
    let slow = toggling(BLACK, WHITE, &[2, 4, 6, 8], 20);
    assert_eq!(
        broadcast_verdicts(&two_areas(17, fast.clone(), 40, slow.clone())),
        ALL_FAIL
    );
    assert_eq!(broadcast_verdicts(&two_areas(16, fast, 40, slow)), ALL_PASS);
}

/// Two adjacent 12 by 12 patches in a WCAG field of 872.96 pixels. A single patch
/// is below a quarter, while both patches together cover 288 pixels.
fn wcag_patch_bursts(
    first: &[usize],
    second: &[usize],
    opposite: bool,
    low: [u16; 3],
    high: [u16; 3],
) -> VideoDefinition {
    let length = first.iter().chain(second).max().copied().unwrap_or(0) + 5;
    let patch = |left: usize, colours: Vec<[u16; 3]>| Layer {
        mask: Mask::new(
            192,
            108,
            (0..192 * 108)
                .map(|i| (left..left + 12).contains(&(i % 192)) && (45..57).contains(&(i / 192)))
                .collect(),
        )
        .expect("one mask value per pixel"),
        colours: colours.into_iter().map(Some).collect(),
    };
    let second_colours = if opposite {
        toggling(high, low, second, length)
    } else {
        toggling(low, high, second, length)
    };
    VideoDefinition {
        width: 192,
        height: 108,
        bit_depth: 8,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate: Rational {
            numerator: 120,
            denominator: 1,
        },
        lead_in: 0,
        background: low,
        layers: vec![
            patch(74, toggling(low, high, first, length)),
            patch(86, second_colours),
        ],
    }
}

#[test]
fn wcag_distinguishes_sequential_patch_bursts_from_overlapping_bursts() {
    use crate::support::{analyse, kinds_under};
    use seizurecheck_core::rule_set::{FlashKind, WCAG_2_3_1};

    let first = [1, 2, 3, 4, 5, 6, 7];
    for (low, high, kind) in [
        ([255, 0, 0], [255, 0, 220], FlashKind::Red),
        (BLACK, WHITE, FlashKind::Luminance),
    ] {
        for second in [
            &[][..],
            &[8, 9, 10, 11, 12, 13, 14],
            &[64, 65, 66, 67, 68, 69, 70],
        ] {
            let video = wcag_patch_bursts(&first, second, false, low, high);
            let analysis = analyse(&video, &[WCAG_2_3_1]);
            let result = &analysis.results[0];
            assert!(result.failures.is_empty(), "{kind:?} {second:?}");
            assert!(result.transition_counts.is_empty(), "{kind:?} {second:?}");
        }
        for opposite in [false, true] {
            let video = wcag_patch_bursts(&first, &first, opposite, low, high);
            assert_eq!(kinds_under(&video, &WCAG_2_3_1), [kind]);
        }
        let even = [2, 4, 6, 8, 10, 12, 14];
        let odd = [3, 5, 7, 9, 11, 13, 15];
        let staggered = wcag_patch_bursts(&even, &odd, false, low, high);
        assert_eq!(kinds_under(&staggered, &WCAG_2_3_1), [kind]);
    }
}

#[test]
fn wcag_keeps_a_shared_rise_that_started_before_the_counting_second() {
    use crate::support::kinds_under;
    use seizurecheck_core::rule_set::{FlashKind, WCAG_2_3_1};

    for last in [120, 121] {
        let a = [2, 3, 4, 5, 6, 7, 8];
        let b = [9, 27, 45, 63, 81, 99, last];
        let mut video = wcag_patch_bursts(&a, &b, false, BLACK, [96; 3]);
        // Each first rise needs the shared change to 64. Patch B holds that
        // level through frame 8 before it completes the rise to 96.
        video.layers[0].colours[1] = Some([64; 3]);
        video.layers[1].colours[1..9].fill(Some([64; 3]));
        assert_eq!(
            kinds_under(&video, &WCAG_2_3_1),
            [FlashKind::Luminance],
            "{last}"
        );
    }
}

#[test]
fn wcag_includes_the_lookback_of_a_sampled_red_run_at_the_window_edge() {
    use crate::support::kinds_under;
    use seizurecheck_core::rule_set::{FlashKind, WCAG_2_3_1};

    // The intermediate blue code lies within 0.2 of both endpoints. Only
    // the full 0 to 220 change qualifies, starting at the shared first step.
    let a = [2, 3, 4, 5, 6, 7, 8];
    for last in [240, 241] {
        let b = [9, 42, 75, 108, 141, 184, last];
        let mut video = wcag_patch_bursts(&a, &b, false, [255, 0, 0], [255, 0, 220]);
        video.frame_rate.numerator = 240;
        video.layers[0].colours[1] = Some([255, 0, 100]);
        video.layers[1].colours[1..9].fill(Some([255, 0, 100]));
        assert_eq!(kinds_under(&video, &WCAG_2_3_1), [FlashKind::Red], "{last}");
    }
}

#[test]
fn wcag_excludes_a_large_change_exactly_one_second_before_single_step_flashes() {
    use crate::support::{analyse_frames, at_milliseconds};
    use seizurecheck_core::rule_set::{FlashKind, WCAG_2_3_1};
    use seizurecheck_core::viewing_condition::ViewingCondition;

    // The first change covers both patches. The seven changes in each
    // later burst are single steps. The initial jump ends at 10 ms.
    let a = [1, 2, 3, 4, 5, 6, 7, 8];
    let b = [1, 9, 10, 11, 12, 13, 14, 15];
    let video = wcag_patch_bursts(&a, &b, false, BLACK, WHITE);
    for (last, fails) in [(1009, true), (1010, false)] {
        let times = [
            0, 10, 100, 113, 151, 170, 205, 219, 240, 310, 375, 407, 500, 615, 750, last, 1050,
            1100, 1150, 1250,
        ];
        let analysis = analyse_frames(
            ViewingCondition::Default,
            at_milliseconds(&video, &times),
            &[WCAG_2_3_1],
        );
        // At the large first change both patches gained a run. The fallback
        // can already fail earlier: check this individual frame, not the clip.
        let present = analysis.results[0]
            .failures
            .iter()
            .any(|f| f.kind == FlashKind::Luminance && f.start.frame <= 15 && f.end.frame >= 15);
        assert_eq!(present, fails, "{last}");
    }
}

#[test]
fn a_whole_frame_tier_keeps_its_counts_when_a_window_bound_is_requested() {
    use crate::support::analyse;
    use seizurecheck_core::rule_set::NHK_JBA_2020;

    let a = toggling(BLACK, WHITE, &[1, 2, 3, 4, 5, 6, 7], 20);
    let b = toggling(BLACK, WHITE, &[8, 9, 10, 11, 12, 13, 14], 20);
    let mut whole_frame = NHK_JBA_2020;
    whole_frame.luminance_flash.bound_concurrent_area = true;
    let result = analyse(&two_areas(10, a, 10, b), &[NHK_JBA_2020, whole_frame]);
    let expected = &result.results[0];
    let bounded = &result.results[1];
    assert!(
        expected
            .failures
            .iter()
            .any(|f| f.limit == seizurecheck_core::analysis::Limit::RelaxedStrength)
    );
    assert!(
        expected
            .transition_counts
            .iter()
            .any(|stretch| stretch.count >= 7)
    );
    assert_eq!(bounded.transition_counts, expected.transition_counts);
    assert_eq!(bounded.failures, expected.failures);
}

#[test]
fn an_expired_grey_rise_does_not_join_two_separate_red_bursts() {
    use crate::support::analyse;
    use seizurecheck_core::rule_set::WCAG_2_3_1;

    let a = [4, 5, 6, 7, 8, 9, 10];
    let b = [116, 117, 118, 119, 120, 121, 122];
    let mut video = wcag_patch_bursts(&a, &b, false, [255, 0, 0], [255, 0, 220]);
    let mut grey = vec![Some([96; 3]); video.layers[0].colours.len()];
    grey[0] = Some(BLACK);
    grey[1] = Some([64; 3]);
    video.layers.push(Layer {
        mask: Mask::new(
            192,
            108,
            (0..192 * 108).map(|i| i == 45 * 192 + 74).collect(),
        )
        .expect("one value per pixel"),
        colours: grey,
    });
    let analysis = analyse(&video, &[WCAG_2_3_1]);
    let result = &analysis.results[0];
    assert_eq!(result.failures.len(), 0);
    assert_eq!(result.transition_counts.len(), 0);
}

#[test]
fn a_sampled_red_source_leaves_the_area_bound_at_every_frame_rate() {
    use crate::support::analyse;
    use seizurecheck_core::rule_set::WCAG_2_3_1;
    use seizurecheck_testgen::FRAME_RATES;

    for rate in FRAME_RATES {
        // Frame 1 changes both patches. Keep seven A runs after the last
        // event whose sampled lookback can still reach that shared step.
        let last_using_shared = 1 + rate.within_66_ms;
        let a_end = last_using_shared + 7;
        let a: Vec<_> = (1..=a_end).collect();
        let boundary = last_using_shared + rate.one_second;
        for (last, fails) in [(boundary - 1, true), (boundary, false)] {
            let b = [
                1,
                a_end + 1,
                a_end + 2,
                a_end + 3,
                a_end + 4,
                a_end + 5,
                a_end + 6,
                last,
            ];
            let mut video = wcag_patch_bursts(&a, &b, false, [255, 0, 0], [255, 0, 220]);
            video.frame_rate = rate.rate;
            let analysis = analyse(&video, &[WCAG_2_3_1]);
            let at = u64::try_from(last).expect("a short fixture");
            let present = analysis.results[0]
                .failures
                .iter()
                .any(|failure| failure.start.frame <= at && failure.end.frame >= at);
            assert_eq!(present, fails, "{rate:?} at {at}");
        }
    }
}

#[test]
fn gradual_changes_dropped_as_a_fine_pattern_do_not_keep_an_area_in_the_count() {
    use crate::support::analyse;
    use seizurecheck_core::rule_set::WCAG_2_3_1;

    let a = [3, 4, 5, 6, 7, 8, 9];
    let b = [10, 11, 12, 13, 14, 15, 16];
    let mut video = wcag_patch_bursts(&a, &b, false, BLACK, WHITE);
    let (width, height) = (1152, 648);
    video.width = width;
    video.height = height;
    let mask = |inside: &dyn Fn(u32, u32) -> bool| {
        Mask::new(
            width,
            height,
            (0..width * height)
                .map(|i| inside(i % width, i / width))
                .collect(),
        )
        .expect("one value per pixel")
    };
    for (layer, left) in video.layers.iter_mut().zip([444, 516]) {
        layer.mask = mask(&|x, y| (left..left + 72).contains(&x) && (270..342).contains(&y));
    }
    // The four one-pixel squares swap through grey 64. The balanced
    // transitions at frame 2 reach the threshold only from their origins.
    for parity in [0, 1] {
        let (first, last) = if parity == 0 { (0, 96) } else { (96, 0) };
        let mut colours = vec![Some([last; 3]); video.layers[0].colours.len()];
        colours[0] = Some([first; 3]);
        colours[1] = Some([64; 3]);
        video.layers.push(Layer {
            mask: mask(&|x, y| {
                (448..450).contains(&x) && (276..278).contains(&y) && (x + y) % 2 == parity
            }),
            colours,
        });
    }
    let analysis = analyse(&video, &[WCAG_2_3_1]);
    let result = &analysis.results[0];
    assert!(
        result
            .interpretations
            .iter()
            .any(|reading| reading.id == "fine-balanced-patterns-do-not-count")
    );
    assert_eq!(result.failures.len(), 0);
    assert_eq!(result.transition_counts.len(), 0);
}

#[test]
fn the_luminance_area_bound_returns_when_a_gradual_change_leaves_the_second() {
    use crate::support::analyse;
    use seizurecheck_core::rule_set::{FlashKind, WCAG_2_3_1};

    let a = [4, 5, 6, 7, 8, 9, 10];
    let b = [115, 116, 117, 118, 119, 120, 121];
    let mut video = wcag_patch_bursts(&a, &b, false, BLACK, WHITE);
    let mut grey = vec![Some([96; 3]); video.layers[0].colours.len()];
    grey[0] = Some(BLACK);
    grey[1] = Some([64; 3]);
    video.layers.push(Layer {
        mask: Mask::new(
            192,
            108,
            (0..192 * 108).map(|i| i == 45 * 192 + 74).collect(),
        )
        .expect("one value per pixel"),
        colours: grey,
    });
    let analysis = analyse(&video, &[WCAG_2_3_1]);
    let spans: Vec<_> = analysis.results[0]
        .failures
        .iter()
        .map(|f| (f.kind, f.start.frame, f.end.frame))
        .collect();
    assert_eq!(spans, [(FlashKind::Luminance, 121, 121)]);
}

#[test]
fn changes_below_video_black_do_not_join_separate_patch_bursts() {
    use crate::support::analyse;
    use seizurecheck_core::rule_set::WCAG_2_3_1;

    let mut video = wcag_patch_bursts(
        &[1, 2, 3, 4, 5, 6, 7],
        &[64, 65, 66, 67, 68, 69, 70],
        false,
        [235, 16, 16],
        [235, 16, 207],
    );
    video.colour_encoding = ColourEncoding::Bt709Video;
    for green in [9, 80] {
        let mut colours = vec![Some([235, green, 16]); video.layers[0].colours.len()];
        colours[..3].fill(Some([235, 8, 16]));
        video.layers.truncate(2);
        video.layers.push(Layer {
            mask: Mask::new(192, 108, (0..192 * 108).map(|i| i == 0).collect()).unwrap(),
            colours,
        });
        let analysis = analyse(&video, &[WCAG_2_3_1]);
        assert_eq!(analysis.results[0].failures.is_empty(), green == 9);
    }
}

#[test]
fn wcag_does_not_assign_an_unrelated_red_change_to_an_earlier_count() {
    use crate::support::{analyse, mask};
    use seizurecheck_core::analysis::RedTransition;
    use seizurecheck_core::rule_set::WCAG_2_3_1;

    // The two patches take turns and stay within the concurrent area limit.
    // A third, distant pixel changes once and removes that exemption at frame
    // 15. Its colours have no part in the seven changes of either patch.
    let mut video = wcag_patch_bursts(
        &[1, 2, 3, 4, 5, 6, 7],
        &[8, 9, 10, 11, 12, 13, 14],
        false,
        [255, 0, 0],
        [255, 0, 220],
    );
    let mut colours = vec![Some([255, 0, 0]); video.layers[0].colours.len()];
    colours[15..].fill(Some([0, 0, 0]));
    video.layers.push(Layer {
        mask: mask(192, 108, |x, y| x == 0 && y == 0),
        colours,
    });
    let analysis = analyse(&video, &[WCAG_2_3_1]);
    let failure = &analysis.results[0].failures[0];
    assert_eq!(failure.start.frame, 15);
    assert_eq!(failure.red_transition, Some(RedTransition::NoCommonPair));
}
