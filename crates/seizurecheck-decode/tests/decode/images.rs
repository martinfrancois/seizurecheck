//! Animated images: the loop a viewer sees, and what stands behind transparent pixels.

use std::time::Duration;

use seizurecheck_core::frame::{Frame, Pixels, TimeBase};
use seizurecheck_decode::{Backdrop, DecodeError, Options, PlayCount, VideoFile};

use crate::{fixture, frames, once, open};

fn rgb(frame: &Frame) -> &[u16] {
    match frame.pixels() {
        Pixels::PackedRgb(samples) => samples,
        Pixels::PlanarYCbCr { .. } | Pixels::PlanarYCbCr8 { .. } => {
            panic!("expected an R'G'B' frame")
        }
    }
}

fn with_backdrop(backdrop: Backdrop) -> Options {
    Options { backdrop, ..once() }
}

#[test]
fn an_animated_gif_repeats_for_five_seconds_after_its_first_pass() {
    let once = frames("gif-transparent.gif", &once());
    assert_eq!(once.len(), 3);

    let mut video = VideoFile::open(fixture("gif-transparent.gif")).unwrap();
    let looped: Vec<Frame> = video.by_ref().map(Result::unwrap).collect();
    // One pass is 0.3 seconds: three frames of 10 hundredths of a second. The tail ends 5
    // seconds after it, at 530 hundredths, so the frames at 0, 10 ... 520 are yielded.
    assert_eq!(looped.len(), 53);
    for (index, frame) in looped.iter().enumerate() {
        assert_eq!(
            frame.timestamp().pts,
            i64::try_from(index).unwrap() * 10,
            "frame {index}"
        );
        assert!(
            frame.pixels() == once[index % 3].pixels(),
            "frame {index} is not frame {} of the first pass",
            index % 3
        );
    }
    // 17 full passes of three frames, then two frames of the next: 17 passes after the first.
    assert_eq!(video.notes().repeated_passes, 17);
    assert_eq!(video.notes().first_pass_end.map(|end| end.pts), Some(30));
    assert_eq!(video.end().map(|end| end.pts), Some(530));
}

#[test]
fn the_loop_tail_can_be_set() {
    let options = Options {
        loop_tail: Duration::from_secs(1),
        ..Options::default()
    };
    // APNG counts in 1/100,000 of a second: a pass is 30,000 ticks, and the tail ends at
    // 130,000, so the frames at 0, 10,000 ... 120,000 are yielded.
    let times: Vec<i64> = frames("apng-rgb-8.apng", &options)
        .iter()
        .map(|frame| frame.timestamp().pts)
        .collect();
    assert_eq!(
        times,
        (0..13).map(|frame| frame * 10_000).collect::<Vec<i64>>()
    );
}

#[test]
fn animated_png_delays_keep_the_fraction_the_file_states() {
    // 31 frames with a delay of 1/30 s each. FFmpeg reads each as 3,333 ticks of 1/100,000 s,
    // which would put frame 30 at 0.9999 s.
    let mut video = open("apng-delays-of-a-thirtieth.apng", &once());
    assert_eq!(video.info().time_base, TimeBase::new(1, 30).unwrap());
    let times: Vec<i64> = video
        .by_ref()
        .map(|frame| frame.unwrap().timestamp().pts)
        .collect();
    assert_eq!(times, (0..31).collect::<Vec<i64>>());
    assert_eq!(video.end().map(|end| end.pts), Some(31));
    assert_eq!(video.notes().rounded_frame_delays, 0);
}

#[test]
fn animated_png_delays_stay_exact_in_a_file_without_its_end() {
    // FFmpeg reads every frame of an animated PNG that lacks its IEND chunk, so the decoder
    // takes the delays up to where the file ends, and then refuses the file as cut.
    let mut video = open("damaged-apng-without-its-end.apng", &once());
    assert_eq!(video.info().time_base, TimeBase::new(1, 30).unwrap());
    let read: Vec<_> = video.by_ref().collect();
    let (frames, errors) = read.split_at(31);
    let times: Vec<i64> = frames
        .iter()
        .map(|frame| frame.as_ref().unwrap().timestamp().pts)
        .collect();
    assert_eq!(times, (0..31).collect::<Vec<i64>>());
    let [Err(DecodeError::Damaged { message, .. })] = errors else {
        panic!("{errors:?}");
    };
    assert_eq!(
        message,
        "the animated PNG ends without the IEND chunk that ends every PNG"
    );
}

#[test]
fn animated_png_delays_ffmpeg_reads_exactly_keep_its_times() {
    // Delays of 1/10 s are 10,000 ticks of 1/100,000 s each.
    let mut video = open("apng-rgb-8.apng", &once());
    assert_eq!(video.info().time_base, TimeBase::new(1, 100_000).unwrap());
    let times: Vec<i64> = video
        .by_ref()
        .map(|frame| frame.unwrap().timestamp().pts)
        .collect();
    assert_eq!(times, [0, 10_000, 20_000]);
    assert_eq!(video.notes().rounded_frame_delays, 0);
}

#[test]
fn animated_png_delays_stay_exact_in_a_loop() {
    // Each pass lasts 31/30 s, so the second pass starts at exactly 31 ticks of 1/30 s.
    let options = Options {
        loop_tail: Duration::from_secs(1),
        ..Options::default()
    };
    let times: Vec<i64> = frames("apng-delays-of-a-thirtieth.apng", &options)
        .iter()
        .map(|frame| frame.timestamp().pts)
        .collect();
    assert_eq!(times, (0..61).collect::<Vec<i64>>());
}

#[test]
fn every_kind_of_animated_image_loops() {
    let options = Options {
        loop_tail: Duration::from_millis(300),
        ..Options::default()
    };
    for name in [
        "gif-transparent.gif",
        "apng-rgba-8.apng",
        "webp-rgba.webp",
        "avif-444-8.avif",
    ] {
        let once = frames(name, &once());
        let twice = frames(name, &options);
        assert_eq!((once.len(), twice.len()), (3, 6), "{name}");
        let pass = twice[3].timestamp().pts - twice[0].timestamp().pts;
        for (first, second) in twice[..3].iter().zip(&twice[3..]) {
            assert!(first.pixels() == second.pixels(), "{name}");
            assert_eq!(
                second.timestamp().pts - first.timestamp().pts,
                pass,
                "{name}"
            );
        }
    }
}

#[test]
fn an_animated_png_longer_than_ffmpeg_probes_before_its_first_frame_is_read_as_an_animation() {
    // Why: `docs/adr/0313-an-animated-png-longer-than-ffmpeg-s-probe-before-its-first-frame-is-read-as-an-animation.md`.
    // `lossless.rs` compares the pixels of both files with the rendered source.
    for name in [
        "apng-with-a-text-chunk-longer-than-ffmpeg-probes.apng",
        // The file a second time after the first `IEND` chunk: a browser shows the first.
        "apng-with-a-text-chunk-longer-than-ffmpeg-probes-written-twice.apng",
    ] {
        let mut video = open(name, &once());
        assert_eq!(video.info().container, "apng", "{name}");
        assert_eq!(video.info().play_count, Some(PlayCount::Forever), "{name}");
        // Three frames 100 ms apart: frame n starts at n tenths of a second, exactly.
        let read: Vec<Frame> = video.by_ref().map(Result::unwrap).collect();
        assert_eq!(read.len(), 3, "{name}");
        for (tenths, frame) in (0_i64..).zip(&read) {
            let timestamp = frame.timestamp();
            assert_eq!(
                timestamp.pts * 10 * i64::from(timestamp.time_base.numerator()),
                tenths * i64::from(timestamp.time_base.denominator()),
                "{name}, frame {tenths}"
            );
        }
    }
}

#[test]
fn a_png_file_that_holds_a_second_png_after_the_first_is_refused() {
    let (frames, error) = crate::error_of("still-written-twice.png");
    assert_eq!(frames, 1);
    let DecodeError::NotRead { reason, .. } = error else {
        panic!("{error:?}");
    };
    assert_eq!(reason, "a second PNG starts at byte 134");
}

#[test]
fn a_video_file_and_a_single_picture_do_not_loop() {
    assert_eq!(frames("h264-420-8-bt709.mp4", &Options::default()).len(), 9);
    let mut picture = open("gif-one-frame.gif", &Options::default());
    assert!(picture.info().animated_image);
    assert_eq!(picture.by_ref().count(), 1);
    assert_eq!(picture.notes().repeated_passes, 0);
}

#[test]
fn transparent_pixels_show_the_backdrop() {
    // In the first frame the pixel at the top left is fully transparent, and the third pixel of
    // the first row is opaque with the colour of the left half.
    let white = frames("apng-rgba-8.apng", &once());
    assert_eq!(rgb(&white[0])[..3], [255, 255, 255]);
    assert_eq!(rgb(&white[0])[6..9], [200, 60, 90]);

    let black = frames("apng-rgba-8.apng", &with_backdrop(Backdrop::Black));
    assert_eq!(rgb(&black[0])[..3], [0, 0, 0]);
    assert_eq!(rgb(&black[0])[6..9], [200, 60, 90]);
}

#[test]
fn a_narrow_range_backdrop_is_video_white_or_video_black_without_colour() {
    let planes = |backdrop| {
        let frames = frames("raw-yuva420p.nut", &with_backdrop(backdrop));
        match frames[0].pixels() {
            Pixels::PlanarYCbCr { y, cb, cr, .. } => (y[0], cb[0], cr[0]),
            Pixels::PlanarYCbCr8 { y, cb, cr, .. } => {
                (u16::from(y[0]), u16::from(cb[0]), u16::from(cr[0]))
            }
            Pixels::PackedRgb(_) => panic!("expected a Y'CbCr frame"),
        }
    };
    assert_eq!(planes(Backdrop::White), (235, 128, 128));
    assert_eq!(planes(Backdrop::Black), (16, 128, 128));
}

#[test]
fn frames_with_transparent_pixels_are_counted() {
    for (name, transparent) in [
        ("apng-rgba-8.apng", 3),
        ("gif-transparent.gif", 3),
        ("webp-rgba.webp", 3),
        ("prores-4444-alpha.mov", 3),
        ("raw-pal8.nut", 3),
        ("apng-rgb-8.apng", 0),
        ("h264-420-8-bt709.mp4", 0),
    ] {
        let mut video = open(name, &once());
        assert!(video.by_ref().all(|frame| frame.is_ok()), "{name}");
        assert_eq!(video.notes().transparent_frames, transparent, "{name}");
    }
}
