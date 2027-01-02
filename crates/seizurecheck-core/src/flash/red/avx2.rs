//! The red check's loops for processors with AVX2.

use core::arch::x86_64::{
    __m128i, __m256i, _mm256_add_epi8, _mm256_add_epi16, _mm256_and_si256, _mm256_blendv_epi8,
    _mm256_castsi128_si256, _mm256_cmpeq_epi8, _mm256_cmpeq_epi16, _mm256_cmpgt_epi16,
    _mm256_inserti128_si256, _mm256_maddubs_epi16, _mm256_max_epi16, _mm256_max_epu8,
    _mm256_max_epu16, _mm256_min_epu8, _mm256_movemask_epi8, _mm256_mulhi_epu16,
    _mm256_mullo_epi16, _mm256_or_si256, _mm256_packs_epi16, _mm256_packus_epi16,
    _mm256_permute2x128_si256, _mm256_set1_epi8, _mm256_set1_epi16, _mm256_setr_epi64x,
    _mm256_setzero_si256, _mm256_shuffle_epi8, _mm256_slli_epi16, _mm256_srai_epi16,
    _mm256_srli_epi16, _mm256_subs_epu8, _mm256_subs_epu16, _mm256_testz_si256,
    _mm256_unpackhi_epi8, _mm256_unpacklo_epi8, _mm256_xor_si256,
};

use fearless_simd::prelude::*;
use fearless_simd::{Avx2, u8x16, u8x32, u16x16};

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

/// The bytes of 32 pixels of three bytes each, in groups of 16: the first vector has the first group
/// of each half, and so on.
#[inline]
#[target_feature(enable = "avx2")]
fn groups_of_16(avx2: Avx2, pixels: &[u8; 96]) -> [__m256i; 3] {
    [0, 16, 32].map(|at| {
        let [low, high] = [at, at + 48]
            .map(|at| -> __m128i { u8x16::from_slice(avx2, &pixels[at..at + 16]).into() });
        _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(low), high)
    })
}

/// Where the bytes of a channel lie in each of the three groups of [`groups_of_16`], for
/// `_mm256_shuffle_epi8`: -1 in the places that another group fills.
const PLACES: [[[i8; 16]; 3]; 3] = {
    let mut places = [[[-1; 16]; 3]; 3];
    let mut group = 0;
    while group < 3 {
        let mut place = 0_i8;
        while place < 16 {
            let at = 16 * group + place.cast_unsigned() as usize;
            places[at % 3][group][at / 3] = place;
            place += 1;
        }
        group += 1;
    }
    places
};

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

fearless_simd::kernel! {
    /// Splits the colours of the full blocks of 64 pixels that `changed` marks into their channels. The
    /// other pixels of `planes` stay as they are.
    pub(super) fn separate(
        avx2: Avx2,
        colours: &[[u8; 3]],
        changed: &[u64],
        planes: [&mut [u8]; 3],
    ) {
        let [red, green, blue] = planes;
        let blocks = colours.as_chunks::<64>().0.iter()
            .zip(red.as_chunks_mut::<64>().0)
            .zip(green.as_chunks_mut::<64>().0)
            .zip(blue.as_chunks_mut::<64>().0)
            .zip(changed);
        for ((((colours, red), green), blue), &changed) in blocks {
            if changed == 0 {
                continue;
            }
            let halves = colours.as_flattened().as_chunks::<96>().0.iter()
                .zip(red.as_chunks_mut::<32>().0)
                .zip(green.as_chunks_mut::<32>().0)
                .zip(blue.as_chunks_mut::<32>().0);
            for (((colours, red), green), blue) in halves {
                let groups = groups_of_16(avx2, colours);
                for (places, plane) in PLACES.iter().zip([red, green, blue]) {
                    let [first, second, third] = [0, 1, 2].map(|group| {
                        _mm256_shuffle_epi8(groups[group], both_halves(places[group]))
                    });
                    let channel = _mm256_or_si256(_mm256_or_si256(first, second), third);
                    u8x32::simd_from(avx2, channel).store_slice(plane);
                }
            }
        }
    }
}

/// The pixels of a block by how many of their channels change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Channels {
    /// The pixels that change one channel.
    pub(super) one: u64,
    /// The pixels that change two or three.
    pub(super) more: u64,
    /// The pixels with more red, less green or less blue.
    pub(super) toward_red: u64,
}

fearless_simd::kernel! {
    /// Counts the channels that change in the full blocks of 64 pixels that `changed` marks. Codes
    /// up to the first of `ends` are one code, and those from the second on are another.
    pub(super) fn count_channels(
        avx2: Avx2,
        ends: [u8; 2],
        before: [&[u8]; 3],
        now: [&[u8]; 3],
        changed: &[u64],
        found: &mut [Channels],
    ) {
        let [low, high] = ends.map(|code| _mm256_set1_epi8(code.cast_signed()));
        let one = _mm256_set1_epi8(-1);
        let zero = _mm256_setzero_si256();
        let [before_r, before_g, before_b] = before.map(|plane| plane.as_chunks::<64>().0);
        let [now_r, now_g, now_b] = now.map(|plane| plane.as_chunks::<64>().0);
        let blocks = before_r.iter().zip(before_g).zip(before_b)
            .zip(now_r.iter().zip(now_g).zip(now_b))
            .zip(changed)
            .zip(found);
        for (((((r0, g0), b0), ((r1, g1), b1)), &changed), found) in blocks {
            *found = Channels::default();
            if changed == 0 {
                continue;
            }
            for at in [0, 32] {
                let load = |plane: &[u8; 64]| -> __m256i {
                    let codes: __m256i = u8x32::from_slice(avx2, &plane[at..at + 32]).into();
                    _mm256_min_epu8(_mm256_max_epu8(codes, low), high)
                };
                let [r0, g0, b0, r1, g1, b1] = [r0, g0, b0, r1, g1, b1].map(load);
                let same = _mm256_add_epi8(
                    _mm256_add_epi8(_mm256_cmpeq_epi8(r0, r1), _mm256_cmpeq_epi8(g0, g1)),
                    _mm256_cmpeq_epi8(b0, b1),
                );
                // -3 where no channel changes, -2 where one does.
                let one_changes = _mm256_cmpeq_epi8(same, _mm256_add_epi8(one, one));
                let more_change = _mm256_or_si256(
                    _mm256_cmpeq_epi8(same, one),
                    _mm256_cmpeq_epi8(same, zero),
                );
                let not_toward = _mm256_and_si256(
                    _mm256_and_si256(
                        _mm256_cmpeq_epi8(_mm256_max_epu8(r0, r1), r0),
                        _mm256_cmpeq_epi8(_mm256_max_epu8(g0, g1), g1),
                    ),
                    _mm256_cmpeq_epi8(_mm256_max_epu8(b0, b1), b1),
                );
                let bits = |mask: __m256i| {
                    u64::from(_mm256_movemask_epi8(mask).cast_unsigned()) << at
                };
                found.one |= bits(one_changes);
                found.more |= bits(more_change);
                found.toward_red |= bits(_mm256_xor_si256(not_toward, one));
            }
        }
    }
}

fearless_simd::kernel! {
    /// Marks the pixels of each full block of 64 whose flag in `now` differs from that in `then`.
    pub(super) fn mark_switched(avx2: Avx2, now: &[bool], then: &[bool], switched: &mut [u64]) {
        let blocks = bytemuck::cast_slice::<bool, u8>(now).as_chunks::<64>().0.iter()
            .zip(bytemuck::cast_slice::<bool, u8>(then).as_chunks::<64>().0)
            .zip(switched);
        for ((now, then), switched) in blocks {
            let [low, high] = [0, 32].map(|at| {
                let [now, then] = [now, then].map(|flags| -> __m256i {
                    u8x32::from_slice(avx2, &flags[at..at + 32]).into()
                });
                u64::from(!_mm256_movemask_epi8(_mm256_cmpeq_epi8(now, then)).cast_unsigned())
            });
            *switched |= low | (high << 32);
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

    #[test]
    fn the_channels_of_a_block_are_counted_as_its_pixels_are() {
        const BLOCKS: usize = 2_000;
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()
        };
        for [low, high] in [[16, 235], [0, 255], [16, 255]] {
            let before = planes(BLOCKS, &mut next);
            // Few steps, so that no, one, two and three channels change often.
            let now = before.each_ref().map(|plane| -> Vec<u8> {
                let step = |random: u8| [0, 0, 0, 1, 255, 9][usize::from(random) % 6];
                plane
                    .iter()
                    .map(|code| code.wrapping_add(step(next()[2])))
                    .collect()
            });
            let changed: Vec<u64> = (0..BLOCKS).map(|block| u64::from(block % 9 != 4)).collect();
            let mut found = vec![Channels::default(); BLOCKS];
            let [old, new] =
                [&before, &now].map(|planes| planes.each_ref().map(|plane| &plane[..]));
            count_channels(avx2, [low, high], old, new, &changed, &mut found);
            let mut counts = [0; 4];
            for pixel in 0..BLOCKS * 64 {
                let [old, new] = [&before, &now]
                    .map(|planes| planes.each_ref().map(|plane| plane[pixel].clamp(low, high)));
                let count = (0..3)
                    .filter(|&channel| old[channel] != new[channel])
                    .count();
                let toward = new[0] > old[0] || new[1] < old[1] || new[2] < old[2];
                let tested = changed[pixel / 64] != 0;
                let bit = |mask: u64| mask >> (pixel % 64) & 1 == 1;
                let Channels {
                    one,
                    more,
                    toward_red,
                } = found[pixel / 64];
                let of_pixel = [bit(one), bit(more), bit(toward_red)];
                let expected = [count == 1, count > 1, toward].map(|is| is && tested);
                assert_eq!(of_pixel, expected, "{old:?} {new:?}");
                counts[count] += 1;
            }
            assert!(counts.iter().all(|&count| count > 1_000), "{counts:?}");
        }
    }

    #[test]
    fn a_pixel_is_marked_where_its_flag_differs() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let flags = |pixels: usize, step: usize| -> Vec<bool> {
            (0..pixels).map(|pixel| pixel * step % 11 < 4).collect()
        };
        for pixels in [0, 63, 64, 191, 192, 4_096] {
            let (now, then) = (flags(pixels, 3), flags(pixels, 7));
            let mut switched = vec![1; pixels / 64 + 1];
            mark_switched(avx2, &now, &then, &mut switched);
            for (block, mask) in switched.iter().enumerate() {
                for bit in 0..64 {
                    let pixel = block * 64 + bit;
                    let differs = block < pixels / 64 && now[pixel] != then[pixel];
                    assert_eq!(
                        mask >> bit & 1 == 1,
                        differs || bit == 0,
                        "{pixel} of {pixels}"
                    );
                }
            }
        }
    }

    #[test]
    fn separate_colours_are_those_of_the_changed_blocks() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        for pixels in [0, 1, 63, 64, 65, 127, 128, 200, 640] {
            let colours: Vec<[u8; 3]> = (0..pixels)
                .map(|pixel| {
                    [0, 1, 2].map(|channel| {
                        u8::try_from((3 * pixel + channel) * 167 % 251).expect("below 251")
                    })
                })
                .collect();
            let changed: Vec<u64> = (0..=pixels / 64)
                .map(|block| {
                    if block % 3 == 1 {
                        0
                    } else {
                        1 << (block * 7 % 64)
                    }
                })
                .collect();
            let mut planes = [(); 3].map(|()| vec![255; pixels]);
            separate(
                avx2,
                &colours,
                &changed,
                planes.each_mut().map(|plane| &mut plane[..]),
            );
            for (pixel, colour) in colours.iter().enumerate() {
                let split = pixel / 64 < pixels / 64 && changed[pixel / 64] != 0;
                let expected = if split { *colour } else { [255; 3] };
                let found = planes.each_ref().map(|plane| plane[pixel]);
                assert_eq!(found, expected, "{pixel} of {pixels}");
            }
        }
    }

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
