//! Content that flashes and that a test for motion could take for motion.
//!
//! psecheck counts the transitions of every pixel, so an edge that moves
//! across a pixel counts like a flash. A reading that takes motion out of
//! the count has to keep the videos of this module failing. A candidate
//! that compared the rising with the falling transitions of a box of 128
//! pixels passed all of them, which is why it was not adopted, see
//! `docs/adr/0140-motion-stays-in-the-flash-count.md`.

use psecheck_core::analysis::{Analysis, Limit};
use psecheck_core::rule_set::{FlashKind, RULE_SETS};
use psecheck_testgen::VideoDefinition;

use crate::fine_patterns::{HEIGHT, WIDTH, analysis_of_frames, noise};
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
