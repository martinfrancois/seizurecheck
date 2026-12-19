//! Dolby Vision in MP4, Matroska and bare HEVC.
//!
//! A video whose configuration states a base layer that is compatible with nothing, as profile 5
//! does, is not read, and neither is profile 5 with another compatibility or a stream without a
//! base layer. A base layer that is HDR10 is read as the stream states it. Why:
//! `docs/adr/0342-a-dolby-vision-video-whose-base-layer-is-compatible-with-nothing-gets-no-verdict.md`.

use seizurecheck_core::colour::{Matrix, Primaries, Range, Transfer};
use seizurecheck_decode::{ColourTags, DecodeError, VideoFile};

use crate::{fixture, frames, once, open};

/// The reason a fixture does not open, which names no frame and no byte.
fn refusal(name: &str) -> String {
    let Err(error) = VideoFile::open_with(fixture(name), &once()) else {
        panic!("{name} opens");
    };
    let DecodeError::NotRead { position, reason } = error else {
        panic!("{name} gives {error:?}");
    };
    assert_eq!((position.frame, position.byte), (0, None), "{name}");
    reason
}

#[test]
fn a_base_layer_compatible_with_nothing_is_not_read_in_mp4_or_in_matroska() {
    for name in [
        "unproven-dolby-vision-profile-5.mp4",
        "unproven-dolby-vision-profile-5.mkv",
    ] {
        assert_eq!(
            refusal(name),
            "the Dolby Vision configuration of the video, as FFmpeg reads it, has profile 5 and \
             a base layer that is compatible with nothing (`dv_bl_signal_compatibility_id` 0): \
             seizurecheck does not apply the processing of Dolby Vision and does not measure \
             such a base layer",
            "{name}"
        );
    }
}

#[test]
fn a_base_layer_compatible_with_nothing_is_not_read_in_another_profile() {
    assert_eq!(
        refusal("unproven-dolby-vision-profile-8-compatible-with-nothing.mp4"),
        "the Dolby Vision configuration of the video, as FFmpeg reads it, has profile 8 and a \
         base layer that is compatible with nothing (`dv_bl_signal_compatibility_id` 0): \
         seizurecheck does not apply the processing of Dolby Vision and does not measure such a \
         base layer"
    );
}

#[test]
fn profile_5_that_states_an_hdr10_base_layer_is_not_read() {
    assert_eq!(
        refusal("unproven-dolby-vision-profile-5-with-hdr10.mp4"),
        "the Dolby Vision configuration of the video, as FFmpeg reads it, has profile 5, whose \
         base layer is compatible with nothing, and a `dv_bl_signal_compatibility_id` of 1, \
         which contradict each other"
    );
}

#[test]
fn a_stream_without_a_base_layer_is_not_read() {
    assert_eq!(
        refusal("unproven-dolby-vision-without-a-base-layer.mp4"),
        "the Dolby Vision configuration of the video, as FFmpeg reads it, has profile 8 and no \
         base layer in the stream (`bl_present_flag` 0), so the stream does not hold the \
         pictures a player shows"
    );
}

#[test]
fn bare_hevc_stops_at_the_first_picture_with_profile_5_metadata() {
    let (decoded, error) = crate::error_of("unproven-dolby-vision-profile-5.hevc");
    let DecodeError::NotRead { position, reason } = error else {
        panic!("expected a refusal, got {error:?}");
    };
    assert_eq!(decoded, 2);
    assert_eq!(position.frame, 2);
    assert_eq!(
        reason,
        "the metadata of this HEVC frame indicates Dolby Vision profile 5. A player reshapes \
         the picture before showing it, and seizurecheck cannot measure that picture"
    );
}

#[test]
fn a_base_layer_that_is_hdr10_is_read_with_the_colours_the_stream_states() {
    // Of the two-track files, the selected stream holds the base layer.
    for name in [
        "dolby-vision-profile-8-hdr10.hevc",
        "dolby-vision-profile-8-hdr10.mp4",
        "dolby-vision-profile-8-hdr10.mkv",
        "dolby-vision-profile-7-in-two-tracks.mp4",
        "dolby-vision-profile-7-base-layer-track-first.mkv",
        "dolby-vision-profile-7-in-one-track.mkv",
    ] {
        assert_eq!(
            open(name, &once()).info().tagged,
            ColourTags {
                primaries: Some(Primaries::Bt2020),
                transfer: Some(Transfer::Pq),
                matrix: Some(Matrix::Bt2020NonConstant),
                range: Some(Range::Narrow),
            },
            "{name}"
        );
        assert_eq!(frames(name, &once()).len(), 3, "{name}");
    }
}

#[test]
fn an_enhancement_layer_track_that_ffmpeg_picks_is_not_read_though_it_states_a_base_layer() {
    // The configuration of the first track of this Matroska file states profile 7, an
    // enhancement layer and a base layer in the stream, as enhancement layer tracks in Matroska
    // files often do. The two tracks are alike in all FFmpeg picks a track by and state no bit
    // rate, so it picks the first.
    assert_eq!(
        refusal("unproven-dolby-vision-enhancement-layer-track-first.mkv"),
        "FFmpeg takes the video stream for the enhancement layer of a Dolby Vision video in two \
         tracks, and a player does not show the pictures of an enhancement layer alone"
    );
}

#[test]
fn an_enhancement_layer_track_that_states_no_base_layer_is_refused_for_its_configuration() {
    // The same file with a configuration that states no base layer in the stream. FFmpeg pairs
    // the tracks here too, and the message is the one for the configuration.
    assert_eq!(
        refusal("unproven-dolby-vision-enhancement-layer-track-first-without-a-base-layer.mkv"),
        "the Dolby Vision configuration of the video, as FFmpeg reads it, has profile 7 and no \
         base layer in the stream (`bl_present_flag` 0), so the stream does not hold the \
         pictures a player shows"
    );
}
