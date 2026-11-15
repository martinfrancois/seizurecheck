//! Content that flashes and that a test for motion could take for motion.
//!
//! psecheck counts the transitions of every pixel, so an edge that moves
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

use psecheck_core::analysis::{Analysis, Limit};
use psecheck_core::rule_set::{FlashKind, RULE_SETS};
use psecheck_testgen::VideoDefinition;

use crate::fine_patterns::{HEIGHT, WIDTH, analysis_of_frames, analysis_of_frames_sized, noise};
use crate::support::{BLACK, WHITE, analyse, layered, mask, toggling};

/// One answer for each rule set psecheck has, the NHK/JBA guideline among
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
/// frames, of which `white` says for a frame, a column and a row whether
/// the pixel is white.
fn small_frames_fail(frames: u64, white: impl Fn(u64, u64, u64) -> bool) -> OfEveryRuleSet {
    let width = u64::from(SMALL_WIDTH);
    let analysis = analysis_of_frames_sized(
        SMALL_WIDTH,
        SMALL_HEIGHT,
        frames,
        |frame, index| white(frame, index % width, index / width),
        &RULE_SETS,
    );
    fails_for_luminance_flashes(&analysis)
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
