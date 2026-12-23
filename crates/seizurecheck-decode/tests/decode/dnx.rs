//! `DNxHD` and `DNxHR` in MOV and MXF: what each file says about itself, the times of its frames,
//! and that flat pictures come out at the levels that went in. The command's verdicts on the two
//! files that flash are in `crates/seizurecheck-cli/tests/dnxhr.rs`.

use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::Pixels;
use seizurecheck_decode::{ColourTags, Rational};

use crate::{frames, not_read, once, open};

const MOV: &str = "mov,mp4,m4a,3gp,3g2,mj2";
const MXF: &str = "mxf";

const BT709: ColourDescription = ColourDescription {
    primaries: Primaries::Bt709,
    transfer: Transfer::SdrVideo,
    matrix: Matrix::Bt709,
    range: Range::Narrow,
};
const BT2020_PQ: ColourDescription = ColourDescription {
    primaries: Primaries::Bt2020,
    transfer: Transfer::Pq,
    matrix: Matrix::Bt2020NonConstant,
    range: Range::Narrow,
};

#[test]
fn a_dnxhd_or_dnxhr_file_states_its_format_and_the_times_of_its_frames() {
    let hd = (1920, 1080);
    let hr = (256, 120);
    for (name, container, size, pixel_format, bits, colour, count) in [
        ("dnxhd-1080-8.mov", MOV, hd, "yuv422p", 8, BT709, 2),
        ("dnxhd-1080-8.mxf", MXF, hd, "yuv422p", 8, BT709, 2),
        ("dnxhd-1080-8-op-atom.mxf", MXF, hd, "yuv422p", 8, BT709, 2),
        ("dnxhd-1080-10.mov", MOV, hd, "yuv422p10le", 10, BT709, 1),
        ("dnxhd-1080-10.mxf", MXF, hd, "yuv422p10le", 10, BT709, 1),
        ("dnxhr-sq.mov", MOV, hr, "yuv422p", 8, BT709, 3),
        ("dnxhr-sq.mxf", MXF, hr, "yuv422p", 8, BT709, 3),
        ("dnxhr-hqx.mov", MOV, hr, "yuv422p10le", 10, BT709, 3),
        ("dnxhr-hqx.mxf", MXF, hr, "yuv422p10le", 10, BT709, 3),
        ("dnxhr-lb-flash.mxf", MXF, hr, "yuv422p", 8, BT709, 30),
        (
            "dnxhr-hqx-flash-bt2020-pq.mov",
            MOV,
            hr,
            "yuv422p10le",
            10,
            BT2020_PQ,
            30,
        ),
    ] {
        let video = open(name, &once());
        let info = video.info();
        assert_eq!(
            (info.container.as_str(), info.codec.as_str()),
            (container, "dnxhd"),
            "{name}"
        );
        assert_eq!((info.format.width, info.format.height), size, "{name}");
        assert_eq!(info.pixel_format, pixel_format, "{name}");
        assert_eq!(info.format.bit_depth.bits(), bits, "{name}");
        assert_eq!(info.format.colour, colour, "{name}");
        assert_eq!(
            info.tagged,
            ColourTags {
                primaries: Some(colour.primaries),
                transfer: Some(colour.transfer),
                matrix: Some(colour.matrix),
                range: Some(colour.range),
            },
            "{name}"
        );
        // FFmpeg works out the average rate of an MXF file from three frames or more.
        assert_eq!(
            info.frame_rate,
            (container == MOV || count >= 3).then_some(Rational {
                numerator: 25,
                denominator: 1,
            }),
            "{name}"
        );
        // Frame n is shown n / 25 seconds after the first.
        let base = info.time_base;
        let ticks = i64::from(base.denominator() / (25 * base.numerator()));
        let times: Vec<i64> = video
            .map(|frame| frame.expect("a frame").timestamp().pts)
            .collect();
        let expected: Vec<i64> = (0..count).map(|frame| frame * ticks).collect();
        assert_eq!(times, expected, "{name}");
    }
}

#[test]
fn a_dnxhr_file_whose_frame_headers_name_another_matrix_than_its_container_is_not_read() {
    // Up to FFmpeg 9.1 the encoder writes BT.709 into the header of every frame, whatever the tags
    // are.
    assert_eq!(
        not_read("dnxhr-hqx-bt2020-pq-with-a-bt709-header.mov"),
        "the container states the colours with matrix bt2020nc and the stream with matrix bt709, \
         and players differ in which of the two they show. Give the container and the stream the \
         same colour tags"
    );
}

/// Up to `FFmpeg` 9.1 the decoder can take Y'CbCr for R'G'B' here and the reverse. Why:
/// `docs/adr/0485-dnxhd-and-dnxhr-with-whole-chroma-are-refused.md`.
#[test]
fn a_dnxhr_file_with_whole_chroma_does_not_open() {
    for name in ["dnxhr-444.mov", "dnxhr-444.mxf", "dnxhr-444-rgb.mov"] {
        assert_eq!(
            not_read(name),
            "DNxHD or DNxHR video with 4:4:4 chroma, whose Y'CbCr the decoder can take for \
             R'G'B' and the reverse, so a verdict could be about other colours. Export the video \
             from the program that made it in another format, such as ProRes 4444",
            "{name}"
        );
    }
}

#[test]
fn a_flat_dnxhr_picture_comes_out_at_the_level_that_went_in() {
    for (name, dark, light, neutral) in [
        ("dnxhr-lb-flash.mxf", 16, 235, 128),
        ("dnxhr-hqx-flash-bt2020-pq.mov", 414, 502, 512),
    ] {
        let changes = [2, 6, 10, 14, 18, 22, 26];
        for (index, frame) in frames(name, &once()).iter().enumerate() {
            let changes_so_far = changes.iter().filter(|&&at| at <= index).count();
            let level = if changes_so_far % 2 == 0 { dark } else { light };
            let flat = match frame.pixels() {
                Pixels::PlanarYCbCr { y, cb, cr, .. } => {
                    y.iter().all(|&sample| sample == level)
                        && cb.iter().chain(cr).all(|&sample| sample == neutral)
                }
                Pixels::PlanarYCbCr8 { y, cb, cr, .. } => {
                    y.iter().all(|&sample| u16::from(sample) == level)
                        && cb
                            .iter()
                            .chain(cr)
                            .all(|&sample| u16::from(sample) == neutral)
                }
                Pixels::PackedRgb(_) => panic!("{name} gives RGB"),
            };
            assert!(flat, "{name}, frame {index}");
        }
    }
}
