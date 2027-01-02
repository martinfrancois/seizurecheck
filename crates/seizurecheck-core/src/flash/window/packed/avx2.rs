//! The loops over the columns of a window for processors with AVX2.

use core::arch::x86_64::{
    __m256i, _mm256_add_epi8, _mm256_add_epi16, _mm256_add_epi32, _mm256_and_si256,
    _mm256_castsi256_ps, _mm256_cmpeq_epi16, _mm256_cmpgt_epi32, _mm256_cvtepu16_epi32,
    _mm256_movemask_ps, _mm256_permute2x128_si256, _mm256_permutevar8x32_epi32, _mm256_set1_epi8,
    _mm256_set1_epi16, _mm256_set1_epi32, _mm256_set1_epi64x, _mm256_setr_epi16,
    _mm256_shuffle_epi8, _mm256_shuffle_epi32, _mm256_slli_si256, _mm256_sub_epi16,
    _mm256_sub_epi32,
};

use fearless_simd::prelude::*;
use fearless_simd::{Avx2, u16x8, u16x16};

use super::{PackedCover, Places, WORD};

fearless_simd::kernel! {
    /// [`PackedCover::slide`] with vectors.
    pub(super) fn slide(
        avx2: Avx2,
        cover: &mut PackedCover,
        set: &[u64],
        width: usize,
        enough: u32,
    ) -> bool {
        cover.slide(
            set,
            width,
            enough,
            |columns, added, taken| change(avx2, columns, added, taken),
            |places, word| test(avx2, places, word),
        )
    }
}

/// [`super::change`] for 16 columns at once.
#[inline]
#[target_feature(enable = "avx2")]
fn change(avx2: Avx2, columns: &mut [u16; WORD], added: u64, taken: u64) {
    let bits = _mm256_setr_epi16(
        1,
        2,
        4,
        8,
        16,
        32,
        64,
        128,
        256,
        512,
        1024,
        2048,
        4096,
        8192,
        16384,
        i16::MIN,
    );
    let (added, taken) = (added.cast_signed(), taken.cast_signed());
    let (added, taken) = (_mm256_set1_epi64x(added), _mm256_set1_epi64x(taken));
    // The bytes of the first quarter of a word, for every column.
    let mut quarter = _mm256_set1_epi16(0x0100);
    for columns in columns.as_chunks_mut::<16>().0 {
        // -1 in the columns whose pixel is set.
        let set = |pixels| {
            let pixels = _mm256_and_si256(_mm256_shuffle_epi8(pixels, quarter), bits);
            _mm256_cmpeq_epi16(pixels, bits)
        };
        let change = _mm256_sub_epi16(set(taken), set(added));
        let now: __m256i = u16x16::from_slice(avx2, columns).into();
        u16x16::simd_from(avx2, _mm256_add_epi16(now, change)).store_slice(columns);
        quarter = _mm256_add_epi8(quarter, _mm256_set1_epi8(2));
    }
}

/// [`super::test`] for 8 windows at once.
#[inline]
#[target_feature(enable = "avx2")]
fn test(avx2: Avx2, places: &Places<'_, u16>, word: usize) -> u64 {
    let first = word * WORD;
    let leave = &places.in_columns[first..][..WORD];
    // Where the windows end after the last column, the columns without a pixel stand in for the missing ones.
    let mut room = [0; WORD];
    let come = &places.in_columns[first + places.width..];
    let come = if let Some(come) = come.first_chunk() {
        come
    } else {
        room[..come.len()].copy_from_slice(come);
        &room
    };
    let fewer = _mm256_set1_epi32(places.enough.cast_signed().wrapping_sub(1));
    // How many pixels the window before the 8 holds, and the changes up to it.
    let mut before = _mm256_set1_epi32(places.first_count(word).cast_signed());
    let mut passed = 0;
    for (part, (leave, come)) in leave
        .as_chunks::<8>()
        .0
        .iter()
        .zip(come.as_chunks::<8>().0)
        .enumerate()
    {
        let wide =
            |columns: &[u16; 8]| _mm256_cvtepu16_epi32(u16x8::from_slice(avx2, columns).into());
        let changes = _mm256_sub_epi32(wide(come), wide(leave));
        let pairs = _mm256_add_epi32(changes, _mm256_slli_si256::<4>(changes));
        let fours = _mm256_add_epi32(pairs, _mm256_slli_si256::<8>(pairs));
        let low = _mm256_permute2x128_si256::<0x08>(fours, fours);
        let after = _mm256_add_epi32(fours, _mm256_shuffle_epi32::<0xff>(low));
        let after = _mm256_add_epi32(after, before);
        // The count of a window holds the changes up to the one before it.
        let last = _mm256_permutevar8x32_epi32(after, _mm256_set1_epi32(7));
        let counts = _mm256_sub_epi32(after, changes);
        let enough = _mm256_cmpgt_epi32(counts, fewer);
        let bits = _mm256_movemask_ps(_mm256_castsi256_ps(enough));
        passed |= u64::from(bits.cast_unsigned()) << (8 * part);
        before = last;
    }
    passed
}
