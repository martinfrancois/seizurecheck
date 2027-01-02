//! The blocks with a transition for processors with AVX2, four at once.

use core::arch::x86_64::{
    __m256i, _mm256_castsi256_pd, _mm256_cmpeq_epi64, _mm256_movemask_pd, _mm256_or_si256,
    _mm256_setzero_si256,
};

use fearless_simd::prelude::*;
use fearless_simd::u64x4;

fearless_simd::kernel! {
    /// The form of [`super::marked_blocks`] for AVX2.
    pub(super) fn marked_blocks(avx2: Avx2, rise: &[u64], fall: &[u64]) -> u64 {
        let mut marked = 0;
        let (rise, last_rise) = rise.as_chunks::<4>();
        let (fall, last_fall) = fall.as_chunks::<4>();
        for (group, (rise, fall)) in rise.iter().zip(fall).enumerate() {
            let rise: __m256i = u64x4::from_slice(avx2, rise).into();
            let fall: __m256i = u64x4::from_slice(avx2, fall).into();
            let none = _mm256_cmpeq_epi64(_mm256_or_si256(rise, fall), _mm256_setzero_si256());
            let none = _mm256_movemask_pd(_mm256_castsi256_pd(none)).cast_unsigned();
            marked |= u64::from(none ^ 15) << (4 * group);
        }
        let first = 4 * rise.len();
        for (block, (&rise, &fall)) in last_rise.iter().zip(last_fall).enumerate() {
            marked |= u64::from(rise | fall != 0) << (first + block);
        }
        marked
    }
}
