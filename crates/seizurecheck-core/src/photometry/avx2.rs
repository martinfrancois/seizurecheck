//! The luminance of a strip under two photometers, for processors with AVX2.
//!
//! [`strip`] takes the steps of the plain form of the strip. A block of 64 pixels whose four quarters
//! all changed, which is nearly every block of a film, goes to [`changed_blocks`] instead: it measures
//! such blocks one after the other without those steps and leaves the same values. The other blocks are
//! measured 16 pixels at a time by [`measure_16`], which gives what `measure_16_plain` gives.
//! [`widen_ranges`] and [`all_ranges_below`] take the ranges of four blocks at a time. The tests compare
//! each with its plain form.

use core::arch::x86_64::{
    __m128i, __m256i, _mm_add_epi64, _mm_blend_epi32, _mm_max_epu32, _mm_min_epu32,
    _mm_setzero_si128, _mm_shuffle_epi32, _mm_unpackhi_epi64, _mm_unpacklo_epi64, _mm256_adds_epu8,
    _mm256_and_si256, _mm256_blend_epi32, _mm256_castsi256_ps, _mm256_castsi256_si128,
    _mm256_cmpeq_epi8, _mm256_cmpeq_epi32, _mm256_extracti128_si256, _mm256_max_epu8,
    _mm256_max_epu32, _mm256_min_epu32, _mm256_movemask_epi8, _mm256_movemask_ps,
    _mm256_packus_epi32, _mm256_permute4x64_epi64, _mm256_set_m128i, _mm256_set1_epi8,
    _mm256_set1_epi16, _mm256_set1_epi64x, _mm256_setzero_si256, _mm256_slli_epi64,
    _mm256_srli_epi16, _mm256_srli_epi32, _mm256_srli_epi64, _mm256_sub_epi16, _mm256_subs_epu8,
    _mm256_unpackhi_epi64, _mm256_unpacklo_epi64,
};

use super::{
    ChangedBlocks, DualWeight, FRACTION_BITS, Measured16, RedLimits, all_ranges_below_plain,
    every_quarter_changed, saturated_red_16, update_cutoffs_16, widen_ranges_plain,
};

const _: () = assert!(FRACTION_BITS == 16);

/// The sum of the weights of pixel `k` of eight, whose codes are the bytes of the three numbers:
/// luminance a and luminance b, each with 16 bits after the point, and above bit 55 the limits of red.
#[inline]
#[target_feature(enable = "avx2")]
fn sum([wr, wg, wb]: [&[DualWeight; 256]; 3], [r, g, b]: [u64; 3], k: usize) -> __m128i {
    // The codes come out of a register: a pixel costs three reads of memory, not six.
    let at = |codes: u64| usize::from(codes.to_le_bytes()[k]);
    let weight =
        |table: &[DualWeight; 256], code: usize| -> __m128i { bytemuck::cast(table[code].0) };
    _mm_add_epi64(
        _mm_add_epi64(weight(wr, at(r)), weight(wg, at(g))),
        weight(wb, at(b)),
    )
}

/// Eight pixels under both photometers.
struct Eight {
    /// The luminance of photometer a in the order of the pixels, then that of photometer b.
    light: [__m256i; 2],
    /// Two vectors that hold every luminance once, in each half two of a and then two of b.
    mixed: [__m256i; 2],
}

/// The luminance of eight pixels, whose codes are the bytes of the three numbers.
#[inline]
#[target_feature(enable = "avx2")]
fn eight(weights: [&[DualWeight; 256]; 3], codes: [u64; 3]) -> Eight {
    // Pixels `first` and `first + 1` with the two four places on: a0 a1 b0 b1, then a4 a5 b4 b5. A sum
    // is below 2^40 under its limits of red, so moved down by 16 bits its low half is the luminance, and
    // moved up by 16 bits its high half is.
    let four = |first: usize| {
        let even = _mm256_set_m128i(sum(weights, codes, first + 4), sum(weights, codes, first));
        let odd = _mm256_set_m128i(
            sum(weights, codes, first + 5),
            sum(weights, codes, first + 1),
        );
        _mm256_blend_epi32::<0b1010_1010>(
            _mm256_srli_epi64::<16>(even),
            _mm256_slli_epi64::<16>(odd),
        )
    };
    let mixed = [four(0), four(2)];
    Eight {
        light: [
            _mm256_unpacklo_epi64(mixed[0], mixed[1]),
            _mm256_unpackhi_epi64(mixed[0], mixed[1]),
        ],
        mixed,
    }
}

/// The eight codes from `eight * 8` on as one number, the first in its lowest byte.
#[inline]
fn codes(codes: &[u8; 16], eight: usize) -> u64 {
    u64::from_le_bytes(codes.as_chunks().0[eight])
}

/// The 16-bit form of 16 luminances, as `to_q_u32` gives it: a luminance is below 2^24.
#[inline]
#[target_feature(enable = "avx2")]
fn short_form(first: __m256i, second: __m256i) -> [i16; 16] {
    let packed = _mm256_packus_epi32(
        _mm256_srli_epi32::<8>(first),
        _mm256_srli_epi32::<8>(second),
    );
    // Packing works within each half of a vector, which leaves the two middle quarters swapped.
    let ordered = _mm256_permute4x64_epi64::<0b11_01_10_00>(packed);
    bytemuck::cast(_mm256_sub_epi16(ordered, _mm256_set1_epi16(32767)))
}

/// Writes the luminance of 16 pixels and its 16-bit form for both photometers.
#[inline]
#[target_feature(enable = "avx2")]
#[expect(
    clippy::similar_names,
    reason = "the names of the plain form, for the two photometers"
)]
fn store(
    first: &Eight,
    second: &Eight,
    [la16, lb16]: [&mut [u32; 16]; 2],
    [lqa16, lqb16]: [&mut [i16; 16]; 2],
) {
    *la16 = bytemuck::cast([first.light[0], second.light[0]]);
    *lb16 = bytemuck::cast([first.light[1], second.light[1]]);
    *lqa16 = short_form(first.light[0], second.light[0]);
    *lqb16 = short_form(first.light[1], second.light[1]);
}

/// The lowest and the highest luminance of 16 pixels: lowest a, highest a, lowest b, highest b.
#[inline]
#[target_feature(enable = "avx2")]
fn ranges(first: &Eight, second: &Eight) -> __m128i {
    // The lowest and the highest in each place of the mixed vectors, then of the two halves, then of
    // the two neighbours: places 0 and 1 are left with photometer a, places 2 and 3 with b.
    let lowest = _mm256_min_epu32(
        _mm256_min_epu32(first.mixed[0], first.mixed[1]),
        _mm256_min_epu32(second.mixed[0], second.mixed[1]),
    );
    let highest = _mm256_max_epu32(
        _mm256_max_epu32(first.mixed[0], first.mixed[1]),
        _mm256_max_epu32(second.mixed[0], second.mixed[1]),
    );
    let lowest = _mm_min_epu32(
        _mm256_castsi256_si128(lowest),
        _mm256_extracti128_si256::<1>(lowest),
    );
    let highest = _mm_max_epu32(
        _mm256_castsi256_si128(highest),
        _mm256_extracti128_si256::<1>(highest),
    );
    let lowest = _mm_min_epu32(lowest, _mm_shuffle_epi32::<0b10_11_00_01>(lowest));
    let highest = _mm_max_epu32(highest, _mm_shuffle_epi32::<0b10_11_00_01>(highest));
    _mm_blend_epi32::<0b1010>(lowest, highest)
}

/// The pixels of 16, a bit for each, whose higher one of green and blue is below the limit of their
/// red, per photometer. With `B_SUBSET` the second photometer gets none.
#[inline]
#[target_feature(enable = "avx2")]
fn candidates<const B_SUBSET: bool>(
    wr: &[DualWeight; 256],
    r16: &[u8; 16],
    (gb16, limits): RedLimits<'_>,
) -> [u16; 2] {
    let mut candidates = [0_u16; 2];
    for k in 0..16 {
        let red = usize::from(r16[k]);
        let limit = match limits {
            Some((a, b)) => [a[red], b[red]],
            None => wr[red].0.map(|weight| weight.to_be_bytes()[0]),
        };
        candidates[0] |= u16::from(gb16[k] < limit[0]) << k;
        if !B_SUBSET {
            candidates[1] |= u16::from(gb16[k] < limit[1]) << k;
        }
    }
    candidates
}

/// Does the work of `measure_16_plain`: the weights are looked up pixel by pixel as there, and what
/// follows the sums is done for eight pixels in one vector.
#[inline]
#[target_feature(enable = "avx2")]
pub(super) fn measure_16<const B_SUBSET: bool>(
    weights: [&[DualWeight; 256]; 3],
    [r16, g16, b16]: [&[u8; 16]; 3],
    red: Option<RedLimits<'_>>,
    light: [&mut [u32; 16]; 2],
    short: [&mut [i16; 16]; 2],
) -> Measured16 {
    let first = eight(weights, [codes(r16, 0), codes(g16, 0), codes(b16, 0)]);
    let second = eight(weights, [codes(r16, 1), codes(g16, 1), codes(b16, 1)]);
    store(&first, &second, light, short);
    let [lowest_a, highest_a, lowest_b, highest_b]: [u32; 4] =
        bytemuck::cast(ranges(&first, &second));
    Measured16 {
        ranges: [(lowest_a, highest_a), (lowest_b, highest_b)],
        candidates: red.map_or([0; 2], |red| candidates::<B_SUBSET>(weights[0], r16, red)),
    }
}

/// The pixels of 32, a bit for each, that the cheap test of the plain form leaves as possibly
/// saturated red, and the higher one of green and blue of each pixel.
#[inline]
#[target_feature(enable = "avx2")]
fn reddish(red_175x_prefilter: bool, r: __m256i, g: __m256i, b: __m256i) -> (u32, __m256i) {
    let gb = _mm256_max_epu8(g, b);
    let over = if red_175x_prefilter {
        let floor = _mm256_set1_epi8(16);
        let above = _mm256_subs_epu8(gb, floor);
        // A shift moves 16-bit numbers, so each byte gets bits of its neighbour: the mask drops them.
        let half = _mm256_and_si256(_mm256_srli_epi16::<1>(above), _mm256_set1_epi8(0x7F));
        let quarter = _mm256_and_si256(_mm256_srli_epi16::<2>(above), _mm256_set1_epi8(0x3F));
        _mm256_subs_epu8(
            _mm256_subs_epu8(r, floor),
            _mm256_adds_epu8(_mm256_adds_epu8(above, half), quarter),
        )
    } else {
        _mm256_subs_epu8(r, gb)
    };
    let none = _mm256_movemask_epi8(_mm256_cmpeq_epi8(over, _mm256_setzero_si256()));
    (!none.cast_unsigned(), gb)
}

/// Widens four ranges of a block row by the ranges of the four quarters of a block: `ranges` holds the
/// lowest and the highest luminance of each quarter.
#[inline]
#[target_feature(enable = "avx2")]
fn widen(slots: &mut [(u32, u32); 4], ranges: __m256i) {
    let old = four(*slots);
    let new: [u32; 8] = bytemuck::cast(_mm256_blend_epi32::<0b1010_1010>(
        _mm256_min_epu32(old, ranges),
        _mm256_max_epu32(old, ranges),
    ));
    *slots = [
        (new[0], new[1]),
        (new[2], new[3]),
        (new[4], new[5]),
        (new[6], new[7]),
    ];
}

/// What [`open_quarters`] compares ranges with, and whether a lowest luminance is still above its
/// cutoff. `lowest` holds for each cutoff the lowest luminance so far that is not below it.
///
/// 16 pixels can lower one only if their highest luminance reaches the lowest cutoff that is still
/// open and their lowest luminance is below the highest of the lowest luminances so far.
#[inline]
#[target_feature(enable = "avx2")]
fn gate(cutoffs: &[u32], lowest: &[u32]) -> (__m256i, bool) {
    let (mut reach, mut below) = (u32::MAX, 0_u32);
    for (&cutoff, &low) in cutoffs.iter().zip(lowest) {
        if low > cutoff {
            reach = reach.min(cutoff);
            below = below.max(low);
        }
    }
    let pair = (u64::from(reach) << 32) | u64::from(below);
    (_mm256_set1_epi64x(pair.cast_signed()), below != 0)
}

/// The quarters of a block that can lower a lowest luminance at or above a cutoff, a bit at twice the
/// place of each. `ranges` holds the lowest and the highest luminance of each quarter.
#[inline]
#[target_feature(enable = "avx2")]
fn open_quarters(ranges: __m256i, gate: __m256i) -> u32 {
    // Even places: the lowest of the quarter is not below `below`. Odd places: its highest reaches
    // `reach`.
    let not_below = _mm256_cmpeq_epi32(_mm256_max_epu32(ranges, gate), ranges);
    let bits = _mm256_movemask_ps(_mm256_castsi256_ps(not_below)).cast_unsigned();
    (bits >> 1) & !bits & 0b0101_0101
}

/// Lowers the lowest luminances at or above the cutoffs by the quarters of a block that
/// [`open_quarters`] names, and returns what [`gate`] returns after that.
#[inline]
#[target_feature(enable = "avx2")]
fn lower(
    quarters: u32,
    light: &[u32; 64],
    ranges: __m256i,
    cutoffs: &[u32],
    lowest: &mut [u32],
) -> (__m256i, bool) {
    let ranges: [u32; 8] = bytemuck::cast(ranges);
    for (quarter, light) in light.as_chunks::<16>().0.iter().enumerate() {
        if quarters & (1 << (2 * quarter)) != 0 {
            update_cutoffs_16(
                light,
                ranges[2 * quarter],
                ranges[2 * quarter + 1],
                cutoffs,
                lowest,
            );
        }
    }
    gate(cutoffs, lowest)
}

/// The highest luminance in the odd places of `ranges`, where the quarters of a block have theirs.
#[inline]
#[target_feature(enable = "avx2")]
fn highest(ranges: __m256i) -> u32 {
    let ranges: [u32; 8] = bytemuck::cast(ranges);
    ranges[1].max(ranges[3]).max(ranges[5]).max(ranges[7])
}

fearless_simd::kernel!(
    /// Measures the blocks of 64 pixels from `blocks.chunk` on whose four quarters all changed, up to
    /// the end of the row or the first block that has a quarter without a change, and returns how
    /// many these are. It leaves what the steps of the plain form leave for such blocks.
    ///
    /// It is a function of its own, so that the values of the loop stay in registers: the strip
    /// around it has more values than the processor has registers.
    #[inline(never)]
    pub(super) fn changed_blocks<const B_SUBSET: bool>(
        avx2: Avx2,
        blocks: ChangedBlocks<'_>,
    ) -> usize {
        let ChangedBlocks {
            weights,
            packed_max_gb,
            red_175x_prefilter,
            max_gb,
            tables,
            codes: [r, g, b],
            masks,
            light: [la, lb],
            short: [qa, qb],
            red: [red_a, red_b],
            blocks: [slots_a, slots_b],
            light_before: [before_a, before_b],
            cutoffs: [cutoffs_a, cutoffs_b],
            lowest: [lowest_a, lowest_b],
            chunk,
            block,
            highest: [highest_a, highest_b],
            any_red: [any_red_a, any_red_b],
            same: [same_a, same_b],
            need_cut: [need_cut_a, need_cut_b],
        } = blocks;
        // Every row is cut to the blocks of the first one, so that one comparison places a block in
        // all of them.
        let r = r.as_chunks::<64>().0;
        let blocks = r.len();
        let g = &g.as_chunks::<64>().0[..blocks];
        let b = &b.as_chunks::<64>().0[..blocks];
        let la = &mut la.as_chunks_mut::<64>().0[..blocks];
        let lb = &mut lb.as_chunks_mut::<64>().0[..blocks];
        let qa = &mut qa.as_chunks_mut::<64>().0[..blocks];
        let qb = &mut qb.as_chunks_mut::<64>().0[..blocks];
        let before_a = &before_a.as_chunks::<64>().0[..blocks];
        let before_b = &before_b.as_chunks::<64>().0[..blocks];
        let slots_a = &mut slots_a.as_chunks_mut::<4>().0[..blocks];
        let slots_b = &mut slots_b.as_chunks_mut::<4>().0[..blocks];
        let row = block - chunk;
        let masks = &masks[row..row + blocks];
        let red_a = &mut red_a[row..row + blocks];
        let red_b = &mut red_b[row..row + blocks];

        let limits = (!packed_max_gb).then_some((max_gb[0], max_gb[1]));
        let (mut gate_a, _) = gate(cutoffs_a, lowest_a);
        let (mut gate_b, _) = gate(cutoffs_b, lowest_b);
        let mut peak_a = _mm256_setzero_si256();
        let mut peak_b = _mm256_setzero_si256();
        let mut at = chunk;
        while at < blocks && every_quarter_changed(masks[at]) {
            let (r64, g64, b64) = (&r[at], &g[at], &b[at]);

            let mut reds = [0_u32; 2];
            let mut higher = [_mm256_setzero_si256(); 2];
            for half in 0..2 {
                let (bits, gb) = reddish(
                    red_175x_prefilter,
                    bytemuck::cast(r64.as_chunks::<32>().0[half]),
                    bytemuck::cast(g64.as_chunks::<32>().0[half]),
                    bytemuck::cast(b64.as_chunks::<32>().0[half]),
                );
                reds[half] = bits;
                higher[half] = gb;
            }
            // A number for each quarter of the block: its pixels that can be saturated red.
            let reds: [u16; 4] = bytemuck::cast(reds);

            let mut four = [_mm_setzero_si128(); 4];
            for (quarter, range) in four.iter_mut().enumerate() {
                let r16 = &r64.as_chunks::<16>().0[quarter];
                let g16 = &g64.as_chunks::<16>().0[quarter];
                let b16 = &b64.as_chunks::<16>().0[quarter];
                let first = eight(weights, [codes(r16, 0), codes(g16, 0), codes(b16, 0)]);
                let second = eight(weights, [codes(r16, 1), codes(g16, 1), codes(b16, 1)]);
                store(
                    &first,
                    &second,
                    [
                        &mut la[at].as_chunks_mut::<16>().0[quarter],
                        &mut lb[at].as_chunks_mut::<16>().0[quarter],
                    ],
                    [
                        &mut qa[at].as_chunks_mut::<16>().0[quarter],
                        &mut qb[at].as_chunks_mut::<16>().0[quarter],
                    ],
                );
                *range = ranges(&first, &second);
            }
            // The lowest and the highest of each quarter, for photometer a and for photometer b.
            let ranges_a = _mm256_set_m128i(
                _mm_unpacklo_epi64(four[2], four[3]),
                _mm_unpacklo_epi64(four[0], four[1]),
            );
            let ranges_b = _mm256_set_m128i(
                _mm_unpackhi_epi64(four[2], four[3]),
                _mm_unpackhi_epi64(four[0], four[1]),
            );
            widen(&mut slots_a[at], ranges_a);
            widen(&mut slots_b[at], ranges_b);
            peak_a = _mm256_max_epu32(peak_a, ranges_a);
            peak_b = _mm256_max_epu32(peak_b, ranges_b);
            let open = open_quarters(ranges_a, gate_a);
            if open != 0 {
                (gate_a, *need_cut_a) = lower(open, &la[at], ranges_a, cutoffs_a, lowest_a);
            }
            let open = open_quarters(ranges_b, gate_b);
            if open != 0 {
                (gate_b, *need_cut_b) = lower(open, &lb[at], ranges_b, cutoffs_b, lowest_b);
            }

            let mut saturated = [0_u64; 2];
            if reds != [0; 4] {
                let higher: [[u8; 16]; 4] = bytemuck::cast(higher);
                for (quarter, gb16) in higher.iter().enumerate() {
                    if reds[quarter] == 0 {
                        continue;
                    }
                    let r16 = &r64.as_chunks::<16>().0[quarter];
                    let g16 = &g64.as_chunks::<16>().0[quarter];
                    let b16 = &b64.as_chunks::<16>().0[quarter];
                    let found = candidates::<B_SUBSET>(weights[0], r16, (gb16, limits));
                    if found[0] != 0 || (!B_SUBSET && found[1] != 0) {
                        let [sub_a, sub_b] = saturated_red_16::<B_SUBSET>(
                            found,
                            [r16, g16, b16],
                            gb16,
                            tables,
                            max_gb[1],
                        );
                        saturated[0] |= sub_a << (16 * quarter);
                        saturated[1] |= sub_b << (16 * quarter);
                    }
                }
            }
            red_a[at] = saturated[0];
            red_b[at] = saturated[1];
            *any_red_a |= saturated[0] != 0;
            *any_red_b |= saturated[1] != 0;
            if *same_a && la[at] != before_a[at] {
                *same_a = false;
            }
            if *same_b && lb[at] != before_b[at] {
                *same_b = false;
            }
            at += 1;
        }
        *highest_a = (*highest_a).max(highest(peak_a));
        *highest_b = (*highest_b).max(highest(peak_b));
        at - chunk
    }
);

fearless_simd::kernel!(
    /// Measures a strip as the plain form does, with [`measure_16`] for each 16 pixels that changed.
    #[expect(
        clippy::too_many_arguments,
        reason = "the arguments of the plain form, which this form stands in for"
    )]
    pub(super) fn strip<const B_SUBSET: bool>(
        avx2: Avx2,
        wr: &[DualWeight; 256],
        wg: &[DualWeight; 256],
        wb: &[DualWeight; 256],
        packed_max_gb: bool,
        red_175x_prefilter: bool,
        max_gb_a: &[u8],
        max_gb_b: &[u8],
        table_a: &[u32; 256],
        table_b: &[u32; 256],
        codes_r: &[u8],
        codes_g: &[u8],
        codes_b: &[u8],
        width: usize,
        masks: &[u64],
        lum_a: &mut [u32],
        lum_q_a: &mut [i16],
        red_a_bits: &mut [u64],
        block_row_a: &mut [(u32, u32)],
        prev_block_row_a: Option<&[(u32, u32)]>,
        pla: &[u32],
        plq_a: Option<&[i16]>,
        pra_bits: &[u64],
        prev_any_red_a: bool,
        lum_b: &mut [u32],
        lum_q_b: &mut [i16],
        red_b_bits: &mut [u64],
        block_row_b: &mut [(u32, u32)],
        prev_block_row_b: Option<&[(u32, u32)]>,
        plb: &[u32],
        plq_b: Option<&[i16]>,
        prb_bits: &[u64],
        prev_any_red_b: bool,
        cutoffs_a: &[u32],
        mins_a: &mut [u32],
        cutoffs_b: &[u32],
        mins_b: &mut [u32],
    ) -> [(u32, bool, bool); 2] {
        super::measure_strip_dual_own_8_bits_with::<B_SUBSET, _, _>(
            |weights, codes, red, light, short| {
                measure_16::<B_SUBSET>(weights, codes, red, light, short)
            },
            |blocks| changed_blocks::<B_SUBSET>(avx2, blocks),
            wr,
            wg,
            wb,
            packed_max_gb,
            red_175x_prefilter,
            max_gb_a,
            max_gb_b,
            table_a,
            table_b,
            codes_r,
            codes_g,
            codes_b,
            width,
            masks,
            lum_a,
            lum_q_a,
            red_a_bits,
            block_row_a,
            prev_block_row_a,
            pla,
            plq_a,
            pra_bits,
            prev_any_red_a,
            lum_b,
            lum_q_b,
            red_b_bits,
            block_row_b,
            prev_block_row_b,
            plb,
            plq_b,
            prb_bits,
            prev_any_red_b,
            cutoffs_a,
            mins_a,
            cutoffs_b,
            mins_b,
        )
    }
);

/// Four ranges as one vector: the lowest luminances in the even places, the highest in the odd ones.
#[inline]
#[target_feature(enable = "avx2")]
fn four([a, b, c, d]: [(u32, u32); 4]) -> __m256i {
    bytemuck::cast([a.0, a.1, b.0, b.1, c.0, c.1, d.0, d.1])
}

fearless_simd::kernel!(
    /// Widens each range by the range at the same place of `by`, four at a time, as
    /// `widen_ranges_plain` does.
    pub(super) fn widen_ranges(avx2: Avx2, ranges: &mut [(u32, u32)], by: &[(u32, u32)]) {
        let count = ranges.len().min(by.len());
        let (fours, rest) = ranges[..count].as_chunks_mut::<4>();
        let (by_fours, by_rest) = by[..count].as_chunks::<4>();
        for (slots, &by) in fours.iter_mut().zip(by_fours) {
            widen(slots, four(by));
        }
        widen_ranges_plain(rest, by_rest);
    }
);

fearless_simd::kernel!(
    /// Whether the highest luminance of every range is below `limit`, as `all_ranges_below_plain`
    /// tells. It looks at every range, where the plain form stops at the first that is not below.
    pub(super) fn all_ranges_below(avx2: Avx2, ranges: &[(u32, u32)], limit: u32) -> bool {
        let (fours, rest) = ranges.as_chunks::<4>();
        let mut peak = _mm256_setzero_si256();
        for &ranges in fours {
            peak = _mm256_max_epu32(peak, four(ranges));
        }
        // Without a range in `fours` the peak says nothing: no luminance is below a limit of 0.
        (fours.is_empty() || highest(peak) < limit) && all_ranges_below_plain(rest, limit)
    }
);

#[cfg(test)]
fearless_simd::kernel!(
    /// [`measure_16`] for a test, which has no AVX2 of its own.
    fn measure_16_for_test<const B_SUBSET: bool>(
        avx2: Avx2,
        weights: [&[DualWeight; 256]; 3],
        codes: [&[u8; 16]; 3],
        red: Option<RedLimits<'_>>,
        light: [&mut [u32; 16]; 2],
        short: [&mut [i16; 16]; 2],
    ) -> Measured16 {
        measure_16::<B_SUBSET>(weights, codes, red, light, short)
    }
);

#[cfg(test)]
fearless_simd::kernel!(
    /// [`reddish`] for a test.
    fn reddish_for_test(
        avx2: Avx2,
        red_175x_prefilter: bool,
        r: [u8; 32],
        g: [u8; 32],
        b: [u8; 32],
    ) -> (u32, [u8; 32]) {
        let (bits, higher) = reddish(
            red_175x_prefilter,
            bytemuck::cast(r),
            bytemuck::cast(g),
            bytemuck::cast(b),
        );
        (bits, bytemuck::cast(higher))
    }
);

#[cfg(test)]
fearless_simd::kernel!(
    /// The cutoffs of a block as [`changed_blocks`] follows them, for a test. Returns whether a lowest
    /// luminance is still above its cutoff.
    fn cutoffs_for_test(
        avx2: Avx2,
        light: &[u32; 64],
        ranges: [u32; 8],
        cutoffs: &[u32],
        lowest: &mut [u32],
    ) -> bool {
        let (limits, need) = gate(cutoffs, lowest);
        let ranges = bytemuck::cast(ranges);
        let open = open_quarters(ranges, limits);
        if open == 0 {
            need
        } else {
            lower(open, light, ranges, cutoffs, lowest).1
        }
    }
);

#[cfg(test)]
mod tests {
    use super::super::{
        DualWeight, FRACTION_BITS, Measured16, RedLimits, SHORT_FORM_BOUND, all_ranges_below_plain,
        measure_16_plain, measure_strip_dual_own_8_bits_with, update_cutoffs_16,
        widen_ranges_plain,
    };
    use super::{
        all_ranges_below, cutoffs_for_test, measure_16_for_test, reddish_for_test, strip,
        widen_ranges,
    };
    use crate::simd::Avx2;

    /// Numbers that repeat from run to run.
    struct Random(u64);

    impl Random {
        fn below(&mut self, limit: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (self.0 >> 33) % limit
        }

        fn code(&mut self) -> u8 {
            u8::try_from(self.below(256)).expect("a code of 8 bits")
        }

        /// Weights of the three channels up to the highest sum that `short_form_fits` lets through,
        /// those of red with any limit of red in the highest 8 bits. `scale` is the highest weight.
        fn weights(&mut self, scale: u64) -> [[DualWeight; 256]; 3] {
            let highest = (u64::from(SHORT_FORM_BOUND) << FRACTION_BITS) - 1;
            let mut table = |limits: u64| -> [DualWeight; 256] {
                core::array::from_fn(|_| {
                    let value = match self.below(8) {
                        0 => 0,
                        1 => scale,
                        _ => ((self.below(1 << 31) << 31) | self.below(1 << 31)) % (scale + 1),
                    };
                    let limit = self.below(256) * limits;
                    DualWeight([
                        value | (limit << 56),
                        (highest / 3 - value) | (((255 - limit) * limits) << 56),
                    ])
                })
            };
            [table(1), table(0), table(0)]
        }
    }

    /// The highest weight of a channel.
    const THIRD: u64 = ((SHORT_FORM_BOUND as u64) << FRACTION_BITS) / 3 - 1;

    /// Luminance, its 16-bit form, ranges and candidates of 16 pixels, per photometer.
    type Measurement = ([[u32; 16]; 2], [[i16; 16]; 2], [(u32, u32); 2], [u16; 2]);

    fn measure(
        avx2: Option<Avx2>,
        subset: bool,
        weights: [&[DualWeight; 256]; 3],
        rgb: [&[u8; 16]; 3],
        red: Option<RedLimits<'_>>,
    ) -> Measurement {
        let mut light = [[7; 16]; 2];
        let mut short = [[7; 16]; 2];
        let Measured16 { ranges, candidates } = match (avx2, subset) {
            (None, false) => {
                measure_16_plain::<false>(weights, rgb, red, light.each_mut(), short.each_mut())
            }
            (None, true) => {
                measure_16_plain::<true>(weights, rgb, red, light.each_mut(), short.each_mut())
            }
            (Some(avx2), false) => measure_16_for_test::<false>(
                avx2,
                weights,
                rgb,
                red,
                light.each_mut(),
                short.each_mut(),
            ),
            (Some(avx2), true) => measure_16_for_test::<true>(
                avx2,
                weights,
                rgb,
                red,
                light.each_mut(),
                short.each_mut(),
            ),
        };
        (light, short, ranges, candidates)
    }

    #[test]
    fn sixteen_pixels_are_measured_as_the_plain_loop_measures_them() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut random = Random(0x0900);
        for round in 0..20_000 {
            let weights = random.weights([THIRD, 1 << 36, 1 << 24, 1][round % 4]);
            let weights = [&weights[0], &weights[1], &weights[2]];
            let mut codes = || -> [u8; 16] {
                // Every fourth round holds the ends of the range only.
                let ends = round % 4 == 3;
                core::array::from_fn(|_| {
                    let code = random.code();
                    if ends {
                        [0, 255][usize::from(code & 1)]
                    } else {
                        code
                    }
                })
            };
            let [r, g, b] = [codes(), codes(), codes()];
            let limits = [codes(), codes()];
            let gb = core::array::from_fn(|k| g[k].max(b[k]));
            let first: Vec<u8> = (0..256).map(|i| limits[0][i % 16]).collect();
            let second: Vec<u8> = (0..256).map(|i| limits[1][i % 16]).collect();
            for red in [
                None,
                Some((&gb, None)),
                Some((&gb, Some((&first[..], &second[..])))),
            ] {
                for subset in [false, true] {
                    assert_eq!(
                        measure(Some(avx2), subset, weights, [&r, &g, &b], red),
                        measure(None, subset, weights, [&r, &g, &b], red),
                        "round {round}, limits {red:?}, subset {subset}"
                    );
                }
            }
        }
    }

    /// What a strip is measured from and what the measurement writes to.
    #[derive(Clone, PartialEq, Debug)]
    struct Strip {
        packed_max_gb: bool,
        red_175x_prefilter: bool,
        max_gb: [Vec<u8>; 2],
        tables: [[u32; 256]; 2],
        codes: [Vec<u8>; 3],
        width: usize,
        masks: Vec<u64>,
        light: [Vec<u32>; 2],
        short: [Vec<i16>; 2],
        red: [Vec<u64>; 2],
        blocks: [Vec<(u32, u32)>; 2],
        blocks_before: Option<[Vec<(u32, u32)>; 2]>,
        light_before: [Vec<u32>; 2],
        short_before: Option<[Vec<i16>; 2]>,
        red_before: [Vec<u64>; 2],
        any_red_before: [bool; 2],
        cutoffs: [Vec<u32>; 2],
        lowest: [Vec<u32>; 2],
    }

    impl Strip {
        /// The codes of red, green and blue. Reddish stretches bring candidates for saturated red, and
        /// some stretches hold the ends of the range only.
        fn codes(random: &mut Random, pixels: usize) -> [Vec<u8>; 3] {
            let mut codes =
                [0, 1, 2].map(|_| (0..pixels).map(|_| random.code()).collect::<Vec<u8>>());
            for at in (0..pixels).step_by(16) {
                match random.below(8) {
                    0 => {
                        codes[1][at..at + 16].fill(0);
                        codes[2][at..at + 16].fill(16);
                    }
                    1 => {
                        for k in at..at + 16 {
                            codes[1][k] /= 8;
                            codes[2][k] /= 8;
                        }
                    }
                    2 => {
                        for colour in &mut codes {
                            for code in &mut colour[at..at + 16] {
                                *code = if *code < 128 { 0 } else { 255 };
                            }
                        }
                    }
                    _ => {}
                }
            }
            codes
        }

        fn new(random: &mut Random, width: usize, rows: usize) -> Self {
            let pixels = width * rows;
            let words = pixels / 64;
            let flag = |random: &mut Random| random.below(2) == 1;
            let light = |random: &mut Random| -> Vec<u32> {
                (0..pixels)
                    .map(|_| {
                        u32::try_from(random.below(u64::from(SHORT_FORM_BOUND))).expect("32 bits")
                    })
                    .collect()
            };
            let short = |random: &mut Random| -> Vec<i16> {
                (0..pixels)
                    .map(|_| i16::from_le_bytes([random.code(), random.code()]))
                    .collect()
            };
            let word = |random: &mut Random| (random.below(1 << 32) << 32) | random.below(1 << 32);
            let bits =
                |random: &mut Random| -> Vec<u64> { (0..words).map(|_| word(random)).collect() };
            let blocks = |random: &mut Random| -> Vec<(u32, u32)> {
                (0..width / 16)
                    .map(|_| {
                        let low = u32::try_from(random.below(1 << 24)).expect("32 bits");
                        (low, low / 2)
                    })
                    .collect()
            };
            // A word of the mask is empty, has empty quarters or single bits, has one bit in each
            // quarter, or is full.
            let masks = (0..words)
                .map(|_| match random.below(8) {
                    0 => 0,
                    1 => u64::MAX,
                    2 => 1 << random.below(64),
                    3 => word(random) & 0xFFFF_0000_FFFF_0000,
                    4 => word(random) & 0x0000_FFFF_0000_0000,
                    5 => (0..4)
                        .map(|quarter| 1_u64 << (16 * quarter + random.below(16)))
                        .sum(),
                    _ => word(random),
                })
                .collect();
            let codes = Self::codes(random, pixels);
            let cutoffs = |random: &mut Random| -> Vec<u32> {
                (0..random.below(4))
                    .map(|_| u32::try_from(random.below(1 << 24)).expect("32 bits"))
                    .collect()
            };
            let cutoffs = [cutoffs(random), cutoffs(random)];
            // The lowest luminance so far is none, below the cutoff, or among the luminances to come.
            let lowest = cutoffs.each_ref().map(|cutoffs| {
                cutoffs
                    .iter()
                    .map(|&cutoff| match random.below(3) {
                        0 => u32::MAX,
                        1 => cutoff / 2,
                        _ => cutoff + u32::try_from(random.below(1 << 22)).expect("32 bits"),
                    })
                    .collect()
            });
            Self {
                packed_max_gb: flag(random),
                red_175x_prefilter: flag(random),
                max_gb: [0, 1].map(|_| (0..256).map(|_| random.code()).collect()),
                tables: [0, 1].map(|_| {
                    core::array::from_fn(|_| u32::try_from(random.below(1 << 20)).expect("32 bits"))
                }),
                codes,
                width,
                masks,
                light: [light(random), light(random)],
                short: [short(random), short(random)],
                red: [bits(random), bits(random)],
                blocks: [blocks(random), blocks(random)],
                blocks_before: flag(random).then(|| [blocks(random), blocks(random)]),
                light_before: [light(random), light(random)],
                short_before: flag(random).then(|| [short(random), short(random)]),
                red_before: [bits(random), bits(random)],
                any_red_before: [flag(random), flag(random)],
                cutoffs,
                lowest,
            }
        }

        /// Measures the strip with AVX2 or without, and returns what the measurement returns.
        #[expect(
            clippy::too_many_lines,
            clippy::similar_names,
            reason = "names the arguments as the strip function does, and passes them twice"
        )]
        fn measure<const B_SUBSET: bool>(
            &mut self,
            avx2: Option<Avx2>,
            weights: &[[DualWeight; 256]; 3],
        ) -> [(u32, bool, bool); 2] {
            let [wr, wg, wb] = weights;
            let packed_max_gb = self.packed_max_gb;
            let red_175x_prefilter = self.red_175x_prefilter;
            let [max_gb_a, max_gb_b] = self.max_gb.each_ref().map(Vec::as_slice);
            let [table_a, table_b] = self.tables.each_ref();
            let [codes_r, codes_g, codes_b] = self.codes.each_ref().map(Vec::as_slice);
            let width = self.width;
            let masks = self.masks.as_slice();
            let [lum_a, lum_b] = self.light.each_mut().map(Vec::as_mut_slice);
            let [lum_q_a, lum_q_b] = self.short.each_mut().map(Vec::as_mut_slice);
            let [red_a_bits, red_b_bits] = self.red.each_mut().map(Vec::as_mut_slice);
            let [block_row_a, block_row_b] = self.blocks.each_mut().map(Vec::as_mut_slice);
            let [prev_block_row_a, prev_block_row_b] = match &self.blocks_before {
                Some([a, b]) => [Some(a.as_slice()), Some(b.as_slice())],
                None => [None, None],
            };
            let [pla, plb] = self.light_before.each_ref().map(Vec::as_slice);
            let [plq_a, plq_b] = match &self.short_before {
                Some([a, b]) => [Some(a.as_slice()), Some(b.as_slice())],
                None => [None, None],
            };
            let [pra_bits, prb_bits] = self.red_before.each_ref().map(Vec::as_slice);
            let [prev_any_red_a, prev_any_red_b] = self.any_red_before;
            let [cutoffs_a, cutoffs_b] = self.cutoffs.each_ref().map(Vec::as_slice);
            let [mins_a, mins_b] = self.lowest.each_mut().map(Vec::as_mut_slice);
            match avx2 {
                Some(avx2) => strip::<B_SUBSET>(
                    avx2,
                    wr,
                    wg,
                    wb,
                    packed_max_gb,
                    red_175x_prefilter,
                    max_gb_a,
                    max_gb_b,
                    table_a,
                    table_b,
                    codes_r,
                    codes_g,
                    codes_b,
                    width,
                    masks,
                    lum_a,
                    lum_q_a,
                    red_a_bits,
                    block_row_a,
                    prev_block_row_a,
                    pla,
                    plq_a,
                    pra_bits,
                    prev_any_red_a,
                    lum_b,
                    lum_q_b,
                    red_b_bits,
                    block_row_b,
                    prev_block_row_b,
                    plb,
                    plq_b,
                    prb_bits,
                    prev_any_red_b,
                    cutoffs_a,
                    mins_a,
                    cutoffs_b,
                    mins_b,
                ),
                None => measure_strip_dual_own_8_bits_with::<B_SUBSET, _, _>(
                    measure_16_plain::<B_SUBSET>,
                    |_| 0,
                    wr,
                    wg,
                    wb,
                    packed_max_gb,
                    red_175x_prefilter,
                    max_gb_a,
                    max_gb_b,
                    table_a,
                    table_b,
                    codes_r,
                    codes_g,
                    codes_b,
                    width,
                    masks,
                    lum_a,
                    lum_q_a,
                    red_a_bits,
                    block_row_a,
                    prev_block_row_a,
                    pla,
                    plq_a,
                    pra_bits,
                    prev_any_red_a,
                    lum_b,
                    lum_q_b,
                    red_b_bits,
                    block_row_b,
                    prev_block_row_b,
                    plb,
                    plq_b,
                    prb_bits,
                    prev_any_red_b,
                    cutoffs_a,
                    mins_a,
                    cutoffs_b,
                    mins_b,
                ),
            }
        }
    }

    /// Measures a strip with both forms, which must agree, and returns it as it is after that with
    /// what the measurement returned.
    fn both(
        avx2: Avx2,
        strip: &Strip,
        weights: &[[DualWeight; 256]; 3],
        subset: bool,
        round: usize,
    ) -> (Strip, [(u32, bool, bool); 2]) {
        let (mut fast, mut plain) = (strip.clone(), strip.clone());
        let returned = if subset {
            [
                fast.measure::<true>(Some(avx2), weights),
                plain.measure::<true>(None, weights),
            ]
        } else {
            [
                fast.measure::<false>(Some(avx2), weights),
                plain.measure::<false>(None, weights),
            ]
        };
        assert_eq!(returned[0], returned[1], "round {round}, subset {subset}");
        assert!(fast == plain, "round {round}, subset {subset}");
        assert!(fast != *strip, "round {round}: the strip stayed as it was");
        (plain, returned[1])
    }

    #[test]
    fn a_strip_is_measured_as_the_plain_form_measures_it() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut random = Random(0x0739);
        for round in 0..700 {
            let weights = random.weights([THIRD, 1 << 36, 1 << 24, 1][round % 4]);
            let (width, rows) = [
                (64, 1),
                (64, 2),
                (192, 1),
                (192, 2),
                (128, 4),
                (320, 2),
                (448, 1),
            ][round % 7];
            let strip = Strip::new(&mut random, width, rows);
            for subset in [false, true] {
                let (measured, _) = both(avx2, &strip, &weights, subset, round);
                // Once more after a frame with this luminance: no luminance differs from it.
                let mut again = strip.clone();
                again.light_before.clone_from(&measured.light);
                let (_, returned) = both(avx2, &again, &weights, subset, round);
                assert!(
                    returned[0].2 && returned[1].2,
                    "round {round}, subset {subset}"
                );
            }
        }
    }

    #[test]
    fn the_cheap_test_for_red_is_that_of_the_plain_form_for_every_pair_of_codes() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        for red_175x_prefilter in [false, true] {
            for red in 0..=255_u8 {
                for first in (0..=255_u8).step_by(32) {
                    // The higher one of green and blue takes 32 codes in a row, in green or in blue.
                    let other: [u8; 32] =
                        core::array::from_fn(|k| first + u8::try_from(k).expect("below 32"));
                    let g = core::array::from_fn(|k| other[k] / [1, 2][k % 2]);
                    let b = core::array::from_fn(|k| other[k] / [3, 1][k % 2]);
                    let (bits, higher) =
                        reddish_for_test(avx2, red_175x_prefilter, [red; 32], g, b);
                    assert_eq!(higher, other, "red {red}, other colours from {first}");
                    for (k, &gb) in other.iter().enumerate() {
                        let plain = if red_175x_prefilter {
                            let gb_s = gb.saturating_sub(16);
                            red.saturating_sub(16)
                                > gb_s.saturating_add(gb_s >> 1).saturating_add(gb_s >> 2)
                        } else {
                            red > gb
                        };
                        assert_eq!((bits >> k) & 1 == 1, plain, "red {red}, other colours {gb}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_cutoffs_of_a_block_are_followed_as_the_plain_form_follows_them() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut random = Random(0x0c07);
        for round in 0..20_000 {
            // Luminances and cutoffs out of a small range meet often, at and beside each other.
            let span = [4, 16, 64, 1 << 24][round % 4];
            let mut value = || u32::try_from(random.below(span)).expect("32 bits");
            let light: [u32; 64] = core::array::from_fn(|_| value());
            let ranges: [u32; 8] = core::array::from_fn(|place| {
                let quarter = light[16 * (place / 2)..][..16].iter();
                let end = if place % 2 == 0 {
                    quarter.min()
                } else {
                    quarter.max()
                };
                *end.expect("16 luminances")
            });
            let cutoffs: Vec<u32> = (0..value() % 5).map(|_| value()).collect();
            let lowest: Vec<u32> = cutoffs
                .iter()
                .map(|&cutoff| match value() % 4 {
                    0 => u32::MAX,
                    1 => cutoff,
                    2 => cutoff + value(),
                    _ => cutoff / 2,
                })
                .collect();
            let (mut fast, mut plain) = (lowest.clone(), lowest);
            let need = cutoffs_for_test(avx2, &light, ranges, &cutoffs, &mut fast);
            let above = |lowest: &[u32]| {
                cutoffs
                    .iter()
                    .zip(lowest)
                    .any(|(&cutoff, &low)| low > cutoff)
            };
            for quarter in 0..4 {
                if above(&plain) {
                    update_cutoffs_16(
                        &light[16 * quarter..][..16],
                        ranges[2 * quarter],
                        ranges[2 * quarter + 1],
                        &cutoffs,
                        &mut plain,
                    );
                }
            }
            assert_eq!(fast, plain, "round {round}");
            assert_eq!(need, above(&plain), "round {round}");
        }
    }

    /// Up to 37 ranges, which is nine blocks of four and a rest or less, down to none. Both ends of the
    /// numbers and a few values between them, so that equal ones meet often.
    fn some_ranges(random: &mut Random, round: usize) -> Vec<(u32, u32)> {
        let count = random.below(38);
        let span = [3, 16, 1 << 30][round % 3];
        let mut value = || match random.below(8) {
            0 => u32::MAX,
            1 => 0,
            _ => u32::try_from(random.below(span)).expect("32 bits"),
        };
        (0..count).map(|_| (value(), value())).collect()
    }

    #[test]
    fn ranges_are_widened_as_the_plain_form_widens_them() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut random = Random(0x0a11);
        let mut widened = 0;
        for round in 0..30_000 {
            let ranges = some_ranges(&mut random, round);
            // Every fifth time the two are not of one length.
            let mut by = some_ranges(&mut random, round);
            if round % 5 != 0 {
                by.resize(ranges.len(), (7, 7));
            }
            let (mut fast, mut plain) = (ranges.clone(), ranges.clone());
            widen_ranges(avx2, &mut fast, &by);
            widen_ranges_plain(&mut plain, &by);
            assert_eq!(fast, plain, "round {round}: {ranges:?} by {by:?}");
            widened += usize::from(plain != ranges);
        }
        assert!(widened > 20_000, "{widened} rounds widened a range");
    }

    #[test]
    fn ranges_are_held_against_a_limit_as_the_plain_form_holds_them() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut random = Random(0x0160);
        let mut below = 0;
        for round in 0..30_000 {
            let ranges = some_ranges(&mut random, round);
            let highest = ranges.iter().map(|range| range.1).max().unwrap_or(0);
            // At the highest luminance, one above it, at the luminance of one range, and anywhere.
            let limit = match round % 4 {
                0 => highest,
                1 => highest.saturating_add(1),
                2 => ranges.get(ranges.len() / 2).map_or(0, |range| range.1),
                _ => u32::try_from(random.below(1 << 31)).expect("31 bits"),
            };
            let plain = all_ranges_below_plain(&ranges, limit);
            assert_eq!(
                all_ranges_below(avx2, &ranges, limit),
                plain,
                "round {round}: {ranges:?} below {limit}"
            );
            below += usize::from(plain);
        }
        assert!(
            (1_500..27_000).contains(&below),
            "{below} rounds had every range below the limit"
        );
    }
}
