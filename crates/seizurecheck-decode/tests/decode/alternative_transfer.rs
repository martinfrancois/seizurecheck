//! Streams with an alternative transfer characteristics message, which HLG broadcasts carry. A
//! stream gets a verdict on the message's transfer function only where every coded video sequence
//! carries the same message. Why:
//! `docs/adr/0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md`,
//! as narrowed by
//! `docs/adr/0201-every-coded-video-sequence-carries-the-alternative-transfer-message-and-an-unspecified-one-counts.md`.

use seizurecheck_core::colour::Transfer;

use crate::{frames, not_read, once, open};

#[test]
fn hlg_streams_with_the_message_in_every_sequence_are_read_as_hlg() {
    for (name, count) in [
        ("hevc-hlg-message-every-sequence.mp4", 9),
        ("h264-hlg-message-every-packet.mkv", 3),
        ("h264-hlg-message-in-key-frames.mkv", 9),
        ("h264-hlg-message-in-key-frames-of-two-slices.mkv", 9),
        ("transfer-message-twice.hevc", 6),
        ("h264-transfer-message-twice.h264", 6),
    ] {
        assert_eq!(
            open(name, &once()).info().format.colour.transfer,
            Transfer::Hlg,
            "{name}"
        );
        let frames = frames(name, &once());
        assert_eq!(frames.len(), count, "{name}");
        assert!(
            frames
                .iter()
                .all(|frame| frame.format().colour.transfer == Transfer::Hlg),
            "{name}"
        );
    }
}

#[test]
fn streams_with_the_message_in_some_parts_are_not_read() {
    const HEVC: &str = "the HEVC stream has coded video sequences with an alternative transfer \
                        characteristics message (transfer function 18) and coded video sequences \
                        without one";
    const H264: &str = "the H.264 stream has coded video sequences with an alternative transfer \
                        characteristics message (transfer function 18) and coded video sequences \
                        without one";
    for (name, reason) in [
        ("unproven-no-transfer-message-after-one.hevc", HEVC),
        (
            "unproven-transfer-message-after-none.hevc",
            "the HEVC stream has pictures before its first alternative transfer characteristics \
             message (transfer function 18)",
        ),
        (
            "unproven-other-transfer-message.hevc",
            "the alternative transfer characteristics messages of the HEVC stream state two \
             transfer functions (18, then 16)",
        ),
        ("unproven-h264-no-transfer-message-after-one.h264", H264),
        (
            "unproven-h264-transfer-message-after-none.h264",
            "the H.264 stream has pictures before its first alternative transfer characteristics \
             message (transfer function 18)",
        ),
        (
            "unproven-h264-other-transfer-message.h264",
            "the alternative transfer characteristics messages of the H.264 stream state two \
             transfer functions (18, then 16)",
        ),
        // After a message of an unspecified transfer function FFmpeg can give the frames the
        // transfer function of the set.
        (
            "unproven-h264-unspecified-transfer-message-after-hlg.h264",
            "the alternative transfer characteristics messages of the H.264 stream state two \
             transfer functions (18, then 2)",
        ),
        (
            "unproven-unspecified-transfer-message-after-hlg.hevc",
            "the alternative transfer characteristics messages of the HEVC stream state two \
             transfer functions (18, then 2)",
        ),
    ] {
        let found = not_read(name);
        assert!(found.starts_with(reason), "{name}: {found}");
    }
}
