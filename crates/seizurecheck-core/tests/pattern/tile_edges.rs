//! A pattern's area does not depend on where the pattern lies against the tiles of the frame
//! map. The frame map tests coherence per tile of 16 x 16 pixels at 1920 x 1080, and a tile at
//! the edge of a pattern can hold only one to three of its lines, see the section "Frame map"
//! of `docs/architecture/pattern-model.md`.
//!
//! The rectangles of the limits lie 100 pixels or more from the frame's edge, on a grey surround
//! that differs critically from both stripes, so that their pattern pixels are exactly the
//! rectangle in every orientation. "Unaligned" rectangles end 2 or 3 lines after a tile edge on
//! every side, and "aligned" ones start and end on tile edges. Each stripe that the rectangle
//! cuts keeps 3 pixels or more along rows and columns, so that upright and level stripes join
//! their chains up to the rectangle's edge.
//!
//! The motion stage sorts each tile by its flips. A tile at the start or the end of the scan
//! lines that holds only the few pixels nearest one end of their stripes sees flips on one side
//! only, whatever the stripes do, so the changing patterns are tested where such a tile holds 2
//! lines, and a drifting pattern is tested at the same place for the other side, see
//! `docs/adr/0176-a-flip-that-keeps-its-stripe-s-ends-is-a-reversal.md` and
//! `docs/adr/0177-an-end-tile-of-a-pattern-is-judged-with-the-tile-its-stripes-continue-into.md`.

use seizurecheck_core::pattern::PatternWarningKind::FlowingPattern;
use seizurecheck_testgen::pattern::{Motion, Pattern, PatternLayer, Shape};

use crate::support::{
    ALL_FAIL, ALL_PASS, Found, Layered, Verdicts, layer, on_four_threads, rect, upright_stripes,
};

/// Stripes with a period of 20 pixels whose normal is turned by `degrees` from the rows:
/// 0 is upright, 90 level. The weights are 1024 times the cosine and sine.
fn turned(degrees: u32) -> Pattern {
    let (a, b) = match degrees {
        0 => (1_024, 0),
        30 => (887, 512),
        45 => (724, 724),
        90 => (0, 1_024),
        _ => panic!("an angle of the tests"),
    };
    Pattern::Stripes {
        a,
        b,
        period: 20 * 1_024,
        duty: 10 * 1_024,
        light: 255,
        dark: 0,
        wave: None,
    }
}

/// The orientations the limits are tested in: upright, level and two slants.
const ANGLES: [u32; 4] = [0, 90, 45, 30];

/// The layers of `pattern` on `shape` over a grey of 128, 43 cd/m2 at the sRGB peak of
/// 200 cd/m2: more than 20 cd/m2 from black and from white.
fn on_grey(pattern: Pattern, shape: Shape, motion: Option<Motion>) -> Vec<PatternLayer> {
    vec![
        layer(
            Pattern::Flat {
                grey: 128,
                light: 0,
                dark: 0,
            },
            Shape::Full,
            None,
        ),
        layer(pattern, shape, motion),
    ]
}

/// The verdicts on stripes turned by `degrees` over `shape` at 1920 x 1080, still for 16 frames.
fn still(degrees: u32, shape: Shape) -> Verdicts {
    Layered::hd(16, on_grey(turned(degrees), shape, None))
        .found()
        .verdicts
}

/// The verdicts and warnings on stripes turned by `degrees` over `shape` that move by `motion`,
/// for `frames` frames.
fn moving(degrees: u32, shape: Shape, frames: u32, motion: Motion) -> Found {
    Layered::hd(frames, on_grey(turned(degrees), shape, Some(motion))).found()
}

/// The verdicts on the same stripes moving to and fro by up to 5 pixels, 5,120 of the
/// generator's units, once every 10 frames, for 30 frames.
fn oscillating(degrees: u32, shape: Shape) -> Verdicts {
    let motion = Motion::Oscillate {
        amp: 5 * 1_024,
        period: 10,
    };
    moving(degrees, shape, 30, motion).verdicts
}

/// The verdicts on the same stripes reversing in contrast every 8 frames, for 20 frames.
fn reversing(degrees: u32, shape: Shape) -> Verdicts {
    moving(degrees, shape, 20, Motion::Reverse { every: 8 }).verdicts
}

#[test]
fn a_changing_pattern_whose_last_tile_row_holds_two_of_its_rows_fails_just_over_a_quarter() {
    // Issue 90. Rows 100 to 897: the tile row from row 896 holds rows 896 and 897. 650 x 798 is
    // 518,700 pixels, 25.01% of 2,073,600.
    let verdicts = Layered::hd(
        40,
        vec![layer(
            upright_stripes(20, 255, 0),
            rect(100, 100, 650, 798),
            Some(Motion::Reverse { every: 8 }),
        )],
    )
    .found()
    .verdicts;
    assert_eq!(verdicts, ALL_FAIL);
}

#[test]
fn a_reversing_pattern_whose_first_tile_column_holds_two_columns_of_a_stripe_fails() {
    // Issue 92. Column 110 starts a dark stripe 10 pixels wide, and the tile column from column
    // 96 holds only columns 110 and 111 of the pattern. 804 x 645 is 518,580 pixels, 25.009% of
    // 2,073,600.
    assert_eq!(reversing(0, rect(110, 110, 804, 645)), ALL_FAIL);
}

#[test]
fn a_reversing_pattern_whose_last_tile_row_holds_two_rows_of_a_stripe_fails() {
    // Issue 92. Level stripes from row 106 end with a full light stripe at row 689, and the tile
    // row from row 688 holds only rows 688 and 689. 888 x 584 is 518,592 pixels, 25.009%.
    assert_eq!(reversing(90, rect(106, 106, 888, 584)), ALL_FAIL);
}

#[test]
fn a_changing_pattern_over_a_quarter_fails_wherever_it_lies_against_the_tiles() {
    // Unaligned: 888 x 584 = 518,592 pixels, 25.009%, from column and row 106, and the same
    // turned, so that every side ends 2 lines after a tile edge. Aligned: 624 x 832 = 519,168,
    // 25.037%, from column and row 112.
    let cases: Vec<_> = ANGLES
        .into_iter()
        .flat_map(|degrees| {
            [
                ("unaligned", degrees, rect(106, 106, 888, 584)),
                ("unaligned and turned", degrees, rect(106, 106, 584, 888)),
                ("aligned", degrees, rect(112, 112, 624, 832)),
            ]
        })
        .collect();
    let results = on_four_threads(&cases, |&(_, degrees, shape)| reversing(degrees, shape));
    for (&(label, degrees, _), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, ALL_FAIL, "{label}, {degrees} degrees");
    }
}

#[test]
fn an_oscillating_pattern_over_a_quarter_fails_wherever_it_lies_against_the_tiles() {
    // The rectangles of the reversing patterns: the first tile column or row holds 2 or 6 lines,
    // and the last 2. Slanted stripes are tested on tile edges only, 25.037%: where a rectangle
    // cuts them, a tile that holds the last 2 columns sees few flips and is stationary, which
    // loses up to 0.021% of the frame, see the known limits of
    // `docs/architecture/pattern-model.md`.
    let mut cases = Vec::new();
    for degrees in [0, 90] {
        for shape in [
            rect(110, 110, 804, 645),
            rect(106, 106, 888, 584),
            rect(106, 106, 584, 888),
        ] {
            cases.push((degrees, shape));
        }
    }
    for degrees in ANGLES {
        cases.push((degrees, rect(112, 112, 624, 832)));
    }
    let results = on_four_threads(&cases, |&(degrees, shape)| oscillating(degrees, shape));
    for (&(degrees, shape), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, ALL_FAIL, "{degrees} degrees, {shape:?}");
    }
}

#[test]
fn a_flashing_pattern_over_a_quarter_fails_wherever_it_lies_against_the_tiles() {
    // Stripes shown for 6 frames and gone for 6, 2.5 times a second, over the rectangles of the
    // reversing patterns. Every pixel returns to what it was, so every tile flashes and is
    // changing, end tiles included.
    let cases: Vec<_> = ANGLES
        .into_iter()
        .flat_map(|degrees| {
            [rect(110, 110, 804, 645), rect(106, 106, 888, 584)]
                .into_iter()
                .map(move |shape| (degrees, shape))
        })
        .collect();
    let results = on_four_threads(&cases, |&(degrees, shape)| {
        moving(degrees, shape, 30, Motion::Flash { on: 6, off: 6 }).verdicts
    });
    for (&(degrees, shape), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, ALL_FAIL, "{degrees} degrees, {shape:?}");
    }
}

#[test]
fn an_oscillating_pattern_at_or_under_a_quarter_passes_wherever_it_lies_against_the_tiles() {
    // The rectangles of the reversing patterns at or under the limit: 24.992% unaligned and
    // exactly 25% on tile edges.
    let mut cases = Vec::new();
    for degrees in [0, 90] {
        for shape in [rect(106, 106, 681, 761), rect(106, 106, 761, 681)] {
            cases.push((degrees, shape));
        }
    }
    for degrees in ANGLES {
        cases.push((degrees, rect(144, 112, 1_200, 432)));
    }
    let results = on_four_threads(&cases, |&(degrees, shape)| oscillating(degrees, shape));
    for (&(degrees, shape), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, ALL_PASS, "{degrees} degrees, {shape:?}");
    }
}

#[test]
fn a_changing_pattern_over_a_quarter_fails_wherever_its_first_tile_column_starts() {
    // Upright stripes are found along rows, so the left and right edges are where a tile holds
    // the first or last pixels of the stripes. The 888 x 584 pixels from row 106 move right
    // across a whole tile, 25.009% of the frame each. The columns left out cut a stripe at one
    // end to 1 or 2 pixels, which are no pattern pixels, still or not.
    let lefts = [96, 97, 100, 101, 102, 105, 106, 107, 110, 111];
    let results = on_four_threads(&lefts, |&left| reversing(0, rect(left, 106, 888, 584)));
    for (left, verdicts) in lefts.into_iter().zip(results) {
        assert_eq!(verdicts, ALL_FAIL, "from column {left}");
    }
}

#[test]
fn a_changing_pattern_at_or_under_a_quarter_passes_wherever_it_lies_against_the_tiles() {
    // Unaligned: 681 x 761 = 518,241 pixels, 24.992%, from column and row 106, and the same
    // turned. Aligned: 1,200 x 432 = 518,400, exactly 25%, from column 144 and row 112.
    let cases: Vec<_> = ANGLES
        .into_iter()
        .flat_map(|degrees| {
            [
                ("unaligned", degrees, rect(106, 106, 681, 761)),
                ("unaligned and turned", degrees, rect(106, 106, 761, 681)),
                ("aligned", degrees, rect(144, 112, 1_200, 432)),
            ]
        })
        .collect();
    let results = on_four_threads(&cases, |&(_, degrees, shape)| reversing(degrees, shape));
    for (&(label, degrees, _), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, ALL_PASS, "{label}, {degrees} degrees");
    }
}

#[test]
fn a_stationary_pattern_over_40_percent_fails_wherever_it_lies_against_the_tiles() {
    // Unaligned: 1,428 x 581 = 829,668 pixels, 40.011%, from column 110 and row 126. Aligned:
    // 1,104 x 752 = 830,208, 40.037%, from column and row 112. ISO 9241-391 counts a stationary
    // pattern from 9 pairs, and these have more.
    let cases: Vec<_> = ANGLES
        .into_iter()
        .flat_map(|degrees| {
            [
                ("unaligned", degrees, rect(110, 126, 1_428, 581)),
                ("aligned", degrees, rect(112, 112, 1_104, 752)),
            ]
        })
        .collect();
    let results = on_four_threads(&cases, |&(_, degrees, shape)| still(degrees, shape));
    for (&(label, degrees, _), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, ALL_FAIL, "{label}, {degrees} degrees");
    }
}

#[test]
fn a_stationary_pattern_at_or_under_40_percent_passes_wherever_it_lies_against_the_tiles() {
    // Unaligned: 1,556 x 533 = 829,348 pixels, 39.996%, from column and row 110. Aligned:
    // 1,440 x 576 = 829,440, exactly 40%, from column 144 and row 112.
    let cases: Vec<_> = ANGLES
        .into_iter()
        .flat_map(|degrees| {
            [
                ("unaligned", degrees, rect(110, 110, 1_556, 533)),
                ("aligned", degrees, rect(144, 112, 1_440, 576)),
            ]
        })
        .collect();
    let results = on_four_threads(&cases, |&(_, degrees, shape)| still(degrees, shape));
    for (&(label, degrees, _), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, ALL_PASS, "{label}, {degrees} degrees");
    }
}

#[test]
fn a_changing_pattern_over_a_quarter_fails_at_every_row_its_last_tile_row_can_end_on() {
    // Upright stripes are found along rows, and a row agrees with the row below it, so the
    // bottom edge is where a tile row holds the pattern's last rows. The 888 x 584 pixels from
    // column 106 move down one row at a time across a whole tile, 25.009% of the frame each.
    let tops: Vec<u32> = (106..122).collect();
    let results = on_four_threads(&tops, |&top| reversing(0, rect(106, top, 888, 584)));
    for (top, verdicts) in tops.into_iter().zip(results) {
        assert_eq!(verdicts, ALL_FAIL, "from row {top}");
    }
}

/// The verdicts and warnings on stripes turned by `degrees` over `shape`, drifting by one period
/// a second, 20 pixels or 20,480 of the generator's units, in the direction `sign`, for 45
/// frames.
fn drifting(degrees: u32, shape: Shape, sign: i64) -> Found {
    let motion = Motion::Drift {
        num: sign * 2 * 1_024,
        den: 3,
    };
    moving(degrees, shape, 45, motion)
}

#[test]
fn a_drifting_pattern_whose_end_tiles_hold_two_lines_of_a_stripe_flows() {
    // The end tiles of a drift see flips on one side only, as those of a reversal or an
    // oscillation do, and the pattern must keep flowing in both directions. 1,604 x 852 from
    // column and row 110 is 65.9% of the frame, over both limits, and its first and last tile
    // column and row hold 2 lines of it.
    let flowing = Found {
        verdicts: ALL_PASS,
        warnings: core::array::from_fn(|_| vec![FlowingPattern]),
    };
    let cases: Vec<_> = ANGLES
        .into_iter()
        .flat_map(|degrees| [1, -1].into_iter().map(move |sign| (degrees, sign)))
        .collect();
    let results = on_four_threads(&cases, |&(degrees, sign)| {
        drifting(degrees, rect(110, 110, 1_604, 852), sign)
    });
    for (&(degrees, sign), found) in cases.iter().zip(results) {
        assert_eq!(found, flowing, "{degrees} degrees, direction {sign}");
    }
}
