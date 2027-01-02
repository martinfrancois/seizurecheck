//! The 16-bit word a pixel keeps after it has shown a saturated red.
//!
//! Two questions settle most later samples of such a pixel: whether its red share is still above
//! the lowest one since the red, and whether its colour is still within 1/5 of the red. The word
//! answers both without the pixel's colours. Bit 14 tells it from the word of a pixel that has
//! shown no red, bit 15 is the caller's. Below them lie an upper bound of the lowest share (6
//! bits) and the cell of the CIE 1976 diagram that holds the red (4 bits of `u'`, 4 of `v'`).
//!
//! The bounds are steps of the ratio of code values that
//! [`CodeSteps`](crate::photometry::CodeSteps) stores on BT.1886, see [`step_of`]. The first one is
//! a ratio of 0.5: few colours with a smaller red share are near a saturated red. Up to 0.95, where
//! most pixels have their lowest share, the steps are fine.

/// Marks the word of a pixel after a red.
pub(super) const AFTER_RED: u16 = 0x4000;
/// The bits of the cell.
pub(super) const CELL: u16 = 0x00FF;
/// No lowest share is known, or it is that of a red. No colour that is not a red is above it.
pub(super) const NO_LOWEST: u16 = 63;
/// What [`cell_of`] gives for a colour outside the cells, which no saturated red of BT.709 is.
pub(super) const NO_CELL: u16 = u16::MAX;
/// The first cell that is left out: with the bound [`NO_LOWEST`] it and the two above it make
/// words that mean something else.
const LEFT_OUT: u32 = 0xFD;
/// Bits of the cell, below those of the bound.
const CELL_BITS: u32 = 8;

/// In units of 1/4,096, the lowest `u'` and the lowest `v'` of the cells.
const FIRST: [u32; 2] = [1_247, 1_811];
/// In units of 1/4,096, the width and the height of a cell.
const SIZE: [u32; 2] = [38, 26];

/// The word for the bound `lowest` and a cell.
#[inline]
pub(super) const fn after_red(lowest: u16, cell: u16) -> u16 {
    AFTER_RED | (lowest << CELL_BITS) | cell
}

/// The bound in a word.
#[inline]
pub(super) const fn lowest_of(word: u16) -> u16 {
    (word >> CELL_BITS) & 0x3F
}

/// The step of the bound 0 in units of [`CodeSteps`](crate::photometry::CodeSteps), how much each
/// higher bound adds, and how much more each one above [`COARSE`] adds.
pub(super) const STEPS: [u16; 3] = [256 * 16, 5 * 16, 22 * 16];
/// The last bound a fine step above the one before.
pub(super) const COARSE: u16 = 46;

/// The step of a bound in units of [`CodeSteps`](crate::photometry::CodeSteps).
#[inline]
pub(super) const fn step_of(bound: u16) -> u16 {
    STEPS[0] + STEPS[1] * bound + STEPS[2] * bound.saturating_sub(COARSE)
}

/// For each bound the highest ratio of light it stands for, in units of 1/4,096 and rounded down:
/// the 2.4th power of the ratio of codes, `step / 2^13`.
pub(super) const HIGHEST_RATIO: [u16; 64] = {
    let mut ratios = [0_u16; 64];
    let mut k = 0;
    while k < 64 {
        let mut bit = 1_u16 << 15;
        while bit != 0 {
            let tried = ratios[k as usize] | bit;
            // `tried / 2^12 <= (step / 2^13)^(12 / 5)`, where every step is a multiple of 16.
            if (tried as u128).pow(5) << 48 <= (step_of(k) as u128 / 16).pow(12) {
                ratios[k as usize] = tried;
            }
            bit >>= 1;
        }
        k += 1;
    }
    ratios
};

/// The bound for each 1/512 of a ratio below 4.
const LOWEST: [u8; 2_049] = {
    let mut bounds = [0_u8; 2_049];
    let mut at = 0;
    let mut k = 0_u8;
    while at < bounds.len() {
        while (HIGHEST_RATIO[k as usize] as usize) < at * 8 {
            k += 1;
        }
        bounds[at] = k;
        at += 1;
    }
    bounds
};

/// The bound of the ratio `q / 4,096`, or [`NO_LOWEST`] from 4 on, where the share is a red's.
#[inline]
pub(super) fn lowest_from_ratio(q: u16) -> u16 {
    LOWEST
        .get(usize::from(q).div_ceil(8))
        .map_or(NO_LOWEST, |&bound| u16::from(bound))
}

/// The cell that holds the colour `(u / d, v / d)` with `d` below 2^18, or [`NO_CELL`].
#[inline]
#[expect(clippy::cast_possible_truncation, reason = "a cell has 8 bits")]
pub(super) const fn cell_of([u, v, d]: [u32; 3]) -> u16 {
    if d == 0 || (u << 12) < FIRST[0] * d || (v << 12) < FIRST[1] * d {
        return NO_CELL;
    }
    let column = ((u << 12) - FIRST[0] * d) / (SIZE[0] * d);
    let row = ((v << 12) - FIRST[1] * d) / (SIZE[1] * d);
    let cell = (column << 4) | row;
    if column > 15 || row > 15 || cell >= LEFT_OUT {
        return NO_CELL;
    }
    cell as u16
}

/// The middle of the cell in a word, in units of 1/2,048. The cell reaches less than 0.00563
/// from it.
#[inline]
pub(super) const fn cell_middle(word: u16) -> [u64; 2] {
    [
        ((2 * FIRST[0] + SIZE[0]) / 4) as u64 + (SIZE[0] / 2) as u64 * ((word >> 4) & 15) as u64,
        ((2 * FIRST[1] + SIZE[1]) / 4) as u64 + (SIZE[1] / 2) as u64 * (word & 15) as u64,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bound_is_never_below_the_ratio_it_is_made_from() {
        for q in 0..0x4000_u16 {
            let bound = lowest_from_ratio(q);
            assert!(bound < NO_LOWEST, "{q}");
            assert!(HIGHEST_RATIO[usize::from(bound)] >= q, "{q}");
            assert_eq!(lowest_of(after_red(bound, CELL)), bound, "{q}");
        }
        assert_eq!(lowest_from_ratio(0), 0);
        assert!(
            HIGHEST_RATIO[usize::from(NO_LOWEST)] > 0x4000,
            "above every colour but a red"
        );
        assert_eq!(lowest_from_ratio(0x7FFF), NO_LOWEST);
    }

    /// Goes through the saturated reds of BT.709 as light, in steps of 1/400 of the red.
    #[test]
    fn a_saturated_red_lies_in_its_cell() {
        let reach = 0.005_63_f64;
        for green in 0..=100_u32 {
            for blue in 0..=100 - green {
                let red = 400;
                let light =
                    |weights: [u32; 3]| weights[0] * red + weights[1] * green + weights[2] * blue;
                // The matrix of `bt709_uvd32`, two bits less so that the sum fits.
                let [u, v, d] =
                    [[422, 366, 185], [490, 1_648, 166], [937, 2_929, 1_053]].map(light);
                let cell = cell_of([u >> 3, v >> 3, d >> 3]);
                assert_ne!(cell, NO_CELL, "{green} {blue}");
                let middle = cell_middle(after_red(0, cell));
                #[expect(clippy::cast_precision_loss, reason = "the middle is below 2,048")]
                let [across, along] = [(u, middle[0]), (v, middle[1])]
                    .map(|(part, middle)| f64::from(part) / f64::from(d) - middle as f64 / 2_048.0);
                assert!(across.hypot(along) < reach + 0.000_1, "{green} {blue}");
            }
        }
        assert_eq!(cell_of([0, 0, 0]), NO_CELL);
        assert_eq!(cell_of([1, 1, 2]), NO_CELL);
    }

    #[test]
    fn a_cell_reaches_half_its_diagonal() {
        let half = f64::from(SIZE[0]).hypot(f64::from(SIZE[1])) / 2.0 / 4_096.0;
        assert!(half < 0.005_63, "{half}");
        for cell in 0..=CELL {
            let [u, v] = cell_middle(cell);
            #[expect(clippy::cast_possible_truncation, reason = "both are below 2,048")]
            let place = cell_of([u as u32, v as u32, 2_048]);
            let kept = u32::from(cell) < LEFT_OUT;
            assert_eq!(place, if kept { cell } else { NO_CELL });
        }
    }
}
