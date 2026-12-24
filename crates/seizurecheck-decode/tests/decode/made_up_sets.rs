//! H.264 streams whose configuration holds a sequence parameter set that FFmpeg made up.
//!
//! FFmpeg's MXF reader gives every H.264 stream of 1920, 1440, 1280 or 960 pixels in width one
//! of six configurations of its own, and its MOV reader does the same for an AVC-Intra sample
//! entry without a configuration. Their sequence parameter sets state the full range and BT.709.
//! A stream whose slices all name picture parameter sets that were read with sequence parameter
//! sets of its own uses the made-up sets for no frame, and they do not count against its own,
//! unless a unit comes by that FFmpeg reads otherwise than the reader. Why:
//! `docs/adr/0340-a-sequence-parameter-set-ffmpeg-made-up-counts-only-once-a-slice-uses-it.md`.

use seizurecheck_core::colour::{Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::FieldOrder;
use seizurecheck_decode::{ColourTags, DecodeError};

use crate::{error_of, frames, once, open};

/// What the sets of the streams that state BT.709 say.
const NARROW_BT709: ColourTags = ColourTags {
    primaries: Some(Primaries::Bt709),
    transfer: Some(Transfer::SdrVideo),
    matrix: Some(Matrix::Bt709),
    range: Some(Range::Narrow),
};

/// A file and a stream that state nothing about the colours.
const NO_TAGS: ColourTags = ColourTags {
    primaries: None,
    transfer: None,
    matrix: None,
    range: None,
};

/// How a message names what FFmpeg's made-up sets state.
const MADE_UP: &str = "full range, primaries 1, transfer function 1, matrix 1";
/// How a message names what the sets of the streams that state BT.709 say.
const BT709: &str = "narrow range, primaries 1, transfer function 1, matrix 1";

/// How many frames came before a fixture was refused as not read, the number of the frame the
/// refusal names, counted from 0, and the reason.
fn refusal(name: &str) -> (usize, u64, String) {
    match error_of(name) {
        (decoded, DecodeError::NotRead { position, reason }) => (decoded, position.frame, reason),
        (_, other) => panic!("{name} gives {other:?}"),
    }
}

fn two_ways(first: &str, then: &str) -> String {
    format!(
        "the sequence parameter sets of the H.264 stream describe the colours in two ways \
         ({first}, then {then}), and FFmpeg can give a frame the colour tags of another set than \
         its own"
    )
}

#[test]
fn a_stream_in_mxf_is_read_with_the_colours_of_its_own_sets_beside_each_made_up_one() {
    // One file for each of FFmpeg's six made-up sets, which it picks by the width and by
    // whether the file says progressive, and a stream with B frames at 1920 by 1080.
    for (name, field_order) in [
        ("h264-in-mxf-1920-wide.mxf", FieldOrder::Progressive),
        (
            "h264-in-mxf-1920-wide-interlaced.mxf",
            FieldOrder::TopFieldFirst,
        ),
        ("h264-in-mxf-1440-wide.mxf", FieldOrder::Progressive),
        (
            "h264-in-mxf-1440-wide-interlaced.mxf",
            FieldOrder::TopFieldFirst,
        ),
        ("h264-in-mxf-1280-wide.mxf", FieldOrder::Progressive),
        ("h264-in-mxf-960-wide.mxf", FieldOrder::Progressive),
        ("h264-long-gop.mxf", FieldOrder::Progressive),
    ] {
        let video = open(name, &once());
        assert_eq!(video.info().tagged, NARROW_BT709, "{name}");
        assert_eq!(video.info().format.field_order, field_order, "{name}");
        assert_eq!(frames(name, &once()).len(), 3, "{name}");
    }
}

#[test]
fn avc_intra_whose_own_sets_describe_no_colours_is_read_as_a_stream_without_colour_tags() {
    // AVC-Intra of x264, class 100 in MXF and class 50 in a MOV file, where FFmpeg's MOV reader
    // makes the set up. Neither the files nor the streams' own sets state a colour, and nothing
    // of the made-up set's full range or BT.709 reaches a frame.
    for (name, pixel_format) in [
        ("avc-intra-100.mxf", "yuv422p10le"),
        ("avc-intra-50.mov", "yuv420p10le"),
    ] {
        let video = open(name, &once());
        assert_eq!(video.info().pixel_format, pixel_format, "{name}");
        assert_eq!(video.info().tagged, NO_TAGS, "{name}");
        assert_eq!(frames(name, &once()).len(), 3, "{name}");
    }
}

#[test]
fn avc_intra_without_sets_of_its_own_is_read_with_the_made_up_ones() {
    // The class fixes the parameter sets, so a stream may leave them out. FFmpeg decodes it
    // with the sets it made up and gives the frames their colours.
    let name = "avc-intra-50-without-parameter-sets.mov";
    assert_eq!(
        open(name, &once()).info().tagged,
        ColourTags {
            range: Some(Range::Full),
            ..NARROW_BT709
        }
    );
    assert_eq!(frames(name, &once()).len(), 3);
}

#[test]
fn the_frames_of_avc_intra_are_the_same_with_the_made_up_sets_and_with_its_own() {
    // The same slices: the two sets differ in how they describe the colours and not in how
    // the pictures are decoded.
    let samples = |name| -> Vec<_> {
        frames(name, &once())
            .iter()
            .map(|frame| frame.pixels().clone())
            .collect()
    };
    assert_eq!(
        samples("avc-intra-50.mov"),
        samples("avc-intra-50-without-parameter-sets.mov")
    );
}

#[test]
fn a_copy_of_the_ffmpeg_program_is_read_with_the_colours_of_the_stream_s_own_sets() {
    // The MP4 copy holds the made-up set in its configuration record.
    let name = "h264-long-gop-copied-from-mxf.mp4";
    assert_eq!(open(name, &once()).info().tagged, NARROW_BT709);
    assert_eq!(frames(name, &once()).len(), 3);
}

#[test]
fn sets_of_the_stream_itself_that_differ_are_not_read_beside_a_made_up_one() {
    // Three frames whose sets describe no colours, then three whose sets describe BT.709. The
    // first three come out before the packet with the other set is read.
    assert_eq!(
        refusal("unproven-colour-description-after-none.mxf"),
        (3, 3, two_ways("none", BT709))
    );
}

#[test]
fn a_configuration_set_ffmpeg_did_not_make_up_counts_when_it_is_read() {
    // The made-up set but for its level, in the configuration record of an MP4 file: a set an
    // encoder or a muxer wrote, which players may take the colours from.
    assert_eq!(
        refusal("unproven-colour-description-of-a-configuration-set-ffmpeg-did-not-make-up.mp4"),
        (0, 0, two_ways(MADE_UP, BT709))
    );
}

#[test]
fn a_made_up_set_counts_once_a_slice_uses_it() {
    // The first frame of an AVC-Intra stream has no sets, so FFmpeg decodes it with the made-up
    // ones, and the second frame brings the stream's own, which describe no colours. FFmpeg
    // gives all four frames the full range and BT.709 of the made-up set. The stream does not say
    // that its pictures come in the order they are shown in, so FFmpeg holds the first one back until
    // after the packet with the other set.
    assert_eq!(
        refusal("unproven-avc-intra-50-parameter-sets-after-a-frame-without.mov"),
        (0, 0, two_ways(MADE_UP, "none"))
    );
}
