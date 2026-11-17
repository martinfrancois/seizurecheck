//! An ASF file whose data packets hold more frames of the video than FFmpeg reads gets no
//! verdict. FFmpeg's ASF reader takes the padding of a data packet as part of the packet length
//! that GStreamer's `asfmux` writes without it. Why:
//! `docs/adr/0230-an-asf-file-whose-packets-hold-more-frames-than-ffmpeg-reads-gets-no-verdict.md`.

use crate::{decoded, error_of};
use psecheck_decode::{DecodeError, UnstatedLength};

#[test]
fn an_asf_file_whose_packets_hold_more_frames_than_ffmpeg_reads_is_not_read() {
    let name = "asfmux-packet-length-without-its-padding.asf";
    let (decoded, error) = error_of(name);
    let DecodeError::NotRead { reason, .. } = error else {
        panic!("{name} is not refused as unread: {error}");
    };
    assert_eq!(
        reason,
        "an ASF file whose data packets hold 3 frames of the video, of which FFmpeg reads 2, so a \
         verdict would leave the others out"
    );
    assert_eq!(decoded, 2);
}

/// A file that FFmpeg wrote to a pipe and that is cut in its second frame: the cut-off frame ends
/// in no whole packet, and FFmpeg hands on the first alone, as the count does.
#[test]
fn a_file_written_to_a_pipe_and_cut_in_a_frame_is_read() {
    let name = "written-to-a-pipe-and-cut-in-the-second-frame.asf";
    let (frames, notes) = decoded(name);
    assert_eq!(frames.len(), 1);
    assert_eq!(notes.unstated_length, Some(UnstatedLength::default()));
}
