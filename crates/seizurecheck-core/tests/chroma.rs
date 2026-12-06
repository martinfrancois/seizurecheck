//! Literal chroma maps cover complete blocks and their partial right and bottom edges.

use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::conversion::rgb_row;
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameError, FrameFormat, Pixels, Plane,
    TimeBase, Timestamp,
};
use seizurecheck_core::photometry::{Photometer, PhotometricModel, PhotometryPlanes};

const COLOUR: ColourDescription = ColourDescription {
    primaries: Primaries::Bt709,
    transfer: Transfer::SdrVideo,
    matrix: Matrix::Bt709,
    range: Range::Narrow,
};

fn format(order: FieldOrder, bits: u8) -> FrameFormat {
    FrameFormat {
        width: 5,
        height: 5,
        bit_depth: BitDepth::new(bits).unwrap(),
        colour: COLOUR,
        field_order: order,
    }
}

fn time() -> Timestamp {
    Timestamp {
        pts: 0,
        time_base: TimeBase::new(1, 25).unwrap(),
    }
}

struct Case {
    subsampling: ChromaSubsampling,
    cb: &'static [u16],
    cr: &'static [u16],
    red: [[bool; 5]; 5],
}

const CASES: &[Case] = &[
    Case {
        subsampling: ChromaSubsampling::Cs411,
        cb: &[102, 128, 128, 102, 102, 128, 128, 102, 102, 128],
        cr: &[240, 128, 128, 240, 240, 128, 128, 240, 240, 128],
        red: [
            [true, true, true, true, false],
            [false, false, false, false, true],
            [true, true, true, true, false],
            [false, false, false, false, true],
            [true, true, true, true, false],
        ],
    },
    Case {
        subsampling: ChromaSubsampling::Cs410,
        cb: &[102, 128, 128, 102],
        cr: &[240, 128, 128, 240],
        red: [
            [true, true, true, true, false],
            [true, true, true, true, false],
            [true, true, true, true, false],
            [true, true, true, true, false],
            [false, false, false, false, true],
        ],
    },
    Case {
        subsampling: ChromaSubsampling::Cs440,
        cb: &[
            102, 128, 102, 128, 102, 128, 102, 128, 102, 128, 102, 128, 102, 128, 102,
        ],
        cr: &[
            240, 128, 240, 128, 240, 128, 240, 128, 240, 128, 240, 128, 240, 128, 240,
        ],
        red: [
            [true, false, true, false, true],
            [true, false, true, false, true],
            [false, true, false, true, false],
            [false, true, false, true, false],
            [true, false, true, false, true],
        ],
    },
];

#[test]
fn chroma_blocks_repeat_without_interpolation_including_partial_edges() {
    for case in CASES {
        for order in [
            FieldOrder::Progressive,
            FieldOrder::TopFieldFirst,
            FieldOrder::BottomFieldFirst,
        ] {
            let frame = Frame::new(
                format(order, 8),
                time(),
                Pixels::PlanarYCbCr {
                    subsampling: case.subsampling,
                    y: vec![63; 25],
                    cb: case.cb.to_vec(),
                    cr: case.cr.to_vec(),
                },
            )
            .unwrap();
            let mut rgb = Vec::new();
            for (index, expected) in case.red.iter().enumerate() {
                rgb_row(&frame, index, &mut rgb);
                assert_eq!(
                    rgb,
                    expected.map(|red| if red { [235, 17, 16] } else { [63, 63, 63] }),
                    "{:?}, {order:?}, row {index}",
                    case.subsampling
                );
            }
            let meter = Photometer::new(
                PhotometricModel::Bt1886,
                BitDepth::new(8).unwrap(),
                Range::Narrow,
                Primaries::Bt709,
            );
            let mut measured = PhotometryPlanes::default();
            meter.measure_frame(&frame, &mut measured).unwrap();
            let red: Vec<bool> = case.red.iter().flatten().copied().collect();
            assert_eq!(measured.saturated_red(), red);
            // Independent BT.709/Bt1886 values already pinned for these two colours.
            let luminance: Vec<u32> = red
                .iter()
                .map(|&red| if red { 2_786_623 } else { 326_196 })
                .collect();
            assert_eq!(measured.luminance(), luminance);
        }
    }
}

#[test]
fn chroma_planes_round_up_and_reject_one_sample_on_either_side() {
    for (subsampling, samples) in [
        (ChromaSubsampling::Cs411, 10),
        (ChromaSubsampling::Cs410, 4),
        (ChromaSubsampling::Cs440, 15),
    ] {
        for bits in [8, 10, 16] {
            let pixels = |cb, cr| Pixels::PlanarYCbCr {
                subsampling,
                y: vec![63; 25],
                cb: vec![128; cb],
                cr: vec![128; cr],
            };
            assert!(
                Frame::new(
                    format(FieldOrder::Progressive, bits),
                    time(),
                    pixels(samples, samples)
                )
                .is_ok()
            );
            for found in [samples - 1, samples + 1] {
                for plane in [Plane::Cb, Plane::Cr] {
                    let wrong = if plane == Plane::Cb {
                        pixels(found, samples)
                    } else {
                        pixels(samples, found)
                    };
                    assert_eq!(
                        Frame::new(format(FieldOrder::Progressive, bits), time(), wrong).err(),
                        Some(FrameError::PlaneSize {
                            plane,
                            expected: samples,
                            found
                        })
                    );
                }
            }
        }
    }
}
