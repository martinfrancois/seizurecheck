//! The most pixels a picture may have, which keeps the decoder from taking memory for a larger one.

use std::path::PathBuf;

use seizurecheck_core::frame::Frame;
use seizurecheck_decode::{DecodeError, Options, PictureSize, VideoFile, VideoInfo};

use crate::{fixture, fixture_names, once};

/// The least the command allows, however little memory there is.
const LEAST: u64 = 4096 * 2048;

fn up_to(most_pixels: u64) -> Options {
    Options {
        most_pixels: Some(most_pixels),
        ..once()
    }
}

/// What a file says and its frames, up to the error that ends it.
fn read(name: &str, options: &Options) -> (Option<VideoInfo>, Vec<Frame>, Option<DecodeError>) {
    let mut video = match VideoFile::open_with(fixture(name), options) {
        Ok(video) => video,
        Err(error) => return (None, Vec::new(), Some(error)),
    };
    let info = Some(video.info().clone());
    let mut frames = Vec::new();
    for frame in video.by_ref() {
        match frame {
            Ok(frame) => frames.push(frame),
            Err(error) => return (info, frames, Some(error)),
        }
    }
    (info, frames, None)
}

fn is_too_many_pixels(error: &DecodeError) -> bool {
    matches!(
        error,
        DecodeError::TooManyPixels { .. } | DecodeError::TooManyPixelsBeside { .. }
    )
}

/// Runs `check` for each fixture on a few threads and gives what it found wrong.
fn in_every_fixture(check: impl Fn(&str) -> Option<String> + Sync) -> Vec<String> {
    let names = fixture_names();
    let threads = std::thread::available_parallelism().map_or(2, |count| count.get().min(8));
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|worker| {
                let (names, check) = (&names, &check);
                scope.spawn(move || {
                    let own = names.iter().skip(worker).step_by(threads);
                    own.filter_map(|name| check(name).map(|wrong| format!("{name}: {wrong}")))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("the worker ends"))
            .collect()
    })
}

#[test]
fn a_picture_with_more_pixels_than_allowed_is_refused_in_every_codec() {
    let wrong = in_every_fixture(|name| {
        let info = VideoFile::open_with(fixture(name), &once())
            .ok()?
            .info()
            .clone();
        let pixels = u64::from(info.format.width) * u64::from(info.format.height);
        match VideoFile::open_with(fixture(name), &up_to(pixels / 4)).map(drop) {
            Err(error @ DecodeError::TooManyPixels { .. }) if !error.is_about_the_content() => None,
            other => Some(format!("{} of {pixels} pixels gives {other:?}", info.codec)),
        }
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What FFmpeg learns while it reads ahead decides the stream, the frame rate and the times. So the limit may
/// end the reading and do nothing else, whatever it is.
#[test]
fn a_limit_ends_the_reading_or_changes_nothing() {
    let wrong = in_every_fixture(|name| {
        let (info, frames, error) = read(name, &once());
        let size = info
            .as_ref()
            .map_or((64, 32), |info| (info.format.width, info.format.height));
        let pixels = u64::from(size.0) * u64::from(size.1);
        let most: Vec<u64> = [1, 4, 9, 15, 16, 20, 32, 64, 256]
            .map(|sixteenths| pixels * sixteenths / 16)
            .into_iter()
            .chain([LEAST])
            .collect();
        most.into_iter().find_map(|most| {
            let (limited_info, limited, limited_error) = read(name, &up_to(most));
            let refused = limited_error.as_ref().is_some_and(is_too_many_pixels)
                && (limited_info.is_none() || limited_info == info)
                && frames.starts_with(&limited);
            let same = limited_info == info && limited == frames && limited_error == error;
            (!refused && !same).then(|| {
                format!(
                    "{info:?}, {} frames and {error:?}, with up to {most} pixels {limited_info:?}, {} \
                     frames and {limited_error:?}",
                    frames.len(),
                    limited.len()
                )
            })
        })
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_larger_stream_that_could_be_the_video_is_not_passed_over() {
    let name = "two-video-streams-the-larger-one-flashes.mov";
    let open = |options: &Options| VideoFile::open_with(fixture(name), options);
    let info = open(&once()).expect("the file opens").info().clone();
    assert_eq!((info.stream, info.format.width), (0, 128));
    let size = PictureSize {
        width: 128,
        height: 64,
    };
    let limited = up_to(128 * 64 / 2);
    let refused = Some(DecodeError::TooManyPixels { size });
    assert_eq!(open(&limited).err(), refused);
    // The user names the smaller one.
    let smaller = Options {
        stream: Some(1),
        ..limited
    };
    let info = open(&smaller)
        .expect("the smaller stream opens")
        .info()
        .clone();
    assert_eq!((info.stream, info.format.width), (1, 64));
}

#[test]
fn a_picture_beside_the_video_may_have_four_times_the_pixels() {
    let open = |most| {
        VideoFile::open_with(fixture("cover-art-larger-than-the-video.mp4"), &up_to(most)).map(drop)
    };
    assert_eq!(open(256 * 128 / 4), Ok(()));
    let size = PictureSize {
        width: 256,
        height: 128,
    };
    assert_eq!(
        open(256 * 128 / 4 - 1),
        Err(DecodeError::TooManyPixelsBeside { size })
    );
}

/// FFmpeg's decoder for VC-2 names no size. In a transport stream only FFmpeg's reading ahead finds it.
#[test]
fn a_vc_2_picture_above_the_limit_is_no_damage() {
    for name in ["vc2.mkv", "vc2.ts"] {
        let open = |most| VideoFile::open_with(fixture(name), &up_to(most)).map(drop);
        assert_eq!(open(128 * 64), Ok(()), "{name}");
        let size = PictureSize {
            width: 128,
            height: 64,
        };
        let refused = Err(DecodeError::TooManyPixels { size });
        assert_eq!(open(128 * 64 - 1), refused, "{name}");
    }
}

/// A GIF of one pixel on a screen of `width` by `height` pixels.
fn gif(name: &str, width: u16, height: u16) -> PathBuf {
    let mut gif = b"GIF89a".to_vec();
    gif.extend(width.to_le_bytes());
    gif.extend(height.to_le_bytes());
    gif.extend([0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
    gif.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0]);
    gif.extend([2, 2, 0x44, 0x01, 0, b';']);
    let path = std::env::temp_dir().join(format!("{name}-{}.gif", std::process::id()));
    std::fs::write(&path, gif).expect("the GIF is written");
    path
}

#[test]
fn the_size_of_the_picture_and_the_limit_decide_and_the_error_gives_the_size() {
    // A row counts up to a whole number of 64 pixels.
    let path = gif("most-pixels", 640, 500);
    let open = |pixels| VideoFile::open_with(&path, &up_to(pixels)).map(drop);
    assert_eq!(open(320_000), Ok(()));
    let size = PictureSize {
        width: 640,
        height: 500,
    };
    let error = open(319_999).expect_err("one pixel too many");
    assert_eq!(error, DecodeError::TooManyPixels { size });
    assert_eq!(
        error.to_string(),
        "a picture of the video has 640 by 500 pixels, which is more than the memory allows to decode"
    );
    std::fs::remove_file(path).expect("the GIF is removed");
    assert_eq!(
        DecodeError::TooManyPixelsBeside { size }.to_string(),
        "a picture beside the video, such as cover art, has 640 by 500 pixels, which is more than the \
         memory allows to decode"
    );
}

#[test]
fn a_later_picture_above_the_limit_ends_the_reading_after_the_smaller_ones() {
    // 4 pictures of 64 by 48 pixels, then larger ones of 96 by 72.
    let (_, frames, error) = read("vp8-picture-grows-partway.webm", &up_to(64 * 48));
    assert_eq!(frames.len(), 4);
    let size = PictureSize {
        width: 96,
        height: 72,
    };
    assert_eq!(error, Some(DecodeError::TooManyPixels { size }));
}
