//! Files with streams the decoder does not analyse. An error FFmpeg reports about such a stream
//! leaves the video alone, and an error about the video ends the decoding. Why:
//! `docs/adr/0191-an-error-about-a-stream-seizurecheck-does-not-analyse-does-not-end-the-decoding.md`.

use crate::{damage, frames, once};

#[test]
fn audio_that_starts_inside_a_frame_leaves_the_video_alone() {
    // The first audio packet holds no frame header, as in a recording cut out of a longer
    // stream. In a transport stream the decoder knows the audio stream before FFmpeg looks at
    // the packets, and in a program stream only after.
    for name in [
        "audio-starts-inside-a-frame.ts",
        "audio-starts-inside-a-frame.mpg",
    ] {
        assert_eq!(frames(name, &once()).len(), 9, "{name}");
    }
}

#[test]
fn damage_that_hits_the_video_too_ends_the_decoding() {
    let message = damage("damaged-audio-and-video.ts");
    assert!(message.starts_with("mpeg2video: end mismatch"), "{message}");
}
