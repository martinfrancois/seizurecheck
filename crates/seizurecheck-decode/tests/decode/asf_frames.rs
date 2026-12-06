//! An ASF file whose data packets hold more frames of the video than FFmpeg reads gets no
//! verdict. FFmpeg's ASF reader takes the padding of a data packet as part of the packet length
//! that GStreamer's `asfmux` writes without it. Why:
//! `docs/adr/0230-an-asf-file-whose-packets-hold-more-frames-than-ffmpeg-reads-gets-no-verdict.md`.

use crate::{decoded, error_of};
use seizurecheck_decode::{DecodeError, UnstatedLength};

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

fn parsed_codec_is_complete(codec: &str, read: u64, yielded: usize) {
    for suffix in ["", "-split-objects", "-header-object"] {
        let control = format!("asf-{codec}{suffix}.asf");
        assert_eq!(decoded(&control).0.len(), 50, "{control}");
    }
    let name = format!("asf-{codec}-overstated-padding.asf");
    let (frames, error) = error_of(&name);
    let DecodeError::NotRead { reason, .. } = error else {
        panic!("{name}: yielded {frames} frames, ended with {error:?}");
    };
    assert_eq!(
        reason,
        format!(
            "an ASF file whose data packets hold 50 frames of the video, of which FFmpeg reads \
             {read}, so a verdict would leave the others out"
        )
    );
    assert_eq!(frames, yielded, "{name}");
}

#[test]
fn h264_pictures_skipped_by_the_asf_reader_are_not_read() {
    parsed_codec_is_complete("h264", 15, 15);
}

#[test]
fn hevc_pictures_skipped_by_the_asf_reader_are_not_read() {
    parsed_codec_is_complete("hevc", 15, 15);
}

#[test]
fn mpeg4_pictures_skipped_by_the_asf_reader_are_not_read() {
    parsed_codec_is_complete("mpeg4", 7, 7);
}

#[test]
fn mpeg2_pictures_skipped_by_the_asf_reader_are_not_read() {
    parsed_codec_is_complete("mpeg2", 28, 27);
}

#[test]
fn several_slices_are_one_picture_and_audio_objects_are_not_video() {
    for name in [
        "asf-h264-multiple-slices.asf",
        "asf-hevc-multiple-slices.asf",
    ] {
        assert_eq!(decoded(name).0.len(), 3, "{name}");
    }
    assert_eq!(decoded("asf-h264-after-audio.asf").0.len(), 50);
}
