//! A file whose display matrix turns or mirrors the picture: `PresentedVideo` hands out the
//! frames as the `ffmpeg` program shows them, and `VideoFile` as stored.

use seizurecheck_core::frame::{ChromaSubsampling, Frame, Pixels};
use seizurecheck_decode::{DisplayMatrix, Presentation, PresentedVideo, VideoFile};

use crate::{fixture, once};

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
