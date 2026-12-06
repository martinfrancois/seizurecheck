//! Y'CbCr and `YCgCo` to R'G'B' in integers, and the chroma sample each pixel takes.
//!
//! The expected values come from the conversion formulas of BT.601, BT.709
//! and BT.2020, and H.273 for FCC and `YCgCo`, evaluated independently.

use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::conversion::{rgb_row, ycbcr_to_rgb};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};

fn depth(bits: u8) -> BitDepth {
    BitDepth::new(bits).expect("a supported bit depth")
}

fn frame(width: u32, height: u32, colour: ColourDescription, pixels: Pixels) -> Frame {
    let format = FrameFormat {
        width,
        height,
        bit_depth: depth(8),
        colour,
        field_order: FieldOrder::Progressive,
    };
    let timestamp = Timestamp {
        pts: 0,
        time_base: TimeBase::new(1, 25).expect("a time base above zero"),
    };
    Frame::new(format, timestamp, pixels).expect("a valid frame")
}

const BT709_NARROW: ColourDescription = ColourDescription {
    primaries: Primaries::Bt709,
    transfer: Transfer::SdrVideo,
    matrix: Matrix::Bt709,
    range: Range::Narrow,
};

fn row(frame: &Frame, row: usize) -> Vec<[u16; 3]> {
    let mut out = Vec::new();
    rgb_row(frame, row, &mut out);
    out
}

#[test]
fn bt709_narrow_range_8_bit() {
    let convert = |ycbcr| ycbcr_to_rgb(ycbcr, Matrix::Bt709, Range::Narrow, depth(8));

    assert_eq!(convert([16, 128, 128]), [16, 16, 16], "black");
    assert_eq!(convert([235, 128, 128]), [235, 235, 235], "white");
    assert_eq!(convert([126, 128, 128]), [126, 126, 126], "grey");
    assert_eq!(convert([63, 102, 240]), [235, 17, 16], "red");
    assert_eq!(convert([173, 42, 26]), [16, 235, 17], "green");
    assert_eq!(convert([32, 240, 118]), [17, 16, 235], "blue");
    assert_eq!(convert([100, 90, 200]), [211, 74, 31]);
    assert_eq!(convert([50, 200, 100]), [7, 50, 181]);
}

#[test]
fn bt709_narrow_range_10_bit() {
    let convert = |ycbcr| ycbcr_to_rgb(ycbcr, Matrix::Bt709, Range::Narrow, depth(10));

    assert_eq!(convert([64, 512, 512]), [64, 64, 64], "black");
    assert_eq!(convert([940, 512, 512]), [940, 940, 940], "white");
    assert_eq!(convert([250, 409, 960]), [940, 64, 63], "red");
    assert_eq!(convert([691, 167, 105]), [64, 940, 65], "green");
    assert_eq!(convert([127, 960, 471]), [64, 64, 940], "blue");
}

#[test]
fn bt709_at_16_bit() {
    let narrow = |ycbcr| ycbcr_to_rgb(ycbcr, Matrix::Bt709, Range::Narrow, depth(16));
    let full = |ycbcr| ycbcr_to_rgb(ycbcr, Matrix::Bt709, Range::Full, depth(16));

    assert_eq!(
        narrow([16_015, 26_198, 61_440]),
        [60_160, 4_096, 4_096],
        "red"
    );
    assert_eq!(narrow([60_160, 32_768, 32_768]), [60_160; 3], "white");
    assert_eq!(full([46_871, 7_509, 3_005]), [0, 65_535, 0], "green");
    assert_eq!(full([32_768, 32_768, 32_768]), [32_768; 3], "grey");
}

#[test]
fn bt601_narrow_and_full_range() {
    let narrow = |ycbcr| ycbcr_to_rgb(ycbcr, Matrix::Bt601, Range::Narrow, depth(8));
    let full = |ycbcr| ycbcr_to_rgb(ycbcr, Matrix::Bt601, Range::Full, depth(8));

    assert_eq!(narrow([81, 90, 240]), [235, 16, 15], "red");
    assert_eq!(narrow([145, 54, 34]), [16, 236, 17], "green");
    assert_eq!(narrow([41, 240, 110]), [16, 16, 235], "blue");
    assert_eq!(full([76, 85, 255]), [254, 0, 0], "red");
    assert_eq!(full([150, 44, 21]), [0, 255, 1], "green");
    assert_eq!(full([29, 255, 107]), [0, 0, 254], "blue");
    assert_eq!(full([255, 128, 128]), [255, 255, 255], "white");
}

#[test]
fn bt2020_narrow_and_full_range() {
    let narrow = |ycbcr| ycbcr_to_rgb(ycbcr, Matrix::Bt2020NonConstant, Range::Narrow, depth(10));
    let full = |ycbcr| ycbcr_to_rgb(ycbcr, Matrix::Bt2020NonConstant, Range::Full, depth(12));

    assert_eq!(narrow([294, 387, 960]), [940, 64, 64], "red");
    assert_eq!(narrow([658, 189, 100]), [64, 940, 64], "green");
    assert_eq!(narrow([116, 960, 476]), [64, 64, 940], "blue");
    assert_eq!(full([1_076, 1_476, 4_095]), [4_095, 1, 0], "red");
    assert_eq!(full([2_776, 572, 165]), [0, 4_095, 0], "green");
    assert_eq!(full([4_095, 2_048, 2_048]), [4_095; 3], "white");
}

#[test]
fn the_matrix_changes_the_result() {
    let pixel = [81, 90, 240];

    assert_eq!(
        ycbcr_to_rgb(pixel, Matrix::Bt601, Range::Narrow, depth(8)),
        [235, 16, 15]
    );
    assert_eq!(
        ycbcr_to_rgb(pixel, Matrix::Bt709, Range::Narrow, depth(8)),
        [253, 37, 12]
    );
}

#[test]
fn results_outside_the_code_values_are_limited_to_them() {
    let narrow = |ycbcr| ycbcr_to_rgb(ycbcr, Matrix::Bt709, Range::Narrow, depth(8));

    assert_eq!(narrow([255, 255, 255]), [255, 174, 255]);
    assert_eq!(narrow([0, 0, 0]), [0, 82, 0]);
    assert_eq!(
        ycbcr_to_rgb(
            [64, 1_023, 0],
            Matrix::Bt2020NonConstant,
            Range::Narrow,
            depth(10)
        ),
        [0, 268, 1_004]
    );
    assert_eq!(
        ycbcr_to_rgb([65_535, 65_535, 0], Matrix::Bt709, Range::Full, depth(16)),
        [13_932, 65_535, 65_535]
    );
}

/// The exact blue here is 231.5. The coefficient 1.772 is stored a little
/// below its value, so the tie goes down. This pins the integer definition.
#[test]
fn an_exact_tie_follows_the_stored_coefficient() {
    assert_eq!(
        ycbcr_to_rgb([10, 253, 128], Matrix::Bt601, Range::Full, depth(8)),
        [10, 0, 231]
    );
}

#[test]
fn the_identity_matrix_leaves_the_components_alone() {
    assert_eq!(
        ycbcr_to_rgb([12, 200, 99], Matrix::Identity, Range::Full, depth(8)),
        [12, 200, 99]
    );
}

#[test]
fn a_packed_rgb_row_is_read_as_stored() {
    let colour = ColourDescription {
        primaries: Primaries::Bt709,
        transfer: Transfer::Srgb,
        matrix: Matrix::Identity,
        range: Range::Full,
    };
    let frame = frame(
        2,
        2,
        colour,
        Pixels::PackedRgb(vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]),
    );

    assert_eq!(row(&frame, 0), [[1, 2, 3], [4, 5, 6]]);
    assert_eq!(row(&frame, 1), [[7, 8, 9], [10, 11, 12]]);
}

#[test]
fn with_420_chroma_four_pixels_share_one_chroma_sample() {
    let frame = frame(
        4,
        2,
        BT709_NARROW,
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs420,
            y: vec![63; 8],
            cb: vec![102, 128],
            cr: vec![240, 128],
        },
    );

    let expected = [[235, 17, 16], [235, 17, 16], [63, 63, 63], [63, 63, 63]];
    assert_eq!(row(&frame, 0), expected);
    assert_eq!(row(&frame, 1), expected);
}

#[test]
fn with_420_chroma_the_third_row_takes_the_second_chroma_row() {
    let frame = frame(
        2,
        3,
        BT709_NARROW,
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs420,
            y: vec![63; 6],
            cb: vec![102, 128],
            cr: vec![240, 128],
        },
    );

    assert_eq!(row(&frame, 1), [[235, 17, 16], [235, 17, 16]]);
    assert_eq!(row(&frame, 2), [[63, 63, 63], [63, 63, 63]]);
}

#[test]
fn with_422_chroma_two_pixels_of_a_row_share_one_chroma_sample() {
    let frame = frame(
        5,
        2,
        BT709_NARROW,
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs422,
            y: vec![100, 100, 200, 200, 100, 50, 50, 100, 100, 150],
            cb: vec![90, 160, 90, 200, 200, 200],
            cr: vec![200, 60, 200, 100, 100, 100],
        },
    );

    assert_eq!(
        row(&frame, 0),
        [
            [211, 74, 31],
            [211, 74, 31],
            [95, 225, 255],
            [95, 225, 255],
            [211, 74, 31]
        ]
    );
    assert_eq!(
        row(&frame, 1),
        [
            [7, 50, 181],
            [7, 50, 181],
            [57, 100, 231],
            [57, 100, 231],
            [107, 150, 255]
        ]
    );
}

#[test]
fn with_444_chroma_every_pixel_has_its_own_chroma_sample() {
    let frame = frame(
        2,
        1,
        BT709_NARROW,
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y: vec![63, 63],
            cb: vec![102, 128],
            cr: vec![240, 128],
        },
    );

    assert_eq!(row(&frame, 0), [[235, 17, 16], [63, 63, 63]]);
}

// H.273 V4 (07/2024), 8.3, Table 4 and equations 30 to 38 and 45 to 47.
// These literals were evaluated separately using exact fractions.
#[test]
fn fcc_chroma_at_each_depth_and_range() {
    for (bits, input, narrow, full) in [
        (8, [100, 90, 200], [199, 62, 34], [201, 61, 32]),
        (9, [200, 180, 400], [397, 124, 68], [402, 123, 65]),
        (10, [400, 360, 800], [794, 249, 135], [803, 245, 129]),
        (11, [800, 720, 1600], [1588, 498, 271], [1606, 491, 259]),
        (12, [1600, 1440, 3200], [3177, 996, 542], [3213, 982, 518]),
        (
            13,
            [3200, 2880, 6400],
            [6354, 1991, 1084],
            [6426, 1963, 1036],
        ),
        (
            14,
            [6400, 5760, 12_800],
            [12_707, 3982, 2168],
            [12_851, 3927, 2071],
        ),
        (
            15,
            [12_800, 11_520, 25_600],
            [25_414, 7964, 4335],
            [25_702, 7854, 4142],
        ),
        (
            16,
            [25_600, 23_040, 51_200],
            [50_829, 15_928, 8671],
            [51_405, 15_707, 8284],
        ),
    ] {
        assert_eq!(
            ycbcr_to_rgb(input, Matrix::Fcc, Range::Narrow, depth(bits)),
            narrow
        );
        assert_eq!(
            ycbcr_to_rgb(input, Matrix::Fcc, Range::Full, depth(bits)),
            full
        );
    }
}

#[test]
fn fcc_neutral_endpoints_keep_their_depth_and_range() {
    for (bits, zero, black, white, max) in [
        (8, 128, 16, 235, 255),
        (9, 256, 32, 470, 511),
        (10, 512, 64, 940, 1023),
        (11, 1024, 128, 1880, 2047),
        (12, 2048, 256, 3760, 4095),
        (13, 4096, 512, 7520, 8191),
        (14, 8192, 1024, 15_040, 16_383),
        (15, 16_384, 2048, 30_080, 32_767),
        (16, 32_768, 4096, 60_160, 65_535),
    ] {
        for range in [Range::Narrow, Range::Full] {
            for value in [0, black, zero, white, max] {
                assert_eq!(
                    ycbcr_to_rgb([value, zero, zero], Matrix::Fcc, range, depth(bits)),
                    [value; 3]
                );
            }
        }
    }
}

#[test]
fn fcc_keeps_chroma_signs_separate_and_clips_to_code_limits() {
    for (input, narrow, full) in [
        ([100, 0, 128], [100, 142, 0], [100, 142, 0]),
        ([100, 255, 128], [100, 59, 255], [100, 58, 255]),
        ([100, 128, 0], [0, 189, 100], [0, 191, 100]),
        ([100, 128, 255], [255, 12, 100], [255, 10, 100]),
        ([0, 0, 0], [0, 131, 0], [0, 134, 0]),
        ([255, 255, 255], [255, 125, 255], [255, 122, 255]),
    ] {
        assert_eq!(
            ycbcr_to_rgb(input, Matrix::Fcc, Range::Narrow, depth(8)),
            narrow
        );
        assert_eq!(
            ycbcr_to_rgb(input, Matrix::Fcc, Range::Full, depth(8)),
            full
        );
    }
}

// Literal inverses of H.273 V4 (07/2024), 8.3, equations 54 to 57.
#[test]
fn ycgco_preserves_signed_chroma_at_every_depth_in_both_ranges() {
    for (bits, input, expected) in [
        (8, [100, 90, 200], [210, 62, 66]),
        (9, [200, 180, 400], [420, 124, 132]),
        (10, [400, 360, 800], [840, 248, 264]),
        (11, [800, 720, 1600], [1680, 496, 528]),
        (12, [1600, 1440, 3200], [3360, 992, 1056]),
        (13, [3200, 2880, 6400], [6720, 1984, 2112]),
        (14, [6400, 5760, 12_800], [13_440, 3968, 4224]),
        (15, [12_800, 11_520, 25_600], [26_880, 7936, 8448]),
        (16, [25_600, 23_040, 51_200], [53_760, 15_872, 16_896]),
    ] {
        for range in [Range::Narrow, Range::Full] {
            assert_eq!(
                ycbcr_to_rgb(input, Matrix::Ycgco, range, depth(bits)),
                expected
            );
        }
    }
}

#[test]
fn ycgco_clips_at_code_limits_without_rescaling_narrow_chroma() {
    for (input, expected) in [
        ([100, 0, 128], [228, 0, 228]),
        ([100, 255, 128], [0, 227, 0]),
        ([100, 128, 0], [0, 100, 228]),
        ([100, 128, 255], [227, 100, 0]),
        ([0, 0, 0], [0, 0, 255]),
        ([255, 255, 255], [255, 255, 1]),
        ([128, 128, 255], [255, 128, 1]),
        ([129, 128, 255], [255, 129, 2]),
        ([127, 128, 255], [254, 127, 0]),
        ([126, 128, 255], [253, 126, 0]),
        ([16, 128, 128], [16; 3]),
        ([235, 128, 128], [235; 3]),
    ] {
        for range in [Range::Narrow, Range::Full] {
            assert_eq!(
                ycbcr_to_rgb(input, Matrix::Ycgco, range, depth(8)),
                expected
            );
        }
    }
}

#[test]
fn ycgco_planar_rows_repeat_chroma_without_changing_the_source() {
    let picture = frame(
        2,
        2,
        ColourDescription {
            matrix: Matrix::Ycgco,
            ..BT709_NARROW
        },
        Pixels::PlanarYCbCr {
            y: vec![100, 128, 16, 235],
            cb: vec![90],
            cr: vec![200],
            subsampling: ChromaSubsampling::Cs420,
        },
    );
    assert_eq!(row(&picture, 0), [[210, 62, 66], [238, 90, 94]]);
    assert_eq!(row(&picture, 1), [[126, 0, 0], [255, 197, 201]]);
}

// H.273 forward-coded samples and independently inverted values from 90-digit
// Decimal arithmetic. The last two distinguish preserving super-white from clipping.
#[test]
fn bt2020_constant_preserves_quantization_excursions() {
    for (input, expected) in [
        ([151, 800, 460], [64, 64, 596]),
        ([93, 681, 495], [64, 64, 354]),
        ([489, 804, 372], [254, 493, 941]),
        ([698, 669, 135], [65, 791, 941]),
    ] {
        assert_eq!(
            ycbcr_to_rgb(input, Matrix::Bt2020Constant, Range::Narrow, depth(10)),
            expected
        );
    }
}

#[test]
fn bt2020_constant_neutral_endpoints() {
    for bits in BitDepth::MIN..=BitDepth::MAX {
        let depth = depth(bits);
        let chroma = 1 << (bits - 1);
        for range in [Range::Full, Range::Narrow] {
            for code in [range.black(depth), range.white(depth)] {
                assert_eq!(
                    ycbcr_to_rgb([code, chroma, chroma], Matrix::Bt2020Constant, range, depth),
                    [code; 3]
                );
            }
        }
    }
}

#[test]
fn bt2020_constant_frames_reject_incompatible_transfer_groups() {
    for transfer in [Transfer::Srgb, Transfer::Pq, Transfer::Hlg] {
        let format = FrameFormat {
            width: 1,
            height: 1,
            bit_depth: depth(8),
            colour: ColourDescription {
                matrix: Matrix::Bt2020Constant,
                transfer,
                ..BT709_NARROW
            },
            field_order: FieldOrder::Progressive,
        };
        let timestamp = Timestamp {
            pts: 0,
            time_base: TimeBase::new(1, 25).unwrap(),
        };
        let pixels = Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y: vec![16],
            cb: vec![128],
            cr: vec![128],
        };
        let error = Frame::new(format, timestamp, pixels).unwrap_err();
        assert_eq!(
            error,
            seizurecheck_core::frame::FrameError::ConstantLuminanceTransfer { transfer }
        );
        assert_eq!(
            error.to_string(),
            format!(
                "cannot construct constant-luminance frame \"{transfer}\": expected SDR video with a BT.709-family reconstruction curve"
            )
        );
    }
}

#[test]
fn bt2020_constant_matches_independent_vectors_across_depths_and_ranges() {
    // Independently forward-encoded and inverted at 60 and 80 decimal digits.
    // Literals cover primaries, secondaries, transfer knees, chroma signs and headroom.
    for line in include_str!("data/bt2020-constant-vectors.csv")
        .lines()
        .skip(1)
    {
        let fields: Vec<_> = line.split(',').collect();
        assert_eq!(fields.len(), 10, "{line}");
        let bits = fields[0].parse().unwrap();
        let range = match fields[1] {
            "full" => Range::Full,
            "narrow" => Range::Narrow,
            other => panic!("unexpected reference range {other}"),
        };
        let code = |index: usize| fields[index].parse::<u16>().unwrap();
        let input = [code(4), code(5), code(6)];
        let expected = [code(7), code(8), code(9)];
        assert_eq!(
            ycbcr_to_rgb(input, Matrix::Bt2020Constant, range, depth(bits)),
            expected,
            "{line}"
        );
    }
}

#[test]
fn bt2020_constant_rows_accept_every_existing_chroma_layout() {
    for (subsampling, cw, ch) in [
        (ChromaSubsampling::Cs444, 5, 3),
        (ChromaSubsampling::Cs422, 3, 3),
        (ChromaSubsampling::Cs420, 3, 2),
        (ChromaSubsampling::Cs411, 2, 3),
        (ChromaSubsampling::Cs410, 2, 1),
        (ChromaSubsampling::Cs440, 5, 2),
    ] {
        let pixels = Pixels::PlanarYCbCr {
            subsampling,
            y: vec![
                16, 235, 126, 16, 235, 16, 235, 126, 16, 235, 16, 235, 126, 16, 235,
            ],
            cb: vec![128; cw * ch],
            cr: vec![128; cw * ch],
        };
        let frame = frame(
            5,
            3,
            ColourDescription {
                matrix: Matrix::Bt2020Constant,
                ..BT709_NARROW
            },
            pixels,
        );
        for index in 0..3 {
            assert_eq!(
                row(&frame, index),
                [[16; 3], [235; 3], [126; 3], [16; 3], [235; 3]]
            );
        }
    }
}
