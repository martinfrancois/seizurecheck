//! The counts of the cells for processors with AVX2, 256 pixels at once.

use core::arch::x86_64::{
    __m256i, _mm256_add_epi8, _mm256_add_epi64, _mm256_and_si256, _mm256_cmpeq_epi8,
    _mm256_movemask_epi8, _mm256_sad_epu8, _mm256_set1_epi8, _mm256_setr_epi8,
    _mm256_setzero_si256, _mm256_shuffle_epi8, _mm256_srli_epi16,
};

use fearless_simd::prelude::*;
use fearless_simd::{u8x32, u64x4};

use super::{CELL, ones_of_each_byte};

/// The words that are counted at once.
const WORDS: usize = 4;

/// The number of ones in each byte.
#[inline]
#[target_feature(enable = "avx2")]
fn ones(bytes: __m256i) -> __m256i {
    #[rustfmt::skip]
    let of_half = _mm256_setr_epi8(
        0, 1, 1, 2, 1, 2, 2, 3, 1, 2, 2, 3, 2, 3, 3, 4,
        0, 1, 1, 2, 1, 2, 2, 3, 1, 2, 2, 3, 2, 3, 3, 4,
    );
    let half = _mm256_set1_epi8(0x0f);
    let low = _mm256_and_si256(bytes, half);
    let high = _mm256_and_si256(_mm256_srli_epi16::<4>(bytes), half);
    _mm256_add_epi8(
        _mm256_shuffle_epi8(of_half, low),
        _mm256_shuffle_epi8(of_half, high),
    )
}

fearless_simd::kernel! {
    /// Adds the pixels of up to [`CELL`] rows in the same row of cells to `cells` and returns how many they are.
    /// Each row is `words` words long, one after the other in `rows`.
    pub(super) fn add_rows(avx2: Avx2, rows: &[u64], words: usize, cells: &mut [u8]) -> u64 {
        debug_assert!(rows.len() <= CELL * words);
        let cells = &mut cells[..words * 8];
        let mut total = _mm256_setzero_si256();
        let whole = words / WORDS * WORDS;
        for (word, cells) in (0..whole).step_by(WORDS).zip(cells.as_chunks_mut::<32>().0) {
            let mut added = _mm256_setzero_si256();
            for row in rows.chunks_exact(words) {
                let row = u64x4::from_slice(avx2, &row[word..word + WORDS]);
                added = _mm256_add_epi8(added, ones(row.into()));
            }
            total = _mm256_add_epi64(total, _mm256_sad_epu8(added, _mm256_setzero_si256()));
            let now: __m256i = u8x32::from_slice(avx2, cells).into();
            u8x32::simd_from(avx2, _mm256_add_epi8(now, added)).store_slice(cells);
        }
        let mut totals = [0; 4];
        u64x4::simd_from(avx2, total).store_slice(&mut totals);
        let mut total: u64 = totals.iter().sum();
        for (word, cells) in (whole..words).zip(cells[whole * 8..].as_chunks_mut::<8>().0) {
            let mut added = 0;
            for &row in rows.iter().skip(word).step_by(words) {
                added += ones_of_each_byte(row);
                total += u64::from(row.count_ones());
            }
            *cells = (u64::from_le_bytes(*cells) + added).to_le_bytes();
        }
        total
    }
}

fearless_simd::kernel! {
    /// Notes in `bits` which of `cells` are not 0.
    pub(super) fn with_pixels(avx2: Avx2, cells: &[u8], bits: &mut [u64]) {
        let none = |cells: __m256i| {
            let none = _mm256_cmpeq_epi8(cells, _mm256_setzero_si256());
            u64::from(_mm256_movemask_epi8(none).cast_unsigned())
        };
        for (cells, bits) in cells.chunks(64).zip(bits) {
            let mut room = [0; 64];
            let cells = if let Some(cells) = cells.as_array() {
                cells
            } else {
                room[..cells.len()].copy_from_slice(cells);
                &room
            };
            let (low, high) = cells.split_at(32);
            let low = none(u8x32::from_slice(avx2, low).into());
            let high = none(u8x32::from_slice(avx2, high).into());
            *bits = !(low | high << 32);
        }
    }
}
