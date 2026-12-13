//! A frame of an MPEG-2 stream coded as two field pictures is read when one packet holds both:
//! `docs/adr/0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md`.
//!
//! `tests/support/field_pictures.rs` writes each stream bit by bit and knows every sample a
//! decoder that follows the standard shows for it, so the frames here are compared with that
//! and not with what a decoder gave once.

use seizurecheck_core::frame::{Frame, Pixels};
use seizurecheck_decode::{DecodeError, Position};

use crate::support::field_pictures::{self, Stream};
use crate::{decoded, error_of, frames, once};

/// The stream a fixture holds.
fn stream(name: &str) -> Stream {
    field_pictures::fixtures()
        .into_iter()
        .find(|(known, _)| *known == name)
        .unwrap_or_else(|| panic!("{name} is no stream of field pictures"))
        .1
}

/// The frames of a file as [`Stream::frames`] gives them: the luma plane, then Cb, then Cr.
fn planes(file: &str) -> Vec<Vec<u8>> {
    frames(file, &once())
        .iter()
        .map(|frame| match frame.pixels() {
            Pixels::PlanarYCbCr { y, cb, cr, .. } => [y, cb, cr]
                .into_iter()
                .flatten()
                .map(|&sample| u8::try_from(sample).expect("8 bits a sample"))
                .collect(),
            Pixels::PlanarYCbCr8 { y, cb, cr, .. } => {
                [y, cb, cr].into_iter().flatten().copied().collect()
            }
            Pixels::PackedRgb(_) => panic!("{file} decodes to R'G'B'"),
        })
        .collect()
}

/// Checks that a file decodes to the first `shown` frames of the stream `name`.
fn assert_shows(file: &str, name: &str, shown: usize) {
    let expected = stream(name).frames();
    let decoded = planes(file);
    assert_eq!(decoded.len(), shown, "{file}");
    for (index, (decoded, expected)) in decoded.iter().zip(&expected).enumerate() {
        // Not `assert_eq`, which would print two frames.
        assert!(decoded == expected, "{file}: frame {index} differs");
    }
}

#[test]
fn every_frame_of_field_pictures_is_the_frame_the_standard_gives() {
    // I frames with a P field or with two I fields, P frames, B frames, both field orders,
    // 4:2:0 and 4:2:2 chroma, two and three macroblock rows a field, skipped macroblocks.
    for (name, shown) in [
        ("mpeg2-field-pictures-top-first", 10),
        ("mpeg2-field-pictures-bottom-first", 10),
        ("mpeg2-field-pictures-422", 10),
        ("mpeg2-field-pictures-with-i-fields", 10),
        ("mpeg2-field-pictures-with-skipped-macroblocks", 10),
    ] {
        assert_eq!(stream(name).frames().len(), shown, "{name}");
        assert_shows(&format!("{name}.m2v"), name, shown);
    }
}

#[test]
fn field_pictures_in_a_program_stream_and_a_transport_stream_give_the_same_frames() {
    assert_shows(
        "mpeg2-field-pictures-top-first.mpg",
        "mpeg2-field-pictures-top-first",
        10,
    );
    assert_shows(
        "mpeg2-field-pictures-bottom-first.ts",
        "mpeg2-field-pictures-bottom-first",
        10,
    );
}

#[test]
fn every_frame_of_field_pictures_is_one_frame_period_after_the_one_before() {
    for file in [
        "mpeg2-field-pictures-top-first.m2v",
        "mpeg2-field-pictures-top-first.mpg",
        "mpeg2-field-pictures-bottom-first.ts",
    ] {
        let times: Vec<_> = frames(file, &once()).iter().map(Frame::timestamp).collect();
        assert_eq!(times.len(), 10, "{file}");
        for pair in times.windows(2) {
            // The frame period of the streams is a 25th of a second: the ticks between two
            // frames, times 25 and the length of a tick, are one second.
            let ticks = pair[1].pts - pair[0].pts;
            assert_eq!(
                ticks * 25 * i64::from(pair[0].time_base.numerator()),
                i64::from(pair[0].time_base.denominator()),
                "{file}: {pair:?}"
            );
        }
    }
}

#[test]
fn b_field_pictures_of_an_open_group_at_the_start_are_left_out() {
    // The stream starts with the second group of a longer one: an I field with a P field, then
    // two B frames that predict from the group before. FFmpeg makes up a grey frame for the P
    // field and would decode the B frames from it. Decoded strictly it leaves them out, as it
    // does after an I frame picture.
    let name = "mpeg2-field-pictures-starting-with-an-open-group";
    let (shown, notes) = decoded(&format!("{name}.m2v"));
    assert_eq!(shown.len(), 7);
    assert_eq!(notes.b_pictures_without_a_forward_reference, 2);
    assert_shows(&format!("{name}.m2v"), name, 7);
}

#[test]
fn b_field_pictures_first_in_a_group_marked_closed_are_not_read() {
    // The stream that starts with an open group, with its groups marked closed. FFmpeg decodes
    // the two B frames after the first I frame with a grey frame in place of the group before,
    // and here the mark is false. The check of such a mark reads FFmpeg's motion vectors, which
    // were measured for frame pictures only (ADR 0299), so the B frames are not read.
    let (decoded, error) = refusal("unproven-b-field-pictures-first-in-a-group-marked-closed");
    assert_eq!(decoded, 0);
    assert_eq!(
        error,
        DecodeError::NotRead {
            position: Position {
                frame: 0,
                byte: Some(185),
            },
            reason: "a B frame of two field pictures stands before the second I or P picture \
                     of the stream in a group marked closed. FFmpeg decodes it with a grey \
                     frame in place of the picture before the group, and seizurecheck checks that \
                     mark for frame pictures only"
                .to_owned(),
        }
    );
}

#[test]
fn a_recording_that_stops_after_a_first_field_picture_is_analysed_up_to_the_frame_before() {
    let name = "mpeg2-field-pictures-stopping-after-a-first-field";
    let (shown, notes) = decoded(&format!("{name}.m2v"));
    assert_eq!(shown.len(), 9);
    assert!(notes.last_picture_cut_short);
    // In coded order the stream ends with two B frames, whose second is the one cut short: the
    // frames shown are all but the ninth.
    let whole = stream(name).frames();
    let decoded = planes(&format!("{name}.m2v"));
    let expected: Vec<&Vec<u8>> = whole[..8].iter().chain(&whole[9..]).collect();
    assert_eq!(decoded.iter().collect::<Vec<_>>(), expected);
}

/// The refusal of a stream of field pictures: how many frames came before it, and the error.
fn refusal(name: &str) -> (usize, DecodeError) {
    error_of(&format!("{name}.m2v"))
}

#[test]
fn a_field_picture_with_a_part_that_no_slice_codes_is_damage() {
    // The parser of seizurecheck sees a row without a slice. A slice that stops early has its
    // start code where a whole one has it, and FFmpeg finds it: it follows the macroblocks of
    // each field picture from the first to the last.
    for (name, decoded, byte, message) in [
        (
            "damaged-field-picture-without-a-slice",
            0,
            197,
            "a picture whose first slice does not start at its first macroblock, so part of \
             the picture is not coded",
        ),
        (
            "damaged-field-picture-with-a-slice-cut-short",
            2,
            446,
            "mpeg2video: field picture ends after 8 of 12 macroblocks",
        ),
        (
            "damaged-second-field-picture-with-a-slice-cut-short",
            0,
            197,
            "mpeg2video: overread 8",
        ),
        // The field has as many macroblocks as a whole one: a count of them alone finds
        // nothing.
        (
            "damaged-field-picture-with-slices-that-overlap",
            0,
            197,
            "mpeg2video: field slice starts at macroblock 6, not 2",
        ),
    ] {
        assert_eq!(
            refusal(name),
            (
                decoded,
                DecodeError::Damaged {
                    position: Position {
                        frame: u64::try_from(decoded).expect("a small number"),
                        byte: Some(byte),
                    },
                    message: message.to_owned(),
                }
            ),
            "{name}"
        );
    }
}

#[test]
fn two_field_pictures_that_are_not_the_fields_of_one_frame_are_damage() {
    for (name, message) in [
        (
            "damaged-field-pictures-of-two-frames",
            "the two field pictures of a packet have different temporal references, so they \
             are not the two fields of one frame. FFmpeg decodes them into one frame",
        ),
        (
            "damaged-field-pictures-of-one-parity",
            "the two field pictures of a packet are both top fields or both bottom fields, so \
             they are not the two fields of one frame. FFmpeg decodes them into one frame",
        ),
    ] {
        let (decoded, error) = refusal(name);
        assert_eq!(decoded, 0, "{name}");
        assert_eq!(
            error,
            DecodeError::Damaged {
                position: Position {
                    frame: 0,
                    byte: Some(197),
                },
                message: message.to_owned(),
            },
            "{name}"
        );
    }
}

#[test]
fn zero_bytes_where_a_field_picture_was_are_refused() {
    // Zeros for the second field picture of a frame: FFmpeg's parser takes the first field
    // picture of the next frame for it.
    let (decoded, error) = refusal("unproven-zeros-for-a-second-field-picture");
    assert_eq!(decoded, 0);
    assert_eq!(
        error,
        DecodeError::NotRead {
            position: Position {
                frame: 0,
                byte: Some(197),
            },
            reason: "as many zero bytes stand between the two field pictures of a frame as the \
                     headers of a picture take, where seizurecheck cannot tell stuffing from \
                     pictures overwritten with zeros"
                .to_owned(),
        }
    );
    // Zeros for the first field picture: the second stands alone, and FFmpeg's parser puts the
    // next frame with its sequence header into the same packet.
    let (decoded, error) = refusal("unproven-zeros-for-a-first-field-picture");
    assert_eq!(decoded, 1);
    assert_eq!(
        error,
        DecodeError::NotRead {
            position: Position {
                frame: 1,
                byte: Some(509),
            },
            reason: "a sequence header follows a slice, where the syntax of MPEG-1 and MPEG-2 \
                     video has none"
                .to_owned(),
        }
    );
}

#[test]
fn a_sequence_end_code_between_the_two_field_pictures_of_a_frame_is_refused() {
    // FFmpeg's parser ends a packet at a sequence end code, so each field picture comes in a
    // packet of its own. Decoders differ in what they show for such a frame.
    let (decoded, error) = refusal("unproven-sequence-end-code-between-two-field-pictures");
    assert_eq!(decoded, 3);
    assert_eq!(
        error,
        DecodeError::NotRead {
            position: Position {
                frame: 3,
                byte: Some(565),
            },
            reason: "a packet of the video stream holds one field picture of a frame and not \
                     the other. seizurecheck reads a frame coded as two field pictures when one \
                     packet holds both"
                .to_owned(),
        }
    );
}

#[test]
fn a_sequence_after_a_sequence_end_code_starts_with_two_i_field_pictures() {
    // The stream with I frames of two I fields, twice: nothing of the second sequence reads a
    // frame of the first.
    let once_over = stream("mpeg2-field-pictures-with-i-fields").frames();
    let decoded = planes("mpeg2-field-pictures-of-two-sequences.m2v");
    let expected: Vec<&Vec<u8>> = once_over.iter().chain(&once_over).collect();
    assert_eq!(decoded.len(), 20);
    assert_eq!(decoded.iter().collect::<Vec<_>>(), expected);
    // An I field with a P field there: FFmpeg still holds the last frame of the first
    // sequence, and the P field may read its own field of that frame.
    let (decoded, error) = refusal("unproven-p-field-picture-after-a-sequence-end-code");
    assert_eq!(decoded, 9);
    assert_eq!(
        error,
        DecodeError::NotRead {
            position: Position {
                frame: 9,
                byte: Some(1397),
            },
            reason: "a sequence end code ends a picture, and the first frame of the sequence \
                     after it is an I field picture with a P field picture, which may predict \
                     from a picture before the code"
                .to_owned(),
        }
    );
}

#[test]
fn a_p_field_that_predicts_from_a_picture_before_the_stream_is_damage() {
    // The P field of the first frame predicts one macroblock from the field of its own parity,
    // which no frame of the stream holds. FFmpeg makes up a grey frame for it without a word.
    // Decoded strictly it refuses the macroblock.
    let (decoded, error) = refusal("damaged-p-field-predicted-from-before-the-stream");
    assert_eq!(decoded, 0);
    assert_eq!(
        error,
        DecodeError::Damaged {
            position: Position {
                frame: 0,
                byte: Some(0),
            },
            message: "mpeg2video: P field predicted from a picture before the stream at 2 3"
                .to_owned(),
        }
    );
}

#[test]
fn a_p_field_of_an_i_frame_that_predicts_from_the_frame_before_is_damage() {
    // The I frame that starts the second group has a P field with one macroblock that reads
    // the field of its own parity, which is in the reference frame before. M2 7.6.3.5 lets the
    // P field of an I frame read the I field alone, and seizurecheck counts on it: it takes such a
    // frame for an I picture, which needs no frame before it. FFmpeg decodes the macroblock
    // without a word. Decoded strictly it refuses it.
    let (decoded, error) = refusal("damaged-p-field-of-an-i-frame-predicted-from-the-frame-before");
    assert_eq!(decoded, 3);
    assert_eq!(
        error,
        DecodeError::Damaged {
            position: Position {
                frame: 3,
                byte: Some(565),
            },
            message: "mpeg2video: P field of an I frame predicted from the frame before at 3 3"
                .to_owned(),
        }
    );
}
