//! H.264 streams whose pictures come in another order than they are shown in: seizurecheck analyses
//! every picture, or refuses the stream where FFmpeg can drop or misplace one. Why:
//! `docs/adr/0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md`.

use crate::h264_field_pictures::{assert_levels, stream};
use crate::{decoded, error_of};
use seizurecheck_decode::DecodeError;

#[test]
fn a_stream_whose_pictures_get_further_out_of_order_keeps_them_all() {
    // The picture with the count 12 comes after those with 18 and 14, so two are held back for it.
    // One stream says so at its start, and the other says nothing. The level of the third stream
    // allows for the 15 pictures it needs held back.
    for (name, pictures) in [
        ("h264-pictures-further-out-of-order-later", 13),
        (
            "h264-pictures-further-out-of-order-later-without-a-limit",
            13,
        ),
        ("h264-picture-15-places-late", 20),
    ] {
        let levels = stream(name).levels();
        assert_eq!(levels.len(), pictures, "{name}");
        assert_levels(name, &decoded(&format!("{name}.h264")).0, &levels);
    }
}

#[test]
fn a_picture_ffmpeg_drops_or_shows_too_late_ends_the_decoding() {
    // One stream states too small a number. Two go on, after pictures that all come in order, with a
    // stream that states the right number or none. In the last one FFmpeg returns a picture after the
    // 16 it belongs before.
    for name in [
        "h264-pictures-further-out-of-order-than-stated",
        "h264-field-and-frame-pictures-before-pictures-further-out-of-order-later",
        "h264-field-and-frame-pictures-before-pictures-further-out-of-order-later-without-a-limit",
        "h264-picture-16-places-late",
    ] {
        let (_, error) = error_of(&format!("{name}.h264"));
        let DecodeError::NotRead { reason, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!(
            reason,
            "an H.264 stream whose pictures FFmpeg does not get into the order they are shown in, so \
             that it drops one of them or shows it later",
            "{name}"
        );
    }
}

#[test]
fn an_order_count_that_starts_again_where_ffmpeg_misplaces_pictures_ends_the_decoding() {
    // FFmpeg drops the picture that starts the count again below the one before it, and in the other
    // stream every picture after the first one behind the start. Where the second field of a frame
    // starts the count again, it shows the frame or the picture after it in another place.
    for name in [
        "below-a-picture-before",
        "half-a-turn-away",
        "in-a-second-field-below-a-picture-before",
        "in-a-second-field-half-a-turn-away",
    ] {
        let (_, error) = error_of(&format!("h264-order-count-starts-again-{name}.h264"));
        let DecodeError::NotRead { reason, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!(
            reason,
            "an H.264 stream whose order of the pictures starts again without an IDR picture, where \
             FFmpeg can drop pictures or show them in another order",
            "{name}"
        );
    }
}

#[test]
fn frame_numbers_that_start_again_place_the_pictures_only_where_they_pass_zero() {
    // Both streams show their pictures in the order they are decoded in and skip frame numbers.
    let name = "h264-frame-numbers-start-again-from-zero";
    let levels = stream(name).levels();
    assert_eq!(levels.len(), 12);
    assert_levels(name, &decoded(&format!("{name}.h264")).0, &levels);

    // FFmpeg shows the picture with the number 2 after 15 before pictures it holds back.
    let (_, error) = error_of("h264-frame-numbers-skip-the-zero.h264");
    let DecodeError::NotRead { reason, .. } = error else {
        panic!("{error:?}");
    };
    assert_eq!(
        reason,
        "an H.264 stream that skips the frame number 0 where its frame numbers start again, so that \
         FFmpeg can show pictures in another order"
    );
}
