//! HEVC streams of which FFmpeg returns pictures after one that is shown later. Why:
//! `docs/adr/0616-an-hevc-stream-whose-pictures-ffmpeg-returns-out-of-order-gets-no-verdict.md`.
//!
//! Each file is made from `hevc-open-groups.ts`, whose sequence parameter sets state that 2 pictures can come
//! before one that is shown earlier, and that 5 have to be kept. In all but the last file one bit of these
//! sets is changed.

use seizurecheck_decode::{DecodeError, Options};

use crate::{decoded, ending, once};

#[test]
fn a_stream_whose_pictures_ffmpeg_returns_out_of_order_ends_the_decoding() {
    // Each file with how many frames come before the error.
    let files = [
        // FFmpeg returns the frames 0, 2, 1, 3, 4, 6, 5 and so on.
        ("hevc-pictures-further-out-of-order-than-stated.hevc", 2),
        ("hevc-pictures-further-out-of-order-than-stated.ts", 2),
        ("hevc-pictures-further-out-of-order-than-stated.mp4", 2),
        // The frames 0, 1, 2, 3, 4, 6, 8, 5, 7 and so on.
        ("hevc-more-pictures-to-keep-than-stated.hevc", 7),
        // The frames 0 to 8, 12, 9, 10, 11, 13 and so on: FFmpeg overlooks the end of a sequence.
        ("hevc-end-of-sequence-behind-a-delimiter.hevc", 10),
    ];
    for decode_threads in [1, 4] {
        let options = Options {
            decode_threads,
            ..once()
        };
        let found = files.map(|(name, _)| {
            let (frames, error) = ending(name, &options);
            let Some(DecodeError::NotRead { reason, .. }) = error else {
                panic!("{name} gives {error:?}");
            };
            assert_eq!(
                reason,
                "an HEVC stream whose pictures FFmpeg returns in another order than they are shown in",
                "{name}"
            );
            (name, frames)
        });
        assert_eq!(found, files, "{decode_threads} threads");
    }
}

#[test]
fn a_stream_that_states_the_right_numbers_keeps_every_picture() {
    assert_eq!(decoded("hevc-open-groups.ts").0.len(), 24);
}
