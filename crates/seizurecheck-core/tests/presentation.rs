//! A declared field presentation, independently checked before flash measurement.

use std::sync::Arc;

use seizurecheck_core::analysis::{Analyzer, Verdict};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, FieldOrder, Frame, FrameFormat, Pixels, StripeLines, TimeBase, Timestamp,
};
use seizurecheck_core::presentation::{
    ChromaFieldLayout, IntervalOrigin, PictureInterval, PictureMetadata, PresentationError,
    SourceField, SourcePicture, SpatialBobRepeat,
};
use seizurecheck_core::rule_set::{FlashKind, ITU_R_BT1702_3};
use seizurecheck_core::viewing_condition::ViewingCondition;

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
    pictures(order, |x, y| {
        if (30..70).contains(&x) && y % 2 == 0 {
            255
        } else {
            0
        }
    })
}

fn pictures(order: FieldOrder, pixel: impl Fn(usize, usize) -> u16) -> Vec<Frame> {
    let mut samples = Vec::with_capacity(WIDTH * HEIGHT * 3);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            samples.extend([pixel(x, y); 3]);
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

fn analyze(frames: &[Frame]) -> seizurecheck_core::analysis::RuleSetResult {
    // Isolate the temporal gap from the woven picture's separate spatial-pattern verdict.
    let mut rule = ITU_R_BT1702_3;
    rule.pattern = None;
    let mut analyzer = Analyzer::with_options(
        &[rule],
        ViewingCondition::Default,
        *frames[0].format(),
        seizurecheck_core::analysis::AnalyzerOptions {
            threads: std::num::NonZeroUsize::new(1).unwrap(),
            ..Default::default()
        },
    )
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
fn repeat_bob_and_research_linear_match_the_declared_field_oracle() {
    for order in [FieldOrder::TopFieldFirst, FieldOrder::BottomFieldFirst] {
        let raw = source(order);
        assert_eq!(analyze(&raw).verdict, Verdict::Pass);
        for shown in [prepared(&raw), linear_research(&raw)] {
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
            let failure = result
                .failures
                .iter()
                .find(|failure| failure.kind == FlashKind::Luminance && failure.area_pixels == 2560)
                .expect("the declared field flash covers 2560 pixels");
            assert_eq!((failure.start.frame, failure.end.frame), (7, 49));
            for (actual, pts) in [(failure.start.timestamp, 7), (failure.end.timestamp, 49)] {
                assert_eq!(
                    actual,
                    Timestamp {
                        pts,
                        time_base: TimeBase::new(1, 50).unwrap(),
                    }
                );
            }
        }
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
        seizurecheck_core::presentation::SourceField::WholePicture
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
fn a_field_of_a_stretched_picture_is_not_built() {
    let frame = source(FieldOrder::TopFieldFirst)
        .remove(0)
        .with_stripe_lines(Arc::new(StripeLines::new(
            (0..WIDTH).collect(),
            (0..HEIGHT).collect(),
        )))
        .unwrap();
    assert_eq!(
        SpatialBobRepeat::default().prepare(&SourcePicture {
            frame,
            metadata: metadata(FieldOrder::TopFieldFirst, 1),
        }),
        Err(PresentationError::UnsupportedPixels)
    );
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
    assert_eq!(linear_research(&raw), raw);
    assert_eq!(analyze(&shown).verdict, Verdict::Pass);
}

#[test]
fn full_resolution_chroma_uses_only_the_selected_field() {
    use seizurecheck_core::frame::ChromaSubsampling;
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
    use seizurecheck_core::frame::ChromaSubsampling;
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
            chroma_field_layout: ChromaFieldLayout::AlternateFieldRows420,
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
    use seizurecheck_core::frame::ChromaSubsampling;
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

#[test]
fn original_luminance_controls_pass_for_both_field_orders() {
    for order in [FieldOrder::TopFieldFirst, FieldOrder::BottomFieldFirst] {
        let controls = [
            (
                "equal fields, 40% patch",
                pictures(order, |x, _| if (30..70).contains(&x) { 255 } else { 0 }),
            ),
            (
                "20% alternating patch",
                pictures(order, |x, y| {
                    if (30..50).contains(&x) && y % 2 == 0 {
                        255
                    } else {
                        0
                    }
                }),
            ),
            (
                "vertical ramp",
                pictures(order, |_, y| u16::try_from(4 * y).unwrap()),
            ),
            (
                "horizontal step",
                pictures(order, |_, y| if y < 32 { 0 } else { 255 }),
            ),
            (
                "slanted edge",
                pictures(order, |x, y| if x > y { 255 } else { 0 }),
            ),
        ];
        for (name, raw) in controls {
            assert_eq!(
                analyze(&raw).verdict,
                Verdict::Pass,
                "{name}: {order:?} stored"
            );
            for shown in [prepared(&raw), linear_research(&raw)] {
                assert_eq!(shown.len(), 50, "{name}: {order:?}");
                for (index, frame) in shown.iter().enumerate() {
                    assert_eq!(
                        frame.timestamp(),
                        Timestamp {
                            pts: i64::try_from(index).unwrap(),
                            time_base: TimeBase::new(1, 50).unwrap(),
                        }
                    );
                }
                assert_eq!(
                    analyze(&shown).verdict,
                    Verdict::Pass,
                    "{name}: {order:?} shown"
                );
                assert_eq!(prepared(&shown), shown, "{name}: {order:?} second pass");
                assert_eq!(
                    linear_research(&shown),
                    shown,
                    "{name}: {order:?} linear second pass"
                );
            }
        }
    }
}

#[test]
fn original_ramp_has_literal_repeat_rows_for_both_orders() {
    let top = [
        0, 0, 8, 8, 16, 16, 24, 24, 32, 32, 40, 40, 48, 48, 56, 56, 64, 64, 72, 72, 80, 80, 88, 88,
        96, 96, 104, 104, 112, 112, 120, 120, 128, 128, 136, 136, 144, 144, 152, 152, 160, 160,
        168, 168, 176, 176, 184, 184, 192, 192, 200, 200, 208, 208, 216, 216, 224, 224, 232, 232,
        240, 240, 248, 248,
    ];
    let bottom = [
        4, 4, 4, 12, 12, 20, 20, 28, 28, 36, 36, 44, 44, 52, 52, 60, 60, 68, 68, 76, 76, 84, 84,
        92, 92, 100, 100, 108, 108, 116, 116, 124, 124, 132, 132, 140, 140, 148, 148, 156, 156,
        164, 164, 172, 172, 180, 180, 188, 188, 196, 196, 204, 204, 212, 212, 220, 220, 228, 228,
        236, 236, 244, 244, 252,
    ];
    for (order, rows) in [
        (FieldOrder::TopFieldFirst, [top, bottom]),
        (FieldOrder::BottomFieldFirst, [bottom, top]),
    ] {
        let shown = prepared(&pictures(order, |_, y| u16::try_from(4 * y).unwrap()));
        for (index, frame) in shown.iter().enumerate() {
            let Pixels::PackedRgb(samples) = frame.pixels() else {
                panic!("RGB control");
            };
            for (row, expected) in samples
                .as_chunks::<{ WIDTH * 3 }>()
                .0
                .iter()
                .zip(rows[index % 2])
            {
                assert_eq!(row, &[expected; WIDTH * 3]);
            }
        }
        assert_eq!(prepared(&shown), shown);
    }
}

#[test]
fn repeated_presentation_does_not_expand_the_field_flash_again() {
    for order in [FieldOrder::TopFieldFirst, FieldOrder::BottomFieldFirst] {
        for shown in [prepared(&source(order)), linear_research(&source(order))] {
            assert_eq!(shown.len(), 50);
            assert_eq!(prepared(&shown), shown);
            assert_eq!(linear_research(&shown), shown);
            assert_eq!(analyze(&shown).verdict, Verdict::Fail);
        }
    }
}

#[test]
#[ignore = "run the pinned BWDIF probe from docs/research/interlaced-presentation/README.md first"]
fn pinned_bwdif_retains_the_interior_comb_and_misses_the_field_flash() {
    let directory = std::path::PathBuf::from(
        std::env::var_os("SEIZURECHECK_BWDIF_OUTPUT")
            .expect("set SEIZURECHECK_BWDIF_OUTPUT to the probe output directory"),
    );
    for order in ["tff", "bff"] {
        let bytes = std::fs::read(directory.join(format!("bwdif-{order}.raw"))).unwrap();
        let metadata =
            std::fs::read_to_string(directory.join(format!("bwdif-{order}.log"))).unwrap();
        let lines: Vec<_> = metadata.lines().collect();
        assert_eq!(bytes.len(), 320_000);
        assert_eq!(lines.len(), 50);
        let frames: Vec<_> = bytes
            .as_chunks::<{ WIDTH * HEIGHT }>()
            .0
            .iter()
            .enumerate()
            .map(|(index, data)| {
                assert_eq!(
                    lines[index],
                    format!("frame={index} pts={index} tb=1/50 interlaced=0")
                );
                if (1..49).contains(&index) {
                    for (pixel, &value) in data.iter().enumerate() {
                        let expected = if (30..70).contains(&(pixel % WIDTH))
                            && (pixel / WIDTH).is_multiple_of(2)
                        {
                            255
                        } else {
                            0
                        };
                        assert_eq!(
                            value, expected,
                            "{order} interior frame {index}, pixel {pixel}"
                        );
                    }
                }
                Frame::new(
                    format(FieldOrder::Progressive),
                    Timestamp {
                        pts: i64::try_from(index).unwrap(),
                        time_base: TimeBase::new(1, 50).unwrap(),
                    },
                    Pixels::PackedRgb(
                        data.iter()
                            .flat_map(|&value| [u16::from(value); 3])
                            .collect(),
                    ),
                )
                .unwrap()
            })
            .collect();
        assert_eq!(
            analyze(&frames).verdict,
            Verdict::Pass,
            "{order}: doubled BWDIF output still misses the field flash"
        );
    }
}

// Test-local comparison only; it is not an available presentation model.
fn linear_research(frames: &[Frame]) -> Vec<Frame> {
    let mut output = Vec::new();
    for frame in frames {
        if frame.format().field_order == FieldOrder::Progressive {
            output.push(frame.clone());
            continue;
        }
        assert_eq!((frame.format().width, frame.format().height), (100, 64));
        assert_eq!(frame.timestamp().time_base, TimeBase::new(1, 25).unwrap());
        let Pixels::PackedRgb(input) = frame.pixels() else {
            panic!("RGB research comparison");
        };
        let first = usize::from(frame.format().field_order == FieldOrder::BottomFieldFirst);
        for field in 0..2 {
            let parity = first ^ field;
            let mut pixels = vec![0; WIDTH * HEIGHT * 3];
            for y in 0..HEIGHT {
                let above = if y == 0 { 1 } else { y - 1 };
                let below = if y + 1 == HEIGHT { y - 1 } else { y + 1 };
                for x in 0..WIDTH * 3 {
                    pixels[y * WIDTH * 3 + x] = if y % 2 == parity {
                        input[y * WIDTH * 3 + x]
                    } else {
                        u16::midpoint(input[above * WIDTH * 3 + x], input[below * WIDTH * 3 + x])
                    };
                }
            }
            output.push(
                Frame::new(
                    format(FieldOrder::Progressive),
                    Timestamp {
                        pts: frame.timestamp().pts * 2 + i64::try_from(field).unwrap(),
                        time_base: TimeBase::new(1, 50).unwrap(),
                    },
                    Pixels::PackedRgb(pixels),
                )
                .unwrap(),
            );
        }
    }
    output
}

#[test]
fn original_linear_ramp_has_literal_rows_and_boundary_extension() {
    let top = [
        0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60, 64, 68, 72, 76, 80, 84, 88,
        92, 96, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140, 144, 148, 152, 156, 160,
        164, 168, 172, 176, 180, 184, 188, 192, 196, 200, 204, 208, 212, 216, 220, 224, 228, 232,
        236, 240, 244, 248, 248,
    ];
    let bottom = [
        4, 4, 8, 12, 16, 20, 24, 28, 32, 36, 40, 44, 48, 52, 56, 60, 64, 68, 72, 76, 80, 84, 88,
        92, 96, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140, 144, 148, 152, 156, 160,
        164, 168, 172, 176, 180, 184, 188, 192, 196, 200, 204, 208, 212, 216, 220, 224, 228, 232,
        236, 240, 244, 248, 252,
    ];
    for (order, rows) in [
        (FieldOrder::TopFieldFirst, [top, bottom]),
        (FieldOrder::BottomFieldFirst, [bottom, top]),
    ] {
        let shown = linear_research(&pictures(order, |_, y| u16::try_from(4 * y).unwrap()));
        assert_eq!(shown.len(), 50);
        for (index, frame) in shown.iter().enumerate() {
            let Pixels::PackedRgb(samples) = frame.pixels() else {
                panic!("RGB control");
            };
            for (row, expected) in samples
                .as_chunks::<{ WIDTH * 3 }>()
                .0
                .iter()
                .zip(rows[index % 2])
            {
                assert_eq!(row, &[expected; WIDTH * 3]);
            }
        }
        assert_eq!(linear_research(&shown), shown);
    }
}
