//! The sums of the edges and of the stripes of every tile with AVX2, for planes of 8-bit code values.
//!
//! [`sum_rows`] and [`sum_columns`] do what `sum_rows_into` and `sum_columns_into` do a pixel at a time. A
//! bit for each pixel says where the polarity of the held pixels changes, so that only the edges are
//! visited. The sums over the window of an edge are the difference of two running sums, which are taken for
//! 16 pixels at once.

use core::arch::x86_64::{
    __m256i, _mm256_add_epi16, _mm256_cmpeq_epi8, _mm256_cvtepu8_epi16, _mm256_extract_epi16,
    _mm256_movemask_epi8, _mm256_permute2x128_si256, _mm256_permute4x64_epi64, _mm256_set1_epi16,
    _mm256_setzero_si256, _mm256_shuffle_epi8, _mm256_slli_epi16, _mm256_slli_si256,
    _mm256_sub_epi16,
};
use core::ops::Range;

use super::{Edges, HELD, KINDS, LIGHT, OWN_PLACE, Read, SAMPLE, Sums, div_share, tile_held};
use crate::pattern::frame_map::Tiles;

/// The pixels whose bits are in one word, and the most columns that [`sum_columns`] takes at once.
pub(super) const COLUMNS: usize = 64;

/// The pixels of a running sum that are taken at once.
const BLOCK: usize = 16;

/// The rows for which [`sum_columns`] keeps the running sums.
const KEPT_ROWS: usize = 256;

/// The running sums are 16 bits wide and wrap around. Over this many pixels their difference can't reach
/// half of their range, so it is the sum over those pixels.
const LONGEST_SUM: usize = 128;
const _: () = assert!(LONGEST_SUM * u8::MAX as usize <= i16::MAX as usize);

/// What [`sum_rows`] keeps of one row.
#[derive(Default)]
pub(super) struct RowSums {
    held: Vec<u64>,
    light: Vec<u64>,
    /// Before each pixel, the sum of the code values less those of the reference frame.
    since_reference: Vec<i16>,
    /// The same less those of the frame before.
    since_before: Vec<i16>,
}

/// What [`sum_columns`] keeps of the last [`KEPT_ROWS`] rows, as [`RowSums`] does for the pixels of one.
pub(super) struct ColumnSums {
    since_reference: Vec<[i16; COLUMNS]>,
    since_before: Vec<[i16; COLUMNS]>,
}

impl Default for ColumnSums {
    fn default() -> Self {
        Self {
            since_reference: vec![[0; COLUMNS]; KEPT_ROWS],
            since_before: vec![[0; COLUMNS]; KEPT_ROWS],
        }
    }
}

/// The held pixels of 64 neighbours, and the light ones of them.
#[derive(Clone, Copy, Default)]
struct Polarity {
    held: u64,
    light: u64,
}

impl Polarity {
    /// The pixels that start a run, or follow one, where `before` has the pixel before each.
    fn bounds(self, before: Self) -> u64 {
        (self.held ^ before.held) | (self.light ^ before.light)
    }

    /// The pixels that start a run next to one of the other polarity.
    fn turns(self, before: Self) -> u64 {
        self.held & before.held & (self.light ^ before.light)
    }
}

/// The values from `from` on, zero past the end.
#[inline]
fn block<const N: usize>(values: &[u8], from: usize) -> [u8; N] {
    let values = &values[from..];
    values.first_chunk::<N>().copied().unwrap_or_else(|| {
        let mut padded = [0; N];
        padded[..values.len()].copy_from_slice(values);
        padded
    })
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn polarity(held: &[u8; COLUMNS]) -> Polarity {
    const { assert!(HELD | LIGHT == 0b11 && LIGHT == 0b10) };
    let mut polarity = Polarity::default();
    for (index, half) in held.as_chunks::<{ COLUMNS / 2 }>().0.iter().enumerate() {
        let half: __m256i = bytemuck::cast(*half);
        let none = _mm256_cmpeq_epi8(half, _mm256_setzero_si256());
        let held = !_mm256_movemask_epi8(none).cast_unsigned();
        let light = _mm256_movemask_epi8(_mm256_slli_epi16::<6>(half)).cast_unsigned();
        polarity.held |= u64::from(held) << (32 * index);
        polarity.light |= u64::from(light) << (32 * index);
    }
    polarity
}

/// Calls `of` with each place whose bit is set.
#[inline]
fn for_each_bit(mut bits: u64, mut of: impl FnMut(usize)) {
    while bits != 0 {
        of(bits.trailing_zeros() as usize);
        bits &= bits - 1;
    }
}

/// The running sums of 16 values, with `carry` before the first.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn running(values: __m256i, carry: __m256i) -> __m256i {
    let sums = _mm256_add_epi16(values, _mm256_slli_si256::<2>(values));
    let sums = _mm256_add_epi16(sums, _mm256_slli_si256::<4>(sums));
    let sums = _mm256_add_epi16(sums, _mm256_slli_si256::<8>(sums));
    let of_lower = _mm256_permute2x128_si256::<0x08>(sums, sums);
    let sums = _mm256_add_epi16(sums, last_word(of_lower));
    _mm256_add_epi16(sums, carry)
}

/// The last word of each half in every word of that half.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn last_word(values: __m256i) -> __m256i {
    _mm256_shuffle_epi8(values, _mm256_set1_epi16(0x0f0e))
}

/// An edge: the window of its pixels along the line, and what it adds to a tile for each of them.
struct Edge {
    window: Range<usize>,
    rising: bool,
    share: i64,
    jumped: bool,
}

impl Edge {
    /// The edge between a run that starts at `before` and one from `at` to `end`, which is light when
    /// `rising`. `code` gives the code value at a place, `since` the sum since the reference frame.
    #[inline]
    fn new(
        [before, at, end]: [usize; 3],
        rising: bool,
        code: impl Fn(usize) -> u8,
        since: impl Fn(&Range<usize>) -> i64,
    ) -> Option<Self> {
        let window = at - (at - before) / 2..at + (end - at) / 2;
        if window.is_empty() {
            return None;
        }
        let rise = i64::from(code(window.end - 1)) - i64::from(code(window.start));
        let contrast = if rising { rise } else { -rise };
        let jumped = contrast > 0 && SAMPLE * since(&window).abs() >= OWN_PLACE * contrast;
        Some(Self {
            share: div_share(contrast, window.len()),
            window,
            rising,
            jumped,
        })
    }

    /// What `pixels` of the window add, whose code values rose by `change` since the frame before.
    fn part(&self, pixels: usize, change: i64) -> Edges {
        let count = u32::try_from(pixels).expect("the pixels of a window");
        let contrast = self.share * i64::from(count);
        Edges {
            moved: if self.rising { -change } else { change },
            contrast,
            pixels: count,
            jumped: if self.jumped { contrast } else { 0 },
        }
    }
}

/// The sum over `window` from the running sums, or from `each` where the window is too long for them.
#[inline]
fn over(
    window: &Range<usize>,
    running: impl Fn(usize) -> i16,
    each: impl Fn(usize) -> [u8; 2],
) -> i64 {
    if window.len() <= LONGEST_SUM {
        running(window.end)
            .wrapping_sub(running(window.start))
            .into()
    } else {
        let change = |at| {
            let [now, then] = each(at);
            i64::from(now) - i64::from(then)
        };
        window.clone().map(change).sum()
    }
}

/// The parts of `window` that lie in one tile each, with the tile's column or row.
fn by_tile(window: &Range<usize>, side: usize, mut of: impl FnMut(usize, Range<usize>)) {
    let mut from = window.start;
    let mut tile = from / side;
    while from < window.end {
        let to = window.end.min((tile + 1) * side);
        of(tile, from..to);
        from = to;
        tile += 1;
    }
}

fearless_simd::kernel!(
    /// Adds the stripes and the edges along the rows `rows` to `sums`, which holds the tiles from
    /// `first_tile` on. `levels` has the grey of each code value.
    #[expect(
        clippy::too_many_arguments,
        reason = "the planes, their sizes, the rows, and where the sums go"
    )]
    pub(super) fn sum_rows(
        avx2: Avx2,
        read: Read<'_, u8>,
        tiles: Tiles,
        width: usize,
        rows: Range<usize>,
        levels: &[u32; 256],
        tile_any_held: &[u64],
        sums: (usize, &mut [Sums]),
        scratch: &mut RowSums,
    ) {
        let (first_tile, sums) = sums;
        let changes = !core::ptr::eq(read.now.as_ptr(), read.before.as_ptr());
        let words = width.div_ceil(COLUMNS);
        let RowSums {
            held,
            light,
            since_reference,
            since_before,
        } = scratch;
        for bits in [&mut *held, &mut *light] {
            bits.resize(words, 0);
        }
        for running in [&mut *since_reference, &mut *since_before] {
            running.resize(words * COLUMNS + 1, 0);
        }
        for row in rows {
            let of_row = row / tiles.side * tiles.columns;
            let pixels = row * width..(row + 1) * width;
            let held_row = &read.held[pixels.clone()];
            let now = &read.now[pixels.clone()];
            let before = &read.before[pixels.clone()];
            let reference = &read.reference[pixels];
            let mut any_turn = false;
            let mut last = Polarity::default();
            for word in 0..words {
                let here = polarity(&block(held_row, word * COLUMNS));
                let shifted = Polarity {
                    held: here.held << 1 | last.held >> (COLUMNS - 1),
                    light: here.light << 1 | last.light >> (COLUMNS - 1),
                };
                any_turn |= here.turns(shifted) != 0;
                (held[word], light[word]) = (here.held, here.light);
                last = here;
            }

            let sums = &mut sums[of_row - first_tile..][..tiles.columns];
            for (tile, sums) in sums.iter_mut().enumerate() {
                if !tile_held(tile_any_held, of_row + tile) {
                    continue;
                }
                let columns = tile * tiles.side..((tile + 1) * tiles.side).min(width);
                let bits = Polarity {
                    held: bits_of(held, &columns),
                    light: bits_of(light, &columns),
                };
                let [dark_sums, light_sums] = &mut sums.stripes;
                dark_sums.pixels += (bits.held & !bits.light).count_ones();
                light_sums.pixels += bits.light.count_ones();
                if changes && bits.held != 0 {
                    let (mut all, mut of_light) = (0, 0);
                    let now = &now[columns.clone()];
                    let before = &before[columns.clone()];
                    for ((&now, &before), &held) in now.iter().zip(before).zip(&held_row[columns]) {
                        let level = |code: u8| i64::from(levels[usize::from(code)]);
                        let change = level(now) - level(before);
                        all += change & -i64::from(held & HELD);
                        of_light += change & -i64::from(held / LIGHT);
                    }
                    light_sums.changed += of_light;
                    dark_sums.changed += all - of_light;
                }
            }
            if !any_turn {
                continue;
            }

            let mut carry = [_mm256_setzero_si256(); 2];
            for from in (0..width).step_by(BLOCK) {
                let in_block = held[from / COLUMNS] >> (from % COLUMNS);
                if in_block.trailing_zeros() >= 16 {
                    continue;
                }
                let codes =
                    |row: &[u8]| _mm256_cvtepu8_epi16(bytemuck::cast(block::<BLOCK>(row, from)));
                let code = codes(now);
                let run = |then: &[u8], carry: &mut __m256i, running_sums: &mut [i16]| {
                    let sums = running(_mm256_sub_epi16(code, codes(then)), *carry);
                    // The block before may have been left out.
                    running_sums[from] = low_word(*carry);
                    let to: &mut [i16; BLOCK] = running_sums[from + 1..]
                        .first_chunk_mut()
                        .expect("a block of running sums");
                    *to = bytemuck::cast(sums);
                    *carry = last_word(_mm256_permute4x64_epi64::<0b11_10_11_10>(sums));
                };
                let [since, moved] = &mut carry;
                run(reference, since, since_reference);
                if changes {
                    run(before, moved, since_before);
                }
            }

            let mut add = |runs: [usize; 3], rising: bool| {
                let edge = Edge::new(
                    runs,
                    rising,
                    |at| now[at],
                    |window| {
                        over(
                            window,
                            |at| since_reference[at],
                            |at| [now[at], reference[at]],
                        )
                    },
                );
                let Some(edge) = edge else { return };
                by_tile(&edge.window, tiles.side, |tile, pixels| {
                    let change = if changes {
                        over(&pixels, |at| since_before[at], |at| [now[at], before[at]])
                    } else {
                        0
                    };
                    sums[tile].edges[0][usize::from(rising)].add(&edge.part(pixels.len(), change));
                });
            };
            // The run before, and the one that ends next with whether it starts with an edge.
            let (mut run_before, mut run, mut turned) = (0, 0, false);
            let mut last = Polarity::default();
            for word in 0..words {
                let here = Polarity {
                    held: held[word],
                    light: light[word],
                };
                let shifted = Polarity {
                    held: here.held << 1 | last.held >> (COLUMNS - 1),
                    light: here.light << 1 | last.light >> (COLUMNS - 1),
                };
                let turns = here.turns(shifted);
                for_each_bit(here.bounds(shifted), |bit| {
                    let at = word * COLUMNS + bit;
                    if turned {
                        add([run_before, run, at], shifted.light >> bit & 1 != 0);
                    }
                    turned = turns >> bit & 1 != 0;
                    (run_before, run) = (run, at);
                });
                last = here;
            }
            if turned {
                add([run_before, run, width], last.light >> (COLUMNS - 1) != 0);
            }
        }
    }
);

/// The bits of `columns`, at most 64 of them, from the words of a row.
fn bits_of(words: &[u64], columns: &Range<usize>) -> u64 {
    let (word, bit) = (columns.start / COLUMNS, columns.start % COLUMNS);
    let low = words[word] >> bit;
    let high = match words.get(word + 1) {
        Some(next) if bit != 0 => next << (COLUMNS - bit),
        _ => 0,
    };
    (low | high) & (u64::MAX >> (COLUMNS - columns.len()))
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn low_word(values: __m256i) -> i16 {
    #[expect(clippy::cast_possible_truncation, reason = "a word")]
    {
        _mm256_extract_epi16::<0>(values) as i16
    }
}

fearless_simd::kernel!(
    /// Adds the edges along the columns of the tile columns `group`, at most [`COLUMNS`] pixels wide, to
    /// `sums`, which holds a value for each row of tiles for each of them.
    #[expect(
        clippy::too_many_arguments,
        reason = "the planes, their sizes, the columns, and where the sums go"
    )]
    pub(super) fn sum_columns(
        avx2: Avx2,
        read: Read<'_, u8>,
        tiles: Tiles,
        size: (usize, usize),
        group: Range<usize>,
        tile_any_held: &[u64],
        sums: &mut [Vec<[Edges; KINDS]>],
        scratch: &mut ColumnSums,
    ) {
        let (width, height) = size;
        let changes = !core::ptr::eq(read.now.as_ptr(), read.before.as_ptr());
        let first_column = group.start * tiles.side;
        let count = (group.end * tiles.side).min(width) - first_column;
        let inside = u64::MAX >> (COLUMNS - count);
        let ColumnSums {
            since_reference,
            since_before,
        } = scratch;
        let mut carry = [[_mm256_setzero_si256(); COLUMNS / BLOCK]; 2];
        // The run before, and the one that ends next, with whether it starts with an edge.
        let mut run_before = [0_usize; COLUMNS];
        let mut run = [0_usize; COLUMNS];
        let mut turned = 0_u64;
        let mut last = Polarity::default();
        for row in 0..=height {
            let active = row < height && {
                let of_row = row / tiles.side * tiles.columns;
                group
                    .clone()
                    .any(|tile| tile_held(tile_any_held, of_row + tile))
            };
            if !active && last.held == 0 {
                continue;
            }
            let of_plane =
                |plane: &[u8]| -> [u8; COLUMNS] { block(plane, row * width + first_column) };
            let mut here = Polarity::default();
            if active {
                here = polarity(&of_plane(read.held));
                here.held &= inside;
                here.light &= inside;
            }
            let kept = [&mut *since_reference, &mut *since_before];
            for (kept, carry) in kept.into_iter().zip(&carry) {
                kept[row % KEPT_ROWS] = bytemuck::cast(*carry);
            }
            let bounds = here.bounds(last);
            for_each_bit(bounds & turned, |column| {
                let place = |row: usize| row * width + first_column + column;
                let rising = last.light >> column & 1 != 0;
                let sum = |window: &Range<usize>, kept: &[[i16; COLUMNS]], then: &[u8]| {
                    let each = |at: usize| [read.now[place(at)], then[place(at)]];
                    if row - window.start < KEPT_ROWS {
                        over(window, |at| kept[at % KEPT_ROWS][column], each)
                    } else {
                        window
                            .clone()
                            .map(|at| {
                                let [now, then] = each(at);
                                i64::from(now) - i64::from(then)
                            })
                            .sum()
                    }
                };
                let edge = Edge::new(
                    [run_before[column], run[column], row],
                    rising,
                    |at| read.now[place(at)],
                    |window| sum(window, since_reference, read.reference),
                );
                let Some(edge) = edge else { return };
                let sums = &mut sums[column / tiles.side];
                by_tile(&edge.window, tiles.side, |tile, pixels| {
                    let change = if changes {
                        sum(&pixels, since_before, read.before)
                    } else {
                        0
                    };
                    sums[tile][usize::from(rising)].add(&edge.part(pixels.len(), change));
                });
            });
            for_each_bit(bounds, |column| {
                run_before[column] = run[column];
                run[column] = row;
            });
            turned = turned & !bounds | here.turns(last);
            last = here;
            if !active {
                continue;
            }
            let now = of_plane(read.now);
            let [since, moved] = &mut carry;
            let add = |then: &[u8; COLUMNS], carry: &mut [__m256i; COLUMNS / BLOCK]| {
                let blocks = now
                    .as_chunks::<BLOCK>()
                    .0
                    .iter()
                    .zip(then.as_chunks::<BLOCK>().0);
                for (carry, (now, then)) in carry.iter_mut().zip(blocks) {
                    let codes = |block: &[u8; BLOCK]| _mm256_cvtepu8_epi16(bytemuck::cast(*block));
                    *carry = _mm256_add_epi16(*carry, _mm256_sub_epi16(codes(now), codes(then)));
                }
            };
            add(&of_plane(read.reference), since);
            if changes {
                add(&of_plane(read.before), moved);
            }
        }
    }
);

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use super::super::{Edges, GreyCodes, HELD, KINDS, LIGHT, Read, Sums, sum_planes_into};
    use crate::bands::{BAND_ROWS, Bands};
    use crate::pattern::frame_map::Tiles;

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

    /// The sums of every tile, and those of the edges along the columns, as plain numbers.
    fn numbers(
        rows: &[(usize, Vec<Sums>)],
        active_rows: &[bool],
        columns: &[Vec<[Edges; KINDS]>],
        active_columns: &[Option<usize>],
        tiles: Tiles,
    ) -> Vec<[i64; 4]> {
        let of_edges = |edges: &Edges| {
            [
                edges.moved,
                edges.contrast,
                edges.pixels.into(),
                edges.jumped,
            ]
        };
        let mut all = vec![Sums::default(); tiles.count()];
        for ((first, sums), _) in rows.iter().zip(active_rows).filter(|(_, active)| **active) {
            for (sum, new) in all[*first..].iter_mut().zip(sums) {
                sum.add(new);
            }
        }
        for &column in active_columns.iter().flatten() {
            for (row, new) in columns[column].iter().enumerate() {
                for (sum, new) in all[row * tiles.columns + column].edges[1]
                    .iter_mut()
                    .zip(new)
                {
                    sum.add(new);
                }
            }
        }
        all.iter()
            .flat_map(|sums| {
                let stripes = sums
                    .stripes
                    .map(|sum| [sum.changed, sum.pixels.into(), 0, 0]);
                let edges = sums.edges.iter().flatten().map(of_edges);
                edges.chain(stripes).collect::<Vec<_>>()
            })
            .collect()
    }

    /// The form for AVX2 gives the sums of the plain one on random planes: stripes of every width up to
    /// several hundred pixels along either axis, code values from both ends of the range, tiles that are no
    /// multiple of a block, frames narrower than one, and frames that repeat the one before.
    #[test]
    fn the_sums_for_avx2_agree_with_the_plain_ones() {
        if crate::simd::avx2().is_none() {
            return;
        }
        let grey = GreyCodes::new((0_u32..256).map(|code| code * code * 200).collect());
        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        let mut jumped = 0;
        for round in 0..400 {
            let side = random.of(&[8_usize, 11, 16, 21, 32, 64]);
            let width = random.of(&[3_usize, 16, 64, 65, 130, 333, 700]);
            let height = random.of(&[5_usize, 16, 40, 64, 300, 620]);
            let tiles = Tiles::new(u32::try_from(side).expect("a side"), width, height);
            let pixels = width * height;
            let stripe = random.of(&[1_usize, 2, 3, 5, 9, 40, 129, 270]);
            let along_rows = random.below(2) == 0;
            let noise = random.of(&[0, 1, 8, 30]);
            let same = random.below(4) == 0;
            let empty: Vec<bool> = (0..tiles.count()).map(|_| random.below(4) == 0).collect();
            let held: Vec<u8> = (0..pixels)
                .map(|pixel| {
                    let (column, row) = (pixel % width, pixel / width);
                    let along = if along_rows { column } else { row };
                    let light = (along / stripe) % 2 == 1;
                    match random.below(64) {
                        _ if empty[tiles.of(column, row)] => 0,
                        wobble if wobble < noise / 2 => 0,
                        wobble if (wobble < noise) != light => HELD | LIGHT,
                        _ => HELD,
                    }
                })
                .collect();
            let spread = random.of(&[1, 4, 256]);
            let mut plane = || -> Vec<u8> {
                held.iter()
                    .map(|&held| {
                        let level = if held & LIGHT != 0 { 200 } else { 30 };
                        let code = if spread == 256 {
                            random.of(&[0, 255, random_code(pixels)])
                        } else {
                            level + random.below(spread)
                        };
                        u8::try_from(code).expect("a code value")
                    })
                    .collect()
            };
            let (now, before, reference) = (plane(), plane(), plane());

            let mut tile_any_held = vec![0_u64; tiles.count().div_ceil(64)];
            let mut band_any_held = [0_u64; 2];
            let mut col_vert = vec![0_u64; tiles.columns.div_ceil(64)];
            for (pixel, &value) in held.iter().enumerate().filter(|(_, held)| **held != 0) {
                let (column, row) = (pixel % width, pixel / width);
                let (tile, band) = (tiles.of(column, row), row / BAND_ROWS);
                tile_any_held[tile >> 6] |= 1 << (tile & 63);
                band_any_held[band >> 6] |= 1 << (band & 63);
                if row > 0 && held[pixel - width] != 0 && held[pixel - width] != value {
                    col_vert[(column / side) >> 6] |= 1 << ((column / side) & 63);
                }
            }
            let bands = Bands::with_threads(width, NonZeroUsize::MIN).expect("one thread");
            let col_tile: Vec<usize> = (0..width).map(|column| column / side).collect();
            let row_tile: Vec<usize> = (0..height).map(|row| row / side).collect();
            let [plain, vector] = [false, true].map(|may_use_avx2| {
                let mut rows = vec![(0, Vec::new()); height.div_ceil(BAND_ROWS)];
                let mut columns = vec![Vec::new(); tiles.columns];
                let read = Read {
                    held: &held,
                    now: &now,
                    before: if same { &now } else { &before },
                    reference: &reference,
                };
                let (active_rows, active_columns) = sum_planes_into(
                    read,
                    tiles,
                    width,
                    height,
                    &grey,
                    &col_tile,
                    &row_tile,
                    same,
                    band_any_held,
                    &tile_any_held,
                    col_vert.iter().any(|&word| word != 0),
                    &col_vert,
                    &mut rows,
                    &mut columns,
                    &bands,
                    may_use_avx2,
                );
                numbers(&rows, &active_rows, &columns, &active_columns, tiles)
            });
            jumped += plain.iter().filter(|sum| sum[3] > 0).count();
            assert_eq!(
                plain, vector,
                "round {round}: {width} by {height} pixels, tiles of {side}, stripes of {stripe}"
            );
        }
        assert!(jumped > 100, "{jumped} sums of edges jumped");
    }

    /// A code value inside the range that depends on nothing but the size of the frame.
    fn random_code(pixels: usize) -> u32 {
        u32::try_from(pixels % 251).expect("a code value")
    }
}
