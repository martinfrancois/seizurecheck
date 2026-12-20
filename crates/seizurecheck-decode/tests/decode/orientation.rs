//! A file whose display matrix turns or mirrors the picture: `PresentedVideo` hands out the
//! frames as the `ffmpeg` program shows them, and `VideoFile` as stored.

use seizurecheck_core::frame::{ChromaSubsampling, Frame, Pixels};
use seizurecheck_decode::{
    DecodeError, DisplayMatrix, Orientation, Presentation, PresentedVideo, VideoFile,
};

use crate::{error_of, fixture, once};

/// The seven ways to turn or mirror the 16 by 8 test picture, and the width and height of each
/// as shown.
const TURNED: [(&str, (u32, u32)); 7] = [
    ("display-rotation-0-hflip", (16, 8)),
    ("display-rotation-90", (8, 16)),
    ("display-rotation-90-hflip", (8, 16)),
    ("display-rotation-180", (16, 8)),
    ("display-rotation-180-hflip", (16, 8)),
    ("display-rotation-270", (8, 16)),
    ("display-rotation-270-hflip", (8, 16)),
];

#[test]
fn each_turn_and_mirror_gives_the_frames_the_ffmpeg_program_shows() {
    for (name, shown) in TURNED {
        let turned = PresentedVideo::open_with(
            fixture(&format!("{name}.mp4")),
            &once(),
            Presentation::StoredPictures,
        )
        .expect("the fixture opens");
        assert_eq!(
            (turned.info().format.width, turned.info().format.height),
            (16, 8),
            "{name}: the info describes the stored frames"
        );
        let reference = VideoFile::open_with(fixture(&format!("{name}-autorotated.mkv")), &once())
            .expect("the reference opens");
        let turned: Vec<_> = turned.map(|frame| frame.expect("a frame")).collect();
        let reference: Vec<_> = reference.map(|frame| frame.expect("a frame")).collect();
        assert_eq!(turned.len(), 3, "{name}");
        assert_eq!(turned.len(), reference.len(), "{name}");
        for (frame, shown_by_ffmpeg) in turned.iter().zip(&reference) {
            assert_eq!(
                (frame.format().width, frame.format().height),
                shown,
                "{name}"
            );
            assert_eq!(frame.format(), shown_by_ffmpeg.format(), "{name}");
            assert_eq!(frame.pixels(), shown_by_ffmpeg.pixels(), "{name}");
        }
    }
}

/// The frames of a fixture as `VideoFile` hands them out.
fn stored_frames(name: &str) -> Vec<Frame> {
    VideoFile::open_with(fixture(name), &once())
        .expect("the fixture opens")
        .map(|frame| frame.expect("a frame"))
        .collect()
}

/// The fixtures with a display matrix hold the same three stored frames of 16 by 8 pixels, and
/// `display-rotation-0-hflip-autorotated.mkv` holds them mirrored back to front, which the
/// `ffmpeg` program wrote without any matrix. So the stored frames of one file equal those of
/// every other, and the mirror of the reference.
#[test]
fn the_stored_frames_keep_their_size_and_samples() {
    let stored = stored_frames("display-rotation-90.mp4");
    let mirrored = stored_frames("display-rotation-0-hflip-autorotated.mkv");

    assert_eq!(stored.len(), 3);
    assert_eq!(mirrored.len(), 3);
    for name in [
        "display-rotation-180-hflip.mp4",
        "display-rotation-45.mp4",
        "display-rotation-89.6.mp4",
    ] {
        assert_eq!(stored_frames(name), stored, "{name}");
    }
    for (frame, mirrored) in stored.iter().zip(&mirrored) {
        assert_eq!((frame.format().width, frame.format().height), (16, 8));
        assert_eq!(planes(frame), reversed_rows(mirrored));
    }
}

/// The three planes of a 4:4:4 frame.
fn planes(frame: &Frame) -> [Vec<u16>; 3] {
    match frame.pixels() {
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y,
            cb,
            cr,
        } => [y.clone(), cb.clone(), cr.clone()],
        Pixels::PlanarYCbCr8 {
            subsampling: ChromaSubsampling::Cs444,
            y,
            cb,
            cr,
        } => [
            y.iter().copied().map(u16::from).collect(),
            cb.iter().copied().map(u16::from).collect(),
            cr.iter().copied().map(u16::from).collect(),
        ],
        _ => panic!("a 4:4:4 frame"),
    }
}

/// The three planes of a 4:4:4 frame with every row back to front.
fn reversed_rows(frame: &Frame) -> [Vec<u16>; 3] {
    let width = usize::try_from(frame.format().width).expect("the width fits");
    planes(frame).map(|plane| {
        plane
            .chunks(width)
            .flat_map(|row| row.iter().rev().copied())
            .collect()
    })
}

#[test]
fn a_turn_by_45_degrees_is_reported_and_the_frames_stay_as_stored() {
    let video = PresentedVideo::open_with(
        fixture("display-rotation-45.mp4"),
        &once(),
        Presentation::StoredPictures,
    )
    .expect("the fixture opens");

    assert_eq!(video.info().display_matrix, Some(DisplayMatrix::Angle(45)));
    let shown: Vec<_> = video.map(|frame| frame.expect("a frame")).collect();
    assert_eq!(shown, stored_frames("display-rotation-45.mp4"));
    assert_eq!(shown.len(), 3);
}

#[test]
fn a_turn_by_89_6_degrees_is_reported_and_the_frames_stay_as_stored() {
    let video = PresentedVideo::open_with(
        fixture("display-rotation-89.6.mp4"),
        &once(),
        Presentation::StoredPictures,
    )
    .expect("the fixture opens");

    assert_eq!(video.info().display_matrix, Some(DisplayMatrix::Distortion));
    let shown: Vec<_> = video.map(|frame| frame.expect("a frame")).collect();
    assert_eq!(shown, stored_frames("display-rotation-89.6.mp4"));
    assert_eq!(shown.len(), 3);
}

/// Each turn and mirror stated in a display orientation message of the H.264 stream instead of
/// its container, and the file of [`TURNED`] whose display matrix asks for the same. The `ffmpeg`
/// program shows each pair alike. FFmpeg gives only the first of the three frames the turn, the
/// key frame whose message states it.
const STATED_IN_THE_PICTURES: [(&str, &str); 7] = [
    ("display-orientation-0-hflip", "display-rotation-0-hflip"),
    ("display-orientation-90", "display-rotation-90"),
    ("display-orientation-90-vflip", "display-rotation-90-hflip"),
    ("display-orientation-180", "display-rotation-180"),
    ("display-orientation-0-vflip", "display-rotation-180-hflip"),
    ("display-orientation-270", "display-rotation-270"),
    ("display-orientation-90-hflip", "display-rotation-270-hflip"),
];

#[test]
fn a_turn_stated_in_the_pictures_turns_every_frame_as_the_ffmpeg_program_shows() {
    for (name, as_a_matrix) in STATED_IN_THE_PICTURES {
        let turned = PresentedVideo::open_with(
            fixture(&format!("{name}.mp4")),
            &once(),
            Presentation::StoredPictures,
        )
        .expect("the fixture opens");
        let matrix = PresentedVideo::open_with(
            fixture(&format!("{as_a_matrix}.mp4")),
            &once(),
            Presentation::StoredPictures,
        )
        .expect("the fixture opens");
        assert_eq!(
            turned.info().display_matrix,
            matrix.info().display_matrix,
            "{name}"
        );
        let reference =
            VideoFile::open_with(fixture(&format!("{as_a_matrix}-autorotated.mkv")), &once())
                .expect("the reference opens");
        let turned: Vec<_> = turned.map(|frame| frame.expect("a frame")).collect();
        let reference: Vec<_> = reference.map(|frame| frame.expect("a frame")).collect();
        assert_eq!(turned.len(), 3, "{name}");
        assert_eq!(turned.len(), reference.len(), "{name}");
        for (frame, shown_by_ffmpeg) in turned.iter().zip(&reference) {
            assert_eq!(frame.format(), shown_by_ffmpeg.format(), "{name}");
            assert_eq!(frame.pixels(), shown_by_ffmpeg.pixels(), "{name}");
        }
    }
}

#[test]
fn a_turn_by_90_degrees_stated_in_the_pictures_reads_as_a_transpose_with_the_columns_reversed() {
    let counter_clockwise = Some(DisplayMatrix::Orientation(Orientation {
        transposed: true,
        columns_reversed: true,
        rows_reversed: false,
    }));
    for name in [
        "display-orientation-90.mp4",
        "display-orientation-as-the-container.mp4",
        "display-orientation-90.hevc",
    ] {
        let video = PresentedVideo::open_with(fixture(name), &once(), Presentation::StoredPictures)
            .unwrap_or_else(|error| panic!("{name} does not open: {error}"));
        assert_eq!(video.info().display_matrix, counter_clockwise, "{name}");
        let shown: Vec<_> = video.map(|frame| frame.expect("a frame")).collect();
        assert_eq!(shown.len(), 3, "{name}");
        for frame in &shown {
            // The stored frames are wider than high.
            assert!(frame.format().width < frame.format().height, "{name}");
        }
    }
}

/// The pictures of a stream state a turn that the container's display matrix contradicts, or
/// that changes from one part of the stream to the next. Players differ on which turn they
/// follow, so seizurecheck cannot tell which picture is shown.
#[test]
fn pictures_that_ask_for_two_turns_are_not_read() {
    for (name, frames_before, reason) in [
        (
            "unproven-display-orientation-against-the-container.mp4",
            0,
            "the file asks in two ways how to show the picture: turned by 90 degrees clockwise, \
             and turned by 90 degrees counter-clockwise. The container's display matrix and the \
             stream's pictures disagree, and players differ on which they follow",
        ),
        (
            "unproven-display-orientation-changes.mp4",
            3,
            "a picture asks for the picture to be turned by 90 degrees clockwise after \
             pictures that asked for it to be turned by 90 degrees counter-clockwise, and \
             seizurecheck turns every frame of a video alike",
        ),
        (
            "unproven-display-orientation-after-none.mp4",
            3,
            "a picture asks for the picture to be turned by 90 degrees counter-clockwise \
             after pictures that asked for it to be shown as stored, and seizurecheck turns \
             every frame of a video alike",
        ),
        (
            "unproven-no-display-orientation-after-one.mp4",
            3,
            "a key picture states no turn after pictures that asked for the picture to be \
             turned by 90 degrees counter-clockwise. A key picture ends the turn that the \
             pictures before it stated, but the ffmpeg program keeps it, so seizurecheck cannot \
             tell which picture is shown",
        ),
    ] {
        let (decoded, error) = error_of(name);
        assert_eq!(decoded, frames_before, "{name}");
        let DecodeError::NotRead { reason: actual, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!(actual, reason, "{name}");
    }
}

/// The luma of a frame of 8-bit samples.
fn luma(frame: &Frame) -> &[u8] {
    match frame.pixels() {
        Pixels::PlanarYCbCr8 { y, .. } => y,
        _ => panic!("a frame of 8-bit samples"),
    }
}

/// A file of 16 by 8 pixels of 4:3 that asks for a turn by 90 degrees counter-clockwise. Its
/// pixels made square give a picture of 21 by 8, which the turn shows as 8 by 21. Each pixel of
/// that picture is the stored pixel under its centre, so the stored columns 1, 4, 8, 11 and 14
/// are shown twice and no sample changes. Why:
/// `docs/adr/0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md`.
#[test]
fn pixels_wider_than_square_are_shown_square_by_repeating_whole_columns() {
    let name = "h264-rotated-90-sar-4-3.mp4";
    let video = PresentedVideo::open_with(fixture(name), &once(), Presentation::StoredPictures)
        .expect("the fixture opens");
    assert_eq!(video.info().shown_size(), (8, 21));
    let shown: Vec<_> = video.map(|frame| frame.expect("a frame")).collect();
    let stored = stored_frames(name);

    assert_eq!(shown.len(), stored.len());
    assert_ne!(shown.len(), 0);
    let columns: Vec<usize> = (0..21).map(|column| (2 * column + 1) * 16 / 42).collect();
    assert_eq!(
        columns,
        [
            0, 1, 1, 2, 3, 4, 4, 5, 6, 7, 8, 8, 9, 10, 11, 11, 12, 13, 14, 14, 15
        ]
    );
    for (shown, stored) in shown.iter().zip(&stored) {
        assert_eq!((shown.format().width, shown.format().height), (8, 21));
        let shown = &planes(shown)[0];
        let stored = luma(stored);
        for y in 0..21 {
            for x in 0..8 {
                // Turned counter-clockwise: the last column of the square picture is the top row.
                let column = columns[20 - y];
                assert_eq!(
                    shown[y * 8 + x],
                    u16::from(stored[x * 16 + column]),
                    "{x}, {y}"
                );
            }
        }
    }
}

/// An MXF file states the shape of the picture it shows, 16:9 here, and FFmpeg works out the
/// shape of its pixels from the height the decoder gives. H.264 of 1080 lines is stored in 1088
/// and cropped to 1080, so the pixels are square, not 136:135 as the 1088 stored lines would
/// make them, and the picture is shown at the size it is stored.
#[test]
fn a_1080_line_picture_in_mxf_stated_as_16_by_9_has_square_pixels() {
    let video = PresentedVideo::open_with(
        fixture("h264-strobe-1080i25.mxf"),
        &once(),
        Presentation::StoredPictures,
    )
    .expect("the fixture opens");
    assert_eq!(video.info().shown_size(), (1920, 1080));
    let first = video.take(1).next().expect("a frame").expect("decodes");
    assert_eq!((first.format().width, first.format().height), (1920, 1080));
}

/// FFmpeg reads a PNG's pHYs chunk the other way round from the PNG specification, and web
/// browsers ignore it, so a shape that only the header of a picture states is not applied and is
/// reported apart, for the command to refuse.
#[test]
fn a_pixel_shape_that_only_a_png_header_states_is_not_applied() {
    let video = PresentedVideo::open_with(
        fixture("apng-pixels-not-square.apng"),
        &once(),
        Presentation::StoredPictures,
    )
    .expect("the fixture opens");
    assert_eq!(video.info().sample_aspect_ratio, None);
    assert!(video.info().pixel_shape_in_a_picture_header);
    assert_eq!(video.info().shown_size(), (16, 16));
    let first = video.take(1).next().expect("a frame").expect("decodes");
    assert_eq!((first.format().width, first.format().height), (16, 16));
}
