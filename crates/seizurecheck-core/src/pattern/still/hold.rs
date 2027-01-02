//! The presence of a pattern and what is held over a gap, for a whole band at once with AVX2.
//!
//! [`update_band`] does what `Stillness::presence_and_hold_update_band_plain` does a pixel at a time. Most
//! blocks of 16 pixels hold a pattern before and after the frame, or hold none at either time. Such a
//! block needs the two maps and the polarities only, so the two planes with the frame numbers are
//! read and written only where a pattern comes, goes or is held over a gap. In film grain that
//! changes from pixel to pixel, which is what made the form with a branch for each pixel slow.

use core::arch::x86_64::{
    __m128i, __m256i, _mm_and_si128, _mm_andnot_si128, _mm_cmpgt_epi8, _mm_or_si128,
    _mm_packs_epi16, _mm_set1_epi8, _mm_setzero_si128, _mm_srli_si128, _mm_testz_si128,
    _mm_xor_si128, _mm256_and_si256, _mm256_andnot_si256, _mm256_blendv_epi8, _mm256_castps_si256,
    _mm256_castsi256_ps, _mm256_castsi256_si128, _mm256_cmpeq_epi8, _mm256_cmpeq_epi16,
    _mm256_cmpeq_epi32, _mm256_cmpgt_epi32, _mm256_cvtepi8_epi32, _mm256_cvtepu8_epi32,
    _mm256_extracti128_si256, _mm256_max_epu32, _mm256_min_epu32, _mm256_movemask_epi8,
    _mm256_or_si256, _mm256_packs_epi32, _mm256_packus_epi32, _mm256_permute4x64_epi64,
    _mm256_set1_epi16, _mm256_set1_epi32, _mm256_setzero_si256, _mm256_shuffle_ps,
    _mm256_slli_epi16, _mm256_srli_epi16, _mm256_sub_epi32, _mm256_testz_si256, _mm256_xor_si256,
};
use core::ops::Range;

use super::{BandHoldResult, ColVertMask, HELD, LIGHT};
use crate::pattern::frame_map::{MapPixel, TileRole};

/// The pixels handled at once.
const BLOCK: usize = 16;

/// The columns looked at together for what a finished band holds.
const COLUMNS: usize = 64;

/// The planes of a band. `first` and `last` hold frame numbers.
pub(super) struct Planes<'a> {
    pub(super) held: &'a mut [u8],
    pub(super) map: &'a [MapPixel],
    pub(super) before: &'a [MapPixel],
    pub(super) first: &'a mut [u32],
    pub(super) last: &'a mut [u32],
}

/// Where the band lies, and how the frame is cut into tiles and chunks of columns.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub(super) first_row: usize,
    pub(super) width: usize,
    pub(super) tiles_side: usize,
    pub(super) tile_cols: usize,
    pub(super) chunk_width: usize,
}

/// What is known of the frame's tiles before its pixels are read.
#[derive(Clone, Copy)]
pub(super) struct Roles<'a> {
    pub(super) now: Option<&'a [TileRole]>,
    pub(super) before: Option<&'a [TileRole]>,
    /// A bit for each tile that held a pixel after the frame before.
    pub(super) held_before: &'a [u64],
}

/// Whether the two maps can have a pattern pixel in a tile, and whether the tile has to be read at all.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Content {
    now: bool,
    before: bool,
    read: bool,
}

impl Roles<'_> {
    fn content(self, tile: usize) -> Content {
        let some = |roles: Option<&[TileRole]>| roles.is_none_or(|r| r[tile] != TileRole::Dropped);
        let (now, before) = (some(self.now), some(self.before));
        let held = self
            .held_before
            .get(tile >> 6)
            .is_some_and(|word| (word >> (tile & 63)) & 1 != 0);
        Content {
            now,
            before,
            read: now || before || held,
        }
    }
}

/// The numbers every block needs, and what the blocks so far did.
#[derive(Clone, Copy)]
struct Steps {
    number: __m256i,
    previous: __m256i,
    gap_from: __m256i,
    any: __m128i,
    changed: __m128i,
    /// The smallest frame through which a held pixel stays held.
    through: __m256i,
}

/// Four pixels in one load.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn four(pixels: &[MapPixel; 4]) -> __m256i {
    bytemuck::cast(pixels.map(MapPixel::bits))
}

/// The pairs and the flags of each pixel as one word.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn pairs_and_flags(pixels: &[MapPixel; BLOCK]) -> __m256i {
    let word = _mm256_set1_epi32(0xffff);
    let half = |at: usize| {
        let low: &[MapPixel; 4] = pixels[at..].first_chunk().expect("four pixels");
        let high: &[MapPixel; 4] = pixels[at + 4..].first_chunk().expect("four pixels");
        let (low, high) = (
            _mm256_castsi256_ps(four(low)),
            _mm256_castsi256_ps(four(high)),
        );
        // The lower 32 bits of each pixel, in the order 0, 1, 4, 5, 2, 3, 6, 7.
        let both = _mm256_castps_si256(_mm256_shuffle_ps::<0b10_00_10_00>(low, high));
        _mm256_and_si256(_mm256_permute4x64_epi64::<0b11_01_10_00>(both), word)
    };
    _mm256_permute4x64_epi64::<0b11_01_10_00>(_mm256_packus_epi32(half(0), half(8)))
}

/// A byte for each word of `mask`, whose words are all ones or zero.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn to_bytes(mask: __m256i) -> __m128i {
    _mm_packs_epi16(
        _mm256_castsi256_si128(mask),
        _mm256_extracti128_si256::<1>(mask),
    )
}

/// The lower eight pixels of a block in which a pattern comes, goes or is held over a gap. Returns which of
/// them showed a pattern recently enough. `absent` and `absent_before` say where the maps have none.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn gaps<const NOW: bool, const BEFORE: bool>(
    steps: &mut Steps,
    [was, absent, absent_before]: [__m128i; 3],
    first: &mut [u32; BLOCK / 2],
    last: &mut [u32; BLOCK / 2],
) -> __m256i {
    let (zero, ones) = (_mm256_setzero_si256(), _mm256_set1_epi32(-1));
    let absent = _mm256_cvtepi8_epi32(absent);
    let absent_before = _mm256_cvtepi8_epi32(absent_before);
    let mut seen: __m256i = bytemuck::cast(*last);
    if BEFORE {
        let gone = _mm256_andnot_si256(absent_before, absent);
        if _mm256_testz_si256(gone, gone) == 0 {
            seen = _mm256_blendv_epi8(seen, steps.previous, gone);
            *last = bytemuck::cast(seen);
        }
    }
    let until = _mm256_sub_epi32(seen, ones);
    let recent = _mm256_andnot_si256(
        _mm256_cmpeq_epi32(seen, zero),
        _mm256_cmpeq_epi32(_mm256_max_epu32(until, steps.gap_from), until),
    );
    if NOW {
        let begins = _mm256_andnot_si256(_mm256_or_si256(absent, recent), absent_before);
        if _mm256_testz_si256(begins, begins) == 0 {
            let old = bytemuck::cast(*first);
            *first = bytemuck::cast(_mm256_blendv_epi8(old, steps.number, begins));
        }
    }
    let held = _mm256_cmpgt_epi32(_mm256_cvtepu8_epi32(was), zero);
    let bridged = _mm256_and_si256(_mm256_and_si256(absent, recent), held);
    let through = _mm256_or_si256(until, _mm256_xor_si256(bridged, ones));
    steps.through = _mm256_min_epu32(steps.through, through);
    recent
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn block<const NOW: bool, const BEFORE: bool>(
    steps: &mut Steps,
    held: &mut [u8; BLOCK],
    map: &[MapPixel; BLOCK],
    before: &[MapPixel; BLOCK],
    first: &mut [u32; BLOCK],
    last: &mut [u32; BLOCK],
) {
    let (zero, ones) = (_mm_setzero_si128(), _mm_set1_epi8(-1));
    let pairs = _mm256_set1_epi16(0xff);
    let without_pairs = |pixels: __m256i| {
        let none = _mm256_cmpeq_epi16(_mm256_and_si256(pixels, pairs), _mm256_setzero_si256());
        to_bytes(none)
    };
    let was: __m128i = bytemuck::cast(*held);
    let (absent, shown) = if NOW {
        const { assert!(MapPixel::LIGHT_IN_BITS >> 9 == LIGHT as u64) };
        let now = pairs_and_flags(map);
        let light = _mm256_and_si256(_mm256_srli_epi16::<9>(now), _mm256_set1_epi16(LIGHT.into()));
        let shown = _mm256_or_si256(light, _mm256_set1_epi16(HELD.into()));
        (without_pairs(now), to_bytes(shown))
    } else {
        (ones, zero)
    };
    let absent_before = if BEFORE {
        without_pairs(pairs_and_flags(before))
    } else {
        ones
    };
    let waiting = _mm_and_si128(absent, _mm_cmpgt_epi8(was, zero));
    let eventful = _mm_or_si128(waiting, _mm_xor_si128(absent, absent_before));
    let mut next = _mm_andnot_si128(absent, shown);
    if _mm_testz_si128(eventful, eventful) == 0 {
        let low = [was, absent, absent_before];
        let high = [
            _mm_srli_si128::<8>(was),
            _mm_srli_si128::<8>(absent),
            _mm_srli_si128::<8>(absent_before),
        ];
        let ([f0, f1], [l0, l1]) = (halves(first), halves(last));
        let recent_low = gaps::<NOW, BEFORE>(steps, low, f0, l0);
        let recent_high = gaps::<NOW, BEFORE>(steps, high, f1, l1);
        let recent = _mm256_packs_epi32(recent_low, recent_high);
        let recent = to_bytes(_mm256_permute4x64_epi64::<0b11_01_10_00>(recent));
        next = _mm_or_si128(next, _mm_and_si128(was, _mm_and_si128(absent, recent)));
    }
    steps.any = _mm_or_si128(steps.any, next);
    steps.changed = _mm_or_si128(steps.changed, _mm_xor_si128(next, was));
    *held = bytemuck::cast(next);
}

fn halves(values: &mut [u32; BLOCK]) -> [&mut [u32; BLOCK / 2]; 2] {
    let (low, high) = values.split_at_mut(BLOCK / 2);
    [low, high].map(|half| half.try_into().expect("half a block"))
}

/// One row of neighbouring tiles with the same content.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn run<const NOW: bool, const BEFORE: bool>(mut steps: Steps, planes: Planes<'_>) -> Steps {
    let Planes {
        held,
        map,
        before,
        first,
        last,
    } = planes;
    let (held, held_rest) = held.as_chunks_mut();
    let (map, map_rest) = map.as_chunks();
    let (before, before_rest) = before.as_chunks();
    let (first, first_rest) = first.as_chunks_mut();
    let (last, last_rest) = last.as_chunks_mut();
    for ((((held, map), before), first), last) in
        held.iter_mut().zip(map).zip(before).zip(first).zip(last)
    {
        block::<NOW, BEFORE>(&mut steps, held, map, before, first, last);
    }
    let rest = held_rest.len();
    if rest > 0 {
        let mut held = [0; BLOCK];
        let (mut map, mut before) = ([MapPixel::default(); BLOCK], [MapPixel::default(); BLOCK]);
        let (mut first, mut last) = ([0; BLOCK], [0; BLOCK]);
        held[..rest].copy_from_slice(held_rest);
        map[..rest].copy_from_slice(map_rest);
        before[..rest].copy_from_slice(before_rest);
        first[..rest].copy_from_slice(first_rest);
        last[..rest].copy_from_slice(last_rest);
        block::<NOW, BEFORE>(&mut steps, &mut held, &map, &before, &mut first, &mut last);
        held_rest.copy_from_slice(&held[..rest]);
        first_rest.copy_from_slice(&first[..rest]);
        last_rest.copy_from_slice(&last[..rest]);
    }
    steps
}

/// A bit for each byte of `block` that is not zero.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn set_columns(block: [__m256i; 2]) -> u64 {
    let zero = _mm256_setzero_si256();
    let [low, high] = block
        .map(|half| _mm256_movemask_epi8(_mm256_cmpeq_epi8(half, zero)).cast_unsigned())
        .map(|empty| u64::from(!empty));
    low | high << 32
}

/// The held pixels of the [`COLUMNS`] columns from `column` on, in `rows`: a bit for each column that has one.
/// `turned` collects the columns in which a light and a dark one lie next to each other, `above` is the last row.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn held_columns(
    held: &[u8],
    width: usize,
    column: usize,
    rows: Range<usize>,
    above: &mut [__m256i; 2],
    turned: &mut [__m256i; 2],
) -> u64 {
    const { assert!(HELD << 1 == LIGHT) };
    let mut some = [_mm256_setzero_si256(); 2];
    for row in held[rows.start * width..rows.end * width].chunks_exact(width) {
        let row = &row[column..];
        let now: [__m256i; 2] = if let Some(row) = row.first_chunk::<COLUMNS>() {
            bytemuck::cast(*row)
        } else {
            let mut padded = [0_u8; COLUMNS];
            padded[..row.len()].copy_from_slice(row);
            bytemuck::cast(padded)
        };
        for half in 0..2 {
            some[half] = _mm256_or_si256(some[half], now[half]);
            let both_held = _mm256_slli_epi16::<1>(_mm256_and_si256(now[half], above[half]));
            let differ = _mm256_xor_si256(now[half], above[half]);
            turned[half] = _mm256_or_si256(turned[half], _mm256_and_si256(both_held, differ));
        }
        *above = now;
    }
    set_columns(some)
}

/// Calls `found` once for each part of `size` columns that has a bit in `columns`, whose lowest bit is `column`.
fn parts(mut columns: u64, column: usize, size: usize, mut found: impl FnMut(usize)) {
    while columns != 0 {
        let part = (column + columns.trailing_zeros() as usize) / size;
        found(part);
        let next = (part + 1) * size - column;
        if next >= COLUMNS {
            return;
        }
        columns &= u64::MAX << next;
    }
}

fearless_simd::kernel!(
    /// Updates the presence and the held polarities of a band for frame `number`, which is at least 2, and
    /// notes in `result`, which says nothing yet, what the band holds.
    pub(super) fn update_band(
        avx2: Avx2,
        planes: Planes<'_>,
        number: u32,
        gap_from: u32,
        place: Place,
        roles: Roles<'_>,
        result: &mut BandHoldResult,
    ) {
        let Planes {
            held,
            map,
            before,
            first,
            last,
        } = planes;
        let Place {
            first_row,
            width,
            tiles_side,
            tile_cols,
            chunk_width,
        } = place;
        let rows = held.len() / width;
        let mut steps = Steps {
            number: _mm256_set1_epi32(number.cast_signed()),
            previous: _mm256_set1_epi32((number - 1).cast_signed()),
            gap_from: _mm256_set1_epi32(gap_from.cast_signed()),
            any: _mm_setzero_si128(),
            changed: _mm_setzero_si128(),
            through: _mm256_set1_epi32(-1),
        };
        for row in 0..rows {
            let of_row = (first_row + row) / tiles_side * tile_cols;
            let mut start = 0;
            while start < tile_cols {
                let content = roles.content(of_row + start);
                let end = (start + 1..tile_cols)
                    .find(|&tile| roles.content(of_row + tile) != content)
                    .unwrap_or(tile_cols);
                let pixels =
                    row * width + start * tiles_side..row * width + (end * tiles_side).min(width);
                start = end;
                if !content.read {
                    debug_assert!(
                        held[pixels].iter().all(|&pixel| pixel == 0),
                        "nothing is held there"
                    );
                    continue;
                }
                let planes = Planes {
                    held: &mut held[pixels.clone()],
                    map: &map[pixels.clone()],
                    before: &before[pixels.clone()],
                    first: &mut first[pixels.clone()],
                    last: &mut last[pixels],
                };
                steps = match (content.now, content.before) {
                    (true, true) => run::<true, true>(steps, planes),
                    (true, false) => run::<true, false>(steps, planes),
                    (false, true) => run::<false, true>(steps, planes),
                    (false, false) => run::<false, false>(steps, planes),
                };
            }
        }
        result.any = _mm_testz_si128(steps.any, steps.any) == 0;
        result.changed = _mm_testz_si128(steps.changed, steps.changed) == 0;
        let through: [u32; 8] = bytemuck::cast(steps.through);
        result.hold_through = through.into_iter().fold(u32::MAX, u32::min);
        let tile_rows = first_row / tiles_side..(first_row + rows - 1) / tiles_side + 1;
        result.band_tiles = ColVertMask::new((tile_rows.len() * tile_cols).div_ceil(64));
        if !result.any {
            return;
        }
        for column in (0..width).step_by(COLUMNS) {
            let mut above = [_mm256_setzero_si256(); 2];
            let mut turned = above;
            for (index, tile_row) in tile_rows.clone().enumerate() {
                let from = (tile_row * tiles_side).saturating_sub(first_row);
                let to = ((tile_row + 1) * tiles_side - first_row).min(rows);
                let some = held_columns(held, width, column, from..to, &mut above, &mut turned);
                parts(some, column, chunk_width, |chunk| {
                    result.band_chunks |= 1 << chunk;
                });
                parts(some, column, tiles_side, |tile| {
                    result.band_tiles.insert(index * tile_cols + tile);
                });
            }
            parts(set_columns(turned), column, tiles_side, |tile| {
                result.col_vert.insert(tile);
            });
        }
    }
);

#[cfg(test)]
mod tests {
    use super::super::{BandHoldResult, Stillness};
    use crate::pattern::frame_map::{MapPixel, TileRole};

    /// Random numbers from a fixed seed, by xorshift64.
    struct Random(u64);

    impl Random {
        fn below(&mut self, end: u32) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            u32::try_from(((self.0 >> 32) * u64::from(end)) >> 32).expect("below a u32")
        }

        fn of<T: Copy>(&mut self, values: &[T]) -> T {
            values[self.below(u32::try_from(values.len()).expect("a few values")) as usize]
        }
    }

    fn summary(result: &BandHoldResult) -> (bool, bool, u32, u64, Vec<u64>, Vec<u64>) {
        let bits = |mask: &super::ColVertMask| {
            let mut words = mask.as_slice().to_vec();
            while words.last() == Some(&0) {
                words.pop();
            }
            words
        };
        (
            result.any,
            result.changed,
            result.hold_through,
            result.band_chunks,
            bits(&result.col_vert),
            bits(&result.band_tiles),
        )
    }

    /// The form for AVX2 agrees with the plain one on random bands, for tiles that are no multiple of a
    /// block, widths with every kind of remainder, bands cut by tile rows and by the end of the frame, and
    /// on the first and the last frame numbers.
    #[test]
    fn the_band_for_avx2_agrees_with_the_plain_one() {
        if crate::simd::avx2().is_none() {
            return;
        }
        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        for round in 0..3_000 {
            let side = random.of(&[8_usize, 11, 16, 21, 32]);
            let width = random.of(&[1_usize, 7, 16, 63, 64, 65, 130, 200, 333]);
            let rows = random.of(&[1_usize, 5, 15, 16]);
            let first_row = 16 * random.below(6) as usize;
            let tile_cols = width.div_ceil(side);
            let tiles = ((first_row + rows - 1) / side + 1) * tile_cols;
            let pixels = width * rows;
            let tile_of = |pixel: usize| {
                (first_row + pixel / width) / side * tile_cols + pixel % width / side
            };
            let number = random.of(&[2_u32, 3, 30, 1000, (1 << 30) - 1]);
            let gap_from = random.of(&[1, number, number.saturating_sub(12).max(1), number + 1]);
            let mut roles = || {
                let drawn: Vec<TileRole> = (0..tiles)
                    .map(|_| random.of(&[TileRole::Dropped, TileRole::Pattern, TileRole::Edge(1)]))
                    .collect();
                (random.below(4) != 0).then_some(drawn)
            };
            let (now, past) = (roles(), roles());
            let share = random.below(6);
            let mut plane = |roles: Option<&Vec<TileRole>>| -> Vec<MapPixel> {
                (0..pixels)
                    .map(|pixel| {
                        let dropped = roles.is_some_and(|r| r[tile_of(pixel)] == TileRole::Dropped);
                        if dropped || random.below(5) >= share {
                            return MapPixel::default();
                        }
                        MapPixel::new(
                            random.of(&[1, 6, u8::MAX]),
                            random.of(&[0, 0b0100, 0b0011, 0b1111]),
                            random.of(&[0, 1, u16::MAX]),
                            random.of(&[0, 1, u16::MAX]),
                            random.of(&[0, 0xffff, 0xf_ffff]),
                        )
                    })
                    .collect()
            };
            let (map, before) = (plane(now.as_ref()), plane(past.as_ref()));
            let mut held_before = vec![0_u64; tiles.div_ceil(64)];
            let empty: Vec<bool> = (0..tiles).map(|_| random.below(3) == 0).collect();
            let held: Vec<u8> = (0..pixels)
                .map(|pixel| {
                    let tile = tile_of(pixel);
                    let value = if empty[tile] {
                        0
                    } else {
                        random.of(&[0, 0, 1, 3])
                    };
                    held_before[tile >> 6] |= u64::from(value != 0) << (tile & 63);
                    value
                })
                .collect();
            let first: Vec<u32> = (0..pixels).map(|_| random.below(number)).collect();
            let gap = gap_from.saturating_sub(1);
            let past_frames = [0, number - 1, gap, gap.saturating_sub(1), number / 2];
            let last: Vec<u32> = (0..pixels).map(|_| random.of(&past_frames)).collect();

            let [plain, vector] = [false, true].map(|vector| {
                let (mut held, mut first, mut last) = (held.clone(), first.clone(), last.clone());
                let update = if vector {
                    Stillness::presence_and_hold_update_band
                } else {
                    Stillness::presence_and_hold_update_band_plain
                };
                let result = update(
                    &mut held,
                    &map,
                    &before,
                    &mut first,
                    &mut last,
                    number,
                    gap_from,
                    first_row,
                    width,
                    side,
                    tile_cols,
                    tile_cols.div_ceil(64),
                    width.div_ceil(64).max(1),
                    &held_before,
                    now.as_deref(),
                    past.as_deref(),
                );
                (held, first, last, summary(&result))
            });
            assert_eq!(
                plain, vector,
                "round {round}: {width} by {rows} pixels from row {first_row}, tiles of {side}, frame {number}, \
                 gap from {gap_from}"
            );
        }
    }
}
