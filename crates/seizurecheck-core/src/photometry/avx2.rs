//! The luminance of 16 pixels under two photometers, for processors with AVX2.
//!
//! [`measure_16`] gives what `measure_16_plain` gives. A strip is measured with it by [`strip`], which runs the
//! same steps around it as the plain form of the strip does. The tests compare both forms.

use core::arch::x86_64::{
    __m128i, __m256i, _mm_add_epi64, _mm_blend_epi32, _mm_max_epu32, _mm_min_epu32,
    _mm_shuffle_epi32, _mm256_blend_epi32, _mm256_castsi256_si128, _mm256_extracti128_si256,
    _mm256_max_epu32, _mm256_min_epu32, _mm256_packus_epi32, _mm256_permute4x64_epi64,
    _mm256_set_m128i, _mm256_set1_epi16, _mm256_slli_epi64, _mm256_srli_epi32, _mm256_srli_epi64,
    _mm256_sub_epi16, _mm256_unpackhi_epi64, _mm256_unpacklo_epi64,
};

use super::{DualWeight, FRACTION_BITS, Measured16, RedLimits};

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

/// Does the work of `measure_16_plain`: the weights are looked up pixel by pixel as there, and what
/// follows the sums is done for eight pixels in one vector.
#[inline]
#[target_feature(enable = "avx2")]
#[expect(
    clippy::similar_names,
    reason = "the names of the plain form, for the two photometers"
)]
pub(super) fn measure_16<const B_SUBSET: bool>(
    weights: [&[DualWeight; 256]; 3],
    [r16, g16, b16]: [&[u8; 16]; 3],
    red: Option<RedLimits<'_>>,
    [la16, lb16]: [&mut [u32; 16]; 2],
    [lqa16, lqb16]: [&mut [i16; 16]; 2],
) -> Measured16 {
    let first = eight(weights, [codes(r16, 0), codes(g16, 0), codes(b16, 0)]);
    let second = eight(weights, [codes(r16, 1), codes(g16, 1), codes(b16, 1)]);
    *la16 = bytemuck::cast([first.light[0], second.light[0]]);
    *lb16 = bytemuck::cast([first.light[1], second.light[1]]);
    *lqa16 = short_form(first.light[0], second.light[0]);
    *lqb16 = short_form(first.light[1], second.light[1]);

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
    let [lowest_a, highest_a, lowest_b, highest_b]: [u32; 4] =
        bytemuck::cast(_mm_blend_epi32::<0b1010>(lowest, highest));

    let mut candidates = [0_u16; 2];
    if let Some((gb16, limits)) = red {
        let [wr, _, _] = weights;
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
    }
    Measured16 {
        ranges: [(lowest_a, highest_a), (lowest_b, highest_b)],
        candidates,
    }
}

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
        super::measure_strip_dual_own_8_bits_with::<B_SUBSET, _>(
            |weights, codes, red, light, short| {
                measure_16::<B_SUBSET>(weights, codes, red, light, short)
            },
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
mod tests {
    use super::super::{
        DualWeight, FRACTION_BITS, Measured16, RedLimits, SHORT_FORM_BOUND, measure_16_plain,
        measure_strip_dual_own_8_bits_with,
    };
    use super::{measure_16_for_test, strip};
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
            // A word of the mask is empty, has empty quarters or single bits, or is full.
            let masks = (0..words)
                .map(|_| match random.below(6) {
                    0 => 0,
                    1 => u64::MAX,
                    2 => 1 << random.below(64),
                    3 => word(random) & 0xFFFF_0000_FFFF_0000,
                    4 => word(random) & 0x0000_FFFF_0000_0000,
                    _ => word(random),
                })
                .collect();
            let mut codes = || -> Vec<u8> {
                // Reddish stretches bring candidates for saturated red.
                (0..pixels).map(|_| random.code()).collect()
            };
            let mut codes = [codes(), codes(), codes()];
            for at in (0..pixels).step_by(16) {
                match random.below(6) {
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
                    _ => {}
                }
            }
            let cutoffs = |random: &mut Random| -> Vec<u32> {
                (0..random.below(4))
                    .map(|_| u32::try_from(random.below(1 << 24)).expect("32 bits"))
                    .collect()
            };
            let cutoffs = [cutoffs(random), cutoffs(random)];
            let lowest = cutoffs.each_ref().map(|cutoffs| {
                cutoffs
                    .iter()
                    .map(|&cutoff| if flag(random) { u32::MAX } else { cutoff / 2 })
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
                None => measure_strip_dual_own_8_bits_with::<B_SUBSET, _>(
                    measure_16_plain::<B_SUBSET>,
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

    #[test]
    fn a_strip_is_measured_as_the_plain_form_measures_it() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut random = Random(0x0739);
        for round in 0..600 {
            let weights = random.weights([THIRD, 1 << 36, 1 << 24, 1][round % 4]);
            let (width, rows) = [(64, 1), (64, 2), (192, 1), (192, 2), (128, 4)][round % 5];
            let strip = Strip::new(&mut random, width, rows);
            for subset in [false, true] {
                let (mut fast, mut plain) = (strip.clone(), strip.clone());
                let returned = if subset {
                    [
                        fast.measure::<true>(Some(avx2), &weights),
                        plain.measure::<true>(None, &weights),
                    ]
                } else {
                    [
                        fast.measure::<false>(Some(avx2), &weights),
                        plain.measure::<false>(None, &weights),
                    ]
                };
                assert_eq!(returned[0], returned[1], "round {round}, subset {subset}");
                assert!(fast == plain, "round {round}, subset {subset}");
                assert!(fast != strip, "round {round}: the strip stayed as it was");
            }
        }
    }
}
