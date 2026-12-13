//! Chroma layouts arrive as their stored samples, without resampling.

use seizurecheck_core::colour::Matrix;
use seizurecheck_core::conversion::rgb_row;
use seizurecheck_core::frame::{ChromaSubsampling, Pixels};

#[test]
fn the_three_previously_refused_chroma_fixtures_decode() {
    // Literal planes from the original fixture packets, extracted with FFmpeg 8.1.3 stream copy.
    // The decoder under test is not the source of these values.
    let cases: &[(&str, ChromaSubsampling, &[u16], &[u16])] = &[
        (
            "yuv411p",
            ChromaSubsampling::Cs411,
            &[
                118, 192, 59, 124, 133, 197, 55, 108, 133, 197, 55, 108, 133, 197, 55, 108, 133,
                197, 55, 108, 133, 197, 55, 108, 50, 73, 202, 187, 50, 73, 202, 187,
            ],
            &[
                185, 179, 90, 116, 139, 166, 103, 164, 139, 166, 103, 164, 139, 166, 103, 164, 139,
                166, 103, 164, 139, 166, 103, 164, 186, 48, 72, 205, 186, 48, 72, 205,
            ],
        ),
        (
            "yuv410p",
            ChromaSubsampling::Cs410,
            &[130, 196, 56, 111, 92, 135, 128, 147],
            &[148, 169, 101, 155, 162, 107, 87, 185],
        ),
        (
            "yuv440p",
            ChromaSubsampling::Cs440,
            &[
                128, 128, 90, 126, 202, 202, 240, 240, 16, 16, 54, 54, 90, 130, 128, 128, 128, 128,
                90, 169, 202, 202, 240, 240, 16, 16, 54, 54, 90, 87, 128, 128, 125, 123, 86, 155,
                189, 190, 228, 231, 27, 29, 67, 68, 100, 99, 131, 128, 93, 67, 39, 32, 48, 61, 94,
                133, 154, 180, 209, 221, 211, 198, 171, 132,
            ],
            &[
                128, 128, 240, 134, 222, 222, 110, 110, 146, 146, 34, 34, 240, 122, 128, 128, 128,
                128, 240, 7, 222, 222, 110, 110, 146, 146, 34, 34, 240, 249, 128, 128, 137, 134,
                235, 25, 212, 209, 104, 103, 136, 139, 38, 41, 234, 238, 135, 136, 231, 199, 175,
                123, 100, 61, 36, 29, 26, 59, 83, 117, 172, 211, 219, 225,
            ],
        ),
    ];
    for &(name, expected, cb, cr) in cases {
        let (frames, _) = crate::decoded(&format!("unsupported-{name}.nut"));
        assert_eq!(frames.len(), 1, "{name}");
        assert_eq!(
            (frames[0].format().width, frames[0].format().height),
            (16, 8)
        );
        let (subsampling, y, blue_chroma, red_chroma): (_, Vec<u16>, Vec<u16>, Vec<u16>) =
            match frames[0].pixels() {
                Pixels::PlanarYCbCr {
                    subsampling,
                    y,
                    cb,
                    cr,
                } => (*subsampling, y.clone(), cb.clone(), cr.clone()),
                Pixels::PlanarYCbCr8 {
                    subsampling,
                    y,
                    cb,
                    cr,
                } => (
                    *subsampling,
                    y.iter().copied().map(u16::from).collect(),
                    cb.iter().copied().map(u16::from).collect(),
                    cr.iter().copied().map(u16::from).collect(),
                ),
                Pixels::PackedRgb(_) => panic!("{name} must remain planar Y'CbCr"),
            };
        assert_eq!(subsampling, expected);
        assert_eq!(blue_chroma.as_slice(), cb);
        assert_eq!(red_chroma.as_slice(), cr);
        assert_eq!(
            &y[..16],
            &[
                16, 16, 81, 81, 106, 106, 41, 41, 210, 210, 145, 145, 81, 170, 235, 235
            ]
        );
        assert_eq!(
            &y[112..],
            &[
                81, 130, 178, 202, 177, 153, 151, 160, 170, 121, 73, 49, 74, 98, 100, 91
            ]
        );
    }
}

#[test]
fn odd_dimensions_keep_partial_chroma_blocks_and_their_sample_positions() {
    struct Case {
        name: &'static str,
        subsampling: ChromaSubsampling,
        cb: &'static [u16],
        cr: &'static [u16],
        red: [bool; 6],
    }
    let cases = [
        Case {
            name: "yuv411p",
            subsampling: ChromaSubsampling::Cs411,
            cb: &[102, 128, 128, 102, 102, 128, 128, 102, 102, 128],
            cr: &[240, 128, 128, 240, 240, 128, 128, 240, 240, 128],
            red: [true, false, false, true, false, true],
        },
        Case {
            name: "yuv410p",
            subsampling: ChromaSubsampling::Cs410,
            cb: &[102, 128, 128, 102],
            cr: &[240, 128, 128, 240],
            red: [true, false, true, false, true, true],
        },
        Case {
            name: "yuv440p",
            subsampling: ChromaSubsampling::Cs440,
            cb: &[
                102, 128, 102, 128, 102, 128, 102, 128, 102, 128, 102, 128, 102, 128, 102,
            ],
            cr: &[
                240, 128, 240, 128, 240, 128, 240, 128, 240, 128, 240, 128, 240, 128, 240,
            ],
            red: [true, true, true, true, true, false],
        },
    ];
    for Case {
        name,
        subsampling,
        cb,
        cr,
        red,
    } in cases
    {
        let (frames, _) = crate::decoded(&format!("chroma-{name}-odd.nut"));
        assert_eq!(frames.len(), 1);
        let frame = &frames[0];
        assert_eq!((frame.format().width, frame.format().height), (5, 5));
        assert_eq!(
            frame.pixels(),
            &Pixels::PlanarYCbCr8 {
                subsampling,
                y: vec![63_u8; 25],
                cb: cb.iter().map(|&v| u8::try_from(v).unwrap()).collect(),
                cr: cr.iter().map(|&v| u8::try_from(v).unwrap()).collect(),
            }
        );
        // Raw NUT leaves the matrix unstated. The small-picture fallback is BT.601.
        assert_eq!(frame.format().colour.matrix, Matrix::Bt601);
        // Exact BT.601 fractions give [217, 0, 18] for [63, 102, 240] at narrow range.
        // Deliberately written coordinates cross both block edges and the final partial block.
        for ((x, y), red) in [(0, 0), (4, 0), (0, 1), (0, 4), (4, 4), (1, 0)]
            .into_iter()
            .zip(red)
        {
            let mut row = Vec::new();
            rgb_row(frame, y, &mut row);
            assert_eq!(
                row[x],
                if red { [217, 0, 18] } else { [63, 63, 63] },
                "{name} ({x}, {y})"
            );
        }
    }
}

#[test]
fn packed_411_with_nonuniform_luma_steps_remains_refused() {
    let error =
        seizurecheck_decode::VideoFile::open(crate::fixture("unsupported-packed-uyyvyy411.nut"))
            .err();
    assert_eq!(
        error,
        Some(seizurecheck_decode::DecodeError::UnsupportedPixelFormat {
            format: "uyyvyy411".to_owned(),
            reason: "packed 4:1:1 whose luma samples do not have a constant byte step",
        })
    );
}
