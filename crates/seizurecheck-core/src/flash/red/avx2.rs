//! The red check's loops for processors with AVX2.

use core::arch::x86_64::{
    __m256i, _mm256_add_epi8, _mm256_add_epi16, _mm256_and_si256, _mm256_blendv_epi8,
    _mm256_cmpeq_epi8, _mm256_cmpeq_epi16, _mm256_cmpgt_epi16, _mm256_maddubs_epi16,
    _mm256_max_epi16, _mm256_max_epu8, _mm256_max_epu16, _mm256_min_epu8, _mm256_movemask_epi8,
    _mm256_mulhi_epu16, _mm256_mullo_epi16, _mm256_or_si256, _mm256_packs_epi16,
    _mm256_packus_epi16, _mm256_permute2x128_si256, _mm256_set1_epi8, _mm256_set1_epi16,
    _mm256_setr_epi64x, _mm256_setzero_si256, _mm256_shuffle_epi8, _mm256_slli_epi16,
    _mm256_srai_epi16, _mm256_srli_epi16, _mm256_subs_epu8, _mm256_subs_epu16, _mm256_testz_si256,
    _mm256_unpackhi_epi8, _mm256_unpacklo_epi8, _mm256_xor_si256,
};

use fearless_simd::prelude::*;
use fearless_simd::{u8x32, u16x16};

use super::near::{LIMITS, UNIT};
use super::packed::{AFTER_RED, CELL, COARSE, NO_LOWEST, STEPS};
use super::{SHARE_DARK, SHARE_WAS_TURNING_BIT};
use crate::flash::clock::FrameNumber;
use crate::flash::code_share::{CHORDS, COMPARED_BITS, MARGIN};
use crate::photometry::CodeSteps;

/// The pixels of a block whose state the vector tests cannot tell to stay as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Open {
    /// Pixels that need a closer look, none of them red now.
    pub(super) pixels: u64,
    /// The pixels of the block whose word is not that of a lowest share before any red: those
    /// after a red and the dark ones.
    pub(super) marked: u64,
    /// The dark pixels of the block.
    pub(super) dark: u64,
    /// The pixels within 1/5 of the red they have shown.
    pub(super) near: u64,
    /// Whether the word of a pixel has changed.
    pub(super) changed: bool,
}

/// Two `i8` or `u8` factors for each pair of bytes.
#[inline]
#[target_feature(enable = "avx2")]
fn byte_pair(first: u16, second: u16) -> __m256i {
    _mm256_set1_epi16((first | (second << 8)).cast_signed())
}

#[inline]
#[target_feature(enable = "avx2")]
fn all_16(value: u16) -> __m256i {
    _mm256_set1_epi16(value.cast_signed())
}

/// The bytes of a pair of 16-bit masks, as the codes of 32 pixels lie.
#[inline]
#[target_feature(enable = "avx2")]
fn bits(low: __m256i, high: __m256i) -> u64 {
    u64::from(_mm256_movemask_epi8(_mm256_packs_epi16(low, high)).cast_unsigned())
}

/// [`CodeSteps::surely_above`] for 16 pixels: `pairs` holds the larger and the smaller of green
/// and blue less 128, `red` the red code in the high byte, and `doubled` twice the stored step.
#[inline]
#[target_feature(enable = "avx2")]
fn above(pairs: __m256i, red: __m256i, doubled: __m256i) -> __m256i {
    // `_mm256_maddubs_epi16` takes signed values, so the codes go in less 128 and the sum gets
    // the missing part back.
    let [first, second, third] = CHORDS.map(|(m, n)| {
        let sum = _mm256_maddubs_epi16(byte_pair(m, n), pairs);
        _mm256_add_epi16(sum, all_16((m + n) * 128))
    });
    let norm = _mm256_max_epu16(_mm256_max_epu16(first, second), third);
    let bound = _mm256_add_epi16(_mm256_mulhi_epu16(norm, doubled), all_16(MARGIN));
    let red = _mm256_srli_epi16::<{ 8 - COMPARED_BITS.cast_signed() }>(red);
    _mm256_cmpgt_epi16(red, bound)
}

/// Twice the step of 16 words, given `twice` the words: that of its bound where a pixel is marked.
#[inline]
#[target_feature(enable = "avx2")]
fn twice_step(words: __m256i, twice: __m256i) -> __m256i {
    let bound = _mm256_and_si256(_mm256_srli_epi16::<8>(words), all_16(NO_LOWEST));
    let [first, each, coarse] = STEPS.map(|step| all_16(2 * step));
    let step = _mm256_add_epi16(_mm256_mullo_epi16(bound, each), first);
    let above = _mm256_subs_epu16(bound, all_16(COARSE));
    let step = _mm256_add_epi16(_mm256_mullo_epi16(above, coarse), step);
    _mm256_blendv_epi8(twice, step, _mm256_srai_epi16::<15>(twice))
}

/// [`super::near::tests::near`] for 32 pixels: whether the colours with the codes above black
/// `red`, `green` and `blue` are near the reds in the cells of the words. All four vectors of 16
/// bits have the order of the unpacked bytes.
#[inline]
#[target_feature(enable = "avx2")]
fn near([red, green, blue]: [__m256i; 3], word_low: __m256i, word_high: __m256i) -> __m256i {
    let zero = _mm256_setzero_si256();
    let nibble = _mm256_set1_epi8(15);
    let cells = _mm256_packus_epi16(
        _mm256_and_si256(word_low, all_16(CELL)),
        _mm256_and_si256(word_high, all_16(CELL)),
    );
    let columns = _mm256_and_si256(_mm256_srli_epi16::<4>(cells), nibble);
    let rows = _mm256_and_si256(cells, nibble);
    let codes_low = _mm256_unpacklo_epi8(green, blue);
    let codes_high = _mm256_unpackhi_epi8(green, blue);
    let [first, second, third] = LIMITS.map(|line| {
        let [m, n] = line.map(|[of_columns, of_rows]| {
            _mm256_add_epi8(
                _mm256_shuffle_epi8(both_halves(of_columns), columns),
                _mm256_shuffle_epi8(both_halves(of_rows), rows),
            )
        });
        [
            _mm256_maddubs_epi16(codes_low, _mm256_unpacklo_epi8(m, n)),
            _mm256_maddubs_epi16(codes_high, _mm256_unpackhi_epi8(m, n)),
        ]
    });
    // 256 times the red code, divided down to [`UNIT`] times.
    let limit = [
        _mm256_unpacklo_epi8(zero, red),
        _mm256_unpackhi_epi8(zero, red),
    ]
    .map(|red| _mm256_srli_epi16::<{ 8 - UNIT.ilog2().cast_signed() }>(red));
    let most =
        |half: usize| _mm256_max_epi16(_mm256_max_epi16(first[half], second[half]), third[half]);
    _mm256_packs_epi16(
        _mm256_cmpgt_epi16(limit[0], most(0)),
        _mm256_cmpgt_epi16(limit[1], most(1)),
    )
}

/// The same 16 bytes in both halves of a vector, for `_mm256_shuffle_epi8`.
#[inline]
#[target_feature(enable = "avx2")]
fn both_halves(bytes: [i8; 16]) -> __m256i {
    let [low, high] = [0, 8].map(|at| {
        let part: [i8; 8] = bytes[at..at + 8].try_into().unwrap_or_default();
        i64::from_le_bytes(part.map(i8::cast_unsigned))
    });
    _mm256_setr_epi64x(low, high, low, high)
}

/// The planes of a band and what each of its blocks needs looked at.
#[derive(Clone, Copy)]
pub(super) struct Planes<'a> {
    pub(super) red: &'a [u8],
    pub(super) green: &'a [u8],
    pub(super) blue: &'a [u8],
    /// The pixels of each block to test: those that have changed and are not red.
    pub(super) tested: &'a [u64],
    /// The pixels of each block that were red in the frame before, or none of any block.
    pub(super) were_red: Option<&'a [u64]>,
}

fearless_simd::kernel! {
    /// Tests the pixels of each block of 64 whose red share may have stayed above the lowest one
    /// it is compared with, and which are still near their last red if they have shown one. Their
    /// state stays as it is, except that a pixel that had the lowest share in the frame before
    /// keeps that frame as the origin. `open` gets the pixels the tests do not settle.
    pub(super) fn settle(
        avx2: Avx2,
        steps: &CodeSteps,
        planes: Planes<'_>,
        words: &mut [u16],
        origins: &mut [FrameNumber],
        number: FrameNumber,
        open: &mut [Open],
    ) {
        let Planes { red, green, blue, tested, were_red } = planes;
        let black = _mm256_set1_epi8(steps.black.cast_signed());
        let zero = _mm256_setzero_si256();
        let sign = _mm256_set1_epi8(i8::MIN);
        let blocks = red.as_chunks::<64>().0.iter()
            .zip(green.as_chunks::<64>().0)
            .zip(blue.as_chunks::<64>().0)
            .zip(words.as_chunks_mut::<64>().0)
            .zip(origins.as_chunks_mut::<64>().0)
            .zip(tested)
            .zip(open)
            .enumerate();
        for (block, ((((((red, green), blue), words), origins), &tested), open)) in blocks {
            *open = Open::default();
            if tested == 0 {
                continue;
            }
            let (mut passed, mut marked, mut turning) = (0_u64, 0_u64, 0_u64);
            let (mut dark, mut near_red) = (0_u64, 0_u64);
            for half in 0..2 {
                let at = half * 32;
                let load = |plane: &[u8]| -> __m256i {
                    _mm256_subs_epu8(u8x32::from_slice(avx2, &plane[at..at + 32]).into(), black)
                };
                let (r, g, b) = (load(red), load(green), load(blue));
                let most = _mm256_max_epu8(g, b);
                let larger = _mm256_xor_si256(most, sign);
                let smaller = _mm256_xor_si256(_mm256_min_epu8(g, b), sign);
                let word_0: __m256i = u16x16::from_slice(avx2, &words[at..at + 16]).into();
                let word_1: __m256i = u16x16::from_slice(avx2, &words[at + 16..at + 32]).into();
                let word_low = _mm256_permute2x128_si256::<0x20>(word_0, word_1);
                let word_high = _mm256_permute2x128_si256::<0x31>(word_0, word_1);
                // Twice the step, or below zero in the word of a marked pixel.
                let mut twice_low = _mm256_slli_epi16::<1>(word_low);
                let mut twice_high = _mm256_slli_epi16::<1>(word_high);
                let signs = _mm256_or_si256(twice_low, twice_high);
                let any_marked = _mm256_testz_si256(signs, all_16(AFTER_RED << 1)) == 0;
                if any_marked {
                    marked |= bits(twice_low, twice_high) << at;
                    twice_low = twice_step(word_low, twice_low);
                    twice_high = twice_step(word_high, twice_high);
                }
                let above_low = above(
                    _mm256_unpacklo_epi8(larger, smaller),
                    _mm256_unpacklo_epi8(zero, r),
                    twice_low,
                );
                let above_high = above(
                    _mm256_unpackhi_epi8(larger, smaller),
                    _mm256_unpackhi_epi8(zero, r),
                    twice_high,
                );
                passed |= bits(above_low, above_high) << at;
                turning |= bits(word_low, word_high) << at;
                if !any_marked {
                    continue;
                }
                let is_dark = bits(
                    _mm256_cmpeq_epi16(word_low, all_16(SHARE_DARK)),
                    _mm256_cmpeq_epi16(word_high, all_16(SHARE_DARK)),
                );
                dark |= is_dark << at;
                let light = _mm256_cmpeq_epi8(_mm256_max_epu8(most, r), zero);
                let no_light = u64::from(_mm256_movemask_epi8(light).cast_unsigned());
                passed |= (is_dark & no_light) << at;
                near_red |= (is_dark & no_light) << at;
                let is_near = _mm256_movemask_epi8(near([r, g, b], word_low, word_high));
                near_red |= u64::from(is_near.cast_unsigned()) << at;
            }
            let was_red = were_red.map_or(0, |blocks| blocks[block]);
            let settled = tested & passed & (!marked | (near_red & !was_red));
            let mut turned = settled & turning;
            *open = Open {
                pixels: tested & !settled,
                marked,
                dark,
                near: near_red & !dark,
                changed: turned != 0,
            };
            while turned != 0 {
                let pixel = (turned.trailing_zeros() & 63) as usize;
                turned &= turned - 1;
                words[pixel] &= !SHARE_WAS_TURNING_BIT;
                origins[pixel] = number - 1;
            }
        }
    }
}

const _: () = assert!(AFTER_RED == 0x4000);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour::{Primaries, Range};
    use crate::flash::red::near::tests::near as is_near;
    use crate::flash::red::packed::{lowest_of, step_of};
    use crate::frame::BitDepth;
    use crate::photometry::{Photometer, PhotometricModel};

    /// Random codes near one colour per block, so that both answers of each test are common, with
    /// the ends of the range among them.
    fn planes(blocks: usize, next: &mut impl FnMut() -> [u8; 8]) -> [Vec<u8>; 3] {
        let mut planes: [Vec<u8>; 3] = Default::default();
        for _ in 0..blocks {
            let middle = next();
            let spread = [0, 3, 15, 63, 255][usize::from(middle[3]) % 5];
            for _ in 0..64 {
                let random = next();
                for (channel, plane) in planes.iter_mut().enumerate() {
                    plane.push(match random[3] {
                        0 => 0,
                        1 => u8::MAX,
                        _ => middle[channel].wrapping_add(random[channel] & spread),
                    });
                }
            }
        }
        planes
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one pass over random blocks and all they give"
    )]
    fn a_block_is_settled_as_its_pixels_are() {
        const BLOCKS: usize = 4_000;
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()
        };
        for range in [Range::Narrow, Range::Full] {
            let photometer = Photometer::new(
                PhotometricModel::Bt1886,
                BitDepth::new(8).expect("a bit depth"),
                range,
                Primaries::Bt709,
            );
            let steps = photometer.code_steps().expect("BT.1886 has steps");
            // A band ends in the middle of a block, which is left alone.
            let [red, green, blue] = planes(BLOCKS + 1, &mut next).map(|mut plane| {
                plane.truncate(BLOCKS * 64 + 17);
                plane
            });
            let words: Vec<u16> = (0..red.len())
                .map(|pixel| {
                    let random = next();
                    let word = u16::from_le_bytes([random[0], random[1]]);
                    match (pixel / 64 % 4, random[2] % 8) {
                        (0, _) => word & !AFTER_RED,
                        (_, 0) => SHARE_DARK,
                        (_, 1) => crate::flash::red::SHARE_RATIO_SENTINEL,
                        _ => word,
                    }
                })
                .collect();
            let masks = |next: &mut dyn FnMut() -> [u8; 8]| -> Vec<u64> {
                (0..BLOCKS).map(|_| u64::from_le_bytes(next())).collect()
            };
            let mut tested = masks(&mut next);
            tested[7] = 0;
            let were_red: Vec<u64> = masks(&mut next)
                .iter()
                .map(|&mask| mask & mask >> 7)
                .collect();
            for were_red in [None, Some(&were_red[..])] {
                let (mut now_words, mut origins) = (words.clone(), vec![5; red.len()]);
                let mut open = vec![Open::default(); BLOCKS];
                let planes = Planes {
                    red: &red,
                    green: &green,
                    blue: &blue,
                    tested: &tested,
                    were_red,
                };
                settle(
                    avx2,
                    steps,
                    planes,
                    &mut now_words,
                    &mut origins,
                    9,
                    &mut open,
                );
                let mut counts = [0_usize; 2];
                for pixel in 0..red.len() {
                    let (block, bit) = (pixel / 64, pixel % 64);
                    let word = words[pixel];
                    let of = |masks: &[u64]| block < BLOCKS && masks[block] >> bit & 1 == 1;
                    let code = [red[pixel], green[pixel], blue[pixel]];
                    let above_black = code.map(|code| code.saturating_sub(steps.black));
                    let marked = word & AFTER_RED != 0;
                    let step = if marked {
                        step_of(lowest_of(word))
                    } else {
                        word & 0x3FFF
                    };
                    let above = steps.surely_above(code, step);
                    let still_dark = word == SHARE_DARK && above_black == [0; 3];
                    let near = is_near(above_black, word);
                    let stays = still_dark || (above && near);
                    let settled = of(&tested)
                        && if marked {
                            stays && !were_red.is_some_and(of)
                        } else {
                            above
                        };
                    let turned = settled && word & SHARE_WAS_TURNING_BIT != 0;
                    let place = format!("{range:?} {pixel}: {code:?} {word:x}");
                    let kept = if turned {
                        word & !SHARE_WAS_TURNING_BIT
                    } else {
                        word
                    };
                    assert_eq!(now_words[pixel], kept, "{place}");
                    assert_eq!(origins[pixel], if turned { 8 } else { 5 }, "{place}");
                    if !of(&tested) {
                        continue;
                    }
                    let bit_of = |mask: u64| mask >> bit & 1 == 1;
                    assert_eq!(bit_of(open[block].pixels), !settled, "{place}");
                    assert_eq!(bit_of(open[block].marked), marked, "{place}");
                    assert_eq!(bit_of(open[block].dark), word == SHARE_DARK, "{place}");
                    assert!(
                        !marked || bit_of(open[block].near) == (near && word != SHARE_DARK),
                        "{place}"
                    );
                    counts[usize::from(settled)] += 1;
                }
                assert!(counts.iter().all(|&count| count > 10_000), "{counts:?}");
                assert_eq!(open[7], Open::default());
            }
        }
    }
}
