//! Independently generated constant-luminance planes and reconstructed RGB.

use seizurecheck_core::colour::{Matrix, Primaries, Range, Transfer};
use seizurecheck_core::conversion::rgb_row;
use seizurecheck_core::frame::{ChromaSubsampling, Pixels};
use seizurecheck_decode::DecodeError;

use crate::{decoded, error_of};

const SAMPLES_10: [[u16; 3]; 16] = [
    [64, 512, 512],
    [940, 512, 512],
    [505, 280, 960],
    [786, 132, 83],
    [247, 960, 403],
    [817, 592, 64],
    [555, 761, 908],
    [914, 64, 539],
    [103, 512, 512],
    [135, 512, 512],
    [143, 512, 512],
    [422, 512, 512],
    [682, 512, 512],
    [823, 512, 512],
    [622, 699, 292],
    [982, 512, 512],
];

const RGB_10: [[u16; 3]; 16] = [
    [64, 64, 64],
    [940, 940, 940],
    [940, 65, 65],
    [65, 941, 65],
    [64, 64, 940],
    [64, 940, 941],
    [940, 64, 940],
    [940, 940, 64],
    [103, 103, 103],
    [135, 135, 135],
    [143, 143, 143],
    [422, 422, 422],
    [682, 682, 682],
    [823, 823, 823],
    [252, 682, 911],
    [982, 982, 982],
];

const SAMPLES_12: [[u16; 3]; 16] = [
    [0, 2048, 2048],
    [4095, 2048, 2048],
    [2060, 986, 4095],
    [3373, 310, 85],
    [856, 4095, 1550],
    [3518, 2413, 1],
    [2297, 3185, 3857],
    [3973, 1, 2171],
    [184, 2048, 2048],
    [332, 2048, 2048],
    [368, 2048, 2048],
    [1674, 2048, 2048],
    [2889, 2048, 2048],
    [3548, 2048, 2048],
    [2611, 2905, 1044],
    [4095, 2048, 2048],
];

const RGB_12: [[u16; 3]; 16] = [
    [0, 0, 0],
    [4095, 4095, 4095],
    [4094, 1, 0],
    [0, 4095, 1],
    [0, 1, 4094],
    [1, 4095, 4095],
    [4095, 2, 4095],
    [4095, 4095, 1],
    [184, 184, 184],
    [332, 332, 332],
    [368, 368, 368],
    [1674, 1674, 1674],
    [2889, 2889, 2889],
    [3548, 3548, 3548],
    [886, 2889, 3967],
    [4095, 4095, 4095],
];

#[test]
fn supported_curves_open_and_preserve_constant_luminance_planes() {
    for (name, bits, range, samples, expected_rgb) in [
        (
            "ffv1-bt2020-cl-10-tv-trc1.mkv",
            10,
            Range::Narrow,
            SAMPLES_10,
            RGB_10,
        ),
        (
            "ffv1-bt2020-cl-10-tv-trc14.mkv",
            10,
            Range::Narrow,
            SAMPLES_10,
            RGB_10,
        ),
        (
            "ffv1-bt2020-cl-12-pc-trc6.mkv",
            12,
            Range::Full,
            SAMPLES_12,
            RGB_12,
        ),
        (
            "ffv1-bt2020-cl-12-pc-trc15.mkv",
            12,
            Range::Full,
            SAMPLES_12,
            RGB_12,
        ),
    ] {
        let (frames, _) = decoded(name);
        assert_eq!(frames.len(), 3, "{name}");
        for (frame, pts) in frames.iter().zip([0, 40, 80]) {
            let timestamp = frame.timestamp();
            assert_eq!(timestamp.pts, pts, "{name}");
            assert_eq!(timestamp.time_base.numerator(), 1, "{name}");
            assert_eq!(timestamp.time_base.denominator(), 1000, "{name}");
            let format = frame.format();
            assert_eq!((format.width, format.height), (16, 8), "{name}");
            assert_eq!(format.bit_depth.bits(), bits, "{name}");
            assert_eq!(format.colour.primaries, Primaries::Bt2020, "{name}");
            assert_eq!(format.colour.transfer, Transfer::SdrVideo, "{name}");
            assert_eq!(format.colour.range, range, "{name}");
            assert_eq!(format.colour.matrix, Matrix::Bt2020Constant, "{name}");
            let (subsampling, planes): (_, [Vec<u16>; 3]) = match frame.pixels() {
                Pixels::PlanarYCbCr {
                    y,
                    cb,
                    cr,
                    subsampling,
                } => (*subsampling, [y.clone(), cb.clone(), cr.clone()]),
                Pixels::PlanarYCbCr8 {
                    y,
                    cb,
                    cr,
                    subsampling,
                } => (
                    *subsampling,
                    [
                        y.iter().copied().map(u16::from).collect(),
                        cb.iter().copied().map(u16::from).collect(),
                        cr.iter().copied().map(u16::from).collect(),
                    ],
                ),
                Pixels::PackedRgb(_) => panic!("{name}: expected planar YCbCr"),
            };
            assert_eq!(subsampling, ChromaSubsampling::Cs444, "{name}");
            for (plane, component) in planes.iter().zip(0..3) {
                assert_eq!(plane.len(), 128, "{name}");
                for row in plane.as_chunks::<16>().0 {
                    for (actual, expected) in row.iter().zip(samples) {
                        assert_eq!(*actual, expected[component], "{name}");
                    }
                }
            }
            let mut rgb = Vec::new();
            for row in 0..8 {
                rgb_row(frame, row, &mut rgb);
                assert_eq!(rgb, expected_rgb, "{name}: row {row}");
            }
        }
    }
}

#[test]
fn other_or_missing_curves_are_refused_before_the_first_frame() {
    for (name, tag) in [
        ("ffv1-bt2020-cl-10-tv-trc2.mkv", "not stated"),
        ("ffv1-bt2020-cl-10-tv-trc4.mkv", "bt470m"),
        ("ffv1-bt2020-cl-10-tv-trc5.mkv", "bt470bg"),
        ("ffv1-bt2020-cl-10-tv-trc7.mkv", "smpte240m"),
        ("ffv1-bt2020-cl-10-tv-trc16.mkv", "smpte2084"),
        ("ffv1-bt2020-cl-10-tv-trc18.mkv", "arib-std-b67"),
        ("ffv1-bt2020-cl-10-tv-trc13.mkv", "iec61966-2-1"),
    ] {
        let (count, error) = error_of(name);
        assert_eq!(count, 0, "{name}");
        assert_eq!(
            error,
            DecodeError::UnsupportedConstantLuminanceTransfer {
                tag: tag.to_owned()
            },
            "{name}",
        );
        assert_eq!(
            error.to_string(),
            format!(
                "cannot decode constant-luminance transfer \"{tag}\": expected bt709, smpte170m, bt2020-10 or bt2020-12"
            ),
            "{name}",
        );
    }
}
