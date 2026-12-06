//! What a frame must hold before the analysis accepts it.

use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameError, FrameFormat, Pixels, Plane,
    TimeBase, Timestamp,
};

const SRGB: ColourDescription = ColourDescription {
    primaries: Primaries::Bt709,
    transfer: Transfer::Srgb,
    matrix: Matrix::Identity,
    range: Range::Full,
};

const BT709_VIDEO: ColourDescription = ColourDescription {
    primaries: Primaries::Bt709,
    transfer: Transfer::SdrVideo,
    matrix: Matrix::Bt709,
    range: Range::Narrow,
};

fn format(width: u32, height: u32, bits: u8, colour: ColourDescription) -> FrameFormat {
    FrameFormat {
        width,
        height,
        bit_depth: BitDepth::new(bits).expect("a supported bit depth"),
        colour,
        field_order: FieldOrder::Progressive,
    }
}

fn timestamp(pts: i64) -> Timestamp {
    Timestamp {
        pts,
        time_base: TimeBase::new(1, 30).expect("a time base above zero"),
    }
}

fn ycbcr(subsampling: ChromaSubsampling, luma: usize, chroma: usize) -> Pixels {
    Pixels::PlanarYCbCr {
        subsampling,
        y: vec![16; luma],
        cb: vec![128; chroma],
        cr: vec![128; chroma],
    }
}

#[test]
fn bit_depths_from_8_to_16_are_accepted() {
    assert_eq!(BitDepth::new(8).map(BitDepth::max_code), Ok(255));
    assert_eq!(BitDepth::new(10).map(BitDepth::max_code), Ok(1023));
    assert_eq!(BitDepth::new(16).map(BitDepth::max_code), Ok(65_535));
    assert_eq!(BitDepth::new(12).map(BitDepth::bits), Ok(12));
}

#[test]
fn bit_depths_outside_8_to_16_are_refused() {
    assert_eq!(BitDepth::new(7), Err(FrameError::UnsupportedBitDepth(7)));
    assert_eq!(BitDepth::new(17), Err(FrameError::UnsupportedBitDepth(17)));
    assert_eq!(
        FrameError::UnsupportedBitDepth(7).to_string(),
        "a bit depth of 7 is not supported; frames have 8 to 16 bits per sample"
    );
}

#[test]
fn a_time_base_keeps_its_fraction() {
    let time_base = TimeBase::new(1001, 30_000).expect("a time base above zero");

    assert_eq!(time_base.numerator(), 1001);
    assert_eq!(time_base.denominator(), 30_000);
}

#[test]
fn a_time_base_of_zero_is_refused() {
    assert_eq!(TimeBase::new(0, 30), Err(FrameError::ZeroTimeBase));
    assert_eq!(TimeBase::new(1, 0), Err(FrameError::ZeroTimeBase));
}

#[test]
fn a_frame_reports_what_it_was_built_from() {
    let format = format(3, 2, 8, SRGB);
    let time = Timestamp {
        pts: 30,
        time_base: TimeBase::new(1001, 30_000).expect("a time base above zero"),
    };
    let samples: Vec<u16> = (0..18).collect();

    let frame = Frame::new(format, time, Pixels::PackedRgb(samples.clone()))
        .expect("18 samples fill 3 by 2 pixels");

    assert_eq!(frame.format(), &format);
    assert_eq!(frame.timestamp(), time);
    assert_eq!(frame.timestamp().pts, 30);
    assert_eq!(frame.pixels(), &Pixels::PackedRgb(samples));
}

#[test]
fn packed_rgb_one_sample_short_is_refused() {
    let result = Frame::new(
        format(3, 2, 8, SRGB),
        timestamp(0),
        Pixels::PackedRgb(vec![0; 17]),
    );

    assert_eq!(
        result.err(),
        Some(FrameError::PlaneSize {
            plane: Plane::Rgb,
            expected: 18,
            found: 17
        })
    );
}

#[test]
fn chroma_planes_cover_odd_sizes_rounded_up() {
    let accepted = [
        (ChromaSubsampling::Cs444, 15),
        (ChromaSubsampling::Cs422, 9),
        (ChromaSubsampling::Cs420, 6),
    ];

    for (subsampling, chroma) in accepted {
        let result = Frame::new(
            format(5, 3, 8, BT709_VIDEO),
            timestamp(0),
            ycbcr(subsampling, 15, chroma),
        );
        assert!(
            result.is_ok(),
            "{subsampling:?} with {chroma} chroma samples"
        );
    }
}

#[test]
fn a_chroma_plane_of_the_wrong_size_is_refused() {
    let result = Frame::new(
        format(5, 3, 8, BT709_VIDEO),
        timestamp(0),
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs420,
            y: vec![16; 15],
            cb: vec![128; 4],
            cr: vec![128; 6],
        },
    );

    assert_eq!(
        result.err(),
        Some(FrameError::PlaneSize {
            plane: Plane::Cb,
            expected: 6,
            found: 4
        })
    );
    assert_eq!(
        FrameError::PlaneSize {
            plane: Plane::Cb,
            expected: 6,
            found: 4
        }
        .to_string(),
        "the Cb plane holds 4 samples where the frame's size needs 6"
    );
}

#[test]
fn a_luma_plane_of_the_wrong_size_is_refused() {
    let result = Frame::new(
        format(5, 3, 8, BT709_VIDEO),
        timestamp(0),
        ycbcr(ChromaSubsampling::Cs420, 14, 6),
    );

    assert_eq!(
        result.err(),
        Some(FrameError::PlaneSize {
            plane: Plane::Luma,
            expected: 15,
            found: 14
        })
    );
}

#[test]
fn an_empty_frame_is_refused() {
    for (width, height) in [(0, 2), (2, 0)] {
        let result = Frame::new(
            format(width, height, 8, SRGB),
            timestamp(0),
            Pixels::PackedRgb(Vec::new()),
        );
        assert_eq!(result.err(), Some(FrameError::EmptyFrame));
    }
}

#[test]
fn the_highest_code_value_is_accepted() {
    let result = Frame::new(
        format(1, 1, 10, SRGB),
        timestamp(0),
        Pixels::PackedRgb(vec![0, 1023, 512]),
    );

    assert!(result.is_ok());
}

#[test]
fn a_sample_above_the_highest_code_value_is_refused() {
    let result = Frame::new(
        format(1, 1, 10, SRGB),
        timestamp(0),
        Pixels::PackedRgb(vec![0, 1024, 512]),
    );

    let error = FrameError::SampleOutOfRange {
        plane: Plane::Rgb,
        value: 1024,
        max: 1023,
    };
    assert_eq!(result.err(), Some(error));
    assert_eq!(
        error.to_string(),
        "the R'G'B' plane holds the sample 1024, above the highest code value 1023 of its bit depth"
    );
}

#[test]
fn a_chroma_sample_above_the_highest_code_value_is_refused() {
    let result = Frame::new(
        format(1, 1, 8, BT709_VIDEO),
        timestamp(0),
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y: vec![16],
            cb: vec![128],
            cr: vec![256],
        },
    );

    assert_eq!(
        result.err(),
        Some(FrameError::SampleOutOfRange {
            plane: Plane::Cr,
            value: 256,
            max: 255
        })
    );
}

#[test]
fn packed_rgb_with_a_ycbcr_matrix_is_refused() {
    let colour = ColourDescription {
        matrix: Matrix::Bt709,
        ..SRGB
    };

    let result = Frame::new(
        format(1, 1, 8, colour),
        timestamp(0),
        Pixels::PackedRgb(vec![0; 3]),
    );

    let error = FrameError::MatrixMismatch {
        matrix: Matrix::Bt709,
    };
    assert_eq!(result.err(), Some(error));
    assert_eq!(
        error.to_string(),
        "an R'G'B' frame needs the identity matrix, not the BT.709 matrix"
    );
}

#[test]
fn planar_ycbcr_with_the_identity_matrix_is_refused() {
    let colour = ColourDescription {
        matrix: Matrix::Identity,
        ..BT709_VIDEO
    };

    let result = Frame::new(
        format(1, 1, 8, colour),
        timestamp(0),
        ycbcr(ChromaSubsampling::Cs444, 1, 1),
    );

    let error = FrameError::MatrixMismatch {
        matrix: Matrix::Identity,
    };
    assert_eq!(result.err(), Some(error));
    assert_eq!(
        error.to_string(),
        "a Y'CbCr frame needs a Y'CbCr matrix, not the identity matrix"
    );
}
