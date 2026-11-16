//! Streams with an alternative transfer characteristics message, which HLG broadcasts carry. A
//! stream gets a verdict on the message's transfer function only where every part of it that
//! FFmpeg reads on its own carries the same message. Why:
//! `docs/adr/0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md`.

use psecheck_core::colour::Transfer;

use crate::{frames, not_read, once, open};

#[test]
fn hlg_streams_with_the_message_in_every_part_are_read_as_hlg() {
    for (name, count) in [
        ("hevc-hlg-message-every-sequence.mp4", 9),
        ("h264-hlg-message-every-packet.mkv", 3),
        ("transfer-message-twice.hevc", 6),
    ] {
        assert_eq!(
            open(name, &once()).info().format.colour.transfer,
            Transfer::Hlg,
            "{name}"
        );
        assert_eq!(frames(name, &once()).len(), count, "{name}");
    }
}

#[test]
fn streams_with_the_message_in_some_parts_are_not_read() {
    const SEQUENCES: &str = "the HEVC stream has coded video sequences with an alternative \
                             transfer characteristics message (transfer function 18) and coded \
                             video sequences without one";
    for (name, reason) in [
        ("unproven-no-transfer-message-after-one.hevc", SEQUENCES),
        ("unproven-transfer-message-after-none.hevc", SEQUENCES),
        (
            "unproven-other-transfer-message.hevc",
            "the alternative transfer characteristics messages of the HEVC stream state two \
             transfer functions (18, then 16)",
        ),
        // FFmpeg's frame threads would give the frames of the packets without the message the
        // transfer function of the sets or of the message, by the thread that decodes them.
        (
            "unproven-h264-hlg-message-in-key-frames.mkv",
            "the H.264 stream has packets with an alternative transfer characteristics message \
             (transfer function 18) and packets without one",
        ),
    ] {
        let found = not_read(name);
        assert!(found.starts_with(reason), "{name}: {found}");
    }
}
