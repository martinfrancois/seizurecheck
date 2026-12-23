//! The warning for a flash within the area limit that covers more than
//! 0.006 sr of the view on the screen assumed. See
//! `docs/adr/0533-a-flash-within-the-area-limit-that-is-large-in-the-view-draws-a-warning.md`.
//!
//! The frames are 160 by 90 pixels, so by default 16:9 at 3 picture heights:
//! a frame covers 16/81 sr and 437.4 pixels cover 0.006 sr.

use core::num::NonZeroU64;

use seizurecheck_core::analysis::{Analyzer, AnalyzerOptions, RuleSetResult, Verdict, WarningKind};
use seizurecheck_core::frame::Frame;
use seizurecheck_core::rule_set::{
    ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RuleSet, TRACE_2024, WCAG_2_3_1,
};
use seizurecheck_core::time_range::{Seconds, TimeRange};
use seizurecheck_core::viewing_condition::{
    Distance, Length, LengthUnit, Screen, ViewingCondition,
};
use seizurecheck_testgen::VideoDefinition;

use crate::nhk_jba::{GENTLE_BRIGHT, GENTLE_DARK};
use crate::support::{
    BLACK, GREY, RED, WHITE, analyse, analyse_under, colour_of, layered, mask, rendered, toggling,
};

const BROADCAST: [RuleSet; 4] = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391, NHK_JBA_2020];

const FRAME: u64 = 160 * 90;

/// `count` changes three frames apart from `from` on: five flashes a second.
fn changes(from: usize, count: usize) -> Vec<usize> {
    (0..count).map(|change| from + 3 * change).collect()
}

/// A black frame whose first `pixels`, row by row, turn `lit` and back at
/// each of the frames of each part.
fn flashing(parts: &[(usize, [u16; 3], Vec<usize>)], frames: usize) -> VideoDefinition {
    let mut first = 0;
    let layers = parts
        .iter()
        .map(|(pixels, lit, changes)| {
            let (from, to) = (first, first + pixels);
            first = to;
            let part = mask(160, 90, move |column, row| {
                (from..to).contains(&usize::try_from(160 * row + column).expect("a small frame"))
            });
            (part, toggling(BLACK, *lit, changes, frames))
        })
        .collect();
    layered((30, 1), layers)
}

/// The pixels and the first and last frame of each warning of `result` for
/// a flash that is large in the view.
fn large(result: &RuleSetResult) -> Vec<(u64, u64, u64)> {
    result
        .warnings
        .iter()
        .filter(|warning| warning.kind == WarningKind::LargeInView)
        .map(|warning| {
            assert_eq!(warning.region_pixels, FRAME);
            (warning.area_pixels, warning.start.frame, warning.end.frame)
        })
        .collect()
}

fn assert_large(
    viewing_condition: ViewingCondition,
    video: &VideoDefinition,
    expected: &[(u64, u64, u64)],
) {
    for result in &analyse_under(viewing_condition, video, &BROADCAST).results {
        let standard = result.rule_set.standard;
        assert_eq!(result.verdict, Verdict::Pass, "{standard}");
        assert_eq!(large(result), expected, "{standard}");
    }
}

/// A 20-inch 4:3 screen, 304.8 mm high, from 7 times its height: the set
/// that the share of a quarter was chosen for.
fn television_of_the_quarter() -> ViewingCondition {
    television_from(Length::new(2_133_600, LengthUnit::Millimetre))
}

#[test]
fn a_flash_of_a_tenth_of_the_frame_draws_the_warning_by_default() {
    // The seventh change is at frame 20. The last seven come from frame 50
    // to frame 68, and frame 79 is the last whose second holds them all.
    let video = flashing(&[(1_440, WHITE, changes(2, 23))], 120);
    assert_large(ViewingCondition::Default, &video, &[(1_440, 20, 79)]);
}

#[test]
fn the_same_flash_draws_none_on_the_television_the_quarter_was_chosen_for() {
    let video = flashing(&[(1_440, WHITE, changes(2, 23))], 120);
    assert_large(television_of_the_quarter(), &video, &[]);
}

/// The screen of [`television_of_the_quarter`] from `distance`.
fn television_from(distance: impl Into<Distance>) -> ViewingCondition {
    ViewingCondition::stated(
        Screen::Picture {
            width: Length::new(406_400, LengthUnit::Millimetre),
            height: Length::new(304_800, LengthUnit::Millimetre),
        },
        distance,
    )
    .expect("a screen and a distance")
}

/// From the nearest distance a flash covers most of the view, so a range
/// warns as its nearest end does.
#[test]
fn a_range_of_distances_warns_from_its_nearest_end() {
    let range = |nearest, farthest| {
        television_from(Distance::Range {
            nearest: Length::millimetres(nearest),
            farthest: Length::millimetres(farthest),
        })
    };
    // The flash covers 0.006 sr from 1244 mm.
    let video = flashing(&[(1_440, WHITE, changes(2, 7))], 60);
    let warning = [(1_440, 20, 31)];
    assert_large(
        television_from(Length::millimetres(1_000)),
        &video,
        &warning,
    );
    assert_large(television_from(Length::millimetres(1_300)), &video, &[]);
    assert_large(range(1_000, 1_300), &video, &warning);
    assert_large(range(1_300, 3_000), &video, &[]);
}

#[test]
fn the_warning_begins_above_0_006_steradians() {
    let seven = changes(2, 7);
    let video = flashing(&[(437, WHITE, seven.clone())], 60);
    assert_large(ViewingCondition::Default, &video, &[]);
    let video = flashing(&[(438, WHITE, seven)], 60);
    assert_large(ViewingCondition::Default, &video, &[(438, 20, 31)]);
}

#[test]
fn a_page_that_shows_the_video_small_draws_none() {
    // At 480 by 270 CSS pixels the same flash covers a sixteenth of what it
    // covers on the whole display.
    let video = flashing(&[(1_440, WHITE, changes(2, 7))], 60);
    let small = ViewingCondition::shown_at(480, 270).expect("a size");
    assert_large(small, &video, &[]);
    let whole = ViewingCondition::shown_at(1_920, 1_080).expect("a size");
    assert_large(whole, &video, &[(1_440, 20, 31)]);
}

#[test]
fn a_red_flash_draws_the_warning_too() {
    let video = flashing(&[(1_440, RED, changes(2, 7))], 60);
    assert_large(ViewingCondition::Default, &video, &[(1_440, 20, 31)]);
}

#[test]
fn three_flashes_a_second_draw_none() {
    let video = flashing(&[(1_440, WHITE, changes(2, 6))], 60);
    assert_large(ViewingCondition::Default, &video, &[]);
}

#[test]
fn flashing_over_the_area_limit_draws_none() {
    // A tenth of the frame flashes from frame 2 on and 30% from frame 8, so
    // the smaller area comes just before the failure and goes with it. The
    // flash of a tenth four seconds later stands.
    let mut tenth = changes(2, 9);
    tenth.extend(changes(122, 7));
    let video = flashing(&[(1_440, WHITE, tenth), (2_880, WHITE, changes(8, 7))], 180);
    for result in &analyse(&video, &BROADCAST).results {
        let standard = result.rule_set.standard;
        assert_eq!(result.verdict, Verdict::Fail, "{standard}");
        assert_eq!(large(result), [(1_440, 140, 151)], "{standard}");
    }
}

#[test]
fn flashing_that_goes_on_within_a_second_draws_one_warning() {
    // Seven changes from frame 2 on are within a second until frame 31, and
    // those from frame 43 on from frame 61, one second later.
    let two = |second| {
        let mut both = changes(2, 7);
        both.extend(changes(second, 7));
        flashing(&[(1_440, WHITE, both)], 120)
    };
    assert_large(ViewingCondition::Default, &two(43), &[(1_440, 20, 72)]);
    let apart = [(1_440, 20, 31), (1_440, 62, 73)];
    assert_large(ViewingCondition::Default, &two(44), &apart);
}

#[test]
fn a_failure_between_two_warnings_keeps_them_apart() {
    // 30% of the frame fail from frame 33 to 44.
    let parts = [
        (1_440, WHITE, changes(2, 7)),
        (4_320, WHITE, changes(15, 7)),
        (1_440, WHITE, changes(28, 7)),
    ];
    for result in &analyse(&flashing(&parts, 90), &BROADCAST).results {
        let standard = result.rule_set.standard;
        assert_eq!(result.verdict, Verdict::Fail, "{standard}");
        let expected = [(1_440, 20, 31), (1_440, 46, 57)];
        assert_eq!(large(result), expected, "{standard}");
    }
}

#[test]
fn a_warning_of_both_kinds_names_the_clause_of_the_larger_area() {
    // A tenth of the frame flashes in luminance and then a fifth between grey
    // and a red as bright.
    let rows = |from, to| mask(160, 90, move |_, row| (from..to).contains(&row));
    let both = |red_from| {
        layered(
            (30, 1),
            vec![
                (rows(0, 9), toggling(BLACK, WHITE, &changes(2, 7), 120)),
                (rows(9, 27), toggling(GREY, RED, &changes(red_from, 7), 120)),
            ],
        )
    };
    // The frames of the two overlap, or are within a second.
    for (red_from, end) in [(8, 37), (32, 61)] {
        for result in &analyse(&both(red_from), &BROADCAST).results {
            let standard = result.rule_set.standard;
            assert_eq!(large(result), [(2_880, 20, end)], "{standard}");
            let clause = result.rule_set.red_flash.clause;
            assert_eq!(result.warnings[0].clause, clause, "{standard}");
        }
    }
}

#[test]
fn flashing_over_the_area_limit_draws_none_where_a_range_leaves_its_failure_out() {
    // 30% of the frame change 11 times by less than 40 cd/m2, up to frame 22.
    // The flashing is too fast for the relaxed tier until frame 31 and over
    // the area limit until frame 39. The range begins at frame 33.
    let changes = (1..=11).map(|change| 2 * change).collect::<Vec<_>>();
    let part = mask(160, 90, |_, row| row < 27);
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
    assert_eq!(large(result), []);
}

#[test]
fn a_rule_set_that_measures_a_window_draws_none() {
    let video = flashing(&[(1_440, WHITE, changes(2, 7))], 60);
    for result in &analyse(&video, &[WCAG_2_3_1, TRACE_2024]).results {
        assert_eq!(large(result), [], "{}", result.rule_set.standard);
    }
}
