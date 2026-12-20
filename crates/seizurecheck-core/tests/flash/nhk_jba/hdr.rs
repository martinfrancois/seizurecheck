//! PQ and HLG content: the guideline's reading for HDR content, at 10 bit in
//! BT.2020 primaries and narrow range. No published HDR test media exist, so
//! these tests are the evidence for every HDR limit of the rule set.
//!
//! The guideline gives its reading for HDR content for content with bright
//! regions above 200 cd/m2. Content whose brightest pixel stays at or below
//! 200 cd/m2 gets the numbers for SDR content. Most tests here show one pixel
//! at the peak of the encoding throughout, so that the reading for HDR content
//! applies.
//!
//! With the darker state below 160 cd/m2 the numbers are those of SDR
//! content: a change of 20 cd/m2 or more is a transition, and the relaxed
//! tier and a scene change are at more than 40 cd/m2. From 160 cd/m2 on they
//! are shares of the darker state: more than 1/8 for a transition and more
//! than 1/4 for the relaxed tier and a scene change. At 160 cd/m2 the two
//! readings meet, since 20 is 1/8 of 160 and 40 is 1/4 of it, so the tests
//! that tell them apart use darker states far from 160 cd/m2.
//!
//! The luminances in the comments are those of the PQ and HLG formulas of
//! ITU-R BT.2100, with HLG on a display of 1,000 cd/m2, evaluated outside
//! this code base with 60-digit decimal arithmetic.

use core::num::NonZeroU64;

use seizurecheck_core::analysis::{Analyzer, Offered};
use seizurecheck_core::frame::Frame;
use seizurecheck_core::photometry::PhotometricModel;
use seizurecheck_core::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020, Numbers, RULE_SETS, RuleSet};
use seizurecheck_core::time_range::{Margins, Seconds, TimeRange};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::{ColourEncoding, Layer, VideoDefinition};

use super::{Broken, Found, found, found_in};
use crate::support::{Video, analyse, colour_of, grey, mask, rendered, toggling};

const PQ: ColourEncoding = ColourEncoding::Bt2100Pq;
const HLG: ColourEncoding = ColourEncoding::Bt2100Hlg;

/// Changes between two colours at the frames of `changes`, on the first
/// `area_pixels` pixels of a ten by ten frame at 25 frames per second.
fn video(
    encoding: ColourEncoding,
    area_pixels: usize,
    (darker, brighter): ([u16; 3], [u16; 3]),
    changes: &[usize],
) -> Video {
    Video {
        width: 10,
        height: 10,
        bit_depth: 10,
        colour_encoding: encoding,
        frame_rate: (25, 1),
        background: darker,
        area_pixels,
        colours: toggling(darker, brighter, changes, 60),
    }
}

/// The highest code value of 10-bit content in narrow range: 10,000 cd/m2 for
/// PQ and 1,000 cd/m2 for HLG.
const PEAK: u16 = 940;

/// The definition of `video` with its last pixel at `colour` throughout,
/// drawn over whatever the video shows there.
fn with_a_pixel_of(video: &Video, colour: [u16; 3]) -> VideoDefinition {
    let mut definition = video.definition();
    let frames = definition.layers[0].colours.len();
    definition.layers.push(Layer {
        mask: mask(video.width, video.height, |column, row| {
            (column + 1, row + 1) == (video.width, video.height)
        }),
        colours: vec![Some(colour); frames],
    });
    definition
}

/// `video` with a pixel above 200 cd/m2, so that the reading for HDR content
/// applies.
fn bright(video: &Video) -> VideoDefinition {
    with_a_pixel_of(video, grey(PEAK))
}

/// Seven changes within a second: more than 3 flashes.
const SEVEN: [usize; 7] = [2, 3, 4, 5, 6, 7, 8];
/// Four changes within a second: two flashes, and four scene changes when
/// they are strong and cover the frame.
const FOUR: [usize; 4] = [2, 4, 6, 8];

/// What the rule set finds when half of the frame changes seven times
/// between two greys: nothing when the change is no transition, the relaxed
/// tier when it is one, and a broken tier when it is too strong.
fn flashing(encoding: ColourEncoding, darker: u16, brighter: u16) -> Found {
    found(&bright(&video(
        encoding,
        50,
        (grey(darker), grey(brighter)),
        &SEVEN,
    )))
}

/// The same between two colours.
fn flashing_colours(encoding: ColourEncoding, darker: [u16; 3], brighter: [u16; 3]) -> Found {
    found(&bright(&video(encoding, 50, (darker, brighter), &SEVEN)))
}

/// The same as [`flashing`] with no pixel brighter than the two greys.
fn dim_flashing(encoding: ColourEncoding, darker: u16, brighter: u16) -> Found {
    found(&video(encoding, 50, (grey(darker), grey(brighter)), &SEVEN).definition())
}

/// What the rule set finds when the whole frame changes four times between
/// two greys: nothing, or a failure of rule 2 when each change is a scene
/// change.
fn cuts(encoding: ColourEncoding, darker: u16, brighter: u16) -> Found {
    found(&bright(&video(
        encoding,
        100,
        (grey(darker), grey(brighter)),
        &FOUR,
    )))
}

const TOO_STRONG: fn() -> Found = || Found::Broke(vec![Broken::RelaxedStrength]);
const BROKE_RULE_2: fn() -> Found = || Found::Broke(vec![Broken::SceneChanges]);

// PQ, 10 bit: black is code value 64 and the peak of 10,000 cd/m2 is 940.

#[test]
fn pq_20_cd_m2_above_black() {
    // Code 376 is 19.80 cd/m2 and code 377 is 20.07.
    assert_eq!(flashing(PQ, 64, 376), Found::Nothing);
    assert_eq!(flashing(PQ, 64, 377), Found::RelaxedTier);
}

#[test]
fn pq_20_cd_m2_above_a_darker_state_below_160_cd_m2() {
    // Code 509 is 99.91 cd/m2, code 525 is 119.73 and code 526 is 121.08.
    assert_eq!(flashing(PQ, 509, 525), Found::Nothing);
    assert_eq!(flashing(PQ, 509, 526), Found::RelaxedTier);
}

#[test]
fn pq_an_eighth_of_a_darker_state_of_1_000_cd_m2() {
    // Code 723 is 1,004.19 cd/m2, and an eighth more is 1,129.72. Code 734
    // is 1,126.75 cd/m2 and code 735 is 1,138.60.
    assert_eq!(flashing(PQ, 723, 734), Found::Nothing);
    assert_eq!(flashing(PQ, 723, 735), Found::RelaxedTier);
}

#[test]
fn pq_20_cd_m2_between_bright_states_is_no_transition() {
    // Code 725 is 1,025.44 cd/m2: 21.25 cd/m2 above code 723, and a fiftieth
    // of it. Code 633 is 388.83 cd/m2 and code 643 is 432.47: 43.64 cd/m2
    // apart, less than the eighth of 48.60.
    assert_eq!(flashing(PQ, 723, 725), Found::Nothing);
    assert_eq!(flashing(PQ, 633, 643), Found::Nothing);
}

/// A darker state of exactly 160 cd/m2 and a brighter one of exactly 180:
/// exactly an eighth, which is not "more than 1/8". One unit of 1/65,536
/// cd/m2 below 160, the same change of exactly 20 cd/m2 is "20 cd/m2 or
/// more".
#[test]
fn pq_exactly_an_eighth_at_exactly_160_cd_m2() {
    // (398, 495, 768) is exactly 10,485,760 units and (516, 576, 545)
    // exactly 11,796,480. Neither is a saturated red.
    assert_eq!(
        flashing_colours(PQ, [398, 495, 768], [516, 576, 545]),
        Found::Nothing
    );
    // (451, 578, 348) is 10,485,759 units and (570, 550, 624) 11,796,479.
    assert_eq!(
        flashing_colours(PQ, [451, 578, 348], [570, 550, 624]),
        Found::RelaxedTier
    );
}

#[test]
fn pq_the_relaxed_tier_allows_40_cd_m2_above_black() {
    // Code 431 is 39.86 cd/m2 and code 432 is 40.35.
    assert_eq!(flashing(PQ, 64, 431), Found::RelaxedTier);
    assert_eq!(flashing(PQ, 64, 432), TOO_STRONG());
}

#[test]
fn pq_the_relaxed_tier_allows_40_cd_m2_above_a_darker_state_below_160_cd_m2() {
    // Code 509 is 99.91 cd/m2, code 538 is 138.48 and code 539 is 140.03.
    // The change of 38.57 cd/m2 is more than a quarter of the darker state,
    // which does not matter below 160 cd/m2.
    assert_eq!(flashing(PQ, 509, 538), Found::RelaxedTier);
    assert_eq!(flashing(PQ, 509, 539), TOO_STRONG());
}

#[test]
fn pq_the_relaxed_tier_allows_a_quarter_of_a_darker_state_of_1_000_cd_m2() {
    // Code 723 is 1,004.19 cd/m2, and a quarter more is 1,255.24. Code 744
    // is 1,251.04 cd/m2, a change of 246.84 that is far above 40 cd/m2, and
    // code 745 is 1,264.19.
    assert_eq!(flashing(PQ, 723, 744), Found::RelaxedTier);
    assert_eq!(flashing(PQ, 723, 745), TOO_STRONG());
}

#[test]
fn pq_the_relaxed_tier_on_both_sides_of_160_cd_m2() {
    // Code 551 is 159.97 cd/m2, where the limit is 40 cd/m2 more, 199.97.
    // Code 552 is 161.75 cd/m2, where it is a quarter more, 202.18. Code 571
    // is 199.30 cd/m2, code 572 is 201.49 and code 573 is 203.70.
    assert_eq!(flashing(PQ, 551, 571), Found::RelaxedTier);
    assert_eq!(flashing(PQ, 551, 572), TOO_STRONG());
    assert_eq!(flashing(PQ, 552, 572), Found::RelaxedTier);
    assert_eq!(flashing(PQ, 552, 573), TOO_STRONG());
}

#[test]
fn pq_a_scene_change_is_more_than_40_cd_m2_above_black() {
    assert_eq!(cuts(PQ, 64, 431), Found::Nothing);
    assert_eq!(cuts(PQ, 64, 432), BROKE_RULE_2());
}

#[test]
fn pq_a_scene_change_is_more_than_a_quarter_of_a_darker_state_of_1_000_cd_m2() {
    assert_eq!(cuts(PQ, 723, 744), Found::Nothing);
    assert_eq!(cuts(PQ, 723, 745), BROKE_RULE_2());
}

// HLG, 10 bit, on a display with peak 1,000 cd/m2 at code value 940.

#[test]
fn hlg_20_cd_m2_above_black() {
    // Code 361 is 19.96 cd/m2 and code 362 is 20.12.
    assert_eq!(flashing(HLG, 64, 361), Found::Nothing);
    assert_eq!(flashing(HLG, 64, 362), Found::RelaxedTier);
}

#[test]
fn hlg_20_cd_m2_above_a_darker_state_below_160_cd_m2() {
    // Code 616 is 100.29 cd/m2, code 643 is 119.57 and code 644 is 120.36.
    assert_eq!(flashing(HLG, 616, 643), Found::Nothing);
    assert_eq!(flashing(HLG, 616, 644), Found::RelaxedTier);
}

#[test]
fn hlg_an_eighth_of_a_bright_darker_state() {
    // Code 800 is 356.30 cd/m2, and an eighth more is 400.84. Code 816 is
    // 400.13 cd/m2, a change of 43.83 that is far above 20 cd/m2, and code
    // 817 is 403.05.
    assert_eq!(flashing(HLG, 800, 816), Found::Nothing);
    assert_eq!(flashing(HLG, 800, 817), Found::RelaxedTier);
    // Code 920 is 861.28 cd/m2, and an eighth more is 968.94. Code 935 is
    // 963.31 cd/m2 and code 936 is 970.54.
    assert_eq!(flashing(HLG, 920, 935), Found::Nothing);
    assert_eq!(flashing(HLG, 920, 936), Found::RelaxedTier);
}

#[test]
fn hlg_exactly_an_eighth_just_above_160_cd_m2() {
    // (648, 697, 710) is 10,485,824 units, 160.001 cd/m2, and
    // (712, 706, 617) is 11,796,552 units, exactly 9/8 of it.
    assert_eq!(
        flashing_colours(HLG, [648, 697, 710], [712, 706, 617]),
        Found::Nothing
    );
}

#[test]
fn hlg_the_relaxed_tier_allows_40_cd_m2_below_160_cd_m2() {
    // Code 460 is 39.80 cd/m2 and code 461 is 40.04.
    assert_eq!(flashing(HLG, 64, 460), Found::RelaxedTier);
    assert_eq!(flashing(HLG, 64, 461), TOO_STRONG());
    // Code 616 is 100.29 cd/m2, code 666 is 139.35 and code 667 is 140.2935,
    // 40.002 above code 616.
    assert_eq!(flashing(HLG, 616, 666), Found::RelaxedTier);
    assert_eq!(flashing(HLG, 616, 667), TOO_STRONG());
}

#[test]
fn hlg_the_relaxed_tier_allows_a_quarter_of_a_bright_darker_state() {
    // Code 800 is 356.30 cd/m2, and a quarter more is 445.37. Code 830 is
    // 443.10 cd/m2, a change of 86.80, and code 831 is 446.35.
    assert_eq!(flashing(HLG, 800, 830), Found::RelaxedTier);
    assert_eq!(flashing(HLG, 800, 831), TOO_STRONG());
}

#[test]
fn hlg_the_relaxed_tier_on_both_sides_of_160_cd_m2() {
    // Code 686 is 159.57 cd/m2, where the limit is 40 cd/m2 more, 199.57.
    // Code 687 is 160.66 cd/m2, where it is a quarter more, 200.82. Code 718
    // is 198.95 cd/m2, code 719 is 200.34 and code 720 is 201.74.
    assert_eq!(flashing(HLG, 686, 718), Found::RelaxedTier);
    assert_eq!(flashing(HLG, 686, 719), TOO_STRONG());
    assert_eq!(flashing(HLG, 687, 719), Found::RelaxedTier);
    assert_eq!(flashing(HLG, 687, 720), TOO_STRONG());
}

#[test]
fn hlg_a_scene_change_on_both_sides_of_each_limit() {
    assert_eq!(cuts(HLG, 64, 460), Found::Nothing);
    assert_eq!(cuts(HLG, 64, 461), BROKE_RULE_2());
    assert_eq!(cuts(HLG, 800, 830), Found::Nothing);
    assert_eq!(cuts(HLG, 800, 831), BROKE_RULE_2());
}

// Content whose brightest pixel stays at or below 200 cd/m2. The two readings
// differ only for a darker state from 160 cd/m2 on: there the reading for HDR
// content needs more than an eighth of it. A strong change from 160 cd/m2 on
// ends above 200 cd/m2, so the limits of the relaxed tier and of rule 2 are
// the same under both.

#[test]
fn pq_content_up_to_200_cd_m2_counts_20_cd_m2_above_a_darker_state_of_160_cd_m2_or_more() {
    // Code 561 is 178.61 cd/m2 and code 571 is 199.30: 20.69 cd/m2 apart,
    // less than the eighth of 22.33.
    assert_eq!(dim_flashing(PQ, 561, 571), Found::RelaxedTier);
    assert_eq!(flashing(PQ, 561, 571), Found::Nothing);
}

#[test]
fn pq_a_change_to_just_above_200_cd_m2_gets_the_reading_for_hdr_content() {
    // Code 562 is 180.58 cd/m2 and code 572 is 201.49: 20.91 cd/m2 apart,
    // less than the eighth of 22.57. The brighter state itself is above 200
    // cd/m2.
    assert_eq!(dim_flashing(PQ, 562, 572), Found::Nothing);
}

#[test]
fn pq_below_a_darker_state_of_160_cd_m2_both_readings_count_20_cd_m2() {
    // Code 551 is 159.97 cd/m2 and code 562 is 180.58: 20.61 cd/m2 apart.
    assert_eq!(dim_flashing(PQ, 551, 562), Found::RelaxedTier);
    assert_eq!(flashing(PQ, 551, 562), Found::RelaxedTier);
}

#[test]
fn pq_one_pixel_above_200_cd_m2_brings_the_reading_for_hdr_content() {
    // (594, 569, 324) is exactly 13,107,200 units, 200 cd/m2, and
    // (679, 381, 617) is 13,107,201.
    let band = video(PQ, 50, (grey(561), grey(571)), &SEVEN);
    assert_eq!(
        found(&with_a_pixel_of(&band, [594, 569, 324])),
        Found::RelaxedTier
    );
    assert_eq!(
        found(&with_a_pixel_of(&band, [679, 381, 617])),
        Found::Nothing
    );
}

#[test]
fn hlg_content_up_to_200_cd_m2_counts_20_cd_m2_above_a_darker_state_of_160_cd_m2_or_more() {
    // Code 698 is 173.23 cd/m2 and code 714 is 193.49: 20.26 cd/m2 apart,
    // less than the eighth of 21.65. Code 720, 201.74 cd/m2, is the bright
    // pixel.
    assert_eq!(dim_flashing(HLG, 698, 714), Found::RelaxedTier);
    let band = video(HLG, 50, (grey(698), grey(714)), &SEVEN);
    assert_eq!(found(&with_a_pixel_of(&band, grey(720))), Found::Nothing);
}

#[test]
fn hlg_one_pixel_above_200_cd_m2_brings_the_reading_for_hdr_content() {
    // No 10-bit HLG colour is exactly 200 cd/m2. The nearest are
    // (69, 778, 643), 13,107,198 units, and (131, 767, 803), 13,107,202.
    let band = video(HLG, 50, (grey(698), grey(714)), &SEVEN);
    assert_eq!(
        found(&with_a_pixel_of(&band, [69, 778, 643])),
        Found::RelaxedTier
    );
    assert_eq!(
        found(&with_a_pixel_of(&band, [131, 767, 803])),
        Found::Nothing
    );
}

#[test]
fn hlg_below_a_darker_state_of_160_cd_m2_both_readings_count_20_cd_m2() {
    // Code 686 is 159.57 cd/m2 and code 704 is 180.55: 20.98 cd/m2 apart.
    assert_eq!(dim_flashing(HLG, 686, 704), Found::RelaxedTier);
    assert_eq!(flashing(HLG, 686, 704), Found::RelaxedTier);
}

#[test]
fn hlg_a_change_to_just_above_200_cd_m2_gets_the_reading_for_hdr_content() {
    // Code 703 is 179.31 cd/m2 and code 719 is 200.34: 21.04 cd/m2 apart,
    // less than the eighth of 22.41. The brighter state itself is above 200
    // cd/m2.
    assert_eq!(dim_flashing(HLG, 703, 719), Found::Nothing);
}

#[test]
fn a_pixel_above_200_cd_m2_long_before_a_time_range_brings_the_reading_for_hdr_content() {
    // At 25 frames per second the flashing starts at frame 200, 8 s in, and
    // the bright pixel shows in the first 25 frames only, before the margin
    // of 5.066 s before a range from 8 s. A turning point can lie any time
    // before the range (ADR 0325), so the analysis reads from the first
    // frame and sees the pixel, and the range gets what the whole video
    // gets: the numbers for HDR content, under which the band's changes are
    // no transitions, where a pixel of exactly 200 cd/m2 leaves the numbers
    // for SDR content and the relaxed tier.
    let changes: Vec<usize> = SEVEN.iter().map(|change| change + 200).collect();
    let band = Video {
        colours: toggling(grey(561), grey(571), &changes, 260),
        ..video(PQ, 50, (grey(561), grey(571)), &[])
    };
    let in_the_range = |pixel: [u16; 3]| {
        let mut definition = with_a_pixel_of(&band, pixel);
        for colour in &mut definition.layers[1].colours[25..] {
            *colour = None;
        }
        let whole = found(&definition);
        let frames: Vec<Frame> = rendered(&definition, colour_of(PQ)).collect();
        let mut analyzer = Analyzer::new(
            &[NHK_JBA_2020],
            ViewingCondition::Default,
            *frames[0].format(),
        )
        .expect("content the rule set can measure");
        let from = Seconds::new(8, NonZeroU64::MIN);
        analyzer
            .limit_to(
                TimeRange::new(from, None).expect("a range without an end"),
                Margins::for_rule_sets(&[NHK_JBA_2020]),
            )
            .expect("no frame given yet");
        for (index, frame) in frames.iter().enumerate() {
            let next = frames.get(index + 1).map(Frame::timestamp);
            if analyzer.offer(frame, next).expect("frames in order") == Offered::Ended {
                break;
            }
        }
        let analysis = analyzer.finish().expect("frames analysed");
        let [result] = analysis.results.as_slice() else {
            panic!("one result for the one rule set: {:?}", analysis.results);
        };
        (whole, found_in(result), result.numbers)
    };
    // (594, 569, 324) is exactly 200 cd/m2, (679, 381, 617) one unit more.
    assert_eq!(
        in_the_range([594, 569, 324]),
        (Found::RelaxedTier, Found::RelaxedTier, Numbers::Sdr)
    );
    assert_eq!(
        in_the_range(grey(PEAK)),
        (Found::Nothing, Found::Nothing, Numbers::Hdr)
    );
    assert_eq!(
        in_the_range([679, 381, 617]),
        (Found::Nothing, Found::Nothing, Numbers::Hdr)
    );
}

#[test]
fn a_pixel_above_200_cd_m2_late_in_the_video_brings_the_reading_for_hdr_content() {
    // The bright pixel shows in the last frame only, long after the flashing.
    let band = video(PQ, 50, (grey(561), grey(571)), &SEVEN);
    let mut definition = with_a_pixel_of(&band, grey(PEAK));
    let last = definition.layers[1].colours.len() - 1;
    for colour in &mut definition.layers[1].colours[..last] {
        *colour = None;
    }
    assert_eq!(found(&definition), Found::Nothing);
}

// Red flashes, the stages and the interpretations.

/// A saturated red of PQ content in BT.2020 primaries, 76.69 cd/m2.
const PQ_RED: [u16; 3] = [600, 300, 300];

#[test]
fn pq_red_flashes_fail_without_a_tier() {
    // Against `PQ_RED`, (544, 457, 311) is 0.20000012 away on the u'v'
    // diagram and (552, 466, 211) 0.19999989. Both are within 8 cd/m2 of the
    // red, so no luminance transition happens.
    assert_eq!(
        flashing_colours(PQ, PQ_RED, [544, 457, 311]),
        Found::Broke(vec![Broken::RedFlashes])
    );
    assert_eq!(
        flashing_colours(PQ, PQ_RED, [552, 466, 211]),
        Found::Nothing
    );
}

#[test]
fn on_hdr_content_the_rule_set_detects_and_counts_transitions_together_with_itu_r() {
    // More than 1/8 of the darker state is a Michelson contrast of more
    // than 1/17, the rule of ITU-R BT.1702-3 Guideline 1, and the level of
    // 160 cd/m2 and the 20 cd/m2 below it are the same too.
    assert_eq!(
        NHK_JBA_2020.luminance_flash.hdr_critical_difference,
        ITU_R_BT1702_3.luminance_flash.hdr_critical_difference
    );
    // The two find the same transitions under the same transition limit. The
    // rings of eleven places of NHK/JBA hold the seven of ITU-R in their
    // first seven places, so one set of rings serves both, in either order
    // of selection.
    // The same holds within 66 ms, where NHK/JBA also detects its scene
    // changes. Red takes the six detection stages and six counts of ITU-R:
    // the comparison within 66 ms and the two gradual readings, under each
    // of the two red tests that content in BT.2020 primaries has (ADR
    // 0334). Until a pixel goes above 200 cd/m2, NHK/JBA also measures with
    // its numbers for SDR content, which adds a detection and a count under
    // each reading. Once one does, they go.
    for encoding in [PQ, HLG] {
        let still = video(encoding, 100, (grey(64), grey(64)), &[]);
        let lit = bright(&still);
        for rule_sets in [
            [ITU_R_BT1702_3, NHK_JBA_2020],
            [NHK_JBA_2020, ITU_R_BT1702_3],
        ] {
            let stages = super::results::stage_counts(&rule_sets, &still);
            assert_eq!(stages, [1, 4, 4, 6, 6]);
            let stages = super::results::stage_counts_after(&rule_sets, &lit, 1);
            assert_eq!(stages, [1, 2, 2, 6, 6]);
            let stages = super::results::stage_counts_after(&rule_sets, &still.definition(), 2);
            assert_eq!(stages, [1, 4, 4, 6, 6]);
        }
        // With all six, Ofcom and ISO detect with the contrast rule of ITU-R
        // too: two detections for the four, one for WCAG and one for the
        // Trace proposal. Counting keeps six stages. Two serve ITU-R and
        // NHK/JBA, with rings of seven and of eleven places, and two Ofcom,
        // which keeps the leading edges closer than its own time between
        // them. ISO merges fast flashes and counts through another stage only
        // while that stage has the same rings, so it counts through Ofcom's.
        // WCAG and the Trace proposal have one each.
        let stages = super::results::stage_counts_after(&RULE_SETS, &lit, 1);
        // The second red test doubles the four detection stages and ten
        // counts that content in BT.709 primaries has for red.
        assert_eq!(stages, [1, 4, 6, 8, 20]);
    }
}

#[test]
fn a_result_on_hdr_content_names_the_model_of_the_content() {
    for (encoding, model) in [(PQ, PhotometricModel::Pq), (HLG, PhotometricModel::Hlg)] {
        let still = video(encoding, 100, (grey(64), grey(64)), &[]);
        let analysis = analyse(&still.definition(), &[NHK_JBA_2020]);
        assert_eq!(analysis.results[0].photometric_model, model);
    }
}

/// The ids of the interpretations of the rule set that its result on
/// `definition` lists.
fn interpretation_ids(definition: &VideoDefinition, rule_set: &RuleSet) -> Vec<&'static str> {
    analyse(definition, &[*rule_set]).results[0]
        .interpretations
        .iter()
        .filter(|interpretation| rule_set.interpretations.contains(interpretation))
        .map(|interpretation| interpretation.id)
        .collect()
}

#[test]
fn a_verdict_on_hdr_content_lists_the_reading_for_hdr_content() {
    let pq = bright(&video(PQ, 100, (grey(64), grey(64)), &[]));
    assert_eq!(
        interpretation_ids(&pq, &NHK_JBA_2020),
        [
            "pq-at-its-absolute-luminance",
            "hdr-reading-for-pq-and-hlg-content",
            "transitions-within-66-ms-or-between-turning-points",
            "red-transitions-run-between-turning-points",
            "scene-change-within-66-ms",
            "runs-in-a-half-open-second",
            "flash-area-is-counted-per-pixel",
            "the-whole-frame-is-analysed",
            "scene-change-on-most-of-the-frame",
            "red-flash-by-the-iso-definition",
            "red-has-no-relaxed-tier",
            "red-on-linear-light-counted-apart",
            "red-share-in-bt709-primaries",
        ]
    );
    let hlg = bright(&video(HLG, 100, (grey(64), grey(64)), &[]));
    assert_eq!(
        interpretation_ids(&hlg, &NHK_JBA_2020)[..2],
        [
            "hlg-on-a-1000-cd-m2-display",
            "hdr-reading-for-pq-and-hlg-content"
        ]
    );
}

#[test]
fn a_verdict_on_hdr_content_up_to_200_cd_m2_lists_the_numbers_for_sdr_content() {
    for (encoding, model) in [
        (PQ, "pq-at-its-absolute-luminance"),
        (HLG, "hlg-on-a-1000-cd-m2-display"),
    ] {
        let dim = video(encoding, 100, (grey(64), grey(64)), &[]).definition();
        assert_eq!(
            interpretation_ids(&dim, &NHK_JBA_2020)[..2],
            [model, "percentages-are-shares-of-the-sdr-peak"]
        );
    }
}
