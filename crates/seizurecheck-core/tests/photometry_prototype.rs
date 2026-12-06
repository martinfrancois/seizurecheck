//! Cross-check against the Python prototype of the analysis model.
//!
//! The prototype measured Trace's test media in 64-bit floats and agreed with
//! 137 of 138 expected results for the broadcast standards. The fixture holds
//! its photometry for 1,000 sRGB colours. seizurecheck-core must give the same
//! numbers within the resolution of its integers.

use seizurecheck_core::colour::{Primaries, Range};
use seizurecheck_core::frame::BitDepth;
use seizurecheck_core::photometry::{Photometer, PhotometricModel};

const FIXTURE: &str = include_str!("fixtures/prototype_srgb_8bit.csv");

/// One unit of luminance in cd/m2 and of chromaticity on the u'v' diagram.
const UNIT: f64 = 1.0 / 65_536.0;

/// The integer weights 13,933, 46,871 and 4,732 differ from 0.2126, 0.7152
/// and 0.0722 by up to 5.3 millionths of white, which is 70 units at
/// 200 cd/m2. Rounding of the table entries and of the sum adds 1.
const LUMINANCE_TOLERANCE_UNITS: f64 = 71.0;

/// The prototype weights luminance with the seven-decimal row of the matrix
/// that WCAG prints for chromaticity: 0.2126729, 0.7151522 and 0.0721750.
/// seizurecheck-core uses the four-decimal weights of WCAG's definition of
/// relative luminance. The two differ most for pure red, by 0.0000729 of
/// 200 cd/m2, which is 0.0146 cd/m2 or 956 units.
const PROTOTYPE_LUMINANCE_TOLERANCE_UNITS: f64 = 957.0;

/// The integer matrix rounds each entry to 1/65,536 and each coordinate to a
/// whole unit. The largest difference on the fixture is 0.64 units.
const CHROMATICITY_TOLERANCE_UNITS: f64 = 1.0;

/// The one colour without light.
const BLACK: [u16; 3] = [0, 0, 0];

/// The red share the fixture's rows are compared at: a saturated red has at
/// least this share (ISO 9241-391 Annex C, 2014 draft).
const SATURATED_RED_SHARE: f64 = 0.8;

struct Row {
    rgb: [u16; 3],
    luminance: f64,
    u: f64,
    v: f64,
    share: f64,
    luminance_four_decimals: f64,
}

fn rows() -> Vec<Row> {
    FIXTURE
        .lines()
        .filter(|line| line.starts_with(|first: char| first.is_ascii_digit()))
        .map(parse_row)
        .collect()
}

fn parse_row(line: &str) -> Row {
    let fields: Vec<&str> = line.split(',').collect();
    let code = |index: usize| fields[index].parse().expect("a code value");
    let number = |index: usize| fields[index].parse().expect("a number");
    Row {
        rgb: [code(0), code(1), code(2)],
        luminance: number(3),
        u: number(4),
        v: number(5),
        share: number(6),
        luminance_four_decimals: number(7),
    }
}

fn srgb() -> Photometer {
    let bit_depth = BitDepth::new(8).expect("a supported bit depth");
    Photometer::new(
        PhotometricModel::Srgb,
        bit_depth,
        Range::Full,
        Primaries::Bt709,
    )
}

fn units(value: f64) -> f64 {
    value / UNIT
}

#[test]
fn the_fixture_holds_a_thousand_colours() {
    assert_eq!(rows().len(), 1000);
}

#[test]
fn luminance_matches_the_wcag_weights_on_the_prototypes_linear_values() {
    let photometer = srgb();

    for row in rows() {
        let measured = f64::from(photometer.measure(row.rgb).luminance);
        let difference = (measured - units(row.luminance_four_decimals)).abs();

        assert!(
            difference <= LUMINANCE_TOLERANCE_UNITS,
            "{:?} is {difference} units off",
            row.rgb
        );
    }
}

#[test]
fn luminance_of_a_grey_matches_the_prototype_within_two_units() {
    let photometer = srgb();

    for row in rows()
        .iter()
        .filter(|row| row.rgb[0] == row.rgb[1] && row.rgb[1] == row.rgb[2])
    {
        let measured = f64::from(photometer.measure(row.rgb).luminance);
        let difference = (measured - units(row.luminance)).abs();

        assert!(difference <= 2.0, "{:?} is {difference} units off", row.rgb);
    }
}

#[test]
fn luminance_of_any_colour_matches_the_prototype_within_its_other_weights() {
    let photometer = srgb();

    for row in rows() {
        let measured = f64::from(photometer.measure(row.rgb).luminance);
        let difference = (measured - units(row.luminance)).abs();

        assert!(
            difference <= PROTOTYPE_LUMINANCE_TOLERANCE_UNITS,
            "{:?} is {difference} units off",
            row.rgb
        );
    }
}

#[test]
fn chromaticity_matches_the_prototype() {
    let photometer = srgb();

    for row in rows().iter().filter(|row| row.rgb != BLACK) {
        let measured = photometer
            .measure(row.rgb)
            .chromaticity
            .expect("the colour has light");
        let u_difference = (f64::from(measured.u) - units(row.u)).abs();
        let v_difference = (f64::from(measured.v) - units(row.v)).abs();

        assert!(
            u_difference <= CHROMATICITY_TOLERANCE_UNITS
                && v_difference <= CHROMATICITY_TOLERANCE_UNITS,
            "{:?} is {u_difference} and {v_difference} units off",
            row.rgb
        );
    }
}

/// The prototype gave black the chromaticity of white. The analysis model
/// gives it none, so that a change between a saturated red and black counts.
#[test]
fn black_has_no_chromaticity_where_the_prototype_used_white() {
    let black = rows()
        .into_iter()
        .find(|row| row.rgb == BLACK)
        .expect("the fixture holds black");

    assert!((black.u - 0.19783).abs() < UNIT && (black.v - 0.46832).abs() < UNIT);
    assert_eq!(srgb().measure(BLACK).chromaticity, None);
}

#[test]
fn the_saturated_red_flag_matches_the_prototypes_red_share() {
    let photometer = srgb();

    for row in rows() {
        assert_eq!(
            photometer.measure(row.rgb).saturated_red,
            row.share >= SATURATED_RED_SHARE,
            "{:?} has a red share of {}",
            row.rgb,
            row.share
        );
    }
}
