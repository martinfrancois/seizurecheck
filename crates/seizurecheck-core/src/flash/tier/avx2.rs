//! The strengths of a tile for processors with AVX2.

use core::arch::x86_64::{
    __m256i, _mm256_abs_epi32, _mm256_and_si256, _mm256_blendv_epi8, _mm256_cmpeq_epi32,
    _mm256_cmpeq_epi64, _mm256_cmpgt_epi32, _mm256_movemask_epi8, _mm256_packs_epi16,
    _mm256_packs_epi32, _mm256_permutevar8x32_epi32, _mm256_set1_epi32, _mm256_set1_epi64x,
    _mm256_setr_epi32, _mm256_setr_epi64x, _mm256_sub_epi32, _mm256_xor_si256,
};

use fearless_simd::prelude::*;
use fearless_simd::{Avx2, u32x8, u64x4};

use super::{
    BitSlicedStrengthBand, BitSlicedStrengthBlock, FrameNumber, WeakStarts, largest_u6,
    record_newly_strong_block,
};
use crate::flash::counting_bs::{BitSlicedBand, ge_u6};

/// What the detection and the counter say of a tile, one word for each block of 64 pixels.
#[derive(Clone, Copy)]
pub(super) struct TileWords<'a> {
    /// The place of the first block in the band.
    pub(super) first_block: usize,
    pub(super) rise: &'a [u64],
    pub(super) fall: &'a [u64],
    /// The blocks with a transition, when there are at most 64 blocks and they are known.
    pub(super) with_any: Option<u64>,
    pub(super) new_starts: &'a [u64],
    pub(super) paused_starts: &'a [u64],
    /// The transitions that are strong, when the detection has measured them.
    pub(super) strong: Option<&'a [u64]>,
}

/// The luminances of a tile, for the transitions that are measured here.
pub(super) struct TileLuminances<'a> {
    /// Where the newest run of each pixel started from. Empty when every transition of a run has
    /// the origin of the run.
    pub(super) before: &'a mut [u32],
    pub(super) origins: &'a [u32],
    pub(super) now: &'a [u32],
    /// The least difference that is strong.
    pub(super) least: u32,
}

/// The pixels of `mask` take their bits from `new`.
#[inline]
#[target_feature(enable = "avx2")]
fn replaced(old: __m256i, new: __m256i, mask: __m256i) -> __m256i {
    _mm256_xor_si256(old, _mm256_and_si256(_mm256_xor_si256(old, new), mask))
}

/// For each place, all ones where `number` has the bit of `bits`.
#[inline]
#[target_feature(enable = "avx2")]
fn planes_of(number: u32, bits: __m256i) -> __m256i {
    let number = _mm256_set1_epi64x(i64::from(number));
    _mm256_cmpeq_epi64(_mm256_and_si256(number, bits), bits)
}

/// The pixels whose luminances are at least `least` apart. None is over 2^30.
#[inline]
#[target_feature(enable = "avx2")]
fn apart(avx2: Avx2, one: &[u32; 64], other: &[u32; 64], least: u32) -> u64 {
    let below = _mm256_set1_epi32(least.wrapping_sub(1).cast_signed());
    let (one, other) = (one.as_chunks::<8>().0, other.as_chunks::<8>().0);
    let eight = |at: usize| {
        let one: __m256i = u32x8::from_slice(avx2, &one[at]).into();
        let other: __m256i = u32x8::from_slice(avx2, &other[at]).into();
        _mm256_cmpgt_epi32(_mm256_abs_epi32(_mm256_sub_epi32(one, other)), below)
    };
    let half = |at: usize| {
        let low = _mm256_packs_epi32(eight(at), eight(at + 1));
        let high = _mm256_packs_epi32(eight(at + 2), eight(at + 3));
        let order = _mm256_setr_epi32(0, 4, 1, 5, 2, 6, 3, 7);
        let bytes = _mm256_permutevar8x32_epi32(_mm256_packs_epi16(low, high), order);
        u64::from(_mm256_movemask_epi8(bytes).cast_unsigned())
    };
    half(0) | half(4) << 32
}

/// Copies the luminances of the pixels in `mask`.
#[inline]
#[target_feature(enable = "avx2")]
fn copy(avx2: Avx2, to: &mut [u32; 64], from: &[u32; 64], mask: u64) {
    let bits = _mm256_setr_epi32(1, 2, 4, 8, 16, 32, 64, 128);
    let parts = to
        .as_chunks_mut::<8>()
        .0
        .iter_mut()
        .zip(from.as_chunks::<8>().0);
    for ((to, from), mask) in parts.zip(mask.to_le_bytes()) {
        let mask = _mm256_and_si256(_mm256_set1_epi32(i32::from(mask)), bits);
        let mask = _mm256_cmpeq_epi32(mask, bits);
        let old: __m256i = u32x8::from_slice(avx2, to).into();
        let new: __m256i = u32x8::from_slice(avx2, from).into();
        u32x8::simd_from(avx2, _mm256_blendv_epi8(old, new, mask)).store_slice(to);
    }
}

/// [`WeakStarts::start`] with vectors.
#[inline]
#[target_feature(enable = "avx2")]
fn start_weak(
    avx2: Avx2,
    starts: &mut WeakStarts,
    pixels: u64,
    paused: u64,
    now: FrameNumber,
    band_epoch: FrameNumber,
) {
    if starts.epoch == 0 {
        starts.epoch = band_epoch;
    } else if now - starts.epoch >= 63 {
        starts.off = starts.counted_from(band_epoch);
        starts.epoch = band_epoch;
    }
    let number = now - starts.epoch + 1;
    let mask = _mm256_set1_epi64x(pixels.cast_signed());
    let (low, high) = starts.off.split_at_mut(4);
    let old: __m256i = u64x4::from_slice(avx2, low).into();
    let new = planes_of(number, _mm256_setr_epi64x(1, 2, 4, 8));
    u64x4::simd_from(avx2, replaced(old, new, mask)).store_slice(low);
    let old = [high[0], high[1], starts.after_pause, 0];
    let old: __m256i = u64x4::from_slice(avx2, &old).into();
    // The third place takes the pauses: no bit of a number.
    let new = planes_of(number, _mm256_setr_epi64x(16, 32, -1, -1));
    let paused = _mm256_setr_epi64x(0, 0, paused.cast_signed(), 0);
    let new = _mm256_xor_si256(new, paused);
    let mut words = [0; 4];
    u64x4::simd_from(avx2, replaced(old, new, mask)).store_slice(&mut words);
    [high[0], high[1], starts.after_pause, _] = words;
}

fearless_simd::kernel! {
    /// [`super::RunStrengths::record_tile_bs_simple`] with vectors.
    pub(super) fn record_tile<const HAS_UNDO: bool, const SAME_ORIGIN_RUN: bool>(
        avx2: Avx2,
        band: &mut BitSlicedStrengthBand,
        words: TileWords<'_>,
        luminances: TileLuminances<'_>,
        frame: (FrameNumber, [u64; 6]),
        counter: &BitSlicedBand,
        parent: Option<(&BitSlicedBand, &[u64])>,
    ) -> () {
        let (now, now_planes) = frame;
        let epoch = band.band_epoch;
        let first_block = words.first_block;
        let BitSlicedStrengthBand {
            blocks,
            undo,
            run_strong_nz,
            weak_starts,
            band_newest_strong: newest,
            ..
        } = band;
        let count = words.rise.len().min(words.fall.len());
        let blocks = &mut blocks[first_block..first_block + count];
        let weak_starts = &mut weak_starts[first_block..first_block + count];
        let TileLuminances { before, origins, now: light, least } = luminances;
        let before = before.as_chunks_mut::<64>().0;
        let origins = origins.as_chunks::<64>().0;
        let light = light.as_chunks::<64>().0;
        let now_low: __m256i = u64x4::from_slice(avx2, &now_planes[..4]).into();
        let [.., fifth, sixth] = now_planes.map(u64::cast_signed);
        for from in (0..count).step_by(64) {
            let to = count.min(from + 64);
            let mut left = words.with_any.filter(|_| count <= 64).unwrap_or_else(|| {
                let both = words.rise[from..to].iter().zip(&words.fall[from..to]);
                both.enumerate()
                    .map(|(block, (rise, fall))| u64::from(rise | fall != 0) << block)
                    .sum()
            });
            while left != 0 {
                let block = from + left.trailing_zeros() as usize;
                left &= left - 1;
                let place = first_block + block;
                let (word, bit) = (place / 64, 1_u64 << (place % 64));
                let starts = words.new_starts[block];
                let goes_on = (words.rise[block] | words.fall[block]) & !starts;
                let mut strong = words.strong.map_or(0, |strong| strong[block]);
                if SAME_ORIGIN_RUN && strong == 0 && run_strong_nz[word] & bit == 0 {
                    // No run of the block is strong or grows strong.
                    if starts != 0 {
                        let paused = words.paused_starts[block];
                        start_weak(avx2, &mut weak_starts[block], starts, paused, now, epoch);
                    }
                    continue;
                }
                let own = &mut blocks[block];
                let was_strong = own.run_strong;
                if !SAME_ORIGIN_RUN {
                    if words.strong.is_none() && starts != 0 {
                        strong = apart(avx2, &origins[block], &light[block], least);
                    }
                    strong &= starts;
                    let open = goes_on & !was_strong;
                    if open != 0 {
                        strong |= open & apart(avx2, &before[block], &light[block], least);
                    }
                }
                let strong_start = starts & strong;
                let weak_start = starts & !strong;
                let grows = goes_on & !was_strong & strong;
                let is_strong = was_strong & !starts | strong_start | grows;
                let mut kept = false;
                if strong_start != 0 {
                    if HAS_UNDO && own.off.iter().fold(0, |any, plane| any | plane) & strong_start != 0 {
                        undo.push(place, now, epoch, own);
                        kept = true;
                    }
                    let mask = _mm256_set1_epi64x(strong_start.cast_signed());
                    let paused = words.paused_starts[block].cast_signed();
                    let high = _mm256_setr_epi64x(fifth, sixth, paused, 0);
                    set(avx2, own, [now_low, high], mask);
                    *newest = now.max(*newest);
                }
                own.run_strong = is_strong;
                if is_strong == 0 {
                    run_strong_nz[word] &= !bit;
                } else {
                    run_strong_nz[word] |= bit;
                }
                if weak_start != 0 {
                    let paused = words.paused_starts[block];
                    start_weak(avx2, &mut weak_starts[block], weak_start, paused, now, epoch);
                    if !SAME_ORIGIN_RUN {
                        copy(avx2, &mut before[block], &origins[block], weak_start);
                    }
                }
                if grows != 0 {
                    let starts = &weak_starts[block];
                    let since = starts.counted_from(epoch);
                    let known = grows & ge_u6(&since, 1);
                    if known != 0 {
                        let low: __m256i = u64x4::from_slice(avx2, &since[..4]).into();
                        let paused = starts.after_pause.cast_signed();
                        let high = _mm256_setr_epi64x(since[4].cast_signed(), since[5].cast_signed(), paused, 0);
                        let differs = (0..6).fold(0, |differs, bit| differs | (own.off[bit] ^ since[bit]));
                        let write = known & differs;
                        if write != 0 {
                            if HAS_UNDO && !kept {
                                undo.push(place, now, epoch, own);
                                kept = true;
                            }
                            set(avx2, own, [low, high], _mm256_set1_epi64x(write.cast_signed()));
                            *newest = (*newest).max(epoch + largest_u6(&since, write) - 1);
                        }
                    }
                    if grows != known {
                        let grows = grows & !known;
                        record_newly_strong_block::<HAS_UNDO>(
                            own, grows, place, now, epoch, kept, newest, undo, counter, parent, starts,
                        );
                    }
                }
            }
        }
    }
}

/// The pixels of `mask` take the run that `new` holds: 6 planes of its start and the pauses.
#[inline]
#[target_feature(enable = "avx2")]
fn set(avx2: Avx2, own: &mut BitSlicedStrengthBlock, new: [__m256i; 2], mask: __m256i) {
    let (low, high) = own.off.split_at_mut(4);
    let old: __m256i = u64x4::from_slice(avx2, low).into();
    u64x4::simd_from(avx2, replaced(old, new[0], mask)).store_slice(low);
    let old = [high[0], high[1], own.after_pause, 0];
    let old: __m256i = u64x4::from_slice(avx2, &old).into();
    let mut words = [0; 4];
    u64x4::simd_from(avx2, replaced(old, new[1], mask)).store_slice(&mut words);
    [high[0], high[1], own.after_pause, _] = words;
}
