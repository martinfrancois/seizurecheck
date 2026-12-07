//! Video whose transparency is a second coded picture beside each frame, as VP8 and VP9 store
//! it in Matroska files such as `.webm`. FFmpeg's decoders leave that picture out. Why:
//! `docs/adr/0331-a-video-whose-transparency-is-a-second-coded-picture-is-not-read.md`.

use seizurecheck_decode::{DecodeError, Options, Position, VideoFile};

use crate::{decoded, error_of, fixture};

/// The refusal at a packet that carries an alpha picture.
fn refusal(frame: u64, byte: u64) -> DecodeError {
    DecodeError::NotRead {
        position: Position {
            frame,
            byte: Some(byte),
        },
        reason: "a WebM or Matroska video with transparency, stored as a second coded picture \
                 beside a frame (BlockAddID 1), which the decoder leaves out, so a verdict would \
                 be about pictures without that transparency"
            .to_owned(),
    }
}

#[test]
fn a_video_whose_frames_carry_a_coded_alpha_picture_does_not_open() {
    for (name, first_packet) in [
        // libvpx wrote both: the track states transparency, and every block carries the picture.
        ("vp9-alpha.webm", 443),
        ("vp8-alpha.webm", 427),
        // A copy whose track does not state transparency. Chromium shows it opaque, and FFmpeg
        // with libvpx decodes its transparency.
        ("vp9-alpha-not-stated.webm", 428),
    ] {
        let error = VideoFile::open_with(fixture(name), &Options::default())
            .err()
            .unwrap_or_else(|| panic!("{name} opens"));

        assert_eq!(error, refusal(0, first_packet), "{name}");
    }
}

#[test]
fn an_alpha_picture_that_first_comes_with_a_later_frame_ends_the_decoding_there() {
    // A Matroska file that is no WebM, which FFmpeg joined from three opaque frames and the
    // three frames of `vp9-alpha.webm`. FFmpeg with libvpx decodes it as three opaque pictures
    // and three with opacity.
    let (decoded, error) = error_of("vp9-alpha-after-opaque-frames.mkv");

    assert_eq!(decoded, 3);
    assert_eq!(error, refusal(3, 848));
}

#[test]
fn a_track_that_states_transparency_and_stores_no_alpha_picture_is_read_as_opaque() {
    // What FFmpeg writes when it encodes a transparent WebM again without libvpx's decoder:
    // the track still says AlphaMode 1, and no block carries a second picture. Chromium and
    // FFmpeg with libvpx show such a file opaque. `lossless.rs` compares its frames with the
    // source.
    let (frames, notes) = decoded("vp9-alpha-stated-without-alpha.webm");

    assert_eq!(frames.len(), 3);
    assert_eq!(notes.transparent_frames, 0);
}

#[test]
fn a_block_addition_with_another_number_is_passed_over() {
    // Only the number 1 is the picture of the codec. This copy of `vp9-alpha.webm` carries the
    // same bytes under the number 2, which Chromium drops and FFmpeg with libvpx does not
    // decode. `lossless.rs` compares its frames with the source.
    let (frames, notes) = decoded("vp9-block-addition-2.webm");

    assert_eq!(frames.len(), 3);
    assert_eq!(notes.transparent_frames, 0);
}
