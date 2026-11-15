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
//! The changing patterns start 6 lines before a tile edge, and only their upright and level
//! stripes are tested unaligned. A tile at the start or the end of the scan lines that holds
//! only the few pixels nearest one end of their stripes sees no deep flip on a reversal and is
//! sorted as flowing, which counts toward no limit. That is a defect of the motion stage, not of
//! the tile tests:
//! [issue 92](https://github.com/martinfrancois/psecheck/issues/92).

use psecheck_testgen::pattern::{Motion, Pattern, PatternLayer, Shape};

use crate::support::{ALL_FAIL, ALL_PASS, Layered, Verdicts, layer, rect, upright_stripes};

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

/// The verdicts on the same stripes reversing in contrast every 8 frames, for 20 frames.
fn reversing(degrees: u32, shape: Shape) -> Verdicts {
    Layered::hd(
        20,
        on_grey(turned(degrees), shape, Some(Motion::Reverse { every: 8 })),
    )
    .found()
    .verdicts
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
fn a_changing_pattern_over_a_quarter_fails_wherever_it_lies_against_the_tiles() {
    // Unaligned: 888 x 584 = 518,592 pixels, 25.009%, from column and row 106, for upright
    // stripes, and the same turned for level ones, so that the far side across the stripes ends
    // 2 lines after a tile edge. Aligned: 624 x 832 = 519,168, 25.037%, from column and row 112.
    assert_eq!(
        reversing(0, rect(106, 106, 888, 584)),
        ALL_FAIL,
        "unaligned, upright"
    );
    assert_eq!(
        reversing(90, rect(106, 106, 584, 888)),
        ALL_FAIL,
        "unaligned, level"
    );
    for degrees in ANGLES {
        assert_eq!(
            reversing(degrees, rect(112, 112, 624, 832)),
            ALL_FAIL,
            "aligned, {degrees} degrees"
        );
    }
}

#[test]
fn a_changing_pattern_at_or_under_a_quarter_passes_wherever_it_lies_against_the_tiles() {
    // Unaligned: 681 x 761 = 518,241 pixels, 24.992%, from column and row 106, and the same
    // turned. Aligned: 1,200 x 432 = 518,400, exactly 25%, from column 144 and row 112.
    for degrees in ANGLES {
        assert_eq!(
            reversing(degrees, rect(106, 106, 681, 761)),
            ALL_PASS,
            "unaligned, {degrees} degrees"
        );
        assert_eq!(
            reversing(degrees, rect(106, 106, 761, 681)),
            ALL_PASS,
            "unaligned and turned, {degrees} degrees"
        );
        assert_eq!(
            reversing(degrees, rect(144, 112, 1_200, 432)),
            ALL_PASS,
            "aligned, {degrees} degrees"
        );
    }
}

#[test]
fn a_stationary_pattern_over_40_percent_fails_wherever_it_lies_against_the_tiles() {
    // Unaligned: 1,428 x 581 = 829,668 pixels, 40.011%, from column 110 and row 126. Aligned:
    // 1,104 x 752 = 830,208, 40.037%, from column and row 112. ISO 9241-391 counts a stationary
    // pattern from 9 pairs, and these have more.
    for degrees in ANGLES {
        assert_eq!(
            still(degrees, rect(110, 126, 1_428, 581)),
            ALL_FAIL,
            "unaligned, {degrees} degrees"
        );
        assert_eq!(
            still(degrees, rect(112, 112, 1_104, 752)),
            ALL_FAIL,
            "aligned, {degrees} degrees"
        );
    }
}

#[test]
fn a_stationary_pattern_at_or_under_40_percent_passes_wherever_it_lies_against_the_tiles() {
    // Unaligned: 1,556 x 533 = 829,348 pixels, 39.996%, from column and row 110. Aligned:
    // 1,440 x 576 = 829,440, exactly 40%, from column 144 and row 112.
    for degrees in ANGLES {
        assert_eq!(
            still(degrees, rect(110, 110, 1_556, 533)),
            ALL_PASS,
            "unaligned, {degrees} degrees"
        );
        assert_eq!(
            still(degrees, rect(144, 112, 1_440, 576)),
            ALL_PASS,
            "aligned, {degrees} degrees"
        );
    }
}

#[test]
fn a_changing_pattern_over_a_quarter_fails_at_every_row_its_last_tile_row_can_end_on() {
    // Upright stripes are found along rows, and a row agrees with the row below it, so the
    // bottom edge is where a tile row holds the pattern's last rows. The 888 x 584 pixels from
    // column 106 move down one row at a time across a whole tile, 25.009% of the frame each.
    for top in 106..122 {
        assert_eq!(
            reversing(0, rect(106, top, 888, 584)),
            ALL_FAIL,
            "from row {top}"
        );
    }
}
