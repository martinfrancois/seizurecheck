//! Streams whose headers describe the colours in different ways: the sequence parameter sets of
//! H.264 and HEVC, the sequence headers of AV1, the visual object headers of MPEG-4 Part 2, the
//! colour chunks of PNG pictures and the range comment of Motion JPEG pictures. FFmpeg can give a
//! frame the colour tags of another header than its own, so such a stream gets no verdict. Why:
//! `docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md`
//! and `docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`.

use crate::{error_of, frames, not_read, once};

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
fn headers_of_other_codecs_that_describe_the_colours_differently_are_not_read() {
    /// What an AV1 stream of libaom and FFmpeg's MPEG-4 encoder state without colours.
    const AV1_NONE: &str = "narrow range and no colours";
    const BT709: &str = "narrow range, primaries 1, transfer function 1, matrix 1";
    for (name, headers, first, then) in [
        (
            "unproven-colour-description-after-none.obu",
            "the sequence headers of the AV1 stream",
            AV1_NONE,
            BT709,
        ),
        (
            "unproven-no-colour-description-after-one.obu",
            "the sequence headers of the AV1 stream",
            BT709,
            AV1_NONE,
        ),
        (
            "unproven-colour-description-after-none.avi",
            "the visual object headers of the MPEG-4 Part 2 stream",
            "none",
            BT709,
        ),
        (
            "unproven-no-colour-description-after-one.avi",
            "the visual object headers of the MPEG-4 Part 2 stream",
            BT709,
            "none",
        ),
        // The frames of the first part have no visual object header at all.
        (
            "unproven-colour-description-after-no-header.avi",
            "the visual object headers of the MPEG-4 Part 2 stream",
            "none",
            BT709,
        ),
    ] {
        let reason = not_read(name);
        assert!(
            reason.starts_with(&format!(
                "{headers} describe the colours in two ways ({first}, then {then})"
            )),
            "{name}: {reason}"
        );
    }
    for (name, first, then) in [
        (
            "unproven-colour-chunks-after-none.mkv",
            "none",
            "cICP and gAMA",
        ),
        (
            "unproven-no-colour-chunks-after-some.mkv",
            "cICP and gAMA",
            "none",
        ),
        // The last picture has its `gAMA` chunk after its data.
        (
            "unproven-colour-chunk-after-the-picture-data.mkv",
            "cICP and gAMA",
            "cICP and IDAT and gAMA",
        ),
    ] {
        let reason = not_read(name);
        assert!(
            reason.starts_with(&format!(
                "the pictures of the PNG stream state the colours in two ways (colour chunks \
                 {first}, then {then})"
            )),
            "{name}: {reason}"
        );
    }
    // The five pictures before the one with the chunk after its data are handed out.
    assert_eq!(
        error_of("unproven-colour-chunk-after-the-picture-data.mkv").0,
        5
    );
    for (name, first, then) in [
        ("unproven-no-range-comment-after-one.avi", "with", "without"),
        ("unproven-range-comment-after-none.avi", "without", "with"),
    ] {
        let reason = not_read(name);
        assert!(
            reason.starts_with(&format!(
                "the pictures of the Motion JPEG stream state the range in two ways ({first} the \
                 comment CS=ITU601, then {then})"
            )),
            "{name}: {reason}"
        );
    }
}

#[test]
fn headers_that_describe_the_colours_alike_are_read() {
    for name in [
        "colour-description-twice.h264",
        "colour-description-twice.hevc",
        "colour-description-twice.obu",
        "colour-description-twice.avi",
        "colour-chunks-twice.mkv",
        "range-comment-twice.avi",
    ] {
        assert_eq!(frames(name, &once()).len(), 6, "{name}");
    }
}

#[test]
fn a_theora_header_in_the_packets_is_not_read() {
    // The second of two Theora streams chained in one Ogg file brings its headers as packets.
    let name = "unproven-theora-header-in-the-packets.ogv";
    assert_eq!(
        not_read(name),
        "the Theora stream has a header among the packets of its frames, and FFmpeg can give the \
         frames after it the colour tags of the header before"
    );
    // The three frames of the first stream come before the refusal.
    assert_eq!(error_of(name).0, 3);
}
