//! Videos whose colours change partway. Why:
//! `docs/adr/0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md`.

use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::colour_conversion::ColourConversion;
use seizurecheck_core::frame::Frame;
use seizurecheck_decode::{
    ColourPart, DecodeError, Options, PictureSize, Presentation, PresentedVideo, VideoFile,
};

use crate::{error_of, fixture, once, open};

const HD: ColourDescription = ColourDescription {
    primaries: Primaries::Bt709,
    transfer: Transfer::SdrVideo,
    matrix: Matrix::Bt709,
    range: Range::Narrow,
};
const SD: ColourDescription = ColourDescription {
    primaries: Primaries::Bt601Line525,
    matrix: Matrix::Bt601,
    ..HD
};

/// The frames of a fixture given in `colours`, or in its first ones, and its parts.
fn in_colours(
    name: &str,
    colours: Option<ColourDescription>,
    picture_size: Option<PictureSize>,
) -> (Vec<Frame>, Vec<ColourPart>) {
    let options = Options {
        colours,
        picture_size,
        ..once()
    };
    let mut video: VideoFile = open(name, &options);
    let frames: Vec<Frame> = video
        .by_ref()
        .collect::<Result<_, _>>()
        .unwrap_or_else(|error| panic!("{name} does not decode: {error}"));
    (frames, video.colour_parts().to_vec())
}

/// Asserts that a fixture whose first `before` frames are stored in one description and the rest in
/// another is given in each of the two, with the frames stored in it untouched.
fn assert_given_in_each(
    name: &str,
    (first, then): (ColourDescription, ColourDescription),
    before: usize,
    size: Option<PictureSize>,
) {
    let (in_first, parts) = in_colours(name, None, size);
    let (in_then, same_parts) = in_colours(name, Some(then), size);
    assert_eq!(parts, same_parts, "{name}");
    let part = |colour, at: usize| ColourPart {
        colour,
        first: in_first[at].timestamp(),
    };
    assert_eq!(parts, [part(first, 0), part(then, before)], "{name}");
    assert_eq!(in_colours(name, Some(first), size).0, in_first, "{name}");
    assert_eq!(in_first.len(), in_then.len(), "{name}");

    let depth = in_first[0].format().bit_depth;
    let conversion = |from, to| ColourConversion::new(from, to, depth).expect("they convert");
    let (to_first, to_then) = (conversion(then, first), conversion(first, then));
    for (at, (one, other)) in in_first.iter().zip(&in_then).enumerate() {
        assert_eq!(one.format().colour, first, "{name}, frame {at}");
        assert_eq!(other.format().colour, then, "{name}, frame {at}");
        // Each frame is a stored one in one of the two and the conversion of that one in the other.
        if at < before {
            assert_eq!(*other, to_then.convert(one), "{name}, frame {at}");
        } else {
            assert_eq!(*one, to_first.convert(other), "{name}, frame {at}");
        }
    }
}

#[test]
fn a_video_whose_colours_change_is_given_in_each_of_them() {
    assert_given_in_each("colour-changes.h264", (HD, SD), 3, None);
    // The pictures of this one are decoded in another order than they are shown.
    assert_given_in_each("colour-changes.hevc", (HD, SD), 4, None);
    assert_given_in_each("colour-changes.obu", (HD, SD), 3, None);
    assert_given_in_each("colour-changes.avi", (HD, SD), 3, None);
}

/// The container states the colours of the first part for the whole video.
#[test]
fn pictures_with_other_colours_than_the_container_states_are_not_read() {
    let (decoded, error) = error_of("colour-changes-under-container-colours.mkv");
    assert_eq!(decoded, 3);
    assert!(matches!(error, DecodeError::NotRead { .. }), "{error}");
}

/// Without colour tags the height of a picture gives its colours, 480 lines those of SD and 720 those
/// of HD.
#[test]
fn an_untagged_video_that_grows_to_hd_is_given_in_the_colours_of_each_size() {
    let size = PictureSize {
        width: 48,
        height: 720,
    };
    assert_given_in_each(
        "h264-untagged-picture-grows-to-hd.h264",
        (SD, HD),
        4,
        Some(size),
    );
}

/// The height decides the matrix alone where an ICC profile gives the primaries and the transfer function.
#[test]
fn an_untagged_video_with_an_icc_profile_keeps_its_colours_in_every_size() {
    let of_the_profile = |matrix| ColourDescription {
        primaries: Primaries::P3D65,
        transfer: Transfer::Srgb,
        matrix,
        range: Range::Narrow,
    };
    let size = PictureSize {
        width: 48,
        height: 720,
    };
    assert_given_in_each(
        "h264-icc-display-p3-grows-to-hd.mov",
        (of_the_profile(Matrix::Bt601), of_the_profile(Matrix::Bt709)),
        4,
        Some(size),
    );
}

/// A seek can pass over the header of a part, so a reader with colours given, as a video whose colours
/// change is read again, does none.
#[test]
fn a_reader_with_colours_given_does_not_seek() {
    let path = fixture("h264-420-8-bt709.mp4");
    let frames = in_colours("h264-420-8-bt709.mp4", None, None).0;
    let target = frames[6].timestamp();
    for (colours, frame) in [(None, Some(&frames[6])), (Some(HD), None)] {
        let options = Options { colours, ..once() };
        let mut video = PresentedVideo::open_with(&path, &options, Presentation::StoredPictures)
            .expect("the file opens");
        assert_eq!(video.seek_replay_to(target).as_ref(), frame, "{colours:?}");
    }
}

#[test]
fn a_video_that_keeps_its_colours_has_one_part() {
    let mut video =
        VideoFile::open_with(fixture("h264-bt601-still.h264"), &once()).expect("the file opens");
    let first = video.next().expect("a frame").expect("it decodes");
    assert!(video.by_ref().all(|frame| frame.is_ok()));
    assert_eq!(
        video.colour_parts(),
        [ColourPart {
            colour: SD,
            first: first.timestamp(),
        }]
    );
}
