//! Content that flashes and that a test for motion could take for motion.
//!
//! seizurecheck counts the transitions of every pixel, so an edge that moves
//! across a pixel counts like a flash. A reading that takes motion out of
//! the count has to keep the videos of this module failing. A candidate
//! that compared the rising with the falling transitions of a box of 128
//! pixels passed all of them, which is why it was not adopted, see
//! `docs/adr/0140-motion-stays-in-the-flash-count.md`.
//!
//! A second candidate asked whether a shift of the frame before explains a
//! change. The videos on frames of 480 by 270 are the ones that such a test
//! takes for motion unless it also asks whether an earlier picture comes
//! back, see
//! `docs/adr/0156-a-shift-test-with-a-return-test-is-not-adopted-either.md`.
//!
//! A third candidate asked whether one shift of the whole picture explains
//! a change. With that test alone it passed every video of this module
//! under some rule set. The five videos from
//! `bars_lit_in_turn_whose_brightness_rises_from_bar_to_bar_fail_every_rule_set`
//! on are the ones it brought, each for one way in which a shift explains
//! a flash, see
//! `docs/adr/0178-one-shift-for-the-whole-picture-is-not-adopted-either.md`.

use seizurecheck_core::analysis::{Analysis, Limit};
use seizurecheck_core::rule_set::{FlashKind, RULE_SETS};
use seizurecheck_testgen::VideoDefinition;

use crate::fine_patterns::{
    HEIGHT, WIDTH, analysis_of_frames, analysis_of_grey_frames_sized, grey_of, noise,
};
use crate::support::{BLACK, WHITE, analyse, layered, mask, toggling};

/// One answer for each rule set seizurecheck has, the NHK/JBA guideline among
/// them.
type OfEveryRuleSet = [bool; RULE_SETS.len()];

const ALL_FAIL: OfEveryRuleSet = [true; RULE_SETS.len()];

/// Whether each rule set fails `analysis` for luminance flashes. The verdict
/// would not do: a failure of the pattern check or for scene changes fails a
/// video too, and neither says that the flash check still sees the flashing.
/// The limits of the flash check are named one by one, so that a limit some
/// other check gains later does not count here.
fn fails_for_luminance_flashes(analysis: &Analysis) -> OfEveryRuleSet {
    assert_eq!(analysis.results.len(), RULE_SETS.len());
    core::array::from_fn(|rule_set| {
        analysis.results[rule_set]
            .failures
            .iter()
            .any(|failure| failure.kind == FlashKind::Luminance && is_flash_limit(failure.limit))
    })
}

fn is_flash_limit(limit: Limit) -> bool {
    matches!(
        limit,
        Limit::Flashes
            | Limit::RelaxedFlashes
            | Limit::RelaxedStrength
            | Limit::RelaxedDuration { .. }
    )
}

/// Two seconds at 30 frames per second.
const FRAMES: usize = 60;

/// Squares of `side` pixels on a black background, in two groups that are
/// lit in turn: the squares of even columns and rows start white, those of
/// odd columns and rows start black, and both change every two frames, so
/// each square flashes 7.5 times a second. The other half of the frame
/// stays black.
fn lights_lit_in_turn(side: u32) -> VideoDefinition {
    let group = |odd: bool| {
        mask(WIDTH, HEIGHT, move |column, row| {
            (column / side).is_multiple_of(2) != odd && (row / side).is_multiple_of(2) != odd
        })
    };
    let changes: Vec<usize> = (2..FRAMES).step_by(2).collect();
    layered(
        (30, 1),
        vec![
            (group(false), toggling(WHITE, BLACK, &changes, FRAMES)),
            (group(true), toggling(BLACK, WHITE, &changes, FRAMES)),
        ],
    )
}

#[test]
fn lights_in_two_groups_that_are_lit_in_turn_fail_every_rule_set() {
    // At each change a quarter of the frame goes dark and another quarter
    // lights up. In every box of 128 pixels as many pixels rise as fall and
    // half of them change, which is also what a pan across a texture
    // gives in one pair of frames. Each lit pixel still flashes 7.5 times a
    // second, and half the frame does.
    for side in [16, 32, 64] {
        let analysis = analyse(&lights_lit_in_turn(side), &RULE_SETS);
        assert_eq!(
            fails_for_luminance_flashes(&analysis),
            ALL_FAIL,
            "squares of {side} pixels"
        );
    }
}

/// Whether the pixel `index` of frame `frame` is white in new noise of
/// square blocks of `side` pixels: every block gets a new value at every
/// frame.
fn block_noise(side: u64, frame: u64, index: u64) -> bool {
    let (column, row) = (index % u64::from(WIDTH), index / u64::from(WIDTH));
    noise(frame, (row / side) * u64::from(WIDTH) + column / side)
}

#[test]
fn new_noise_in_blocks_of_4_and_8_pixels_fails_every_rule_set() {
    // Blocks of 4 pixels are not smaller than 0.1 degree, so WCAG's
    // exception for fine balanced patterns does not cover them. From each of
    // the 40 frames to the next about half of the blocks change, as many up
    // as down.
    for side in [4, 8] {
        let analysis = analysis_of_frames(
            40,
            |frame, index| block_noise(side, frame, index),
            &RULE_SETS,
        );
        assert_eq!(
            fails_for_luminance_flashes(&analysis),
            ALL_FAIL,
            "blocks of {side} pixels"
        );
    }
}

/// The Trace proposal passes and the five others fail, in the order of
/// `RULE_SETS`. The proposal admits a transition only where a quarter of a
/// window changes the same way within 20 ms
/// (`docs/adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md`).
const ALL_BUT_THE_TRACE_PROPOSAL: OfEveryRuleSet = [true, true, true, true, false, true];

/// A quarter of 1920 by 1080 in each direction, 480 by 270. The windows and the limits
/// follow the frame, so a square of 4 pixels here covers the share of the
/// frame that a square of 16 pixels covers at 1920 by 1080, and an analysis
/// takes a sixteenth of the time.
const SMALL_WIDTH: u32 = WIDTH / 4;
const SMALL_HEIGHT: u32 = HEIGHT / 4;

/// Whether each rule set fails for luminance flashes on `frames` small
/// frames of grey pixels, of which `code` gives for a frame, a column and a
/// row the value from 0 for black to 255 for white.
fn small_grey_frames_fail(frames: u64, code: impl Fn(u64, u64, u64) -> u16) -> OfEveryRuleSet {
    let width = u64::from(SMALL_WIDTH);
    let analysis = analysis_of_grey_frames_sized(
        SMALL_WIDTH,
        SMALL_HEIGHT,
        frames,
        |frame, index| code(frame, index % width, index / width),
        &RULE_SETS,
    );
    fails_for_luminance_flashes(&analysis)
}

/// Whether each rule set fails for luminance flashes on `frames` small
/// frames, of which `white` says for a frame, a column and a row whether
/// the pixel is white.
fn small_frames_fail(frames: u64, white: impl Fn(u64, u64, u64) -> bool) -> OfEveryRuleSet {
    small_grey_frames_fail(frames, |frame, column, row| {
        grey_of(white(frame, column, row))
    })
}

/// Whether the pixel is in the lit group of squares of `side` pixels when
/// group `lit` of `groups` is lit: a square belongs to group `lit` when its
/// column and its row, counted in squares, both leave the remainder `lit`
/// on division by `groups`. The rest of the frame stays black.
pub fn in_lit_group(column: u64, row: u64, side: u64, groups: u64, lit: u64) -> bool {
    (column / side) % groups == lit && (row / side) % groups == lit
}

#[test]
fn small_lights_that_are_lit_in_turn_fail_every_rule_set() {
    // A shift by one square, down and to the right, turns each picture into
    // the next, and a search of a few pixels finds it. The picture of two
    // changes earlier is back in place. Squares of 1 and 2 pixels here are
    // squares of 4 and 8 pixels at 1920 by 1080.
    for side in [1, 2] {
        assert_eq!(
            small_frames_fail(60, |frame, column, row| {
                in_lit_group(column, row, side, 2, (frame / 2) % 2)
            }),
            ALL_FAIL,
            "squares of {side} pixels"
        );
    }
}

#[test]
fn lights_in_three_groups_that_are_lit_in_turn_fail_all_but_the_trace_proposal() {
    // The lit group changes every two frames, so no picture is the one of
    // two changes earlier, and each lit pixel flashes 5 times a second. A
    // third of the frame flashes. At each change a ninth of the frame rises,
    // which is less than the quarter the Trace proposal asks for.
    for side in [4, 8] {
        assert_eq!(
            small_frames_fail(60, |frame, column, row| {
                in_lit_group(column, row, side, 3, (frame / 2) % 3)
            }),
            ALL_BUT_THE_TRACE_PROPOSAL,
            "squares of {side} pixels"
        );
    }
}

/// Which of two groups is lit at `frame` when the groups change after 12
/// frames and then five times after 3 frames each. That repeats every
/// 0.9 s, with a pause of 0.4 s.
fn lit_group_with_a_pause(frame: u64) -> u64 {
    let within = frame % 27;
    let changes = if within < 12 {
        0
    } else {
        (within - 12) / 3 + 1
    };
    changes % 2
}

#[test]
fn lights_that_are_lit_in_turn_with_a_pause_fail_every_rule_set() {
    // A shift explains each change. The pause of 0.4 s is for a test that
    // looks back a fixed time for the picture to come back.
    assert_eq!(
        small_frames_fail(90, |frame, column, row| {
            in_lit_group(column, row, 4, 2, lit_group_with_a_pause(frame))
        }),
        ALL_FAIL
    );
}

#[test]
fn lights_that_are_lit_in_turn_while_they_drift_fail() {
    // The squares move 1 pixel up and to the left at every change, so no
    // earlier picture comes back exactly. Of each pair of squares 15 of 64
    // pixels rise at a change with squares of 4 pixels, and 63 of 256 with
    // squares of 8. The Trace proposal's window is 104 pixels wide here. It
    // holds 13 pairs of the small squares a side, so less than a quarter of
    // it rises and the proposal passes. It holds 6.5 pairs of the large
    // ones, so some window holds 49 squares, 28.5% of it rises, and the
    // proposal fails.
    let drifting = |side: u64| {
        small_frames_fail(60, move |frame, column, row| {
            let change = frame / 2;
            in_lit_group(column + change, row + change, side, 2, change % 2)
        })
    };
    assert_eq!(drifting(4), ALL_BUT_THE_TRACE_PROPOSAL);
    assert_eq!(drifting(8), ALL_FAIL);
}

#[test]
fn a_texture_that_jumps_to_the_side_and_back_fails_every_rule_set() {
    // Random blocks of 4 pixels that jump 4 pixels to the side at every
    // frame and back at the next. A shift of 4 pixels turns each frame into
    // the next.
    assert_eq!(
        small_frames_fail(60, |frame, column, row| {
            noise(
                0,
                (row / 4) * u64::from(SMALL_WIDTH) + (column + 4 * (frame % 2)) / 4,
            )
        }),
        ALL_FAIL
    );
}

/// Whether the pixel is white in random blocks of 4 pixels that lie `moved`
/// pixels to the left of where they start.
fn moved_blocks(column: u64, row: u64, moved: u64) -> bool {
    // A row of blocks takes its numbers from a range wider than any frame
    // and any move here, so no two rows share a block.
    noise(0, (row / 4) * 65_536 + (column + moved) / 4)
}

/// The values of a run of bars side by side. Under the sRGB curve with
/// white at 200 cd/m2 the first has 34.9 cd/m2 and the last 164.6 cd/m2, and
/// each is 10.8 to 12.5 cd/m2 brighter than the one before. That is less
/// than the 20 cd/m2 that ITU-R BT.1702-3 Annex 1, Guideline 1 and Ofcom
/// Annex 1, paragraph 3 ask of a transition.
const RISING_BARS: [u16; 12] = [116, 133, 148, 161, 172, 183, 193, 202, 210, 218, 226, 234];

#[test]
fn bars_lit_in_turn_whose_brightness_rises_from_bar_to_bar_fail_every_rule_set() {
    // Bars of 8 pixels in three groups, of which one is lit. A lit bar has
    // the value of its place in the run of `RISING_BARS`, so a shift by one
    // bar turns each picture into the next to within a step of the run,
    // but for the bar at which the run starts again, and no bar looks like
    // the bar a period away. A test for a picture that repeats along the
    // shift finds no repeat. Every pixel still goes from black to 34.9
    // cd/m2 or more and back, 10 times a second with a change at every
    // frame and 5 times with a change at every second frame.
    for frames_per_change in [1, 2] {
        assert_eq!(
            small_grey_frames_fail(60, |frame, column, _| {
                let bar = usize::try_from(column / 8).expect("a small frame");
                if bar % 3 == usize::try_from(frame / frames_per_change).expect("60 frames") % 3 {
                    RISING_BARS[bar % RISING_BARS.len()]
                } else {
                    BLACK[0]
                }
            }),
            ALL_FAIL,
            "a change every {frames_per_change} frames"
        );
    }
}

#[test]
fn lights_between_rows_of_a_texture_that_moves_as_they_change_fail_every_rule_set() {
    // Rows of 4 pixels. Every fourth row holds bars of 8 pixels in two
    // groups that are lit in turn, with a change every three frames, so its
    // pixels flash 5 times a second. The three rows between hold random
    // blocks that move 8 pixels at each change, which is the shift that
    // turns the lights of one state into the next. In every box most
    // transitions come from the texture that does move.
    assert_eq!(
        small_frames_fail(60, |frame, column, row| {
            let change = frame / 3;
            if (row / 4).is_multiple_of(4) {
                (column / 8) % 2 == change % 2
            } else {
                moved_blocks(column, row, 8 * change)
            }
        }),
        ALL_FAIL
    );
}

#[test]
fn lights_lit_in_turn_beside_a_pan_fail_every_rule_set() {
    // The left 168 of the 480 columns hold squares of 8 pixels in two
    // groups that are lit in turn at every frame. The rest holds random
    // blocks that pan 8 pixels a frame, so most of the picture does make
    // one shift, and a search for the shift of the whole picture finds it.
    assert_eq!(
        small_frames_fail(60, |frame, column, row| {
            if column < 168 {
                in_lit_group(column, row, 8, 2, frame % 2)
            } else {
                moved_blocks(column, row, 8 * frame)
            }
        }),
        ALL_FAIL
    );
}

#[test]
fn stripes_of_lights_that_go_on_and_off_together_fail_every_rule_set() {
    // Stripes of 12 pixels with 12 pixels of black between them, all lit or
    // all dark, with a change every three frames: half the frame flashes 5
    // times a second. A shift by 12 pixels brings black over every stripe
    // that goes out, which explains each falling transition to a test that
    // asks only the pixels that change.
    assert_eq!(
        small_frames_fail(60, |frame, column, _| {
            column % 24 < 12 && (frame / 3) % 2 == 1
        }),
        ALL_FAIL
    );
}

/// The dark state of a stripe in
/// `stripes_that_flash_between_a_texture_that_pans_fail_every_rule_set`:
/// 18.2 cd/m2 under the sRGB curve with white at 200 cd/m2, which is less
/// than 20 cd/m2 from black. With a dark state of 20.4 cd/m2 the third
/// candidate's shift test alone kept that video failing under every rule
/// set. With 18.2 cd/m2 it passed it under ITU-R, Ofcom, ISO and NHK/JBA.
const DARK_STRIPE: u16 = 85;

#[test]
fn stripes_that_flash_between_a_texture_that_pans_fail_every_rule_set() {
    // Of every 8 columns 3 are a flat stripe that changes between white and
    // `DARK_STRIPE` every four frames, 3.75 flashes a second. The 5 columns
    // between hold random blocks that pan 4 pixels a frame. The dark state
    // is less than 20 cd/m2 from black, so a black block that the pan
    // brings to a stripe as it goes dark explains that transition, and a
    // white one explains a stripe that lights up.
    assert_eq!(
        small_grey_frames_fail(60, |frame, column, row| {
            if column % 8 < 3 {
                if (frame / 4).is_multiple_of(2) {
                    WHITE[0]
                } else {
                    DARK_STRIPE
                }
            } else {
                grey_of(moved_blocks(column, row, 4 * frame))
            }
        }),
        ALL_FAIL
    );
}
