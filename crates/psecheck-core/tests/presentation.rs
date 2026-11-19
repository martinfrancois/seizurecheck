//! A declared field presentation, independently checked before flash measurement.

use psecheck_core::analysis::{Analyzer, Verdict};
use psecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use psecheck_core::frame::{BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp};
use psecheck_core::presentation::{
    ChromaFieldLayout, IntervalOrigin, PictureInterval, PictureMetadata, PresentationError,
    SourceField, SourcePicture, SpatialBobRepeat,
};
use psecheck_core::rule_set::{FlashKind, ITU_R_BT1702_3};
use psecheck_core::viewing_condition::ViewingCondition;

const WIDTH: usize = 100;
const HEIGHT: usize = 64;

fn format(order: FieldOrder) -> FrameFormat {
    FrameFormat {
        width: 100,
        height: 64,
        bit_depth: BitDepth::new(8).unwrap(),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer: Transfer::Srgb,
            matrix: Matrix::Identity,
            range: Range::Full,
        },
        field_order: order,
    }
}

fn source(order: FieldOrder) -> Vec<Frame> {
    let mut samples = Vec::with_capacity(WIDTH * HEIGHT * 3);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            samples.extend(
                [if (30..70).contains(&x) && y % 2 == 0 {
                    255
                } else {
                    0
                }; 3],
            );
        }
    }
    (0..25)
        .map(|pts| {
            Frame::new(
                format(order),
                Timestamp {
                    pts,
                    time_base: TimeBase::new(1, 25).unwrap(),
                },
                Pixels::PackedRgb(samples.clone()),
            )
            .unwrap()
        })
        .collect()
}

fn analyze(frames: &[Frame]) -> psecheck_core::analysis::RuleSetResult {
    // Isolate the temporal gap from the woven picture's separate spatial-pattern verdict.
    let mut rule = ITU_R_BT1702_3;
    rule.pattern = None;
    let mut analyzer = Analyzer::new(&[rule], ViewingCondition::Default, *frames[0].format())
        .unwrap()
        .with_threads(std::num::NonZeroUsize::new(1).unwrap())
        .unwrap();
    for frame in frames {
        analyzer.push(frame).unwrap();
    }
    analyzer.finish().unwrap().results.remove(0)
}

fn prepared(frames: &[Frame]) -> Vec<Frame> {
    let mut presentation = SpatialBobRepeat::default();
    frames
        .iter()
        .flat_map(|frame| {
            presentation
                .prepare(&SourcePicture {
                    frame: frame.clone(),
                    metadata: PictureMetadata {
                        field_order: frame.format().field_order,
                        repeated_fields: 0,
                        interval: Some(PictureInterval {
                            ticks: 1,
                            origin: IntervalOrigin::CallerDeclared,
                        }),
                        exact_timestamp: true,
                        known_row_parity: true,
                        chroma_field_layout: ChromaFieldLayout::Unknown,
                    },
                })
                .unwrap()
        })
        .map(|sample| sample.frame().clone())
        .collect()
}

#[test]
fn explicit_repeat_bob_measures_both_declared_fields() {
    for order in [FieldOrder::TopFieldFirst, FieldOrder::BottomFieldFirst] {
        let raw = source(order);
        assert_eq!(analyze(&raw).verdict, Verdict::Pass);
        let shown = prepared(&raw);
        assert_eq!(shown.len(), 50);
        for (index, frame) in shown.iter().enumerate() {
            assert_eq!(frame.format().field_order, FieldOrder::Progressive);
            assert_eq!(
                frame.timestamp(),
                Timestamp {
                    pts: i64::try_from(index).unwrap(),
                    time_base: TimeBase::new(1, 50).unwrap(),
                }
            );
            let bright = index % 2 == usize::from(order == FieldOrder::BottomFieldFirst);
            let Pixels::PackedRgb(samples) = frame.pixels() else {
                panic!("RGB oracle");
            };
            for (pixel, channels) in samples.as_chunks::<3>().0.iter().enumerate() {
                let value = if bright && (30..70).contains(&(pixel % WIDTH)) {
                    255
                } else {
                    0
                };
                assert_eq!(channels, &[value; 3]);
            }
        }
        let result = analyze(&shown);
        assert_eq!(result.verdict, Verdict::Fail);
        assert!(
            result
                .failures
                .iter()
                .any(|failure| failure.kind == FlashKind::Luminance && failure.area_pixels == 2560)
        );
    }
}

#[test]
fn actual_progressive_flags_override_stream_level_field_order() {
    let frame = source(FieldOrder::TopFieldFirst).remove(0);
    let shown = SpatialBobRepeat::default()
        .prepare(&SourcePicture {
            frame: frame.clone(),
            metadata: PictureMetadata {
                field_order: FieldOrder::Progressive,
                repeated_fields: 0,
                interval: Some(PictureInterval {
                    ticks: 1,
                    origin: IntervalOrigin::CallerDeclared,
                }),
                exact_timestamp: true,
                known_row_parity: true,
                chroma_field_layout: ChromaFieldLayout::Unknown,
            },
        })
        .unwrap();
    assert_eq!(shown.len(), 1);
    assert_eq!(
        shown[0].frame().format().field_order,
        FieldOrder::Progressive
    );
    assert_eq!(shown[0].frame().pixels(), frame.pixels());
    assert_eq!(shown[0].frame().timestamp(), frame.timestamp());
    assert_eq!(shown[0].origin().picture, 0);
    assert_eq!(shown[0].origin().sample, 0);
    assert_eq!(
        shown[0].origin().field,
        psecheck_core::presentation::SourceField::WholePicture
    );
}

#[test]
fn hdr_is_outside_the_declared_sdr_presentation_domain() {
    for transfer in [Transfer::Pq, Transfer::Hlg] {
        let raw = source(FieldOrder::TopFieldFirst).remove(0);
        let mut format = *raw.format();
        format.colour.transfer = transfer;
        let frame = Frame::new(format, raw.timestamp(), raw.pixels().clone()).unwrap();
        assert!(
            SpatialBobRepeat::default()
                .prepare(&SourcePicture {
                    frame,
                    metadata: PictureMetadata {
                        field_order: FieldOrder::TopFieldFirst,
                        repeated_fields: 0,
                        interval: Some(PictureInterval {
                            ticks: 1,
                            origin: IntervalOrigin::CallerDeclared
                        }),
                        exact_timestamp: true,
                        known_row_parity: true,
                        chroma_field_layout: ChromaFieldLayout::Unknown,
                    },
                })
                .is_err()
        );
    }
}

#[test]
fn row_ramp_keeps_field_values_at_boundaries_and_negative_times() {
    let mut format = format(FieldOrder::TopFieldFirst);
    format.width = 1;
    format.height = 8;
    let frame = Frame::new(
        format,
        Timestamp {
            pts: -1,
            time_base: TimeBase::new(1, 25).unwrap(),
        },
        Pixels::PackedRgb(
            [0, 10, 20, 30, 40, 50, 60, 70]
                .into_iter()
                .flat_map(|v| [v; 3])
                .collect(),
        ),
    )
    .unwrap();
    let shown = SpatialBobRepeat::default()
        .prepare(&SourcePicture {
            frame,
            metadata: metadata(FieldOrder::TopFieldFirst, 3),
        })
        .unwrap();
    for (index, (rows, pts, field)) in [
        ([0, 0, 20, 20, 40, 40, 60, 60], -2, SourceField::Top),
        ([10, 10, 10, 30, 30, 50, 50, 70], 1, SourceField::Bottom),
    ]
    .into_iter()
    .enumerate()
    {
        let Pixels::PackedRgb(samples) = shown[index].frame().pixels() else {
            panic!("RGB oracle");
        };
        assert_eq!(
            samples,
            &rows.into_iter().flat_map(|v| [v; 3]).collect::<Vec<_>>()
        );
        assert_eq!(
            shown[index].frame().timestamp(),
            Timestamp {
                pts,
                time_base: TimeBase::new(1, 50).unwrap()
            }
        );
        assert_eq!(shown[index].interval().ticks, 3);
        assert_eq!(shown[index].origin().field, field);
        assert_eq!(shown[index].origin().picture, 0);
    }
}

fn metadata(field_order: FieldOrder, ticks: i64) -> PictureMetadata {
    PictureMetadata {
        field_order,
        repeated_fields: 0,
        interval: Some(PictureInterval {
            ticks,
            origin: IntervalOrigin::CallerDeclared,
        }),
        exact_timestamp: true,
        known_row_parity: true,
        chroma_field_layout: ChromaFieldLayout::Unknown,
    }
}

#[test]
fn unsupported_metadata_does_not_advance_source_identity() {
    let frame = source(FieldOrder::TopFieldFirst).remove(0);
    let admitted = metadata(FieldOrder::TopFieldFirst, 1);
    let cases = [
        (
            PictureMetadata {
                interval: None,
                ..admitted
            },
            PresentationError::UnknownDuration,
        ),
        (
            PictureMetadata {
                repeated_fields: 1,
                ..admitted
            },
            PresentationError::RepeatedFields,
        ),
        (
            PictureMetadata {
                exact_timestamp: false,
                ..admitted
            },
            PresentationError::InexactTiming,
        ),
        (
            PictureMetadata {
                known_row_parity: false,
                ..admitted
            },
            PresentationError::UnknownRowParity,
        ),
        (
            metadata(FieldOrder::TopFieldFirst, 0),
            PresentationError::InexactTiming,
        ),
        (
            metadata(FieldOrder::TopFieldFirst, -1),
            PresentationError::InexactTiming,
        ),
    ];
    for (metadata, error) in cases {
        let mut presentation = SpatialBobRepeat::default();
        assert_eq!(
            presentation.prepare(&SourcePicture {
                frame: frame.clone(),
                metadata
            }),
            Err(error)
        );
        let shown = presentation
            .prepare(&SourcePicture {
                frame: frame.clone(),
                metadata: admitted,
            })
            .unwrap();
        assert_eq!(shown[0].origin().picture, 0);
        assert_eq!(shown[0].origin().sample, 0);
    }
}

#[test]
fn progressive_control_is_unchanged() {
    let raw = source(FieldOrder::Progressive);
    let shown = prepared(&raw);
    assert_eq!(shown, raw);
    assert_eq!(analyze(&shown).verdict, Verdict::Pass);
}

#[test]
fn full_resolution_chroma_uses_only_the_selected_field() {
    use psecheck_core::frame::ChromaSubsampling;
    let mut format = format(FieldOrder::TopFieldFirst);
    format.width = 1;
    format.height = 4;
    format.colour.matrix = Matrix::Bt601;
    let frame = Frame::new(
        format,
        Timestamp {
            pts: 0,
            time_base: TimeBase::new(1, 25).unwrap(),
        },
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y: vec![16, 235, 80, 170],
            cb: vec![10, 200, 30, 220],
            cr: vec![240, 40, 210, 60],
        },
    )
    .unwrap();
    let shown = SpatialBobRepeat::default()
        .prepare(&SourcePicture {
            frame,
            metadata: metadata(FieldOrder::TopFieldFirst, 1),
        })
        .unwrap();
    assert_eq!(
        shown[0].frame().pixels(),
        &Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y: vec![16, 16, 80, 80],
            cb: vec![10, 10, 30, 30],
            cr: vec![240, 240, 210, 210],
        }
    );
    assert_eq!(
        shown[1].frame().pixels(),
        &Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y: vec![235, 235, 235, 170],
            cb: vec![200, 200, 200, 220],
            cr: vec![40, 40, 40, 60],
        }
    );
}

#[test]
fn exact_halves_keep_times_that_fit_without_doubling() {
    let raw = source(FieldOrder::TopFieldFirst).remove(0);
    for (pts, base, duration, output_base, expected) in [
        (
            i64::MAX - 2,
            (1, 25),
            2,
            (1, 25),
            [i64::MAX - 2, i64::MAX - 1],
        ),
        (i64::MIN, (1, 25), 2, (1, 25), [i64::MIN, i64::MIN + 1]),
        (0, (2, u32::MAX), 1, (1, u32::MAX), [0, 1]),
    ] {
        let frame = Frame::new(
            *raw.format(),
            Timestamp {
                pts,
                time_base: TimeBase::new(base.0, base.1).unwrap(),
            },
            raw.pixels().clone(),
        )
        .unwrap();
        let shown = SpatialBobRepeat::default()
            .prepare(&SourcePicture {
                frame,
                metadata: metadata(FieldOrder::TopFieldFirst, duration),
            })
            .unwrap();
        for (sample, pts) in shown.iter().zip(expected) {
            assert_eq!(
                sample.frame().timestamp(),
                Timestamp {
                    pts,
                    time_base: TimeBase::new(output_base.0, output_base.1).unwrap(),
                }
            );
            assert_eq!(sample.interval().ticks, 1);
        }
    }
}

#[test]
fn mpeg2_420_reconstruction_keeps_chroma_in_its_own_field() {
    use psecheck_core::frame::ChromaSubsampling;
    let mut format = format(FieldOrder::TopFieldFirst);
    format.width = 2;
    format.height = 8;
    format.colour.matrix = Matrix::Bt601;
    let rows = |values: [u16; 8]| values.into_iter().flat_map(|value| [value; 2]).collect();
    let frame = Frame::new(
        format,
        Timestamp {
            pts: 0,
            time_base: TimeBase::new(1, 25).unwrap(),
        },
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs420,
            y: rows([16, 235, 80, 170, 40, 210, 100, 150]),
            cb: vec![10, 200, 30, 220],
            cr: vec![240, 40, 210, 60],
        },
    )
    .unwrap();
    let picture = SourcePicture {
        frame,
        metadata: PictureMetadata {
            chroma_field_layout: ChromaFieldLayout::Mpeg2Interlaced420,
            ..metadata(FieldOrder::TopFieldFirst, 1)
        },
    };
    let shown = SpatialBobRepeat::default().prepare(&picture).unwrap();
    assert_eq!(
        shown[0].frame().pixels(),
        &Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y: rows([16, 16, 80, 80, 40, 40, 100, 100]),
            cb: rows([10, 10, 10, 10, 30, 30, 30, 30]),
            cr: rows([240, 240, 240, 240, 210, 210, 210, 210]),
        }
    );
    assert_eq!(
        shown[1].frame().pixels(),
        &Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y: rows([235, 235, 235, 170, 170, 210, 210, 150]),
            cb: rows([200, 200, 200, 200, 200, 220, 220, 220]),
            cr: rows([40, 40, 40, 40, 40, 60, 60, 60]),
        }
    );
    let unknown = SourcePicture {
        metadata: metadata(FieldOrder::TopFieldFirst, 1),
        ..picture
    };
    assert!(SpatialBobRepeat::default().prepare(&unknown).is_err());
}

#[test]
fn row_aligned_422_chroma_keeps_field_identity_at_odd_width() {
    use psecheck_core::frame::ChromaSubsampling;
    let mut format = format(FieldOrder::BottomFieldFirst);
    format.width = 3;
    format.height = 4;
    format.colour.matrix = Matrix::Bt601;
    let frame = Frame::new(
        format,
        Timestamp {
            pts: 0,
            time_base: TimeBase::new(1, 25).unwrap(),
        },
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs422,
            y: vec![16, 17, 18, 200, 201, 202, 80, 81, 82, 150, 151, 152],
            cb: vec![10, 11, 200, 201, 30, 31, 220, 221],
            cr: vec![240, 241, 40, 41, 210, 211, 60, 61],
        },
    )
    .unwrap();
    let shown = SpatialBobRepeat::default()
        .prepare(&SourcePicture {
            frame,
            metadata: metadata(FieldOrder::BottomFieldFirst, 1),
        })
        .unwrap();
    assert_eq!(shown[0].origin().field, SourceField::Bottom);
    assert_eq!(
        shown[0].frame().pixels(),
        &Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs422,
            y: vec![200, 201, 202, 200, 201, 202, 200, 201, 202, 150, 151, 152],
            cb: vec![200, 201, 200, 201, 200, 201, 220, 221],
            cr: vec![40, 41, 40, 41, 40, 41, 60, 61],
        }
    );
    assert_eq!(shown[1].origin().field, SourceField::Top);
    assert_eq!(
        shown[1].frame().pixels(),
        &Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs422,
            y: vec![16, 17, 18, 16, 17, 18, 80, 81, 82, 80, 81, 82],
            cb: vec![10, 11, 10, 11, 30, 31, 30, 31],
            cr: vec![240, 241, 240, 241, 210, 211, 210, 211],
        }
    );
}
