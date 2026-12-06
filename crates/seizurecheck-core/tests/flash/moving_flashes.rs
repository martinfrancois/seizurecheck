//! A flash on an object that moves across the frame.
//!
//! seizurecheck counts the transitions of each pixel where it is on the
//! screen and follows no object. A patch that flashes while it moves fast
//! enough lights each pixel for a few frames only, so no pixel sees more
//! transitions than the limit, and the video passes, although a third of the
//! frame flashes more than three times within a second. The report names
//! this as not checked, see
//! `docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md`.

use seizurecheck_testgen::{Layer, Mask, Rational, VideoDefinition};

use crate::support::{BLACK, BroadcastVerdicts, Fail, Pass, WHITE, broadcast_verdicts};

const WIDTH: u32 = 1000;
const HEIGHT: u32 = 4;
/// 300 of 1,000 columns, 30% of the frame, over the quarter of the three
/// broadcast rule sets.
const PATCH_WIDTH: u32 = 300;
/// 23 frames at 30 frames per second, 0.77 s.
const FRAMES: u32 = 23;

/// White on the frames whose number divided by two is even, black on the
/// others: a change every second frame, 11 changes in 23 frames.
fn patch_colour(frame: u32) -> [u16; 3] {
    if (frame / 2).is_multiple_of(2) {
        WHITE
    } else {
        BLACK
    }
}

/// The patch of [`PATCH_WIDTH`] columns that flashes as [`patch_colour`]
/// says on a black background, with its left edge `step` columns further
/// right on each frame.
fn moving_patch(step: u32) -> VideoDefinition {
    let layers = (0..FRAMES)
        .map(|frame| {
            let left = frame * step;
            let cells = (0..HEIGHT)
                .flat_map(|_| 0..WIDTH)
                .map(|column| column >= left && column < left + PATCH_WIDTH)
                .collect();
            let mut colours = vec![None; usize::try_from(frame).expect("a few frames")];
            colours.push(Some(patch_colour(frame)));
            Layer {
                mask: Mask::new(WIDTH, HEIGHT, cells).expect("one value per pixel"),
                colours,
            }
        })
        .collect();
    VideoDefinition {
        width: WIDTH,
        height: HEIGHT,
        bit_depth: 8,
        colour_encoding: seizurecheck_testgen::ColourEncoding::Srgb,
        frame_rate: Rational {
            numerator: 30,
            denominator: 1,
        },
        lead_in: 0,
        background: BLACK,
        layers,
    }
}

#[test]
fn the_patch_fails_where_it_stands_still() {
    const ALL_FAIL: BroadcastVerdicts = [Fail; 3];
    assert_eq!(broadcast_verdicts(&moving_patch(0)), ALL_FAIL);
}

#[test]
fn the_patch_passes_when_it_moves_its_width_in_ten_frames() {
    // 30 columns a frame: a pixel lies under the patch for 10 frames and
    // sees at most 6 transitions there, the arrival, four changes and the
    // departure. The patch covers 30% of the frame on every frame.
    const ALL_PASS: BroadcastVerdicts = [Pass; 3];
    assert_eq!(broadcast_verdicts(&moving_patch(30)), ALL_PASS);
}
