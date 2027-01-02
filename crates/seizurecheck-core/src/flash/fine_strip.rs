//! The test for a fine, balanced pattern on a strip of a band, a word of columns at a time.
//!
//! A strip is a few dozen columns of the rows of one band, with the columns and rows around them
//! that a block or a balance box can reach. Both directions are bits, one word for a row. The
//! pixels outside the picture are zero, so a box at its edge counts only what is in the picture,
//! and no block reaches over the edge.

#[cfg(target_arch = "x86_64")]
mod avx2;

use crate::bands::BAND_ROWS;
use crate::rule_set::BalanceLimit;

/// The rows a strip holds: those of a band and [`FIRST_ROW`] above and below it.
pub(super) const STRIP_ROWS: usize = BAND_ROWS + 2 * FIRST_ROW;

/// Where the first row of the band is in a strip.
pub(super) const FIRST_ROW: usize = 8;

/// The largest block and the largest box a strip has room for.
pub(super) const LARGEST_BLOCK: u32 = 8;
pub(super) const LARGEST_BOX: u32 = 16;

/// The transitions around a strip, bit by bit.
pub(super) struct Strip {
    pub(super) rising: [u64; STRIP_ROWS],
    pub(super) falling: [u64; STRIP_ROWS],
}

/// The columns on each side of a strip that a block and a box can reach.
#[inline]
pub(super) const fn margin(block: u32, balance_box: u32) -> usize {
    if block <= 5 && balance_box <= 9 { 4 } else { 8 }
}

/// Whether a rising and a falling transition can lie in one box, by the columns that hold them.
#[inline]
pub(super) fn can_meet(balance_box: u32, rising: u64, falling: u64) -> bool {
    let distance = balance_box as usize / 2;
    let mut near = rising;
    let mut done = 0;
    while done < distance {
        let step = (done + 1).min(distance - done);
        near |= (near << step) | (near >> step);
        done += step;
    }
    near & falling != 0
}

/// Marks in `dropped`, for each row of the band, the transitions that lie in no solid block and in
/// a balanced box. Bit 0 is the first column of the strip. Returns whether there is one.
///
/// The sizes of the common pictures get code of their own, in which the compiler knows them.
pub(super) fn dropped_in(
    [block, balance_box]: [u32; 2],
    balance: BalanceLimit,
    strip: &Strip,
    rows: usize,
    dropped: &mut [u64; BAND_ROWS],
) -> bool {
    match (block, balance_box) {
        // 1920 by 1080.
        (4, 6) => sized::<4, 6>(balance, strip, rows, dropped),
        // 1280 by 720.
        (3, 4) => sized::<3, 4>(balance, strip, rows, dropped),
        // 480 and 576 lines.
        (2, 3) => sized::<2, 3>(balance, strip, rows, dropped),
        // 360 lines.
        (2, 2) => sized::<2, 2>(balance, strip, rows, dropped),
        // 900 lines.
        (3, 5) => sized::<3, 5>(balance, strip, rows, dropped),
        // 2560 by 1440.
        (5, 9) => sized::<5, 9>(balance, strip, rows, dropped),
        // 3840 by 2160.
        (7, 13) => sized::<7, 13>(balance, strip, rows, dropped),
        _ => dropped_of(
            [block as usize, balance_box as usize],
            balance,
            strip,
            rows,
            dropped,
        ),
    }
}

#[inline(never)]
fn sized<const BLOCK: usize, const SIDE: usize>(
    balance: BalanceLimit,
    strip: &Strip,
    rows: usize,
    dropped: &mut [u64; BAND_ROWS],
) -> bool {
    #[cfg(target_arch = "x86_64")]
    if let Some(avx2) = crate::simd::avx2()
        && balance == BalanceLimit::share(1, 4)
    {
        return avx2::sized::<BLOCK, SIDE>(avx2, strip, rows, dropped);
    }
    dropped_of([BLOCK, SIDE], balance, strip, rows, dropped)
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "the sizes have to be constants inside each copy"
)]
fn dropped_of(
    [block, side]: [usize; 2],
    balance: BalanceLimit,
    strip: &Strip,
    rows: usize,
    dropped: &mut [u64; BAND_ROWS],
) -> bool {
    let Strip { rising, falling } = strip;
    let before = side / 2;
    #[expect(clippy::cast_possible_truncation, reason = "both are at most 16")]
    let margin = margin(block as u32, side as u32);
    let own = ((1_u64 << (64 - 2 * margin)) - 1) << margin;
    let Some(Candidates {
        near,
        of_both,
        first,
        last,
    }) = near_the_other(strip, own, side, rows)
    else {
        return false;
    };

    let mut solid = [0_u64; BAND_ROWS];
    for (plane, candidates) in [(rising, of_both[0]), (falling, of_both[1])] {
        if candidates != 0 {
            add_solid(plane, block, first, last, &mut solid);
        }
    }

    let mut any = false;
    for row in first..=last {
        let mut left = near[row - FIRST_ROW] & !solid[row - FIRST_ROW];
        let mut found = 0_u64;
        if left != 0 {
            let ups = sums(rising, row - before, side);
            let downs = sums(falling, row - before, side);
            while left != 0 {
                let bit = left.trailing_zeros() as usize;
                let from = bit - before;
                if balance.is_balanced(in_box(&ups, from, side), in_box(&downs, from, side)) {
                    found |= left.isolate_lowest_one();
                }
                left &= left - 1;
            }
        }
        dropped[row - FIRST_ROW] = found >> margin;
        any |= found != 0;
    }
    if any {
        dropped[..first - FIRST_ROW].fill(0);
        dropped[last + 1 - FIRST_ROW..].fill(0);
    }
    any
}

/// The transitions of a strip that have one of the other direction in reach of their box.
struct Candidates {
    /// Of both directions, for each row of the band.
    near: [u64; BAND_ROWS],
    /// Of the rising and of the falling direction, over all rows.
    of_both: [u64; 2],
    /// The first and the last row of the strip that hold one.
    first: usize,
    last: usize,
}

/// Finds them in the columns of `own`. A box in balance holds both directions, so no other
/// transition can be dropped.
#[inline(always)]
#[expect(clippy::inline_always, reason = "`side` is a constant of the caller")]
fn near_the_other(strip: &Strip, own: u64, side: usize, rows: usize) -> Option<Candidates> {
    let Strip { rising, falling } = strip;
    let before = side / 2;
    let after = side - before;
    let mut found = Candidates {
        near: [0; BAND_ROWS],
        of_both: [0; 2],
        first: STRIP_ROWS,
        last: 0,
    };
    for row in FIRST_ROW..FIRST_ROW + rows {
        let (up, down) = (rising[row] & own, falling[row] & own);
        if up | down == 0 {
            continue;
        }
        let in_reach = |plane: &[u64; STRIP_ROWS]| {
            let mut any = 0;
            for word in &plane[row - before..row + after] {
                any |= word;
            }
            // The margin holds what the shift to the left pushes out at the top.
            spread(any, side) >> (after - 1)
        };
        let up = if up == 0 { 0 } else { up & in_reach(falling) };
        let down = if down == 0 {
            0
        } else {
            down & in_reach(rising)
        };
        if up | down != 0 {
            found.near[row - FIRST_ROW] = up | down;
            found.of_both[0] |= up;
            found.of_both[1] |= down;
            found.first = found.first.min(row);
            found.last = row;
        }
    }
    (found.of_both != [0, 0]).then_some(found)
}

/// Each bit of `word` and the `width - 1` places above it.
#[inline(always)]
#[expect(clippy::inline_always, reason = "`width` is a constant of the caller")]
fn spread(mut word: u64, width: usize) -> u64 {
    let mut done = 1;
    while done < width {
        let step = done.min(width - done);
        word |= word << step;
        done += step;
    }
    word
}

/// The places from which `width` bits in a row are set.
#[inline(always)]
#[expect(clippy::inline_always, reason = "`width` is a constant of the caller")]
fn starts_of_runs(mut word: u64, width: usize) -> u64 {
    let mut done = 1;
    while done < width {
        let step = done.min(width - done);
        word &= word >> step;
        done += step;
    }
    word
}

/// Adds to `solid` the pixels of the rows from `first` to `last` that lie in a block of `block` by
/// `block` pixels that are all set.
#[inline(always)]
#[expect(clippy::inline_always, reason = "`block` is a constant of the caller")]
fn add_solid(
    plane: &[u64; STRIP_ROWS],
    block: usize,
    first: usize,
    last: usize,
    solid: &mut [u64; BAND_ROWS],
) {
    let mut runs = [0_u64; STRIP_ROWS];
    let mut any = 0;
    for row in first + 1 - block..last + block {
        runs[row] = starts_of_runs(plane[row], block);
        any |= runs[row];
    }
    if any == 0 {
        return;
    }
    let mut corners = [0_u64; STRIP_ROWS];
    for row in first + 1 - block..=last {
        let mut all = runs[row];
        for below in &runs[row + 1..row + block] {
            all &= below;
        }
        corners[row] = all;
    }
    for row in first..=last {
        let mut any = 0;
        for corner in &corners[row + 1 - block..=row] {
            any |= corner;
        }
        solid[row - FIRST_ROW] |= spread(any, block);
    }
}

/// How many of the `side` rows from `top` on are set in each column, as binary digits: bit `c` of
/// the word `d` is the digit `d` of the count of column `c`.
#[inline(always)]
#[expect(clippy::inline_always, reason = "`side` is a constant of the caller")]
fn sums(plane: &[u64; STRIP_ROWS], top: usize, side: usize) -> [u64; 5] {
    let mut digits = [0_u64; 5];
    let mut row = 0;
    while row < side {
        // Two rows and the lowest digit at a time, then the carry through the others.
        let one = plane[top + row];
        let two = if row + 1 < side {
            plane[top + row + 1]
        } else {
            0
        };
        let differ = digits[0] ^ one;
        let mut carry = (digits[0] & one) | (differ & two);
        digits[0] = differ ^ two;
        let mut digit = 1;
        // The rows so far have no more digits than this.
        while (row + 2) >> digit != 0 {
            let sum = digits[digit] ^ carry;
            carry &= digits[digit];
            digits[digit] = sum;
            digit += 1;
        }
        row += 2;
    }
    digits
}

/// The sum of the `side` columns from `from` on.
#[inline(always)]
#[expect(clippy::inline_always, reason = "`side` is a constant of the caller")]
fn in_box(digits: &[u64; 5], from: usize, side: usize) -> u32 {
    let mut sum = 0;
    let mut digit = 0;
    while side >> digit != 0 {
        sum += ones((digits[digit] >> from) & ((1 << side) - 1), side) << digit;
        digit += 1;
    }
    sum
}

/// How many of the lowest `side` bits of `word` are set. The others are clear.
///
/// A table, because x86-64 has no instruction for it that every machine knows.
#[inline(always)]
#[expect(clippy::inline_always, reason = "`side` is a constant of the caller")]
fn ones(mut word: u64, side: usize) -> u32 {
    let mut sum = 0;
    let mut done = 0;
    while done < side {
        sum += u32::from(ONES[(word & 63) as usize]);
        word >>= 6;
        done += 6;
    }
    sum
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a number of six bits has at most 6 of them set"
)]
const ONES: [u8; 64] = {
    let mut ones = [0_u8; 64];
    let mut number = 0_usize;
    while number < 64 {
        ones[number] = number.count_ones() as u8;
        number += 1;
    }
    ones
};

#[cfg(test)]
mod tests {
    use super::*;

    /// A strip of transitions in a band of `rows` rows and the `reach` rows around it: single pixels, runs and
    /// patches of one direction or of both.
    fn strip_of(seed: u64, rows: usize, reach: usize) -> Strip {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.wrapping_mul(0x2545_f491_4f6c_dd1d)
        };
        let mut strip = Strip {
            rising: [0; STRIP_ROWS],
            falling: [0; STRIP_ROWS],
        };
        let kind = next() % 6;
        let [mut up, mut down] = [next(), next()];
        // Columns beside the picture have none.
        let picture = u64::MAX << (next() % 3 * 4);
        // A band of fewer rows is the last one.
        let last = FIRST_ROW
            + if rows == BAND_ROWS {
                rows + reach
            } else {
                rows
            };
        for row in FIRST_ROW - reach..last {
            let [one, other, both] = [next(), next(), next()];
            match kind {
                0 => (up, down) = (one & other & both, one & !other & both),
                // One transition in 200 pixels, mostly of one direction.
                5 => {
                    let few = one & other & both & next() & next();
                    (up, down) = (few & next(), few & next() & next() & next());
                }
                1 => (up, down) = (one & other, one & !other),
                2 => {
                    let stripes = 0x3333_3333_3333_3333 << (row % 4);
                    (up, down) = (stripes & (one | other), !stripes & (one | both));
                }
                _ if one % 3 == 0 => {
                    up = (other | other << 1 | other << 2) & !down;
                    down = (both | both << 1) & !up;
                }
                _ => {}
            }
            strip.rising[row] = up & picture;
            strip.falling[row] = down & !up & picture;
        }
        strip
    }

    /// The form that the processor gets, for every size that has one of its own, against the plain one.
    #[test]
    fn a_strip_of_a_common_size_is_tested_as_by_the_plain_form() {
        let quarter = BalanceLimit::share(1, 4);
        let (mut some, mut none) = (0, 0);
        for [block, side] in [[4, 6], [3, 4], [2, 3], [2, 2], [3, 5], [5, 9], [7, 13]] {
            let reach = (block - 1).max(side / 2);
            for seed in 0..1_000 {
                for rows in [BAND_ROWS, 15, 8, 1] {
                    let strip = strip_of(seed, rows, reach);
                    let [mut expected, mut found] = [[u64::MAX; BAND_ROWS]; 2];
                    let any = dropped_of([block, side], quarter, &strip, rows, &mut expected);
                    #[expect(clippy::cast_possible_truncation, reason = "both are at most 16")]
                    let sizes = [block as u32, side as u32];
                    let name = format!("{sizes:?}, {rows} rows, {seed}");
                    assert_eq!(
                        dropped_in(sizes, quarter, &strip, rows, &mut found),
                        any,
                        "{name}"
                    );
                    if any {
                        assert_eq!(found[..rows], expected[..rows], "{name}");
                        some += 1;
                    } else {
                        none += 1;
                    }
                }
            }
        }
        assert!(some > 1_000 && none > 1_000, "{some} {none}");
    }
}
