//! Which changes of one colour channel cannot become a red transition, told for 32 pixels at once.
//!
//! [`SingleChannelLut`](super::SingleChannelLut) says how high the channels that stay may be at
//! most. Its two tables are close to straight lines on a display gamma, so lines just above them
//! tell most doomed changes with byte arithmetic. A change the lines leave open goes to the tables.

use core::arch::x86_64::{
    __m256i, _mm256_adds_epu8, _mm256_blendv_epi8, _mm256_cmpeq_epi8, _mm256_maddubs_epi16,
    _mm256_max_epu8, _mm256_min_epu8, _mm256_movemask_epi8, _mm256_or_si256, _mm256_packus_epi16,
    _mm256_set1_epi8, _mm256_set1_epi16, _mm256_srli_epi16, _mm256_unpackhi_epi8,
    _mm256_unpacklo_epi8,
};

use fearless_simd::prelude::*;
use fearless_simd::u8x32;

/// Lines over the two tables of a [`SingleChannelLut`](super::SingleChannelLut).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Lines {
    /// The highest code of red without light.
    dark: u8,
    /// `[slope, offset]`: a change of green or blue beside red `r` is doomed from
    /// `(slope * r + 16 * offset) / 128` of the third channel on, rounded down.
    other: [i8; 2],
    /// A change of red is doomed from this green, this blue, or this sum of both on. A sum over 255
    /// counts as 255.
    with_red: [u8; 3],
}

impl Lines {
    /// The lines for `beside_red[g]`, the highest blue at which red beside green `g` can still
    /// become a saturated red, and `beside_other[r]`, the highest third channel at which red `r`
    /// can, both -1 where nothing can. None where a line does not fit its bits.
    pub(super) fn new(beside_red: &[i16; 256], beside_other: &[i16; 256]) -> Option<Self> {
        let red_has_light = |red: usize| beside_other[red] >= 0;
        let first = (0..256).find(|&red| red_has_light(red))?;
        if !(first..256).all(red_has_light) {
            return None;
        }
        let mut best: Option<(i32, [i8; 2])> = None;
        for slope in 1..=i8::MAX {
            let needed = |red: usize| 128 * (i32::from(beside_other[red]) + 1) - at(slope, red);
            let offset = (first..256).map(needed).max().unwrap_or(0);
            let Ok(offset) = i8::try_from(offset.div_euclid(16) + 1) else {
                continue;
            };
            let value = |red: usize| at(slope, red) + 16 * i32::from(offset);
            let fits = (0..256).all(|red| (0..128 * 256).contains(&value(red)));
            let sum = (first..256).map(|red| value(red) >> 7).sum();
            if fits && best.is_none_or(|(least, _)| sum < least) {
                best = Some((sum, [slope, offset]));
            }
        }
        let highest = |value: fn(i32, i32) -> i32| {
            let open = (0_i32..).zip(beside_red).filter(|&(_, &blue)| blue >= 0);
            let most = open
                .map(|(green, &blue)| value(green, i32::from(blue)))
                .max();
            u8::try_from(most.unwrap_or(-1) + 1).ok()
        };
        Some(Self {
            dark: u8::try_from(first).ok()?.checked_sub(1)?,
            other: best?.1,
            with_red: [
                highest(|green, _| green)?,
                highest(|_, blue| blue)?,
                highest(|green, blue| green + blue)?,
            ],
        })
    }
}

/// `slope * red`.
fn at(slope: i8, red: usize) -> i32 {
    i32::from(slope) * i32::try_from(red).unwrap_or(i32::MAX / 128)
}

/// Where each unsigned byte of `a` is at least that of `b`.
#[inline]
#[target_feature(enable = "avx2")]
fn at_least(a: __m256i, b: __m256i) -> __m256i {
    _mm256_cmpeq_epi8(_mm256_max_epu8(a, b), a)
}

fearless_simd::kernel! {
    /// Takes the pixels out of `fresh` whose change is surely doomed. Each of them changes only
    /// one channel, codes up to `clamp_low` being the same, and changes it towards a saturated
    /// red. `before` has red and green, `now` red, green and blue, and all have full blocks of 64
    /// pixels for the words of `fresh`.
    pub(super) fn drop_doomed(
        avx2: Avx2,
        lines: &Lines,
        clamp_low: u8,
        before: [&[u8]; 2],
        now: [&[u8]; 3],
        fresh: &mut [u64],
    ) {
        let low = _mm256_set1_epi8(clamp_low.cast_signed());
        let dark = _mm256_set1_epi8(lines.dark.cast_signed());
        let sixteen = _mm256_set1_epi8(16);
        let line = _mm256_set1_epi16(i16::from_le_bytes(lines.other.map(i8::cast_unsigned)));
        let [from_green, from_blue, from_sum] =
            lines.with_red.map(|code| _mm256_set1_epi8(code.cast_signed()));
        let blocks = before[0].as_chunks::<64>().0.iter()
            .zip(before[1].as_chunks::<64>().0)
            .zip(now[0].as_chunks::<64>().0)
            .zip(now[1].as_chunks::<64>().0)
            .zip(now[2].as_chunks::<64>().0)
            .zip(fresh);
        for (((((red_before, green_before), red), green), blue), fresh) in blocks {
            if *fresh == 0 {
                continue;
            }
            let mut doomed = [0_u32; 2];
            for (half, doomed) in doomed.iter_mut().enumerate() {
                let load = |plane: &[u8]| -> __m256i {
                    u8x32::from_slice(avx2, &plane[half * 32..half * 32 + 32]).into()
                };
                let (r, g, b) = (load(red), load(green), load(blue));
                let same = |before: __m256i, now: __m256i| {
                    _mm256_cmpeq_epi8(_mm256_max_epu8(before, low), _mm256_max_epu8(now, low))
                };
                let same_red = same(load(red_before), r);
                let same_green = same(load(green_before), g);
                // Beside a change of blue green stays, and beside one of green blue does.
                let other = _mm256_blendv_epi8(b, g, same_green);
                let bound = _mm256_packus_epi16(
                    _mm256_srli_epi16::<7>(_mm256_maddubs_epi16(_mm256_unpacklo_epi8(r, sixteen), line)),
                    _mm256_srli_epi16::<7>(_mm256_maddubs_epi16(_mm256_unpackhi_epi8(r, sixteen), line)),
                );
                let no_red = _mm256_cmpeq_epi8(_mm256_min_epu8(r, dark), r);
                let beside_red = _mm256_or_si256(at_least(other, bound), no_red);
                let with_red = _mm256_or_si256(
                    _mm256_or_si256(at_least(g, from_green), at_least(b, from_blue)),
                    at_least(_mm256_adds_epu8(g, b), from_sum),
                );
                let all = _mm256_blendv_epi8(with_red, beside_red, same_red);
                *doomed = _mm256_movemask_epi8(all).cast_unsigned();
            }
            *fresh &= !(u64::from(doomed[0]) | (u64::from(doomed[1]) << 32));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour::{PngGamma, Primaries, Range};
    use crate::flash::red::SingleChannelLut;
    use crate::frame::BitDepth;
    use crate::photometry::{Photometer, PhotometricModel};

    fn tables(model: PhotometricModel, range: Range) -> SingleChannelLut {
        let depth = BitDepth::new(8).expect("a bit depth");
        let photometer = Photometer::new(model, depth, range, Primaries::Bt709);
        SingleChannelLut::new(photometer.table().try_into().expect("256 codes"))
    }

    const MODELS: [(PhotometricModel, Range); 6] = [
        (PhotometricModel::Bt1886, Range::Narrow),
        (PhotometricModel::Bt1886, Range::Full),
        (PhotometricModel::OfcomTable, Range::Narrow),
        (PhotometricModel::Srgb, Range::Full),
        (PhotometricModel::Gamma22, Range::Narrow),
        (PhotometricModel::Gamma28, Range::Full),
    ];

    /// Red can become saturated beside a green and a blue whose sum is over 255, which no bound of
    /// 8 bits says. Without lines such a change goes to the tables.
    #[test]
    fn a_bound_over_the_last_code_gives_no_lines() {
        let steep = PngGamma::new(25_000).expect("a gamma");
        for (model, range) in [
            (PhotometricModel::Gamma28, Range::Narrow),
            (PhotometricModel::PngGamma(steep), Range::Full),
        ] {
            let tables = tables(model, range);
            let highest = (0..).zip(tables.max_other_for_red);
            let sums = highest
                .filter(|&(_, blue)| blue >= 0)
                .map(|(green, blue): (i16, _)| green + blue);
            assert!(sums.max() > Some(254), "{model:?} {range:?}");
            let lines = Lines::new(&tables.max_other_for_red, &tables.max_other_for_gb);
            assert_eq!(lines, None, "{model:?} {range:?}");
        }
    }

    /// Every colour and each channel that changes, in blocks of 64 blues.
    #[test]
    fn only_doomed_changes_are_dropped_and_few_are_left() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        for (model, range) in MODELS {
            let tables = tables(model, range);
            let lines = Lines::new(&tables.max_other_for_red, &tables.max_other_for_gb);
            let lines = lines.unwrap_or_else(|| panic!("{model:?} {range:?} has lines"));
            let (mut doomed, mut left) = (0_u64, 0_u64);
            let codes = |code: usize| u8::try_from(code).expect("a code");
            for (red, green) in (0..256).flat_map(|red| (0..256).map(move |green| (red, green))) {
                let now = [
                    [codes(red); 256],
                    [codes(green); 256],
                    core::array::from_fn(codes),
                ];
                let other = |code: usize| codes(if code > 127 { code - 64 } else { code + 64 });
                let changes = [
                    [[other(red); 256], now[1]],
                    [now[0], [other(green); 256]],
                    [now[0], now[1]],
                ];
                for (channel, before) in changes.iter().enumerate() {
                    let mut open = [u64::MAX; 4];
                    let before = [&before[0][..], &before[1][..]];
                    let now = [&now[0][..], &now[1][..], &now[2][..]];
                    drop_doomed(avx2, &lines, 0, before, now, &mut open);
                    for blue in 0..256 {
                        let blue_code = i16::from(codes(blue));
                        let green_code = i16::from(codes(green));
                        let truly = match channel {
                            0 => blue_code > tables.max_other_for_red[green],
                            1 => blue_code > tables.max_other_for_gb[red],
                            _ => green_code > tables.max_other_for_gb[red],
                        };
                        let dropped = (open[blue / 64] >> (blue % 64)) & 1 == 0;
                        assert!(
                            truly || !dropped,
                            "{model:?} {range:?} {red} {green} {blue}"
                        );
                        doomed += u64::from(truly);
                        left += u64::from(truly && !dropped);
                    }
                }
            }
            assert!(
                left * 50 < doomed,
                "{model:?} {range:?}: {left} of {doomed}"
            );
        }
    }

    #[test]
    fn codes_up_to_the_lowest_are_one_code() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let tables = tables(PhotometricModel::Bt1886, Range::Narrow);
        let lines = tables.lines.expect("BT.1886 has lines");
        // Red goes from 3 to 16, which is no change, so beside it a change of blue counts.
        let before = [&[3_u8; 64][..], &[60; 64]];
        let now = [&[16_u8; 64][..], &[60; 64], &[40; 64]];
        let mut open = [0x00FF_0000_0000_00F1];
        drop_doomed(avx2, &lines, 16, before, now, &mut open);
        assert_eq!(open, [0]);
        let mut open = [1];
        drop_doomed(avx2, &lines, 0, before, now, &mut open);
        assert_eq!(open, [1]);
    }
}
