//! A stated viewing condition: the caller gives the screen's width and
//! height, or its diagonal, and the viewing distance, and the analysis sizes
//! the window for a 10 degree field of view on that screen.
//!
//! Under WCAG the window is the rectangle that technique G176 gives for a
//! known display, 10 degrees wide and 7.5 high: 0.1745 by 0.1309 times the
//! viewing distance. Under the Trace Center 2024 proposal it is the square
//! with the area of a 10 degree circle seen head-on, whose side is
//! `sqrt(pi) * tan(5 degrees)` = 0.15507 times the viewing distance. Both
//! also measure a rectangle as tall as the circle, and Trace measures its
//! transpose too. Each window rounds the field up to whole pixels of the
//! displayed frame. The area limit uses the field's own area in pixels,
//! rounded down for WCAG's "more than" and up for Trace's "or more". The
//! sizes here were worked out outside this code base in exact rational
//! arithmetic.

use seizurecheck_core::analysis::{AnalysisError, Analyzer, RuleSetResult, Verdict, Window};
use seizurecheck_core::rule_set::{RULE_SETS, RuleSet, TRACE_2024, WCAG_2_3_1};
use seizurecheck_core::viewing_condition::{
    Distance, Length, LengthUnit, Screen, ViewingCondition, ViewingConditionError,
};
use seizurecheck_testgen::VideoDefinition;

use crate::support::{
    BLACK, BROADCAST, Fail, Pass, WHITE, WINDOWED, WindowedVerdicts, analyse, analyse_under,
    checkerboard, flashing_block, format_of, layered, mask, seven_transitions, toggling,
    verdicts_of,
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

/// Each window as its width, its height and the pixels of the field the
/// area limit is a share of.
fn windows(
    viewing_condition: ViewingCondition,
    definition: &VideoDefinition,
) -> [(u32, u32, u64); 2] {
    let analysis = analyse_under(viewing_condition, definition, &WINDOWED);
    [0, 1].map(|index| {
        let window: Window = analysis.results[index]
            .window
            .expect("a rule set that measures windows");
        (window.width, window.height, window.field_pixels())
    })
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

/// The square metre of [`square_metre`] seen from `nearest` to `farthest` millimetres.
fn square_metre_over(nearest: u32, farthest: u32) -> ViewingCondition {
    ViewingCondition::stated(
        Screen::millimetres(1_000, 1_000),
        Distance::Range {
            nearest: Length::millimetres(nearest),
            farthest: Length::millimetres(farthest),
        },
    )
    .expect("a screen and a range of distances")
}

#[test]
fn a_range_of_distances_goes_from_the_nearest_to_a_farther_one() {
    let over = |nearest, farthest| {
        ViewingCondition::stated(
            Screen::millimetres(509, 286),
            Distance::Range {
                nearest: Length::millimetres(nearest),
                farthest: Length::millimetres(farthest),
            },
        )
        .map(ViewingCondition::is_stated)
    };
    assert_eq!(over(500, 501), Ok(true));
    assert_eq!(
        over(500, 500),
        Err(ViewingConditionError::FarthestNotFarther)
    );
    assert_eq!(
        over(500, 499),
        Err(ViewingConditionError::FarthestNotFarther)
    );
    assert_eq!(over(0, 500), Err(ViewingConditionError::NoDistance));
    assert_eq!(over(500, 0), Err(ViewingConditionError::NoDistance));
    assert_eq!(over(500, 1_000_001), Err(ViewingConditionError::TooLong));
    assert_eq!(
        ViewingConditionError::FarthestNotFarther.to_string(),
        "the farthest viewing distance of a range must be longer than the nearest"
    );
}

/// Two white columns of 65 columns over the whole height of a black 1000 by 1000 frame, 288
/// columns apart, with seven transitions within a quarter of a second.
fn two_columns() -> VideoDefinition {
    let columns = mask(1_000, 1_000, |column, _| {
        (100..165).contains(&column) || (453..518).contains(&column)
    });
    layered((30, 1), vec![(columns, seven_transitions())])
}

#[test]
fn a_range_of_distances_fails_a_flash_that_only_its_farthest_end_fails() {
    // At one pixel per millimetre no window from 2,000 mm is over 350 columns wide, so none holds
    // much of both columns. The most is 65 of the standing window's 350 rows, 22,750 pixels,
    // below WCAG's 22,842 and Trace's 24,047. From 2,400 mm WCAG's window is 419 by 315 and
    // Trace's lying window 420 by 330, and both hold both columns: 40,950 and 42,900 pixels,
    // more than a quarter of their fields, 32,892 and 34,627.
    let video = two_columns();
    assert_eq!(windowed(square_metre(), &video), [Pass, Pass]);
    let from_the_farthest = ViewingCondition::stated(
        Screen::millimetres(1_000, 1_000),
        Length::millimetres(2_400),
    )
    .expect("a screen and a distance");
    assert_eq!(windowed(from_the_farthest, &video), [Fail, Fail]);
    assert_eq!(
        windowed(square_metre_over(2_000, 2_400), &video),
        [Fail, Fail]
    );
}

/// The angles of WCAG's fine patterns come from the distance of each window. From 1,800 mm the
/// box of 0.2 degree in which rises and falls balance is 6 pixels a side, two bars, and no
/// transition counts. From 2,600 mm it is 9 pixels a side. Around the middle of a bar it holds
/// two bars of one direction and one of the other, so a third of the transitions counts, over
/// the limit of a quarter of the field.
#[test]
fn a_range_of_distances_fails_fine_bars_that_only_its_farthest_end_fails() {
    let bars = |first| mask(1_000, 1_000, move |column, _| (column / 3) % 2 == first);
    let video = layered(
        (30, 1),
        vec![
            (bars(0), seven_transitions()),
            (bars(1), toggling(WHITE, BLACK, &[2, 3, 4, 5, 6, 7, 8], 12)),
        ],
    );
    let from = |distance: Distance| {
        let viewing = ViewingCondition::stated(Screen::millimetres(1_000, 1_000), distance)
            .expect("a screen and a distance");
        verdicts_of(viewing, &video, &[WCAG_2_3_1])
    };
    let [near, far] = [1_800, 2_600].map(Length::millimetres);
    assert_eq!(from(near.into()), [Pass]);
    assert_eq!(from(far.into()), [Fail]);
    let range = Distance::Range {
        nearest: near,
        farthest: far,
    };
    assert_eq!(from(range), [Fail]);
}

#[test]
fn a_range_of_distances_measures_no_window_between_its_ends() {
    // The columns fail from 2,400 mm. From 4,000 mm a window holds both columns, over 524 rows
    // under WCAG and 550 of Trace's lying window, 700 columns wide, and up to 700 rows of its
    // standing one, 91,000 pixels at most, below the 91,368 and 96,186 of the limits. So a range
    // over 2,400 mm passes, a limit that docs/what-a-pass-does-not-cover.md names.
    assert_eq!(
        windowed(square_metre_over(2_000, 4_000), &two_columns()),
        [Pass, Pass]
    );
}

#[test]
fn a_range_of_distances_measures_the_windows_of_both_ends() {
    let definition = flashing_block((1_000, 1_000), (100, 100), 155, 1);
    let sizes = |viewing_condition| {
        let analysis = analyse_under(viewing_condition, &definition, &WINDOWED);
        [0, 1].map(|index| {
            let result = &analysis.results[index];
            result
                .window
                .iter()
                .chain(&result.other_windows)
                .map(|window| (window.width, window.height, window.field_pixels()))
                .collect::<Vec<_>>()
        })
    };
    let from_four_metres = ViewingCondition::stated(
        Screen::millimetres(1_000, 1_000),
        Length::millimetres(4_000),
    )
    .expect("a screen and a distance");
    let [near, far] = [sizes(square_metre()), sizes(from_four_metres)];
    let over = sizes(square_metre_over(2_000, 4_000));
    for index in [0, 1] {
        assert_eq!(
            over[index],
            [near[index].clone(), far[index].clone()].concat()
        );
    }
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
        Some(metres(1_000_000_000).into())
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
    assert_eq!(screen.distance(), Distance::One(Length::millimetres(711)));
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
fn every_viewing_condition_but_a_diagonal_says_the_shape_of_the_screen() {
    assert_eq!(ViewingCondition::Default.screen_shape(), Some((1920, 1080)));
    let page = ViewingCondition::shown_at(400, 300).expect("a size above 0");
    assert_eq!(page.screen_shape(), Some((400, 300)));
    assert_eq!(desktop().screen_shape(), Some((509_000, 286_000)));
    assert_eq!(diagonal_of_23_inches().screen_shape(), None);
}

#[test]
fn a_diagonal_sizes_the_windows_on_its_picture() {
    // 1920 pixels on 509.175 mm are 3.7708 pixels per millimetre. 0.1745 and 0.1309 times
    // 711 mm are 467.8 by 350.9 pixels, 164,188.4 in all, in a window of 468 by 351, and the
    // square of the circle 415.7, 172,846.6 in all, in one of 416.
    let landscape = flashing_block((1920, 1080), (0, 0), 416, 1);
    let fields = [(468, 351, 164_188), (416, 416, 172_847)];
    assert_eq!(windows(diagonal_of_23_inches(), &landscape), fields);
    // The rectangle stays 10 degrees wide on a portrait frame.
    let portrait = flashing_block((1080, 1920), (0, 0), 416, 1);
    assert_eq!(windows(diagonal_of_23_inches(), &portrait), fields);
    // A quarter of 164,188.4 pixels is 41,047.1.
    let wcag_largest = flashing_block((1920, 1080), (0, 0), 468, 41_047);
    let wcag_smallest = flashing_block((1920, 1080), (0, 0), 468, 41_048);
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
    // 50.91 by 28.65 cm from 0.711 m: 1920 pixels on 509.1 mm are 3.7714 pixels per
    // millimetre, so the WCAG rectangle is 467.9 by 351.0002 pixels, in a window of 468 by 352,
    // and the square 415.8, in one of 416. Rounded to whole millimetres the screen would give a
    // rectangle of 468.5 by 351.5 at 509 by 286 mm and 467.1 by 350.4 at 510 by 287 mm.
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
        [(468, 352, 164_236), (416, 416, 172_898)]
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
        [(470, 353, 165_356), (418, 418, 174_076)]
    );
}

#[test]
fn wcag_measures_the_known_display_rectangle_and_trace_the_square_of_the_circle() {
    // 1080 pixels on 286 mm are 3.776 pixels per millimetre. 0.1745 and
    // 0.1309 times 711 mm are 124.07 and 93.07 mm: 468.5 by 351.5 pixels,
    // 164,660.6 in all. 0.15507 times 711 mm are 110.25 mm: 416.3 pixels,
    // 173,343.7 in all.
    let definition = flashing_block((1920, 1080), (0, 0), 416, 1);
    assert_eq!(
        windows(desktop(), &definition),
        [(469, 352, 164_660), (417, 417, 173_344)]
    );
    // 1920 pixels on 508 mm are 3.780 pixels per millimetre: 468.9 by 351.8
    // pixels, 164,948.9 in all, and 416.7, 173,647.2 in all.
    assert_eq!(
        windows(reference_display(), &definition),
        [(469, 352, 164_948), (417, 417, 173_648)]
    );
}

#[test]
fn on_a_stated_screen_wcag_fails_above_a_quarter_of_its_field() {
    // A quarter of 164,948.9 pixels is 41,237.2, and of 164,660.6 it is
    // 41,165.2.
    for (screen, largest) in [(reference_display(), 41_237), (desktop(), 41_165)] {
        let block = |pixels| flashing_block((1920, 1080), (700, 500), 469, pixels);
        assert_eq!(verdict(screen, &WCAG_2_3_1, &block(largest)), Pass);
        assert_eq!(verdict(screen, &WCAG_2_3_1, &block(largest + 1)), Fail);
    }
    // By default WCAG measures 341 by 256 pixels, of which the block holds
    // 341 columns of 87 rows and more.
    let largest = flashing_block((1920, 1080), (700, 500), 469, 41_165);
    assert_eq!(
        verdict(ViewingCondition::Default, &WCAG_2_3_1, &largest),
        Fail
    );
}

#[test]
fn on_a_stated_screen_trace_fails_a_quarter_of_its_field() {
    // A quarter of 173,647.2 pixels is 43,411.8, of 173,343.7 it is
    // 43,335.9, and of the default 416 by 416 it is 43,264: 104 rows of 416.
    for (screen, smallest) in [
        (reference_display(), 43_412),
        (desktop(), 43_336),
        (ViewingCondition::Default, 43_264),
    ] {
        let block = |pixels| flashing_block((1920, 1080), (700, 500), 416, pixels);
        assert_eq!(verdict(screen, &TRACE_2024, &block(smallest - 1)), Pass);
        assert_eq!(verdict(screen, &TRACE_2024, &block(smallest)), Fail);
    }
}

#[test]
fn on_the_desktop_screen_trace_fails_a_quarter_of_the_rectangle_of_the_circle() {
    // Only the rectangle lying down can hold all 470 columns. A quarter
    // of its field is 43,335.9 pixels, below a quarter of the 470 by 369
    // window. The last row of the block must count toward the limit.
    let one_less = flashing_block((1920, 1080), (700, 500), 470, 43_335);
    let exactly = flashing_block((1920, 1080), (700, 500), 470, 43_336);
    assert_eq!(verdict(desktop(), &TRACE_2024, &one_less), Pass);
    assert_eq!(verdict(desktop(), &TRACE_2024, &exactly), Fail);
}

#[test]
fn a_full_width_band_fails_wcag_on_the_reference_display_from_88_rows() {
    // The rectangle's window holds 469 pixels of each row of the band, and
    // 88 rows of 469 are 41,272, more than a quarter of the field on either
    // screen. 87 rows are 40,803.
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
    // The standing window holds 470 rows on the desktop and 471 on the
    // reference display. At 92 columns that gives 43,240 and 43,332 pixels,
    // below the field limits of 43,335.9 and 43,411.8. At 93 both fail.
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
fn a_full_height_column_fails_trace_on_a_stated_screen_from_93_columns() {
    for screen in [reference_display(), desktop()] {
        assert_eq!(verdict(screen, &TRACE_2024, &column(92)), Pass);
        assert_eq!(verdict(screen, &TRACE_2024, &column(93)), Fail);
    }
    // The default square holds 104 columns of 416 pixels in a quarter.
    let default = ViewingCondition::Default;
    assert_eq!(verdict(default, &TRACE_2024, &column(103)), Pass);
    assert_eq!(verdict(default, &TRACE_2024, &column(104)), Fail);
}

#[test]
fn a_full_width_band_fails_trace_from_93_rows_on_a_stated_screen_and_from_104_by_default() {
    // The rectangle lying down holds as many pixels of a band as the
    // standing rectangle holds of a column of the same width.
    for screen in [reference_display(), desktop()] {
        assert_eq!(verdict(screen, &TRACE_2024, &band(92)), Pass);
        assert_eq!(verdict(screen, &TRACE_2024, &band(93)), Fail);
    }
    let default = ViewingCondition::Default;
    assert_eq!(verdict(default, &TRACE_2024, &band(103)), Pass);
    assert_eq!(verdict(default, &TRACE_2024, &band(104)), Fail);
}

#[test]
fn a_stated_screen_also_measures_the_rectangles_of_the_circle() {
    let definition = flashing_block((1920, 1080), (100, 100), 155, 1);
    let other_windows = |result: &RuleSetResult| {
        result
            .other_windows
            .iter()
            .map(|window| (window.width, window.height, window.field_pixels()))
            .collect::<Vec<_>>()
    };
    // The same field rounds down for WCAG and up for Trace.
    let analysis = analyse_under(desktop(), &definition, &WINDOWED);
    assert_eq!(other_windows(&analysis.results[0]), [(369, 470, 173_343)]);
    assert_eq!(
        other_windows(&analysis.results[1]),
        [(369, 470, 173_344), (470, 369, 173_344)]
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
        [(671, 503, 336_819), (596, 596, 354_582)]
    );
}

#[test]
fn a_square_metre_from_two_metres_has_fields_of_349_by_261_8_and_310_1_pixels() {
    // At one pixel per millimetre, 0.1745 and 0.1309 times 2,000 mm are 349
    // by 261.8 pixels, and 0.15507 times 2,000 mm are 310.1. A quarter of
    // 349 by 261.8 pixels is 22,842.05: 65 rows of 349 and 157 more. A
    // quarter of 310.1 by 310.1 is 24,046.6: 77 rows of 311 and 99 more.
    let wcag_largest = flashing_block((1_000, 1_000), (400, 300), 349, 22_842);
    let wcag_smallest = flashing_block((1_000, 1_000), (400, 300), 349, 22_843);
    assert_eq!(
        windows(square_metre(), &wcag_largest),
        [(349, 262, 91_368), (311, 311, 96_187)]
    );
    assert_eq!(verdict(square_metre(), &WCAG_2_3_1, &wcag_largest), Pass);
    assert_eq!(verdict(square_metre(), &WCAG_2_3_1, &wcag_smallest), Fail);
    let trace_largest = flashing_block((1_000, 1_000), (400, 300), 311, 24_046);
    let trace_smallest = flashing_block((1_000, 1_000), (400, 300), 311, 24_047);
    assert_eq!(verdict(square_metre(), &TRACE_2024, &trace_largest), Pass);
    assert_eq!(verdict(square_metre(), &TRACE_2024, &trace_smallest), Fail);
}

#[test]
fn the_same_video_seen_from_further_away_can_pass() {
    // From four metres the fields of the square metre are 698 by 523.6 and
    // 620.3 by 620.3 pixels, and their quarters 91,368.2 and 96,186.3. From
    // two metres they are 349 by 261.8 and 310.1 by 310.1.
    let far = ViewingCondition::stated(
        Screen::millimetres(1_000, 1_000),
        Length::millimetres(4_000),
    )
    .expect("a screen and a distance");
    let definition = flashing_block((1_000, 1_000), (100, 100), 620, 91_263);
    assert_eq!(
        windows(far, &definition),
        [(698, 524, 365_472), (621, 621, 384_746)]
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
    let portrait = flashing_block((500, 1_000), (100, 300), 311, 24_047);
    assert_eq!(
        windows(square_metre(), &portrait),
        [(349, 262, 91_368), (311, 311, 96_187)]
    );
    // A frame of 500 by 500 pixels fills the screen at half a pixel per
    // millimetre: 174.5 by 130.9 and 155.07 pixels.
    let small = flashing_block((500, 500), (100, 100), 155, 1);
    assert_eq!(
        windows(square_metre(), &small),
        [(175, 131, 22_842), (156, 156, 24_047)]
    );
}

#[test]
fn a_field_larger_than_the_frame_counts_the_frame_against_a_quarter_of_the_field() {
    // A frame of 320 by 180 pixels on the desktop screen, seen from four
    // metres: 0.629 pixels per millimetre, so fields of 439.3 by 329.5 and
    // 390.4 pixels. Their quarters are 36,191.6 and 38,100.1 pixels, of the
    // 57,600 the frame has.
    let far = ViewingCondition::stated(Screen::millimetres(509, 286), Length::millimetres(4_000))
        .expect("a screen and a distance");
    let wcag_largest = flashing_block((320, 180), (0, 0), 320, 36_191);
    let wcag_smallest = flashing_block((320, 180), (0, 0), 320, 36_192);
    assert_eq!(
        windows(far, &wcag_largest),
        [(440, 330, 144_766), (391, 391, 152_401)]
    );
    assert_eq!(verdict(far, &WCAG_2_3_1, &wcag_largest), Pass);
    assert_eq!(verdict(far, &WCAG_2_3_1, &wcag_smallest), Fail);
    let trace_largest = flashing_block((320, 180), (0, 0), 320, 38_100);
    let trace_smallest = flashing_block((320, 180), (0, 0), 320, 38_101);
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
    for rule_set in [WCAG_2_3_1, TRACE_2024] {
        let both_ends = "flash-windows-from-both-ends-of-a-range";
        assert!(
            interpretation_ids(square_metre_over(2_000, 4_000), &rule_set).contains(&both_ends)
        );
        assert!(!interpretation_ids(square_metre(), &rule_set).contains(&both_ends));
    }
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
