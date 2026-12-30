//! A container that states the length of the whole file shows a cut at a frame boundary, and one
//! written to a pipe states none. Why:
//! `docs/adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md`.
//!
//! Each `damaged-cut-at-a-frame-boundary` copy is a complete fixture of three frames, cut where
//! the packet with the third frame starts, and each `unstated-length-written-to-a-pipe` file
//! holds three frames that FFmpeg wrote to a pipe.

use crate::{decoded, ending, error_of, once};
use seizurecheck_decode::{DecodeError, Options, UnstatedLength};

#[test]
fn mxf_cut_in_fill_before_its_stated_footer_is_damaged() {
    let (frames, error) = error_of("damaged-mxf-cut-in-fill.mxf");
    let DecodeError::Damaged { message, .. } = error else {
        panic!("{error:?}");
    };
    assert_eq!(frames, 8);
    assert_eq!(
        message,
        "cannot read MXF footer at offset \"54784\": expected a whole footer partition \
         after the 0-byte run-in within the 14602-byte file"
    );
}

#[test]
fn mxf_without_a_header_footer_location_notes_unstated_length() {
    let (frames, notes) = decoded("mxf-unstated-footer.mxf");
    assert_eq!(frames.len(), 3);
    assert_eq!(notes.unstated_length, Some(UnstatedLength::default()));
}

#[test]
fn a_file_that_falls_short_of_what_its_container_states_is_damaged() {
    for (name, decoded, message) in [
        (
            "damaged-cut-at-a-frame-boundary.avi",
            2,
            "the AVI header states an index and 3 frames of the video stream, and the file ends \
             without the index after frame 2",
        ),
        (
            "damaged-cut-at-a-frame-boundary.ivf",
            2,
            "the IVF header states 3 frames, and the file holds 2",
        ),
        (
            "damaged-cut-at-a-frame-boundary.flv",
            2,
            "the FLV metadata states a file of 1623 bytes, and the file has 1341",
        ),
        (
            "damaged-cut-at-a-frame-boundary.asf",
            // FFmpeg's reader gives one frame from the two packets left.
            1,
            "the ASF header states 3 data packets, and the file holds 2",
        ),
        (
            "damaged-cut-at-a-frame-boundary.ogv",
            2,
            "the last page of the video stream does not end the stream, as the last page of an \
             Ogg stream does",
        ),
        // NUT keeps an index at its end, and FFmpeg's reader finds no timestamps there.
        (
            "damaged-cut-at-a-frame-boundary.nut",
            0,
            "nut: read_timestamp failed.",
        ),
    ] {
        let (frames, error) = error_of(name);
        let DecodeError::Damaged { message: found, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!((frames, found.as_str()), (decoded, message), "{name}");
    }
}

#[test]
fn a_gif_or_animated_png_without_the_mark_that_ends_it_is_damaged() {
    // Why: `docs/adr/0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md`.
    const GIF: &str = "the GIF ends without the trailer that ends every GIF";
    const APNG: &str = "the animated PNG ends without the IEND chunk that ends every PNG";
    for (name, decoded, message) in [
        ("damaged-gif-without-its-trailer.gif", 3, GIF),
        ("damaged-gif-cut-before-its-last-frame.gif", 2, GIF),
        ("damaged-apng-without-its-end.apng", 31, APNG),
        ("damaged-apng-cut-before-its-last-frame.apng", 2, APNG),
        // FFmpeg reads the first data chunk of the last frame as the whole frame.
        (
            "damaged-apng-cut-between-the-chunks-of-its-last-frame.apng",
            3,
            APNG,
        ),
        // FFmpeg stops at the type of the IEND chunk and reads every frame.
        ("damaged-apng-cut-inside-its-iend-chunk.apng", 3, APNG),
        // FFmpeg stops at the data chunk named IEND and reads the chunk before it as the last
        // frame.
        ("damaged-apng-with-a-data-chunk-named-iend.apng", 3, APNG),
        // FFmpeg stops at the chunk named IEND, whose CRC is not that of an IEND chunk.
        (
            "damaged-apng-with-an-empty-chunk-named-iend-before-its-last-frame.apng",
            2,
            APNG,
        ),
    ] {
        let (frames, error) = error_of(name);
        let DecodeError::Damaged { message: found, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!((frames, found.as_str()), (decoded, message), "{name}");
    }
}

/// Why: `docs/adr/0615-an-animated-webp-is-held-against-the-length-its-header-states.md`.
#[test]
fn an_animated_webp_of_another_length_than_its_header_states_is_damaged() {
    for (name, decoded, message) in [
        (
            "damaged-webp-cut-between-two-frames.webp",
            2,
            "the WebP header states a file of 1124 bytes, and the file has 152",
        ),
        // FFmpeg reads all 20 frames, and libwebp the 2 before the stated end.
        (
            "damaged-webp-frames-after-its-stated-end.webp",
            20,
            "the WebP header states a file of 152 bytes, and a frame of the animation ends at byte \
             204",
        ),
    ] {
        let (frames, error) = error_of(name);
        let DecodeError::Damaged { message: found, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!((frames, found.as_str()), (decoded, message), "{name}");
    }
}

/// FFmpeg reads the bytes as a chunk of the largest length there is, which it refuses.
#[test]
fn bytes_after_an_animated_webp_that_ffmpeg_refuses_are_damage() {
    let (frames, error) = error_of("damaged-webp-bytes-after-its-stated-end.webp");
    assert_eq!(frames, 20);
    assert!(matches!(error, DecodeError::Damaged { .. }), "{error:?}");
}

#[test]
fn a_gif_or_animated_png_cut_inside_a_frame_is_damaged_in_ffmpegs_reading() {
    for (name, said) in [
        (
            "damaged-gif-cut-inside-its-last-frame.gif",
            "gif: LZW decode failed",
        ),
        (
            "damaged-apng-cut-inside-its-last-frame.apng",
            "the container marks the packet as corrupt",
        ),
    ] {
        let (frames, error) = error_of(name);
        let DecodeError::Damaged { message, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!((frames, message.as_str()), (2, said), "{name}");
    }
}

#[test]
fn a_complete_file_of_a_container_that_states_its_length_reads_to_its_end_without_a_note() {
    for (name, count) in [
        ("mjpeg-420-full-range.avi", 3),
        ("av1.ivf", 3),
        ("h264.flv", 3),
        ("h264-420-8-bt709.mp4", 9),
        ("wmv2.asf", 3),
        ("wmv2-small-packets.asf", 3),
        ("theora.ogv", 3),
        // The last two frames repeat the first as packets without data.
        ("theora-repeated-frames.ogv", 1),
        ("raw-yuv420p.nut", 3),
        ("mpeg2.mxf", 3),
        ("mpeg2-long.mxf", 48),
        ("gif-transparent.gif", 3),
        ("apng-rgba-8.apng", 3),
        ("apng-frames-of-two-chunks.apng", 3),
        ("untagged-flash-lossless.webp", 20),
        ("webp-text-after-its-stated-end.webp", 20),
    ] {
        let (frames, notes) = decoded(name);
        assert_eq!(frames.len(), count, "{name}");
        assert_eq!(notes.unstated_length, None, "{name}");
    }
}

#[test]
fn a_file_written_to_a_pipe_states_no_length() {
    for name in [
        "unstated-length-written-to-a-pipe.avi",
        "unstated-length-written-to-a-pipe.ivf",
        "unstated-length-written-to-a-pipe.flv",
        "unstated-length-written-to-a-pipe.asf",
        "unstated-length-written-to-a-pipe.webp",
    ] {
        let (frames, notes) = decoded(name);
        assert_eq!(frames.len(), 3, "{name}");
        assert_eq!(
            notes.unstated_length,
            Some(UnstatedLength::default()),
            "{name}"
        );
    }
}

#[test]
fn fragmented_mp4_without_a_total_duration_notes_unstated_length() {
    for (name, count) in [
        ("fragmented.mp4", 9),
        ("fragmented-stops-after-first-fragment.mp4", 3),
        ("fragmented-stops-after-second-fragment.mp4", 6),
        ("fragmented-mdat-to-eof.mp4", 9),
    ] {
        let (frames, notes) = decoded(name);
        assert_eq!(frames.len(), count, "{name}");
        assert_eq!(
            notes.unstated_length,
            Some(UnstatedLength::default()),
            "{name}"
        );
    }
}

#[test]
fn fragmented_mp4_with_a_broken_box_size_is_damaged() {
    for (name, count, message) in [
        (
            "damaged-fragmented-cut-in-audio.mp4",
            4,
            "the MP4 mdat box at byte 3313 states a size of 1458 bytes, and only 1387 bytes fit",
        ),
        (
            "damaged-fragmented-large-mdat.mp4",
            4,
            "the MP4 mdat box at byte 3313 states a size of 268435456 bytes, and only 3629 bytes fit",
        ),
        (
            "damaged-fragmented-large-moov.mp4",
            7,
            "the MP4 moov box at byte 28 states a size of 7042 bytes, and only 6914 bytes fit",
        ),
        (
            "damaged-fragmented-large-mvex.mp4",
            7,
            "the MP4 mvex box at byte 1070 states a size of 6942 bytes, and only 133 bytes fit",
        ),
        (
            "damaged-fragmented-small-mdat.mp4",
            4,
            "the MP4 box at byte 3429 states a size of 3073169088 bytes, and only 3513 bytes fit",
        ),
    ] {
        let (frames, error) = error_of(name);
        let DecodeError::Damaged { message: found, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!((frames, found.as_str()), (count, message), "{name}");
    }
}

/// The index still finds all 9 pictures, of which the decoder holds 2 when the reading ends. Why:
/// `docs/adr/0734-bytes-after-the-last-box-of-an-mp4-file-are-left-alone.md`.
#[test]
fn an_mp4_file_cut_in_the_sound_after_its_last_picture_is_damaged() {
    for (name, message) in [
        (
            "damaged-cut-in-the-sound-without-an-edit-list.mp4",
            "the MP4 mdat box at byte 1533 states a size of 4845 bytes, and only 4493 bytes fit",
        ),
        (
            "damaged-cut-in-the-sound-with-an-edit-list.mp4",
            "the MP4 mdat box at byte 1617 states a size of 4845 bytes, and only 4493 bytes fit",
        ),
    ] {
        let (frames, error) = error_of(name);
        let DecodeError::Damaged { message: found, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!((frames, found.as_str()), (7, message), "{name}");
    }
}

/// No tool writes such a table, whether it times the pictures before the fragments of a
/// fragmented file or those of the track it reads among two. Why the file is refused:
/// `docs/adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md`.
#[test]
fn an_mp4_or_mov_file_whose_sample_table_contradicts_itself_is_damaged() {
    for (name, stream, message) in [
        (
            "damaged-sample-table-timing-24-of-25-pictures.mov",
            None,
            "the sample table of the video track times 24 pictures and holds 25",
        ),
        (
            "damaged-sample-table-before-fragments-timing-9-of-10-pictures.mp4",
            None,
            "the sample table of the video track times 9 pictures and holds 10",
        ),
        (
            "damaged-sample-table-of-second-video-track-timing-9-of-10-pictures.mp4",
            Some(1),
            "the sample table of the video track times 9 pictures and holds 10",
        ),
        (
            "damaged-sample-table-sizes-26-stated-25-held.mp4",
            None,
            "the MP4 stsz box at byte 6183 states 26 samples and holds 100 bytes of sizes, where \
             they take 104",
        ),
    ] {
        let options = Options { stream, ..once() };
        let (frames, error) = ending(name, &options);
        let Some(DecodeError::Damaged { message: found, .. }) = error else {
            panic!("{name}, stream {stream:?}: {error:?}");
        };
        assert_eq!(
            (frames, found.as_str()),
            (0, format!("{message}, which no tool writes").as_str()),
            "{name}, stream {stream:?}"
        );
    }
}

/// Sample tables as real tools lay them out open past seizurecheck's reading of them, with every
/// picture: other tracks beside the video, a variable frame rate with a turn, a second video
/// track, DASH-style fragments with an empty table in the moov box and fragments after pictures
/// the moov box times. A damaged table of a track seizurecheck does not read leaves the file
/// open.
#[test]
fn mp4_and_mov_files_as_tools_write_them_open_past_their_sample_table() {
    for (name, stream, pictures) in [
        ("sample-table-beside-timecode-and-audio.mov", None, 25),
        ("sample-table-variable-rate-turned-with-audio.mp4", None, 59),
        ("sample-table-of-two-video-tracks.mp4", None, 25),
        ("sample-table-of-two-video-tracks.mp4", Some(1), 10),
        ("sample-table-in-dash-fragments.mp4", None, 50),
        ("sample-table-before-fragments.mp4", None, 50),
        (
            "damaged-sample-table-of-second-video-track-timing-9-of-10-pictures.mp4",
            None,
            25,
        ),
    ] {
        let options = Options { stream, ..once() };
        let (decoded, error) = ending(name, &options);
        assert!(error.is_none(), "{name}, stream {stream:?}: {error:?}");
        assert_eq!(decoded, pictures, "{name}, stream {stream:?}");
    }
}

#[test]
fn fragmented_mp4_with_a_movie_duration_still_notes_unstated_video_length() {
    for (name, count) in [
        (
            "fragmented-with-total-duration-stops-after-second-fragment.mp4",
            6,
        ),
        ("fragmented-with-total-duration.mp4", 9),
    ] {
        let (frames, notes) = decoded(name);
        assert_eq!(frames.len(), count, "{name}");
        assert_eq!(
            notes.unstated_length,
            Some(UnstatedLength::default()),
            "{name}"
        );
    }
}
