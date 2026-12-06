//! The test definition the decoder fixtures are rendered from.
//!
//! `examples/fixture_sources.rs` renders it to raw files that FFmpeg encodes, and the tests
//! render it again to know every sample a lossless fixture must decode to. The three numbers of
//! a pixel are R', G' and B' for an R'G'B' fixture and Y', Cb and Cr for a Y'CbCr fixture, so the
//! same definition serves both.

use seizurecheck_testgen::{
    ColourEncoding, Frame, Layer, Mask, Rational, Samples, VideoDefinition,
};

/// The width most fixtures have. Even, so 4:2:0 and 4:2:2 chroma need no rounding.
pub const WIDTH: u32 = 16;
/// The height most fixtures have.
pub const HEIGHT: u32 = 8;
/// An odd size, for the chroma planes that round up.
pub const ODD_WIDTH: u32 = 15;
/// The height that goes with [`ODD_WIDTH`].
pub const ODD_HEIGHT: u32 = 7;
/// The frames per second the fixtures are encoded at unless a test needs another rate.
pub const FRAME_RATE: u32 = 25;

/// Scales an 8-bit colour to `bit_depth` so that 255 becomes the highest code value.
fn scaled(colour: [u8; 3], bit_depth: u8) -> [u16; 3] {
    let highest = (1_u32 << bit_depth) - 1;
    colour.map(|value| u16::try_from(u32::from(value) * highest / 255).expect("at most 16 bits"))
}

fn mask(width: u32, height: u32, covers: impl Fn(u32, u32) -> bool) -> Mask {
    let covered = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| covers(x, y))
        .collect();
    Mask::new(width, height, covered).expect("one value per pixel")
}

/// A picture with no symmetry: a swapped plane, a shifted row or a mirrored column changes it.
///
/// The background fills the frame. Layer 0 covers the left half, layer 1 a block that straddles
/// the middle and is missing from the second frame, and layer 2 the two by two pixels of the
/// bottom right corner. Every colour differs in all three components and from frame to frame.
pub fn definition(width: u32, height: u32, bit_depth: u8) -> VideoDefinition {
    let colour = |r, g, b| Some(scaled([r, g, b], bit_depth));
    VideoDefinition {
        width,
        height,
        bit_depth,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate: Rational {
            numerator: FRAME_RATE,
            denominator: 1,
        },
        lead_in: 0,
        background: scaled([40, 110, 180], bit_depth),
        layers: vec![
            Layer {
                mask: mask(width, height, |x, _| x < width / 2),
                colours: vec![
                    colour(200, 60, 90),
                    colour(30, 220, 140),
                    colour(120, 130, 250),
                ],
            },
            Layer {
                mask: mask(width, height, |x, y| {
                    (width / 4..width * 3 / 4).contains(&x)
                        && (height / 4..height * 3 / 4).contains(&y)
                }),
                colours: vec![colour(250, 240, 20), None, colour(16, 128, 235)],
            },
            Layer {
                mask: mask(width, height, |x, y| x + 2 >= width && y + 2 >= height),
                colours: vec![colour(0, 255, 128), colour(255, 0, 64), colour(77, 77, 77)],
            },
        ],
    }
}

/// Whether the alpha fixtures make a pixel fully transparent. Blocks of two by two pixels share
/// the answer, so the alpha of a subsampled chroma sample is all or nothing too.
pub fn transparent(x: u32, y: u32, frame: usize) -> bool {
    (x / 2 + y / 2 + u32::try_from(frame).expect("a few frames")).is_multiple_of(4)
}

/// The samples of a rendered frame as 16-bit values, three per pixel.
pub fn samples(frame: &Frame) -> Vec<u16> {
    match &frame.samples {
        Samples::Eight(samples) => samples.iter().copied().map(u16::from).collect(),
        Samples::Sixteen(samples) => samples.clone(),
    }
}
