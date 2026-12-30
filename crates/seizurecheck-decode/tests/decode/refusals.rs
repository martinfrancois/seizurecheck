//! Files that must not give frames to the end: damaged ones, and ones the analysis has no
//! reading for. A caller turns each of these errors into "no verdict", never into a pass.

use std::fs;

use seizurecheck_decode::{ColourProperty, DecodeError, Position, TimestampProblem, VideoFile};

use crate::{error_of, fixture, frames, not_read, once};

#[test]
fn a_slice_with_two_possible_crops_stops_before_the_first_disputed_picture() {
    let (decoded, error) = error_of("h264-crop-old.h264");
    let DecodeError::NotRead { position, reason } = error else {
        panic!("{error:?}");
    };
    assert_eq!(decoded, 20);
    assert_eq!(position.frame, 20);
    assert!(reason.contains("different crops"), "{reason}");
}

fn damage(name: &str) -> String {
    match error_of(name).1 {
        DecodeError::Damaged { position, message } => {
            let text = DecodeError::Damaged {
                position,
                message: message.clone(),
            }
            .to_string();
            assert!(
                text.contains(" at frame "),
                "the message for {name} does not say where: {text}"
            );
            message
        }
        other => panic!("{name} gives {other:?}"),
    }
}

#[test]
fn opening_a_nut_recording_explains_the_missing_index_once() {
    for name in [
        "written-without-an-index.nut",
        "damaged-cut-at-a-frame-boundary.nut",
    ] {
        let (_, error) = error_of(name);
        assert_eq!(
            error.to_string(),
            "the file is damaged at frame 1: the final NUT index is missing or unreadable. \
             This happens both when a recording ends early and when it was written without \
             an index. FFmpeg reported: nut: read_timestamp failed.",
            "{name}"
        );
    }
}

#[test]
fn the_explanation_keeps_the_whole_sequence_of_diagnostics() {
    for (diagnostics, reason) in [
        (
            "h264: non-existing PPS 20 referenced; h264: non-existing PPS 20 referenced; h264: no frame!",
            "the H.264 picture refers to missing decoder settings",
        ),
        (
            "h264: Invalid level prefix; h264: error while decoding MB 1 0",
            "part of the H.264 picture is cut or damaged",
        ),
        (
            "flv: Keyframe index parsing failed; flv: Missing AMF_END_OF_OBJECT in \
             AMF_DATA_TYPE_MIXEDARRAY, found 0",
            "the FLV metadata has no end marker",
        ),
        (
            "flv: Keyframe index parsing failed",
            "the reader cannot read the index of keyframes in the FLV metadata",
        ),
    ] {
        let error = DecodeError::Damaged {
            position: Position {
                frame: 0,
                byte: None,
            },
            message: diagnostics.to_owned(),
        };
        assert_eq!(
            error.to_string(),
            format!("the file is damaged at frame 1: {reason}. {diagnostics}")
        );
    }
}

#[test]
fn a_timestamp_error_alone_does_not_identify_a_missing_index() {
    let error = DecodeError::Damaged {
        position: Position {
            frame: 4,
            byte: None,
        },
        message: "nut: read_timestamp failed.".to_owned(),
    };
    assert_eq!(
        error.to_string(),
        "the file is damaged at frame 5: the reader cannot find the time of a NUT packet. \
         nut: read_timestamp failed."
    );
}

#[test]
fn an_unknown_video_range_lists_the_supported_ranges() {
    let error = DecodeError::UnsupportedColour {
        property: ColourProperty::Range,
        tag: "3".to_owned(),
    };
    assert_eq!(
        error.to_string(),
        "unsupported range 3. Export the video with a matching colour conversion and tag. \
         For this property seizurecheck reads limited or full range"
    );
}

/// Fixture name, decoded frames, packet offset, explanation and original diagnostic.
type Refusal = (&'static str, u64, Option<u64>, &'static str, &'static str);
const DAMAGED_FILES: &[Refusal] = &[
    (
        "damaged-truncated.mkv",
        9,
        Some(3187),
        "the file ends inside a packet",
        "Truncating packet of size 23 to 13",
    ),
    (
        "damaged-block-header.mkv",
        0,
        None,
        "the file refers to a track it does not contain",
        "matroska,webm: Invalid track number 15872",
    ),
    (
        "damaged-lost-packet.ts",
        1,
        Some(1316),
        "part of a packet is missing or damaged",
        "the container marks the packet as corrupt",
    ),
    (
        "damaged-data-gif.gif",
        2,
        Some(979),
        "the compressed GIF picture is cut or damaged",
        "gif: LZW decode failed",
    ),
    (
        "damaged-data-webp.webp",
        1,
        Some(158),
        "the compressed WebP picture is damaged",
        "webp_anim: invalid symbol 253 + repeat 5 > alphabet size 256",
    ),
    (
        "damaged-data-ffv1.mkv",
        2,
        Some(771),
        "part of the picture fails its checksum",
        "ffv1: slice CRC mismatch E54A2011!; ffv1: at 0.080000 seconds",
    ),
    (
        "damaged-data-apng.apng",
        2,
        Some(267),
        "a block of PNG data fails its checksum",
        "apng: CRC mismatch in chunk; apng: , skipping",
    ),
    (
        "damaged-flvmux-cut-at-a-frame-boundary.flv",
        0,
        None,
        "the reader cannot read a string in the FLV metadata",
        "flv: AMF_DATA_TYPE_STRING parsing failed",
    ),
    (
        "damaged-frame-length.mp4",
        4,
        Some(2153),
        "a block of H.264 video has an invalid length",
        "h264: Invalid NAL unit size (-16776968 > 248).; h264: missing picture in access unit with size 252",
    ),
    (
        "damaged-missing-frame-after-a-data-partition.mp4",
        4,
        Some(2076),
        "the decoder does not support the way this H.264 picture is split",
        "h264: data partitioning is not implemented",
    ),
    (
        "damaged-cut-in-the-last-slice-before-a-sequence-end-code.m2v",
        7,
        Some(2140),
        "the coded MPEG picture is cut or damaged",
        "mpeg2video: ac-tex damaged at 3 1",
    ),
    (
        "damaged-second-field-picture-with-a-slice-cut-short.m2v",
        0,
        Some(197),
        "the decoder cannot read the MPEG picture",
        "mpeg2video: overread 8",
    ),
    (
        "damaged-coefficient-escape.m2v",
        0,
        Some(0),
        "the decoder cannot read the data for this frame",
        "Invalid data found when processing input",
    ),
    (
        "damaged-data-av1.ivf",
        1,
        Some(108),
        "the decoder cannot read the data for this frame",
        "Invalid data found when processing input",
    ),
    (
        "damaged-profile-that-is-no-zlib-stream.apng",
        0,
        Some(107),
        "the decoder cannot read the data for this frame",
        "Generic error in an external library",
    ),
];

#[test]
fn a_decoder_diagnostic_follows_the_reason_for_the_refusal() {
    for &(name, frame, byte, reason, message) in DAMAGED_FILES {
        let (decoded, error) = error_of(name);
        assert_eq!(u64::try_from(decoded), Ok(frame), "{name}");
        let position = Position { frame, byte };
        assert_eq!(
            error,
            DecodeError::Damaged {
                position,
                message: message.to_owned()
            },
            "{name}"
        );
        assert_eq!(
            error.to_string(),
            format!("the file is damaged {position}: {reason}. {message}"),
            "{name}"
        );
    }
}

#[test]
fn opening_explains_missing_mp4_headers_and_an_unsupported_playlist() {
    for (name, reason) in [
        (
            "damaged-empty.mp4",
            "the reader found no MP4 header describing the tracks",
        ),
        (
            "playlist.ffconcat",
            "seizurecheck does not read this file format",
        ),
    ] {
        let error = VideoFile::open(fixture(name)).err().expect("opening fails");
        let DecodeError::Open { ref message, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!(
            error.to_string(),
            format!("cannot open the file: {reason}. {message}"),
            "{name}"
        );
    }
}

#[test]
fn a_file_cut_off_at_or_inside_a_frame_is_damaged() {
    // The index of an MP4 file knows where every frame is. A cut right before the last frame
    // leaves a file that reads to its end without any other sign. The first three files have an
    // edit list.
    for name in [
        "damaged-truncated-before-last-frame.mp4",
        "damaged-truncated-in-last-frame.mp4",
        "damaged-truncated-in-first-frame.mp4",
        "damaged-cut-before-the-last-picture-without-an-edit-list.mp4",
        "damaged-cut-in-the-last-picture-without-an-edit-list.mp4",
    ] {
        let (decoded, error) = error_of(name);
        let length = fs::metadata(fixture(name)).unwrap().len();
        let DecodeError::Damaged { position, message } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!(decoded, 0, "{name}");
        assert!(
            message.starts_with("the index places a frame of "),
            "{name}: {message}"
        );
        assert!(
            message.ends_with(&format!("and the file ends at byte {length}")),
            "{name}: {message}"
        );
        assert!(position.byte.is_some_and(|byte| byte <= length), "{name}");
    }
    assert!(damage("damaged-truncated.mkv").contains("Truncating packet"));
}

#[test]
fn damaged_container_structure_is_reported() {
    assert!(damage("damaged-block-header.mkv").contains("Invalid track number"));
    assert!(damage("damaged-lost-packet.ts").contains("marks the packet as corrupt"));
}

#[test]
fn a_codec_change_in_the_last_packet_ends_with_an_error_and_not_the_program() {
    let (decoded, error) = error_of("not-read-codec-change-in-the-last-packet.ts");
    let DecodeError::NotRead { position, reason } = error else {
        panic!("{error:?}");
    };
    assert_eq!(decoded, 0);
    assert_eq!(position.frame, 0);
    assert!(
        reason.starts_with("an H.264 stream that starts inside a longer stream"),
        "{reason}"
    );
}

#[test]
fn damaged_frame_data_is_reported_also_when_ffmpeg_only_logs_it() {
    assert!(damage("damaged-frame-length.mp4").contains("Invalid NAL unit size"));
    assert!(damage("damaged-data-apng.apng").contains("CRC mismatch"));
    // FFmpeg returns these two frames as if nothing had happened.
    assert!(damage("damaged-data-ffv1.mkv").contains("slice CRC mismatch"));
    assert!(damage("damaged-data-gif.gif").contains("LZW decode failed"));
    assert!(damage("damaged-data-webp.webp").contains("invalid symbol"));
}

#[test]
fn damaged_av1_data_is_found_by_the_bits_after_the_last_symbol_of_a_tile() {
    // dav1d decodes the damaged frame to another picture and finds the damage only in the
    // trailing bits of the tile, which it checks in strict mode.
    let (decoded, error) = error_of("damaged-data-av1.ivf");
    assert_eq!(decoded, 1);
    let DecodeError::Damaged { message, .. } = error else {
        panic!("damaged-data-av1.ivf gives {error:?}");
    };
    assert!(message.contains("Invalid data found"), "{message}");
}

#[test]
fn a_file_that_is_no_video_does_not_open() {
    for name in ["damaged-empty.mp4", "damaged-not-a-video.mp4"] {
        match VideoFile::open(fixture(name)) {
            Err(DecodeError::Open { path, message }) => {
                assert_eq!(path, fixture(name));
                assert!(!message.is_empty(), "{name}");
            }
            other => panic!("{name} gives {:?}", other.err()),
        }
    }
}

#[test]
fn a_file_that_is_not_there_says_nothing_about_a_file() {
    match VideoFile::open(fixture("no-such-file.mp4")) {
        Err(DecodeError::Interrupted { message }) => {
            assert!(
                message.starts_with("reading the file failed: "),
                "{message}"
            );
        }
        other => panic!("no-such-file.mp4 gives {:?}", other.err()),
    }
}

#[test]
fn a_list_of_other_files_is_not_opened() {
    match VideoFile::open(fixture("playlist.ffconcat")) {
        Err(DecodeError::Open { message, .. }) => {
            assert!(message.contains("concat"), "{message}");
        }
        other => panic!("the playlist gives {:?}", other.err()),
    }
}

#[test]
fn a_picture_attached_to_a_file_is_not_a_video() {
    assert_eq!(
        VideoFile::open(fixture("attached-picture-only.m4a")).err(),
        Some(DecodeError::NoVideoStream {
            reason: "its only picture is attached to the file, as cover art is".to_owned()
        })
    );
}

#[test]
fn pixel_formats_without_a_frame_are_refused_by_name() {
    let cases = [
        ("rgb565le", "components of different bit depths"),
        ("gbrpf32le", "floating-point samples"),
        ("monob", "samples that are not whole bytes"),
    ];
    for (format, reason) in cases {
        let error = VideoFile::open(fixture(&format!("unsupported-{format}.nut"))).err();
        assert_eq!(
            error,
            Some(DecodeError::UnsupportedPixelFormat {
                format: format.to_owned(),
                reason,
            })
        );
        assert!(error.unwrap().to_string().contains(format));
    }
}

#[test]
fn colour_tags_without_a_description_are_refused_by_name() {
    let cases = [
        (
            "transfer",
            ColourProperty::TransferFunction,
            "linear",
            "transfer function",
            "bt709, smpte170m, smpte240m, bt470bg, bt2020-10, bt2020-12, bt470m, iec61966-2-1, smpte2084 or arib-std-b67",
        ),
        (
            "ictcp",
            ColourProperty::Matrix,
            "ictcp",
            "matrix",
            "fcc, ycgco, bt709, bt470bg, smpte170m, bt2020nc or bt2020c",
        ),
    ];
    for (file, property, tag, words, choices) in cases {
        let error = VideoFile::open(fixture(&format!("ffv1-unsupported-{file}.mkv"))).err();
        assert_eq!(
            error,
            Some(DecodeError::UnsupportedColour {
                property,
                tag: tag.to_owned(),
            })
        );
        assert_eq!(
            error.expect("refused").to_string(),
            format!(
                "unsupported {words} {tag}. Export the video with a matching colour conversion and tag. For this property seizurecheck reads {choices}"
            )
        );
    }
}

#[test]
fn an_unsupported_profile_or_incomplete_cicp_stops_the_animation_before_its_first_frame() {
    for (name, reason) in [
        (
            "unproven-scrgb-and-gama.apng",
            "the PNG has an unsupported ICC profile named \"sRGB\". Convert the image to \
             sRGB and export it with an sRGB chunk",
        ),
        (
            "unproven-short-cicp-and-profile.apng",
            "the cICP chunk of the PNG holds 3 bytes, where a colour description takes 4",
        ),
    ] {
        assert_eq!(not_read(name), reason, "{name}");
        assert_eq!(error_of(name).0, 0, "{name}");
    }
}

/// The file has a `gAMA` chunk of 55,556 and then one of 45,455. FFmpeg reads the last, so
/// its frames carry transfer code 4, and libpng reads the first.
#[test]
fn a_png_with_two_gama_chunks_is_not_read() {
    let name = "unproven-two-gama-chunks.apng";
    assert_eq!(
        not_read(name),
        "the PNG has more than one gAMA chunk before its picture data"
    );
    assert_eq!(error_of(name).0, 0);
}

/// The `gAMA` chunk of the file holds 45,455 and one byte more. FFmpeg reads the first four
/// bytes, so its frames carry transfer code 4, and libpng passes over the chunk.
#[test]
fn a_png_with_a_gama_chunk_of_five_bytes_is_not_read() {
    let name = "unproven-gama-chunk-of-five-bytes.apng";
    assert_eq!(
        not_read(name),
        "the gAMA chunk of the PNG holds 5 bytes, where a gamma takes 4"
    );
    assert_eq!(error_of(name).0, 0);
}

/// Each file states 55,556 in a `gAMA` chunk. In the first two an `iCCP` chunk stands before
/// it, whose profile is no zlib stream or whose check value is wrong, so FFmpeg takes no
/// profile from it. In the third the check value of the `gAMA` chunk is wrong. FFmpeg reports
/// each, so none of the files is read as sRGB, by its profile chunk or without its gamma.
#[test]
fn a_colour_chunk_ffmpeg_does_not_take_beside_a_stated_gamma_is_damage() {
    let check_value = "apng: CRC mismatch in chunk; apng: , skipping";
    // What FFmpeg's decoder returns when zlib does not take the stream.
    let no_zlib_stream = "Generic error in an external library";
    for (name, message) in [
        (
            "damaged-profile-that-is-no-zlib-stream.apng",
            no_zlib_stream,
        ),
        ("damaged-check-value-of-a-profile.apng", check_value),
        ("damaged-check-value-of-a-gama-chunk.apng", check_value),
    ] {
        assert_eq!(damage(name), message, "{name}");
        assert_eq!(error_of(name).0, 0, "{name}");
    }
}

#[test]
fn a_colour_tag_number_without_a_name_is_refused_as_that_number() {
    let error = VideoFile::open(fixture("mpeg2-primaries-number-200.m2v")).err();
    assert_eq!(
        error,
        Some(DecodeError::UnsupportedColour {
            property: ColourProperty::Primaries,
            tag: "number 200".to_owned(),
        })
    );
    assert!(
        error
            .expect("refused")
            .to_string()
            .ends_with("bt709, smpte170m, smpte240m, bt470bg, bt2020, smpte431 or smpte432")
    );
}

#[test]
fn a_pixel_format_that_changes_ends_the_decoding() {
    let (decoded, error) = error_of("pixel-format-changes.h264");
    assert_eq!(decoded, 3);
    let DecodeError::Changed {
        property, from, to, ..
    } = error
    else {
        panic!("the change of pixel format gives {error:?}");
    };
    assert_eq!(
        (property, from.as_str(), to.as_str()),
        ("the pixel format", "yuv420p", "yuv422p")
    );
}

#[test]
fn colour_tags_that_change_end_the_decoding() {
    let (decoded, error) = error_of("colour-changes.mov");
    assert!(
        error
            .to_string()
            .starts_with("the colour tags change from ")
    );
    assert_eq!(decoded, 3);
    let DecodeError::Changed {
        property, from, to, ..
    } = error
    else {
        panic!("the change of colour tags gives {error:?}");
    };
    assert_eq!(
        (property, from.as_str(), to.as_str()),
        (
            "the colour tags",
            "primaries bt709, transfer function bt709, matrix bt709, range narrow",
            "primaries smpte170m, transfer function smpte170m, matrix smpte170m, range narrow"
        )
    );
}

#[test]
fn a_frame_missing_from_an_h264_stream_is_damage() {
    // The fifth of nine frames, each of which depends on the one before, was never written.
    // FFmpeg decodes on with a copy of an earlier frame and reports no error.
    for name in ["damaged-missing-frame.mp4", "damaged-missing-frame.h264"] {
        let message = damage(name);
        assert!(
            message.contains("from frame number 3 to 5"),
            "{name}: {message}"
        );
    }
}

#[test]
fn a_frame_missing_where_the_h264_frame_numbers_start_again_is_damage() {
    for (name, step) in [
        (
            "damaged-missing-frame-before-number-0.h264",
            "from frame number 14 to 0",
        ),
        (
            "damaged-missing-frame-before-number-1.h264",
            "from frame number 15 to 1",
        ),
    ] {
        let message = damage(name);
        assert!(message.contains(step), "{name}: {message}");
    }
}

#[test]
fn an_unused_picture_set_does_not_hide_a_missing_h264_frame() {
    let (decoded, error) = error_of("damaged-missing-frame-after-unused-pps.h264");
    let DecodeError::Damaged { position, message } = error else {
        panic!("expected missing-frame damage, got {error:?}");
    };
    assert_eq!(decoded, 4);
    assert_eq!(position.frame, 4);
    assert_eq!(position.byte, Some(2060));
    assert_eq!(
        message,
        "the H.264 stream goes from frame number 3 to 5, so at least one frame is missing"
    );
}

#[test]
fn an_unused_picture_set_preserves_every_frame_of_a_complete_h264_file() {
    let original = frames("h264-no-timestamps.h264", &once());
    let with_unused_set = frames("h264-unused-pps.h264", &once());
    assert_eq!(original.len(), 9);
    assert_eq!(with_unused_set, original);
}

#[test]
fn a_frame_missing_between_frames_nothing_depends_on_is_damage() {
    // I P b b P b b P b without the second P. The b frames around the hole carry the numbers
    // 2 and 3, which follow each other, and the last frame others depend on had the number 1.
    let message = damage("damaged-missing-frame-after-b-frames.h264");
    assert!(message.contains("from frame number 1 to 3"), "{message}");
}

#[test]
fn an_h264_stream_that_starts_without_an_idr_picture_is_followed_too() {
    // The last five frames of a longer stream, and the same without the third of them.
    assert_eq!(frames("h264-starts-without-idr.h264", &once()).len(), 5);
    let message = damage("damaged-missing-frame-without-idr.h264");
    assert!(message.contains("from frame number 5 to 7"), "{message}");
}

#[test]
fn a_frame_missing_after_the_parameter_sets_changed_is_damage() {
    // An FLV file states new parameter sets in the middle, for frame numbers of four bits
    // where they had five. The third frame after the change was never written.
    let message = damage("damaged-missing-frame-after-new-parameter-sets.flv");
    assert!(message.contains("from frame number 1 to 3"), "{message}");
}

#[test]
fn a_packet_without_data_is_damage_outside_theora() {
    // The third frame of a raw video in NUT is stored with a size of 0.
    let message = damage("damaged-empty-packet.nut");
    assert_eq!(message, "the container gives a packet without data");
}

// Some damage leaves no sign. The two tests below pin what happens today, so that a change in
// FFmpeg or in this crate shows up. Why:
// `docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md`.

#[test]
fn a_missing_frame_that_nothing_depends_on_is_not_noticed() {
    // I P b b P b b P b without the first b.
    let name = "unnoticed-missing-frame-nothing-depends-on.h264";
    assert_eq!(frames(name, &once()).len(), 8);
}

#[test]
fn a_bare_stream_cut_at_a_frame_boundary_reads_as_a_shorter_video() {
    // The whole stream has nine frames, see `h264-no-timestamps.h264`.
    assert_eq!(
        frames("unnoticed-cut-at-a-frame-boundary.h264", &once()).len(),
        8
    );
}

#[test]
fn frame_times_out_of_the_decoders_order_are_refused() {
    // Two frames nothing depends on swap their times. The decoder shows them in its order, and
    // the second's decoding time would place it one frame on, but the frame after it does not
    // follow one frame later.
    let (decoded, error) = error_of("times-out-of-order.mp4");
    assert_eq!(decoded, 3);
    let DecodeError::Timestamp { position, problem } = error else {
        panic!("gives {error:?}");
    };
    assert_eq!(position.frame, 3);
    assert_eq!(
        problem,
        TimestampProblem::NotOneFrameAfterAPlacedFrame {
            placed: 10_800,
            current: 10_800,
        }
    );
    assert!(
        problem
            .to_string()
            .contains("is not one frame after that, so when the frames are shown is unclear"),
        "{problem}"
    );
}

#[test]
fn an_early_frame_after_a_near_repeat_at_the_end_is_refused() {
    // The key frame after the placed near repeat is the last frame. FFmpeg has no later packet to
    // take its decoding time from, so nothing places it one frame after the repeated frame.
    let (decoded, error) = error_of("times-early-frame-after-a-near-repeat-at-the-end.mp4");
    assert_eq!(decoded, 9);
    let DecodeError::Timestamp { position, problem } = error else {
        panic!("gives {error:?}");
    };
    assert_eq!(position.frame, 9);
    assert_eq!(
        problem,
        TimestampProblem::NotOneFrameAfterAPlacedFrame {
            placed: 28_800,
            current: 28_800,
        }
    );
    assert!(
        problem
            .to_string()
            .contains("is not one frame after that, so when the frames are shown is unclear"),
        "{problem}"
    );
}

#[test]
fn a_time_that_steps_back_at_a_join_is_refused() {
    // From frame 9 on every time is one frame early, as when two segments that overlap by one
    // frame are joined. Matroska stores no decoding times, so nothing gives frame 9 another place.
    let (decoded, error) = error_of("times-step-back-at-a-join.mkv");
    assert_eq!(decoded, 9);
    let DecodeError::Timestamp { position, problem } = error else {
        panic!("gives {error:?}");
    };
    assert_eq!(position.frame, 9);
    assert_eq!(
        problem,
        TimestampProblem::NotIncreasing {
            previous: 320,
            current: 320,
        }
    );
    assert!(
        problem
            .to_string()
            .contains("when the frame is shown is unclear"),
        "{problem}"
    );
}

#[test]
fn fcc_without_primaries_is_refused() {
    let error = VideoFile::open_with(fixture("ffv1-fcc-no-primaries.mkv"), &once())
        .err()
        .expect("absent primaries cannot be inferred for FCC");
    assert_eq!(
        error,
        DecodeError::UnsupportedColour {
            property: ColourProperty::Primaries,
            tag: "not stated for the FCC matrix".to_owned(),
        }
    );
}

#[test]
fn ycgco_without_primaries_is_refused() {
    let error = VideoFile::open_with(fixture("ffv1-ycgco-no-primaries.mkv"), &once())
        .err()
        .expect("absent primaries cannot be inferred for YCgCo");
    assert_eq!(
        error,
        DecodeError::UnsupportedColour {
            property: ColourProperty::Primaries,
            tag: "not stated for the YCgCo matrix".to_owned(),
        }
    );
    assert_eq!(
        error.to_string(),
        "the YCgCo matrix does not identify the colour primaries. Export the video with its actual primaries stated"
    );
}

/// The message of `error` and of each cause `source` gives under it, outermost first.
fn chain(error: &dyn std::error::Error) -> Vec<String> {
    std::iter::successors(Some(error), |error| error.source())
        .map(ToString::to_string)
        .collect()
}

#[test]
fn an_error_chain_holds_each_message_once() {
    use seizurecheck_core::analysis::AnalysisError;
    use seizurecheck_core::frame::FrameError;
    use seizurecheck_core::presentation::PresentationError;
    use seizurecheck_decode::{DecodeError, Position, PresentationDecodeError};

    let frame = FrameError::EmptyFrame;
    let cause = frame.to_string();
    let position = Position {
        frame: 0,
        byte: Some(48),
    };
    let taken = "the analysis can't take the picture at frame 1, at or shortly before the packet at \
                 byte 48";
    let prepared = "cannot prepare presentation \"spatial-bob-repeat\"";

    let refused = DecodeError::Frame {
        position,
        error: frame,
    };
    assert_eq!(chain(&refused), [taken, &cause]);
    assert_eq!(
        chain(&PresentationDecodeError::Decode(refused)),
        [taken, &cause]
    );
    assert_eq!(
        chain(&PresentationDecodeError::Prepare(PresentationError::Frame(
            frame
        ))),
        [prepared, &cause]
    );
    assert_eq!(
        chain(&PresentationDecodeError::Prepare(
            PresentationError::InexactTiming
        ))
        .len(),
        1
    );
    assert_eq!(
        chain(&AnalysisError::Format(frame)),
        ["the format can't be analysed", &cause]
    );
}
