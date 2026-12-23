//! What an IMF package holds: its video as JPEG 2000 in MXF track files, and the composition
//! playlist that names them.
//!
//! `tests/fixtures/generate.sh` says how each file is made. FFmpeg's own command line decodes the
//! levels the tests name where it is told the pixel format.

use seizurecheck_core::colour::{Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::Pixels;
use seizurecheck_decode::{DecodeError, Package};

use crate::{error_of, frames, not_read, once, open};

/// The container and codec, and the colours the file states.
fn stated(
    name: &str,
) -> (
    Option<Primaries>,
    Option<Transfer>,
    Option<Matrix>,
    Option<Range>,
) {
    let video = open(name, &once());
    let info = video.info();
    assert_eq!(
        (info.container.as_str(), info.codec.as_str()),
        ("mxf", "jpeg2000"),
        "{name}"
    );
    let tags = info.tagged;
    (tags.primaries, tags.transfer, tags.matrix, tags.range)
}

#[test]
fn a_track_of_ycbcr_is_read_as_ycbcr_with_its_colours() {
    let bt709 = (
        Some(Primaries::Bt709),
        Some(Transfer::SdrVideo),
        Some(Matrix::Bt709),
        Some(Range::Narrow),
    );
    let pq = (
        Some(Primaries::Bt2020),
        Some(Transfer::Pq),
        Some(Matrix::Bt2020NonConstant),
        Some(Range::Narrow),
    );
    for (name, colours) in [
        ("jpeg2000-422-10.mxf", bt709),
        ("jpeg2000-1080-422-10-flash.mxf", bt709),
        // FFmpeg takes three components of one size for R'G'B', whatever the track says.
        ("jpeg2000-444-12.mxf", pq),
        ("jpeg2000-2160-444-12-flash-bt2020-pq.mxf", pq),
    ] {
        assert_eq!(stated(name), colours, "{name}");
    }
}

#[test]
fn a_track_of_rgb_has_the_range_of_its_reference_levels() {
    for (name, range) in [
        ("jpeg2000-rgb-12-full.mxf", Range::Full),
        ("jpeg2000-rgb-12-narrow.mxf", Range::Narrow),
        ("jpeg2000-rgb-12-filler.mxf", Range::Narrow),
        ("jpeg2000-rgb-12-unnamed.mxf", Range::Narrow),
    ] {
        assert_eq!(
            stated(name),
            (
                Some(Primaries::Bt2020),
                Some(Transfer::Pq),
                Some(Matrix::Identity),
                Some(range)
            ),
            "{name}"
        );
        for frame in frames(name, &once()) {
            assert_eq!(frame.format().colour.range, range, "{name}");
        }
    }
}

#[test]
fn the_samples_of_a_flash_have_the_levels_they_were_coded_with() {
    for (name, first, second) in [
        ("jpeg2000-1080-422-10-flash.mxf", 64, 940),
        ("jpeg2000-2160-444-12-flash-bt2020-pq.mxf", 1656, 2008),
    ] {
        let decoded = frames(name, &once());
        assert_eq!(decoded.len(), 8, "{name}");
        for (index, frame) in decoded.iter().enumerate() {
            let Pixels::PlanarYCbCr { y, .. } = frame.pixels() else {
                panic!("{name} gives no Y'CbCr samples of more than 8 bits");
            };
            let level = if index % 2 == 0 { first } else { second };
            assert!(
                y.iter().all(|&sample| sample == level),
                "{name}, frame {index}: {:?}",
                y.first()
            );
        }
    }
}

#[test]
fn a_copy_that_states_another_depth_gives_the_same_samples() {
    let samples = |name: &str| -> Vec<_> {
        frames(name, &once())
            .iter()
            .map(|frame| format!("{:?} {:?}", frame.format(), frame.pixels()))
            .collect()
    };
    assert_eq!(
        samples("jpeg2000-444-12-copied.mxf"),
        samples("jpeg2000-444-12.mxf")
    );
}

#[test]
fn rgb_with_the_descriptor_of_ycbcr_is_read_by_its_matrix() {
    assert_eq!(
        stated("jpeg2000-rgb-8-tagged.mxf"),
        (
            Some(Primaries::Bt709),
            Some(Transfer::SdrVideo),
            Some(Matrix::Identity),
            Some(Range::Full)
        )
    );
}

#[test]
fn a_file_that_does_not_describe_its_pictures_is_refused() {
    for name in [
        "jpeg2000-xyz-12.mxf",
        // Blue first, where FFmpeg takes the first component for red.
        "jpeg2000-bgr-12.mxf",
        // The descriptor of Y'CbCr without a matrix, over R'G'B'.
        "jpeg2000-rgb-8-copied.mxf",
        // The matrix of Y'CbCr in MOV, where FFmpeg takes the samples for R'G'B'.
        "jpeg2000-444-12-copied.mov",
    ] {
        let reason = not_read(name);
        assert!(
            reason.contains("cannot tell their colours"),
            "{name}: {reason}"
        );
    }
}

#[test]
fn a_component_beside_the_colours_is_refused() {
    let reason = not_read("jpeg2000-rgba-8.mxf");
    assert!(
        reason.contains("one more component than its colours"),
        "{reason}"
    );
}

#[test]
fn a_code_stream_of_a_digital_cinema_package_stays_xyz() {
    let (decoded, error) = error_of("jpeg2000-cinema-12.mxf");
    assert_eq!(decoded, 0);
    assert!(
        matches!(&error, DecodeError::UnsupportedPixelFormat { format, .. } if format == "xyz12le"),
        "{error:?}"
    );
}

#[test]
fn samples_that_ffmpeg_does_not_scale_to_their_format_are_refused() {
    let reason = not_read("jpeg2000-422-11.mxf");
    assert!(
        reason.starts_with("JPEG 2000 video of 11 bits a sample"),
        "{reason}"
    );
}

#[test]
fn a_track_with_a_field_in_each_packet_is_refused() {
    let reason = not_read("jpeg2000-one-field-in-a-packet.mxf");
    assert!(
        reason.contains("each field as a picture of its own"),
        "{reason}"
    );
}

#[test]
fn a_packet_with_two_fields_is_refused_before_a_frame_leaves_one_out() {
    let (decoded, error) = error_of("jpeg2000-two-fields-in-a-packet.mxf");
    let DecodeError::NotRead { reason, .. } = error else {
        panic!("{error:?}");
    };
    assert_eq!(decoded, 0);
    assert!(reason.contains("two pictures in one packet"), "{reason}");
}

#[test]
fn a_composition_playlist_is_refused_by_name() {
    for (name, package, words) in [
        (
            "composition-playlist-of-an-imf-package.xml",
            Package::Imf,
            "check each MXF video track file",
        ),
        (
            "composition-playlist-of-a-cinema-package.xml",
            Package::DigitalCinema,
            "CIE XYZ",
        ),
    ] {
        let (_, error) = error_of(name);
        assert_eq!(
            error,
            DecodeError::CompositionPlaylist { package },
            "{name}"
        );
        let text = error.to_string();
        assert!(text.contains("composition playlist"), "{text}");
        assert!(text.contains(words), "{text}");
    }
}
