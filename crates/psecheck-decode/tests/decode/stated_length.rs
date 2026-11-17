//! A container that states the length of the whole file shows a cut at a frame boundary, and one
//! written to a pipe states none. Why:
//! `docs/adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md`.
//!
//! Each `damaged-cut-at-a-frame-boundary` copy is a complete fixture of three frames, cut where
//! the packet with the third frame starts, and each `unstated-length-written-to-a-pipe` file
//! holds three frames that FFmpeg wrote to a pipe.

use crate::{decoded, error_of};
use psecheck_decode::{DecodeError, UnstatedLength};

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
fn a_complete_file_of_a_container_that_states_its_length_reads_to_its_end_without_a_note() {
    for (name, count) in [
        ("mjpeg-420-full-range.avi", 3),
        ("av1.ivf", 3),
        ("h264.flv", 3),
        ("wmv2.asf", 3),
        ("wmv2-small-packets.asf", 3),
        ("theora.ogv", 3),
        // The last two frames repeat the first as packets without data.
        ("theora-repeated-frames.ogv", 1),
        ("raw-yuv420p.nut", 3),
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
