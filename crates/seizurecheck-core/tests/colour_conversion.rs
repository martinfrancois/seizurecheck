//! Frames of one colour description written in another. The expected samples were computed outside this
//! code base in floating point, from the chromaticities and luma weights of BT.601, BT.709 and BT.2020,
//! with R'G'B' rounded to code values before and after the change of primaries.
//!
//! The library holds the matrices of the primaries in units of 1/65,536. That leaves a little light where the
//! exact result has none, or moves a component to the next code value. So a sample of a colour can be one code
//! value away from the exact one. A grey is exact.

use std::sync::Arc;

use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::colour_conversion::{ColourConversion, ColourConversionError};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, StripeLines, TimeBase,
    Timestamp,
};

const HD: ColourDescription = ColourDescription {
    primaries: Primaries::Bt709,
    transfer: Transfer::SdrVideo,
    matrix: Matrix::Bt709,
    range: Range::Narrow,
};
const HD_FULL_RANGE: ColourDescription = ColourDescription {
    range: Range::Full,
    ..HD
};
const SD_525: ColourDescription = ColourDescription {
    primaries: Primaries::Bt601Line525,
    matrix: Matrix::Bt601,
    ..HD
};
const SD_625: ColourDescription = ColourDescription {
    primaries: Primaries::Bt601Line625,
    ..SD_525
};
const UHD: ColourDescription = ColourDescription {
    primaries: Primaries::Bt2020,
    matrix: Matrix::Bt2020NonConstant,
    ..HD
};

/// One pixel each of black, white, grey, red, green, blue and three muted colours.
const PIXELS: [[u16; 3]; 9] = [
    [16, 128, 128],
    [235, 128, 128],
    [126, 128, 128],
    [81, 90, 240],
    [145, 54, 34],
    [41, 240, 110],
    [120, 100, 170],
    [90, 150, 100],
    [180, 60, 140],
];

fn depth(bits: u8) -> BitDepth {
    BitDepth::new(bits).expect("a depth from 8 to 16 bits")
}

fn frame(
    (width, height): (u32, u32),
    colour: ColourDescription,
    bits: u8,
    pixels: Pixels,
) -> Frame {
    let format = FrameFormat {
        width,
        height,
        bit_depth: depth(bits),
        colour,
        field_order: FieldOrder::Progressive,
    };
    let time_base = TimeBase::new(1, 25).expect("a time base");
    Frame::new(format, Timestamp { pts: 7, time_base }, pixels).expect("a valid frame")
}

/// One row of pixels, in samples of 16 bits.
fn row(samples: &[[u16; 3]]) -> Pixels {
    let plane = |at: usize| samples.iter().map(|pixel| pixel[at]).collect();
    Pixels::PlanarYCbCr {
        subsampling: ChromaSubsampling::Cs444,
        y: plane(0),
        cb: plane(1),
        cr: plane(2),
    }
}

/// The samples of the pixels of a frame with a chroma sample for each.
fn samples(frame: &Frame) -> Vec<[u16; 3]> {
    let subsampled = "a converted frame has a chroma sample for each pixel";
    match frame.pixels() {
        Pixels::PackedRgb(samples) => samples.as_chunks().0.to_vec(),
        Pixels::PlanarYCbCr8 {
            subsampling,
            y,
            cb,
            cr,
        } => {
            assert_eq!(*subsampling, ChromaSubsampling::Cs444, "{subsampled}");
            let pixels = y.iter().zip(cb).zip(cr);
            pixels
                .map(|((&y, &cb), &cr)| [y, cb, cr].map(u16::from))
                .collect()
        }
        Pixels::PlanarYCbCr {
            subsampling,
            y,
            cb,
            cr,
        } => {
            assert_eq!(*subsampling, ChromaSubsampling::Cs444, "{subsampled}");
            let pixels = y.iter().zip(cb).zip(cr);
            pixels.map(|((&y, &cb), &cr)| [y, cb, cr]).collect()
        }
    }
}

/// Asserts that each sample is within one code value of the exact one, and exact in a grey.
fn assert_exact_to_one_code(converted: &[[u16; 3]], exact: &[[u16; 3]], what: &str) {
    assert_eq!(converted.len(), exact.len(), "{what}");
    for (at, (samples, exact)) in converted.iter().zip(exact).enumerate() {
        let most = u16::from(exact[1] != exact[2]);
        assert!(
            samples
                .iter()
                .zip(exact)
                .all(|(sample, exact)| sample.abs_diff(*exact) <= most),
            "{what}, pixel {at}: {samples:?} for {exact:?}"
        );
    }
}

fn converted(
    pixels: &[[u16; 3]],
    from: ColourDescription,
    to: ColourDescription,
    bits: u8,
) -> Vec<[u16; 3]> {
    let conversion = ColourConversion::new(from, to, depth(bits)).expect("a conversion");
    let width = u32::try_from(pixels.len()).expect("a short row");
    let frame = conversion.convert(&frame((width, 1), from, bits, row(pixels)));
    assert_eq!(frame.format().colour, to);
    assert_eq!(frame.timestamp().pts, 7);
    samples(&frame)
}

#[test]
fn a_pixel_keeps_its_light_in_another_description() {
    for (from, to, expected) in [
        (
            SD_525,
            HD,
            [
                [16, 128, 128],
                [235, 128, 128],
                [126, 128, 128],
                [91, 87, 218],
                [185, 35, 59],
                [68, 221, 116],
                [115, 103, 167],
                [95, 146, 105],
                [184, 59, 135],
            ],
        ),
        (
            SD_625,
            HD,
            [
                [16, 128, 128],
                [235, 128, 128],
                [126, 128, 128],
                [63, 102, 242],
                [176, 59, 24],
                [32, 239, 118],
                [115, 104, 170],
                [92, 148, 99],
                [186, 62, 135],
            ],
        ),
        (
            HD,
            SD_525,
            [
                [16, 128, 128],
                [235, 128, 128],
                [126, 128, 128],
                [89, 95, 249],
                [129, 74, 45],
                [42, 244, 109],
                [126, 96, 174],
                [83, 155, 92],
                [177, 61, 144],
            ],
        ),
        (
            HD,
            UHD,
            [
                [16, 128, 128],
                [235, 128, 128],
                [126, 128, 128],
                [123, 93, 189],
                [173, 80, 100],
                [70, 217, 134],
                [124, 103, 154],
                [94, 146, 117],
                [182, 78, 134],
            ],
        ),
        (
            HD_FULL_RANGE,
            HD,
            [
                [30, 128, 128],
                [218, 128, 128],
                [124, 128, 128],
                [85, 95, 225],
                [141, 63, 47],
                [51, 227, 112],
                [119, 103, 165],
                [93, 148, 104],
                [171, 68, 139],
            ],
        ),
        (
            HD,
            HD_FULL_RANGE,
            [
                [0, 128, 128],
                [255, 128, 128],
                [128, 128, 128],
                [71, 90, 245],
                [155, 44, 29],
                [29, 250, 109],
                [121, 96, 176],
                [87, 153, 96],
                [191, 51, 141],
            ],
        ),
    ] {
        let what = format!("{from:?} to {to:?}");
        assert_exact_to_one_code(&converted(&PIXELS, from, to, 8), &expected, &what);
    }
}

#[test]
fn deeper_samples_are_converted_in_their_depth() {
    let pixels = [
        [64, 512, 512],
        [326, 361, 960],
        [580, 216, 136],
        [500, 400, 700],
    ];
    let exact = [
        [64, 512, 512],
        [362, 348, 873],
        [736, 141, 239],
        [477, 416, 684],
    ];
    assert_exact_to_one_code(&converted(&pixels, SD_525, HD, 10), &exact, "10 bits");
}

#[test]
fn a_pixel_takes_the_chroma_sample_of_its_block() {
    let stored = Pixels::PlanarYCbCr8 {
        subsampling: ChromaSubsampling::Cs420,
        y: vec![81, 81, 145, 81, 81, 145],
        cb: vec![90, 54],
        cr: vec![240, 34],
    };
    let conversion = ColourConversion::new(SD_525, HD, depth(8)).expect("a conversion");
    let frame = conversion.convert(&frame((3, 2), SD_525, 8, stored));
    let [red, green] = [[91, 87, 218], [185, 35, 59]];
    assert_eq!(samples(&frame), [red, red, green, red, red, green]);
}

#[test]
fn packed_rgb_stays_packed() {
    let rgb = |primaries, range| ColourDescription {
        primaries,
        range,
        matrix: Matrix::Identity,
        ..HD
    };
    let (from, to) = (
        rgb(Primaries::Bt709, Range::Full),
        rgb(Primaries::Bt709, Range::Narrow),
    );
    let conversion = ColourConversion::new(from, to, depth(8)).expect("a conversion");
    let stored = Pixels::PackedRgb(vec![0, 128, 255, 255, 1, 0]);
    let frame = conversion.convert(&frame((2, 1), from, 8, stored));
    assert_eq!(samples(&frame), [[16, 126, 235], [235, 17, 16]]);
}

#[test]
fn the_lines_for_the_pattern_check_stay() {
    let stored = frame((9, 1), SD_525, 10, row(&PIXELS));
    let lines = Arc::new(StripeLines::new(vec![0, 2, 2, 3, 4, 5, 6, 8, 8], vec![0]));
    let stretched = stored
        .clone()
        .with_stripe_lines(Arc::clone(&lines))
        .expect("lines that fit");
    let conversion = ColourConversion::new(SD_525, HD, depth(10)).expect("a conversion");
    assert_eq!(conversion.convert(&stretched).stripe_lines(), Some(&lines));
    assert_eq!(conversion.convert(&stored).stripe_lines(), None);
}

#[test]
fn a_conversion_that_would_need_another_display_or_layout_is_refused() {
    let new = |from, to| {
        ColourConversion::new(from, to, depth(8))
            .map(|_| ())
            .expect_err("no conversion")
    };
    let with = |transfer, primaries| ColourDescription {
        transfer,
        primaries,
        ..HD
    };
    let (transfer, matrix) = (
        ColourConversionError::TransferFunction,
        ColourConversionError::Matrix,
    );
    // From SDR to HDR and back, and from one SDR display to another.
    for other in [
        Transfer::Pq,
        Transfer::Hlg,
        Transfer::Srgb,
        Transfer::Gamma28,
    ] {
        assert_eq!(new(HD, with(other, Primaries::Bt709)), transfer);
        assert_eq!(new(with(other, Primaries::Bt709), HD), transfer);
    }
    // The light of other displays than the one of SDR television is not worked out.
    let [one, two] = [Primaries::Bt2020, Primaries::P3D65].map(|own| with(Transfer::Pq, own));
    assert_eq!(new(one, two), transfer);
    let of = |matrix| ColourDescription { matrix, ..HD };
    for other in [Matrix::Identity, Matrix::Ycgco, Matrix::Bt2020Constant] {
        assert_eq!(new(HD, of(other)), matrix, "{other}");
    }
    assert_eq!(new(of(Matrix::Identity), HD), matrix);
    // A change of the matrix alone needs no light.
    let pq = |matrix| ColourDescription {
        transfer: Transfer::Pq,
        ..of(matrix)
    };
    assert!(ColourConversion::new(pq(Matrix::Bt709), pq(Matrix::Bt601), depth(10)).is_ok());
}
