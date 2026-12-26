//! H.264 streams whose configuration holds a sequence parameter set that FFmpeg made up.
//!
//! FFmpeg's MXF reader gives every H.264 stream of 1920, 1440, 1280 or 960 pixels in width one
//! of six configurations of its own, and its MOV reader does the same for an AVC-Intra sample
//! entry without a configuration. Their sequence parameter sets state the full range and BT.709.
//! A stream whose slices all name picture parameter sets that were read with sequence parameter
//! sets of its own uses the made-up sets for no frame, and they do not count against its own,
//! unless a unit comes by that FFmpeg reads otherwise than the reader. A stream without sets of its
//! own is decoded with the made-up ones and read as one that states no colours. The full range that
//! AVC-Intra states in sets of its own is not followed either. Why:
//! `docs/adr/0340-a-sequence-parameter-set-ffmpeg-made-up-counts-only-once-a-slice-uses-it.md`,
//! `docs/adr/0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md` and
//! `docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md`.

use std::path::Path;

use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::FieldOrder;
use seizurecheck_decode::{
    AvcIntraSet, ColourTags, DecodeError, Options, PictureSize, Presentation, PresentedVideo,
};

use crate::{error_of, fixture, frames, once, open};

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
fn avc_intra_without_sets_of_its_own_is_read_as_a_stream_without_colour_tags() {
    // The class fixes the parameter sets, so a stream may leave them out. FFmpeg decodes it
    // with the sets it made up and gives the frames their full range and BT.709, which the file
    // does not state. What the container states counts, as for any stream without colours.
    for (name, tagged) in [
        ("avc-intra-50-without-parameter-sets.mov", NO_TAGS),
        ("avc-intra-50-without-parameter-sets.mxf", NO_TAGS),
        (
            "avc-intra-50-without-parameter-sets-in-a-narrow-range-container.mxf",
            ColourTags {
                range: Some(Range::Narrow),
                ..NO_TAGS
            },
        ),
    ] {
        // With several threads the decoder has read packets past the first frame.
        for decode_threads in [1, 4] {
            let options = Options {
                decode_threads,
                ..once()
            };
            let video = open(name, &options);
            let info = video.info();
            assert_eq!(info.tagged, tagged, "{name}");
            assert_eq!(
                info.format.colour,
                ColourDescription {
                    primaries: Primaries::Bt709,
                    transfer: Transfer::SdrVideo,
                    matrix: Matrix::Bt709,
                    range: Range::Narrow,
                },
                "{name}"
            );
            assert_eq!(
                info.avc_intra_set,
                Some(AvcIntraSet::SuppliedByFfmpeg),
                "{name}"
            );
            assert_eq!(frames(name, &options).len(), 3, "{name}");
        }
    }
}

#[test]
fn a_stream_whose_own_set_states_the_narrow_range_or_none_is_not_told_apart() {
    for name in [
        "avc-intra-100.mxf",
        "avc-intra-50.mov",
        "h264-in-mxf-960-wide.mxf",
        "h264-long-gop-copied-from-mxf.mp4",
        "h264-420-8-full-range.mp4",
    ] {
        let video = open(name, &once());
        assert_eq!(video.info().avc_intra_set, None, "{name}");
    }
}

#[test]
fn a_container_that_states_the_full_range_over_avc_intra_without_sets_is_not_read() {
    // The MXF file states the levels 0, 1023 and 1024. The MP4 file is a copy the ffmpeg program
    // made, whose `colr` box has the full range of the made-up set.
    for name in [
        "unproven-avc-intra-50-without-parameter-sets-in-a-full-range-container.mxf",
        "unproven-avc-intra-50-without-parameter-sets-copied.mp4",
    ] {
        assert_eq!(
            refusal(name),
            (
                0,
                0,
                "the container states the full range, and the AVC-Intra stream carries no \
                 parameter sets of its own. FFmpeg decodes such a stream with a set it supplies \
                 itself and writes the full range of that set into copies, so the container does \
                 not show which range the picture has. Check the recording the file was copied \
                 from. Where the picture has the narrow range, as AVC-Intra has as a rule, state \
                 that in the container"
                    .to_owned()
            ),
            "{name}"
        );
    }
}

#[test]
fn a_transfer_function_named_beside_a_made_up_set_is_not_read() {
    // The units that held the sequence parameter sets, now an SEI unit each with a message that
    // names HLG (type 147). FFmpeg gives the frames HLG, and the container states nothing.
    let mut file =
        std::fs::read(fixture("avc-intra-50-without-parameter-sets.mxf")).expect("it is read");
    let places: Vec<usize> = file
        .windows(5)
        .enumerate()
        .filter_map(|(at, bytes)| (bytes == [0, 0, 1, 0x0c, 0x6e]).then_some(at + 3))
        .collect();
    assert_eq!(places.len(), 3);
    for at in places {
        let end = file[at..]
            .windows(3)
            .position(|bytes| bytes == [0, 0, 1])
            .expect("another unit follows");
        file[at..at + end].fill(0);
        file[at..at + 5].copy_from_slice(&[6, 147, 1, 18, 0x80]);
    }
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("avc-intra-hlg-without-sets.mxf");
    std::fs::write(&path, file).expect("the copy is written");
    assert_eq!(
        refusal(path.to_str().expect("the path is UTF-8")),
        (
            0,
            0,
            "the AVC-Intra stream carries no parameter sets of its own, and an alternative \
             transfer characteristics message in it names a transfer function. seizurecheck \
             reads such a message only beside parameter sets of the stream. Export the video \
             again with parameter sets in its stream"
                .to_owned()
        )
    );
}

#[test]
fn the_full_range_avc_intra_states_in_its_own_set_is_not_followed() {
    // The sample entry of MOV and the label in MXF name the format. The transport stream names
    // nothing, and its set is one that FFmpeg makes up for AVC-Intra, which cameras write too.
    let narrow = ColourTags {
        range: Some(Range::Narrow),
        ..NO_TAGS
    };
    let bt709 = ColourTags {
        range: None,
        ..NARROW_BT709
    };
    for (name, tagged) in [
        ("avc-intra-50-full-range.mov", NO_TAGS),
        ("avc-intra-50-full-range.mxf", NO_TAGS),
        (
            "avc-intra-50-full-range-in-a-narrow-range-container.mxf",
            narrow,
        ),
        ("avc-intra-50-with-the-set-of-the-table.ts", bt709),
    ] {
        // With several threads the decoder has read packets past the first frame.
        for decode_threads in [1, 4] {
            let options = Options {
                decode_threads,
                ..once()
            };
            let video = open(name, &options);
            let info = video.info();
            assert_eq!(info.tagged, tagged, "{name}");
            assert_eq!(info.format.colour.range, Range::Narrow, "{name}");
            assert_eq!(info.avc_intra_set, Some(AvcIntraSet::OfTheStream), "{name}");
            assert_eq!(frames(name, &options).len(), 3, "{name}");
        }
    }
}

#[test]
fn other_h264_that_states_the_full_range_keeps_it() {
    // The MXF file holds the same stream as the AVC-Intra files, under the label of the High 10
    // Intra profile.
    for name in [
        "h264-high-10-intra-full-range.mxf",
        "h264-420-8-full-range.mp4",
    ] {
        let video = open(name, &once());
        let info = video.info();
        assert_eq!(info.tagged.range, Some(Range::Full), "{name}");
        assert_eq!(info.format.colour.range, Range::Full, "{name}");
        assert_eq!(info.avc_intra_set, None, "{name}");
    }
}

/// How many frames a fixture decodes to with these options, and the colours of its parts.
fn parts_of(name: &str, options: &Options) -> (usize, Vec<ColourDescription>) {
    let mut video = open(name, options);
    let mut decoded = 0;
    for frame in video.by_ref() {
        frame.expect("it decodes");
        decoded += 1;
    }
    let parts = video.colour_parts().iter().map(|part| part.colour);
    (decoded, parts.collect())
}

/// AVC-Intra with sets of its own that state the full range and other colours from the fourth of six
/// frames on.
const COLOURS_CHANGE: &str = "avc-intra-50-full-range-colour-changes.mov";

#[test]
fn later_pictures_of_avc_intra_that_states_the_full_range_have_the_narrow_range_too() {
    let bt709 = ColourDescription {
        primaries: Primaries::Bt709,
        transfer: Transfer::SdrVideo,
        matrix: Matrix::Bt709,
        range: Range::Narrow,
    };
    let bt601 = ColourDescription {
        primaries: Primaries::Bt601Line525,
        matrix: Matrix::Bt601,
        ..bt709
    };
    assert_eq!(parts_of(COLOURS_CHANGE, &once()), (6, vec![bt709, bt601]));
    // The pixels are not square, so pictures of two sizes need frames of the shape on the screen.
    let on_the_screen = Options {
        picture_size: Some(PictureSize {
            width: 1280,
            height: 720,
        }),
        ..once()
    };
    assert_eq!(
        parts_of(
            "avc-intra-50-full-range-with-smaller-pictures.mov",
            &on_the_screen
        ),
        (6, vec![bt709])
    );
}

#[test]
fn a_later_picture_of_avc_intra_has_the_narrow_range_after_a_seek() {
    let presented = || {
        PresentedVideo::open_with(
            fixture(COLOURS_CHANGE),
            &once(),
            Presentation::StoredPictures,
        )
        .expect("the file opens")
    };
    let frame = presented()
        .nth(4)
        .expect("the file has the frame")
        .expect("the frame decodes");
    let sought = presented().seek_replay_to(frame.timestamp());
    assert_eq!(sought, Some(frame));
}

#[test]
fn avc_intra_that_states_the_full_range_for_its_later_pictures_alone_is_not_read() {
    assert_eq!(
        refusal("unproven-avc-intra-50-full-range-from-the-fourth-frame.mov"),
        (0, 0, two_ways(BT709, MADE_UP))
    );
}

#[test]
fn a_container_and_an_avc_intra_set_that_both_state_the_full_range_are_not_read() {
    assert_eq!(
        refusal("unproven-avc-intra-50-full-range-in-a-full-range-container.mxf"),
        (
            0,
            0,
            "the container states the full range, and so does the parameter set of the AVC-Intra \
             stream, as such sets do although the picture has the narrow range. FFmpeg writes that \
             range into copies, so the container does not show which range the picture has. Check \
             the recording the file was copied from. Where the picture has the narrow range, as \
             AVC-Intra has as a rule, state that in the container"
                .to_owned()
        )
    );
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
