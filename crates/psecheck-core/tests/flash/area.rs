//! The area limit of ITU-R BT.1702-3, Ofcom and ISO 9241-391: the flash area
//! must be more than a quarter of the frame. `windows.rs` has the area limits
//! of WCAG 2.3.1 and the Trace Center 2024 proposal.

use psecheck_testgen::{ColourEncoding, Layer, Mask, PAL, Rational, VideoDefinition};

use crate::support::{
    BLACK, BroadcastVerdicts, CONTENTS, Fail, Pass, Video, WHITE, broadcast_verdicts, toggling,
};

const ALL_PASS: BroadcastVerdicts = [Pass; 3];
const ALL_FAIL: BroadcastVerdicts = [Fail; 3];

/// Seven transitions within a quarter of a second on the first `area_pixels`
/// pixels of a frame.
fn flashing_area(width: u32, height: u32, area_pixels: usize) -> BroadcastVerdicts {
    let video = Video {
        width,
        height,
        bit_depth: 8,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate: (30, 1),
        background: BLACK,
        area_pixels,
        colours: toggling(BLACK, WHITE, &[2, 3, 4, 5, 6, 7, 8], 12),
    };
    broadcast_verdicts(&video.definition())
}

#[test]
fn exactly_a_quarter_of_the_frame_passes() {
    assert_eq!(flashing_area(8, 8, 16), ALL_PASS);
}

#[test]
fn one_pixel_more_than_a_quarter_of_the_frame_fails() {
    assert_eq!(flashing_area(8, 8, 17), ALL_FAIL);
}

// The flash area is a count of the pixels that each exceed the count limit
// at one frame, so the frame rate can't move its limit, and the content
// changes only which changes are transitions. The tests at 30 frames per
// second decide it; this one checks it at 25 on every kind of content.

#[test]
fn a_quarter_of_the_frame_passes_and_one_pixel_more_fails_at_25_frames_per_second() {
    for content in CONTENTS {
        let flashing = |area_pixels| {
            let colours = toggling(content.black, content.bright, &[2, 3, 4, 5, 6, 7, 8], 12);
            let video = Video {
                width: 8,
                height: 8,
                area_pixels,
                ..Video::of(content, PAL.pair(), colours)
            };
            broadcast_verdicts(&video.definition())
        };
        assert_eq!(flashing(16), ALL_PASS, "{content:?}");
        assert_eq!(flashing(17), ALL_FAIL, "{content:?}");
    }
}

#[test]
fn a_frame_without_an_exact_quarter_is_measured_in_whole_pixels() {
    // A quarter of 30 pixels is 7.5.
    assert_eq!(flashing_area(6, 5, 7), ALL_PASS);
    assert_eq!(flashing_area(6, 5, 8), ALL_FAIL);
}

#[test]
fn a_quarter_of_a_1920_by_1080_frame_is_518_400_pixels() {
    assert_eq!(flashing_area(1920, 1080, 518_400), ALL_PASS);
    assert_eq!(flashing_area(1920, 1080, 518_401), ALL_FAIL);
}

/// Eight by eight pixels with two areas that each show their own colours.
/// Area one is the first `first_pixels` pixels in row order, area two the
/// `second_pixels` after them.
fn two_areas(
    first_pixels: usize,
    first_colours: Vec<[u16; 3]>,
    second_pixels: usize,
    second_colours: Vec<[u16; 3]>,
) -> VideoDefinition {
    let mask = |from: usize, count: usize| {
        let covered = (0..64)
            .map(|pixel| (from..from + count).contains(&pixel))
            .collect();
        Mask::new(8, 8, covered).expect("one value per pixel")
    };
    VideoDefinition {
        width: 8,
        height: 8,
        bit_depth: 8,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate: Rational {
            numerator: 30,
            denominator: 1,
        },
        lead_in: 0,
        background: BLACK,
        layers: vec![
            Layer {
                mask: mask(0, first_pixels),
                colours: first_colours.into_iter().map(Some).collect(),
            },
            Layer {
                mask: mask(first_pixels, second_pixels),
                colours: second_colours.into_iter().map(Some).collect(),
            },
        ],
    }
}

#[test]
fn two_areas_that_flash_out_of_step_add_up() {
    // 10 and 10 of 64 pixels. Neither area is over a quarter. Each pixel sees
    // seven transitions, the two areas at different frames.
    let even = toggling(BLACK, WHITE, &[2, 4, 6, 8, 10, 12, 14], 20);
    let odd = toggling(BLACK, WHITE, &[3, 5, 7, 9, 11, 13, 15], 20);
    assert_eq!(broadcast_verdicts(&two_areas(10, even, 10, odd)), ALL_FAIL);
}

#[test]
fn two_areas_under_a_quarter_together_pass() {
    let even = toggling(BLACK, WHITE, &[2, 4, 6, 8, 10, 12, 14], 20);
    let odd = toggling(BLACK, WHITE, &[3, 5, 7, 9, 11, 13, 15], 20);
    assert_eq!(broadcast_verdicts(&two_areas(8, even, 8, odd)), ALL_PASS);
}

#[test]
fn transitions_of_different_pixels_do_not_add_up_to_a_count() {
    // The frame as a whole changes eight times in half a second, but no
    // pixel sees more than four transitions.
    let first = toggling(BLACK, WHITE, &[2, 4, 6, 8], 20);
    let second = toggling(BLACK, WHITE, &[9, 11, 13, 15], 20);
    assert_eq!(
        broadcast_verdicts(&two_areas(32, first, 32, second)),
        ALL_PASS
    );
}

#[test]
fn a_flashing_area_next_to_a_slower_one_counts_alone() {
    // 17 pixels flash seven times, 40 more only four times.
    let fast = toggling(BLACK, WHITE, &[2, 4, 6, 8, 10, 12, 14], 20);
    let slow = toggling(BLACK, WHITE, &[2, 4, 6, 8], 20);
    assert_eq!(
        broadcast_verdicts(&two_areas(17, fast.clone(), 40, slow.clone())),
        ALL_FAIL
    );
    assert_eq!(broadcast_verdicts(&two_areas(16, fast, 40, slow)), ALL_PASS);
}
