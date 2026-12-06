//! Macroblock syntax that the standards forbid ends the decoding, and the same streams without
//! it decode. `tests/fixtures/README.md` says what each file holds and which clause forbids it.

use seizurecheck_decode::{DecodeError, Position};

use crate::{decoded, error_of};

/// FFmpeg's message for a picture it refuses without a line of its own in its log.
const INVALID_DATA: &str = "Invalid data found when processing input";

/// Asserts that each file ends in this damage error: after the given number of decoded frames,
/// with the packet of the damaged picture at the given byte, and with the given message. The
/// decoder holds an I or P picture back until the next one is decoded, so damage in the first
/// I picture or in the P picture after it comes before any frame, and damage in the B picture
/// after one.
fn damaged(files: &[(&str, u64, u64, &str)]) {
    let measured: Vec<(&str, usize, DecodeError)> = files
        .iter()
        .map(|&(name, ..)| {
            let (decoded, error) = error_of(name);
            (name, decoded, error)
        })
        .collect();
    let expected: Vec<(&str, usize, DecodeError)> = files
        .iter()
        .map(|&(name, frame, packet, message)| {
            let position = Position {
                frame,
                byte: Some(packet),
            };
            let message = message.to_owned();
            (
                name,
                usize::try_from(frame).expect("a small count"),
                DecodeError::Damaged { position, message },
            )
        })
        .collect();
    assert_eq!(measured, expected);
}

/// Asserts that each file decodes to the given number of frames of 64 pixels by the given lines.
fn decodes(files: &[(&str, usize)], lines: u32) {
    for &(name, count) in files {
        let (frames, _) = decoded(name);
        assert_eq!(frames.len(), count, "{name}");
        assert_eq!(
            (frames[0].format().width, frames[0].format().height),
            (64, lines),
            "{name}"
        );
    }
}

#[test]
fn dual_prime_in_a_b_picture_is_damaged() {
    damaged(&[
        (
            "damaged-dual-prime-in-a-b-picture-both.m2v",
            1,
            294,
            "mpeg2video: MT_DMV outside a P picture",
        ),
        (
            "damaged-dual-prime-in-a-b-picture-forward.m2v",
            1,
            294,
            "mpeg2video: MT_DMV outside a P picture",
        ),
        (
            "damaged-dual-prime-in-a-b-picture-backward.m2v",
            1,
            294,
            "mpeg2video: MT_DMV outside a P picture",
        ),
    ]);
}

#[test]
fn dual_prime_in_a_p_picture_and_frame_prediction_in_a_b_picture_decode() {
    decodes(
        &[
            ("mpeg2-dual-prime-in-a-p-picture.m2v", 2),
            ("mpeg2-dual-prime-in-a-p-picture-before-a-b-picture.m2v", 3),
            ("mpeg2-frame-prediction-in-a-b-picture-both.m2v", 3),
            ("mpeg2-frame-prediction-in-a-b-picture-forward.m2v", 3),
            ("mpeg2-frame-prediction-in-a-b-picture-backward.m2v", 3),
        ],
        64,
    );
}

#[test]
fn a_picture_that_ends_in_skipped_macroblocks_is_damaged() {
    damaged(&[
        (
            "damaged-picture-ends-in-skipped-macroblocks-p.m2v",
            0,
            117,
            "mpeg2video: skipped macroblock at the end of the picture",
        ),
        (
            "damaged-picture-ends-in-skipped-macroblocks-b.m2v",
            1,
            211,
            "mpeg2video: skipped macroblock at the end of the picture",
        ),
        (
            "damaged-picture-ends-in-skipped-macroblocks-p.m1v",
            0,
            98,
            "mpeg1video: skipped macroblock at the end of the picture",
        ),
        (
            "damaged-picture-ends-in-skipped-macroblocks-b.m1v",
            1,
            183,
            "mpeg1video: skipped macroblock at the end of the picture",
        ),
        (
            "damaged-skip-past-the-picture-end.m2v",
            0,
            117,
            "mpeg2video: skipped macroblock at the end of the picture",
        ),
        (
            "damaged-skip-past-the-picture-end.m1v",
            0,
            98,
            "mpeg1video: skipped macroblock at the end of the picture",
        ),
    ]);
}

#[test]
fn a_skip_or_a_slice_that_leaves_its_place_is_damaged() {
    damaged(&[
        (
            "damaged-skip-short-of-the-picture-end.m2v",
            0,
            117,
            "mpeg2video: Invalid mb type in P-frame at 3 2",
        ),
        ("damaged-skip-over-a-row-end.m2v", 0, 117, INVALID_DATA),
        ("damaged-slice-over-a-row-end.m2v", 0, 117, INVALID_DATA),
        (
            "damaged-skip-after-an-intra-macroblock-in-a-b-picture.m2v",
            1,
            211,
            "mpeg2video: skip with previntra",
        ),
    ]);
}

#[test]
fn skipped_macroblocks_between_coded_ones_decode() {
    decodes(
        &[
            ("mpeg2-skip-inside-a-row-p.m2v", 2),
            ("mpeg2-skip-inside-a-row-b.m2v", 3),
            ("mpeg1-skip-inside-a-row-p.m1v", 2),
            ("mpeg1-skip-inside-a-row-b.m1v", 3),
            ("mpeg1-skip-over-a-row-end.m1v", 2),
        ],
        48,
    );
}

#[test]
fn macroblock_stuffing_is_damaged_in_mpeg_2_only() {
    damaged(&[
        (
            "damaged-macroblock-stuffing-p.m2v",
            0,
            117,
            "mpeg2video: macroblock stuffing in MPEG-2",
        ),
        (
            "damaged-macroblock-stuffing-b.m2v",
            1,
            211,
            "mpeg2video: macroblock stuffing in MPEG-2",
        ),
    ]);
    decodes(
        &[
            ("mpeg2-without-macroblock-stuffing-p.m2v", 2),
            ("mpeg2-without-macroblock-stuffing-b.m2v", 3),
            ("mpeg1-macroblock-stuffing-p.m1v", 2),
            ("mpeg1-macroblock-stuffing-b.m1v", 3),
        ],
        48,
    );
}

#[test]
fn an_intra_dc_outside_its_range_is_damaged() {
    damaged(&[
        ("damaged-dc-below-zero.m2v", 0, 0, INVALID_DATA),
        ("damaged-dc-below-zero-at-10-bits.m2v", 0, 0, INVALID_DATA),
        ("damaged-dc-size-9.m2v", 0, 0, INVALID_DATA),
        (
            "damaged-dc-size-9.m1v",
            0,
            0,
            "mpeg1video: ac-tex damaged at 0 0",
        ),
    ]);
}

#[test]
fn an_intra_dc_at_the_edges_of_its_range_decodes() {
    decodes(
        &[
            ("mpeg2-dc-edges.m2v", 2),
            ("mpeg2-dc-edges-at-10-bits.m2v", 2),
            ("mpeg1-dc-edges.m1v", 2),
            ("mpeg1-dc-below-zero.m1v", 2),
        ],
        48,
    );
}
