//! The renderer on small hand-made definitions, where every pixel can be written out.

use seizurecheck_testgen::{
    ColourEncoding, DefinitionError, Frame, Layer, Mask, Rational, Samples, VideoDefinition,
};

const A: [u16; 3] = [1000, 10, 20];
const B: [u16; 3] = [30, 1023, 40];
const C: [u16; 3] = [50, 60, 0];
const BG: [u16; 3] = [64, 64, 64];

/// Three by two pixels at 10 bit and 30,000/1,001 frames per second, two lead-in frames.
///
/// Layer 0 covers pixels 0, 1 and 4 and shows A, nothing, then B. Layer 1 covers pixels 1 and 2,
/// is drawn over layer 0, and shows C for one frame only.
fn definition() -> VideoDefinition {
    VideoDefinition {
        width: 3,
        height: 2,
        bit_depth: 10,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate: Rational {
            numerator: 30_000,
            denominator: 1_001,
        },
        lead_in: 2,
        background: BG,
        layers: vec![
            Layer {
                mask: Mask::new(3, 2, vec![true, true, false, false, true, false])
                    .expect("six pixels"),
                colours: vec![Some(A), None, Some(B)],
            },
            Layer {
                mask: Mask::new(3, 2, vec![false, true, true, false, false, false])
                    .expect("six pixels"),
                colours: vec![Some(C)],
            },
        ],
    }
}

fn pixels(frame: &Frame) -> Vec<[u16; 3]> {
    let Samples::Sixteen(samples) = &frame.samples else {
        panic!("10-bit frames hold 16-bit samples");
    };
    let (pixels, rest) = samples.as_chunks::<3>();
    assert!(rest.is_empty(), "three samples per pixel");
    pixels.to_vec()
}

#[test]
fn layers_are_drawn_in_order_over_the_background_and_lead_in_repeats_the_first_frame() {
    let definition = definition();
    let frames: Vec<Frame> = definition.frames().expect("valid").collect();

    let first = vec![A, C, C, BG, A, BG];
    let empty = vec![BG; 6];
    let last = vec![B, B, BG, BG, B, BG];
    assert_eq!(
        frames.iter().map(pixels).collect::<Vec<_>>(),
        [first.clone(), first.clone(), first, empty, last]
    );
}

#[test]
fn frames_carry_size_depth_and_exact_timestamps() {
    let definition = definition();
    let frames: Vec<Frame> = definition.frames().expect("valid").collect();

    for (index, frame) in frames.iter().enumerate() {
        assert_eq!((frame.width, frame.height, frame.bit_depth), (3, 2, 10));
        assert_eq!(frame.colour_encoding, ColourEncoding::Srgb);
        assert_eq!(frame.timestamp, i64::try_from(index).expect("small"));
        assert_eq!(
            frame.time_base,
            Rational {
                numerator: 1_001,
                denominator: 30_000
            }
        );
    }
}

#[test]
fn the_frame_count_is_the_lead_in_plus_the_longest_layer() {
    let definition = definition();
    let frames = definition.frames().expect("valid");

    assert_eq!(frames.len(), 5);
}

#[test]
fn skipping_frames_gives_the_same_frame_as_rendering_every_one() {
    let definition = definition();
    let all: Vec<Frame> = definition.frames().expect("valid").collect();
    let mut skipping = definition.frames().expect("valid");

    assert_eq!(skipping.nth(3).as_ref(), Some(&all[3]));
    assert_eq!(skipping.len(), 1);
    assert_eq!(skipping.next().as_ref(), Some(&all[4]));
    assert_eq!(skipping.next(), None);
    assert_eq!(definition.frames().expect("valid").nth(5), None);
}

#[test]
fn eight_bit_frames_hold_bytes() {
    let mut definition = definition();
    definition.bit_depth = 8;
    definition.background = [255, 0, 7];
    definition.layers[0].colours = vec![Some([1, 2, 3])];
    definition.layers[1].colours = vec![None];

    let frame = definition.frames().expect("valid").nth(2).expect("exists");

    assert_eq!(
        frame.samples,
        Samples::Eight(vec![
            1, 2, 3, 1, 2, 3, 255, 0, 7, //
            255, 0, 7, 1, 2, 3, 255, 0, 7,
        ])
    );
}

#[test]
fn a_colour_above_the_bit_depth_is_rejected() {
    let mut definition = definition();
    definition.layers[1].colours = vec![Some([1024, 0, 0])];

    assert_eq!(
        definition.frames().err(),
        Some(DefinitionError::ColourOutOfRange {
            value: 1024,
            bit_depth: 10
        })
    );

    definition.layers[1].colours = vec![Some(C)];
    definition.background = [0, 0, 1024];
    assert_eq!(
        definition.frames().err(),
        Some(DefinitionError::ColourOutOfRange {
            value: 1024,
            bit_depth: 10
        })
    );
}

#[test]
fn a_mask_of_another_size_is_rejected() {
    let mut definition = definition();
    definition.layers[1].mask = Mask::new(2, 3, vec![false; 6]).expect("six pixels");

    assert_eq!(
        definition.frames().err(),
        Some(DefinitionError::MaskSize {
            layer: 1,
            width: 2,
            height: 3
        })
    );
}

#[test]
fn a_definition_takes_up_to_64_layers() {
    let mut definition = definition();
    let layer = definition.layers[0].clone();
    definition.layers = vec![layer; 64];
    assert!(definition.frames().is_ok());

    definition.layers.push(definition.layers[0].clone());
    assert_eq!(
        definition.frames().err(),
        Some(DefinitionError::TooManyLayers(65))
    );
}

#[test]
fn a_mask_needs_one_value_per_pixel() {
    assert_eq!(
        Mask::new(3, 2, vec![true; 5]).err(),
        Some(DefinitionError::MaskLength {
            expected: 6,
            actual: 5
        })
    );
}

#[test]
fn bit_depth_frame_rate_and_layers_are_checked() {
    for bit_depth in [7, 17] {
        let mut definition = definition();
        definition.bit_depth = bit_depth;
        assert_eq!(
            definition.frames().err(),
            Some(DefinitionError::BitDepth(bit_depth))
        );
    }
    for bit_depth in [8, 16] {
        let mut definition = definition();
        definition.bit_depth = bit_depth;
        definition.layers[0].colours = vec![Some([255, 0, 0])];
        definition.layers[1].colours = vec![None];
        assert!(definition.frames().is_ok(), "{bit_depth} bits");
    }

    for (numerator, denominator) in [(0, 1), (30, 0)] {
        let mut definition = definition();
        definition.frame_rate = Rational {
            numerator,
            denominator,
        };
        assert_eq!(definition.frames().err(), Some(DefinitionError::FrameRate));
    }

    let mut definition = self::definition();
    definition.layers.clear();
    assert_eq!(definition.frames().err(), Some(DefinitionError::NoFrames));
}

#[test]
fn sdr_video_code_values_reach_the_frames_as_they_are_defined() {
    let definition = VideoDefinition {
        colour_encoding: ColourEncoding::Bt709Video,
        ..definition()
    };
    let frames: Vec<Frame> = definition.frames().expect("valid").collect();

    assert!(
        frames
            .iter()
            .all(|frame| frame.colour_encoding == ColourEncoding::Bt709Video)
    );
    // The colour encoding says how to read the code values. It never changes them.
    assert_eq!(pixels(&frames[3]), vec![BG; 6]);
    assert_eq!(pixels(&frames[4]), vec![B, B, BG, BG, B, BG]);
}

#[test]
fn hdr_code_values_reach_the_frames_at_10_bit_as_they_are_defined() {
    for colour_encoding in [ColourEncoding::Bt2100Pq, ColourEncoding::Bt2100Hlg] {
        let mut definition = VideoDefinition {
            bit_depth: 10,
            colour_encoding,
            background: [64, 64, 64],
            ..definition()
        };
        definition.layers[0].colours = vec![Some([940, 552, 64])];
        definition.layers[1].colours = vec![None];
        let frames: Vec<Frame> = definition.frames().expect("valid").collect();

        assert!(
            frames
                .iter()
                .all(|frame| frame.colour_encoding == colour_encoding && frame.bit_depth == 10),
            "{colour_encoding:?}"
        );
        let Samples::Sixteen(samples) = &frames[0].samples else {
            panic!("10-bit samples are stored in 16 bits");
        };
        assert_eq!(&samples[..3], &[940, 552, 64], "{colour_encoding:?}");
    }
}
