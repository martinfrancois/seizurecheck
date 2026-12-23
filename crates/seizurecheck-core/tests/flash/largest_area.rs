//! The largest flash area that stayed within the area limit: how close a
//! kind of flash without a failure came to the limit, and when. See
//! `docs/adr/0531-a-pass-says-how-large-a-flash-came-within-the-area-limit.md`.
//!
//! The frames are ten by ten pixels, so a pixel is 1% of the frame and the
//! broadcast rule sets fail above 25 of them.

use core::num::NonZeroU64;

use seizurecheck_core::analysis::{Analyzer, AnalyzerOptions, Limit, RuleSetResult, Verdict};
use seizurecheck_core::frame::Frame;
use seizurecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RuleSet, TRACE_2024,
    WCAG_2_3_1,
};
use seizurecheck_core::time_range::{Seconds, TimeRange};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::VideoDefinition;

use crate::nhk_jba::{GENTLE_BRIGHT, GENTLE_DARK};
use crate::support::{
    BLACK, RED, WHITE, analyse, colour_of, grey, layered, mask, rendered, toggling,
};

const WHOLE_FRAME: [RuleSet; 4] = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391, NHK_JBA_2020];

/// Seven changes two frames apart from `from` on.
fn seven_from(from: usize) -> Vec<usize> {
    (0..7).map(|change| from + 2 * change).collect()
}

/// A black frame with one block of rows for each of `blocks`, which gives
/// its pixels, its colour while lit and the frames at which it changes.
fn blocks(blocks: &[(usize, [u16; 3], Vec<usize>)], frames: usize) -> VideoDefinition {
    let mut first = 0;
    let layers = blocks
        .iter()
        .map(|(pixels, lit, changes)| {
            let (from, to) = (first, first + pixels);
            first = to;
            let block = mask(10, 10, move |column, row| {
                (from..to).contains(&usize::try_from(10 * row + column).expect("a small frame"))
            });
            (block, toggling(BLACK, *lit, changes, frames))
        })
        .collect();
    layered((30, 1), layers)
}

/// The kind, pixels and frame of each largest flash area of `result`.
fn largest(result: &RuleSetResult) -> Vec<(FlashKind, u64, u64)> {
    result
        .largest_flash_areas
        .iter()
        .flatten()
        .map(|area| {
            assert_eq!(area.region_pixels, 100);
            (area.kind, area.area_pixels, area.at.frame)
        })
        .collect()
}

fn assert_largest(video: &VideoDefinition, expected: &[(FlashKind, u64, u64)]) {
    let analysis = analyse(video, &WHOLE_FRAME);
    for result in &analysis.results {
        assert_eq!(largest(result), expected, "{}", result.rule_set.standard);
    }
}

#[test]
fn a_flash_just_within_the_area_limit_gives_its_area_and_time() {
    // The seventh change comes at frame 14.
    let video = blocks(&[(24, WHITE, seven_from(2))], 60);
    assert_largest(&video, &[(FlashKind::Luminance, 24, 14)]);
    // A quarter of the frame is still within the limit.
    let video = blocks(&[(25, WHITE, seven_from(2))], 60);
    assert_largest(&video, &[(FlashKind::Luminance, 25, 14)]);
}

#[test]
fn the_first_frame_of_the_largest_area_stands() {
    let growing = blocks(
        &[(10, WHITE, seven_from(2)), (14, WHITE, seven_from(4))],
        60,
    );
    assert_largest(&growing, &[(FlashKind::Luminance, 24, 16)]);
    // The later flash of as many pixels does not take the time over.
    let twice = blocks(
        &[(20, WHITE, seven_from(2)), (20, WHITE, seven_from(60))],
        120,
    );
    assert_largest(&twice, &[(FlashKind::Luminance, 20, 14)]);
}

#[test]
fn a_video_without_a_flash_over_the_count_gives_none() {
    assert_largest(&blocks(&[(24, WHITE, vec![])], 60), &[]);
    // Six changes are three flashes, which the limit allows.
    let three_flashes = seven_from(2)[..6].to_vec();
    assert_largest(&blocks(&[(100, WHITE, three_flashes)], 60), &[]);
}

#[test]
fn changes_too_weak_for_a_transition_do_not_widen_the_area() {
    // A tenth of the frame flashes, and the rest flickers between greys
    // about 5 cd/m2 apart, as grain does.
    let mut layers = vec![(10, WHITE, seven_from(2))];
    layers.push((90, grey(46), (1..60).collect()));
    assert_largest(&blocks(&layers, 60), &[(FlashKind::Luminance, 10, 14)]);
}

#[test]
fn a_kind_with_a_failure_gives_none() {
    let mut failing = blocks(
        &[(24, WHITE, seven_from(2)), (30, WHITE, seven_from(60))],
        120,
    );
    assert_largest(&failing, &[]);
    failing.layers.truncate(1);
    assert_largest(&failing, &[(FlashKind::Luminance, 24, 14)]);
}

/// A scene change failure gives no flash area, so the largest one stays.
#[test]
fn a_scene_change_failure_leaves_the_luminance_area_in_place() {
    // An eighth change takes the small flash back to black, and later the
    // whole frame changes at four cuts.
    let cuts = [60, 66, 72, 78];
    let mut small = seven_from(2);
    small.push(16);
    small.extend(cuts);
    let video = blocks(&[(24, WHITE, small), (76, WHITE, cuts.to_vec())], 120);
    assert_largest(&video, &[(FlashKind::Luminance, 24, 14)]);
    let analysis = analyse(&video, &[NHK_JBA_2020]);
    let limits: Vec<_> = analysis.results[0]
        .failures
        .iter()
        .map(|failure| failure.limit)
        .collect();
    assert_eq!(limits, [Limit::SceneChanges]);
}

#[test]
fn a_red_flash_gives_its_own_area() {
    let video = blocks(&[(20, RED, seven_from(2))], 60);
    for result in &analyse(&video, &WHOLE_FRAME).results {
        let areas = largest(result);
        assert!(
            areas.contains(&(FlashKind::Red, 20, 14)),
            "{}: {areas:?}",
            result.rule_set.standard
        );
    }
}

#[test]
fn a_rule_set_without_a_share_of_the_whole_frame_does_not_measure_it() {
    for changes in [vec![], seven_from(2)] {
        let video = blocks(&[(24, WHITE, changes)], 60);
        for result in &analyse(&video, &[WCAG_2_3_1, TRACE_2024]).results {
            let name = result.rule_set.standard;
            assert_eq!(result.largest_flash_areas, None, "{name}");
        }
        for result in &analyse(&video, &WHOLE_FRAME).results {
            let name = result.rule_set.standard;
            assert!(result.largest_flash_areas.is_some(), "{name}");
        }
    }
}

/// The one case in which an area over the limit is in no list of the result.
#[test]
fn a_range_after_a_broken_limit_of_the_relaxed_tier_gives_none() {
    // 30% of the frame change 11 times by less than 40 cd/m2, up to frame 22.
    // The flashing is too fast for the relaxed tier until frame 31 and over
    // the area limit until frame 39. The range begins at frame 33.
    let changes = (1..=11).map(|change| 2 * change).collect::<Vec<_>>();
    let part = mask(10, 10, |_, row| row < 3);
    let video = layered(
        (30, 1),
        vec![(part, toggling(GENTLE_DARK, GENTLE_BRIGHT, &changes, 90))],
    );
    let frames: Vec<_> = rendered(&video, colour_of(video.colour_encoding)).collect();
    let from = Seconds::new(1_100, NonZeroU64::new(1_000).expect("not 0"));
    let mut analyzer = Analyzer::with_options(
        &[NHK_JBA_2020],
        ViewingCondition::Default,
        *frames[0].format(),
        AnalyzerOptions {
            time_range: Some(TimeRange::new(from, None).expect("a range")),
            ..Default::default()
        },
    )
    .expect("content the rule set can measure");
    for (index, frame) in frames.iter().enumerate() {
        let next = frames.get(index + 1).map(Frame::timestamp);
        analyzer.offer(frame, next).expect("frames in order");
    }
    let result = &analyzer.finish().expect("frames in the range").results[0];

    assert_eq!(result.verdict, Verdict::Pass);
    assert_eq!(result.warnings, []);
    assert_eq!(result.largest_flash_areas, Some(vec![]));
}
