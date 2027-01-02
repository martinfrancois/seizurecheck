//! Whether the red share of 64 pixels is surely above the stored one, for processors with AVX2.
//!
//! [`not_surely_above_64`] gives what the plain loop of `CodeSteps::not_surely_above_64` gives, 16 pixels at a
//! time in 16-bit numbers. A test compares both.

use core::arch::x86_64::{
    __m128i, __m256i, _mm_cmpeq_epi8, _mm_max_epu8, _mm_min_epu8, _mm_movemask_epi8, _mm_or_si128,
    _mm_set1_epi8, _mm_setzero_si128, _mm_subs_epu8, _mm256_add_epi16, _mm256_and_si256,
    _mm256_cmpgt_epi16, _mm256_cvtepu8_epi16, _mm256_max_epu16, _mm256_movemask_epi8,
    _mm256_mulhi_epu16, _mm256_mullo_epi16, _mm256_packs_epi16, _mm256_permute4x64_epi64,
    _mm256_set1_epi16, _mm256_slli_epi16,
};

use super::{CHORDS, COMPARED_BITS, MARGIN};

const _: () = assert!(COMPARED_BITS == 5);

/// One of the chords over the norm of green and blue, see [`CHORDS`].
#[inline]
#[target_feature(enable = "avx2")]
fn chord(larger: __m256i, smaller: __m256i, (m, n): (u16, u16)) -> __m256i {
    _mm256_add_epi16(
        _mm256_mullo_epi16(larger, _mm256_set1_epi16(m.cast_signed())),
        _mm256_mullo_epi16(smaller, _mm256_set1_epi16(n.cast_signed())),
    )
}

/// For each of 16 pixels whether its red share is surely above the stored one, as 16 bits that are all
/// set or all clear, and for each pixel as a byte whether it has no red light.
#[inline]
#[target_feature(enable = "avx2")]
fn sixteen(black: __m128i, [r, g, b]: [&[u8; 16]; 3], steps: &[u16; 16]) -> (__m256i, __m128i) {
    let above_black = |codes: &[u8; 16]| _mm_subs_epu8(bytemuck::cast(*codes), black);
    let (r, g, b) = (above_black(r), above_black(g), above_black(b));
    let larger = _mm256_cvtepu8_epi16(_mm_max_epu8(g, b));
    let smaller = _mm256_cvtepu8_epi16(_mm_min_epu8(g, b));
    // No chord exceeds 171 * 255, so all of this fits 16 bits without a sign.
    let norm = _mm256_max_epu16(
        _mm256_max_epu16(
            chord(larger, smaller, CHORDS[0]),
            chord(larger, smaller, CHORDS[1]),
        ),
        chord(larger, smaller, CHORDS[2]),
    );
    let steps = _mm256_and_si256(bytemuck::cast(*steps), _mm256_set1_epi16(0x3FFF));
    let bound = _mm256_mulhi_epu16(norm, _mm256_slli_epi16::<1>(steps));
    // The bound is below 2^15 and red with its 5 bits below 2^13: comparing with a sign is right.
    let compared = _mm256_slli_epi16::<5>(_mm256_cvtepu8_epi16(r));
    let above = _mm256_cmpgt_epi16(
        compared,
        _mm256_add_epi16(bound, _mm256_set1_epi16(MARGIN.cast_signed())),
    );
    (above, _mm_cmpeq_epi8(r, _mm_setzero_si128()))
}

fearless_simd::kernel!(
    /// The pixels whose red share is not surely above the one stored in `steps`, and whether every
    /// pixel has some red light, which is a code above `black`. Ignores bits 14 and 15 of a step.
    pub(super) fn not_surely_above_64(
        avx2: Avx2,
        black: u8,
        r: &[u8; 64],
        g: &[u8; 64],
        b: &[u8; 64],
        steps: &[u16; 64],
    ) -> (u64, bool) {
        let black = _mm_set1_epi8(black.cast_signed());
        let (r, g, b) = (
            r.as_chunks::<16>().0,
            g.as_chunks::<16>().0,
            b.as_chunks::<16>().0,
        );
        let steps = steps.as_chunks::<16>().0;
        let mut open = 0_u64;
        let mut without_red = _mm_setzero_si128();
        for half in 0..2 {
            let at = 2 * half;
            let (first, none_first) = sixteen(black, [&r[at], &g[at], &b[at]], &steps[at]);
            let (second, none_second) =
                sixteen(black, [&r[at + 1], &g[at + 1], &b[at + 1]], &steps[at + 1]);
            without_red = _mm_or_si128(without_red, _mm_or_si128(none_first, none_second));
            // Packing works within each half of a vector, which leaves the two middle quarters swapped.
            let above =
                _mm256_permute4x64_epi64::<0b11_01_10_00>(_mm256_packs_epi16(first, second));
            open |= u64::from(!_mm256_movemask_epi8(above).cast_unsigned()) << (32 * half);
        }
        (open, _mm_movemask_epi8(without_red) == 0)
    }
);
