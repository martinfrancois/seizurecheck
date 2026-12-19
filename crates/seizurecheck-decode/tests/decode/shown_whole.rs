//! An error that FFmpeg's reader logs at the opening of a complete file is set aside only where
//! seizurecheck shows the file whole by other means. Why:
//! `docs/adr/0234-a-complete-flv-file-whose-metadata-ffmpeg-cannot-read-gets-a-verdict.md`.

use crate::{decoded, error_of};
use seizurecheck_decode::DecodeError;

/// GStreamer's `flvmux` pads the metadata with a string longer than FFmpeg's reader takes. The
/// metadata parses whole and states the size of the file, which the file has.
#[test]
fn an_flv_file_whose_metadata_states_its_size_reads_past_a_string_too_long_for_ffmpeg() {
    let (frames, notes) = decoded("flvmux-metadata-with-a-string-longer-than-ffmpeg-reads.flv");
    assert_eq!(frames.len(), 3);
    assert_eq!(notes.unstated_length, None);
}

#[test]
fn a_file_that_cannot_be_shown_whole_stays_damaged() {
    for (name, message) in [
        // The metadata states 3461 bytes, and the file has 3225.
        (
            "damaged-flvmux-cut-at-a-frame-boundary.flv",
            "flv: AMF_DATA_TYPE_STRING parsing failed",
        ),
        // Without the index, the file ends as a file cut at a packet boundary does.
        (
            "written-without-an-index.nut",
            "the final NUT index is missing or unreadable. This happens both when a recording \
             ends early and when it was written without an index. FFmpeg reported: nut: \
             read_timestamp failed.",
        ),
    ] {
        let (frames, error) = error_of(name);
        let DecodeError::Damaged { message: found, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!((frames, found.as_str()), (0, message), "{name}");
    }
}

#[test]
fn same_length_damage_to_the_last_flv_tag_is_refused() {
    for (name, at) in [
        ("damaged-flvmux-same-length-final-tag.flv", 3225),
        ("damaged-ffmpeg-same-length-final-tag.flv", 1341),
    ] {
        let (frames, error) = error_of(name);
        let DecodeError::Damaged { message, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!(frames, 2, "{name}");
        assert_eq!(
            message,
            format!("the FLV tag at byte {at} extends beyond the file")
        );
    }
}

#[test]
fn both_flv_writers_keep_their_three_intact_frames() {
    for name in [
        "h264.flv",
        "flvmux-metadata-with-a-string-longer-than-ffmpeg-reads.flv",
    ] {
        let (frames, notes) = decoded(name);
        assert_eq!(frames.len(), 3, "{name}");
        assert_eq!(notes.unstated_length, None, "{name}");
    }
}
