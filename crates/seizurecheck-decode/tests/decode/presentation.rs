//! Per-picture facts remain available before explicit field presentation.

use seizurecheck_core::frame::FieldOrder;
use seizurecheck_decode::{FieldCondition, Options, VideoFile};

use super::{ending, not_read, once, open};

fn picture_orders(mut video: VideoFile) -> Vec<FieldOrder> {
    std::iter::from_fn(|| video.next_picture())
        .map(|picture| picture.unwrap().flags.field_order())
        .collect()
}

#[test]
fn picture_metadata_retains_each_fields_order_without_changing_raw_iteration() {
    let mut raw = open("field-order-changes.m2v", &once());
    assert!(
        raw.by_ref()
            .all(|frame| frame.unwrap().format().field_order == FieldOrder::TopFieldFirst)
    );
    assert_eq!(raw.notes().frames_with_other_field_order, 3);
    let orders = picture_orders(open("field-order-changes.m2v", &once()));
    assert_eq!(
        orders,
        [
            FieldOrder::TopFieldFirst,
            FieldOrder::TopFieldFirst,
            FieldOrder::TopFieldFirst,
            FieldOrder::BottomFieldFirst,
            FieldOrder::BottomFieldFirst,
            FieldOrder::BottomFieldFirst,
        ]
    );
}

#[test]
fn avi_field_patch_has_independent_intervals_and_literal_source_samples() {
    use seizurecheck_core::frame::{Pixels, TimeBase};
    use seizurecheck_core::presentation::{IntervalOrigin, PictureInterval};
    for (name, order) in [
        ("ffv1-field-patch-tff.avi", FieldOrder::TopFieldFirst),
        ("ffv1-field-patch-bff.avi", FieldOrder::BottomFieldFirst),
    ] {
        let mut video = open(name, &once());
        let mut count = 0;
        while let Some(picture) = video.next_picture() {
            let picture = picture.unwrap();
            assert_eq!(picture.index, count);
            assert_eq!(picture.flags.field_order(), order);
            assert_eq!(picture.flags.repeated_fields, 0);
            assert_eq!(picture.frame.timestamp().pts, i64::try_from(count).unwrap());
            assert_eq!(
                picture.frame.timestamp().time_base,
                TimeBase::new(1, 25).unwrap()
            );
            assert_eq!(
                picture.source_interval,
                Some(PictureInterval {
                    ticks: 1,
                    origin: IntervalOrigin::AviStreamHeader,
                })
            );
            let Pixels::PackedRgb(samples) = picture.frame.pixels() else {
                panic!("expected RGB");
            };
            for row in 0..64 {
                for column in 0..100 {
                    let expected = if row % 2 == 0 && (30..70).contains(&column) {
                        255
                    } else {
                        0
                    };
                    let offset = (row * 100 + column) * 3;
                    assert_eq!(&samples[offset..offset + 3], &[expected; 3]);
                }
            }
            count += 1;
        }
        assert_eq!(count, 25);
    }
}

#[test]
fn explicit_encoded_field_presentation_yields_fifty_samples() {
    use seizurecheck_core::frame::{Pixels, TimeBase};
    use seizurecheck_decode::{Presentation, PresentedVideo};
    for (name, bottom_first) in [
        ("ffv1-field-patch-tff.avi", false),
        ("ffv1-field-patch-bff.avi", true),
    ] {
        let raw: Vec<_> = open(name, &once()).map(Result::unwrap).collect();
        assert_eq!(raw.len(), 25);
        let shown: Vec<_> =
            PresentedVideo::new(open(name, &once()), Presentation::SpatialBobRepeat)
                .map(Result::unwrap)
                .collect();
        assert_eq!(shown.len(), 50);
        for (index, frame) in shown.iter().enumerate() {
            assert_eq!(frame.format().field_order, FieldOrder::Progressive);
            assert_eq!(frame.timestamp().pts, i64::try_from(index).unwrap());
            assert_eq!(frame.timestamp().time_base, TimeBase::new(1, 50).unwrap());
            let Pixels::PackedRgb(samples) = frame.pixels() else {
                panic!("expected RGB");
            };
            for (pixel, channels) in samples.as_chunks::<3>().0.iter().enumerate() {
                let bright =
                    index % 2 == usize::from(bottom_first) && (30..70).contains(&(pixel % 100));
                assert_eq!(channels, &[if bright { 255 } else { 0 }; 3]);
            }
        }
    }
}

#[test]
fn mpeg_ts_field_presentation_preserves_source_times_through_b_picture_reordering() {
    use super::fixture;
    use seizurecheck_core::frame::{ChromaSubsampling, Pixels, TimeBase};
    use seizurecheck_core::presentation::IntervalOrigin;
    use seizurecheck_decode::{Presentation, PresentedVideo};

    // Literal PES times at 25 Hz, split into two equal field intervals. The source starts
    // at 1.44 seconds; neither presentation path shifts it to zero.
    let times = [
        129_600, 131_400, 133_200, 135_000, 136_800, 138_600, 140_400, 142_200, 144_000, 145_800,
        147_600, 149_400, 151_200, 153_000, 154_800, 156_600, 158_400, 160_200, 162_000, 163_800,
        165_600, 167_400, 169_200, 171_000, 172_800, 174_600, 176_400, 178_200, 180_000, 181_800,
        183_600, 185_400, 187_200, 189_000, 190_800, 192_600, 194_400, 196_200, 198_000, 199_800,
        201_600, 203_400, 205_200, 207_000, 208_800, 210_600, 212_400, 214_200, 216_000, 217_800,
    ];
    for (name, bottom_first) in [
        ("mpeg2-field-patch-tff.ts", false),
        ("mpeg2-field-patch-bff.ts", true),
        ("mpeg2-field-patch-b-pictures.ts", false),
    ] {
        let raw: Vec<_> = open(name, &once()).map(Result::unwrap).collect();
        assert_eq!(raw.len(), 25, "{name}");
        let unchanged: Vec<_> =
            PresentedVideo::open_with(fixture(name), &once(), Presentation::StoredPictures)
                .unwrap()
                .map(Result::unwrap)
                .collect();
        assert_eq!(unchanged, raw, "{name}");
        for frame in &raw {
            match frame.pixels() {
                Pixels::PlanarYCbCr { y, cb, cr, .. } => {
                    // Interior constant blocks avoid the lossy encoder's patch-boundary ringing.
                    assert_eq!(y[32 * 100 + 48], 235);
                    assert_eq!(y[33 * 100 + 48], 16);
                    assert!(cb.iter().chain(cr).all(|&sample| sample == 128));
                }
                Pixels::PlanarYCbCr8 { y, cb, cr, .. } => {
                    assert_eq!(y[32 * 100 + 48], 235);
                    assert_eq!(y[33 * 100 + 48], 16);
                    assert!(cb.iter().chain(cr).all(|&sample| sample == 128));
                }
                Pixels::PackedRgb(_) => panic!("expected planar source"),
            }
        }
        let mut shown =
            PresentedVideo::open_with(fixture(name), &once(), Presentation::SpatialBobRepeat)
                .unwrap();
        for (index, expected_time) in times.into_iter().enumerate() {
            let frame = shown.next().expect("all fifty samples").unwrap();
            assert_eq!(
                frame.timestamp().pts,
                expected_time,
                "{name} sample {index}"
            );
            assert_eq!(
                frame.timestamp().time_base,
                TimeBase::new(1, 90_000).unwrap()
            );
            assert_eq!(frame.format().field_order, FieldOrder::Progressive);
            let bright = index % 2 == usize::from(bottom_first);
            match frame.pixels() {
                Pixels::PlanarYCbCr {
                    subsampling,
                    y,
                    cb,
                    cr,
                } => {
                    assert_eq!(*subsampling, ChromaSubsampling::Cs444);
                    assert_eq!(y[32 * 100 + 48], if bright { 235 } else { 16 });
                    assert_eq!(y[33 * 100 + 48], if bright { 235 } else { 16 });
                    assert!(cb.iter().chain(cr).all(|&sample| sample == 128));
                }
                Pixels::PlanarYCbCr8 {
                    subsampling,
                    y,
                    cb,
                    cr,
                } => {
                    assert_eq!(*subsampling, ChromaSubsampling::Cs444);
                    assert_eq!(y[32 * 100 + 48], if bright { 235 } else { 16 });
                    assert_eq!(y[33 * 100 + 48], if bright { 235 } else { 16 });
                    assert!(cb.iter().chain(cr).all(|&sample| sample == 128));
                }
                Pixels::PackedRgb(_) => panic!("expected planar presentation"),
            }
        }
        assert!(shown.next().is_none());
        let state = shown.state().unwrap();
        assert_eq!(state.samples, 50);
        assert_eq!(state.source_pictures, 25);
        assert_eq!(state.interval_origin, IntervalOrigin::Mpeg2Sequence);
        assert_eq!(shown.end().unwrap().pts, 219_600);
    }
}

#[test]
fn h264_transport_fields_follow_pes_times_in_display_order() {
    use seizurecheck_core::frame::TimeBase;
    use seizurecheck_core::presentation::IntervalOrigin;
    use seizurecheck_decode::{Presentation, PresentedVideo};

    // The first four PES times are 133200, 147600, 140400 and 136800. The
    // B pictures belong between the first two, each with two 1800-tick fields.
    let mut shown = PresentedVideo::open_with(
        super::fixture("h264-field-patch-tff.ts"),
        &once(),
        Presentation::SpatialBobRepeat,
    )
    .unwrap();
    for index in 0..50 {
        let frame = shown.next().expect("all fifty fields").unwrap();
        assert_eq!(frame.timestamp().pts, 133_200 + index * 1_800);
        assert_eq!(
            frame.timestamp().time_base,
            TimeBase::new(1, 90_000).unwrap()
        );
    }
    assert!(shown.next().is_none());
    assert_eq!(
        shown.state().unwrap().interval_origin,
        IntervalOrigin::H264Vui
    );
    assert_eq!(shown.end().unwrap().pts, 223_200);
}

#[test]
fn h264_transport_fields_keep_reordered_pictures_before_a_missing_time() {
    assert_first_38_fields(
        "h264-field-patch-missing-pts.ts",
        133_200,
        "a packet of the video holds a picture and no PES time",
    );
}

#[test]
fn h264_transport_fields_keep_reordered_pictures_before_a_bad_marker() {
    // The decoder still owes us picture 18 when it reads packet 21.
    assert_first_38_fields(
        "h264-field-patch-bad-marker.ts",
        133_200,
        "the field model cannot verify a picture's time in its video PES header",
    );
}

#[test]
fn h264_transport_fields_stop_at_timestamp_wrap_and_keep_the_frame_clock() {
    let raw: Vec<_> = open("h264-strobe-pts-wrap.ts", &once())
        .map(|frame| frame.unwrap().timestamp().pts)
        .collect();
    assert_eq!(raw.len(), 27);
    assert_eq!(&raw[18..21], &[-3_600, 0, 3_600]);
    assert_first_38_fields(
        "h264-strobe-pts-wrap.ts",
        8_589_866_192,
        "the decoder gives a picture a time at or before the picture shown before it",
    );
}

fn assert_first_38_fields(name: &str, start: i64, reason: &str) {
    use seizurecheck_decode::{Presentation, PresentationDecodeError, PresentedVideo};

    let mut shown = PresentedVideo::open_with(
        super::fixture(name),
        &once(),
        Presentation::SpatialBobRepeat,
    )
    .unwrap();
    for index in 0..38 {
        let field = shown.next().expect("a field before the gap").unwrap();
        assert_eq!(field.timestamp().pts, start + index * 1_800, "{name}");
    }
    let Some(Err(PresentationDecodeError::UnprovedSource(why))) = shown.next() else {
        panic!("{name}: the field pass must stop at picture 19");
    };
    assert_eq!(why.condition, FieldCondition::ExactTiming);
    assert_eq!(why.found, reason, "{name}");
    assert!(shown.next().is_none());
}

#[test]
fn h264_transport_fields_stop_at_a_missing_pes_time() {
    use seizurecheck_decode::{Presentation, PresentationDecodeError, PresentedVideo};

    let name = "h264-strobe-missing-pts.ts";
    assert_eq!(open(name, &once()).map(Result::unwrap).count(), 27);
    let mut shown = PresentedVideo::open_with(
        super::fixture(name),
        &once(),
        Presentation::SpatialBobRepeat,
    )
    .unwrap();
    let error = shown.by_ref().take(3).find_map(Result::err);
    let Some(PresentationDecodeError::UnprovedSource(why)) = error else {
        panic!("the second PES has no time");
    };
    assert_eq!(why.condition, FieldCondition::ExactTiming);
    assert_eq!(
        why.found,
        "a packet of the video holds a picture and no PES time"
    );
    assert!(shown.next().is_none());
}

#[test]
fn h264_transport_fields_require_a_pes_time_even_when_hrd_supplies_the_same_time() {
    use seizurecheck_decode::{Presentation, PresentationDecodeError, PresentedVideo};

    for (name, fields) in [("h264-hrd.ts", 20), ("h264-hrd-missing-pts.ts", 10)] {
        assert_eq!(
            open(name, &once()).map(Result::unwrap).count(),
            10,
            "{name}"
        );
        let mut shown = PresentedVideo::open_with(
            super::fixture(name),
            &once(),
            Presentation::SpatialBobRepeat,
        )
        .unwrap();
        for index in 0..fields {
            let field = shown.next().expect("each field before the gap").unwrap();
            assert_eq!(field.timestamp().pts, 126_000 + index * 1_800, "{name}");
        }
        if fields == 10 {
            // FFmpeg supplies 144000 from the picture timing message even with NOFILLIN.
            let Some(Err(PresentationDecodeError::UnprovedSource(why))) = shown.next() else {
                panic!("the sixth picture needs its own PES time");
            };
            assert_eq!(why.condition, FieldCondition::ExactTiming);
            assert_eq!(
                why.found,
                "a packet of the video holds a picture and no PES time"
            );
        }
        assert!(shown.next().is_none(), "{name}");
    }
}

#[test]
fn h264_transport_fields_refuse_pes_times_that_disagree_with_the_sequence() {
    use seizurecheck_core::presentation::PresentationError;
    use seizurecheck_decode::{Presentation, PresentationDecodeError, PresentedVideo};

    let name = "h264-strobe-vui-30.ts";
    assert_eq!(open(name, &once()).map(Result::unwrap).count(), 27);
    let mut shown = PresentedVideo::open_with(
        super::fixture(name),
        &once(),
        Presentation::SpatialBobRepeat,
    )
    .unwrap();
    // The VUI gives the first picture 3000 ticks but the next PES time is 3600 ticks later.
    assert_eq!(shown.next().unwrap().unwrap().timestamp().pts, 126_000);
    assert_eq!(shown.next().unwrap().unwrap().timestamp().pts, 127_500);
    assert!(matches!(
        shown.next(),
        Some(Err(PresentationDecodeError::Prepare(
            PresentationError::InexactTiming
        )))
    ));
    assert!(shown.next().is_none());
}

#[test]
fn mpeg_ps_fields_follow_the_sequence_clock_across_shared_packets_and_b_pictures() {
    use super::fixture;
    use seizurecheck_core::frame::TimeBase;
    use seizurecheck_core::presentation::IntervalOrigin;
    use seizurecheck_decode::{Presentation, PresentedVideo};

    // The first PES states 48,600 ticks. At 25 Hz each field lasts 1,800 ticks.
    // The strobe runs two pictures longer than the field patch.
    let times = [
        48_600, 50_400, 52_200, 54_000, 55_800, 57_600, 59_400, 61_200, 63_000, 64_800, 66_600,
        68_400, 70_200, 72_000, 73_800, 75_600, 77_400, 79_200, 81_000, 82_800, 84_600, 86_400,
        88_200, 90_000, 91_800, 93_600, 95_400, 97_200, 99_000, 100_800, 102_600, 104_400, 106_200,
        108_000, 109_800, 111_600, 113_400, 115_200, 117_000, 118_800, 120_600, 122_400, 124_200,
        126_000, 127_800, 129_600, 131_400, 133_200, 135_000, 136_800, 138_600, 140_400, 142_200,
        144_000,
    ];
    for (name, pictures, samples, end) in [
        ("mpeg2-strobe-576i25.mpg", 27, 54, 145_800),
        ("mpeg2-field-patch-b-pictures.mpg", 25, 50, 138_600),
        ("mpeg2-field-patch-four-packets.mpg", 25, 50, 138_600),
    ] {
        assert_eq!(
            open(name, &once()).map(Result::unwrap).count(),
            pictures,
            "{name}"
        );
        let mut shown =
            PresentedVideo::open_with(fixture(name), &once(), Presentation::SpatialBobRepeat)
                .unwrap();
        for (index, &pts) in times[..samples].iter().enumerate() {
            let frame = shown.next().expect("each field has a sample").unwrap();
            assert_eq!(frame.timestamp().pts, pts, "{name} sample {index}");
            assert_eq!(
                frame.timestamp().time_base,
                TimeBase::new(1, 90_000).unwrap()
            );
            assert_eq!(frame.format().field_order, FieldOrder::Progressive);
        }
        assert!(shown.next().is_none(), "{name}");
        let state = shown.state().unwrap();
        assert_eq!(state.source_pictures, u64::try_from(pictures).unwrap());
        assert_eq!(state.samples, u64::try_from(samples).unwrap());
        assert_eq!(state.interval_origin, IntervalOrigin::Mpeg2Sequence);
        assert_eq!(shown.end().unwrap().pts, end, "{name}");
    }
}

fn assert_missing_pes_time_keeps_frames_and_refuses_fields(name: &str) {
    use seizurecheck_decode::{Presentation, PresentationDecodeError, PresentedVideo};

    assert_eq!(open(name, &once()).map(Result::unwrap).count(), 25);
    let mut shown = PresentedVideo::open_with(
        super::fixture(name),
        &once(),
        Presentation::SpatialBobRepeat,
    )
    .unwrap();
    let Some(Err(PresentationDecodeError::UnprovedSource(why))) = shown.next() else {
        panic!("the model must refuse the first picture");
    };
    assert_eq!(why.condition, FieldCondition::ExactTiming);
    assert!(shown.next().is_none());
}

#[test]
fn mpeg_ps_without_a_first_pes_time_keeps_frames_and_refuses_fields() {
    assert_missing_pes_time_keeps_frames_and_refuses_fields(
        "mpeg2-field-patch-missing-first-pts.mpg",
    );
}

#[test]
fn mpeg_ts_missing_pes_pts_keeps_raw_decoding_but_refuses_field_presentation() {
    assert_missing_pes_time_keeps_frames_and_refuses_fields("mpeg2-field-patch-missing-pts.ts");
}

#[test]
fn mxf_mov_and_mp4_field_presentation_takes_each_pictures_time_from_the_container() {
    use super::fixture;
    use seizurecheck_core::frame::{Pixels, TimeBase};
    use seizurecheck_core::presentation::IntervalOrigin;
    use seizurecheck_decode::{Presentation, PresentedVideo};

    // The fields of a picture last half its period: 256 ticks of 1/12800 s, or in MXF one tick
    // of 1/50 s. The luma limits are those of 8-bit and of 10-bit video, with room for the
    // lossy coding of the patch's edges.
    let (eight_bit, ten_bit) = ((40, 200), (160, 800));
    for (name, bottom_first, step, base, (dark, light), origin) in [
        (
            "mpeg2-field-patch-tff.mxf",
            false,
            1,
            50,
            eight_bit,
            IntervalOrigin::MxfEditRate,
        ),
        (
            "prores-field-patch-tff.mxf",
            false,
            1,
            50,
            ten_bit,
            IntervalOrigin::MxfEditRate,
        ),
        (
            "prores-field-patch-tff.mov",
            false,
            256,
            12_800,
            ten_bit,
            IntervalOrigin::Mp4SampleTable,
        ),
        (
            "prores-field-patch-bff.mov",
            true,
            256,
            12_800,
            ten_bit,
            IntervalOrigin::Mp4SampleTable,
        ),
        (
            "h264-field-patch-tff.mp4",
            false,
            256,
            12_800,
            eight_bit,
            IntervalOrigin::Mp4SampleTable,
        ),
    ] {
        assert_eq!(
            open(name, &once()).map(Result::unwrap).count(),
            25,
            "{name}"
        );
        let mut shown =
            PresentedVideo::open_with(fixture(name), &once(), Presentation::SpatialBobRepeat)
                .unwrap();
        for index in 0..50 {
            let frame = shown.next().expect("all fifty samples").unwrap();
            assert_eq!(frame.timestamp().pts, index * step, "{name} sample {index}");
            assert_eq!(frame.timestamp().time_base, TimeBase::new(1, base).unwrap());
            assert_eq!(frame.format().field_order, FieldOrder::Progressive);
            let sample_at = |offset: usize| match frame.pixels() {
                Pixels::PlanarYCbCr { y, .. } => y[offset],
                Pixels::PlanarYCbCr8 { y, .. } => u16::from(y[offset]),
                Pixels::PackedRgb(_) => panic!("expected planar presentation"),
            };
            // Column 5 is black in both fields; column 48 is white in every row of the field
            // whose stored rows are white, and black in the other.
            let bright = usize::try_from(index).unwrap() % 2 == usize::from(bottom_first);
            for row in [32, 33] {
                let outside = sample_at(row * 100 + 5);
                let patch = sample_at(row * 100 + 48);
                assert!(
                    outside <= dark,
                    "{name} sample {index} row {row}: {outside}"
                );
                assert!(
                    if bright {
                        patch >= light
                    } else {
                        patch <= dark
                    },
                    "{name} sample {index} row {row}: {patch}"
                );
            }
        }
        assert!(shown.next().is_none(), "{name}");
        let state = shown.state().unwrap();
        assert_eq!((state.samples, state.source_pictures), (50, 25), "{name}");
        assert_eq!(state.interval_origin, origin, "{name}");
    }
}

#[test]
fn field_picture_coded_mpeg2_takes_the_first_field_parity_as_the_order() {
    use super::fixture;
    use seizurecheck_core::presentation::IntervalOrigin;
    use seizurecheck_decode::{Presentation, PresentedVideo};

    // The order of a file coded as pairs of field pictures is the order of the first
    // coded field picture, and the timing, raster and chroma rows are checked
    // against the field model of ADR 0264.
    for (name, bottom_first, origin) in [
        (
            "mpeg2-field-pictures-bottom-first.ts",
            true,
            IntervalOrigin::Mpeg2Sequence,
        ),
        (
            "mpeg2-field-pictures-top-first.mxf",
            false,
            IntervalOrigin::MxfEditRate,
        ),
        (
            "mpeg2-field-pictures-top-first.mov",
            false,
            IntervalOrigin::Mp4SampleTable,
        ),
    ] {
        let mut raw = open(name, &once());
        let mut order = Vec::new();
        while let Some(picture) = raw.next_picture() {
            let picture = picture.unwrap();
            order.push(picture.flags.field_order());
        }
        assert_eq!(order.len(), 10, "{name}");
        assert!(
            order.iter().all(|order| *order
                == if bottom_first {
                    FieldOrder::BottomFieldFirst
                } else {
                    FieldOrder::TopFieldFirst
                }),
            "{name}: {order:?}"
        );
        let mut shown =
            PresentedVideo::open_with(fixture(name), &once(), Presentation::SpatialBobRepeat)
                .unwrap();
        // Ten source pictures, each two field samples.
        for _ in 0..20 {
            let frame = shown.next().expect("all the field samples").unwrap();
            assert_eq!(frame.format().field_order, FieldOrder::Progressive);
        }
        assert!(shown.next().is_none());
        let state = shown.state().unwrap();
        assert_eq!((state.samples, state.source_pictures), (20, 10), "{name}");
        assert_eq!(state.interval_origin, origin, "{name}");
    }
}

#[test]
fn the_chroma_rows_of_interlaced_h264_belong_to_the_fields_in_turn() {
    assert_field_colours(
        "h264-field-colours-tff.mp4",
        4,
        [[81, 90, 240], [41, 240, 110]],
    );
}

/// The red field is coded first. FFmpeg weaves it into the top rows of the first and the last file and into
/// the bottom rows of the other. The codec tag and Avid's comment decide that in AVI.
#[test]
fn the_field_of_motion_jpeg_that_is_coded_first_is_shown_first() {
    for (name, order) in [
        ("mjpeg-field-colours-tff.mov", FieldOrder::TopFieldFirst),
        ("mjpeg-field-colours-bff.avi", FieldOrder::BottomFieldFirst),
        (
            "mjpeg-field-colours-avid-tff.avi",
            FieldOrder::TopFieldFirst,
        ),
    ] {
        let first = open(name, &once()).next_picture().unwrap().unwrap();
        assert_eq!(first.flags.field_order(), order, "{name}");
        assert_field_colours(name, 4, [[76, 84, 255], [29, 255, 107]]);
    }
}

#[test]
fn motion_jpeg_with_pictures_the_decoder_does_not_show_whole_ends_the_decoding_at_the_first_frame()
{
    for (name, expected) in [
        (
            "mjpeg-second-picture-not-shown.avi",
            "more pictures in a packet than the decoder shows",
        ),
        (
            "mjpeg-b-one-field-in-a-packet.mov",
            "a packet that holds one field",
        ),
    ] {
        let reason = not_read(name);
        assert!(reason.contains(expected), "{name}: {reason}");
        assert_eq!(ending(name, &once()).0, 0, "{name}");
    }
}

#[test]
fn motion_jpeg_with_one_picture_a_frame_is_progressive() {
    for picture in open("mjpeg-420-full-range.avi", &once()) {
        let picture = picture.unwrap();
        assert_eq!(picture.format().field_order, FieldOrder::Progressive);
    }
}

/// The red field is stored first in all three files.
#[test]
fn the_field_of_uncompressed_avid_video_that_is_stored_first_is_shown_first() {
    for (name, order) in [
        ("avrn-field-colours-bff.avi", FieldOrder::BottomFieldFirst),
        ("avrn-field-colours-tff.avi", FieldOrder::TopFieldFirst),
        ("avui-field-colours-bff.mov", FieldOrder::BottomFieldFirst),
    ] {
        let first = open(name, &once()).next_picture().unwrap().unwrap();
        assert_eq!(first.flags.field_order(), order, "{name}");
        assert_field_colours(name, 4, [[81, 90, 240], [41, 240, 110]]);
    }
}

#[test]
fn uncompressed_avid_video_of_whole_pictures_is_progressive() {
    let first = open("avui-of-whole-pictures.mov", &once())
        .next_picture()
        .unwrap()
        .unwrap();
    assert_eq!(first.flags.field_order(), FieldOrder::Progressive);
}

#[test]
fn a_picture_that_says_it_holds_two_fields_is_interlaced() {
    for (name, order, unstated) in [
        ("aic-two-fields.mov", None, true),
        (
            "aic-two-fields-with-an-order.mov",
            Some(FieldOrder::TopFieldFirst),
            false,
        ),
        ("magicyuv-two-fields.avi", None, true),
        ("speedhq-two-fields.avi", None, true),
        (
            "canopus-hq-field-strobe-tff.avi",
            Some(FieldOrder::TopFieldFirst),
            false,
        ),
        (
            "canopus-hq-field-strobe-tff.mxf",
            Some(FieldOrder::TopFieldFirst),
            false,
        ),
        (
            "canopus-hq-field-strobe-bff.mov",
            Some(FieldOrder::BottomFieldFirst),
            false,
        ),
    ] {
        let mut video = open(name, &once());
        for picture in std::iter::from_fn(|| video.next_picture()) {
            let flags = picture.unwrap().flags;
            assert!(flags.interlaced, "{name}");
            assert!(
                order.is_none_or(|order| order == flags.field_order()),
                "{name}"
            );
        }
        assert_eq!(video.notes().field_order_unstated, unstated, "{name}");
        assert_eq!(video.notes().frames_with_other_field_order, 0, "{name}");
    }
}

#[test]
fn a_picture_that_says_it_is_whole_is_progressive() {
    for name in [
        "aic-of-whole-pictures.mov",
        "canopus-hq-of-whole-pictures.avi",
    ] {
        let mut video = open(name, &once());
        for picture in std::iter::from_fn(|| video.next_picture()) {
            let order = picture.unwrap().flags.field_order();
            assert_eq!(order, FieldOrder::Progressive, "{name}");
        }
        assert!(!video.notes().field_order_unstated, "{name}");
    }
}

/// Its rows are light and dark in turn only where FFmpeg takes the picture for one of two fields.
#[test]
fn ffmpeg_reads_two_fields_from_the_same_flag_of_a_magicyuv_picture() {
    use seizurecheck_core::frame::Pixels;

    let frame = open("magicyuv-two-fields.avi", &once())
        .next()
        .unwrap()
        .unwrap();
    let Pixels::PlanarYCbCr8 { y, .. } = frame.pixels() else {
        panic!("expected planes of 8 bits");
    };
    let rows: Vec<_> = y.chunks(16).map(<[u8]>::to_vec).collect();
    assert_eq!(rows, [[235; 16], [16; 16]].repeat(8));
}

/// The top rows of all files are light, and the bottom rows dark.
#[test]
fn the_fields_of_canopus_video_are_shown_in_the_order_its_pictures_state() {
    let (light, dark) = ([208, 128, 128], [48, 128, 128]);
    assert_field_colours("canopus-hq-field-strobe-tff.avi", 50, [light, dark]);
    assert_field_colours("canopus-hq-field-strobe-tff.mxf", 50, [light, dark]);
    assert_field_colours("canopus-hq-field-strobe-bff.mov", 50, [dark, light]);
}

#[test]
fn each_field_of_the_gamma_files_is_one_exact_grey() {
    for (file, dark) in [
        ("h264-field-gamma-4.mp4", 232),
        ("h264-field-gamma-5.mp4", 235),
    ] {
        assert_field_colours(file, 30, [[255, 128, 128], [dark, 128, 128]]);
    }
}

fn assert_field_colours(name: &str, count: usize, colours: [[u16; 3]; 2]) {
    let shown = field_colours(name, &once());
    let expected: Vec<_> = colours.into_iter().cycle().take(count).collect();
    assert_eq!(shown, expected, "{name}");
}

/// The Y', Cb and Cr of each field of a file whose fields have one colour each.
fn field_colours(name: &str, options: &Options) -> Vec<[u16; 3]> {
    use seizurecheck_core::frame::Pixels;
    use seizurecheck_decode::{Presentation, PresentedVideo};

    fn only<T: Copy + PartialEq + std::fmt::Debug>(samples: &[T], place: &str) -> T {
        let first = samples[0];
        let other = samples.iter().find(|&&sample| sample != first);
        assert_eq!(other, None, "{place} holds {first:?} too");
        first
    }

    PresentedVideo::open_with(
        super::fixture(name),
        options,
        Presentation::SpatialBobRepeat,
    )
    .unwrap()
    .enumerate()
    .map(|(index, frame)| {
        let place = |plane| format!("{name}, field {index}, plane {plane}");
        match frame.unwrap().pixels() {
            Pixels::PlanarYCbCr { y, cb, cr, .. } => [(y, "Y'"), (cb, "Cb"), (cr, "Cr")]
                .map(|(samples, plane)| only(samples, &place(plane))),
            Pixels::PlanarYCbCr8 { y, cb, cr, .. } => [(y, "Y'"), (cb, "Cb"), (cr, "Cr")]
                .map(|(samples, plane)| only(samples, &place(plane)).into()),
            Pixels::PackedRgb(_) => panic!("expected planar presentation"),
        }
    })
    .collect()
}

/// Each field of these pictures has one colour, so a frame that mixed the lines of two would show it.
/// The colours in the other description follow from the light of BT.1886, which gives 102.65, 107.84 and 152.33
/// for the first field and 53.51, 154.69 and 100.64 for the second. The conversion rounds red, green and blue
/// to whole steps before it makes Y'CbCr of them, so a value can be up to one step away.
#[test]
fn the_fields_of_a_picture_of_another_size_are_enlarged_each_on_its_own() {
    use seizurecheck_decode::{PictureSize, Presentation, PresentedVideo};

    const STORED: [[u16; 3]; 2] = [[100, 110, 150], [60, 150, 110]];
    let large = PictureSize {
        width: 96,
        height: 96,
    };
    for (name, last) in [
        ("h264-interlaced-field-colours-grow.ts", STORED),
        ("h264-interlaced-field-colours-shrink.ts", STORED),
        (
            "h264-interlaced-field-colours-grow-to-bt709.ts",
            [[102, 108, 153], [53, 155, 101]],
        ),
    ] {
        let options = Options {
            picture_size: Some(large),
            ..once()
        };
        let expected = [STORED, STORED, last, last].concat();
        assert_eq!(field_colours(name, &options), expected, "{name}");

        let mut shown = PresentedVideo::open_with(
            super::fixture(name),
            &options,
            Presentation::SpatialBobRepeat,
        )
        .unwrap();
        for frame in shown.by_ref() {
            let format = *frame.unwrap().format();
            assert_eq!((format.width, format.height), (96, 96), "{name}");
            assert_eq!(format.field_order, FieldOrder::Progressive, "{name}");
        }
        let state = shown.state().unwrap();
        assert_eq!((state.samples, state.source_pictures), (8, 4), "{name}");
        assert_eq!(state.source_format, shown.info().format, "{name}");
    }
}

/// A picture lasts 3,003 ticks of 1/90,000 s, so its fields are timed in ticks of half that length.
#[test]
fn the_time_of_a_change_of_the_colours_is_the_one_of_the_first_field_after_it() {
    use seizurecheck_decode::{Presentation, PresentedVideo};

    let name = "h264-interlaced-colours-change-at-29.97.ts";
    let mut shown = PresentedVideo::open_with(
        super::fixture(name),
        &once(),
        Presentation::SpatialBobRepeat,
    )
    .unwrap();
    let times: Vec<_> = shown
        .by_ref()
        .map(|frame| frame.unwrap().timestamp())
        .collect();
    let changes: Vec<_> = shown.colour_parts().iter().map(|part| part.first).collect();
    assert_eq!(changes, [times[0], times[4]]);
    assert_eq!(changes[1].pts - changes[0].pts, 12_012);
    assert_eq!(changes[1].time_base.denominator(), 180_000);
}

/// The file has no picture for one period before the pictures get larger, and there the fields end.
#[test]
fn the_notes_have_the_times_of_the_fields() {
    use seizurecheck_core::presentation::PresentationError;
    use seizurecheck_decode::{PictureSize, Presentation, PresentationDecodeError, PresentedVideo};

    let name = "h264-interlaced-gap-before-larger-pictures-at-29.97.ts";
    let options = Options {
        picture_size: Some(PictureSize {
            width: 96,
            height: 96,
        }),
        ..once()
    };
    let mut shown = PresentedVideo::open_with(
        super::fixture(name),
        &options,
        Presentation::SpatialBobRepeat,
    )
    .unwrap();
    let times: Vec<_> = shown
        .by_ref()
        .take(12)
        .map(|frame| frame.unwrap().timestamp())
        .collect();
    let end = shown.next();
    assert!(
        matches!(
            end,
            Some(Err(PresentationDecodeError::Prepare(
                PresentationError::InexactTiming
            )))
        ),
        "{end:?}"
    );
    let notes = shown.notes();
    let enlarged = notes.enlarged_frames.expect("smaller pictures");
    assert_eq!((enlarged.first, enlarged.last), (times[0], times[10]));
    let empty = notes.empty_frame_slots.expect("a gap");
    assert_eq!((empty.count, empty.first), (1, shown.end().unwrap()));
    assert_eq!(empty.first.time_base.denominator(), 180_000);
}

/// MPEG-2 states of each picture whether it is progressive, so its times are proven too.
#[test]
fn the_fields_end_at_a_progressive_picture() {
    use seizurecheck_decode::{Presentation, PresentationDecodeError, PresentedVideo};

    let mut shown = PresentedVideo::open_with(
        super::fixture("mpeg2-interlaced-before-progressive-pictures.ts"),
        &once(),
        Presentation::SpatialBobRepeat,
    )
    .unwrap();
    assert_eq!(shown.by_ref().take(6).flatten().count(), 6);
    assert!(matches!(
        shown.next(),
        Some(Err(PresentationDecodeError::TurnsProgressive))
    ));
}

#[test]
fn the_fields_end_where_the_other_field_comes_first() {
    use seizurecheck_core::presentation::PresentationError;
    use seizurecheck_decode::{Presentation, PresentationDecodeError, PresentedVideo};

    let name = "h264-interlaced-field-order-changes.ts";
    let mut shown = PresentedVideo::open_with(
        super::fixture(name),
        &once(),
        Presentation::SpatialBobRepeat,
    )
    .unwrap();
    assert_eq!(shown.by_ref().take(4).flatten().count(), 4);
    assert!(matches!(
        shown.next(),
        Some(Err(PresentationDecodeError::Prepare(
            PresentationError::ChangedSource
        )))
    ));
}

#[test]
fn the_field_model_names_the_condition_a_container_file_does_not_show() {
    use super::fixture;
    use seizurecheck_decode::{Presentation, PresentationDecodeError, PresentedVideo};

    for (name, frames, condition, found) in [
        (
            "mpeg4-field-patch-tff.mov",
            25,
            FieldCondition::ReadFormat,
            "ProRes, DNxHD and Canopus HQ, HQA and HQX video in MXF, MP4 and MOV files",
        ),
        (
            "prores-field-patch-two-durations.mov",
            25,
            FieldCondition::ExactTiming,
            "gives some pictures 512 ticks and others 1024",
        ),
        (
            "h264-field-patch-fragmented.mp4",
            25,
            FieldCondition::ExactTiming,
            "as in a fragmented file",
        ),
        (
            "mpeg2-field-patch-edit-rate-30.mxf",
            25,
            FieldCondition::ExactTiming,
            "the MPEG-2 sequence header states another frame rate than the container",
        ),
    ] {
        assert_eq!(
            open(name, &once()).map(Result::unwrap).count(),
            frames,
            "{name}"
        );
        let mut shown =
            PresentedVideo::open_with(fixture(name), &once(), Presentation::SpatialBobRepeat)
                .unwrap();
        let Some(Err(PresentationDecodeError::UnprovedSource(why))) = shown.next() else {
            panic!("{name}: the model must refuse the first picture");
        };
        assert_eq!(why.condition, condition, "{name}");
        assert!(why.found.contains(found), "{name}: {why}");
        assert!(shown.next().is_none(), "{name}");
    }
}

#[test]
fn field_presentation_does_not_renumber_an_already_consumed_source() {
    use seizurecheck_decode::{Presentation, PresentationDecodeError, PresentedVideo};
    let mut video = open("ffv1-field-patch-tff.avi", &once());
    assert!(video.next().unwrap().is_ok());
    let mut shown = PresentedVideo::new(video, Presentation::SpatialBobRepeat);
    assert!(matches!(
        shown.next(),
        Some(Err(PresentationDecodeError::AlreadyReadSource {
            picture: 1
        }))
    ));
    assert!(shown.next().is_none());

    let mut video = open("ffv1-field-patch-tff.avi", &once());
    assert!(video.next().unwrap().is_ok());
    let remaining: Vec<_> = PresentedVideo::new(video, Presentation::StoredPictures)
        .map(Result::unwrap)
        .collect();
    assert_eq!(remaining.len(), 24);
    assert_eq!(remaining[0].timestamp().pts, 1);
}
