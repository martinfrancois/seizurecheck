//! H.264 and HEVC streams whose sequence parameter sets describe the colours in different ways.
//! FFmpeg can give a frame the colour tags of another set than its own, so such a stream gets no
//! verdict. Why:
//! `docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md`.

use crate::{frames, not_read, once};

#[test]
fn sets_that_describe_the_colours_differently_are_not_read() {
    for (name, codec, first, then) in [
        (
            "unproven-colour-description-after-none.h264",
            "H.264",
            "none",
            "narrow range, primaries 1, transfer function 1, matrix 1",
        ),
        (
            "unproven-no-colour-description-after-one.h264",
            "H.264",
            "narrow range, primaries 1, transfer function 1, matrix 1",
            "none",
        ),
        (
            "unproven-full-range-after-no-colour-description.h264",
            "H.264",
            "none",
            "full range and no colours",
        ),
        (
            "colour-changes.h264",
            "H.264",
            "narrow range, primaries 1, transfer function 1, matrix 1",
            "narrow range, primaries 6, transfer function 6, matrix 6",
        ),
        // x265 writes a video signal type without colours where none are stated.
        (
            "unproven-colour-description-after-none.hevc",
            "HEVC",
            "narrow range and no colours",
            "narrow range, primaries 1, transfer function 1, matrix 1",
        ),
        (
            "unproven-no-colour-description-after-one.hevc",
            "HEVC",
            "narrow range, primaries 1, transfer function 1, matrix 1",
            "narrow range and no colours",
        ),
    ] {
        let reason = not_read(name);
        assert!(
            reason.starts_with(&format!(
                "the sequence parameter sets of the {codec} stream describe the colours in two \
                 ways ({first}, then {then})"
            )),
            "{name}: {reason}"
        );
    }
}

#[test]
fn sets_that_describe_the_colours_alike_are_read() {
    for name in [
        "colour-description-twice.h264",
        "colour-description-twice.hevc",
    ] {
        assert_eq!(frames(name, &once()).len(), 6, "{name}");
    }
}
