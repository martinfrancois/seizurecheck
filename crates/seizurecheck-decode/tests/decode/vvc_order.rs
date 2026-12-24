//! VVC streams of which FFmpeg returns pictures after one that is shown later. Why:
//! `docs/adr/0620-the-pictures-of-a-vvc-stream-are-held-against-the-order-counts-ffmpeg-logs.md`.
//!
//! The sequence parameter set of the stream states that 5 pictures can come before one that is shown
//! earlier. In the files of the first test one bit is changed, so that it states 3.

use seizurecheck_decode::{DecodeError, Options};

use crate::{decoded, ending, not_read, once};

#[test]
fn a_stream_whose_pictures_ffmpeg_returns_out_of_order_ends_the_decoding() {
    for name in [
        // Only the first packet has a time, so no time shows the wrong order.
        "vvc-pictures-further-out-of-order-than-stated.ts",
        "vvc-pictures-further-out-of-order-than-stated.mp4",
    ] {
        for decode_threads in [1, 4] {
            let options = Options {
                decode_threads,
                ..once()
            };
            let (frames, error) = ending(name, &options);
            let Some(DecodeError::NotRead { reason, .. }) = error else {
                panic!("{name} gives {error:?}");
            };
            assert_eq!(
                reason,
                "a VVC stream whose pictures FFmpeg returns in another order than they are shown in",
                "{name}"
            );
            // The second frame FFmpeg returns is shown before the first.
            assert_eq!(frames, 1, "{name}");
        }
    }
}

#[test]
fn a_sequence_that_ends_in_the_packet_before_a_random_access_picture_ends_the_decoding() {
    // Of the 15 pictures behind the random access picture that are shown before it, FFmpeg returns all.
    assert_eq!(
        not_read("vvc-sequence-end-in-the-packet-before.ts"),
        "a VVC stream in which a sequence ends in the packet before a random access picture, where FFmpeg \
         overlooks it and can return pictures that are not to be shown"
    );
}

#[test]
fn a_stream_that_states_the_right_number_keeps_every_picture() {
    assert_eq!(decoded("vvc-first-time-alone.ts").0.len(), 24);
    // Its picture order counts start again at frame 24.
    assert_eq!(decoded("vvc.mp4").0.len(), 48);
}
