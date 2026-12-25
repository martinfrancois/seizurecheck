//! Videos whose picture size changes partway. Why:
//! `docs/adr/0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md` and
//! `docs/adr/0613-a-video-whose-shape-changes-is-measured-in-frames-of-the-shape-of-the-screen.md`.

use seizurecheck_core::frame::{Frame, Pixels};
use seizurecheck_decode::{
    DecodeError, EnlargedFrames, Options, OtherShapes, PictureSize, Presentation, PresentedVideo,
    VideoFile,
};

use crate::{decoded, error_of, fixture};

const GROWS: &str = "vp8-picture-grows-partway.webm";
const SHRINKS: &str = "vp8-picture-shrinks-partway.webm";

fn size(width: u32, height: u32) -> PictureSize {
    PictureSize { width, height }
}

fn at_size(name: &str, size: PictureSize) -> Result<VideoFile, DecodeError> {
    let options = Options {
        picture_size: Some(size),
        ..Options::default()
    };
    VideoFile::open_with(fixture(name), &options)
}

/// Asserts that each frame has `size` pixels of one grey, up to the noise of VP8, and that the
/// frames are black and grey in turn.
fn assert_flashes(frames: &[Frame], size: PictureSize) {
    for (at, frame) in frames.iter().enumerate() {
        let format = frame.format();
        assert_eq!((format.width, format.height), (size.width, size.height));
        let Pixels::PlanarYCbCr8 { y, cb, cr, .. } = frame.pixels() else {
            panic!("these videos have 8-bit Y'CbCr samples");
        };
        assert!(cb.iter().chain(cr).all(|chroma| chroma.abs_diff(128) <= 1));
        let coded: u8 = if at % 2 == 0 { 16 } else { 180 };
        assert!(y.iter().all(|luma| luma.abs_diff(coded) <= 1), "frame {at}");
    }
}

#[test]
fn a_smaller_picture_is_enlarged_to_the_first() {
    let (frames, notes) = decoded(SHRINKS);
    assert_eq!(frames.len(), 8);
    assert_flashes(&frames, size(96, 72));
    assert_eq!(
        notes.enlarged_frames,
        Some(EnlargedFrames {
            count: 4,
            first: frames[4].timestamp(),
            last: frames[7].timestamp(),
        })
    );
    // The same in H.264, from 64 by 32 to 16 by 8.
    let (frames, notes) = decoded("size-changes.h264");
    assert_eq!(frames.len(), 6);
    assert!(
        frames
            .iter()
            .all(|frame| frame.format() == frames[0].format())
    );
    assert_eq!(
        notes.enlarged_frames.map(|enlarged| enlarged.count),
        Some(3)
    );
}

#[test]
fn an_enlarged_picture_repeats_columns_and_mixes_none() {
    // Columns that are black and white in turn, in 96 by 72 pixels and then in 64 by 48.
    let (frames, _) = decoded("h264-columns-shrink-partway.h264");
    assert_eq!(frames.len(), 8);
    for (at, frame) in frames.iter().enumerate() {
        let Pixels::PlanarYCbCr8 { y, .. } = frame.pixels() else {
            panic!("the file has 8-bit Y'CbCr samples");
        };
        // Two stored columns fill three. The one shown twice is a white and a black one in turn, so
        // each colour keeps its half of the picture, to within one column.
        let (expected, white): ([u8; 12], usize) = if at < 4 {
            ([16, 235, 16, 235, 16, 235, 16, 235, 16, 235, 16, 235], 48)
        } else {
            ([16, 235, 235, 16, 16, 235, 16, 235, 235, 16, 16, 235], 49)
        };
        for row in y.as_chunks::<96>().0 {
            assert_eq!(row[..12], expected, "frame {at}");
            let shown_white: usize = row.iter().map(|&sample| usize::from(sample == 235)).sum();
            assert_eq!(shown_white, white, "frame {at}");
        }
    }
}

#[test]
fn a_larger_picture_asks_for_another_reading() {
    let (before, error) = error_of(GROWS);
    assert_eq!(before, 4);
    let DecodeError::LargerPicture {
        position,
        size: larger,
    } = error
    else {
        panic!("the larger picture gives {error:?}");
    };
    assert_eq!(position.frame, 4);
    assert_eq!(larger, size(96, 72));

    let mut video = at_size(GROWS, larger).expect("the file opens");
    let frames: Vec<_> = video
        .by_ref()
        .collect::<Result<_, _>>()
        .expect("every frame has the size of the larger pictures");
    assert_eq!(frames.len(), 8);
    assert_flashes(&frames, size(96, 72));
    assert_eq!(
        video.notes().enlarged_frames,
        Some(EnlargedFrames {
            count: 4,
            first: frames[0].timestamp(),
            last: frames[3].timestamp(),
        })
    );
}

#[test]
fn the_largest_picture_is_found_up_to_a_time() {
    // Four pictures each of 64 by 48, 96 by 72 and 128 by 96, 0.1 s apart.
    let name = "vp8-picture-grows-twice.webm";
    let largest = |last: i64| {
        let video = VideoFile::open(fixture(name)).expect("the file opens");
        let sizes = video.picture_sizes(|time| {
            time.pts * i64::from(time.time_base.numerator()) * 10
                > last * i64::from(time.time_base.denominator())
        });
        assert!(sizes.have_one_shape());
        (sizes.largest.width, sizes.largest.height)
    };
    // The first picture after the time counts too.
    assert_eq!(largest(2), (64, 48));
    assert_eq!(largest(3), (96, 72));
    assert_eq!(largest(6), (96, 72));
    assert_eq!(largest(7), (128, 96));
}

#[test]
fn a_shape_that_changes_in_small_steps_ends_the_decoding() {
    // 200, 202 and 204 by 100: each step is below 1 in 100, and both together are not.
    let name = "vp8-picture-widens-twice.webm";
    let video = VideoFile::open(fixture(name)).expect("the file opens");
    let sizes = video.picture_sizes(|_| false);
    assert_eq!(sizes.largest, size(204, 100));
    assert!(!sizes.have_one_shape());
    let Err(error) = at_size(name, sizes.largest) else {
        panic!("{name} opens at the size of its largest picture");
    };
    let message = "the shape of the picture changes within the video: it is 204 by 100 square \
                   pixels in one picture and 200 by 100 at frame 1";
    assert!(error.to_string().starts_with(message), "{error}");
}

#[test]
fn a_larger_picture_counts_in_square_pixels() {
    // 480 by 270 square pixels, then 640 by 540 of 3:2, which are 960 by 540 square ones.
    let name = "h264-columns-of-480x270-before-640x540.h264";
    let (before, error) = error_of(name);
    assert_eq!(before, 10);
    let DecodeError::LargerPicture { size: larger, .. } = error else {
        panic!("the larger picture gives {error:?}");
    };
    assert_eq!(larger, size(960, 540));
    let video = at_size(name, larger).expect("the file opens");
    assert_eq!(video.info().sample_aspect_ratio, None);
    let frames: Vec<Frame> = video.collect::<Result<_, _>>().expect("the file decodes");
    assert_eq!(frames.len(), 20);
    let Pixels::PlanarYCbCr8 { y, .. } = frames[0].pixels() else {
        panic!("the file has 8-bit Y'CbCr samples");
    };
    // Each stored column is shown twice.
    assert_eq!(y.len(), 960 * 540);
    assert_eq!(y[..8], [16, 16, 235, 235, 16, 16, 235, 235]);
}

/// Asserts that a file ends with an error that starts with `message` at its fifth picture, and at
/// its first one where the frames have the size of the later pictures.
fn assert_refused(name: &str, later: PictureSize, message: &str) {
    let (before, error) = error_of(name);
    assert_eq!(before, 4, "{name}: {error}");
    assert!(error.to_string().starts_with(message), "{name}: {error}");
    let Err(error) = at_size(name, later) else {
        panic!("{name} opens at the size of its later pictures");
    };
    assert!(
        matches!(
            error,
            DecodeError::Differs { .. } | DecodeError::ShapeChanges { .. }
        ),
        "{name}: {error}"
    );
}

#[test]
fn the_frames_of_interlaced_video_are_enlarged_like_any_others() {
    for (name, large) in [
        ("h264-interlaced-picture-grows-partway.h264", size(96, 96)),
        // The pictures are not marked as interlaced here, only the track is.
        (
            "vp8-interlaced-track-picture-grows-partway.mkv",
            size(96, 72),
        ),
        // Progressive, interlaced and progressive pictures.
        (
            "h264-interlaced-pictures-before-smaller-ones.h264",
            size(96, 96),
        ),
    ] {
        let video = at_size(name, large).expect("the file opens");
        let frames: Vec<Frame> = video.collect::<Result<_, _>>().expect("the file decodes");
        assert_flashes(&frames, large);
    }
}

#[test]
fn a_shape_that_changes_ends_the_decoding() {
    assert_refused(
        "vp8-picture-changes-shape-partway.webm",
        size(96, 64),
        "the shape of the picture changes within the video: it is 64 by 48 in one picture and 96 by 64 \
         at frame 5",
    );
}

/// The frame at index `at` of a fixture that a new reader seeks to, and the one of a reader from the start.
fn sought_and_read(name: &str, options: &Options, at: usize) -> (Option<Frame>, Frame) {
    let open = || {
        PresentedVideo::open_with(fixture(name), options, Presentation::StoredPictures)
            .expect("the file opens")
    };
    let frame = open()
        .nth(at)
        .expect("the file has the frame")
        .expect("the frame decodes");
    (open().seek_replay_to(frame.timestamp()), frame)
}

/// A seek can pass over the header that states the size and the pixel shape of the pictures after it. So a
/// video whose pictures change them is read again without one.
#[test]
fn a_reader_of_pictures_that_change_their_size_or_shape_does_not_seek() {
    let first_shape = Options::default();
    // Four pictures with pixels of 4:3 and eight with square ones. The last key frame does not repeat the
    // header.
    let name = "h264-pixel-shape-in-a-header-that-is-not-repeated.flv";
    let both_shapes = Options {
        picture_size: Some(size(128, 72)),
        other_shapes: OtherShapes::Fitted,
        ..Options::default()
    };
    // Without a size given, the pixel shape changes no frame.
    let (sought, read) = sought_and_read(name, &first_shape, 10);
    assert!(sought == Some(read), "a reader without a size seeks");
    assert!(sought_and_read(name, &both_shapes, 10).0.is_none());

    // The first pictures are the largest, so no size has to be given.
    let name = "h264-crop-in-a-header-that-is-not-repeated.flv";
    let sizes_change = Options {
        sizes_change: true,
        ..Options::default()
    };
    let (sought, read) = sought_and_read(name, &first_shape, 20);
    assert!(
        sought.is_some_and(|sought| sought != read),
        "a seek misses the crop"
    );
    assert!(sought_and_read(name, &sizes_change, 20).0.is_none());
}

/// A crop that moves changes no size, so the decoder notes it for the readings that follow.
#[test]
fn a_reader_of_a_video_whose_crop_moves_does_not_seek() {
    // The crop moves from a half that never changes to one that is light in the frame at index 41.
    let name = "h264-moved-crop-in-a-header-that-is-not-repeated.flv";
    let (_, notes) = decoded(name);
    assert!(notes.crop_changes);
    assert_eq!(notes.enlarged_frames, None);
    let (_, notes) = decoded("h264-420-8-bt709.mp4");
    assert!(!notes.crop_changes);

    let (sought, read) = sought_and_read(name, &Options::default(), 41);
    assert!(
        sought.is_some_and(|sought| sought != read),
        "a seek misses the move"
    );
    let sizes_change = Options {
        sizes_change: true,
        ..Options::default()
    };
    assert!(sought_and_read(name, &sizes_change, 41).0.is_none());
}

#[test]
fn a_reader_of_vp8_or_vp9_pictures_that_change_their_size_seeks() {
    let sizes_change = Options {
        sizes_change: true,
        ..Options::default()
    };
    let at_a_size = Options {
        picture_size: Some(size(96, 72)),
        ..Options::default()
    };
    for (name, options, at) in [
        (GROWS, &at_a_size, 6),
        (SHRINKS, &sizes_change, 6),
        ("vp9-420-8.webm", &sizes_change, 2),
    ] {
        let (sought, read) = sought_and_read(name, options, at);
        assert!(sought == Some(read), "{name}");
    }
}

#[test]
fn a_picture_of_another_shape_stands_in_black_or_fills_the_frame() {
    // Four pictures of 64 by 48 and four of 96 by 64, black and grey in turn, in frames of 16:9.
    let name = "vp8-picture-changes-shape-partway.webm";
    let video = VideoFile::open(fixture(name)).expect("the file opens");
    let sizes = video.picture_sizes(|_| false);
    assert_eq!(sizes.largest, size(96, 64));
    assert!(!sizes.have_one_shape());
    let screen = sizes.on_a_screen((1920, 1080));
    assert_eq!(screen, size(113, 64));

    let mut times = Vec::new();
    for (other_shapes, widths) in [
        (OtherShapes::Fitted, [85, 96]),
        (OtherShapes::Stretched, [113, 113]),
    ] {
        let options = Options {
            picture_size: Some(screen),
            other_shapes,
            ..Options::default()
        };
        let video = VideoFile::open_with(fixture(name), &options).expect("the file opens");
        let frames: Vec<Frame> = video.collect::<Result<_, _>>().expect("the file decodes");
        assert_eq!(frames.len(), 8);
        // One report joins both readings, so they give the same frames at the same times.
        times.push(frames.iter().map(Frame::timestamp).collect::<Vec<_>>());
        assert_eq!(times.first(), times.last());
        for (at, frame) in frames.iter().enumerate() {
            let format = frame.format();
            assert_eq!((format.width, format.height), (113, 64));
            let Pixels::PlanarYCbCr8 { y, cb, cr, .. } = frame.pixels() else {
                panic!("VP8 has 8-bit Y'CbCr samples");
            };
            assert!(cb.iter().chain(cr).all(|chroma| chroma.abs_diff(128) <= 1));
            let width = widths[at / 4];
            let left = (113 - width) / 2;
            for row in y.as_chunks::<113>().0 {
                for (x, &luma) in row.iter().enumerate() {
                    let grey = at % 2 == 1 && (left..left + width).contains(&x);
                    let coded: u8 = if grey { 180 } else { 16 };
                    assert!(luma.abs_diff(coded) <= 1, "{other_shapes:?} {at} {x}");
                }
            }
        }
    }
}

#[test]
fn a_shape_that_changes_is_named_where_the_height_changes_the_colours_too() {
    let (before, error) = error_of("h264-untagged-picture-changes-shape-from-hd.h264");
    assert_eq!(before, 4, "{error}");
    assert!(matches!(error, DecodeError::ShapeChanges { .. }), "{error}");
}

#[test]
fn a_pixel_shape_in_the_header_of_a_larger_picture_ends_the_decoding() {
    let (before, error) = error_of("mjpeg-larger-pictures-with-a-pixel-shape.mkv");
    assert_eq!(before, 4, "{error}");
    assert!(
        error
            .to_string()
            .contains("states in its header that its pixels are not square"),
        "{error}"
    );
}

#[test]
fn a_reason_to_refuse_a_size_that_changes_counts_before_the_change_too() {
    for (name, message) in [
        (
            "h264-pixel-shape-changes-before-smaller-pictures.h264",
            "the shape of the picture changes within the video: it is 96 by 72 with a pixel shape of \
             4:3 in one picture and 64 by 48 at frame 9",
        ),
        // The smaller pictures have the shape of the four before them, and not that of the first four.
        (
            "h264-pixel-shape-changes-and-stays-in-smaller-pictures.h264",
            "the shape of the picture changes within the video: it is 96 by 72 in one picture and 64 by 48 \
             with a pixel shape of 4:3 at frame 9",
        ),
        (
            "mjpeg-pixel-shape-before-smaller-pictures.mkv",
            "seizurecheck does not read the layout of the video at frame 9",
        ),
        // The shape changes at the ninth picture too, which alone could be read in other frames.
        (
            "mjpeg-pixel-shape-before-another-shape.mkv",
            "seizurecheck does not read the layout of the video at frame 9",
        ),
    ] {
        let (before, error) = error_of(name);
        assert_eq!(before, 8, "{name}: {error}");
        assert!(error.to_string().starts_with(message), "{name}: {error}");
    }
}

#[test]
fn only_pictures_smaller_than_the_largest_count_as_enlarged() {
    // The last ten pictures are the largest, and their pixels are only made square.
    for (name, larger, shape) in [
        (
            "h264-columns-of-480x270-before-640x540.h264",
            size(960, 540),
            (3, 2),
        ),
        (
            "h264-columns-of-360x270-before-480x360.h264",
            size(640, 360),
            (4, 3),
        ),
    ] {
        let mut video = at_size(name, larger).expect("the file opens");
        let frames: Vec<Frame> = video
            .by_ref()
            .collect::<Result<_, _>>()
            .expect("the file decodes");
        assert_eq!(frames.len(), 20, "{name}");
        let notes = video.notes();
        assert_eq!(
            notes.enlarged_frames,
            Some(EnlargedFrames {
                count: 10,
                first: frames[0].timestamp(),
                last: frames[9].timestamp(),
            }),
            "{name}"
        );
        let stated = notes.pixels_made_square.expect("a pixel shape");
        assert_eq!((stated.numerator, stated.denominator), shape, "{name}");
    }
}
