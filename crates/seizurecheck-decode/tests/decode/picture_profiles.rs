//! Videos whose pictures hold an ICC profile. Why:
//! `docs/adr/0621-an-icc-profile-in-the-pictures-of-a-video-gives-its-colours.md`.

use seizurecheck_core::colour::{Primaries, Transfer};
use seizurecheck_decode::DecodeError;

use crate::{ending, not_read, once, open};

#[test]
fn a_profile_in_the_pictures_gives_the_colours_of_the_video() {
    for name in [
        // The profile comes in two parts, the second one first.
        "mjpeg-icc-display-p3.avi",
        "tiff-icc-display-p3.mov",
        "jpeg2000-icc-display-p3.mov",
        // In the `jp2h` box, with pictures that name a colour space by its number.
        "jpeg2000-icc-in-the-sample-entry.mov",
        // In the header of the stream, as FFmpeg copies that box.
        "jpeg2000-icc-in-the-stream-header.mkv",
        "jpeg2000-icc-in-the-stream-header.mov",
        // In a header that is the sample entry of a MOV file.
        "qtrle-icc-display-p3.mkv",
        "qtrle-icc-display-p3.mov",
        // The entry also has colour tags.
        "jpeg2000-icc-in-a-sample-entry-in-the-stream-header.mkv",
        "jpeg2000-icc-in-a-sample-entry-in-the-stream-header.mov",
        "jpeg2000-icc-in-a-sample-entry-in-the-stream-header.mp4",
    ] {
        let tagged = open(name, &once()).info().tagged;
        assert_eq!(tagged.primaries, Some(Primaries::P3D65), "{name}");
        assert_eq!(tagged.transfer, Some(Transfer::Srgb), "{name}");
        let (frames, error) = ending(name, &once());
        assert!(error.is_none(), "{name}: {error:?}");
        assert_eq!(frames, 3, "{name}");
    }
    let tagged = open("jpeg2000-without-a-profile.mov", &once())
        .info()
        .tagged;
    assert_eq!((tagged.primaries, tagged.transfer), (None, None));
}

#[test]
fn a_profile_that_is_not_recognised_ends_the_decoding_at_the_first_picture() {
    for name in [
        "mjpeg-icc-linear.avi",
        "tiff-icc-linear.mov",
        "jpeg2000-icc-linear.mov",
        "webp-icc-linear.webp",
    ] {
        let reason = not_read(name);
        let start = "the video has an unsupported ICC profile named \"cRGB\"";
        assert!(reason.starts_with(start), "{name}: {reason}");
        assert_eq!(ending(name, &once()).0, 0, "{name}");
    }
}

#[test]
fn a_profile_that_is_not_recognised_in_a_header_that_is_a_sample_entry_gives_no_verdict() {
    for name in ["qtrle-icc-linear.mkv", "qtrle-icc-linear.mov"] {
        let reason = not_read(name);
        let start = "the video has an unsupported ICC profile named \"cRGB\"";
        assert!(reason.starts_with(start), "{name}: {reason}");
    }
}

#[test]
fn pictures_without_the_profile_of_the_first_end_the_decoding() {
    // Each file with how many frames come before the error.
    let files = [
        ("mjpeg-icc-changes.avi", 2),
        ("tiff-icc-changes.mov", 2),
        ("jpeg2000-icc-changes.mov", 2),
        ("mjpeg-icc-in-the-first-picture-alone.avi", 1),
        ("mjpeg-icc-in-one-field-alone.avi", 0),
    ];
    for decode_threads in [1, 4] {
        let options = seizurecheck_decode::Options {
            decode_threads,
            ..once()
        };
        let found = files.map(|(name, _)| {
            let (frames, error) = ending(name, &options);
            let Some(DecodeError::NotRead { reason, .. }) = error else {
                panic!("{name} gives {error:?}");
            };
            assert_eq!(
                reason, "the pictures of the video do not all hold the same ICC profile",
                "{name}"
            );
            (name, frames)
        });
        assert_eq!(found, files, "{decode_threads} threads");
    }
}

#[test]
fn a_profile_without_one_of_its_parts_ends_the_decoding_at_the_first_picture() {
    for name in [
        "mjpeg-icc-part-missing.avi",
        "mjpeg-icc-part-missing-beside-one-in-the-track.mov",
        "jpegls-icc-part-missing.avi",
    ] {
        assert_eq!(
            not_read(name),
            "a picture of the video holds an ICC profile that is not whole, so its colours are not known",
            "{name}"
        );
        assert_eq!(ending(name, &once()).0, 0, "{name}");
    }
}

#[test]
fn a_track_and_pictures_with_two_profiles_end_the_decoding_at_the_first_picture() {
    let name = "jpeg2000-icc-beside-another-in-the-track.mov";
    let reason = not_read(name);
    let expected =
        "the video has an ICC profile named \"sRGB\", and its pictures state other colours: ";
    assert!(reason.starts_with(expected), "{reason}");
    assert_eq!(ending(name, &once()).0, 0);
}

#[test]
fn a_profile_and_other_colour_tags_in_a_stream_header_end_the_decoding_at_the_first_picture() {
    for name in [
        "qtrle-icc-beside-other-tags.mkv",
        "qtrle-icc-beside-other-tags.mov",
        // The pictures hold the profile.
        "mjpeg-icc-beside-tags-in-the-stream-header.mkv",
        "mjpeg-icc-beside-tags-in-the-stream-header.mov",
    ] {
        let reason = not_read(name);
        let expected =
            "and its container states other colours: primaries bt709, transfer function bt709";
        assert!(reason.contains(expected), "{name}: {reason}");
        assert_eq!(ending(name, &once()).0, 0, "{name}");
    }
}

#[test]
fn a_track_and_a_stream_header_with_two_profiles_do_not_open() {
    for name in [
        "jpeg2000-icc-in-the-stream-header-beside-another-in-the-track.mov",
        "qtrle-icc-beside-another-in-the-track.mov",
    ] {
        assert_eq!(
            not_read(name),
            "the file has more than one ICC profile",
            "{name}"
        );
    }
}
