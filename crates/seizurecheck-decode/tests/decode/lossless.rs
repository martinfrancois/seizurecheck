//! Every sample of the fixtures that lose nothing: the decoded frames must equal the frames
//! `seizurecheck-testgen` renders from the definition the fixtures were encoded from.

use seizurecheck_core::frame::{Frame, Pixels};

use crate::support::pattern;
use crate::support::rawformat::{self, Backdrop, Family, Picture, RawFormat};
use crate::{frames, once};

/// A fixture and what it was encoded from.
struct Fixture {
    file: String,
    /// The raw pixel format of the source, by FFmpeg's name.
    format: &'static str,
    width: u32,
    height: u32,
    frames: usize,
    /// Whether a grey picture arrives as equal R', G' and B', as the PNG family stores it.
    grey_is_rgb: bool,
}

fn fixture(file: &str, format: &'static str) -> Fixture {
    Fixture {
        file: file.to_owned(),
        format,
        width: pattern::WIDTH,
        height: pattern::HEIGHT,
        frames: 3,
        grey_is_rgb: false,
    }
}

fn sized(file: &str, format: &'static str, width: u32, height: u32) -> Fixture {
    Fixture {
        width,
        height,
        ..fixture(file, format)
    }
}

fn long(file: &str, format: &'static str, frames: usize) -> Fixture {
    Fixture {
        frames,
        ..fixture(file, format)
    }
}

/// What a fully transparent pixel becomes on the default backdrop, which is white.
///
/// White is the highest code value of a full-range signal and 235 of an 8-bit narrow-range one,
/// which a Y'CbCr file without a range tag is read as. Cb and Cr without colour sit in the
/// middle of the code values.
fn white(format: &RawFormat, grey_is_rgb: bool) -> Backdrop {
    let (full_range_white, narrow_range_white, neutral) = match format.bit_depth {
        8 => (255, 235, 128),
        10 => (1023, 940, 512),
        12 => (4095, 3760, 2048),
        16 => (65_535, 60_160, 32_768),
        depth => panic!("no fixture with opacity has {depth} bits"),
    };
    Backdrop {
        level: if format.family == Family::Rgb || grey_is_rgb {
            full_range_white
        } else {
            narrow_range_white
        },
        neutral,
    }
}

/// The frames a fixture must decode to.
fn expected(fixture: &Fixture) -> Vec<Pixels> {
    let format = rawformat::format(fixture.format);
    let rendered: Vec<Vec<u16>> =
        pattern::definition(fixture.width, fixture.height, format.bit_depth)
            .frames()
            .expect("the definition is valid")
            .map(|frame| pattern::samples(&frame))
            .collect();
    (0..fixture.frames)
        .map(|index| {
            let picture = Picture {
                width: fixture.width,
                height: fixture.height,
                index,
                samples: &rendered[index % rendered.len()],
            };
            let pixels = rawformat::decoded(format, &picture, white(format, fixture.grey_is_rgb));
            match pixels {
                Pixels::PlanarYCbCr { y, .. } if fixture.grey_is_rgb => {
                    Pixels::PackedRgb(y.iter().flat_map(|&sample| [sample; 3]).collect())
                }
                pixels => pixels,
            }
        })
        .collect()
}

fn same_pixels(actual: &Pixels, expected: &Pixels) -> bool {
    match (actual, expected) {
        (Pixels::PackedRgb(a), Pixels::PackedRgb(b)) => a == b,
        (
            Pixels::PlanarYCbCr {
                subsampling: sa,
                y: ya,
                cb: cba,
                cr: cra,
            },
            Pixels::PlanarYCbCr {
                subsampling: sb,
                y: yb,
                cb: cbb,
                cr: crb,
            },
        ) => sa == sb && ya == yb && cba == cbb && cra == crb,
        (
            Pixels::PlanarYCbCr8 {
                subsampling: sa,
                y: ya,
                cb: cba,
                cr: cra,
            },
            Pixels::PlanarYCbCr {
                subsampling: sb,
                y: yb,
                cb: cbb,
                cr: crb,
            },
        ) => {
            sa == sb
                && ya.len() == yb.len()
                && cba.len() == cbb.len()
                && cra.len() == crb.len()
                && ya.iter().zip(yb).all(|(&a, &b)| u16::from(a) == b)
                && cba.iter().zip(cbb).all(|(&a, &b)| u16::from(a) == b)
                && cra.iter().zip(crb).all(|(&a, &b)| u16::from(a) == b)
        }
        _ => false,
    }
}

fn check(fixture: &Fixture) {
    let decoded = frames(&fixture.file, &once());
    let expected = expected(fixture);
    assert_eq!(
        decoded.len(),
        expected.len(),
        "{} has another number of frames",
        fixture.file
    );
    for (index, (frame, expected)) in decoded.iter().zip(&expected).enumerate() {
        assert!(
            same_pixels(frame.pixels(), expected),
            "frame {index} of {} differs:\n  decoded  {:?}\n  expected {expected:?}",
            fixture.file,
            frame.pixels()
        );
    }
}

/// The raw formats no container holds as raw video. Their fixtures are PNG pictures.
const NOT_RAW: [&str; 1] = ["ya16be"];

#[test]
fn display_p3_preserves_every_source_sample() {
    check(&long("ffv1-unsupported-primaries.mkv", "yuv420p", 1));
}

#[test]
fn every_pixel_format_is_read_sample_for_sample() {
    for format in rawformat::FORMATS {
        if NOT_RAW.contains(&format.name) {
            continue;
        }
        check(&fixture(&format!("raw-{}.nut", format.name), format.name));
    }
}

#[test]
fn chroma_planes_of_odd_sizes_round_up() {
    for format in ["yuv420p", "nv12", "yuv422p10le", "yuva420p"] {
        check(&sized(
            &format!("raw-{format}-odd.nut"),
            format,
            pattern::ODD_WIDTH,
            pattern::ODD_HEIGHT,
        ));
    }
}

#[test]
fn lossless_h264_hevc_vp9_and_av1_decode_to_the_source() {
    let fixtures = [
        // B-frames: the frames are stored in another order than they are shown in.
        long("h264-420-8-bt709.mp4", "yuv420p", 9),
        fixture("h264-420-8-full-range.mp4", "yuv420p"),
        fixture("h264-444-8.mkv", "yuv444p"),
        fixture("h264-420-10.mkv", "yuv420p10le"),
        sized("hevc-420-10-bt2020-pq.mkv", "yuv420p10le", 64, 32),
        // The base layer of a Dolby Vision file is decoded as the stream it is.
        sized("dolby-vision-profile-8-hdr10.hevc", "yuv420p10le", 64, 32),
        sized("dolby-vision-profile-8-hdr10.mp4", "yuv420p10le", 64, 32),
        sized("dolby-vision-profile-8-hdr10.mkv", "yuv420p10le", 64, 32),
        sized(
            "dolby-vision-profile-7-in-two-tracks.mp4",
            "yuv420p10le",
            64,
            32,
        ),
        sized(
            "dolby-vision-profile-7-base-layer-track-first.mkv",
            "yuv420p10le",
            64,
            32,
        ),
        sized(
            "dolby-vision-profile-7-in-one-track.mkv",
            "yuv420p10le",
            64,
            32,
        ),
        fixture("vp9-420-8.webm", "yuv420p"),
        // Opaque pictures under a track that states transparency, and the colour planes of the
        // source with opacity beside a block addition that is no alpha picture.
        fixture("vp9-alpha-stated-without-alpha.webm", "yuv420p"),
        fixture("vp9-block-addition-2.webm", "yuv420p"),
        fixture("vp9-444-10.webm", "yuv444p10le"),
        sized("av1-420-8.mp4", "yuv420p", 64, 32),
        sized("av1-420-10.mp4", "yuv420p10le", 64, 32),
        sized("avif-444-8.avif", "yuv444p", 64, 32),
        // The same codecs without a container, and in containers of their own.
        sized("hevc-bare.hevc", "yuv420p", 64, 32),
        sized("av1-bare.obu", "yuv420p", 64, 32),
        sized("av1.ivf", "yuv420p", 64, 32),
        fixture("h264.flv", "yuv420p"),
    ];
    fixtures.iter().for_each(check);
}

#[test]
fn h264_in_mxf_decodes_to_the_source_beside_each_set_ffmpeg_makes_up() {
    // FFmpeg's MXF reader makes up a sequence parameter set for an H.264 stream of each of these
    // widths, one for progressive and one for interlaced files at 1920 and 1440. The frames are
    // decoded with the stream's own sets. Why:
    // `docs/adr/0340-a-sequence-parameter-set-ffmpeg-made-up-counts-only-once-a-slice-uses-it.md`.
    let fixtures = [
        sized("h264-in-mxf-1920-wide.mxf", "yuv420p", 1920, 32),
        sized("h264-in-mxf-1920-wide-interlaced.mxf", "yuv420p", 1920, 32),
        sized("h264-in-mxf-1440-wide.mxf", "yuv420p", 1440, 32),
        sized("h264-in-mxf-1440-wide-interlaced.mxf", "yuv420p", 1440, 32),
        sized("h264-in-mxf-1280-wide.mxf", "yuv420p", 1280, 32),
        sized("h264-in-mxf-960-wide.mxf", "yuv420p", 960, 32),
    ];
    fixtures.iter().for_each(check);
}

#[test]
fn raw_video_in_avi_whose_indexes_list_the_chunks_ffmpeg_reads_decodes_to_the_source() {
    // Two indexes that list the same chunks, a file FFmpeg reads in the order of its index,
    // offsets of idx1 that count from the start of the file, as both FFmpeg and VLC take them,
    // the video as the second stream, after audio, and files without an index whose header RIFF
    // gives a size of 0, which FFmpeg takes for no size, or a size that with the header's 8 bytes
    // is as long as a chunk, which FFmpeg takes whole from a pipe as well.
    for file in [
        "raw-in-avi.avi",
        "raw-in-avi-with-two-indexes.avi",
        "raw-in-avi-read-by-its-index.avi",
        "raw-in-avi-whose-idx1-offsets-count-from-the-start-of-the-file.avi",
        "raw-in-avi-after-audio.avi",
        "raw-in-avi-without-an-index-whose-riff-size-is-0.avi",
        "raw-in-avi-without-an-index-whose-riff-size-is-a-chunk-less-8-bytes.avi",
    ] {
        check(&Fixture {
            frames: 9,
            ..sized(file, "yuv420p", 64, 32)
        });
    }
}

#[test]
fn both_halves_of_a_stream_whose_parameter_sets_change_decode_to_the_source() {
    // Five frames of the source, encoded twice. The second half has frame numbers of four
    // bits where the first has five, and only a second configuration record says so.
    let file = "h264-new-parameter-sets.flv";
    let half = expected(&Fixture {
        frames: 5,
        ..sized(file, "yuv420p", 64, 32)
    });
    let decoded = frames(file, &once());
    assert_eq!(decoded.len(), 10);
    for (index, frame) in decoded.iter().enumerate() {
        assert!(
            same_pixels(frame.pixels(), &half[index % half.len()]),
            "frame {index} differs"
        );
    }
}

#[test]
fn ffv1_decodes_to_the_source_at_every_depth_and_chroma_layout() {
    let fixtures = [
        fixture("ffv1-420-8-bt601-625.mkv", "yuv420p"),
        fixture("ffv1-420-8-bt601-525.mkv", "yuv420p"),
        fixture("ffv1-420-8-srgb-transfer.mkv", "yuv420p"),
        fixture("ffv1-422-10-bt2020-sdr.mkv", "yuv422p10le"),
        fixture("ffv1-444-12-bt2020-hlg.mkv", "yuv444p12le"),
        fixture("ffv1-420-16.mkv", "yuv420p16le"),
        fixture("ffv1-gbrp-10.mkv", "gbrp10le"),
        fixture("ffv1-gray-8.mkv", "gray"),
        sized("ffv1-untagged-576-lines.mkv", "yuv420p", 16, 576),
        sized("ffv1-untagged-577-lines.mkv", "yuv420p", 16, 577),
        sized("two-video-streams.mkv", "yuv420p", 64, 32),
    ];
    fixtures.iter().for_each(check);
}

#[test]
fn the_timing_and_geometry_fixtures_decode_to_the_source() {
    let fixtures = [
        long("h264-ntsc-1ms.mkv", "yuv420p", 9),
        long("h264-ntsc.mp4", "yuv420p", 9),
        long("h264-vfr.mkv", "yuv420p", 5),
        long("h264-no-timestamps.h264", "yuv420p", 9),
        // Neither the rotation nor the pixel shape the file states changes a sample.
        fixture("h264-rotated-90-sar-4-3.mp4", "yuv420p"),
    ];
    fixtures.iter().for_each(check);
}

#[test]
fn images_decode_to_the_source_on_a_white_backdrop() {
    let grey = |file, format| Fixture {
        grey_is_rgb: true,
        ..fixture(file, format)
    };
    let fixtures = [
        fixture("apng-rgb-8.apng", "rgb24"),
        fixture("apng-cicp-and-gama.apng", "rgb24"),
        fixture("apng-display-p3-and-gama.apng", "rgb24"),
        fixture("apng-gama-of-1-over-2.2.apng", "rgb24"),
        fixture("apng-gama-of-zero.apng", "rgb24"),
        fixture("apng-rgb-16.apng", "rgb48be"),
        fixture("apng-rgba-8.apng", "rgba"),
        fixture(
            "apng-with-a-text-chunk-longer-than-ffmpeg-probes.apng",
            "rgba",
        ),
        fixture(
            "apng-with-a-text-chunk-longer-than-ffmpeg-probes-written-twice.apng",
            "rgba",
        ),
        grey("apng-gray-8.apng", "gray"),
        grey("apng-graya-16.apng", "ya16be"),
        fixture("webp-rgba.webp", "rgba"),
        fixture("gif-transparent.gif", "pal8"),
        long("gif-one-frame.gif", "pal8", 1),
        // Single pictures of the same two codecs.
        long("still.png", "rgb24", 1),
        long("still.webp", "rgba", 1),
    ];
    fixtures.iter().for_each(check);
}

#[test]
fn fcc_preserves_every_source_sample() {
    check(&long("ffv1-fcc-narrow.mkv", "yuv420p", 1));
    check(&long("ffv1-fcc-full.mkv", "yuv444p", 1));
}

/// Where the planes the decoder fills last are in memory, and how many bytes one of them takes.
fn last_planes(pixels: &Pixels) -> (Vec<usize>, usize) {
    match pixels {
        Pixels::PackedRgb(samples) => (vec![samples.as_ptr() as usize], 2 * samples.capacity()),
        Pixels::PlanarYCbCr { cb, cr, .. } => (
            vec![cb.as_ptr() as usize, cr.as_ptr() as usize],
            2 * cb.capacity(),
        ),
        Pixels::PlanarYCbCr8 { cb, cr, .. } => (
            vec![cb.as_ptr() as usize, cr.as_ptr() as usize],
            cb.capacity(),
        ),
    }
}

/// Drops `frame` and gives the addresses of its planes. It also takes memory of their size, so that
/// an allocation cannot get the same addresses by chance.
fn drop_and_occupy(frame: Frame) -> (Vec<usize>, Vec<Vec<u8>>) {
    let (planes, bytes) = last_planes(frame.pixels());
    drop(frame);
    (planes, (0..64).map(|_| Vec::with_capacity(bytes)).collect())
}

#[test]
fn a_dropped_frame_leaves_its_planes_to_the_next_frame_and_to_another_reader() {
    for name in [
        "apng-gray-8.apng",
        "apng-graya-16.apng",
        "ffv1-gray-8.mkv",
        "h264-420-8-full-range.mp4",
    ] {
        let options = once();
        let stored = frames(name, &once());
        let mut video = crate::open(name, &options);
        let first = video.next().unwrap().unwrap();
        let (returned, _occupied) = drop_and_occupy(first);
        let second = video.next().unwrap().unwrap();
        assert_eq!(second.pixels(), stored[1].pixels(), "{name}");
        for plane in last_planes(second.pixels()).0 {
            assert!(
                returned.contains(&plane),
                "new memory for frame 2 of {name}"
            );
        }

        drop(video);
        let (returned, _occupied) = drop_and_occupy(second);
        let again = crate::open(name, &options.clone()).next().unwrap().unwrap();
        assert_eq!(again.pixels(), stored[0].pixels(), "{name}");
        for plane in last_planes(again.pixels()).0 {
            assert!(
                returned.contains(&plane),
                "new memory for another reader of {name}"
            );
        }
    }
}
