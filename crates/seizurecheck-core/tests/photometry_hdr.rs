//! Luminance, the saturated-red flag and chromaticity of the PQ and HLG
//! photometric models, at the limits the rule sets compare them with.
//!
//! Luminance is in units of 1/65,536 cd/m2: 20 cd/m2 is 1,310,720 units and
//! 160 cd/m2 is 10,485,760. The expected values come from the PQ and HLG
//! formulas of ITU-R BT.2100 and the steps of
//! `docs/architecture/analysis-model.md`, evaluated outside this code base
//! with 60-digit decimal arithmetic and exact integers. ITU-R BT.1702-3
//! Annex 2 prints some of them rounded to 0.1 cd/m2: 10-bit code 552 is
//! 161.7 cd/m2 under PQ and code 687 is 160.7 cd/m2 under HLG.

use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::photometry::{
    Chromaticity, HLG_PEAK_CD_M2, LUMINANCE_UNITS_PER_CD_M2, MAX_LIGHT, PQ_PEAK_CD_M2, Photometer,
    PhotometricModel, PhotometryError, PhotometryPlanes, PixelPhotometry, SdrVideoDisplay,
};

/// 20 cd/m2.
const CD_M2_20: u32 = 1_310_720;
/// 160 cd/m2.
const CD_M2_160: u32 = 10_485_760;
/// D65 as the BT.2020 matrix gives it.
const BT2020_WHITE: Chromaticity = Chromaticity {
    u: 12_965,
    v: 30_692,
};

fn depth(bits: u8) -> BitDepth {
    BitDepth::new(bits).expect("a supported bit depth")
}

fn photometer(model: PhotometricModel, bits: u8, range: Range) -> Photometer {
    Photometer::new(model, depth(bits), range, Primaries::Bt2020)
}

fn grey(photometer: &Photometer, code: u16) -> u32 {
    photometer.measure([code; 3]).luminance
}

#[test]
fn hdr_content_uses_its_own_model_under_either_display() {
    for display in [SdrVideoDisplay::Bt1886, SdrVideoDisplay::OfcomTable] {
        assert_eq!(
            PhotometricModel::for_content(Transfer::Pq, display),
            PhotometricModel::Pq
        );
        assert_eq!(
            PhotometricModel::for_content(Transfer::Hlg, display),
            PhotometricModel::Hlg
        );
    }
}

#[test]
fn the_peaks_are_those_of_itu_r_bt1702_3() {
    assert_eq!(PQ_PEAK_CD_M2, 10_000);
    assert_eq!(HLG_PEAK_CD_M2, 1_000);
    // 10,000 cd/m2 is 655,360,000 units, which a lookup table must hold.
    const { assert!(PQ_PEAK_CD_M2 * LUMINANCE_UNITS_PER_CD_M2 <= MAX_LIGHT) };
    assert_eq!(MAX_LIGHT, 1 << 30);
}

// PQ, 10 bit, narrow range: black is code value 64, nominal peak 940.

#[test]
fn pq_10_bit_greys_on_both_sides_of_20_cd_m2() {
    let pq = photometer(PhotometricModel::Pq, 10, Range::Narrow);
    // 19.80 and 20.07 cd/m2.
    assert_eq!(grey(&pq, 376), 1_297_911);
    assert_eq!(grey(&pq, 377), 1_315_179);
    assert!(grey(&pq, 376) < CD_M2_20 && grey(&pq, 377) > CD_M2_20);
}

#[test]
fn pq_10_bit_greys_on_both_sides_of_160_cd_m2() {
    let pq = photometer(PhotometricModel::Pq, 10, Range::Narrow);
    // 159.97 and 161.75 cd/m2.
    assert_eq!(grey(&pq, 551), 10_483_813);
    assert_eq!(grey(&pq, 552), 10_600_310);
    assert!(grey(&pq, 551) < CD_M2_160 && grey(&pq, 552) > CD_M2_160);
}

#[test]
fn pq_has_black_at_0_and_its_peak_at_10_000_cd_m2() {
    let pq = photometer(PhotometricModel::Pq, 10, Range::Narrow);
    assert_eq!(grey(&pq, 64), 0);
    assert_eq!(grey(&pq, 940), 655_360_000);
    // A level below black is black.
    assert_eq!(grey(&pq, 40), 0);
}

/// The PQ curve ends at a signal level of 1, so a code value above nominal
/// peak is shown at the peak, see
/// `docs/adr/0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md`.
#[test]
fn pq_reads_a_level_above_its_peak_as_the_peak() {
    let pq = photometer(PhotometricModel::Pq, 10, Range::Narrow);
    assert_eq!(grey(&pq, 941), 655_360_000);
    assert_eq!(grey(&pq, 1023), 655_360_000);
    assert_eq!(pq.table()[1023], 655_360_000);
}

#[test]
fn pq_12_bit_greys_on_both_sides_of_20_cd_m2() {
    let pq = photometer(PhotometricModel::Pq, 12, Range::Narrow);
    // 19.94 and 20.0019 cd/m2. Black is code value 256.
    assert_eq!(grey(&pq, 1506), 1_306_520);
    assert_eq!(grey(&pq, 1507), 1_310_843);
    assert_eq!(grey(&pq, 256), 0);
    assert_eq!(grey(&pq, 3760), 655_360_000);
}

#[test]
fn pq_full_range_greys_on_both_sides_of_20_cd_m2() {
    let pq = photometer(PhotometricModel::Pq, 10, Range::Full);
    // 19.95 and 20.18 cd/m2.
    assert_eq!(grey(&pq, 365), 1_307_407);
    assert_eq!(grey(&pq, 366), 1_322_276);
    assert_eq!(grey(&pq, 0), 0);
    assert_eq!(grey(&pq, 1023), 655_360_000);
}

/// Red, green and blue at the PQ peak: 0.2627, 0.6780 and 0.0593 of
/// 10,000 cd/m2 in BT.2020 primaries.
#[test]
fn pq_light_is_weighted_in_bt2020_primaries() {
    let pq = photometer(PhotometricModel::Pq, 10, Range::Narrow);
    assert_eq!(
        pq.measure([940, 64, 64]),
        PixelPhotometry {
            luminance: 172_160_000,
            saturated_red: true,
            chromaticity: Some(Chromaticity {
                u: 36_478,
                v: 33_850
            }),
        }
    );
    assert_eq!(pq.measure([64, 940, 64]).luminance, 444_340_000);
    assert_eq!(pq.measure([64, 64, 940]).luminance, 38_860_000);
    assert_eq!(pq.measure([940, 940, 940]).chromaticity, Some(BT2020_WHITE));
}

/// The chromaticity division multiplies light of up to 10,000 cd/m2.
#[test]
fn pq_peak_white_has_the_chromaticity_of_d65() {
    let pq = photometer(PhotometricModel::Pq, 16, Range::Full);
    assert_eq!(
        pq.measure([u16::MAX; 3]),
        PixelPhotometry {
            luminance: 655_360_000,
            saturated_red: false,
            chromaticity: Some(BT2020_WHITE),
        }
    );
}

/// P3 primaries with the D65 white (SMPTE EG 432-1): red 0.680, 0.320, green
/// 0.265, 0.690, blue 0.150, 0.060. No standard prints their luminance
/// weights, so they come from the matrix's Y row: 15,006, 45,334 and 5,196
/// units.
#[test]
fn p3_primaries_have_their_own_weights_and_chromaticities() {
    let p3 = Photometer::new(
        PhotometricModel::Pq,
        depth(10),
        Range::Narrow,
        Primaries::P3D65,
    );
    assert_eq!(
        p3.measure([940, 64, 64]),
        PixelPhotometry {
            luminance: 150_060_000,
            saturated_red: true,
            chromaticity: Some(Chromaticity {
                u: 32_529,
                v: 34_442
            }),
        }
    );
    assert_eq!(
        p3.measure([64, 940, 64]),
        PixelPhotometry {
            luminance: 453_340_000,
            saturated_red: false,
            chromaticity: Some(Chromaticity {
                u: 6_462,
                v: 37_858
            }),
        }
    );
    assert_eq!(
        p3.measure([64, 64, 940]),
        PixelPhotometry {
            luminance: 51_960_000,
            saturated_red: false,
            chromaticity: Some(Chromaticity {
                u: 11_497,
                v: 10_348
            }),
        }
    );
    assert_eq!(
        p3.measure([940, 940, 940]),
        PixelPhotometry {
            luminance: 655_360_000,
            saturated_red: false,
            chromaticity: Some(BT2020_WHITE),
        }
    );
}

// HLG, 10 bit, narrow range, on a display with peak 1,000 cd/m2, black at 0
// and a system gamma of 1.2.

#[test]
fn hlg_10_bit_greys_on_both_sides_of_20_cd_m2() {
    let hlg = photometer(PhotometricModel::Hlg, 10, Range::Narrow);
    // 19.96 and 20.12 cd/m2.
    assert_eq!(grey(&hlg, 361), 1_307_797);
    assert_eq!(grey(&hlg, 362), 1_318_390);
}

#[test]
fn hlg_10_bit_greys_on_both_sides_of_160_cd_m2() {
    let hlg = photometer(PhotometricModel::Hlg, 10, Range::Narrow);
    // 159.57 and 160.66 cd/m2.
    assert_eq!(grey(&hlg, 686), 10_457_274);
    assert_eq!(grey(&hlg, 687), 10_528_875);
}

#[test]
fn hlg_has_black_at_0_and_its_peak_at_1_000_cd_m2() {
    let hlg = photometer(PhotometricModel::Hlg, 10, Range::Narrow);
    assert_eq!(grey(&hlg, 64), 0);
    assert_eq!(grey(&hlg, 940), 65_536_000);
    // Above the nominal peak the signal ends, as it does for PQ.
    assert_eq!(grey(&hlg, 1023), 65_536_000);
}

#[test]
fn hlg_12_bit_and_full_range_greys_on_both_sides_of_20_cd_m2() {
    let narrow = photometer(PhotometricModel::Hlg, 12, Range::Narrow);
    // 19.9957 and 20.04 cd/m2.
    assert_eq!(grey(&narrow, 1445), 1_310_439);
    assert_eq!(grey(&narrow, 1446), 1_313_087);
    let full = photometer(PhotometricModel::Hlg, 10, Range::Full);
    // 19.98 and 20.12 cd/m2.
    assert_eq!(grey(&full, 347), 1_309_252);
    assert_eq!(grey(&full, 348), 1_318_326);
    assert_eq!(grey(&full, 1023), 65_536_000);
}

/// The system gamma applies to the pixel's own luminance: the red primary at
/// nominal peak has a scene luminance of 0.2627 and is shown at
/// `1,000 * 0.2627 ^ 1.2`, 201.07 cd/m2, not at the 262.7 cd/m2 a gamma per
/// component would give. Its red share and chromaticity are those of the
/// scene light, which the system gamma scales without changing their ratio.
#[test]
fn hlg_applies_the_system_gamma_to_the_luminance_of_the_pixel() {
    let hlg = photometer(PhotometricModel::Hlg, 10, Range::Narrow);
    assert_eq!(
        hlg.measure([940, 64, 64]),
        PixelPhotometry {
            luminance: 13_177_187,
            saturated_red: true,
            chromaticity: Some(Chromaticity {
                u: 36_478,
                v: 33_850
            }),
        }
    );
    assert_eq!(
        hlg.measure([940, 940, 940]).chromaticity,
        Some(BT2020_WHITE)
    );
}

/// The HLG table holds scene light in units of 2^-24 of nominal peak, and the
/// second table the display luminance at 65,537 steps of scene luminance.
#[test]
fn hlg_keeps_scene_light_and_a_table_of_the_system_gamma() {
    let hlg = photometer(PhotometricModel::Hlg, 10, Range::Narrow);
    assert_eq!(hlg.table()[64], 0);
    assert_eq!(hlg.table()[687], 3_655_709);
    assert_eq!(hlg.table()[940], 1 << 24);
    let gamma = hlg.system_gamma_table().expect("HLG has a system gamma");
    assert_eq!(gamma.len(), 65_537);
    assert_eq!(gamma[0], 0);
    assert_eq!(gamma[65_536], 65_536_000);
    let pq = photometer(PhotometricModel::Pq, 10, Range::Narrow);
    assert_eq!(pq.system_gamma_table(), None);
}

fn timestamp() -> Timestamp {
    Timestamp {
        pts: 0,
        time_base: TimeBase::new(1, 25).expect("a time base above zero"),
    }
}

fn hdr_format(transfer: Transfer, matrix: Matrix, width: u32) -> FrameFormat {
    FrameFormat {
        width,
        height: 1,
        bit_depth: depth(10),
        colour: ColourDescription {
            primaries: Primaries::Bt2020,
            transfer,
            matrix,
            range: Range::Narrow,
        },
        field_order: FieldOrder::Progressive,
    }
}

fn rgb_frame(transfer: Transfer, samples: Vec<u16>) -> Frame {
    let width = u32::try_from(samples.len() / 3).expect("a short row");
    Frame::new(
        hdr_format(transfer, Matrix::Identity, width),
        timestamp(),
        Pixels::PackedRgb(samples),
    )
    .expect("a valid frame")
}

#[test]
fn a_pq_frame_is_measured_into_planes() {
    let mut planes = PhotometryPlanes::default();
    photometer(PhotometricModel::Pq, 10, Range::Narrow)
        .measure_frame(
            &rgb_frame(Transfer::Pq, vec![552, 552, 552, 940, 64, 64]),
            &mut planes,
        )
        .expect("PQ content under the PQ model");
    assert_eq!(planes.luminance(), [10_600_310, 172_160_000]);
    assert_eq!(planes.saturated_red(), [false, true]);
}

#[test]
fn an_hlg_frame_is_measured_into_planes() {
    let mut planes = PhotometryPlanes::default();
    photometer(PhotometricModel::Hlg, 10, Range::Narrow)
        .measure_frame(
            &rgb_frame(Transfer::Hlg, vec![687, 687, 687, 940, 64, 64]),
            &mut planes,
        )
        .expect("HLG content under the HLG model");
    assert_eq!(planes.luminance(), [10_528_875, 13_177_187]);
}

/// Non-constant-luminance Y'CbCr of BT.2020 converts to R'G'B' first: a
/// neutral grey keeps its code value.
#[test]
fn a_bt2020_ycbcr_frame_is_converted_and_measured_under_pq() {
    let format = FrameFormat {
        height: 2,
        ..hdr_format(Transfer::Pq, Matrix::Bt2020NonConstant, 2)
    };
    let frame = Frame::new(
        format,
        timestamp(),
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs420,
            y: vec![552, 377, 552, 377],
            cb: vec![512],
            cr: vec![512],
        },
    )
    .expect("a valid frame");
    let mut planes = PhotometryPlanes::default();
    photometer(PhotometricModel::Pq, 10, Range::Narrow)
        .measure_frame(&frame, &mut planes)
        .expect("PQ content under the PQ model");
    assert_eq!(
        planes.luminance(),
        [10_600_310, 1_315_179, 10_600_310, 1_315_179]
    );
}

/// HDR content read with an SDR model would get the luminance of another
/// display, and PQ read as HLG another curve.
#[test]
fn a_frame_with_the_transfer_function_of_another_model_is_refused() {
    let mut planes = PhotometryPlanes::default();
    let pq = rgb_frame(Transfer::Pq, vec![552, 552, 552]);
    let hlg = rgb_frame(Transfer::Hlg, vec![552, 552, 552]);
    let sdr = rgb_frame(Transfer::SdrVideo, vec![552, 552, 552]);
    for (model, frames) in [
        (PhotometricModel::Pq, [&hlg, &sdr]),
        (PhotometricModel::Hlg, [&pq, &sdr]),
        (PhotometricModel::Bt1886, [&pq, &hlg]),
        (PhotometricModel::OfcomTable, [&pq, &hlg]),
    ] {
        for frame in frames {
            assert_eq!(
                photometer(model, 10, Range::Narrow).measure_frame(frame, &mut planes),
                Err(PhotometryError::FormatMismatch),
                "{:?} content under {model:?}",
                frame.format().colour.transfer
            );
        }
    }
    assert_eq!(planes.luminance(), []);
}

/// Literal Q16 expectations from the independently derived native-white matrix
/// in ADR0278. Endpoint PQ light is exactly 10,000 cd/m2.
#[test]
fn cinema_white_p3_keeps_its_native_white_and_absolute_pq_scale() {
    for (bits, range, black, white) in [
        (8, Range::Full, 0, 255),
        (8, Range::Narrow, 16, 235),
        (10, Range::Full, 0, 1023),
        (10, Range::Narrow, 64, 940),
        (12, Range::Full, 0, 4095),
        (12, Range::Narrow, 256, 3760),
        (16, Range::Full, 0, 65535),
        (16, Range::Narrow, 4096, 60160),
    ] {
        let meter = Photometer::new(
            PhotometricModel::Pq,
            depth(bits),
            range,
            Primaries::P3Cinema,
        );
        for (rgb, luminance, saturated_red, chromaticity) in [
            ([black; 3], 0, false, None),
            (
                [white, black, black],
                137_290_000,
                true,
                Some(Chromaticity {
                    u: 32_530,
                    v: 34_442,
                }),
            ),
            (
                [black, white, black],
                472_910_000,
                false,
                Some(Chromaticity {
                    u: 6_462,
                    v: 37_858,
                }),
            ),
            (
                [black, black, white],
                45_160_000,
                false,
                Some(Chromaticity {
                    u: 11_498,
                    v: 10_347,
                }),
            ),
            (
                [white; 3],
                655_360_000,
                false,
                Some(Chromaticity {
                    u: 12_502,
                    v: 31_444,
                }),
            ),
        ] {
            assert_eq!(
                meter.measure(rgb),
                PixelPhotometry {
                    luminance,
                    saturated_red,
                    chromaticity
                },
                "{bits} {range:?} {rgb:?}"
            );
        }
    }
}
