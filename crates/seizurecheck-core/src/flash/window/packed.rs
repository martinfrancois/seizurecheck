//! Which pixels lie in a window that holds enough pixels of a set, when the set has one bit for each pixel.
//!
//! [`Cover`](super::Cover) answers the same from two grids of sums as large as the frame. Here the rows of the
//! window slide down by one at a time. A row that comes in and one that leaves change how many pixels of the set
//! each column holds between the window's top and bottom, so the counts of one row are all that is kept. Most
//! positions are decided 64 at a time: all of them hold at least the pixels of the columns that they share, and
//! at most those of the columns that one of them reaches.
//!
//! See docs/adr/0741-windows-are-tested-64-positions-at-a-time-from-counts-of-the-columns.md

#[cfg(target_arch = "x86_64")]
mod avx2;

use super::clipped;

/// The pixels of a word, one for each bit.
const WORD: usize = 64;

/// Which pixels lie in a window that holds enough pixels of a set. It is kept from frame to frame for its room.
#[derive(Clone, Debug, Default)]
pub(crate) struct PackedCover {
    /// The words of a row.
    words: usize,
    /// The height of the window.
    height: usize,
    /// How many places the top edge can take.
    places: usize,
    /// How many pixels of the set the columns before each word hold in the rows of the window.
    before_word: Vec<u32>,
    /// For each place of the top edge, the columns of the windows there that hold enough pixels.
    reached: Vec<u64>,
    /// The columns reached from the places since the last multiple of `height`.
    since: Vec<u64>,
    row: Vec<u64>,
}

/// One row of window positions.
struct Places<'a, T> {
    /// How many pixels of the set each column holds in the rows of the window, and a word of columns without any.
    in_columns: &'a [T],
    before_word: &'a [u32],
    /// The width of the window.
    width: usize,
    /// The fewest pixels that are enough.
    enough: u32,
}

impl PackedCover {
    /// Tests the count of every position of a window of `width` by `height` pixels on `set`, whole rows of `words`
    /// words, with `passes`, and returns whether any position passed. Once a count passes, every larger count must
    /// pass. The set must have fewer than 2^31 pixels.
    pub(crate) fn mark(
        &mut self,
        set: &[u64],
        words: usize,
        width: u32,
        height: u32,
        passes: impl Fn(u32) -> bool,
    ) -> bool {
        let rows = set.len() / words;
        let width = clipped(width, words * WORD);
        self.words = words;
        self.height = clipped(height, rows);
        self.places = rows - self.height + 1;
        self.reached.clear();
        self.reached.resize(self.places * words, 0);
        let most = u32::try_from(width * self.height).expect("a frame has fewer than 2^32 pixels");
        if !passes(most) {
            return false;
        }
        let (mut enough, mut above) = (0, most);
        while enough < above {
            let middle = enough.midpoint(above);
            if passes(middle) {
                above = middle;
            } else {
                enough = middle + 1;
            }
        }
        #[cfg(target_arch = "x86_64")]
        if let Some(avx2) = crate::simd::avx2()
            && u16::try_from(self.height).is_ok()
        {
            return avx2::slide(avx2, self, set, width, enough);
        }
        self.slide(set, width, enough, change, test)
    }

    /// Slides the window down over `set` and notes the columns of the windows that hold `enough` pixels. The counts
    /// of the columns are of type `T`, which must hold the height of the window. `change` adds and takes off a word
    /// of pixels, and `test` is [`test`].
    #[inline]
    fn slide<T: Copy + Default>(
        &mut self,
        set: &[u64],
        width: usize,
        enough: u32,
        change: impl Fn(&mut [T; WORD], u64, u64),
        test: impl Fn(&Places<T>, usize) -> u64,
    ) -> bool {
        let words = self.words;
        let mut in_columns = vec![T::default(); (words + 1) * WORD];
        self.before_word.clear();
        self.before_word.resize(words + 1, 0);
        let positions = words * WORD - width + 1;
        let whole = width / WORD;
        let mut any = false;
        for (bottom, comes) in set.chunks_exact(words).enumerate() {
            let leaves = bottom
                .checked_sub(self.height)
                .map(|row| &set[row * words..][..words]);
            let mut in_row = 0_u32;
            for (word, columns) in in_columns.as_chunks_mut().0[..words].iter_mut().enumerate() {
                let (added, taken) = (comes[word], leaves.map_or(0, |row| row[word]));
                if added != taken {
                    change(columns, added, taken);
                }
                // Below 0 where more pixels left than came. The sums over the rows never are.
                in_row = in_row
                    .wrapping_add(added.count_ones())
                    .wrapping_sub(taken.count_ones());
                let before = &mut self.before_word[word + 1];
                *before = before.wrapping_add(in_row);
            }
            let Some(top) = (bottom + 1).checked_sub(self.height) else {
                continue;
            };
            let places = Places {
                in_columns: &in_columns,
                before_word: &self.before_word,
                width,
                enough,
            };
            let reached = &mut self.reached[top * words..][..words];
            let mut painted = 0;
            for (word, first) in (0..positions).step_by(WORD).enumerate() {
                // The last of the 64 windows ends in this word, and the first one ends before column `first + width`.
                let last_word = (first + WORD - 1 + width - 1) / WORD;
                let before = |word: usize| places.before_word[word.min(words)];
                if before(last_word + 1) - before(word) < enough {
                    continue;
                }
                let real = match positions - first {
                    left if left < WORD => (1 << left) - 1,
                    _ => u64::MAX,
                };
                let shared = before(word + whole).saturating_sub(before(word + 1));
                let passed = if shared >= enough {
                    real
                } else {
                    test(&places, word) & real
                };
                if passed != 0 {
                    any = true;
                    painted = paint(reached, painted, first, passed, width);
                }
            }
        }
        any
    }

    /// Calls `each` for every row of the set with the pixels that lie in a window that passed.
    pub(crate) fn for_each_row(&mut self, mut each: impl FnMut(usize, &[u64])) {
        let Self {
            words,
            height,
            places,
            ref mut reached,
            ref mut since,
            ref mut row,
            ..
        } = *self;
        let rows = places + height - 1;
        since.clear();
        since.resize(words, 0);
        for at in 0..rows {
            // The windows that hold a pixel of this row have their top edge in `first..=at`, where such places exist.
            // `since` holds the places from the last multiple of `height` on, and the group of places before it
            // holds in each place what the places from there to the end of the group reach.
            if at < places {
                if at.is_multiple_of(height) {
                    if let Some(group) = at.checked_sub(height) {
                        reach_to_the_end(&mut reached[group * words..at * words], words);
                    }
                    since.fill(0);
                }
                for (since, &reached) in since.iter_mut().zip(&reached[at * words..]) {
                    *since |= reached;
                }
            } else if at == places {
                let group = (places - 1) / height * height;
                reach_to_the_end(&mut reached[group * words..], words);
            }
            let first = (at + 1).saturating_sub(height);
            let group = at.min(places - 1) / height;
            if first / height < group {
                row.clear();
                let first = &reached[first * words..][..words];
                row.extend(since.iter().zip(first).map(|(since, first)| since | first));
                each(at, row);
            } else if at < places {
                each(at, since);
            } else {
                each(at, &reached[first * words..][..words]);
            }
        }
    }
}

/// Adds to each row of a group what the rows after it in the group hold.
fn reach_to_the_end(group: &mut [u64], words: usize) {
    for row in (1..group.len() / words).rev() {
        let (above, below) = group.split_at_mut(row * words);
        for (above, below) in above[(row - 1) * words..].iter_mut().zip(&*below) {
            *above |= below;
        }
    }
}

/// Sets the columns of the windows of `width` columns that start at the bits of `starts`, counted from column
/// `first`, in `row`, whose columns from `painted` on are not set yet. Returns the column after the last one set.
fn paint(
    row: &mut [u64],
    mut painted: usize,
    first: usize,
    mut starts: u64,
    width: usize,
) -> usize {
    while starts != 0 {
        let from = starts.trailing_zeros();
        let long = (starts >> from).trailing_ones();
        // Windows wider than a word leave no gap between those that start in the same word.
        let to = if width >= WORD {
            starts.ilog2()
        } else {
            from + long - 1
        };
        let end = first + to as usize + width;
        let mut at = painted.max(first + from as usize);
        while at < end {
            let bit = at % WORD;
            let taken = (WORD - bit).min(end - at);
            row[at / WORD] |= (u64::MAX >> (WORD - taken)) << bit;
            at += taken;
        }
        painted = painted.max(end);
        starts = if to == 63 {
            0
        } else {
            starts & (u64::MAX << (to + 1))
        };
    }
    painted
}

/// Counts the pixels of `added` in their columns and no longer those of `taken`.
fn change(columns: &mut [u32; WORD], added: u64, taken: u64) {
    const BITS: [u8; 8] = [1, 2, 4, 8, 16, 32, 64, 128];
    let parts = added.to_le_bytes().into_iter().zip(taken.to_le_bytes());
    for (columns, (added, taken)) in columns.as_chunks_mut::<8>().0.iter_mut().zip(parts) {
        for (column, bit) in columns.iter_mut().zip(BITS) {
            *column += u32::from(added & bit != 0);
            *column -= u32::from(taken & bit != 0);
        }
    }
}

impl<T: Copy + Into<u32>> Places<'_, T> {
    /// How many pixels the window that starts with the first column of `word` holds.
    #[inline]
    fn first_count(&self, word: usize) -> u32 {
        let end = word + self.width / WORD;
        let rest: u32 = self.in_columns[end * WORD..][..self.width % WORD]
            .iter()
            .map(|&pixels| pixels.into())
            .sum();
        self.before_word[end] - self.before_word[word] + rest
    }
}

/// The windows that hold enough pixels, of the 64 that start with a column of `word`. Those that would end after the
/// last column are 0 or 1.
fn test(places: &Places<'_, u32>, word: usize) -> u64 {
    let mut pixels = places.first_count(word);
    let first = word * WORD;
    let leave = &places.in_columns[first..][..WORD];
    let come = &places.in_columns[first + places.width..];
    let mut passed = 0;
    for (start, leaves) in leave.iter().enumerate() {
        passed |= u64::from(pixels >= places.enough) << start;
        let Some(comes) = come.get(start) else {
            break;
        };
        pixels = pixels + comes - leaves;
    }
    passed
}

#[cfg(test)]
mod tests {
    use super::super::{Cover, Integral};
    use super::*;
    use crate::bands::Bands;

    /// A different number for each `seed` and `index`.
    fn mixed(seed: u64, index: u64) -> u64 {
        let mut x = (seed << 32 ^ index).wrapping_add(0x9e37_79b9_7f4a_7c15);
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    }

    /// A set with empty and full parts, blocks of pixels and single ones, of `words` by `rows` words.
    fn set_of(seed: u64, words: usize, rows: usize) -> Vec<u64> {
        (0..words * rows)
            .map(|at| {
                let (word, row) = (at % words, at / words);
                let part = mixed(seed, (word / 2 + 64 * (row / 9)) as u64);
                let pixels = mixed(seed + 1, at as u64);
                match part % 6 {
                    0 | 1 => 0,
                    2 => u64::MAX,
                    3 => pixels & mixed(seed + 2, at as u64),
                    4 => pixels | mixed(seed + 2, at as u64),
                    _ => u64::MAX << (part >> 32 & 63),
                }
            })
            .collect()
    }

    fn covered_by_sums(
        set: &[u64],
        words: usize,
        [width, height]: [u32; 2],
        enough: u32,
    ) -> Option<Vec<u64>> {
        let (columns, rows) = (words * WORD, set.len() / words);
        let bands = Bands::new(columns);
        let (mut sums, mut cover) = (Integral::default(), Cover::default());
        sums.fill(columns, rows, &bands, |at| {
            set[at / WORD] >> (at % WORD) & 1 == 1
        });
        cover
            .mark(&sums, width, height, &bands, |pixels| pixels >= enough)
            .then(|| {
                let mut covered = vec![0; set.len()];
                for at in 0..columns * rows {
                    let held = cover.covers(at % columns, at / columns);
                    covered[at / WORD] |= u64::from(held) << (at % WORD);
                }
                covered
            })
    }

    #[test]
    fn the_windows_of_a_packed_set_cover_what_those_of_its_sums_cover() {
        let mut plain = PackedCover::default();
        let mut chosen = PackedCover::default();
        let (mut reached, mut missed) = (0, 0);
        for (case, (words, rows)) in [(1, 1), (1, 40), (2, 9), (3, 50), (5, 33), (7, 80)]
            .into_iter()
            .enumerate()
        {
            let columns = u32::try_from(words * WORD).unwrap();
            let tall = u32::try_from(rows).unwrap();
            for width in [
                1,
                2,
                5,
                63,
                64,
                65,
                70,
                127,
                128,
                130,
                200,
                columns - 1,
                columns,
                columns + 1,
                u32::MAX,
            ] {
                for height in [1, 2, 7, tall / 2 + 1, tall, tall + 1] {
                    let window = [width, height];
                    let most = width.min(columns) * height.min(tall);
                    for (at, enough) in [
                        0,
                        1,
                        2,
                        most / 9,
                        most / 3,
                        most / 2,
                        most * 4 / 5,
                        most,
                        most + 1,
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let set = set_of((case * 100 + at) as u64, words, rows);
                        let expected = covered_by_sums(&set, words, window, enough);
                        for (form, cover) in [("plain", &mut plain), ("chosen", &mut chosen)] {
                            let any = if form == "chosen" || enough > most {
                                cover.mark(&set, words, width, height, |pixels| pixels >= enough)
                            } else {
                                // Takes the window's size, and no count passes.
                                cover.mark(&set, words, width, height, |_| false);
                                let width = clipped(width, words * WORD);
                                cover.slide(&set, width, enough, change, test)
                            };
                            let name =
                                format!("{form}: {words} by {rows}, window {window:?}, {enough}");
                            assert_eq!(any, expected.is_some(), "{name}");
                            let mut covered = Vec::new();
                            cover.for_each_row(|row, pixels| {
                                assert_eq!(row * words, covered.len(), "{name}");
                                covered.extend_from_slice(pixels);
                            });
                            let none = || vec![0; words * rows];
                            assert_eq!(covered, expected.clone().unwrap_or_else(none), "{name}");
                        }
                        reached += usize::from(expected.is_some());
                        missed += usize::from(expected.is_none());
                    }
                }
            }
        }
        assert!(reached > 500 && missed > 500, "{reached} {missed}");
    }

    /// A window of more rows than 16 bits count: each column holds more pixels than that.
    #[test]
    fn a_window_of_over_65535_rows_counts_all_of_them() {
        let (rows, height) = (70_000, 66_000);
        let mut set = vec![u64::MAX; rows];
        set[0] = 0;
        let mut cover = PackedCover::default();
        for (enough, top) in [(20 * height, 1), (20 * (height - 1), 0), (1, 0)] {
            assert!(cover.mark(&set, 1, 20, height, |pixels| pixels >= enough));
            let mut covered = 0;
            cover.for_each_row(|row, pixels| {
                assert_eq!(
                    pixels[0],
                    if row < top { 0 } else { u64::MAX },
                    "{enough} {row}"
                );
                covered += 1;
            });
            assert_eq!(covered, rows);
        }
        assert!(!cover.mark(&set, 1, 20, height, |pixels| pixels > 20 * height));
    }
}
