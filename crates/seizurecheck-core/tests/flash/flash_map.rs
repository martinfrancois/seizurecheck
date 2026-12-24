//! The map of the flashes: how many counted transitions each part of the
//! frame saw. The frames are 64 by 32, whose cells are 2 by 2 pixels in 32
//! columns and 16 rows.

use seizurecheck_core::analysis::{Analyzer, AnalyzerOptions, FlashMap, Offered};
use seizurecheck_core::frame::Frame;
use seizurecheck_core::rule_set::{
    ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RULE_SETS, RuleSet, TRACE_2024,
    WCAG_2_3_1,
};
use seizurecheck_core::time_range::{Seconds, TimeRange};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::VideoDefinition;

use crate::support::{BLACK, RED, WHITE, analyse_under, block_showing, colour_of, rendered};

/// The flash map of each of `rule_sets` for `video`.
fn maps(video: &VideoDefinition, rule_sets: &[RuleSet]) -> Vec<Option<FlashMap>> {
    let frames: Vec<Frame> = rendered(video, colour_of(video.colour_encoding)).collect();
    let mut analyzer = Analyzer::with_options(
        rule_sets,
        ViewingCondition::Default,
        *frames[0].format(),
        AnalyzerOptions {
            flash_maps: true,
            ..AnalyzerOptions::default()
        },
    )
    .expect("content the rule sets can measure");
    for frame in &frames {
        analyzer.push(frame).expect("frames in order");
    }
    let analysis = analyzer.finish().expect("at least one frame");
    analysis
        .results
        .into_iter()
        .map(|result| result.flash_map)
        .collect()
}

/// `cells` cells of a row of cells, from `column` on, that each hold `count`.
fn cells_with(
    count: u64,
    columns: core::ops::Range<usize>,
    rows: core::ops::Range<usize>,
) -> Vec<u64> {
    (0..32 * 16)
        .map(|cell| {
            let here = columns.contains(&(cell % 32)) && rows.contains(&(cell / 32));
            if here { count } else { 0 }
        })
        .collect()
}

/// `count` colours that alternate between `one` and `other`.
fn alternating(one: [u16; 3], other: [u16; 3], count: usize) -> Vec<[u16; 3]> {
    (0..count)
        .map(|frame| if frame % 2 == 0 { one } else { other })
        .collect()
}

#[test]
fn a_flash_in_one_corner_is_on_the_map_in_that_corner_alone() {
    // 24 by 14 pixels in the bottom right corner change 7 times.
    let video = block_showing(
        (64, 32),
        (40, 18),
        24,
        24 * 14,
        alternating(BLACK, WHITE, 8),
    );
    let maps = maps(
        &video,
        &[
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            WCAG_2_3_1,
            ISO_9241_391,
            NHK_JBA_2020,
        ],
    );
    for map in maps {
        let map = map.expect("a map of a video with transitions");
        assert_eq!([map.cell_pixels, map.columns, map.rows], [2, 32, 16]);
        assert_eq!(map.luminance, cells_with(7 * 4, 20..32, 9..16));
        assert_eq!(map.red, vec![0; 512]);
    }
}

#[test]
fn red_transitions_have_cells_of_their_own() {
    let video = block_showing((64, 32), (0, 0), 20, 200, alternating(BLACK, RED, 4));
    let maps = maps(&video, &[WCAG_2_3_1]);
    let map = maps[0].as_ref().expect("a map of a video with transitions");
    assert_eq!(map.red, cells_with(3 * 4, 0..10, 0..5));
}

#[test]
fn steps_in_one_direction_count_once() {
    let steps = [0, 140, 255, 255, 140, 0].map(|code| [code; 3]).to_vec();
    let video = block_showing((64, 32), (0, 0), 64, 64 * 32, steps);
    for (rule_set, map) in RULE_SETS.iter().zip(maps(&video, &RULE_SETS)) {
        let luminance = map.map(|map| map.luminance);
        assert_eq!(luminance, Some(vec![2 * 4; 512]), "{:?}", rule_set.id);
    }
}

#[test]
fn a_transition_the_rule_set_does_not_admit_is_not_on_its_map() {
    // The block is too small for the Trace Center proposal, which counts only
    // transitions that come with enough others at the same time.
    let video = block_showing((64, 32), (0, 0), 4, 4 * 4, alternating(BLACK, WHITE, 8));
    let maps = maps(&video, &[OFCOM_ANNEX_1, TRACE_2024]);
    let ofcom = maps[0].as_ref().expect("a map of a video with transitions");
    assert_eq!(ofcom.luminance, cells_with(7 * 4, 0..2, 0..2));
    assert_eq!(maps[1], None);
}

#[test]
fn a_video_without_a_transition_has_no_map() {
    let video = block_showing((64, 32), (0, 0), 64, 64 * 32, vec![WHITE; 8]);
    assert_eq!(maps(&video, &RULE_SETS), [const { None }; 6]);
}

#[test]
fn an_analysis_that_was_not_asked_gives_no_map() {
    let video = block_showing((64, 32), (0, 0), 64, 64 * 32, alternating(BLACK, WHITE, 8));
    let analysis = analyse_under(ViewingCondition::Default, &video, &[OFCOM_ANNEX_1]);
    assert_eq!(analysis.results[0].flash_map, None);
}

#[test]
fn the_map_of_a_time_range_holds_the_transitions_of_its_frames() {
    // At 30 frames per second, the 16 frames shown from half a second to one second, both included.
    let video = block_showing((64, 32), (0, 0), 64, 64 * 32, alternating(BLACK, WHITE, 60));
    let frames: Vec<Frame> = rendered(&video, colour_of(video.colour_encoding)).collect();
    let ms = |ms| Seconds::new(ms, 1_000.try_into().expect("not 0"));
    let range = TimeRange::new(ms(500), Some(ms(1_000))).expect("a range");
    let mut analyzer = Analyzer::with_options(
        &[OFCOM_ANNEX_1],
        ViewingCondition::Default,
        *frames[0].format(),
        AnalyzerOptions {
            time_range: Some(range),
            flash_maps: true,
            ..AnalyzerOptions::default()
        },
    )
    .expect("content the rule set can measure");
    for (index, frame) in frames.iter().enumerate() {
        let next = frames.get(index + 1).map(Frame::timestamp);
        if analyzer.offer(frame, next).expect("frames in order") == Offered::Ended {
            break;
        }
    }
    let analysis = analyzer.finish().expect("at least one frame");
    let map = analysis.results[0].flash_map.as_ref().expect("a map");
    assert_eq!(map.luminance, vec![16 * 4; 512]);
}

#[test]
fn a_rule_set_has_the_same_map_alone_and_beside_the_others() {
    // At 30 frames per second no flashes merge. At 240 they do under ISO and
    // the Trace Center proposal.
    let colours = [BLACK, WHITE, RED, BLACK, WHITE, WHITE, BLACK, RED].repeat(3);
    let mut video = block_showing((64, 32), (6, 4), 40, 40 * 20, colours);
    for frame_rate in [30, 240] {
        video.frame_rate.numerator = frame_rate;
        let together = maps(&video, &RULE_SETS);
        for (rule_set, map) in RULE_SETS.iter().zip(together) {
            assert!(map.is_some(), "{:?}", rule_set.id);
            let alone = maps(&video, core::slice::from_ref(rule_set)).remove(0);
            assert_eq!(map, alone, "{:?} at {frame_rate}", rule_set.id);
        }
    }
}
