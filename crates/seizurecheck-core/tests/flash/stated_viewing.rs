//! A stated viewing condition: the caller gives the screen's width and
//! height, or its diagonal, and the viewing distance, and the analysis sizes
//! the window for a 10 degree field of view on that screen.
//!
//! Under WCAG the window is the rectangle that technique G176 gives for a
//! known display, 10 degrees wide and 7.5 high: 0.1745 by 0.1309 times the
//! viewing distance. Under the Trace Center 2024 proposal it is the square
//! with the area of a 10 degree circle seen head-on, whose side is
//! `sqrt(pi) * tan(5 degrees)` = 0.15507 times the viewing distance. Both
//! are in pixels of the frame as the screen shows it, rounded down. The
//! sizes here were worked out outside this code base in exact rational
//! arithmetic.

use seizurecheck_core::analysis::{AnalysisError, Analyzer, RuleSetResult, Verdict, Window};
use seizurecheck_core::rule_set::{RULE_SETS, RuleSet, TRACE_2024, WCAG_2_3_1};
use seizurecheck_core::viewing_condition::{
    Length, LengthUnit, Screen, ViewingCondition, ViewingConditionError,
};
use seizurecheck_testgen::VideoDefinition;

use crate::support::{
    BLACK, BROADCAST, Fail, Pass, WHITE, WINDOWED, WindowedVerdicts, analyse, analyse_under,
    checkerboard, flashing_block, format_of, verdicts_of,
};

/// A screen of 23 inches across at 16:9, seen from 711 mm: the screen the
/// Trace Center 2024 proposal derives its window of 416 pixels from.
fn desktop() -> ViewingCondition {
    ViewingCondition::stated(Screen::millimetres(509, 286), Length::millimetres(711))
        .expect("a screen and a distance")
}

/// The display that WCAG's CSS pixel stands for: 96 pixels per inch, so
/// 1920 by 1080 pixels on 508 by 286 mm, seen from 711 mm, where one pixel
/// spans about 0.0213 degrees.
fn reference_display() -> ViewingCondition {
    ViewingCondition::stated(Screen::millimetres(508, 286), Length::millimetres(711))
        .expect("a screen and a distance")
}

/// A screen of one metre by one metre, seen from two metres. A frame of
/// 1000 by 1000 pixels has one pixel per millimetre on it.
fn square_metre() -> ViewingCondition {
    ViewingCondition::stated(
        Screen::millimetres(1_000, 1_000),
        Length::millimetres(2_000),
    )
    .expect("a screen and a distance")
}

fn windowed(viewing_condition: ViewingCondition, definition: &VideoDefinition) -> WindowedVerdicts {
    verdicts_of(viewing_condition, definition, &WINDOWED)
}

fn windows(viewing_condition: ViewingCondition, definition: &VideoDefinition) -> [Window; 2] {
    let analysis = analyse_under(viewing_condition, definition, &WINDOWED);
    [0, 1].map(|index| {
        analysis.results[index]
            .window
            .expect("a rule set that measures windows")
    })
}

const fn square(side: u32) -> Window {
    rectangle(side, side)
}

const fn rectangle(width: u32, height: u32) -> Window {
    Window { width, height }
}

/// The verdict of one rule set.
fn verdict(
    viewing_condition: ViewingCondition,
    rule_set: &RuleSet,
    definition: &VideoDefinition,
) -> Verdict {
    let [verdict] = verdicts_of(viewing_condition, definition, &[*rule_set]);
    verdict
}

/// A white band of `rows` rows across the whole width of a black 1920 by
/// 1080 frame, with seven transitions within a quarter of a second.
fn band(rows: u32) -> VideoDefinition {
    flashing_block((1920, 1080), (0, 500), 1920, 1920 * rows)
}

#[test]
fn a_screen_needs_a_size_and_a_distance() {
    let inches = |micrometres| Length::new(micrometres, LengthUnit::Inch);
    assert_eq!(
        ViewingCondition::stated(Screen::millimetres(0, 286), Length::millimetres(711)),
        Err(ViewingConditionError::EmptyScreen)
    );
    assert_eq!(
        ViewingCondition::stated(Screen::millimetres(509, 0), Length::millimetres(711)),
        Err(ViewingConditionError::EmptyScreen)
    );
    assert_eq!(
        ViewingCondition::stated(Screen::Diagonal(inches(0)), Length::millimetres(711)),
        Err(ViewingConditionError::EmptyScreen)
    );
    assert_eq!(
        ViewingCondition::stated(Screen::millimetres(509, 286), Length::millimetres(0)),
        Err(ViewingConditionError::NoDistance)
    );
    assert_eq!(
        ViewingConditionError::EmptyScreen.to_string(),
        "the screen needs a size above 0 mm"
    );
    assert_eq!(
        ViewingConditionError::NoDistance.to_string(),
        "the viewing distance must be above 0 mm"
    );
}

#[test]
fn a_length_can_be_one_kilometre_at_most() {
    let metres = |micrometres| Length::new(micrometres, LengthUnit::Metre);
    let screen = Screen::millimetres(509, 286);
    let distance_of = |condition| match condition {
        Ok(ViewingCondition::Stated(stated)) => Some(stated.distance()),
        _ => None,
    };
    assert_eq!(
        distance_of(ViewingCondition::stated(screen, metres(1_000_000_000))),
        Some(metres(1_000_000_000))
    );
    assert_eq!(
        ViewingCondition::stated(screen, metres(1_000_000_001)),
        Err(ViewingConditionError::TooLong)
    );
    assert_eq!(
        ViewingCondition::stated(Screen::Diagonal(metres(1_000_000_000)), metres(1)).map(
            |condition| match condition {
                ViewingCondition::Stated(stated) => Some(stated.screen()),
                ViewingCondition::Default | ViewingCondition::ShownAt(_) => None,
            }
        ),
        Ok(Some(Screen::Diagonal(metres(1_000_000_000))))
    );
    assert_eq!(
        ViewingCondition::stated(Screen::Diagonal(metres(1_000_000_001)), metres(1)),
        Err(ViewingConditionError::TooLong)
    );
    let sides = Screen::Picture {
        width: metres(1_000_000_000),
        height: metres(1_000_000_000),
    };
    assert_eq!(
        ViewingCondition::stated(sides, metres(1)).map(|condition| match condition {
            ViewingCondition::Stated(stated) => Some(stated.screen()),
            ViewingCondition::Default | ViewingCondition::ShownAt(_) => None,
        }),
        Ok(Some(sides))
    );
    for (width, height) in [(1, 1_000_000_001), (1_000_000_001, 1)] {
        assert_eq!(
            ViewingCondition::stated(
                Screen::Picture {
                    width: metres(width),
                    height: metres(height)
                },
                metres(1)
            ),
            Err(ViewingConditionError::TooLong),
            "{width} by {height}"
        );
    }
    assert_eq!(
        ViewingConditionError::TooLong.to_string(),
        "a screen or a viewing distance can be at most 1 km"
    );
}

#[test]
fn the_result_records_the_viewing_condition() {
    let definition = flashing_block((1920, 1080), (0, 0), 416, 1);
    let default = analyse(&definition, &RULE_SETS);
    assert_eq!(default.viewing_condition, ViewingCondition::Default);
    assert!(!default.viewing_condition.is_stated());

    let stated = analyse_under(desktop(), &definition, &RULE_SETS);
    assert_eq!(stated.viewing_condition, desktop());
    let ViewingCondition::Stated(screen) = stated.viewing_condition else {
        panic!("a stated viewing condition expected");
    };
    assert_eq!(screen.screen(), Screen::millimetres(509, 286));
    assert_eq!(screen.distance(), Length::millimetres(711));
}

/// A 23-inch screen stated by its diagonal, 584.2 mm, seen from 711 mm.
fn diagonal_of_23_inches() -> ViewingCondition {
    ViewingCondition::stated(
        Screen::Diagonal(Length::new(584_200, LengthUnit::Inch)),
        Length::millimetres(711),
    )
    .expect("a screen and a distance")
}

#[test]
fn a_diagonal_gives_a_picture_of_the_frame_s_own_shape() {
    let ViewingCondition::Stated(screen) = diagonal_of_23_inches() else {
        panic!("a stated viewing condition expected");
    };
    // 584.2 mm times 1920 / sqrt(1920^2 + 1080^2) is 509.1744 mm, and times 1080 / the same
    // root 286.4106 mm, each rounded up to a micrometre.
    assert_eq!(screen.picture(1920, 1080), (509_175, 286_411));
    assert_eq!(screen.picture(64, 36), (509_175, 286_411));
    assert_eq!(screen.picture(1080, 1920), (286_411, 509_175));
    // A square frame: 584.2 mm / sqrt(2) = 413.0918 mm.
    assert_eq!(screen.picture(100, 100), (413_092, 413_092));
    // A side that is a whole number of micrometres is not rounded up: a 5 mm diagonal on a
    // 4 by 3 frame is 4 by 3 mm.
    let ViewingCondition::Stated(five) = ViewingCondition::stated(
        Screen::Diagonal(Length::millimetres(5)),
        Length::millimetres(711),
    )
    .expect("a screen and a distance") else {
        panic!("a stated viewing condition expected");
    };
    assert_eq!(five.picture(4, 3), (4_000, 3_000));
    assert_eq!(five.picture(400, 300), (4_000, 3_000));
    // A frame of no pixels, which no analysis takes, gives a picture of none.
    assert_eq!(five.picture(0, 0), (0, 0));
    // A picture stated by its sides is used as it is.
    let ViewingCondition::Stated(sides) = desktop() else {
        panic!("a stated viewing condition expected");
    };
    assert_eq!(sides.picture(100, 100), (509_000, 286_000));
}

#[test]
fn a_diagonal_sizes_the_windows_on_its_picture() {
    // 1920 pixels on 509.175 mm are 3.7708 pixels per millimetre. 0.1745 and 0.1309 times
    // 711 mm are 467.8 by 350.9 pixels, and the square of the circle 415.7.
    let landscape = flashing_block((1920, 1080), (0, 0), 416, 1);
    assert_eq!(
        windows(diagonal_of_23_inches(), &landscape),
        [rectangle(467, 350), square(415)]
    );
    // The rectangle stays 10 degrees wide on a portrait frame.
    let portrait = flashing_block((1080, 1920), (0, 0), 416, 1);
    assert_eq!(
        windows(diagonal_of_23_inches(), &portrait),
        [rectangle(467, 350), square(415)]
    );
    // A quarter of 467 by 350 is 40,862.5 pixels.
    let wcag_largest = flashing_block((1920, 1080), (0, 0), 467, 40_862);
    let wcag_smallest = flashing_block((1920, 1080), (0, 0), 467, 40_863);
    assert_eq!(
        verdict(diagonal_of_23_inches(), &WCAG_2_3_1, &wcag_largest),
        Pass
    );
    assert_eq!(
        verdict(diagonal_of_23_inches(), &WCAG_2_3_1, &wcag_smallest),
        Fail
    );
}

#[test]
fn a_screen_and_a_distance_stated_to_the_micrometre_size_the_windows() {
    // 50.91 by 28.65 cm from 0.711 m: 1920 pixels on 509.1 mm are 3.7714 pixels per millimetre, so the WCAG
    // rectangle is 467.9 by 351.0 pixels and the square 415.8. Rounded to whole millimetres the
    // screen would give 468 by 351 at 509 by 286 mm and 467 by 350 at 510 by 287 mm.
    let screen = ViewingCondition::stated(
        Screen::Picture {
            width: Length::new(509_100, LengthUnit::Centimetre),
            height: Length::new(286_500, LengthUnit::Centimetre),
        },
        Length::new(711_000, LengthUnit::Metre),
    )
    .expect("a screen and a distance");
    let definition = flashing_block((1920, 1080), (0, 0), 416, 1);
    assert_eq!(
        windows(screen, &definition),
        [rectangle(467, 351), square(415)]
    );
    // 509 by 286 mm from 71.25 cm: 1080 pixels on 286 mm are 3.7762 pixels per millimetre, so
    // the rectangle is 469.5 by 352.2 pixels and the square 417.2. From 712 mm they would be
    // 469.2 by 351.9 and 416.9.
    let farther = ViewingCondition::stated(
        Screen::millimetres(509, 286),
        Length::new(712_500, LengthUnit::Centimetre),
    )
    .expect("a screen and a distance");
    assert_eq!(
        windows(farther, &definition),
        [rectangle(469, 352), square(417)]
    );
}

#[test]
fn wcag_measures_the_known_display_rectangle_and_trace_the_square_of_the_circle() {
    // 1080 pixels on 286 mm are 3.776 pixels per millimetre. 0.1745 and
    // 0.1309 times 711 mm are 124.07 and 93.07 mm: 468.5 by 351.5 pixels.
    // 0.15507 times 711 mm are 110.25 mm: 416.3 pixels.
    let definition = flashing_block((1920, 1080), (0, 0), 416, 1);
    assert_eq!(
        windows(desktop(), &definition),
        [rectangle(468, 351), square(416)]
    );
    // 1920 pixels on 508 mm are 3.780 pixels per millimetre: 468.9 by 351.8
    // and 416.7 pixels.
    assert_eq!(
        windows(reference_display(), &definition),
        [rectangle(468, 351), square(416)]
    );
}

#[test]
fn on_the_reference_display_wcag_fails_above_a_quarter_of_468_by_351_pixels() {
    // A quarter of 468 by 351 pixels is 41,067: 87 rows of 468 and 351 more.
    let exactly = flashing_block((1920, 1080), (700, 500), 468, 41_067);
    let one_more = flashing_block((1920, 1080), (700, 500), 468, 41_068);
    for screen in [reference_display(), desktop()] {
        assert_eq!(verdict(screen, &WCAG_2_3_1, &exactly), Pass);
        assert_eq!(verdict(screen, &WCAG_2_3_1, &one_more), Fail);
    }
    // By default WCAG measures 341 by 256 pixels, of which the block holds
    // 341 columns of 88 rows.
    assert_eq!(
        verdict(ViewingCondition::Default, &WCAG_2_3_1, &exactly),
        Fail
    );
}

#[test]
fn on_the_reference_display_trace_fails_a_quarter_of_416_by_416_pixels() {
    // A quarter of 416 by 416 pixels is 43,264: 104 rows of 416. On the
    // reference display the rectangle of the circle lying down, 470 by 369
    // pixels, holds them all, and a quarter of it is 43,357.5.
    let one_less = flashing_block((1920, 1080), (700, 500), 416, 43_263);
    let exactly = flashing_block((1920, 1080), (700, 500), 416, 43_264);
    for screen in [reference_display(), ViewingCondition::Default] {
        assert_eq!(verdict(screen, &TRACE_2024, &one_less), Pass);
        assert_eq!(verdict(screen, &TRACE_2024, &exactly), Fail);
    }
}

#[test]
fn on_the_desktop_screen_trace_fails_a_quarter_of_the_rectangle_of_the_circle() {
    // On 509 mm the rectangle of the circle lying down is 469 by 368 pixels,
    // and a quarter of it 43,148: 103 rows of 416 and 300 more fit in it.
    let one_less = flashing_block((1920, 1080), (700, 500), 416, 43_147);
    let exactly = flashing_block((1920, 1080), (700, 500), 416, 43_148);
    assert_eq!(verdict(desktop(), &TRACE_2024, &one_less), Pass);
    assert_eq!(verdict(desktop(), &TRACE_2024, &exactly), Fail);
}

#[test]
fn a_full_width_band_fails_wcag_on_the_reference_display_from_88_rows() {
    // The rectangle holds 468 pixels of each row of the band, and 88 rows
    // of 468 are 41,184, more than 41,067. The square of the circle, 416
    // pixels a side, passed bands up to 104 rows: 104 rows of 416 are
    // exactly a quarter of it, which WCAG passes.
    for screen in [reference_display(), desktop()] {
        assert_eq!(verdict(screen, &WCAG_2_3_1, &band(84)), Pass);
        assert_eq!(verdict(screen, &WCAG_2_3_1, &band(87)), Pass);
        assert_eq!(verdict(screen, &WCAG_2_3_1, &band(88)), Fail);
        assert_eq!(verdict(screen, &WCAG_2_3_1, &band(96)), Fail);
    }
    // By default 65 rows of 341 are 22,165, more than 21,824.
    let default = ViewingCondition::Default;
    assert_eq!(verdict(default, &WCAG_2_3_1, &band(64)), Pass);
    assert_eq!(verdict(default, &WCAG_2_3_1, &band(65)), Fail);
    assert_eq!(verdict(default, &WCAG_2_3_1, &band(84)), Fail);
    assert_eq!(verdict(default, &WCAG_2_3_1, &band(96)), Fail);
}

/// A white column of `columns` columns over the whole height of a black
/// 1920 by 1080 frame, with seven transitions within a quarter of a second.
fn column(columns: u32) -> VideoDefinition {
    flashing_block((1920, 1080), (800, 0), columns, columns * 1080)
}

#[test]
fn a_full_height_column_fails_wcag_on_a_stated_screen_from_93_columns() {
    // The 10 degree field is round, and a column through its middle holds a
    // quarter of it sooner than the G176 rectangle, 351 rows high, does. The
    // rectangle 10 degrees high with the circle's area, 0.13743 by 0.17498
    // times 711 mm, is 368 by 469 pixels on 509 mm: 93 columns of 469 are
    // 43,617, more than a quarter of 172,592, 43,148, and 92 columns are
    // 43,148. On 508 mm it is 369 by 470: a quarter is 43,357.5, and 92
    // columns of 470 are 43,240.
    for screen in [reference_display(), desktop()] {
        assert_eq!(verdict(screen, &WCAG_2_3_1, &column(92)), Pass);
        assert_eq!(verdict(screen, &WCAG_2_3_1, &column(93)), Fail);
    }
    // By default 86 columns of 256 are 22,016, more than 21,824.
    let default = ViewingCondition::Default;
    assert_eq!(verdict(default, &WCAG_2_3_1, &column(85)), Pass);
    assert_eq!(verdict(default, &WCAG_2_3_1, &column(86)), Fail);
}

#[test]
fn a_full_height_column_fails_trace_on_a_stated_screen_from_92_or_93_columns() {
    // The proposal counts a quarter or more. On 509 mm 92 columns of the 469
    // rows of the rectangle standing up are 43,148, a quarter of 368 by 469.
    // On 508 mm the rectangle is 369 by 470, and 92 columns of 470 are
    // 43,240, under a quarter, 43,357.5.
    assert_eq!(verdict(desktop(), &TRACE_2024, &column(91)), Pass);
    assert_eq!(verdict(desktop(), &TRACE_2024, &column(92)), Fail);
    assert_eq!(verdict(reference_display(), &TRACE_2024, &column(92)), Pass);
    assert_eq!(verdict(reference_display(), &TRACE_2024, &column(93)), Fail);
    // By default the square of 416 pixels is the proposal's own window: 104
    // columns of 416 are 43,264.
    let default = ViewingCondition::Default;
    assert_eq!(verdict(default, &TRACE_2024, &column(103)), Pass);
    assert_eq!(verdict(default, &TRACE_2024, &column(104)), Fail);
}

#[test]
fn a_full_width_band_fails_trace_from_92_or_93_rows_on_a_stated_screen_and_from_104_by_default() {
    // Lying down, the rectangle with the circle's area is 469 by 368 pixels
    // on 509 mm, and 92 rows of 469 are 43,148. On 508 mm it is 470 by 369,
    // and 93 rows of 470 are 43,710. By default the proposal's square of 416
    // pixels a side counts: 104 rows of 416 are 43,264.
    assert_eq!(verdict(desktop(), &TRACE_2024, &band(91)), Pass);
    assert_eq!(verdict(desktop(), &TRACE_2024, &band(92)), Fail);
    assert_eq!(verdict(reference_display(), &TRACE_2024, &band(92)), Pass);
    assert_eq!(verdict(reference_display(), &TRACE_2024, &band(93)), Fail);
    let default = ViewingCondition::Default;
    assert_eq!(verdict(default, &TRACE_2024, &band(103)), Pass);
    assert_eq!(verdict(default, &TRACE_2024, &band(104)), Fail);
}

#[test]
fn a_stated_screen_also_measures_the_rectangles_of_the_circle() {
    let definition = flashing_block((1920, 1080), (100, 100), 155, 1);
    let analysis = analyse_under(desktop(), &definition, &WINDOWED);
    assert_eq!(analysis.results[0].other_windows, [rectangle(368, 469)]);
    assert_eq!(
        analysis.results[1].other_windows,
        [rectangle(368, 469), rectangle(469, 368)]
    );
    let analysis = analyse_under(ViewingCondition::Default, &definition, &WINDOWED);
    assert!(
        analysis
            .results
            .iter()
            .all(|result| result.other_windows.is_empty())
    );
}

#[test]
fn a_wide_frame_on_a_square_screen_fills_its_width() {
    // 1920 pixels on 1000 mm: 1.92 pixels per millimetre. 0.1745 and 0.1309
    // times 2,000 mm are 670.08 by 502.66 pixels, and 0.15507 times 2,000 mm
    // are 595.5.
    let small = flashing_block((1920, 1080), (100, 100), 155, 1);
    assert_eq!(
        windows(square_metre(), &small),
        [rectangle(670, 502), square(595)]
    );
}

#[test]
fn a_square_metre_from_two_metres_has_windows_of_349_by_261_and_310_pixels() {
    // At one pixel per millimetre, 0.1745 and 0.1309 times 2,000 mm are 349
    // by 261.8 pixels, and 0.15507 times 2,000 mm are 310.1. A quarter of
    // 349 by 261 pixels is 22,772.25: 65 rows of 349 and 87 more. A quarter
    // of 310 by 310 is 24,025: 77 rows of 310 and 155 more.
    let wcag_largest = flashing_block((1_000, 1_000), (400, 300), 349, 22_772);
    let wcag_smallest = flashing_block((1_000, 1_000), (400, 300), 349, 22_773);
    assert_eq!(
        windows(square_metre(), &wcag_largest),
        [rectangle(349, 261), square(310)]
    );
    assert_eq!(verdict(square_metre(), &WCAG_2_3_1, &wcag_largest), Pass);
    assert_eq!(verdict(square_metre(), &WCAG_2_3_1, &wcag_smallest), Fail);
    // The Trace proposal also measures the rectangle of the circle lying
    // down, 0.17498 by 0.13743 times 2,000 mm, 349 by 274 pixels. It holds
    // rows of 310, and a quarter of it is 23,906.5.
    let trace_largest = flashing_block((1_000, 1_000), (400, 300), 310, 23_906);
    let trace_smallest = flashing_block((1_000, 1_000), (400, 300), 310, 23_907);
    assert_eq!(verdict(square_metre(), &TRACE_2024, &trace_largest), Pass);
    assert_eq!(verdict(square_metre(), &TRACE_2024, &trace_smallest), Fail);
}

#[test]
fn the_same_video_seen_from_further_away_can_pass() {
    // From four metres the windows of the square metre are 698 by 523 and
    // 620 by 620 pixels, and their quarters 91,263.5 and 96,100. From two
    // metres they are 349 by 261 and 310 by 310.
    let far = ViewingCondition::stated(
        Screen::millimetres(1_000, 1_000),
        Length::millimetres(4_000),
    )
    .expect("a screen and a distance");
    let definition = flashing_block((1_000, 1_000), (100, 100), 620, 91_263);
    assert_eq!(
        windows(far, &definition),
        [rectangle(698, 523), square(620)]
    );
    assert_eq!(windowed(far, &definition), [Pass, Pass]);
    assert_eq!(windowed(square_metre(), &definition), [Fail, Fail]);
}

#[test]
fn a_frame_that_does_not_fill_the_screen_is_scaled_by_its_longer_side() {
    // A frame of 500 by 1000 pixels fills the height of the square metre,
    // at one pixel per millimetre, and half its width. The rectangle stays
    // 10 degrees wide and 7.5 high, because it is the viewer's field, not
    // the frame's.
    let portrait = flashing_block((500, 1_000), (100, 300), 310, 24_025);
    assert_eq!(
        windows(square_metre(), &portrait),
        [rectangle(349, 261), square(310)]
    );
    // A frame of 500 by 500 pixels fills the screen at half a pixel per
    // millimetre: 174.5 by 130.9 and 155.07 pixels.
    let small = flashing_block((500, 500), (100, 100), 155, 1);
    assert_eq!(
        windows(square_metre(), &small),
        [rectangle(174, 130), square(155)]
    );
}

#[test]
fn a_field_larger_than_the_frame_counts_the_frame_against_a_quarter_of_the_field() {
    // A frame of 320 by 180 pixels on the desktop screen, seen from four
    // metres: 0.629 pixels per millimetre, so windows of 439.3 by 329.5 and
    // 390.4 pixels. Their quarters are 36,107.75 and 38,025 pixels, of the
    // 57,600 the frame has.
    let far = ViewingCondition::stated(Screen::millimetres(509, 286), Length::millimetres(4_000))
        .expect("a screen and a distance");
    let wcag_largest = flashing_block((320, 180), (0, 0), 320, 36_107);
    let wcag_smallest = flashing_block((320, 180), (0, 0), 320, 36_108);
    assert_eq!(
        windows(far, &wcag_largest),
        [rectangle(439, 329), square(390)]
    );
    assert_eq!(verdict(far, &WCAG_2_3_1, &wcag_largest), Pass);
    assert_eq!(verdict(far, &WCAG_2_3_1, &wcag_smallest), Fail);
    // The Trace proposal also measures the rectangle of the circle, 345 by
    // 440 pixels, whose quarter is 37,950.
    let trace_largest = flashing_block((320, 180), (0, 0), 320, 37_949);
    let trace_smallest = flashing_block((320, 180), (0, 0), 320, 37_950);
    assert_eq!(verdict(far, &TRACE_2024, &trace_largest), Pass);
    assert_eq!(verdict(far, &TRACE_2024, &trace_smallest), Fail);
}

#[test]
fn the_flash_check_of_the_whole_frame_rule_sets_does_not_depend_on_the_viewing_condition() {
    // Their pattern check does: the viewing condition turns pixels into degrees for the band of
    // stripe periods that count.
    let definition = flashing_block((320, 180), (0, 0), 320, 14_401);
    let default = analyse(&definition, &BROADCAST);
    let stated = analyse_under(desktop(), &definition, &BROADCAST);
    for (default, stated) in default.results.iter().zip(&stated.results) {
        assert_eq!(default.failures, stated.failures);
        assert_eq!(stated.verdict, Fail);
        assert_eq!(stated.window, None);
        let flash_interpretations = |result: &RuleSetResult| -> Vec<&str> {
            result
                .interpretations
                .iter()
                .filter(|interpretation| result.rule_set.interpretations.contains(interpretation))
                .map(|interpretation| interpretation.id)
                .collect()
        };
        assert_eq!(
            flash_interpretations(default),
            flash_interpretations(stated)
        );
    }
}

fn interpretation_ids(
    viewing_condition: ViewingCondition,
    rule_set: &RuleSet,
) -> Vec<&'static str> {
    let definition = flashing_block((1920, 1080), (0, 0), 416, 1);
    analyse_under(viewing_condition, &definition, &[*rule_set]).results[0]
        .interpretations
        .iter()
        .map(|interpretation| interpretation.id)
        .collect()
}

#[test]
fn a_verdict_says_which_viewing_condition_sized_its_window() {
    assert_eq!(
        interpretation_ids(desktop(), &WCAG_2_3_1),
        [
            "red-transition-within-66-ms",
            "luminance-extrema-ignore-subcritical-reversals",
            "runs-in-a-half-open-second",
            "wcag-concurrent-flash-area",
            "ten-degree-field-as-the-known-display-rectangle",
            "ten-degree-field-also-as-tall-as-the-circle",
            "red-on-linear-light-counted-apart",
        ]
    );
    assert_eq!(
        interpretation_ids(desktop(), &TRACE_2024),
        [
            "transition-within-66-ms",
            "runs-in-a-half-open-second",
            "transitions-pass-a-synchrony-gate",
            "ten-degree-field-as-a-square",
            "ten-degree-field-also-as-tall-as-the-circle",
            "red-on-linear-light-counted-apart",
        ]
    );
    assert!(
        interpretation_ids(ViewingCondition::Default, &WCAG_2_3_1)
            .contains(&"window-scales-with-the-frame")
    );
    assert!(
        interpretation_ids(ViewingCondition::Default, &TRACE_2024)
            .contains(&"window-scales-with-the-frame")
    );
}

#[test]
fn what_counts_as_a_fine_pattern_follows_the_stated_screen() {
    // On the desktop screen 0.1 degree is 0.001745 times 711 mm, 4.69
    // pixels: squares of 4 pixels are fine and squares of 5 pixels are not.
    // By default 0.1 degree is 3.41 pixels, and squares of 4 pixels are not
    // fine.
    let wcag = |viewing_condition, side| {
        let board = checkerboard(BLACK, WHITE, side);
        verdict(viewing_condition, &WCAG_2_3_1, &board)
    };
    assert_eq!(wcag(desktop(), 4), Pass);
    assert_eq!(wcag(desktop(), 5), Fail);
    assert_eq!(wcag(ViewingCondition::Default, 4), Fail);
    // A screen of 1920 by 1080 mm holds one pixel per millimetre. From
    // 2,860 mm 0.1 degree is 4.99 pixels, a hundredth of the rectangle's
    // width of 499.07: squares of 5 pixels are not fine. A hundredth of the
    // circle's diameter, 5.004 pixels, would have made them fine.
    let screen = ViewingCondition::stated(
        Screen::millimetres(1_920, 1_080),
        Length::millimetres(2_860),
    )
    .expect("a screen and a distance");
    assert_eq!(wcag(screen, 4), Pass);
    assert_eq!(wcag(screen, 5), Fail);
}

#[test]
fn a_frame_of_2_to_the_32_pixels_is_refused_for_the_rule_sets_with_windows() {
    let definition = flashing_block((4, 4), (0, 0), 4, 16);
    let frame = definition
        .frames()
        .expect("a definition that renders")
        .next()
        .expect("one frame");
    let mut format = format_of(&frame);
    format.width = 65_536;
    format.height = 65_536;
    for rule_sets in [&[WCAG_2_3_1][..], &[TRACE_2024][..], &RULE_SETS[..]] {
        let error = Analyzer::new(rule_sets, ViewingCondition::Default, format)
            .expect_err("more pixels than a window can count");
        assert_eq!(error, AnalysisError::TooManyPixels);
    }
}

#[test]
fn the_default_pattern_viewing_distance_is_3_picture_heights() {
    assert_eq!(
        seizurecheck_core::viewing_condition::DEFAULT_PATTERN_VIEWING_DISTANCE_TENTHS_OF_PICTURE_HEIGHTS,
        30
    );
}
