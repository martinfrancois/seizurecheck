//! Streams whose headers describe the colours in different ways: the sequence parameter sets of
//! H.264 and HEVC, the sequence headers of AV1, the visual object headers of MPEG-4 Part 2, the
//! colour chunks of PNG pictures and the range comment of Motion JPEG pictures. FFmpeg can give a
//! frame the colour tags of another header than its own, so such a stream gets no verdict. H.264, HEVC,
//! AV1 and MPEG-4 Part 2 headers that each state every number in which they differ are the exception, which
//! the tests of `colour_changes` hold. Why:
//! `docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md`
//! and `docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`,
//! and for the exception
//! `docs/adr/0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md`.
//! A container that states other colours than its stream gets no verdict either, because players
//! differ in which of the two they show.

use seizurecheck_decode::DecodeError;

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
fn a_container_that_states_other_colours_than_its_stream_is_not_read() {
    // Each but the last is a stream copy of `h264-420-8-bt709.mp4`, whose `colr` box and stream
    // both state BT.709, narrow range, with one tag changed in the stream or in the container.
    // The last is a copy of `hevc-hlg-message-every-sequence.mp4` whose parameter sets state HLG
    // like its messages, so the BT.2020 curve of its `colr` box is no fallback of the stream. Why:
    // `docs/adr/0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md`.
    for (name, container, stream) in [
        (
            "unproven-srgb-in-the-stream-only.mp4",
            "transfer function bt709",
            "transfer function iec61966-2-1",
        ),
        (
            "unproven-srgb-in-the-stream-only.mkv",
            "transfer function bt709",
            "transfer function iec61966-2-1",
        ),
        (
            "unproven-srgb-in-the-container-only.mp4",
            "transfer function iec61966-2-1",
            "transfer function bt709",
        ),
        (
            "unproven-full-range-in-the-stream-only.mp4",
            "range narrow",
            "range full",
        ),
        (
            "unproven-hlg-in-the-parameter-sets-under-a-bt2020-container.mp4",
            "transfer function bt2020-10",
            "transfer function arib-std-b67",
        ),
    ] {
        let (decoded, error) = error_of(name);
        assert_eq!(decoded, 0, "{name}");
        let DecodeError::NotRead { reason, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert!(
            reason.starts_with(&format!(
                "the container states the colours with {container} and the stream with \
                 {stream}, and players differ in which of the two they show"
            )),
            "{name}: {reason}"
        );
    }
}

#[test]
fn a_container_and_a_stream_whose_tags_name_the_same_curve_are_read() {
    // The stream states the transfer function of SMPTE 170M, the container BT.709. Both are
    // curves of the standard-dynamic-range television systems, which seizurecheck measures alike.
    let video = frames("smpte170m-transfer-in-the-stream-only.mp4", &once());
    assert_eq!(video.len(), 9);
    // MXF has one label for gamma 2.2 and 2.8, which FFmpeg reads as 2.2, and the stream states
    // gamma 2.8.
    let video = frames("mpeg2-gamma28.mxf", &once());
    assert_eq!(video.len(), 3);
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
