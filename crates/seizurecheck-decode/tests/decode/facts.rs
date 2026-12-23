//! What a file says about itself, and how its colour tags are read.

use std::num::NonZeroU32;
use std::time::Duration;

use seizurecheck_core::colour::{ColourDescription, Matrix, PngGamma, Primaries, Range, Transfer};
use seizurecheck_core::frame::{BitDepth, FieldOrder, FrameFormat, Pixels, TimeBase};
use seizurecheck_decode::{
    ColourTags, Crop, DecodeError, DisplayMatrix, Options, Orientation, PlayCount, Rational,
    StartTimecode, TimecodeSource, VideoFile, VideoInfo,
};

use crate::{fixture, frames, once, open};

fn info(name: &str) -> VideoInfo {
    open(name, &once()).info().clone()
}

fn colour(
    primaries: Primaries,
    transfer: Transfer,
    matrix: Matrix,
    range: Range,
) -> ColourDescription {
    ColourDescription {
        primaries,
        transfer,
        matrix,
        range,
    }
}

/// The tags of a file that states all four properties.
fn all_stated(colour: ColourDescription) -> ColourTags {
    ColourTags {
        primaries: Some(colour.primaries),
        transfer: Some(colour.transfer),
        matrix: Some(colour.matrix),
        range: Some(colour.range),
    }
}

const BT709_VIDEO: ColourDescription = ColourDescription {
    primaries: Primaries::Bt709,
    transfer: Transfer::SdrVideo,
    matrix: Matrix::Bt709,
    range: Range::Narrow,
};

#[test]
fn an_mp4_file_reports_its_container_stream_and_frame_format() {
    assert_eq!(
        info("h264-420-8-bt709.mp4"),
        VideoInfo {
            container: "mov,mp4,m4a,3gp,3g2,mj2".to_owned(),
            codec: "h264".to_owned(),
            pixel_format: "yuv420p".to_owned(),
            stream: 0,
            video_streams: 1,
            format: FrameFormat {
                width: 16,
                height: 8,
                bit_depth: BitDepth::new(8).unwrap(),
                colour: BT709_VIDEO,
                field_order: FieldOrder::Progressive,
            },
            tagged: all_stated(BT709_VIDEO),
            png_gamma_tag: None,
            avc_intra_without_parameter_sets: false,
            // 25 frames per second in the 12,800 ticks per second the encoder chose.
            time_base: TimeBase::new(1, 12_800).unwrap(),
            frame_rate: Some(Rational {
                numerator: 25,
                denominator: 1
            }),
            duration: Some(Duration::from_millis(360)),
            frame_count: Some(9),
            stated_field_order: Some(FieldOrder::Progressive),
            sample_aspect_ratio: None,
            pixel_shape_in_a_picture_header: false,
            display_matrix: None,
            container_crop: None,
            animated_image: false,
            play_count: None,
            start_timecode: None,
        }
    );
}

/// The container states the timecode of the first frame in a tag that `ffprobe` shows: on the
/// file for MXF, on the video stream and the `tmcd` track for MOV. A transport stream states it
/// only in the group of pictures header of its MPEG-2 video, which the first frame carries.
#[test]
fn a_file_states_the_timecode_of_its_first_frame_in_its_container_or_its_stream() {
    let stated = |text: &str, source| {
        Some(StartTimecode {
            text: text.to_owned(),
            source,
        })
    };
    for (name, timecode) in [
        ("timecode-10h-flash.mxf", "10:00:00:00"),
        ("timecode-10h-flash.mov", "10:00:00:00"),
        ("timecode-drop-frame-flash.mov", "00:00:59;00"),
        ("sample-table-beside-timecode-and-audio.mov", "10:00:00:00"),
    ] {
        assert_eq!(
            info(name).start_timecode,
            stated(timecode, TimecodeSource::Container),
            "{name}"
        );
    }
    assert_eq!(
        info("timecode-gop-flash.ts").start_timecode,
        stated("10:00:00:00", TimecodeSource::Stream)
    );
    // A group of pictures header before every frame: FFmpeg has read the second group's header
    // by the time it gives the first frame, so the time code comes from the first header the
    // stream holds.
    for name in [
        "mpeg2-field-pictures-field-patch-tff.ts",
        "mpeg2-field-pictures-field-patch-bff.ts",
    ] {
        assert_eq!(
            info(name).start_timecode,
            stated("00:00:00:00", TimecodeSource::Stream),
            "{name}"
        );
    }
    // The stream's first group header, at 00:00:00:00, stands before I0, which the MP4 edit list
    // leaves out. The first frame shown is B1, and nothing states its time code.
    assert_eq!(
        info("mpeg2-edit-list-starting-at-a-b-picture-after-its-i-picture.mp4").start_timecode,
        None
    );
    assert_eq!(info("h264-420-8-bt709.mp4").start_timecode, None);
}

#[test]
fn every_frame_carries_the_format_of_the_info() {
    let video = open("h264-420-10.mkv", &once());
    let format = video.info().format;
    assert_eq!(format.bit_depth, BitDepth::new(10).unwrap());
    for frame in video {
        assert_eq!(*frame.unwrap().format(), format);
    }
}

#[test]
fn stated_colour_tags_are_taken_as_stated() {
    let cases = [
        (
            "ffv1-420-8-bt601-625.mkv",
            colour(
                Primaries::Bt601Line625,
                Transfer::Gamma28,
                Matrix::Bt601,
                Range::Narrow,
            ),
        ),
        (
            "ffv1-420-8-bt601-525.mkv",
            colour(
                Primaries::Bt601Line525,
                Transfer::SdrVideo,
                Matrix::Bt601,
                Range::Narrow,
            ),
        ),
        (
            "ffv1-422-10-bt2020-sdr.mkv",
            colour(
                Primaries::Bt2020,
                Transfer::SdrVideo,
                Matrix::Bt2020NonConstant,
                Range::Narrow,
            ),
        ),
        (
            "ffv1-444-12-bt2020-hlg.mkv",
            colour(
                Primaries::Bt2020,
                Transfer::Hlg,
                Matrix::Bt2020NonConstant,
                Range::Narrow,
            ),
        ),
        (
            "hevc-420-10-bt2020-pq.mkv",
            colour(
                Primaries::Bt2020,
                Transfer::Pq,
                Matrix::Bt2020NonConstant,
                Range::Narrow,
            ),
        ),
        (
            "ffv1-420-8-srgb-transfer.mkv",
            colour(
                Primaries::Bt709,
                Transfer::Srgb,
                Matrix::Bt709,
                Range::Narrow,
            ),
        ),
        (
            "h264-420-8-full-range.mp4",
            colour(
                Primaries::Bt709,
                Transfer::SdrVideo,
                Matrix::Bt709,
                Range::Full,
            ),
        ),
        ("vp9-420-8.webm", BT709_VIDEO),
        ("av1-420-8.mp4", BT709_VIDEO),
        ("prores-422-10.mov", BT709_VIDEO),
        ("mpeg2-interlaced-tff.ts", BT709_VIDEO),
    ];
    for (name, expected) in cases {
        let info = info(name);
        assert_eq!(info.format.colour, expected, "{name}");
        assert_eq!(info.tagged, all_stated(expected), "{name}");
    }
}

/// FFmpeg's PNG encoder writes transfer code 4, the display gamma of 2.2 of BT.470 System M, as
/// a `cICP` chunk and a `gAMA` chunk of 1 / 2.2. It is not grouped with the television curves:
/// docs/adr/0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md.
#[test]
fn a_stated_display_gamma_of_2_2_is_taken_as_stated() {
    let info = info("colour-chunks-twice.mkv");
    assert_eq!(
        info.format.colour,
        colour(
            Primaries::Bt709,
            Transfer::Gamma22,
            Matrix::Identity,
            Range::Full
        )
    );
    assert_eq!(info.tagged.transfer, Some(Transfer::Gamma22));
}

/// The transfer function of a PNG that states the gamma `scaled`.
fn png_gamma(scaled: u32) -> Transfer {
    Transfer::PngGamma(PngGamma::new(scaled).expect("a gamma"))
}

/// A `gAMA` chunk of 45,455 that stands alone states that gamma, and no primaries. FFmpeg's
/// decoder gives it transfer code 4, which the decoder reports beside it. Why:
/// docs/adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md.
#[test]
fn a_gama_chunk_of_1_over_2_2_alone_states_that_gamma_and_ffmpeg_tags_a_display_gamma_of_2_2() {
    let info = info("apng-gama-of-1-over-2.2.apng");
    assert_eq!(
        info.format.colour,
        colour(
            Primaries::Bt709,
            png_gamma(45_455),
            Matrix::Identity,
            Range::Full
        )
    );
    assert_eq!(info.tagged.transfer, Some(png_gamma(45_455)));
    assert_eq!(info.png_gamma_tag, Some(Transfer::Gamma22));
    assert_eq!(info.tagged.primaries, None);
    assert_eq!(frames("apng-gama-of-1-over-2.2.apng", &once()).len(), 3);
}

/// FFmpeg names no transfer function for a `gAMA` chunk of 55,556, which is 1 / 1.8, and hands
/// on the frames as if the file stated none. The frames carry the stated gamma: in an animated
/// PNG with the chunk before its first `fcTL` chunk, in one with the chunk after it, and in a
/// still picture.
#[test]
fn a_png_that_states_a_gamma_ffmpeg_names_no_transfer_function_for_is_read_with_it() {
    for (name, count) in [
        ("apng-gama-of-1-over-1.8.apng", 3),
        ("apng-gama-of-1-over-1.8-after-the-first-fctl-chunk.apng", 3),
        ("png-gama-of-1-over-1.8.png", 1),
    ] {
        let info = info(name);
        assert_eq!(info.format.colour.transfer, png_gamma(55_556), "{name}");
        assert_eq!(info.tagged.transfer, Some(png_gamma(55_556)), "{name}");
        assert_eq!(info.png_gamma_tag, None, "{name}");
        let frames = frames(name, &once());
        assert_eq!(frames.len(), count, "{name}");
        assert!(
            frames
                .iter()
                .all(|frame| frame.format().colour.transfer == png_gamma(55_556)),
            "{name}"
        );
    }
}

/// The command measures a file that states a display gamma on a television as well, by giving
/// its frames the transfer function of SDR video. What the file states stays as it is.
#[test]
fn the_options_give_the_frames_another_transfer_function_and_keep_the_stated_one() {
    let options = Options {
        transfer: Some(Transfer::SdrVideo),
        ..once()
    };
    let video = open("apng-gama-of-1-over-2.2.apng", &options);

    assert_eq!(video.info().format.colour.transfer, Transfer::SdrVideo);
    assert_eq!(video.info().tagged.transfer, Some(png_gamma(45_455)));
    assert_eq!(video.info().png_gamma_tag, Some(Transfer::Gamma22));
    let frames = frames("apng-gama-of-1-over-2.2.apng", &options);
    assert_eq!(frames.len(), 3);
    assert!(
        frames
            .iter()
            .all(|frame| frame.format().colour.transfer == Transfer::SdrVideo)
    );
}

/// Both headers state the sRGB curve before a gamma of 2.2. FFmpeg keeps the gamma
/// after the first frame and drops the chunks that took precedence over it.
#[test]
fn every_frame_of_an_animated_png_keeps_the_header_colours() {
    for (name, primaries) in [
        ("apng-cicp-and-gama.apng", Primaries::Bt709),
        ("apng-display-p3-and-gama.apng", Primaries::P3D65),
    ] {
        let expected = colour(primaries, Transfer::Srgb, Matrix::Identity, Range::Full);
        assert_eq!(info(name).tagged, all_stated(expected), "{name}");
        let pictures = frames(name, &once());
        assert_eq!(pictures.len(), 3, "{name}");
        for frame in pictures {
            assert_eq!(frame.format().colour, expected, "{name}");
        }
    }
}

/// A `gAMA` chunk of 0 states no gamma, so the file is read as `apng-rgb-8.apng`, the same
/// file without the chunk.
#[test]
fn a_gama_chunk_of_zero_states_no_transfer_function() {
    let info = info("apng-gama-of-zero.apng");
    assert_eq!(
        info.format.colour,
        colour(
            Primaries::Bt709,
            Transfer::Srgb,
            Matrix::Identity,
            Range::Full
        )
    );
    assert_eq!(info.tagged.transfer, None);
    assert_eq!(frames("apng-gama-of-zero.apng", &once()).len(), 3);
}

#[test]
fn a_ycbcr_file_without_tags_is_read_by_its_height() {
    // 576 lines: the BT.601 matrix, and the primaries of the 625-line system that has this
    // height.
    let info576 = info("ffv1-untagged-576-lines.mkv");
    assert_eq!(
        info576.format.colour,
        colour(
            Primaries::Bt601Line625,
            Transfer::SdrVideo,
            Matrix::Bt601,
            Range::Narrow
        )
    );
    // 577 lines: BT.709.
    let info577 = info("ffv1-untagged-577-lines.mkv");
    assert_eq!(info577.format.colour, BT709_VIDEO);
    // Matroska always states a range. Nothing else is stated.
    let only_range = ColourTags {
        primaries: None,
        transfer: None,
        matrix: None,
        range: Some(Range::Narrow),
    };
    assert_eq!(info576.tagged, only_range);
    assert_eq!(info577.tagged, only_range);

    // A raw file of 8 lines states nothing at all.
    let raw = info("raw-yuv420p.nut");
    assert_eq!(
        raw.format.colour,
        colour(
            Primaries::Bt601Line525,
            Transfer::SdrVideo,
            Matrix::Bt601,
            Range::Narrow
        )
    );
    assert_eq!(
        raw.tagged,
        ColourTags {
            primaries: None,
            transfer: None,
            matrix: None,
            range: None,
        }
    );
}

#[test]
fn an_rgb_file_without_tags_is_read_as_full_range_srgb() {
    let srgb = colour(
        Primaries::Bt709,
        Transfer::Srgb,
        Matrix::Identity,
        Range::Full,
    );
    for name in ["raw-rgb24.nut", "gif-transparent.gif", "webp-rgba.webp"] {
        let info = info(name);
        assert_eq!(info.format.colour, srgb, "{name}");
        assert_eq!(
            info.tagged,
            ColourTags {
                primaries: None,
                transfer: None,
                matrix: Some(Matrix::Identity),
                range: None,
            },
            "{name}"
        );
    }
    // PNG and FFV1 state the range of their R'G'B' as well.
    for name in ["apng-rgb-8.apng", "apng-gray-8.apng", "ffv1-gbrp-10.mkv"] {
        let info = info(name);
        assert_eq!(info.format.colour, srgb, "{name}");
        assert_eq!(info.tagged.range, Some(Range::Full), "{name}");
        assert_eq!(info.tagged.matrix, Some(Matrix::Identity), "{name}");
    }
}

#[test]
fn motion_jpeg_is_full_range_ycbcr_with_the_matrix_its_decoder_states() {
    let info = info("mjpeg-420-full-range.avi");
    assert_eq!(info.pixel_format, "yuvj420p");
    assert_eq!(
        info.format.colour,
        colour(
            Primaries::Bt601Line625,
            Transfer::SdrVideo,
            Matrix::Bt601,
            Range::Full
        )
    );
    assert_eq!(
        info.tagged,
        ColourTags {
            primaries: None,
            transfer: None,
            matrix: Some(Matrix::Bt601),
            range: Some(Range::Full),
        }
    );
}

#[test]
fn bit_depths_are_the_ones_of_the_source() {
    let cases = [
        ("raw-yuv420p.nut", 8),
        ("h264-420-10.mkv", 10),
        ("ffv1-444-12-bt2020-hlg.mkv", 12),
        ("ffv1-420-16.mkv", 16),
        ("apng-rgb-16.apng", 16),
        ("prores-4444-alpha.mov", 12),
    ];
    for (name, bits) in cases {
        assert_eq!(info(name).format.bit_depth.bits(), bits, "{name}");
    }
}

#[test]
fn interlaced_video_reports_which_field_is_first() {
    for (name, order) in [
        ("mpeg2-interlaced-tff.ts", FieldOrder::TopFieldFirst),
        ("mpeg2-interlaced-bff.ts", FieldOrder::BottomFieldFirst),
    ] {
        let mut video = open(name, &once());
        assert_eq!(video.info().format.field_order, order, "{name}");
        assert_eq!(video.info().stated_field_order, Some(order), "{name}");
        assert_eq!(video.by_ref().count(), 9, "{name}");
        assert_eq!(video.notes().frames_with_other_field_order, 0, "{name}");
    }
}

#[test]
fn rotation_and_pixel_shape_are_reported_and_the_frames_keep_their_size() {
    let info = info("h264-rotated-90-sar-4-3.mp4");
    // A turn by 90 degrees counter-clockwise: the last stored column is the top row.
    assert_eq!(
        info.display_matrix,
        Some(DisplayMatrix::Orientation(Orientation {
            transposed: true,
            columns_reversed: true,
            rows_reversed: false,
        }))
    );
    assert_eq!(
        info.sample_aspect_ratio,
        Some(Rational {
            numerator: 4,
            denominator: 3
        })
    );
    assert_eq!((info.format.width, info.format.height), (16, 8));
}

#[test]
fn the_crop_a_container_states_is_reported_and_the_frames_keep_their_size() {
    // Matroska's PixelCrop elements, and the clean aperture the ffmpeg program writes for them in
    // MP4: 16 columns off at the left and at the right of 64.
    for name in [
        "container-crop-over-a-flashing-border.mkv",
        "container-crop-around-a-flash.mkv",
        "container-crop-around-a-flash.mp4",
    ] {
        let info = info(name);
        assert_eq!(
            info.container_crop,
            Some(Crop {
                top: 0,
                bottom: 0,
                left: 16,
                right: 16,
            }),
            "{name}"
        );
        assert_eq!((info.format.width, info.format.height), (64, 32), "{name}");
    }
    // The same packets without the crop.
    assert_eq!(info("flashing-border.mkv").container_crop, None);
}

#[test]
fn the_crop_a_stream_states_is_applied_exactly_also_at_the_left_edge() {
    // The sequence parameter set crops 2 columns off the left, 2 rows off the top and 4 off the
    // right and the bottom of 64 by 32. The left 2 columns flash; all other luma samples are 16
    // plus 3 times their column.
    let name = "stream-crop-over-a-flashing-left-edge.mkv";
    assert_eq!(info(name).container_crop, None);
    let frames = frames(name, &once());
    assert_eq!(frames.len(), 4);
    let expected_row: Vec<u16> = (2..60).map(|column| 16 + 3 * column).collect();
    for frame in &frames {
        assert_eq!((frame.format().width, frame.format().height), (58, 26));
        match frame.pixels() {
            Pixels::PlanarYCbCr { y, .. } => {
                for row in y.chunks(58) {
                    assert_eq!(row, expected_row);
                }
            }
            Pixels::PlanarYCbCr8 { y, .. } => {
                for row in y.chunks(58) {
                    let widened: Vec<u16> = row.iter().copied().map(u16::from).collect();
                    assert_eq!(widened, expected_row);
                }
            }
            Pixels::PackedRgb(_) => panic!("expected a Y'CbCr frame"),
        }
    }
}

#[test]
fn the_default_stream_is_the_one_ffmpeg_picks_and_another_can_be_asked_for() {
    // The second stream is marked as the default one.
    let picked = info("two-video-streams.mkv");
    assert_eq!((picked.stream, picked.video_streams), (1, 2));
    assert_eq!((picked.format.width, picked.format.height), (64, 32));

    let first = Options {
        stream: Some(0),
        ..once()
    };
    let asked = open("two-video-streams.mkv", &first);
    assert_eq!(asked.info().stream, 0);
    assert_eq!(
        (asked.info().format.width, asked.info().format.height),
        (16, 8)
    );
    assert_eq!(frames("two-video-streams.mkv", &first).len(), 3);

    let missing = Options {
        stream: Some(2),
        ..once()
    };
    assert_eq!(
        VideoFile::open_with(fixture("two-video-streams.mkv"), &missing).err(),
        Some(DecodeError::NoVideoStream {
            reason: "stream 2 is not a video stream".to_owned()
        })
    );
}

#[test]
fn an_avif_sequence_is_decoded_and_its_still_picture_is_not() {
    let info = info("avif-444-8.avif");
    // The file holds its first picture a second time, as a still image in a stream of its own.
    assert_eq!((info.stream, info.video_streams), (1, 2));
    assert_eq!(info.codec, "av1");
    assert_eq!(info.frame_count, Some(3));
}

#[test]
fn animated_images_are_told_from_video() {
    for name in [
        "gif-transparent.gif",
        "apng-rgb-8.apng",
        "webp-rgba.webp",
        "avif-444-8.avif",
    ] {
        assert!(info(name).animated_image, "{name}");
    }
    for name in ["h264-420-8-bt709.mp4", "av1-420-8.mp4", "raw-rgb24.nut"] {
        assert!(!info(name).animated_image, "{name}");
    }
}

#[test]
fn an_animated_gif_apng_or_webp_reports_how_often_it_states_that_it_plays() {
    // The fixtures were written with FFmpeg's `-loop 0` and `-plays 0`: play for ever.
    for name in [
        "gif-transparent.gif",
        "gif-one-frame.gif",
        "apng-rgb-8.apng",
        "webp-rgba.webp",
    ] {
        assert_eq!(info(name).play_count, Some(PlayCount::Forever), "{name}");
    }
    // FFmpeg's `-loop -1` writes no NETSCAPE2.0 extension, and `-loop 2` stores 2: the plays
    // after the first.
    let times = |plays| Some(PlayCount::Times(NonZeroU32::new(plays).expect("plays")));
    assert_eq!(info("gif-plays-once.gif").play_count, times(1));
    assert_eq!(info("gif-plays-three-times.gif").play_count, times(3));
    // The decoder reads no count from an AVIF sequence, a video file or a WebP picture.
    for name in ["avif-444-8.avif", "h264-420-8-bt709.mp4", "still.webp"] {
        assert_eq!(info(name).play_count, None, "{name}");
    }
}

#[test]
fn the_linked_ffmpeg_is_the_one_of_the_pinned_build() {
    // A release of the build is named after its FFmpeg version, for example v9.0.2-1.
    let pin = include_str!("../../ffmpeg-pin.toml");
    let release_of_this_version =
        format!("release = \"v{}-", seizurecheck_decode::ffmpeg_version());
    assert!(
        pin.contains(&release_of_this_version),
        "{release_of_this_version}"
    );
}

#[test]
fn dv_dvcpro50_and_dvcpro_hd_are_read_from_raw_dv_mov_and_avi() {
    let mov = "mov,mp4,m4a,3gp,3g2,mj2";
    let cases = [
        ("dv25-pal.dv", "dv", "yuv420p", (720, 576)),
        ("dv25-ntsc.dv", "dv", "yuv411p", (720, 480)),
        ("dv25-pal.mov", mov, "yuv420p", (720, 576)),
        ("dv25-pal.avi", "avi", "yuv420p", (720, 576)),
        ("dvcpro50-pal.mov", mov, "yuv422p", (720, 576)),
        ("dvcpro50-pal.avi", "avi", "yuv422p", (720, 576)),
        ("dvcprohd-1080.mov", mov, "yuv422p", (1280, 1080)),
        ("dvcprohd-1080.avi", "avi", "yuv422p", (1280, 1080)),
    ];
    for (name, container, pixel_format, size) in cases {
        let mut video = open(name, &once());
        let info = video.info();
        assert_eq!(
            (
                info.container.as_str(),
                info.codec.as_str(),
                info.pixel_format.as_str()
            ),
            (container, "dvvideo", pixel_format),
            "{name}"
        );
        assert_eq!((info.format.width, info.format.height), size, "{name}");
        let decoded = video
            .by_ref()
            .collect::<Result<Vec<_>, _>>()
            .unwrap_or_else(|error| panic!("{name} does not decode: {error}"));
        assert_eq!(decoded.len(), 1, "{name}");
    }
}

#[test]
fn a_raw_dv_file_has_the_frame_rate_of_its_dv_system() {
    // FFmpeg's raw DV reader states one over its time base of 1/60,000 s as the average rate.
    // The frames of DV25 PAL are 1/25 s apart, those of DV25 NTSC 1,001/30,000 s.
    let rate = |numerator, denominator| {
        Some(Rational {
            numerator,
            denominator,
        })
    };
    let cases = [
        ("dv25-pal.dv", rate(25, 1)),
        ("dv25-pal.avi", rate(25, 1)),
        ("dv25-ntsc.dv", rate(30_000, 1001)),
    ];
    for (name, frame_rate) in cases {
        assert_eq!(info(name).frame_rate, frame_rate, "{name}");
    }
}

#[test]
fn every_format_and_codec_under_what_it_reads_is_read() {
    // One fixture for each container and codec that the README names under "What it reads", by
    // FFmpeg's names for the reader and the codec. `mpeg2-program-stream.mpg` was written as a VOB.
    // A name added to that list needs its row here.
    let mov = "mov,mp4,m4a,3gp,3g2,mj2";
    let webm = "matroska,webm";
    let cases = [
        ("h264.flv", "flv", "h264"),
        ("gif-transparent.gif", "gif", "gif"),
        ("webp-rgba.webp", "webp_anim", "webp_anim"),
        ("apng-rgb-8.apng", "apng", "apng"),
        ("avif-444-8.avif", mov, "av1"),
        ("h264-no-timestamps.h264", "h264", "h264"),
        ("av1-bare.obu", "obu", "av1"),
        ("mpeg1.m1v", "mpegvideo", "mpeg1video"),
        ("mpeg2.m2v", "mpegvideo", "mpeg2video"),
        ("dvcpro50-pal.mov", mov, "dvvideo"),
        ("dvcprohd-1080.avi", "avi", "dvvideo"),
        ("h264-420-8-bt709.mp4", mov, "h264"),
        ("avc-intra-50.mov", mov, "h264"),
        ("avc-intra-100.mxf", "mxf", "h264"),
        ("hevc-bare.hevc", "hevc", "hevc"),
        ("av1.ivf", "ivf", "av1"),
        ("vp8.webm", webm, "vp8"),
        ("vp9-420-8.webm", webm, "vp9"),
        ("prores-422-10.mov", mov, "prores"),
        ("dnxhd-720.mov", mov, "dnxhd"),
        ("dnxhd-1080-8.mxf", "mxf", "dnxhd"),
        ("dnxhr-lb.mov", mov, "dnxhd"),
        ("mpeg1-program-stream.mpg", "mpeg", "mpeg1video"),
        ("mpeg2-program-stream.mpg", "mpeg", "mpeg2video"),
        ("mpeg4-bare.m4v", "m4v", "mpeg4"),
        ("mpeg4.3gp", mov, "mpeg4"),
        ("h264.m2ts", "mpegts", "h264"),
        ("dv25-pal.dv", "dv", "dvvideo"),
        ("mjpeg-420-full-range.avi", "avi", "mjpeg"),
        ("ffv1-gray-8.mkv", webm, "ffv1"),
        ("theora.ogv", "ogg", "theora"),
        ("wmv2.asf", "asf", "wmv2"),
        ("raw-yuv420p.nut", "nut", "rawvideo"),
        ("jpeg2000-422-10.mxf", "mxf", "jpeg2000"),
    ];
    for (name, container, codec) in cases {
        let mut video = open(name, &once());
        let info = video.info();
        assert_eq!(
            (info.container.as_str(), info.codec.as_str()),
            (container, codec),
            "{name}"
        );
        let decoded = video
            .by_ref()
            .collect::<Result<Vec<_>, _>>()
            .unwrap_or_else(|error| panic!("{name} does not decode: {error}"));
        assert!(!decoded.is_empty(), "{name}");
    }
}

#[test]
fn every_container_on_the_list_is_read() {
    // One fixture per reader on the list of containers the decoder opens, by FFmpeg's name
    // for the reader, with the number of frames the file holds.
    let cases = [
        ("h264-420-8-bt709.mp4", "mov,mp4,m4a,3gp,3g2,mj2", 9),
        ("ffv1-gray-8.mkv", "matroska,webm", 3),
        ("mjpeg-420-full-range.avi", "avi", 3),
        ("mpeg2-interlaced-tff.ts", "mpegts", 9),
        ("mpeg2-program-stream.mpg", "mpeg", 9),
        ("field-order-changes.m2v", "mpegvideo", 6),
        ("mpeg4-bare.m4v", "m4v", 3),
        ("h264-no-timestamps.h264", "h264", 9),
        ("hevc-bare.hevc", "hevc", 3),
        ("av1-bare.obu", "obu", 3),
        ("av1.ivf", "ivf", 3),
        ("raw-yuv420p.nut", "nut", 3),
        ("h264.flv", "flv", 3),
        ("wmv2.asf", "asf", 3),
        ("mpeg2.mxf", "mxf", 3),
        ("dv25-pal.dv", "dv", 1),
        ("theora.ogv", "ogg", 3),
        ("gif-transparent.gif", "gif", 3),
        ("apng-rgb-8.apng", "apng", 3),
        ("webp-rgba.webp", "webp_anim", 3),
        ("still.webp", "webp_pipe", 1),
        ("still.png", "png_pipe", 1),
        ("still.jpg", "jpeg_pipe", 1),
    ];
    // FFmpeg gives some readers several names, and the list holds one or two of them.
    let read: Vec<&str> = cases
        .iter()
        .flat_map(|(_, container, _)| container.split(','))
        .collect();
    for listed in seizurecheck_decode::containers() {
        assert!(read.contains(listed), "no fixture is read as {listed}");
    }
    for (name, container, count) in cases {
        let mut video = open(name, &once());
        assert_eq!(video.info().container, container, "{name}");
        let decoded = video
            .by_ref()
            .collect::<Result<Vec<_>, _>>()
            .unwrap_or_else(|error| panic!("{name} does not decode: {error}"));
        assert_eq!(decoded.len(), count, "{name}");
    }
}

#[test]
fn frames_in_another_field_order_are_counted() {
    // Three frames with the top field first, then three with the bottom field first.
    let mut video = open("field-order-changes.m2v", &once());
    assert_eq!(video.info().format.field_order, FieldOrder::TopFieldFirst);
    assert_eq!(video.by_ref().count(), 6);
    assert_eq!(video.notes().frames_with_other_field_order, 3);
}

#[test]
fn packets_without_data_are_left_out_and_counted() {
    // The file holds three packets, and the second and third hold no data: each stands for
    // a repeat of the first frame.
    let mut video = open("theora-repeated-frames.ogv", &once());
    assert_eq!(video.by_ref().count(), 1);
    assert_eq!(video.notes().packets_without_data, 2);
    let mut other = open("h264-420-8-bt709.mp4", &once());
    assert_eq!(other.by_ref().count(), 9);
    assert_eq!(other.notes().packets_without_data, 0);
}

#[test]
fn a_single_picture_is_one_frame_and_no_animated_image() {
    for name in ["still.png", "still.jpg", "still.webp"] {
        let mut video = open(name, &Options::default());
        assert!(!video.info().animated_image, "{name}");
        assert_eq!(video.by_ref().count(), 1, "{name}");
        assert_eq!(video.notes().repeated_passes, 0, "{name}");
    }
}

#[test]
fn display_p3_keeps_its_stated_colour_and_photometry() {
    use seizurecheck_core::conversion::rgb_row;
    use seizurecheck_core::photometry::{Photometer, PhotometricModel, PhotometryPlanes};

    // Keep the original name and bytes so the formerly refused file remains the regression.
    let mut video = open("ffv1-unsupported-primaries.mkv", &once());
    let expected = colour(
        Primaries::P3D65,
        Transfer::SdrVideo,
        Matrix::Bt709,
        Range::Narrow,
    );
    assert_eq!(video.info().format.colour, expected);
    assert_eq!(video.info().tagged, all_stated(expected));
    let frame = video.next().expect("one frame").expect("decoded");
    assert!(video.next().is_none());
    assert_eq!(frame.format().colour, expected);
    assert_eq!((frame.format().width, frame.format().height), (16, 8));
    let mut rgb = Vec::new();
    rgb_row(&frame, 0, &mut rgb);
    assert_eq!(rgb[0], [141, 230, 77]);
    assert_eq!(rgb[8], [120, 19, 7]);

    // Source Y'CbCr [200,60,90] and [40,110,180], converted with BT.709.
    // BT.1886 at 200 cd/m2, evaluated separately with 60-digit decimal arithmetic,
    // then weighted by P3-D65's [15006,45334,5196]/65536 from ADR 0090.
    let meter = Photometer::new(
        PhotometricModel::Bt1886,
        frame.format().bit_depth,
        expected.range,
        expected.primaries,
    );
    let mut light = PhotometryPlanes::default();
    meter
        .measure_frame(&frame, &mut light)
        .expect("matching format");
    assert_eq!(light.luminance()[0], 9_407_549);
    assert_eq!(light.luminance()[8], 502_775);
    assert!(!light.saturated_red()[0]);
    assert!(light.saturated_red()[8]);
}

#[test]
fn fcc_keeps_its_stated_colour_and_photometry() {
    use seizurecheck_core::conversion::rgb_row;
    use seizurecheck_core::photometry::{Photometer, PhotometricModel, PhotometryPlanes};

    // RGB: H.273 section 8.3 evaluated separately with exact fractions.
    // Light: 60-digit decimal evaluation of the transfer, then the primary weights
    // from ADR 0057 (625-line) and ADR 0090 (P3-D65), not the FCC matrix weights.
    for (name, primaries, transfer, range, model, pixels, luminance) in [
        (
            "ffv1-fcc-narrow.mkv",
            Primaries::Bt601Line625,
            Transfer::Gamma28,
            Range::Narrow,
            PhotometricModel::Gamma28,
            [[148, 249, 82], [111, 10, 9]],
            [11_754_928, 280_702],
        ),
        (
            "ffv1-fcc-full.mkv",
            Primaries::P3D65,
            Transfer::Srgb,
            Range::Full,
            PhotometricModel::Srgb,
            [[147, 250, 79], [113, 9, 8]],
            [9_624_534, 522_886],
        ),
    ] {
        let mut video = open(name, &once());
        let expected = colour(primaries, transfer, Matrix::Fcc, range);
        assert_eq!(video.info().format.colour, expected, "{name}");
        assert_eq!(video.info().tagged, all_stated(expected), "{name}");
        let frame = video.next().expect("one frame").expect("decoded");
        assert!(video.next().is_none());
        assert_eq!(frame.format().colour, expected);
        let mut rgb = Vec::new();
        rgb_row(&frame, 0, &mut rgb);
        assert_eq!([rgb[0], rgb[8]], pixels, "{name}");
        let meter = Photometer::new(model, frame.format().bit_depth, range, primaries);
        let mut light = PhotometryPlanes::default();
        meter
            .measure_frame(&frame, &mut light)
            .expect("matching format");
        assert_eq!(
            [light.luminance()[0], light.luminance()[8]],
            luminance,
            "{name}"
        );
        assert!(!light.saturated_red()[0], "{name}");
        assert!(light.saturated_red()[8], "{name}");
    }
}

#[test]
fn ycgco_existing_fixture_is_accepted() {
    let _video = open("ffv1-unsupported-matrix.mkv", &once());
}

#[test]
fn ycgco_keeps_its_stated_colour_and_photometry() {
    use seizurecheck_core::conversion::rgb_row;
    use seizurecheck_core::photometry::{Photometer, PhotometricModel, PhotometryPlanes};

    // H.273 V4, July 2024, section 8.3, equations 54-57, evaluated by hand.
    // Both ranges give [230, 132, 255] and [110, 22, 6]; B clips in the first.
    // Luminance uses independent 60-digit decimal transfer evaluation and primary weights.
    for (name, primaries, transfer, range, model, luminance) in [
        (
            "ffv1-unsupported-matrix.mkv",
            Primaries::Bt709,
            Transfer::SdrVideo,
            Range::Narrow,
            PhotometricModel::Bt1886,
            [5_843_298, 367_698],
        ),
        (
            "ffv1-ycgco-full.mkv",
            Primaries::P3D65,
            Transfer::Srgb,
            Range::Full,
            PhotometricModel::Srgb,
            [5_506_117, 542_604],
        ),
    ] {
        let mut video = open(name, &once());
        let expected = colour(primaries, transfer, Matrix::Ycgco, range);
        assert_eq!(video.info().format.colour, expected, "{name}");
        assert_eq!(video.info().tagged, all_stated(expected), "{name}");
        let frame = video.next().expect("one frame").expect("decoded");
        assert!(video.next().is_none());
        assert_eq!(frame.format().colour, expected);
        let mut rgb = Vec::new();
        rgb_row(&frame, 0, &mut rgb);
        assert_eq!([rgb[0], rgb[8]], [[230, 132, 255], [110, 22, 6]], "{name}");
        let meter = Photometer::new(model, frame.format().bit_depth, range, primaries);
        let mut light = PhotometryPlanes::default();
        meter
            .measure_frame(&frame, &mut light)
            .expect("matching format");
        assert_eq!(
            [light.luminance()[0], light.luminance()[8]],
            luminance,
            "{name}"
        );
        assert!(!light.saturated_red()[0], "{name}");
        assert!(light.saturated_red()[8], "{name}");
    }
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

#[test]
fn ycgco_preserves_every_source_sample() {
    use crate::support::pattern;
    use crate::support::rawformat::{self, Backdrop, Picture};

    for (name, format, count) in [
        ("ffv1-unsupported-matrix.mkv", "yuv420p", 1),
        ("ffv1-ycgco-full.mkv", "yuv444p", 1),
        ("ffv1-ycgco-video.mkv", "yuv420p", 3),
    ] {
        let decoded = frames(name, &once());
        assert_eq!(decoded.len(), count, "{name}");
        for (index, source) in pattern::definition(16, 8, 8)
            .frames()
            .expect("valid definition")
            .take(count)
            .enumerate()
        {
            let samples = pattern::samples(&source);
            let expected = rawformat::decoded(
                rawformat::format(format),
                &Picture {
                    width: 16,
                    height: 8,
                    index,
                    samples: &samples,
                },
                Backdrop {
                    level: 255,
                    neutral: 128,
                },
            );
            assert!(
                same_pixels(decoded[index].pixels(), &expected),
                "{name} frame {index}"
            );
            assert_eq!(decoded[index].timestamp().pts, [0, 40, 80][index], "{name}");
            assert_eq!(
                decoded[index].timestamp().time_base,
                TimeBase::new(1, 1000).unwrap(),
                "{name}"
            );
        }
    }
}

#[test]
fn cinema_white_p3_keeps_tags_and_literal_rgb_including_hlg() {
    use seizurecheck_core::conversion::rgb_row;

    for (name, transfer, range, pixel_format, expected_rgb) in [
        (
            "ffv1-dci-p3-sdr.mkv",
            Transfer::SdrVideo,
            Range::Narrow,
            "yuv420p",
            [[141, 230, 77], [120, 19, 7]],
        ),
        (
            "ffv1-dci-p3-pq.mkv",
            Transfer::Pq,
            Range::Full,
            "yuv444p",
            [[140, 231, 74], [122, 19, 7]],
        ),
        (
            "ffv1-dci-p3-hlg.mkv",
            Transfer::Hlg,
            Range::Narrow,
            "yuv420p",
            [[141, 230, 77], [120, 19, 7]],
        ),
    ] {
        let video = open(name, &once());
        let expected = colour(Primaries::P3Cinema, transfer, Matrix::Bt709, range);
        assert_eq!(video.info().format.colour, expected, "{name}");
        assert_eq!(video.info().tagged, all_stated(expected), "{name}");
        assert_eq!(video.info().pixel_format, pixel_format, "{name}");
        let decoded = video
            .collect::<Result<Vec<_>, _>>()
            .expect("decoded frames");
        assert_eq!(decoded.len(), 3, "{name}");
        for (index, frame) in decoded.iter().enumerate() {
            assert_eq!(frame.format().colour, expected, "{name} frame {index}");
            assert_eq!((frame.format().width, frame.format().height), (16, 8));
            assert_eq!(frame.format().bit_depth, BitDepth::new(8).unwrap());
            assert_eq!(frame.timestamp().pts, [0, 40, 80][index], "{name}");
            assert_eq!(frame.timestamp().time_base, TimeBase::new(1, 1000).unwrap());
        }
        // Exact-rational BT.709 inverse for [200,60,90] and [40,110,180].
        // Narrow chroma scales by 219/224; round the final components once.
        // HLG decoding preserves codes even though analysis refuses its display model.
        let mut rgb = Vec::new();
        rgb_row(&decoded[0], 0, &mut rgb);
        assert_eq!([rgb[0], rgb[8]], expected_rgb, "{name}");
    }
}

#[test]
fn cinema_white_p3_preserves_every_source_sample() {
    use crate::support::pattern;
    use crate::support::rawformat::{self, Backdrop, Picture};

    for (name, format) in [
        ("ffv1-dci-p3-sdr.mkv", "yuv420p"),
        ("ffv1-dci-p3-pq.mkv", "yuv444p"),
        ("ffv1-dci-p3-hlg.mkv", "yuv420p"),
    ] {
        let decoded = frames(name, &once());
        assert_eq!(decoded.len(), 3, "{name}");
        for (index, source) in pattern::definition(16, 8, 8)
            .frames()
            .expect("valid definition")
            .take(3)
            .enumerate()
        {
            let samples = pattern::samples(&source);
            let expected = rawformat::decoded(
                rawformat::format(format),
                &Picture {
                    width: 16,
                    height: 8,
                    index,
                    samples: &samples,
                },
                Backdrop {
                    level: 255,
                    neutral: 128,
                },
            );
            assert!(
                same_pixels(decoded[index].pixels(), &expected),
                "{name} frame {index}"
            );
        }
    }
}

#[test]
fn cinema_white_p3_decoded_sdr_and_pq_have_literal_luminance() {
    use seizurecheck_core::photometry::{Photometer, PhotometricModel, PhotometryPlanes};

    // Independent 60-digit Decimal evaluation of BT.1886 at 200 cd/m2 and ST 2084
    // at 10000 cd/m2, applied to the literal RGB samples checked above. Round each
    // component to Q16, then use native-white weights [13729,47291,4516]/65536.
    for (name, model, luminance) in [
        (
            "ffv1-dci-p3-sdr.mkv",
            PhotometricModel::Bt1886,
            [9_705_029, 460_028],
        ),
        (
            "ffv1-dci-p3-pq.mkv",
            PhotometricModel::Pq,
            [197_161_971, 1_025_915],
        ),
    ] {
        let frame = open(name, &once())
            .next()
            .expect("first frame")
            .expect("decoded");
        let meter = Photometer::new(
            model,
            frame.format().bit_depth,
            frame.format().colour.range,
            frame.format().colour.primaries,
        );
        let mut light = PhotometryPlanes::default();
        meter
            .measure_frame(&frame, &mut light)
            .expect("matching format");
        assert_eq!(
            [light.luminance()[0], light.luminance()[8]],
            luminance,
            "{name}"
        );
    }
}

/// Guards ADR 0396: 8-bit 4:2:0 H.264 video must decode into native 8-bit `PlanarYCbCr8`
/// planes rather than silently widening to 16-bit `PlanarYCbCr`.
#[test]
fn h264_8bit_420_decodes_to_native_8bit_planar_ycbcr() {
    let decoded = frames("h264-420-8-bt709.mp4", &once());
    assert!(!decoded.is_empty(), "h264-420-8-bt709.mp4 has frames");
    for (index, frame) in decoded.iter().enumerate() {
        assert!(
            matches!(
                frame.pixels(),
                Pixels::PlanarYCbCr8 {
                    subsampling: seizurecheck_core::frame::ChromaSubsampling::Cs420,
                    ..
                }
            ),
            "frame {index} of h264-420-8-bt709.mp4 must stay native 8-bit PlanarYCbCr8 (ADR 0396)"
        );
    }
}
