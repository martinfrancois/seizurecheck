//! Luminance, the saturated-red flag and chromaticity of the SDR photometric
//! models, at the limits the rule sets compare them with.
//!
//! Luminance is in units of 1/65,536 cd/m2: 20 cd/m2 is 1,310,720 units and
//! 160 cd/m2 is 10,485,760. The expected values come from the formulas of
//! `docs/architecture/analysis-model.md`, evaluated outside this code base
//! with 60-digit decimal arithmetic and exact integers.

use seizurecheck_core::colour::{ColourDescription, Matrix, PngGamma, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::photometry::{
    Chromaticity, LUMINANCE_UNITS_PER_CD_M2, Photometer, PhotometricModel, PhotometryError,
    PhotometryPlanes, PixelPhotometry, SDR_WHITE_CD_M2, SdrVideoDisplay,
};
use seizurecheck_core::rule_set::WCAG_2_3_1;

/// 20 cd/m2, the critical difference of ITU-R BT.1702-3, Ofcom and ISO
/// 9241-391, and 10% of the maximum relative luminance of WCAG 2.2.
const CD_M2_20: u32 = 1_310_720;
/// 160 cd/m2, the darker-state limit of the same standards, and 80% of the
/// maximum relative luminance.
const CD_M2_160: u32 = 10_485_760;
/// D65 grey, as the BT.709 matrix gives it.
const BT709_WHITE: Chromaticity = Chromaticity {
    u: 12_966,
    v: 30_693,
};

fn depth(bits: u8) -> BitDepth {
    BitDepth::new(bits).expect("a supported bit depth")
}

fn srgb() -> Photometer {
    Photometer::new(
        PhotometricModel::Srgb,
        depth(8),
        Range::Full,
        Primaries::Bt709,
    )
}

fn video(model: PhotometricModel, bits: u8) -> Photometer {
    Photometer::new(model, depth(bits), Range::Narrow, Primaries::Bt709)
}

fn grey(photometer: &Photometer, code: u16) -> u32 {
    photometer.measure([code; 3]).luminance
}

#[test]
fn the_units_put_sdr_white_at_200_cd_m2() {
    assert_eq!(CD_M2_20, 20 * LUMINANCE_UNITS_PER_CD_M2);
    assert_eq!(CD_M2_160, 160 * LUMINANCE_UNITS_PER_CD_M2);
    assert_eq!(
        grey(&srgb(), 255),
        SDR_WHITE_CD_M2 * LUMINANCE_UNITS_PER_CD_M2
    );
    assert_eq!(grey(&srgb(), 255), 13_107_200);
}

#[test]
fn srgb_content_uses_the_srgb_model_under_either_display() {
    for display in [SdrVideoDisplay::Bt1886, SdrVideoDisplay::OfcomTable] {
        assert_eq!(
            PhotometricModel::for_content(Transfer::Srgb, display),
            PhotometricModel::Srgb
        );
    }
}

#[test]
fn sdr_video_uses_the_model_of_the_assumed_display() {
    assert_eq!(
        PhotometricModel::for_content(Transfer::SdrVideo, SdrVideoDisplay::Bt1886),
        PhotometricModel::Bt1886
    );
    assert_eq!(
        PhotometricModel::for_content(Transfer::SdrVideo, SdrVideoDisplay::OfcomTable),
        PhotometricModel::OfcomTable
    );
}

/// Content that states a display gamma of 2.2 keeps that display where SDR video gets the
/// BT.1886 display, and shares Ofcom's curve, which rests on a gamma of 2.2, with SDR video.
#[test]
fn gamma_2_2_content_keeps_its_display_except_under_the_ofcom_table() {
    assert_eq!(
        PhotometricModel::for_content(Transfer::Gamma22, SdrVideoDisplay::Bt1886),
        PhotometricModel::Gamma22
    );
    assert_eq!(
        PhotometricModel::for_content(Transfer::Gamma22, SdrVideoDisplay::OfcomTable),
        PhotometricModel::OfcomTable
    );
}

/// Content that states a display gamma of 2.8 keeps that display where SDR video gets the
/// BT.1886 display, and shares Ofcom's curve with SDR video like gamma 2.2 content.
#[test]
fn gamma_2_8_content_keeps_its_display_except_under_the_ofcom_table() {
    assert_eq!(
        PhotometricModel::for_content(Transfer::Gamma28, SdrVideoDisplay::Bt1886),
        PhotometricModel::Gamma28
    );
    assert_eq!(
        PhotometricModel::for_content(Transfer::Gamma28, SdrVideoDisplay::OfcomTable),
        PhotometricModel::OfcomTable
    );
}

/// The display a PNG states with its gamma. A PNG keeps it under every rule set, as sRGB
/// content keeps the sRGB curve.
fn png_gamma(scaled: u32) -> PngGamma {
    PngGamma::new(scaled).expect("a gamma")
}

#[test]
fn a_png_gamma_keeps_its_power_under_every_display() {
    let gamma = png_gamma(55_556);
    for display in [SdrVideoDisplay::Bt1886, SdrVideoDisplay::OfcomTable] {
        assert_eq!(
            PhotometricModel::for_content(Transfer::PngGamma(gamma), display),
            PhotometricModel::PngGamma(gamma),
            "{display:?}"
        );
    }
}

/// `200 * V ^ (100,000 / gamma)`: with 55,556 the full-range greys 70 and 71 are 19.52 and
/// 20.02 cd/m2 and 80 is 24.82 cd/m2; with 50,994 the greys 78 and 79 are 19.60 and 20.09 cd/m2
/// and 80 is 20.59 cd/m2. The entries were computed outside this code base with 60-digit decimal
/// arithmetic.
#[test]
fn png_gamma_greys_on_both_sides_of_20_cd_m2() {
    let macintosh = full_range(PhotometricModel::PngGamma(png_gamma(55_556)));
    let old_ffmpeg = full_range(PhotometricModel::PngGamma(png_gamma(50_994)));

    assert_eq!(grey(&macintosh, 70), 1_279_152);
    assert_eq!(grey(&macintosh, 71), 1_312_232);
    assert!(grey(&macintosh, 70) < CD_M2_20);
    assert!(grey(&macintosh, 71) >= CD_M2_20);
    assert_eq!(grey(&macintosh, 80), 1_626_698);
    assert_eq!(grey(&old_ffmpeg, 78), 1_284_323);
    assert_eq!(grey(&old_ffmpeg, 79), 1_316_812);
    assert!(grey(&old_ffmpeg, 78) < CD_M2_20);
    assert!(grey(&old_ffmpeg, 79) >= CD_M2_20);
    assert_eq!(grey(&old_ffmpeg, 80), 1_349_698);
    for model in [macintosh, old_ffmpeg] {
        assert_eq!(grey(&model, 0), 0);
        assert_eq!(grey(&model, 255), 13_107_200);
    }
}

/// A PNG gamma model measures content of that gamma alone.
#[test]
fn a_png_gamma_model_measures_its_own_gamma_alone() {
    let mut planes = PhotometryPlanes::default();
    let content = rgb_frame(
        Transfer::PngGamma(png_gamma(55_556)),
        8,
        1,
        vec![80, 80, 80],
    );
    full_range(PhotometricModel::PngGamma(png_gamma(55_556)))
        .measure_frame(&content, &mut planes)
        .expect("the frame has the photometer's format");
    assert_eq!(planes.luminance(), [1_626_698]);
    let measured = planes.clone();

    for model in [
        PhotometricModel::PngGamma(png_gamma(50_994)),
        PhotometricModel::Srgb,
        PhotometricModel::OfcomTable,
        PhotometricModel::Gamma22,
    ] {
        assert_eq!(
            full_range(model).measure_frame(&content, &mut planes),
            Err(PhotometryError::FormatMismatch),
            "a PNG gamma of 0.55556 under {model:?}"
        );
    }
    assert_eq!(
        full_range(PhotometricModel::PngGamma(png_gamma(55_556))).measure_frame(
            &rgb_frame(Transfer::Srgb, 8, 1, vec![80, 80, 80]),
            &mut planes
        ),
        Err(PhotometryError::FormatMismatch)
    );
    assert_eq!(planes, measured);
}

#[test]
fn srgb_greys_on_both_sides_of_20_cd_m2() {
    let photometer = srgb();

    assert_eq!(grey(&photometer, 89), 1_309_393);
    assert_eq!(grey(&photometer, 90), 1_340_103);
    assert!(grey(&photometer, 89) < CD_M2_20);
    assert!(grey(&photometer, 90) >= CD_M2_20);
}

#[test]
fn srgb_greys_on_both_sides_of_160_cd_m2() {
    let photometer = srgb();

    assert_eq!(grey(&photometer, 231), 10_473_999);
    assert_eq!(grey(&photometer, 232), 10_576_885);
    assert!(grey(&photometer, 231) < CD_M2_160);
    assert!(grey(&photometer, 232) >= CD_M2_160);
}

/// `docs/architecture/analysis-model.md` names this pair: 19.96 cd/m2 apart
/// with sRGB, where a 2.2 power gives 20.02. Trace expects no transition.
#[test]
fn the_srgb_greys_177_and_194_are_less_than_20_cd_m2_apart() {
    let photometer = srgb();

    assert_eq!(grey(&photometer, 177), 5_762_675);
    assert_eq!(grey(&photometer, 194), 7_071_066);
    assert!(grey(&photometer, 194) - grey(&photometer, 177) < CD_M2_20);
}

#[test]
fn srgb_at_10_bit_on_both_sides_of_20_and_160_cd_m2() {
    let photometer = Photometer::new(
        PhotometricModel::Srgb,
        depth(10),
        Range::Full,
        Primaries::Bt709,
    );

    assert_eq!(grey(&photometer, 357), 1_309_035);
    assert_eq!(grey(&photometer, 358), 1_316_650);
    assert_eq!(grey(&photometer, 927), 10_481_221);
    assert_eq!(grey(&photometer, 928), 10_506_823);
    assert_eq!(grey(&photometer, 1023), 13_107_200);
}

/// ITU-R BT.1702-3 Annex 2 Table 1 notes code 400 as 20.06 cd/m2 and code 863
/// as 160.37 cd/m2.
#[test]
fn bt1886_10_bit_codes_on_both_sides_of_20_and_160_cd_m2() {
    let photometer = video(PhotometricModel::Bt1886, 10);

    assert_eq!(grey(&photometer, 399), 1_304_991);
    assert_eq!(grey(&photometer, 400), 1_314_360);
    assert!(grey(&photometer, 399) < CD_M2_20);
    assert!(grey(&photometer, 400) >= CD_M2_20);
    assert_eq!(grey(&photometer, 862), 10_478_690);
    assert_eq!(grey(&photometer, 863), 10_510_233);
    assert!(grey(&photometer, 862) < CD_M2_160);
    assert!(grey(&photometer, 863) >= CD_M2_160);
}

#[test]
fn bt1886_8_bit_codes_on_both_sides_of_20_and_160_cd_m2() {
    let narrow = video(PhotometricModel::Bt1886, 8);
    let full = Photometer::new(
        PhotometricModel::Bt1886,
        depth(8),
        Range::Full,
        Primaries::Bt709,
    );

    assert_eq!(grey(&narrow, 99), 1_277_119);
    assert_eq!(grey(&narrow, 100), 1_314_360);
    assert_eq!(grey(&narrow, 215), 10_415_771);
    assert_eq!(grey(&narrow, 216), 10_541_831);
    assert_eq!(grey(&full, 97), 1_288_444);
    assert_eq!(grey(&full, 98), 1_320_554);
    assert_eq!(grey(&full, 232), 10_446_833);
    assert_eq!(grey(&full, 233), 10_555_230);
}

#[test]
fn bt1886_narrow_range_has_black_at_64_and_white_at_940_of_10_bit() {
    let photometer = video(PhotometricModel::Bt1886, 10);

    assert_eq!(grey(&photometer, 64), 0);
    assert_eq!(grey(&photometer, 940), 13_107_200);
}

#[test]
fn bt1886_reads_a_level_below_black_as_black_and_keeps_one_above_white() {
    let photometer = video(PhotometricModel::Bt1886, 8);

    assert_eq!(grey(&photometer, 0), 0);
    assert_eq!(grey(&photometer, 16), 0);
    assert_eq!(grey(&photometer, 235), 13_107_200);
    assert_eq!(grey(&photometer, 255), 16_165_867);
}

/// `200 * V ^ 2.2`: the full-range greys 89 and 90 are 19.74 and 20.23 cd/m2, and 230 and 231
/// are 159.38 and 160.91 cd/m2. The entries were computed outside this code base with 60-digit
/// decimal arithmetic.
#[test]
fn gamma_2_2_8_bit_codes_on_both_sides_of_20_and_160_cd_m2() {
    let full = full_range(PhotometricModel::Gamma22);
    let narrow = video(PhotometricModel::Gamma22, 8);

    assert_eq!(grey(&full, 89), 1_293_539);
    assert_eq!(grey(&full, 90), 1_325_730);
    assert!(grey(&full, 89) < CD_M2_20);
    assert!(grey(&full, 90) >= CD_M2_20);
    assert_eq!(grey(&full, 230), 10_445_345);
    assert_eq!(grey(&full, 231), 10_545_517);
    assert!(grey(&full, 230) < CD_M2_160);
    assert!(grey(&full, 231) >= CD_M2_160);
    assert_eq!(grey(&narrow, 92), 1_277_388);
    assert_eq!(grey(&narrow, 93), 1_314_657);
    assert_eq!(grey(&narrow, 213), 10_383_854);
    assert_eq!(grey(&narrow, 214), 10_500_169);
}

#[test]
fn gamma_2_2_10_bit_codes_on_both_sides_of_20_and_160_cd_m2() {
    let photometer = video(PhotometricModel::Gamma22, 10);

    assert_eq!(grey(&photometer, 371), 1_305_285);
    assert_eq!(grey(&photometer, 372), 1_314_657);
    assert!(grey(&photometer, 371) < CD_M2_20);
    assert!(grey(&photometer, 372) >= CD_M2_20);
    assert_eq!(grey(&photometer, 855), 10_471_024);
    assert_eq!(grey(&photometer, 856), 10_500_169);
    assert!(grey(&photometer, 855) < CD_M2_160);
    assert!(grey(&photometer, 856) >= CD_M2_160);
}

#[test]
fn gamma_2_2_has_black_at_0_white_at_200_cd_m2_and_keeps_a_level_above_white() {
    let full = full_range(PhotometricModel::Gamma22);
    let narrow = video(PhotometricModel::Gamma22, 8);

    assert_eq!(grey(&full, 0), 0);
    assert_eq!(grey(&full, 255), 13_107_200);
    assert_eq!(grey(&narrow, 0), 0);
    assert_eq!(grey(&narrow, 16), 0);
    assert_eq!(grey(&narrow, 235), 13_107_200);
    assert_eq!(grey(&narrow, 255), 15_885_769);
}

/// `200 * V ^ 2.8`: the full-range greys 112 and 113 are 19.98 and 20.48 cd/m2, and 235 and
/// 236 are 159.11 and 161.02 cd/m2. The entries were computed outside this code base with
/// 60-digit decimal arithmetic.
#[test]
fn gamma_2_8_codes_on_both_sides_of_20_and_160_cd_m2() {
    let full = full_range(PhotometricModel::Gamma28);
    let narrow = video(PhotometricModel::Gamma28, 8);
    let ten_bit = video(PhotometricModel::Gamma28, 10);

    assert_eq!(grey(&full, 112), 1_309_206);
    assert_eq!(grey(&full, 113), 1_342_199);
    assert!(grey(&full, 112) < CD_M2_20);
    assert!(grey(&full, 113) >= CD_M2_20);
    assert_eq!(grey(&full, 235), 10_427_674);
    assert_eq!(grey(&full, 236), 10_552_395);
    assert!(grey(&full, 235) < CD_M2_160);
    assert!(grey(&full, 236) >= CD_M2_160);
    assert_eq!(grey(&narrow, 112), 1_302_045);
    assert_eq!(grey(&narrow, 113), 1_340_378);
    assert_eq!(grey(&narrow, 218), 10_453_224);
    assert_eq!(grey(&narrow, 219), 10_598_766);
    assert_eq!(grey(&ten_bit, 448), 1_302_045);
    assert_eq!(grey(&ten_bit, 449), 1_311_561);
    assert_eq!(grey(&ten_bit, 872), 10_453_224);
    assert_eq!(grey(&ten_bit, 873), 10_489_488);
}

#[test]
fn gamma_2_8_has_black_at_0_white_at_200_cd_m2_and_keeps_a_level_above_white() {
    let full = full_range(PhotometricModel::Gamma28);
    let narrow = video(PhotometricModel::Gamma28, 8);

    assert_eq!(grey(&full, 0), 0);
    assert_eq!(grey(&full, 255), 13_107_200);
    assert_eq!(grey(&narrow, 16), 0);
    assert_eq!(grey(&narrow, 235), 13_107_200);
    assert_eq!(grey(&narrow, 255), 16_740_967);
}

/// Ofcom's table lists 20.1 cd/m2 at 234 mV and 160.2 cd/m2 at 631 mV. The
/// 10-bit codes 357 and 854 are the first at or above 20 and 160 cd/m2.
#[test]
fn ofcom_10_bit_codes_on_both_sides_of_20_and_160_cd_m2() {
    let photometer = video(PhotometricModel::OfcomTable, 10);

    assert_eq!(grey(&photometer, 356), 1_309_334);
    assert_eq!(grey(&photometer, 357), 1_318_474);
    assert!(grey(&photometer, 356) < CD_M2_20);
    assert!(grey(&photometer, 357) >= CD_M2_20);
    assert_eq!(grey(&photometer, 853), 10_479_735);
    assert_eq!(grey(&photometer, 854), 10_508_122);
    assert!(grey(&photometer, 853) < CD_M2_160);
    assert!(grey(&photometer, 854) >= CD_M2_160);
}

#[test]
fn ofcom_8_bit_codes_on_both_sides_of_20_and_160_cd_m2() {
    let photometer = video(PhotometricModel::OfcomTable, 8);

    assert_eq!(grey(&photometer, 89), 1_309_334);
    assert_eq!(grey(&photometer, 90), 1_346_100);
    assert_eq!(grey(&photometer, 213), 10_451_389);
    assert_eq!(grey(&photometer, 214), 10_565_022);
}

/// Ofcom's table lists 0.1 cd/m2 at 0 mV: 4,426 units are 0.0675 cd/m2.
#[test]
fn ofcom_black_is_lit_and_white_is_200_cd_m2() {
    let photometer = video(PhotometricModel::OfcomTable, 10);

    assert_eq!(grey(&photometer, 64), 4_426);
    assert_eq!(grey(&photometer, 0), 4_426);
    assert_eq!(grey(&photometer, 940), 13_107_200);
    assert_eq!(grey(&photometer, 1023), 15_915_274);
}

#[test]
fn the_same_signal_has_a_different_luminance_under_each_video_model() {
    assert_eq!(grey(&video(PhotometricModel::Bt1886, 8), 63), 326_196);
    assert_eq!(grey(&video(PhotometricModel::OfcomTable, 8), 63), 543_685);
}

#[test]
fn a_code_value_above_the_bit_depth_is_read_as_the_highest() {
    let photometer = video(PhotometricModel::Bt1886, 10);

    assert_eq!(grey(&photometer, 5000), grey(&photometer, 1023));
}

/// The worked example of `docs/architecture/analysis-model.md`.
#[test]
fn srgb_colours_of_the_analysis_model() {
    let photometer = srgb();
    let measured = |rgb| photometer.measure(rgb);

    assert_eq!(
        measured([64, 64, 64]),
        PixelPhotometry {
            luminance: 671_999,
            saturated_red: false,
            chromaticity: Some(BT709_WHITE),
        }
    );
    assert_eq!(measured([90, 90, 90]).luminance, 1_340_103);
    assert_eq!(
        measured([205, 78, 78]),
        PixelPhotometry {
            luminance: 2_487_486,
            saturated_red: true,
            chromaticity: Some(Chromaticity {
                u: 22_443,
                v: 32_738
            }),
        }
    );
    assert_eq!(
        measured([204, 78, 78]),
        PixelPhotometry {
            luminance: 2_468_904,
            saturated_red: false,
            chromaticity: Some(Chromaticity {
                u: 22_392,
                v: 32_727
            }),
        }
    );
    assert_eq!(
        measured([60, 132, 132]),
        PixelPhotometry {
            luminance: 2_507_292,
            saturated_red: false,
            chromaticity: Some(Chromaticity {
                u: 9_968,
                v: 30_046
            }),
        }
    );
    assert_eq!(
        measured([255, 0, 0]),
        PixelPhotometry {
            luminance: 2_786_600,
            saturated_red: true,
            chromaticity: Some(Chromaticity {
                u: 29_537,
                v: 34_268
            }),
        }
    );
    assert_eq!(
        measured([0, 0, 0]),
        PixelPhotometry {
            luminance: 0,
            saturated_red: false,
            chromaticity: None,
        }
    );
}

/// Red shares 0.8003 and 0.7985, 0.8019, 0.8027 and 0.7993.
#[test]
fn red_share_on_both_sides_of_the_limit() {
    let photometer = srgb();
    let red = |rgb| photometer.measure(rgb).saturated_red;

    assert!(red([205, 78, 78]));
    assert!(!red([204, 78, 78]));
    assert!(red([139, 50, 50]));
    assert!(red([101, 34, 34]));
    assert!(!red([100, 34, 34]));
}

#[test]
fn the_red_share_is_taken_from_linear_light() {
    let photometer = srgb();

    // The stored values have a share of 200 / 280 = 0.71, the linear ones 0.94.
    assert!(photometer.measure([200, 40, 40]).saturated_red);
}

#[test]
fn a_pixel_without_light_is_not_a_saturated_red() {
    assert!(!srgb().measure([0, 0, 0]).saturated_red);
    assert!(
        !video(PhotometricModel::Bt1886, 8)
            .measure([16, 16, 16])
            .saturated_red
    );
}

#[test]
fn the_darkest_red_is_a_saturated_red() {
    let measured = srgb().measure([1, 0, 0]);

    assert_eq!(measured.luminance, 846);
    assert!(measured.saturated_red);
    assert_eq!(
        measured.chromaticity,
        Some(Chromaticity {
            u: 29_537,
            v: 34_268
        })
    );
}

/// 15,052,728 units of red light against 14,245 of green and 3,748,937 of
/// blue. Four times green and blue is 15,052,728 too, so the share is exactly
/// 0.8, at 53.1 cd/m2.
#[test]
fn a_red_share_of_exactly_four_fifths_is_a_saturated_red() {
    assert!(
        video(PhotometricModel::Bt1886, 10)
            .measure([992, 115, 584])
            .saturated_red
    );
}

/// 11,415,983 units of red light against 147,333 of green and 2,706,663 of
/// blue. Four times green and blue is 11,415,984, one unit more than red, so
/// the share is 0.79999999, at 41.6 cd/m2.
#[test]
fn a_red_share_one_unit_of_light_below_four_fifths_is_not_a_saturated_red() {
    assert!(
        !video(PhotometricModel::Bt1886, 10)
            .measure([891, 199, 518])
            .saturated_red
    );
}

/// In the linear part of the sRGB curve a colour can sit on the limit itself:
/// (4, 1, 0) and (8, 2, 0) both have a share of exactly 0.8. The table holds
/// 15,914, 3,978, 31,827 and 7,957 units for the codes 4, 1, 8 and 2, so the
/// rounding of the entries decides: 15,914 >= 4 * 3,978 and 31,827 < 4 * 7,957.
/// Both colours are below 0.2 cd/m2. This pins the resolution of the integers.
#[test]
fn a_colour_on_the_limit_itself_follows_the_rounding_of_the_table() {
    let photometer = srgb();

    assert!(photometer.measure([4, 1, 0]).saturated_red);
    assert!(!photometer.measure([8, 2, 0]).saturated_red);
}

#[test]
fn chromaticity_of_the_srgb_primaries() {
    let photometer = srgb();
    let chromaticity = |rgb| photometer.measure(rgb).chromaticity;

    assert_eq!(
        chromaticity([255, 0, 0]),
        Some(Chromaticity {
            u: 29_537,
            v: 34_268
        })
    );
    assert_eq!(
        chromaticity([0, 255, 0]),
        Some(Chromaticity {
            u: 8_192,
            v: 36_864
        })
    );
    assert_eq!(
        chromaticity([0, 0, 255]),
        Some(Chromaticity {
            u: 11_497,
            v: 10_348
        })
    );
}

#[test]
fn every_grey_has_the_same_chromaticity() {
    let photometer = srgb();

    for code in [1, 64, 128, 255] {
        assert_eq!(
            photometer.measure([code; 3]).chromaticity,
            Some(BT709_WHITE)
        );
    }
}

/// A red against black counts as a red transition whatever the distance, so
/// black must not come out as a point on the diagram.
#[test]
fn a_pixel_without_light_has_no_chromaticity() {
    assert_eq!(srgb().measure([0, 0, 0]).chromaticity, None);
    assert_eq!(
        video(PhotometricModel::Bt1886, 10)
            .measure([64, 64, 64])
            .chromaticity,
        None
    );
}

/// The darkest colours have light, and so a chromaticity: one step of blue,
/// which rounds to a luminance of 287 units, and the darkest grey.
#[test]
fn the_darkest_colours_have_a_chromaticity() {
    let blue = srgb().measure([0, 0, 1]);

    assert_eq!(blue.luminance, 287);
    assert_eq!(
        blue.chromaticity,
        Some(Chromaticity {
            u: 11_497,
            v: 10_348
        })
    );
    assert_eq!(srgb().measure([1, 1, 1]).chromaticity, Some(BT709_WHITE));
}

/// Black of the Ofcom table is 0.07 cd/m2 of light, so it is a grey.
#[test]
fn black_of_the_ofcom_table_has_the_chromaticity_of_grey() {
    assert_eq!(
        video(PhotometricModel::OfcomTable, 10)
            .measure([64, 64, 64])
            .chromaticity,
        Some(BT709_WHITE)
    );
}

/// The pairs of `docs/architecture/analysis-model.md`: 0.1955 and 0.2058
/// apart. Red against the darkest grey is 0.2587 apart.
#[test]
fn chromaticity_distance_on_both_sides_of_0_2() {
    let photometer = srgb();
    let separated = |first, second| {
        WCAG_2_3_1.red_flash.chromaticity_distance.separates(
            photometer.chromaticity(first),
            photometer.chromaticity(second),
        )
    };

    assert!(!separated([139, 50, 50], [60, 132, 132]));
    assert!(separated([101, 34, 34], [9, 63, 63]));
    assert!(separated([255, 0, 0], [1, 1, 1]));
}

#[test]
fn chromaticity_distance_is_the_same_in_both_directions() {
    let photometer = srgb();
    let distance = WCAG_2_3_1.red_flash.chromaticity_distance;
    for (one, other) in [
        ([139, 50, 50], [60, 132, 132]),
        ([101, 34, 34], [9, 63, 63]),
    ] {
        let (one, other) = (photometer.chromaticity(one), photometer.chromaticity(other));
        assert_eq!(
            distance.separates(one, other),
            distance.separates(other, one)
        );
    }
}

/// Red, green and blue at nominal white of a narrow-range 10-bit signal:
/// 0.2627, 0.6780 and 0.0593 of 200 cd/m2 in BT.2020 primaries.
#[test]
fn bt2020_primaries_have_their_own_weights_and_chromaticities() {
    let photometer = Photometer::new(
        PhotometricModel::Bt1886,
        depth(10),
        Range::Narrow,
        Primaries::Bt2020,
    );
    let measured = |rgb| photometer.measure(rgb);

    assert_eq!(
        measured([940, 64, 64]),
        PixelPhotometry {
            luminance: 3_443_200,
            saturated_red: true,
            chromaticity: Some(Chromaticity {
                u: 36_478,
                v: 33_850
            }),
        }
    );
    assert_eq!(
        measured([64, 940, 64]),
        PixelPhotometry {
            luminance: 8_886_800,
            saturated_red: false,
            chromaticity: Some(Chromaticity {
                u: 3_646,
                v: 38_456
            }),
        }
    );
    assert_eq!(
        measured([64, 64, 940]),
        PixelPhotometry {
            luminance: 777_200,
            saturated_red: false,
            chromaticity: Some(Chromaticity {
                u: 10_438,
                v: 8_246
            }),
        }
    );
    assert_eq!(
        measured([940, 940, 940]),
        PixelPhotometry {
            luminance: 13_107_200,
            saturated_red: false,
            chromaticity: Some(Chromaticity {
                u: 12_965,
                v: 30_692
            }),
        }
    );
}

#[test]
fn bt601_primaries_have_their_own_weights_and_chromaticities() {
    let measured = |primaries, rgb| {
        Photometer::new(PhotometricModel::Bt1886, depth(8), Range::Narrow, primaries).measure(rgb)
    };

    assert_eq!(
        measured(Primaries::Bt601Line525, [235, 16, 16]),
        PixelPhotometry {
            luminance: 2_783_600,
            saturated_red: true,
            chromaticity: Some(Chromaticity {
                u: 28_377,
                v: 34_457
            }),
        }
    );
    assert_eq!(
        measured(Primaries::Bt601Line525, [16, 235, 16]).luminance,
        9_189_000
    );
    assert_eq!(
        measured(Primaries::Bt601Line525, [16, 16, 235]).luminance,
        1_134_600
    );
    assert_eq!(
        measured(Primaries::Bt601Line625, [235, 16, 16]),
        PixelPhotometry {
            luminance: 2_909_800,
            saturated_red: true,
            chromaticity: Some(Chromaticity {
                u: 29_538,
                v: 34_268
            }),
        }
    );
    assert_eq!(
        measured(Primaries::Bt601Line625, [16, 235, 16]).luminance,
        9_262_400
    );
    assert_eq!(
        measured(Primaries::Bt601Line625, [16, 16, 235]).luminance,
        935_000
    );
    for primaries in [Primaries::Bt601Line525, Primaries::Bt601Line625] {
        assert_eq!(measured(primaries, [235, 235, 235]).luminance, 13_107_200);
    }
}

fn timestamp() -> Timestamp {
    Timestamp {
        pts: 0,
        time_base: TimeBase::new(1, 25).expect("a time base above zero"),
    }
}

fn srgb_frame(bits: u8, width: u32, samples: Vec<u16>) -> Frame {
    rgb_frame(Transfer::Srgb, bits, width, samples)
}

/// One row of full-range R'G'B' in BT.709 primaries, tagged with `transfer`.
fn rgb_frame(transfer: Transfer, bits: u8, width: u32, samples: Vec<u16>) -> Frame {
    let format = FrameFormat {
        width,
        height: 1,
        bit_depth: depth(bits),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer,
            matrix: Matrix::Identity,
            range: Range::Full,
        },
        field_order: FieldOrder::Progressive,
    };
    Frame::new(format, timestamp(), Pixels::PackedRgb(samples)).expect("a valid frame")
}

/// A photometer for the frames of [`rgb_frame`] at 8 bit.
fn full_range(model: PhotometricModel) -> Photometer {
    Photometer::new(model, depth(8), Range::Full, Primaries::Bt709)
}

#[test]
fn a_frame_is_measured_into_planes_in_row_order() {
    let frame = srgb_frame(8, 2, vec![255, 0, 0, 64, 64, 64]);
    let mut planes = PhotometryPlanes::default();

    srgb()
        .measure_frame(&frame, &mut planes)
        .expect("the frame has the photometer's format");

    assert_eq!(planes.width(), 2);
    assert_eq!(planes.height(), 1);
    assert_eq!(planes.luminance(), [2_786_600, 671_999]);
    assert_eq!(planes.saturated_red(), [true, false]);
    assert_eq!(
        planes.chromaticity(),
        [
            Some(Chromaticity {
                u: 29_537,
                v: 34_268
            }),
            Some(BT709_WHITE)
        ]
    );
}

#[test]
fn a_black_pixel_of_a_frame_has_no_chromaticity() {
    let mut planes = PhotometryPlanes::default();

    srgb()
        .measure_frame(&srgb_frame(8, 2, vec![0, 0, 0, 64, 64, 64]), &mut planes)
        .expect("the frame has the photometer's format");

    assert_eq!(planes.luminance(), [0, 671_999]);
    assert_eq!(planes.chromaticity(), [None, Some(BT709_WHITE)]);
}

#[test]
fn measuring_a_second_frame_replaces_the_planes() {
    let mut planes = PhotometryPlanes::default();
    let photometer = srgb();

    photometer
        .measure_frame(&srgb_frame(8, 2, vec![255, 0, 0, 64, 64, 64]), &mut planes)
        .expect("the frame has the photometer's format");
    photometer
        .measure_frame(&srgb_frame(8, 1, vec![90, 90, 90]), &mut planes)
        .expect("the frame has the photometer's format");

    assert_eq!(planes.width(), 1);
    assert_eq!(planes.luminance(), [1_340_103]);
    assert_eq!(planes.saturated_red(), [false]);
    assert_eq!(planes.chromaticity(), [Some(BT709_WHITE)]);
}

/// A 4 by 2 frame in 4:2:0: the left half is red, the right half grey.
#[test]
fn a_ycbcr_frame_is_converted_and_measured() {
    let format = FrameFormat {
        width: 4,
        height: 2,
        bit_depth: depth(8),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer: Transfer::SdrVideo,
            matrix: Matrix::Bt709,
            range: Range::Narrow,
        },
        field_order: FieldOrder::Progressive,
    };
    let pixels = Pixels::PlanarYCbCr {
        subsampling: ChromaSubsampling::Cs420,
        y: vec![63; 8],
        cb: vec![102, 128],
        cr: vec![240, 128],
    };
    let frame = Frame::new(format, timestamp(), pixels).expect("a valid frame");
    let mut planes = PhotometryPlanes::default();

    video(PhotometricModel::Bt1886, 8)
        .measure_frame(&frame, &mut planes)
        .expect("the frame has the photometer's format");

    // R'G'B' (235, 17, 16) and (63, 63, 63).
    let row = [2_786_623, 2_786_623, 326_196, 326_196];
    assert_eq!(planes.luminance(), [row, row].concat());
    let red_row = [true, true, false, false];
    assert_eq!(planes.saturated_red(), [red_row, red_row].concat());
    assert_eq!(planes.chromaticity()[3], Some(BT709_WHITE));
    assert_eq!(planes.chromaticity()[4], planes.chromaticity()[0]);
}

#[test]
fn a_frame_of_another_format_is_refused() {
    let mut planes = PhotometryPlanes::default();
    let ten_bit = srgb_frame(10, 1, vec![0, 0, 0]);

    assert_eq!(
        srgb().measure_frame(&ten_bit, &mut planes),
        Err(PhotometryError::FormatMismatch)
    );
    let narrow = Photometer::new(
        PhotometricModel::Srgb,
        depth(8),
        Range::Narrow,
        Primaries::Bt709,
    );
    let other_primaries = Photometer::new(
        PhotometricModel::Srgb,
        depth(8),
        Range::Full,
        Primaries::Bt2020,
    );
    let eight_bit = srgb_frame(8, 1, vec![0, 0, 0]);
    assert_eq!(
        narrow.measure_frame(&eight_bit, &mut planes),
        Err(PhotometryError::FormatMismatch)
    );
    assert_eq!(
        other_primaries.measure_frame(&eight_bit, &mut planes),
        Err(PhotometryError::FormatMismatch)
    );
    assert_eq!(
        PhotometryError::FormatMismatch.to_string(),
        "the frame's transfer function, bit depth, range or primaries differ from the ones the photometer was built for"
    );
}

/// sRGB content read with a video model, or video read with the sRGB model,
/// would get the luminance of another display.
#[test]
fn a_frame_with_the_transfer_function_of_another_model_is_refused() {
    let mut planes = PhotometryPlanes::default();
    let srgb_content = rgb_frame(Transfer::Srgb, 8, 1, vec![90, 90, 90]);
    let video_content = rgb_frame(Transfer::SdrVideo, 8, 1, vec![90, 90, 90]);

    for model in [PhotometricModel::Bt1886, PhotometricModel::OfcomTable] {
        assert_eq!(
            full_range(model).measure_frame(&srgb_content, &mut planes),
            Err(PhotometryError::FormatMismatch)
        );
    }
    assert_eq!(
        full_range(PhotometricModel::Srgb).measure_frame(&video_content, &mut planes),
        Err(PhotometryError::FormatMismatch)
    );
    assert_eq!(planes.luminance(), []);
}

/// Content that states a display gamma of 2.2 is measured by its own model and by Ofcom's
/// curve, never by the sRGB curve or the BT.1886 display, and its model measures no other
/// content.
#[test]
fn gamma_2_2_content_and_its_model_are_refused_everywhere_else() {
    let mut planes = PhotometryPlanes::default();
    let gamma_2_2_content = rgb_frame(Transfer::Gamma22, 8, 1, vec![90, 90, 90]);
    // A measured frame, so that a refusal that cleared the planes would show.
    full_range(PhotometricModel::Gamma22)
        .measure_frame(&gamma_2_2_content, &mut planes)
        .expect("the frame has the photometer's format");
    assert_eq!(planes.luminance(), [1_325_730]);
    let measured = planes.clone();

    for model in [
        PhotometricModel::Srgb,
        PhotometricModel::Bt1886,
        PhotometricModel::Gamma28,
        PhotometricModel::Pq,
        PhotometricModel::Hlg,
    ] {
        assert_eq!(
            full_range(model).measure_frame(&gamma_2_2_content, &mut planes),
            Err(PhotometryError::FormatMismatch),
            "gamma 2.2 content under {model:?}"
        );
    }
    for transfer in [
        Transfer::Srgb,
        Transfer::SdrVideo,
        Transfer::Gamma28,
        Transfer::Pq,
        Transfer::Hlg,
    ] {
        assert_eq!(
            full_range(PhotometricModel::Gamma22)
                .measure_frame(&rgb_frame(transfer, 8, 1, vec![90, 90, 90]), &mut planes),
            Err(PhotometryError::FormatMismatch),
            "{transfer} content under the gamma 2.2 model"
        );
    }
    assert_eq!(planes, measured);
}

/// Content that states a display gamma of 2.8 is measured by its own model and by Ofcom's
/// curve only, and its model measures no other content.
#[test]
fn gamma_2_8_content_and_its_model_are_refused_everywhere_else() {
    let mut planes = PhotometryPlanes::default();
    let gamma_2_8_content = rgb_frame(Transfer::Gamma28, 8, 1, vec![90, 90, 90]);
    full_range(PhotometricModel::Gamma28)
        .measure_frame(&gamma_2_8_content, &mut planes)
        .expect("the frame has the photometer's format");
    assert_eq!(planes.luminance(), [709_703]);
    full_range(PhotometricModel::OfcomTable)
        .measure_frame(&gamma_2_8_content, &mut planes)
        .expect("Ofcom's curve measures gamma 2.8 content");
    assert_eq!(planes.luminance(), [1_471_151]);
    let measured = planes.clone();

    for model in [
        PhotometricModel::Srgb,
        PhotometricModel::Bt1886,
        PhotometricModel::Gamma22,
        PhotometricModel::Pq,
        PhotometricModel::Hlg,
    ] {
        assert_eq!(
            full_range(model).measure_frame(&gamma_2_8_content, &mut planes),
            Err(PhotometryError::FormatMismatch),
            "gamma 2.8 content under {model:?}"
        );
    }
    for transfer in [
        Transfer::Srgb,
        Transfer::SdrVideo,
        Transfer::Gamma22,
        Transfer::Pq,
        Transfer::Hlg,
    ] {
        assert_eq!(
            full_range(PhotometricModel::Gamma28)
                .measure_frame(&rgb_frame(transfer, 8, 1, vec![90, 90, 90]), &mut planes),
            Err(PhotometryError::FormatMismatch),
            "{transfer} content under the gamma 2.8 model"
        );
    }
    assert_eq!(planes, measured);
}

/// HDR content read with an SDR model would get the luminance of another
/// display.
#[test]
fn an_hdr_frame_is_refused_by_every_sdr_model() {
    let mut planes = PhotometryPlanes::default();

    for transfer in [Transfer::Pq, Transfer::Hlg] {
        let frame = rgb_frame(transfer, 8, 1, vec![90, 90, 90]);
        for model in [
            PhotometricModel::Srgb,
            PhotometricModel::Bt1886,
            PhotometricModel::OfcomTable,
            PhotometricModel::Gamma22,
            PhotometricModel::Gamma28,
            PhotometricModel::PngGamma(png_gamma(55_556)),
        ] {
            assert_eq!(
                full_range(model).measure_frame(&frame, &mut planes),
                Err(PhotometryError::FormatMismatch),
                "{transfer} content under {model:?}"
            );
        }
    }
    assert_eq!(planes.luminance(), []);
}

/// The full-range grey 90 under each model: 20.45, 16.43 and 22.45 cd/m2, and 20.23 cd/m2 on
/// a display with a gamma of 2.2.
#[test]
fn a_frame_is_measured_by_the_models_of_its_own_transfer_function() {
    let luminance = |model, transfer| {
        let mut planes = PhotometryPlanes::default();
        full_range(model)
            .measure_frame(&rgb_frame(transfer, 8, 1, vec![90, 90, 90]), &mut planes)
            .expect("the model measures content with this transfer function");
        planes.luminance()[0]
    };

    assert_eq!(luminance(PhotometricModel::Srgb, Transfer::Srgb), 1_340_103);
    assert_eq!(
        luminance(PhotometricModel::Bt1886, Transfer::SdrVideo),
        1_076_454
    );
    assert_eq!(
        luminance(PhotometricModel::OfcomTable, Transfer::SdrVideo),
        1_471_151
    );
    assert_eq!(
        luminance(PhotometricModel::Gamma22, Transfer::Gamma22),
        1_325_730
    );
    assert_eq!(
        luminance(PhotometricModel::OfcomTable, Transfer::Gamma22),
        1_471_151
    );
}

#[test]
fn cinema_white_p3_retains_the_assumed_sdr_display_luminance() {
    for model in [
        PhotometricModel::Srgb,
        PhotometricModel::Bt1886,
        PhotometricModel::OfcomTable,
        PhotometricModel::Gamma22,
    ] {
        for (range, white) in [(Range::Full, 255), (Range::Narrow, 235)] {
            let meter = Photometer::new(model, depth(8), range, Primaries::P3Cinema);
            assert_eq!(
                meter.measure([white; 3]),
                PixelPhotometry {
                    luminance: 13_107_200,
                    saturated_red: false,
                    chromaticity: Some(Chromaticity {
                        u: 12_502,
                        v: 31_444
                    }),
                }
            );
        }
    }
    // With zero black, the SDR primary endpoints have the native-white
    // weights of ADR0278 multiplied by 200 cd/m2.
    for model in [
        PhotometricModel::Srgb,
        PhotometricModel::Bt1886,
        PhotometricModel::Gamma22,
    ] {
        let meter = Photometer::new(model, depth(8), Range::Full, Primaries::P3Cinema);
        for (rgb, luminance) in [
            ([255, 0, 0], 2_745_800),
            ([0, 255, 0], 9_458_200),
            ([0, 0, 255], 903_200),
        ] {
            assert_eq!(meter.measure(rgb).luminance, luminance);
        }
    }
}

// A colour is a saturated red when its red share is 0.8 or more in the
// content's own primaries or in BT.709 primaries
// (docs/adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md).
// The shares below were computed outside this code base: the light from the
// formulas of the photometric models, and its conversion with the matrices
// in units of 1/65,536, each entry rounded from exact fractions of the
// chromaticities. "Own" is the share of the content's own light, "BT.709"
// the share of the same light in BT.709 primaries.

fn saturated_red(
    model: PhotometricModel,
    bits: u8,
    range: Range,
    primaries: Primaries,
    rgb: [u16; 3],
) -> bool {
    Photometer::new(model, depth(bits), range, primaries)
        .measure(rgb)
        .saturated_red
}

#[test]
fn a_bt2020_red_is_saturated_from_a_bt709_share_of_0_8() {
    let red = |rgb| {
        saturated_red(
            PhotometricModel::Pq,
            10,
            Range::Narrow,
            Primaries::Bt2020,
            rgb,
        )
    };
    // Own 0.67230, BT.709 0.79803.
    assert!(!red([340, 250, 250]));
    // Own 0.67539, BT.709 0.80139.
    assert!(red([341, 250, 250]));
    // With more green than blue: own 0.67446 and 0.67735, BT.709 0.79829
    // and 0.80153.
    assert!(!red([377, 300, 250]));
    assert!(red([378, 300, 250]));
    // With green light alone beside the red: BT.709 0.79813 and 0.80170.
    assert!(!red([351, 300, 64]));
    assert!(red([352, 300, 64]));
    // With blue light alone: BT.709 0.79894 and 0.80198.
    assert!(!red([348, 64, 300]));
    assert!(red([349, 64, 300]));
    // Closer to the limit, BT.709 0.79997 and 0.80001: the first is a
    // saturated red with 100 units more in the matrix entry that takes green
    // or blue light to red, and the second none with 100 units less.
    assert!(!red([345, 250, 257]));
    assert!(red([358, 250, 276]));
}

#[test]
fn a_display_p3_red_is_saturated_from_a_bt709_share_of_0_8() {
    let red = |rgb| {
        saturated_red(
            PhotometricModel::Srgb,
            8,
            Range::Full,
            Primaries::P3D65,
            rgb,
        )
    };
    // Own 0.74072, BT.709 0.79852.
    assert!(!red([139, 60, 60]));
    // Own 0.74371, BT.709 0.80162.
    assert!(red([140, 60, 60]));
    // Own 0.73972 and 0.74234, BT.709 0.79955 and 0.80228.
    assert!(!red([161, 80, 60]));
    assert!(red([162, 80, 60]));
    // With far more green than blue: BT.709 0.79981 and 0.80249.
    assert!(!red([168, 100, 30]));
    assert!(red([169, 100, 30]));
    // With far more blue than green: BT.709 0.79820 and 0.80070.
    assert!(!red([172, 30, 100]));
    assert!(red([173, 30, 100]));
}

/// The BT.709 light of cinema-white P3 keeps the white of the content:
/// no adaptation to D65, as for its chromaticity (ADR 0278).
#[test]
fn a_cinema_white_p3_red_is_saturated_from_a_bt709_share_of_0_8() {
    let red = |model, bits, range, rgb| saturated_red(model, bits, range, Primaries::P3Cinema, rgb);
    // Own 0.74957, BT.709 0.79969.
    assert!(!red(PhotometricModel::Srgb, 8, Range::Full, [142, 60, 60]));
    // Own 0.75244, BT.709 0.80273.
    assert!(red(PhotometricModel::Srgb, 8, Range::Full, [143, 60, 60]));
    // Own 0.74919 and 0.75009, BT.709 0.79928 and 0.80024.
    let video = PhotometricModel::Bt1886;
    assert!(!red(video, 10, Range::Narrow, [561, 300, 300]));
    assert!(red(video, 10, Range::Narrow, [562, 300, 300]));
    // With far more green than blue: BT.709 0.79749 and 0.80007.
    assert!(!red(PhotometricModel::Srgb, 8, Range::Full, [176, 100, 30]));
    assert!(red(PhotometricModel::Srgb, 8, Range::Full, [177, 100, 30]));
    // With blue alone beside the red: BT.709 0.79834 and 0.80121.
    assert!(!red(PhotometricModel::Srgb, 8, Range::Full, [146, 0, 90]));
    assert!(red(PhotometricModel::Srgb, 8, Range::Full, [147, 0, 90]));
}

/// The 625-line primaries have BT.709's red and blue and a green that is
/// a little purer, so their reds reach a little further in BT.709 light.
#[test]
fn a_625_line_red_is_saturated_from_a_bt709_share_of_0_8() {
    let red = |model, rgb| saturated_red(model, 8, Range::Narrow, Primaries::Bt601Line625, rgb);
    // Own 0.79293, BT.709 0.79802.
    assert!(!red(PhotometricModel::Bt1886, [168, 90, 70]));
    // Own 0.79550, BT.709 0.80057.
    assert!(red(PhotometricModel::Bt1886, [169, 90, 70]));
    // On Ofcom's table: own 0.79362 and 0.79562, BT.709 0.79886 and 0.80083.
    assert!(!red(PhotometricModel::OfcomTable, [189, 90, 70]));
    assert!(red(PhotometricModel::OfcomTable, [190, 90, 70]));
    // With far more green than blue: BT.709 0.79811 and 0.80021.
    assert!(!red(PhotometricModel::Bt1886, [201, 120, 40]));
    assert!(red(PhotometricModel::Bt1886, [202, 120, 40]));
    // With blue light alone beside the red: BT.709 0.79836 and 0.80071.
    assert!(!red(PhotometricModel::Bt1886, [179, 16, 110]));
    assert!(red(PhotometricModel::Bt1886, [180, 16, 110]));
}

/// The comparison is exact: a colour whose converted red is exactly four
/// times its converted green and blue together is a saturated red, and one
/// code value less of red is none.
#[test]
fn a_converted_red_share_of_exactly_four_fifths_is_a_saturated_red() {
    let red = |rgb| {
        saturated_red(
            PhotometricModel::Pq,
            16,
            Range::Full,
            Primaries::Bt601Line625,
            rgb,
        )
    };
    // Light 3,472, 858 and 29 in units of 1/65,536 cd/m2. With the matrix
    // to BT.709 light that is 235,084,996 of red, 56,229,888 of green and
    // 2,541,361 of blue, and 235,084,996 = 4 x (56,229,888 + 2,541,361).
    // The own share is 0.7965.
    assert!(red([3_101, 1_610, 261]));
    // Light 3,470 of red: 234,948,152, less than 4 x 58,771,249.
    assert!(!red([3_100, 1_610, 261]));
}

/// In 525-line light the BT.709 test is r >= 4.3380 g + 4.6625 b, so every
/// colour that passes it passes the own test r >= 4 g + 4 b already, and the
/// own share decides.
#[test]
fn a_525_line_red_is_saturated_from_an_own_share_of_0_8() {
    let red = |rgb| {
        saturated_red(
            PhotometricModel::Bt1886,
            8,
            Range::Narrow,
            Primaries::Bt601Line525,
            rgb,
        )
    };
    // Own 0.79803, BT.709 0.78210.
    assert!(!red([170, 90, 70]));
    // Own 0.80052, BT.709 0.78454.
    assert!(red([171, 90, 70]));
    // Own 0.79760 and 0.80128, BT.709 0.77954 and 0.78319.
    assert!(!red([120, 60, 60]));
    assert!(red([121, 60, 60]));
}
