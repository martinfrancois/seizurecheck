//! The conversion of a band of 8-bit 4:2:0 Y'CbCr, for processors with AVX2.
//!
//! [`band`] gives what `rgb_soa_and_masks_band_8_ycbcr_diff_inner` gives, the colours in a plane each with the
//! masks of change, 32 pixels of two rows at a time and without a branch inside a row: it converts every pixel and
//! then keeps the colours of the frame before where the plain form copies them. [`interleaved`] gives what
//! `rgb_band_into_8_plain` gives for the bands it takes, the three colours of a pixel side by side. The chroma
//! offsets come from the coefficients themselves instead of the tables, see [`Digits`]. The tests compare the
//! forms.

use core::arch::x86_64::{
    __m128i, __m256i, _mm_and_si128, _mm_cmpeq_epi8, _mm_cmpeq_epi64, _mm_set1_epi8,
    _mm_set1_epi64x, _mm_xor_si128, _mm256_add_epi32, _mm256_adds_epu8, _mm256_and_si256,
    _mm256_blendv_epi8, _mm256_castsi128_si256, _mm256_cmpeq_epi8, _mm256_cmpeq_epi64,
    _mm256_cvtepi8_epi16, _mm256_madd_epi16, _mm256_max_epi16, _mm256_max_epu8, _mm256_min_epu8,
    _mm256_movemask_epi8, _mm256_mullo_epi16, _mm256_or_si256, _mm256_packs_epi32,
    _mm256_permute2x128_si256, _mm256_permute4x64_epi64, _mm256_set1_epi8, _mm256_set1_epi16,
    _mm256_set1_epi32, _mm256_set1_epi64x, _mm256_setzero_si256, _mm256_shuffle_epi8,
    _mm256_shuffle_epi32, _mm256_srai_epi32, _mm256_sub_epi16, _mm256_subs_epu8,
    _mm256_unpackhi_epi16, _mm256_unpacklo_epi16,
};

use super::Coefficients;

/// The coefficients of one matrix and range as 16-bit digits, which a vector multiplies in one step.
///
/// A coefficient `k` has 30 bits after the point and is below 2 in size, so it is
/// `high * 65_536 + low` with both digits in 16 signed bits. For a chroma difference `d` the table holds
/// `(k * d + 2^29) >> 30`. With `a = high * d` and `b = low * d` that is
/// `(a + ((b + 2^29) >> 16)) >> 14`: the 16 bits that the inner shift drops are a fraction below 1 of
/// the unit of `a`, and the outer shift rounds down, so they can't change it. Green adds the
/// products of Cb and Cr before the shifts, as the table does.
#[derive(Clone, Copy)]
pub(super) struct Digits {
    /// For each of R', G' and B', the high digit for Cb and for Cr.
    high: [[i16; 2]; 3],
    /// The low digits in the same order.
    low: [[i16; 2]; 3],
}

impl Digits {
    pub(super) const fn new(coefficients: &Coefficients) -> Self {
        let red = split(coefficients.cr_to_red);
        let green_from_blue = split(-coefficients.cb_to_green);
        let green_from_red = split(-coefficients.cr_to_green);
        let blue = split(coefficients.cb_to_blue);
        Self {
            high: [
                [0, red.0],
                [green_from_blue.0, green_from_red.0],
                [blue.0, 0],
            ],
            low: [
                [0, red.1],
                [green_from_blue.1, green_from_red.1],
                [blue.1, 0],
            ],
        }
    }
}

/// The digits `(high, low)` of a coefficient, see [`Digits`].
#[expect(
    clippy::cast_possible_truncation,
    reason = "the low digit is the low 16 bits, and the assertion checks the high one"
)]
const fn split(coefficient: i64) -> (i16, i16) {
    let low = coefficient as i16;
    let high = (coefficient - low as i64) >> 16;
    assert!(high >= i16::MIN as i64 && high <= i16::MAX as i64);
    (high as i16, low)
}

/// The planes a band is converted from.
#[derive(Clone, Copy)]
pub(super) struct Band<'a> {
    /// The width of the frame in pixels, a multiple of 64.
    pub(super) width: usize,
    /// The rows of the band, an even number.
    pub(super) rows: usize,
    /// The first row of the band in the frame, an even number.
    pub(super) first_row: usize,
    /// The width of a chroma plane, half of `width`.
    pub(super) chroma_width: usize,
    /// Y', Cb and Cr of the whole frame.
    pub(super) now: [&'a [u8]; 3],
    /// Y', Cb and Cr of the whole frame before.
    pub(super) before: [&'a [u8]; 3],
    /// R', G' and B' of the band in the frame before.
    pub(super) colours_before: [&'a [u8]; 3],
}

/// The vectors that stay the same for a whole band.
struct Constants {
    /// Per channel the high digits for Cb and Cr, in every 32 bits.
    high: [__m256i; 3],
    /// The low digits likewise.
    low: [__m256i; 3],
    /// The lowest code value that the masks of light tell apart, in every byte.
    floor: __m256i,
}

#[inline]
#[target_feature(enable = "avx2")]
fn constants(digits: &Digits, low: u8) -> Constants {
    let pair = |[blue, red]: [i16; 2]| {
        _mm256_set1_epi32((i32::from(red) << 16) | i32::from(blue.cast_unsigned()))
    };
    Constants {
        high: digits.high.map(pair),
        low: digits.low.map(pair),
        floor: _mm256_set1_epi8(low.cast_signed()),
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn load(bytes: &[u8; 32]) -> __m256i {
    bytemuck::cast(*bytes)
}

#[inline]
#[target_feature(enable = "avx2")]
fn load_half(bytes: &[u8; 16]) -> __m128i {
    bytemuck::cast(*bytes)
}

/// The offsets of 16 chroma pairs for one channel as 16-bit numbers, in the order of the pairs.
#[inline]
#[target_feature(enable = "avx2")]
fn offsets(pairs: [__m256i; 2], high: __m256i, low: __m256i) -> __m256i {
    let [first, second] = pairs;
    let half = _mm256_set1_epi32(1 << 29);
    let carried =
        |pairs| _mm256_srai_epi32::<16>(_mm256_add_epi32(_mm256_madd_epi16(pairs, low), half));
    let whole = |pairs| {
        _mm256_srai_epi32::<14>(_mm256_add_epi32(
            _mm256_madd_epi16(pairs, high),
            carried(pairs),
        ))
    };
    // Both steps work within each half of a vector, so packing restores the order of the pairs.
    _mm256_packs_epi32(whole(first), whole(second))
}

/// `Cb - 128` and `Cr - 128` of 16 chroma pairs, side by side in 32 bits for each pair: the first
/// vector holds pairs 0 to 3 and 8 to 11, the second the others.
#[inline]
#[target_feature(enable = "avx2")]
fn differences(cb: __m128i, cr: __m128i) -> [__m256i; 2] {
    let centre = _mm_set1_epi8(i8::MIN);
    let cb = _mm256_cvtepi8_epi16(_mm_xor_si128(cb, centre));
    let cr = _mm256_cvtepi8_epi16(_mm_xor_si128(cr, centre));
    [_mm256_unpacklo_epi16(cb, cr), _mm256_unpackhi_epi16(cb, cr)]
}

/// What one channel adds to the luma of 32 pixels and what it takes away, in bytes. One of the two
/// is zero for each pixel. An offset is at most 241 in size, so it fits a byte, and adding and
/// taking away with saturation limits the sum to 0 and 255 as the plain form does.
#[inline]
#[target_feature(enable = "avx2")]
fn both_ways(offsets: __m256i) -> (__m256i, __m256i) {
    // Each pair of bytes gets the low byte of its 16-bit number: one chroma pair covers two pixels.
    let twice = _mm256_set1_epi16(0x0101);
    let added = _mm256_max_epi16(offsets, _mm256_setzero_si256());
    let taken = _mm256_sub_epi16(added, offsets);
    (
        _mm256_mullo_epi16(added, twice),
        _mm256_mullo_epi16(taken, twice),
    )
}

/// The five masks of 32 pixels of one row, and their colours written to `out`.
#[inline]
#[target_feature(enable = "avx2")]
fn row<const HAS_SC: bool>(
    ways: &[(__m256i, __m256i); 3],
    same_chroma: __m256i,
    floor: __m256i,
    [luma, luma_before]: [&[u8; 32]; 2],
    before: [&[u8; 32]; 3],
    out: [&mut [u8; 32]; 3],
) -> [u32; 5] {
    let luma = load(luma);
    // Whether all 16 pixels of each half have the luma of the frame before. The plain form copies
    // the colours of the frame before then, when the chroma is the same too.
    let same = _mm256_cmpeq_epi8(luma, load(luma_before));
    let same = _mm256_cmpeq_epi64(same, _mm256_set1_epi64x(-1));
    let same = _mm256_and_si256(same, _mm256_shuffle_epi32::<0b01_00_11_10>(same));
    let kept = _mm256_and_si256(same, same_chroma);

    let [red_before, green_before, blue_before] =
        [load(before[0]), load(before[1]), load(before[2])];
    let colour = |(added, taken): (__m256i, __m256i), before: __m256i| {
        let converted = _mm256_subs_epu8(_mm256_adds_epu8(luma, added), taken);
        _mm256_blendv_epi8(converted, before, kept)
    };
    let red = colour(ways[0], red_before);
    let green = colour(ways[1], green_before);
    let blue = colour(ways[2], blue_before);
    let [out_red, out_green, out_blue] = out;
    *out_red = bytemuck::cast(red);
    *out_green = bytemuck::cast(green);
    *out_blue = bytemuck::cast(blue);

    let bits = |mask: __m256i| _mm256_movemask_epi8(mask).cast_unsigned();
    let all = |a: __m256i, b: __m256i, c: __m256i| _mm256_and_si256(_mm256_and_si256(a, b), c);
    let changed = !bits(all(
        _mm256_cmpeq_epi8(red, red_before),
        _mm256_cmpeq_epi8(green, green_before),
        _mm256_cmpeq_epi8(blue, blue_before),
    ));
    if !HAS_SC {
        return [changed, changed, 0, 0, 0];
    }
    // A channel keeps its light when both codes are equal once those below the floor count as the floor.
    let lit = |now: __m256i, before: __m256i| {
        _mm256_cmpeq_epi8(_mm256_max_epu8(now, floor), _mm256_max_epu8(before, floor))
    };
    let (red_same, green_same, blue_same) = (
        lit(red, red_before),
        lit(green, green_before),
        lit(blue, blue_before),
    );
    let light = !bits(all(red_same, green_same, blue_same));
    // Two or three channels changed where fewer than two stayed.
    let two_stayed = _mm256_or_si256(
        _mm256_and_si256(red_same, green_same),
        _mm256_and_si256(_mm256_or_si256(red_same, green_same), blue_same),
    );
    let multi = !bits(two_stayed);
    // Towards red: red changed and rose, or green or blue changed and fell.
    let not_above = |a: __m256i, b: __m256i| _mm256_cmpeq_epi8(_mm256_min_epu8(a, b), a);
    let toward = !bits(all(
        _mm256_or_si256(red_same, not_above(red, red_before)),
        _mm256_or_si256(green_same, not_above(green_before, green)),
        _mm256_or_si256(blue_same, not_above(blue_before, blue)),
    ));
    [changed, light, light & !multi, multi, toward]
}

/// Two rows of `width` bytes, which start at `from`, each in its stretches of 64 pixels.
#[inline]
fn two_rows(plane: &[u8], from: usize, width: usize) -> [&[[u8; 64]]; 2] {
    let (upper, lower) = plane[from..from + 2 * width].split_at(width);
    [
        &upper.as_chunks().0[..width / 64],
        &lower.as_chunks().0[..width / 64],
    ]
}

/// As [`two_rows`], to write to.
#[inline]
fn two_rows_mut(plane: &mut [u8], from: usize, width: usize) -> [&mut [[u8; 64]]; 2] {
    let (upper, lower) = plane[from..from + 2 * width].split_at_mut(width);
    [
        &mut upper.as_chunks_mut().0[..width / 64],
        &mut lower.as_chunks_mut().0[..width / 64],
    ]
}

/// The row of chroma that starts at `from`, in the stretches that belong to 64 pixels each.
#[inline]
fn chroma_row(plane: &[u8], from: usize, width: usize) -> &[[u8; 32]] {
    &plane[from..from + width / 2].as_chunks().0[..width / 64]
}

/// Half `half` of a stretch of 64 pixels.
#[inline]
fn half_of(stretch: &[u8; 64], half: usize) -> &[u8; 32] {
    &stretch.as_chunks().0[half]
}

fearless_simd::kernel!(
    /// Converts `band` into `colours` and fills the five masks of change, as
    /// `rgb_soa_and_masks_band_8_ycbcr_diff_inner` does. Returns the same two sums.
    pub(super) fn band<const HAS_SC: bool>(
        avx2: Avx2,
        digits: &Digits,
        band: &Band<'_>,
        low: u8,
        colours: [&mut [u8]; 3],
        masks: [&mut [u64]; 5],
    ) -> (u64, u64) {
        let Band {
            width,
            rows,
            first_row,
            chroma_width,
            now: [luma, cb, cr],
            before: [luma_before, cb_before, cr_before],
            colours_before: [red_before, green_before, blue_before],
        } = *band;
        let constants = constants(digits, low);
        let words = width / 64;
        let [red, green, blue] = colours;
        let mut masks = masks;
        let mut any = [0_u64; 2];
        for pair in 0..rows / 2 {
            let line = first_row + 2 * pair;
            let chroma_from = (line / 2) * chroma_width;
            let cb = chroma_row(cb, chroma_from, width);
            let cr = chroma_row(cr, chroma_from, width);
            let cb_before = chroma_row(cb_before, chroma_from, width);
            let cr_before = chroma_row(cr_before, chroma_from, width);
            let from = 2 * pair * width;
            let luma = two_rows(luma, line * width, width);
            let luma_before = two_rows(luma_before, line * width, width);
            let red_before = two_rows(red_before, from, width);
            let green_before = two_rows(green_before, from, width);
            let blue_before = two_rows(blue_before, from, width);
            let red = two_rows_mut(red, from, width);
            let green = two_rows_mut(green, from, width);
            let blue = two_rows_mut(blue, from, width);
            let words_from = 2 * pair * words;
            for word in 0..words {
                // The masks of the upper row and of the lower one.
                let mut found = [[0_u64; 5]; 2];
                for half in 0..2 {
                    let now_cb = load_half(&cb[word].as_chunks().0[half]);
                    let now_cr = load_half(&cr[word].as_chunks().0[half]);
                    let pairs = differences(now_cb, now_cr);
                    let ways = [
                        both_ways(offsets(pairs, constants.high[0], constants.low[0])),
                        both_ways(offsets(pairs, constants.high[1], constants.low[1])),
                        both_ways(offsets(pairs, constants.high[2], constants.low[2])),
                    ];
                    // Whether all 8 pairs of each half have the chroma of the frame before, spread
                    // over the 16 pixels they cover.
                    let same = _mm_and_si128(
                        _mm_cmpeq_epi8(now_cb, load_half(&cb_before[word].as_chunks().0[half])),
                        _mm_cmpeq_epi8(now_cr, load_half(&cr_before[word].as_chunks().0[half])),
                    );
                    let same = _mm_cmpeq_epi64(same, _mm_set1_epi64x(-1));
                    let same_chroma =
                        _mm256_permute4x64_epi64::<0b01_01_00_00>(_mm256_castsi128_si256(same));
                    // The two rows share the chroma, so a stretch is taken in both before the next.
                    for (lower, found) in found.iter_mut().enumerate() {
                        let masks = row::<HAS_SC>(
                            &ways,
                            same_chroma,
                            constants.floor,
                            [
                                half_of(&luma[lower][word], half),
                                half_of(&luma_before[lower][word], half),
                            ],
                            [
                                half_of(&red_before[lower][word], half),
                                half_of(&green_before[lower][word], half),
                                half_of(&blue_before[lower][word], half),
                            ],
                            [
                                &mut red[lower][word].as_chunks_mut().0[half],
                                &mut green[lower][word].as_chunks_mut().0[half],
                                &mut blue[lower][word].as_chunks_mut().0[half],
                            ],
                        );
                        for (sum, mask) in found.iter_mut().zip(masks) {
                            *sum |= u64::from(mask) << (32 * half);
                        }
                    }
                }
                for (lower, found) in found.iter().enumerate() {
                    let at = words_from + lower * words + word;
                    for (mask, found) in masks.iter_mut().zip(found) {
                        mask[at] = *found;
                    }
                    any[0] |= found[0];
                    any[1] |= found[1];
                }
            }
        }
        (any[0], any[1])
    }
);

/// For each of R', G' and B' and each third of the 48 bytes that 16 interleaved pixels take, the pixel
/// whose code a byte of that third holds, or -1 for a byte of another channel.
const PLACES: [[[i8; 16]; 3]; 3] = {
    let mut places = [[[-1_i8; 16]; 3]; 3];
    let mut byte = 0;
    let mut pixel = 0_i8;
    while byte < 48 {
        places[byte % 3][byte / 16][byte % 16] = pixel;
        byte += 1;
        if byte.is_multiple_of(3) {
            pixel += 1;
        }
    }
    places
};

/// [`PLACES`] for both halves of a vector, which are shuffled apart.
#[inline]
#[target_feature(enable = "avx2")]
fn places() -> [[__m256i; 3]; 3] {
    PLACES.map(|channel| channel.map(|third| bytemuck::cast([third, third])))
}

/// The colours of 32 pixels with luma `luma`, side by side for each pixel.
#[inline]
#[target_feature(enable = "avx2")]
fn interleave(
    places: &[[__m256i; 3]; 3],
    ways: &[(__m256i, __m256i); 3],
    luma: __m256i,
) -> [[u8; 3]; 32] {
    let colour =
        |(added, taken): (__m256i, __m256i)| _mm256_subs_epu8(_mm256_adds_epu8(luma, added), taken);
    let (red, green, blue) = (colour(ways[0]), colour(ways[1]), colour(ways[2]));
    // A third of the bytes of pixels 0 to 15 in the lower half, of pixels 16 to 31 in the upper one.
    let third = |part: usize| {
        _mm256_or_si256(
            _mm256_or_si256(
                _mm256_shuffle_epi8(red, places[0][part]),
                _mm256_shuffle_epi8(green, places[1][part]),
            ),
            _mm256_shuffle_epi8(blue, places[2][part]),
        )
    };
    let (first, second, last) = (third(0), third(1), third(2));
    bytemuck::cast([
        _mm256_permute2x128_si256::<0x20>(first, second),
        _mm256_permute2x128_si256::<0x30>(last, first),
        _mm256_permute2x128_si256::<0x31>(second, last),
    ])
}

fearless_simd::kernel!(
    /// Converts rows of `width` pixels, a multiple of 32, into `out`. Two rows of `luma` share each row
    /// of `cb` and `cr`, which has `width / 2` samples. Gives what `rgb_band_into_8_plain` gives for
    /// such rows.
    pub(super) fn interleaved(
        avx2: Avx2,
        digits: &Digits,
        width: usize,
        luma: &[u8],
        cb: &[u8],
        cr: &[u8],
        out: &mut [[u8; 3]],
    ) {
        let constants = constants(digits, 0);
        let places = places();
        let stretches = width / 32;
        let pairs_of_rows = luma
            .chunks_exact(2 * width)
            .zip(out.chunks_exact_mut(2 * width))
            .zip(cb.chunks_exact(width / 2).zip(cr.chunks_exact(width / 2)));
        for ((luma, out), (cb, cr)) in pairs_of_rows {
            let (upper, lower) = luma.split_at(width);
            let (upper, lower) = (
                &upper.as_chunks::<32>().0[..stretches],
                &lower.as_chunks::<32>().0[..stretches],
            );
            let (out_upper, out_lower) = out.split_at_mut(width);
            let (out_upper, out_lower) = (
                &mut out_upper.as_chunks_mut::<32>().0[..stretches],
                &mut out_lower.as_chunks_mut::<32>().0[..stretches],
            );
            let cb = &cb.as_chunks::<16>().0[..stretches];
            let cr = &cr.as_chunks::<16>().0[..stretches];
            for stretch in 0..stretches {
                let pairs = differences(load_half(&cb[stretch]), load_half(&cr[stretch]));
                let ways = [
                    both_ways(offsets(pairs, constants.high[0], constants.low[0])),
                    both_ways(offsets(pairs, constants.high[1], constants.low[1])),
                    both_ways(offsets(pairs, constants.high[2], constants.low[2])),
                ];
                out_upper[stretch] = interleave(&places, &ways, load(&upper[stretch]));
                out_lower[stretch] = interleave(&places, &ways, load(&lower[stretch]));
            }
        }
    }
);

#[cfg(test)]
fearless_simd::kernel!(
    /// The offsets of 16 chroma pairs for R', G' and B'.
    fn offsets_of(avx2: Avx2, digits: &Digits, cb: &[u8; 16], cr: &[u8; 16]) -> [[i16; 16]; 3] {
        let constants = constants(digits, 0);
        let pairs = differences(load_half(cb), load_half(cr));
        [0, 1, 2].map(|channel| {
            bytemuck::cast(offsets(
                pairs,
                constants.high[channel],
                constants.low[channel],
            ))
        })
    }
);

#[cfg(test)]
mod tests {
    use super::super::{
        Coefficients, Table8, rgb_band_into_8, rgb_band_into_8_plain,
        rgb_soa_and_masks_band_8_ycbcr_diff_inner, table8,
    };
    use super::{Band, Digits, band, interleaved, offsets_of};
    use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use crate::frame::{
        BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
    };

    fn tables() -> Vec<(Matrix, Range, &'static Table8)> {
        let mut all = Vec::new();
        for matrix in [
            Matrix::Fcc,
            Matrix::Bt601,
            Matrix::Bt709,
            Matrix::Bt2020NonConstant,
        ] {
            for range in [Range::Narrow, Range::Full] {
                all.push((matrix, range, table8(matrix, range).expect("a table")));
            }
        }
        all
    }

    fn digits(table: &Table8) -> Digits {
        let coefficients: &Coefficients = &table.coefficients;
        Digits::new(coefficients)
    }

    #[test]
    fn the_digits_give_the_offsets_of_the_tables_for_every_chroma_pair() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        for (matrix, range, table) in tables() {
            let digits = digits(table);
            for cb in 0..=255_u8 {
                // 16 values of Cr beside one of Cb, then the same with the two swapped, so that
                // every place in the vector sees every pair.
                for first in (0..=255_u8).step_by(16) {
                    let along: [u8; 16] =
                        core::array::from_fn(|k| first + u8::try_from(k).expect("below 16"));
                    for swapped in [false, true] {
                        let (blue, red) = if swapped {
                            (along, [cb; 16])
                        } else {
                            ([cb; 16], along)
                        };
                        let got = offsets_of(avx2, &digits, &blue, &red);
                        for k in 0..16 {
                            let expected = table.chroma_offsets_u8(blue[k], red[k]);
                            assert_eq!(
                                [got[0][k], got[1][k], got[2][k]],
                                expected,
                                "{matrix:?} {range:?} Cb {} Cr {}",
                                blue[k],
                                red[k]
                            );
                        }
                    }
                }
            }
        }
    }

    /// A generator of the xorshift family, so that a failure repeats.
    struct Random(u64);

    impl Random {
        fn word(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn bytes(&mut self, count: usize) -> Vec<u8> {
            (0..count).map(|_| self.word().to_le_bytes()[3]).collect()
        }
    }

    /// Planes of a frame and of the frame before it, where stretches of 16 pixels stay the same,
    /// have neutral chroma or hold the ends of the range.
    struct Planes {
        now: [Vec<u8>; 3],
        before: [Vec<u8>; 3],
        colours_before: [Vec<u8>; 3],
    }

    fn planes(random: &mut Random, width: usize, height: usize) -> Planes {
        let chroma = (width / 2) * (height / 2);
        let mut before = [
            random.bytes(width * height),
            random.bytes(chroma),
            random.bytes(chroma),
        ];
        let mut now = [
            random.bytes(width * height),
            random.bytes(chroma),
            random.bytes(chroma),
        ];
        for row in (0..height).step_by(2) {
            for block in 0..width / 16 {
                let luma = [row * width + block * 16, (row + 1) * width + block * 16];
                let pairs = (row / 2) * (width / 2) + block * 8;
                let choice = random.word() % 16;
                // The chroma of the frame before, with both rows of luma, one of them or none.
                if choice < 6 {
                    for plane in 1..3 {
                        now[plane][pairs..pairs + 8]
                            .copy_from_slice(&before[plane][pairs..pairs + 8]);
                    }
                    for (line, at) in luma.into_iter().enumerate() {
                        if choice & (1 << line) != 0 {
                            now[0][at..at + 16].copy_from_slice(&before[0][at..at + 16]);
                        }
                    }
                }
                match choice {
                    // Neutral chroma now, before or in both frames, the last with one row of
                    // luma as it was.
                    6 => {
                        now[1][pairs..pairs + 8].fill(128);
                        now[2][pairs..pairs + 8].fill(128);
                    }
                    7 => {
                        before[1][pairs..pairs + 8].fill(128);
                        before[2][pairs..pairs + 8].fill(128);
                    }
                    8 => {
                        for frame in [&mut now, &mut before] {
                            frame[1][pairs..pairs + 8].fill(128);
                            frame[2][pairs..pairs + 8].fill(128);
                        }
                        now[0][luma[0]..luma[0] + 16]
                            .copy_from_slice(&before[0][luma[0]..luma[0] + 16]);
                    }
                    // The ends of the range in every plane.
                    9 => {
                        for (plane, value) in [(0, 255), (1, 0), (2, 255)] {
                            let at = if plane == 0 { luma[0] } else { pairs };
                            let length = if plane == 0 { 16 } else { 8 };
                            now[plane][at..at + length].fill(value);
                        }
                    }
                    10 => {
                        for (plane, value) in [(0, 0), (1, 255), (2, 0)] {
                            let at = if plane == 0 { luma[1] } else { pairs };
                            let length = if plane == 0 { 16 } else { 8 };
                            now[plane][at..at + length].fill(value);
                        }
                    }
                    _ => {}
                }
            }
        }
        // The colours of the frame before are not those of its planes: the kept ones must be copied.
        let colours_before = [
            random.bytes(width * height),
            random.bytes(width * height),
            random.bytes(width * height),
        ];
        Planes {
            now,
            before,
            colours_before,
        }
    }

    type Converted = ([Vec<u8>; 3], [Vec<u64>; 5], (u64, u64));

    fn plain<const HAS_SC: bool>(
        table: &Table8,
        planes: &Planes,
        width: usize,
        first_row: usize,
        rows: usize,
        low: u8,
    ) -> Converted {
        let pixels = rows * width;
        let from = first_row * width;
        let [mut r, mut g, mut b] = [0; 3].map(|_| vec![0_u8; pixels]);
        let [mut m0, mut m1, mut m2, mut m3, mut m4] = [0; 5].map(|_| vec![u64::MAX; pixels / 64]);
        let sums = rgb_soa_and_masks_band_8_ycbcr_diff_inner::<HAS_SC>(
            table,
            width,
            rows,
            first_row,
            width / 2,
            &planes.now[0],
            &planes.now[1],
            &planes.now[2],
            &planes.before[0],
            &planes.before[1],
            &planes.before[2],
            &planes.colours_before[0][from..from + pixels],
            &planes.colours_before[1][from..from + pixels],
            &planes.colours_before[2][from..from + pixels],
            &mut r,
            &mut g,
            &mut b,
            low,
            &mut m0,
            &mut m1,
            &mut m2,
            &mut m3,
            &mut m4,
        );
        ([r, g, b], [m0, m1, m2, m3, m4], sums)
    }

    fn wide<const HAS_SC: bool>(
        avx2: crate::simd::Avx2,
        table: &Table8,
        planes: &Planes,
        width: usize,
        first_row: usize,
        rows: usize,
        low: u8,
    ) -> Converted {
        let pixels = rows * width;
        let from = first_row * width;
        let [mut r, mut g, mut b] = [0; 3].map(|_| vec![0_u8; pixels]);
        let [mut m0, mut m1, mut m2, mut m3, mut m4] = [0; 5].map(|_| vec![u64::MAX; pixels / 64]);
        let source = Band {
            width,
            rows,
            first_row,
            chroma_width: width / 2,
            now: planes.now.each_ref().map(Vec::as_slice),
            before: planes.before.each_ref().map(Vec::as_slice),
            colours_before: planes
                .colours_before
                .each_ref()
                .map(|plane| &plane[from..from + pixels]),
        };
        let sums = band::<HAS_SC>(
            avx2,
            &digits(table),
            &source,
            low,
            [&mut r, &mut g, &mut b],
            [&mut m0, &mut m1, &mut m2, &mut m3, &mut m4],
        );
        ([r, g, b], [m0, m1, m2, m3, m4], sums)
    }

    /// A 4:2:0 frame of 8 bits with the given planes.
    fn frame(
        matrix: Matrix,
        range: Range,
        width: usize,
        height: usize,
        planes: &[Vec<u8>; 3],
    ) -> Frame {
        let format = FrameFormat {
            width: u32::try_from(width).expect("a small width"),
            height: u32::try_from(height).expect("a small height"),
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix,
                range,
            },
            field_order: FieldOrder::Progressive,
        };
        let timestamp = Timestamp {
            pts: 0,
            time_base: TimeBase::new(1, 25).expect("a time base"),
        };
        let [y, cb, cr] = planes.clone();
        let pixels = Pixels::PlanarYCbCr8 {
            y,
            cb,
            cr,
            subsampling: ChromaSubsampling::Cs420,
        };
        Frame::new(format, timestamp, pixels).expect("a frame")
    }

    #[test]
    fn interleaved_rows_are_converted_as_the_plain_form_converts_them() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut random = Random(0x0739_5EED_1234_5677);
        for (matrix, range, table) in tables() {
            for (width, height) in [(32, 2), (96, 6), (160, 4)] {
                let planes = planes(&mut random, width, height);
                let frame = frame(matrix, range, width, height, &planes.now);
                for first_row in (0..height).step_by(2) {
                    for rows in (2..=height - first_row).step_by(2) {
                        let mut expected = vec![[1_u8; 3]; rows * width];
                        rgb_band_into_8_plain(&frame, first_row, &mut expected);
                        let mut got = vec![[2_u8; 3]; rows * width];
                        let end_row = first_row + rows;
                        let luma = first_row * width..end_row * width;
                        let chroma = (first_row / 2) * (width / 2)..(end_row / 2) * (width / 2);
                        interleaved(
                            avx2,
                            &digits(table),
                            width,
                            &planes.now[0][luma],
                            &planes.now[1][chroma.clone()],
                            &planes.now[2][chroma],
                            &mut got,
                        );
                        assert!(
                            got == expected,
                            "{matrix:?} {range:?} {width}x{height} rows {first_row}+{rows}"
                        );
                    }
                }
            }
        }
    }

    /// Whatever the width, the first row and the number of rows, the band is the one of the plain
    /// form: the form for AVX2 takes only what it can.
    #[test]
    fn a_band_of_any_shape_is_converted_as_the_plain_form_converts_it() {
        let mut random = Random(0x0739_0BAD_5EED_0001);
        for (matrix, range, _) in tables() {
            for (width, height) in [(32_usize, 5_usize), (48, 4), (64, 6), (34, 4), (16, 2)] {
                // The planes of a width that the helper can fill, cut to the frame.
                let wide = planes(&mut random, 64, 6);
                let chroma = (width.div_ceil(2), height.div_ceil(2));
                let cut = [
                    wide.now[0][..width * height].to_vec(),
                    wide.now[1][..chroma.0 * chroma.1].to_vec(),
                    wide.now[2][..chroma.0 * chroma.1].to_vec(),
                ];
                let frame = frame(matrix, range, width, height, &cut);
                for first_row in 0..height {
                    for rows in 1..=height - first_row {
                        let mut expected = vec![[1_u8; 3]; rows * width];
                        rgb_band_into_8_plain(&frame, first_row, &mut expected);
                        let mut got = vec![[2_u8; 3]; rows * width];
                        rgb_band_into_8(&frame, first_row, &mut got);
                        assert!(
                            got == expected,
                            "{matrix:?} {range:?} {width}x{height} rows {first_row}+{rows}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_band_is_converted_as_the_plain_form_converts_it() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        for (matrix, range, table) in tables() {
            for (width, height) in [(64, 2), (128, 6), (192, 4)] {
                let planes = planes(&mut random, width, height);
                for first_row in (0..height).step_by(2) {
                    for rows in (2..=height - first_row).step_by(2) {
                        for low in [0, 16, 180, 255] {
                            assert!(
                                plain::<true>(table, &planes, width, first_row, rows, low)
                                    == wide::<true>(
                                        avx2, table, &planes, width, first_row, rows, low
                                    ),
                                "{matrix:?} {range:?} {width}x{height} rows {first_row}+{rows} low {low}"
                            );
                        }
                        assert!(
                            plain::<false>(table, &planes, width, first_row, rows, 0)
                                == wide::<false>(avx2, table, &planes, width, first_row, rows, 0),
                            "{matrix:?} {range:?} {width}x{height} rows {first_row}+{rows}"
                        );
                    }
                }
            }
        }
    }
}
