//! Whether a colour is surely within 1/5 of a saturated red on the CIE 1976 diagram, told from the
//! code values of BT.1886.
//!
//! The light of BT.1886 is `x^2.4` for a code `x` above black, and the place of a colour on the
//! diagram depends only on the ratios of its three lights. So it depends only on the ratios `g / r`
//! and `b / r` of its codes. The colours near one red fill an area of these two ratios that has no
//! dents and that holds the ratios (0, 0) of pure red. Three straight lines cut out nearly all of it: a
//! colour is near where `m * g + n * b < 64 * r` holds for the `m` and `n` of each line. The red is known
//! by its cell ([`super::packed`]), and the two numbers of a line are sums of one number for the column
//! and one for the row of the cell.
//!
//! The numbers come from a search that kept each area inside of the true one and made the three
//! areas hold as many colours of real films as it could. That the lines are right needs no trust in
//! the search: a test goes through every colour and every red.

/// What the code of red is multiplied by.
pub(super) const UNIT: i16 = 64;

/// For each line the numbers for green and for blue: 16 for the columns of the cells and 16 for the
/// rows, to be added.
#[rustfmt::skip]
pub(super) const LIMITS: [[[[i8; 16]; 2]; 2]; 3] = [
    [
        [[24, 24, 24, 32, 38, 47, 51, 53, 57, 61, 65, 69, 73, 78, 79, 81], [17, -25, 14, 13, 10, 16, 9, 9, 8, 7, 6, 5, 5, 2, 2, 2]],
        [[15, 14, 9, -2, 1, -6, -2, 3, 5, 4, 4, 5, 3, 4, 10, 9], [-17, 23, -14, -14, -9, -20, -11, -11, -9, -9, -8, -5, -5, -1, -1, -3]],
    ],
    [
        [[-83, 7, 13, 6, 1, 21, 19, 26, 24, 34, 41, 43, 58, 57, 43, 73], [-31, 48, -88, 16, -36, 21, 15, 12, 8, 10, 7, 5, 2, -1, -1, 6]],
        [[94, 25, 22, 32, 40, 27, 33, 30, 37, 32, 30, 33, 23, 28, 48, 19], [21, -47, -19, -17, 123, -21, -15, -12, -8, -9, -5, -3, 1, 5, 5, -2]],
    ],
    [
        [[-12, -66, -51, -41, -33, -27, -27, -12, -12, -4, 0, 1, 8, 11, 3, 20], [-109, -7, 9, 1, 6, 1, -1, 0, -1, -1, -3, -1, -2, -5, -2, 0]],
        [[36, 81, 74, 70, 68, 67, 71, 65, 67, 66, 67, 69, 70, 70, 71, 72], [86, -10, -10, -9, -7, -6, -5, -4, -2, -1, 1, 2, 4, 8, 7, 6]],
    ],
];

#[cfg(test)]
#[expect(
    clippy::float_arithmetic,
    reason = "the test works out true places of colours, and no verdict depends on it"
)]
pub(super) mod tests {
    use super::*;
    use crate::colour::{Primaries, Range};
    use crate::flash::red::packed::{NO_CELL, after_red, cell_middle};
    use crate::flash::red::{encode_extreme_uv_bits, encode_extreme_uv_bt709_fast};
    use crate::frame::BitDepth;
    use crate::photometry::{Photometer, PhotometricModel};

    /// The numbers of each line for the cell in `word`.
    fn lines(word: u16) -> [[i16; 2]; LIMITS.len()] {
        let [column, row] = [(word >> 4) & 15, word & 15].map(usize::from);
        LIMITS.map(|line| {
            line.map(|[columns, rows]| i16::from(columns[column].wrapping_add(rows[row])))
        })
    }

    /// Whether the colour `above_black` is near the reds of the cell in `word`.
    pub(in crate::flash::red) fn near(above_black: [u8; 3], word: u16) -> bool {
        let [red, green, blue] = above_black.map(i16::from);
        lines(word)
            .into_iter()
            .all(|[a, b]| (a * green).saturating_add(b * blue) < UNIT * red)
    }

    fn apart(one: [f64; 2], other: [f64; 2]) -> f64 {
        (one[0] - other[0]).hypot(one[1] - other[1])
    }

    /// The points no straight line separates from the others.
    fn hull(mut points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
        points.sort_by(|one, other| one.partial_cmp(other).expect("no point is without a place"));
        let mut hull: Vec<[f64; 2]> = Vec::new();
        for backwards in [false, true] {
            let first = hull.len();
            for at in 0..points.len() {
                let point = points[if backwards { points.len() - 1 - at } else { at }];
                while let [.., one, two] = hull[first..] {
                    let turn = (two[0] - one[0]) * (point[1] - one[1])
                        - (two[1] - one[1]) * (point[0] - one[0]);
                    if turn > 0.0 {
                        break;
                    }
                    hull.pop();
                }
                hull.push(point);
            }
        }
        hull
    }

    /// Goes through every saturated red of 8 bits and, for the cell of each, through every green
    /// and blue with the lowest red that the lines let pass. A higher red lies on the way from there
    /// to pure red, so its distance from any red is at most the larger one of both ends, and pure red
    /// is among the colours.
    #[test]
    fn a_near_colour_is_within_a_fifth_of_every_red_of_the_cell() {
        for range in [Range::Narrow, Range::Full] {
            let photometer = Photometer::new(
                PhotometricModel::Bt1886,
                BitDepth::new(8).expect("a bit depth"),
                range,
                Primaries::Bt709,
            );
            let table: &[u32; 256] = photometer.table().try_into().expect("256 codes");
            let black = photometer.code_steps().expect("BT.1886 has steps").black;
            let uvd = photometer.uvd_matrix();
            // The true place, from the sums that `ChromaticityDistance::separates` compares.
            #[expect(clippy::cast_precision_loss, reason = "the sums are below 2^53")]
            let place = |code: [u8; 3]| {
                let [u, v, sum] = photometer.chroma8(code).map(|part| part as f64);
                [u / sum, v / sum]
            };
            let middle_of = |word: u16| {
                #[expect(clippy::cast_precision_loss, reason = "both are below 2,048")]
                cell_middle(word).map(|part| part as f64 / 2_048.0)
            };
            let mut reds = vec![Vec::new(); 256];
            let mut in_two_cells = 0;
            for code in every([black..=255, black..=150, black..=150]) {
                let [red, green, blue] = code.map(|code| table[usize::from(code)]);
                if red == 0 || red < 4 * (green + blue) {
                    continue;
                }
                // Either form may have stored the cell of a red that is not dark.
                let cells = [
                    encode_extreme_uv_bt709_fast(code, table),
                    encode_extreme_uv_bits(code, table, &uvd),
                ];
                in_two_cells += usize::from(cells[0] != cells[1]);
                for cell in cells.into_iter().filter(|&cell| cell != NO_CELL) {
                    let red = place(code);
                    assert!(apart(red, middle_of(after_red(0, cell))) < 0.01);
                    reds[usize::from(cell)].push(red);
                }
            }
            assert!(in_two_cells > 0, "both forms agree on every red");
            let mut farthest = 0.0_f64;
            for (cell, reds) in (0_u16..).zip(reds) {
                if reds.is_empty() {
                    continue;
                }
                let reds = hull(reds);
                let word = after_red(0, cell);
                let middle = middle_of(word);
                let lines = lines(word);
                for [_, green, blue] in every([0..=0, black..=255, black..=255]) {
                    let [g, b] = [green - black, blue - black].map(i32::from);
                    let bound = lines.map(|[a, b_]| i32::from(a) * g + i32::from(b_) * b);
                    let lowest = bound.into_iter().max().unwrap_or(0).max(-1) / i32::from(UNIT) + 1;
                    let Ok(above) = u8::try_from(lowest) else {
                        continue;
                    };
                    let Some(red) = black.checked_add(above) else {
                        continue;
                    };
                    assert!(near([above, green - black, blue - black], word));
                    let colour = place([red, green, blue]);
                    // No red of the cell is 0.01 from its middle.
                    if apart(colour, middle) > 0.19 {
                        for &red in &reds {
                            farthest = farthest.max(apart(colour, red));
                        }
                    }
                }
            }
            // The places are exact but for the rounding of `f64`.
            assert!(farthest < 0.2 - 1e-9, "{range:?}: {farthest}");
            assert!(farthest > 0.198, "{range:?}: {farthest} leaves room");
        }
    }

    fn every(codes: [core::ops::RangeInclusive<u8>; 3]) -> impl Iterator<Item = [u8; 3]> {
        let [reds, greens, blues] = codes;
        reds.flat_map(move |red| {
            let blues = blues.clone();
            greens
                .clone()
                .flat_map(move |green| blues.clone().map(move |blue| [red, green, blue]))
        })
    }
}
