//! The test for a fine, balanced pattern on a strip for processors with AVX2.
//!
//! A vector holds four rows of the strip, a word for each. How many transitions the box of each pixel holds is kept
//! in binary digits, one vector for a digit, so that the boxes of four rows are counted and compared at once.

use core::arch::x86_64::{
    __m256i, _mm256_and_si256, _mm256_andnot_si256, _mm256_or_si256, _mm256_set1_epi64x,
    _mm256_setzero_si256, _mm256_sllv_epi64, _mm256_srlv_epi64, _mm256_testz_si256,
    _mm256_xor_si256,
};

use fearless_simd::prelude::*;
use fearless_simd::{Avx2, u64x4};

use super::{FIRST_ROW, LARGEST_BOX, STRIP_ROWS, Strip, margin};
use crate::bands::BAND_ROWS;

/// The rows in a vector.
const ROWS: usize = 4;
/// The most binary digits of a number here: three times the pixels of two of the largest boxes.
const DIGITS: usize = 11;
const _: () = assert!(3 * 2 * LARGEST_BOX * LARGEST_BOX < 1 << DIGITS);

/// A number for each column of four rows, its lowest digit first.
type Number = [__m256i; DIGITS];

/// Four rows from `first` on.
#[inline]
#[target_feature(enable = "avx2")]
fn four(avx2: Avx2, rows: &[u64; STRIP_ROWS], first: usize) -> __m256i {
    u64x4::from_slice(avx2, &rows[first..][..ROWS]).into()
}

/// Each row with its columns `by` places lower.
#[inline]
#[target_feature(enable = "avx2")]
fn lower(columns: __m256i, by: usize) -> __m256i {
    _mm256_srlv_epi64(columns, _mm256_set1_epi64x(by.cast_signed() as i64))
}

/// Each row with its columns `by` places higher.
#[inline]
#[target_feature(enable = "avx2")]
fn higher(columns: __m256i, by: usize) -> __m256i {
    _mm256_sllv_epi64(columns, _mm256_set1_epi64x(by.cast_signed() as i64))
}

/// Whether no column is set.
#[inline]
#[target_feature(enable = "avx2")]
fn none(columns: __m256i) -> bool {
    _mm256_testz_si256(columns, columns) == 1
}

/// Each column that is set and the `width - 1` ones above it.
#[inline]
#[target_feature(enable = "avx2")]
fn spread(mut columns: __m256i, width: usize) -> __m256i {
    let mut done = 1;
    while done < width {
        let step = done.min(width - done);
        columns = _mm256_or_si256(columns, higher(columns, step));
        done += step;
    }
    columns
}

/// The columns of four rows from which a box reaches one that is set in `plane`. The box holds `SIDE` rows, for the
/// first of the four from `top` on.
#[inline]
#[target_feature(enable = "avx2")]
fn in_reach<const SIDE: usize>(avx2: Avx2, plane: &[u64; STRIP_ROWS], top: usize) -> __m256i {
    let mut any = four(avx2, plane, top);
    for row in 1..SIDE {
        any = _mm256_or_si256(any, four(avx2, plane, top + row));
    }
    // The margin holds what the shift to the higher columns pushes out.
    lower(spread(any, SIDE), SIDE - SIDE / 2 - 1)
}

/// How many binary digits the numbers up to `largest` have.
const fn digits(largest: usize) -> usize {
    largest.ilog2() as usize + 1
}

/// The sum of two numbers, which has at most `digits` digits.
#[inline]
#[target_feature(enable = "avx2")]
fn sum(one: &Number, other: &Number, digits: usize) -> Number {
    let mut sum = [_mm256_setzero_si256(); DIGITS];
    let mut carry = _mm256_setzero_si256();
    for ((sum, &one), &other) in sum.iter_mut().zip(one).zip(other).take(digits) {
        let differ = _mm256_xor_si256(one, other);
        *sum = _mm256_xor_si256(differ, carry);
        carry = _mm256_or_si256(
            _mm256_and_si256(one, other),
            _mm256_and_si256(differ, carry),
        );
    }
    sum
}

/// How many of the `SIDE` rows from a row on are set in each column, for the four rows from `top` on.
#[inline]
#[target_feature(enable = "avx2")]
fn in_columns<const SIDE: usize>(avx2: Avx2, plane: &[u64; STRIP_ROWS], top: usize) -> Number {
    let mut number = [_mm256_setzero_si256(); DIGITS];
    let mut row = 0;
    while row < SIDE {
        // Two rows and the lowest digit at a time, then the carry through the others.
        let one = four(avx2, plane, top + row);
        let two = if row + 1 < SIDE {
            four(avx2, plane, top + row + 1)
        } else {
            _mm256_setzero_si256()
        };
        let differ = _mm256_xor_si256(number[0], one);
        let mut carry = _mm256_or_si256(
            _mm256_and_si256(number[0], one),
            _mm256_and_si256(differ, two),
        );
        number[0] = _mm256_xor_si256(differ, two);
        // The rows so far have no more digits than this.
        for digit in &mut number[1..digits(row + 2)] {
            let sum = _mm256_xor_si256(*digit, carry);
            carry = _mm256_and_si256(*digit, carry);
            *digit = sum;
        }
        row += 2;
    }
    number
}

/// A number for each column and that of the column `by` places higher added up, with at most `digits` digits.
#[inline]
#[target_feature(enable = "avx2")]
fn with_higher(number: &Number, higher: &Number, by: usize, digits: usize) -> Number {
    let mut moved = *higher;
    for digit in &mut moved[..digits] {
        *digit = lower(*digit, by);
    }
    sum(number, &moved, digits)
}

/// How many transitions the box of `SIDE` by `SIDE` pixels from each column on holds, for the four rows from `top` on.
///
/// The steps are written one after the other, so that the compiler knows the digits of each.
#[inline]
#[target_feature(enable = "avx2")]
fn in_boxes<const SIDE: usize>(avx2: Avx2, plane: &[u64; STRIP_ROWS], top: usize) -> Number {
    let one = in_columns::<SIDE>(avx2, plane, top);
    let two = with_higher(&one, &one, 1, digits(2 * SIDE));
    let (mut number, mut done) = (two, 2);
    let mut four = two;
    if SIDE >= 4 {
        four = with_higher(&two, &two, 2, digits(4 * SIDE));
        (number, done) = (four, 4);
    }
    if SIDE >= 8 {
        number = with_higher(&four, &four, 4, digits(8 * SIDE));
        done = 8;
    }
    if done == 8 && SIDE & 4 != 0 {
        number = with_higher(&number, &four, done, digits((done + 4) * SIDE));
        done += 4;
    }
    if done >= 4 && SIDE & 2 != 0 {
        number = with_higher(&number, &two, done, digits((done + 2) * SIDE));
        done += 2;
    }
    if SIDE & 1 != 0 {
        number = with_higher(&number, &one, done, digits((done + 1) * SIDE));
    }
    number
}

/// The columns where `rising` and `falling` differ by at most a quarter of their sum. Both have at most `digits`
/// digits.
#[inline]
#[target_feature(enable = "avx2")]
fn balanced(rising: &Number, falling: &Number, digits: usize) -> __m256i {
    // That is where three times the sum is at most eight times the smaller one.
    let both = sum(rising, falling, digits + 1);
    let mut twice = [_mm256_setzero_si256(); DIGITS];
    twice[1..].copy_from_slice(&both[..DIGITS - 1]);
    let thrice = sum(&both, &twice, digits + 3);
    let below = _mm256_or_si256(_mm256_or_si256(thrice[0], thrice[1]), thrice[2]);
    let more_than = |number: &Number| {
        let mut more = below;
        for (&digit, &of_number) in thrice[3..].iter().zip(number).take(digits) {
            let differ = _mm256_xor_si256(digit, of_number);
            more = _mm256_or_si256(
                _mm256_andnot_si256(of_number, digit),
                _mm256_andnot_si256(differ, more),
            );
        }
        more
    };
    let more = _mm256_or_si256(more_than(rising), more_than(falling));
    _mm256_xor_si256(more, _mm256_set1_epi64x(-1))
}

/// Adds to `solid`, the rows of the band, the transitions of one direction that lie in a square block of `BLOCK` a
/// side in which every pixel has one.
#[inline]
#[target_feature(enable = "avx2")]
fn add_solid<const BLOCK: usize>(
    avx2: Avx2,
    plane: &[u64; STRIP_ROWS],
    solid: &mut [__m256i; BAND_ROWS / ROWS],
) {
    // The columns from which `BLOCK` in a row are set.
    let mut runs = [0; STRIP_ROWS];
    let mut any = _mm256_setzero_si256();
    for (part, runs) in runs.as_chunks_mut::<ROWS>().0.iter_mut().enumerate() {
        let mut run = four(avx2, plane, ROWS * part);
        let mut done = 1;
        while done < BLOCK {
            let step = done.min(BLOCK - done);
            run = _mm256_and_si256(run, lower(run, step));
            done += step;
        }
        any = _mm256_or_si256(any, run);
        u64x4::simd_from(avx2, run).store_slice(runs);
    }
    if none(any) {
        return;
    }
    // The top left corners of the blocks, by their rows.
    let mut corners = [0; STRIP_ROWS];
    let first = (FIRST_ROW + 1 - BLOCK) / ROWS * ROWS;
    for top in (first..FIRST_ROW + BAND_ROWS).step_by(ROWS) {
        let mut corner = four(avx2, &runs, top);
        for row in 1..BLOCK {
            corner = _mm256_and_si256(corner, four(avx2, &runs, top + row));
        }
        u64x4::simd_from(avx2, corner).store_slice(&mut corners[top..][..ROWS]);
    }
    for (part, solid) in solid.iter_mut().enumerate() {
        let bottom = FIRST_ROW + ROWS * part;
        let mut any = four(avx2, &corners, bottom);
        for row in 1..BLOCK {
            any = _mm256_or_si256(any, four(avx2, &corners, bottom - row));
        }
        *solid = _mm256_or_si256(*solid, spread(any, BLOCK));
    }
}

fearless_simd::kernel! {
    /// [`super::dropped_of`] for a balance of a quarter. The rows of the strip after the band and those that a block
    /// or a box can reach have no transitions, so `rows` is only rounded up to whole vectors.
    pub(super) fn sized<const BLOCK: usize, const SIDE: usize>(
        avx2: Avx2,
        strip: &Strip,
        rows: usize,
        dropped: &mut [u64; BAND_ROWS],
    ) -> bool {
        let Strip { rising, falling } = strip;
        let zero = _mm256_setzero_si256();
        #[expect(clippy::cast_possible_truncation, reason = "both are at most 16")]
        let margin = margin(BLOCK as u32, SIDE as u32);
        let own = ((1_u64 << (64 - 2 * margin)) - 1) << margin;
        let own = _mm256_set1_epi64x(own.cast_signed());
        // A box in balance holds both directions, so only a transition with one of the other direction in reach can
        // be dropped.
        let mut near = [zero; BAND_ROWS / ROWS];
        let mut of_both = [zero; 2];
        for (near, first) in near.iter_mut().zip((FIRST_ROW..FIRST_ROW + rows).step_by(ROWS)) {
            let top = first - SIDE / 2;
            let up = _mm256_and_si256(four(avx2, rising, first), in_reach::<SIDE>(avx2, falling, top));
            let down = _mm256_and_si256(four(avx2, falling, first), in_reach::<SIDE>(avx2, rising, top));
            let (up, down) = (_mm256_and_si256(up, own), _mm256_and_si256(down, own));
            *near = _mm256_or_si256(up, down);
            of_both = [_mm256_or_si256(of_both[0], up), _mm256_or_si256(of_both[1], down)];
        }
        if none(_mm256_or_si256(of_both[0], of_both[1])) {
            return false;
        }
        let mut solid = [zero; BAND_ROWS / ROWS];
        for (plane, near) in [rising, falling].into_iter().zip(of_both) {
            if !none(near) {
                add_solid::<BLOCK>(avx2, plane, &mut solid);
            }
        }
        let mut any = zero;
        let parts = dropped.as_chunks_mut::<ROWS>().0.iter_mut().zip(near).zip(solid);
        for (part, ((dropped, near), solid)) in parts.enumerate() {
            let left = _mm256_andnot_si256(solid, near);
            let mut found = left;
            if !none(left) {
                let top = FIRST_ROW + ROWS * part - SIDE / 2;
                let up = in_boxes::<SIDE>(avx2, rising, top);
                let down = in_boxes::<SIDE>(avx2, falling, top);
                let balanced = balanced(&up, &down, digits(SIDE * SIDE));
                found = _mm256_and_si256(left, higher(balanced, SIDE / 2));
                any = _mm256_or_si256(any, found);
            }
            u64x4::simd_from(avx2, lower(found, margin)).store_slice(dropped);
        }
        !none(any)
    }
}
