//! One frame's changes to the run counters of a tile, four blocks at a time, for processors with
//! AVX2.
//!
//! A block holds 64 pixels, one bit per pixel in each of its words. [`record_tile_pass`] does for
//! some blocks of one tile what the loops over single blocks in `counting.rs` do: the runs that
//! started in the frame that leaves the counting window are taken off the counts, the frame's
//! transitions are recorded, and the runs that start are written to the ring. It picks the blocks
//! that have something to do, wherever they lie in the tile, turns the words of four of them into
//! vectors with one block in each lane and goes through the same steps for all four without a
//! branch on what a block holds.
//!
//! Both forms leave the same counters, the same ring and the same totals. The tests at the end
//! compare them.

use core::arch::x86_64::{
    __m256i, _mm_add_epi16, _mm_add_epi64, _mm_cvtsi64_si128, _mm_cvtsi128_si32, _mm_cvtsi128_si64,
    _mm_unpackhi_epi64, _mm256_add_epi8, _mm256_and_si256, _mm256_andnot_si256,
    _mm256_castsi128_si256, _mm256_castsi256_pd, _mm256_castsi256_si128, _mm256_cmpeq_epi64,
    _mm256_cmpgt_epi64, _mm256_extracti128_si256, _mm256_inserti128_si256, _mm256_maddubs_epi16,
    _mm256_movemask_pd, _mm256_or_si256, _mm256_sad_epu8, _mm256_set1_epi8, _mm256_set1_epi64x,
    _mm256_setr_epi8, _mm256_setr_epi64x, _mm256_setzero_si256, _mm256_shuffle_epi8,
    _mm256_srli_epi16, _mm256_sub_epi8, _mm256_testz_si256, _mm256_unpackhi_epi64,
    _mm256_unpacklo_epi64, _mm256_xor_si256,
};
use core::hint::select_unpredictable;

use super::clock::FrameNumber;
use super::counting::{bs_active_levels_mask, bs_all_levels_mask};
use super::counting_bs::{
    BitSlicedBand, BitSlicedCore, BsDeltaAcc, EpochMasks, saturating_sub_const_u6,
};
use crate::simd::Avx2;

/// The blocks that go through a kernel together, one in each lane of a vector.
const GROUP: usize = 4;

/// The most blocks that one pass takes: one bit for each in a word.
const MOST_BLOCKS: usize = 64;

/// What one frame does to some blocks of one tile of a counter.
pub(super) struct TilePass<'a> {
    /// The first block, as the band and as its tile count it, and the number of blocks, at most 64.
    pub(super) blk0: usize,
    pub(super) local0: usize,
    pub(super) blocks: usize,
    /// Where the tile's row of the frame that leaves the counting window starts in the ring.
    pub(super) old_ring_base: usize,
    /// The blocks whose transitions are recorded, one bit each, counted from `blk0`.
    pub(super) tr_blocks: u64,
    /// The blocks that have runs which started in the frame that leaves the window.
    pub(super) exp_blocks: u64,
    /// The rising and the falling transitions of each block from `blk0` on. Only the words of the
    /// blocks in `tr_blocks` are read.
    pub(super) rise: &'a [u64],
    pub(super) fall: &'a [u64],
    pub(super) now: FrameNumber,
    pub(super) em: &'a EpochMasks,
    pub(super) max_ring: usize,
}

/// The blocks with transitions of a pass, one bit each, and the words that it reads, one for each of
/// its blocks.
struct Words<'a> {
    tr_blocks: u64,
    rise: &'a [u64],
    fall: &'a [u64],
    /// The runs that started in the frame that leaves the window. A word counts only where its block
    /// is in `exp_blocks`.
    leaving: &'a [u64],
    exp_blocks: u64,
}

/// Room for what the kernel finds in the blocks with transitions, four blocks in each entry, in the
/// order of the blocks. The last entry may have less than four: its other lanes hold no run.
struct Found<'a> {
    at: &'a mut [[u32; GROUP]],
    /// The runs that start, and those of them that start after a pause.
    starts: &'a mut [[u64; GROUP]],
    paused: &'a mut [[u64; GROUP]],
}

/// One bit for each lane of a [`Found`], the first lane of the first entry lowest.
struct Lanes {
    /// A run starts.
    starts: u64,
    /// A run starts after a pause.
    paused: u64,
    /// A pixel may have six runs or more.
    deep: u64,
}

/// The lowest four blocks in `blocks`, which it takes out. Where fewer are left, the first one
/// stands in the other lanes too, and the second value has a bit only for the lanes before them.
/// `blocks` has one at least.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn next_four(blocks: &mut u64) -> ([u32; GROUP], __m256i) {
    let left = i64::from(blocks.count_ones());
    let first = blocks.trailing_zeros();
    let at = core::array::from_fn(|_| {
        let block = if *blocks == 0 {
            first
        } else {
            blocks.trailing_zeros()
        };
        *blocks &= blocks.wrapping_sub(1);
        block
    });
    let taken = _mm256_cmpgt_epi64(_mm256_set1_epi64x(left), _mm256_setr_epi64x(0, 1, 2, 3));
    (at, taken)
}

/// The words of four blocks, one in each lane.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn words_at(words: &[u64], at: [usize; GROUP]) -> __m256i {
    bytemuck::cast(at.map(|block| words[block]))
}

/// The histogram by 16 columns of pixels that some counters keep next to their totals: see
/// `BitSlicedBand::tile_hist`.
struct Tiles<'a> {
    /// A word for each of the levels 0 to 6 and each block of a row of blocks, with four counts in
    /// it.
    words: &'a mut [u64],
    /// The blocks of a row.
    per_row: usize,
    /// The place in its row of each block of the pass.
    places: &'a [u16],
    /// One bit for each level with a change.
    dirty: &'a mut u8,
}

impl<'a> Tiles<'a> {
    /// The histogram of `bs` for the blocks from `blk0` on, or nothing to write to when it keeps
    /// none.
    fn of(
        words: &'a mut [u64],
        per_row: usize,
        places: &'a [u16],
        dirty: &'a mut u8,
        blocks: core::ops::Range<usize>,
    ) -> Self {
        let places = if per_row == 0 { &[] } else { &places[blocks] };
        Self {
            words,
            per_row,
            places,
            dirty,
        }
    }

    /// The places of four blocks of the pass, which only a histogram has.
    #[inline]
    fn places_of<const TILED: bool>(&self, at: [usize; GROUP]) -> [u16; GROUP] {
        if TILED {
            at.map(|block| self.places[block])
        } else {
            [0; GROUP]
        }
    }
}

/// A byte of a level's total takes the changes of 8 pixels in each group, and holds -128 to 127.
const MOST_GROUPS_IN_A_BYTE: usize = 15;

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn load(words: &[u64; GROUP]) -> __m256i {
    bytemuck::cast(*words)
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn store(words: &mut [u64; GROUP], lanes: __m256i) {
    *words = bytemuck::cast(lanes);
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn splat(word: u64) -> __m256i {
    _mm256_set1_epi64x(word.cast_signed())
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn splat6(words: &[u64; 6]) -> [__m256i; 6] {
    [
        splat(words[0]),
        splat(words[1]),
        splat(words[2]),
        splat(words[3]),
        splat(words[4]),
        splat(words[5]),
    ]
}

/// The bits of `lanes` that are not in `gone`.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn without(lanes: __m256i, gone: __m256i) -> __m256i {
    _mm256_andnot_si256(gone, lanes)
}

/// Whether no lane has a bit set.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn is_empty(lanes: __m256i) -> bool {
    _mm256_testz_si256(lanes, lanes) != 0
}

/// One bit for each lane that has a bit set.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn lanes_with_bits(lanes: __m256i) -> u64 {
    let empty = _mm256_cmpeq_epi64(lanes, _mm256_setzero_si256());
    !u64::from(_mm256_movemask_pd(_mm256_castsi256_pd(empty)).cast_unsigned()) & 15
}

/// Two neighbouring words of four blocks as two planes, with one block in each lane.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn planes(four: [[u64; 2]; GROUP]) -> [__m256i; 2] {
    let [a, b, c, d] = four;
    let ac =
        _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(bytemuck::cast(a)), bytemuck::cast(c));
    let bd =
        _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(bytemuck::cast(b)), bytemuck::cast(d));
    [_mm256_unpacklo_epi64(ac, bd), _mm256_unpackhi_epi64(ac, bd)]
}

/// The reverse of [`planes`]: the two words of each of the four blocks.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn words(planes: [__m256i; 2]) -> [[u64; 2]; GROUP] {
    let ac = _mm256_unpacklo_epi64(planes[0], planes[1]);
    let bd = _mm256_unpackhi_epi64(planes[0], planes[1]);
    [
        bytemuck::cast(_mm256_castsi256_si128(ac)),
        bytemuck::cast(_mm256_castsi256_si128(bd)),
        bytemuck::cast(_mm256_extracti128_si256::<1>(ac)),
        bytemuck::cast(_mm256_extracti128_si256::<1>(bd)),
    ]
}

/// The six planes of a number of six bits for each pixel of four blocks.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn six_planes(four: [&[u64; 6]; GROUP]) -> [__m256i; 6] {
    let [a, b, c, d] = four.map(|six| six.as_chunks::<2>().0);
    let [p0, p1] = planes([a[0], b[0], c[0], d[0]]);
    let [p2, p3] = planes([a[1], b[1], c[1], d[1]]);
    let [p4, p5] = planes([a[2], b[2], c[2], d[2]]);
    [p0, p1, p2, p3, p4, p5]
}

/// The number of set bits in each byte.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn ones_of_bytes(bits: __m256i) -> __m256i {
    let low = _mm256_set1_epi8(0x0F);
    let ones = _mm256_setr_epi8(
        0, 1, 1, 2, 1, 2, 2, 3, 1, 2, 2, 3, 2, 3, 3, 4, 0, 1, 1, 2, 1, 2, 2, 3, 1, 2, 2, 3, 2, 3,
        3, 4,
    );
    let of_low = _mm256_shuffle_epi8(ones, _mm256_and_si256(bits, low));
    let of_high = _mm256_shuffle_epi8(ones, _mm256_and_si256(_mm256_srli_epi16::<4>(bits), low));
    _mm256_add_epi8(of_low, of_high)
}

/// What a group of four blocks changes besides its counts: the totals of the levels and, for a
/// counter that keeps one, the histogram of tiles.
struct Levels<'t, 'a> {
    totals: &'t mut [__m256i; 11],
    tiles: &'t mut Tiles<'a>,
    /// The place of each block of the group in a row of the histogram.
    places: [u16; GROUP],
}

/// Adds the pixels that reach a level and takes off those that leave it, byte by byte, and with
/// `TILED` in the histogram of tiles as well. Without `GAINS` no pixel reaches a level.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn change_level<const GAINS: bool, const TILED: bool>(
    levels: &mut Levels<'_, '_>,
    level: usize,
    reach: __m256i,
    leave: __m256i,
) {
    let more = if GAINS {
        ones_of_bytes(reach)
    } else {
        _mm256_setzero_si256()
    };
    let change = _mm256_sub_epi8(more, ones_of_bytes(leave));
    let total = &mut levels.totals[level];
    *total = _mm256_add_epi8(*total, change);
    if TILED && level < 7 {
        // Two neighbouring bytes together count 16 columns, and a word of the histogram has four
        // such counts. Two blocks of a group may share a word, so the words change one after the
        // other.
        let change = _mm256_maddubs_epi16(_mm256_set1_epi8(1), change);
        let pairs = [
            _mm256_castsi256_si128(change),
            _mm256_extracti128_si256::<1>(change),
        ];
        let tiles = &mut *levels.tiles;
        let row = &mut tiles.words[level * tiles.per_row..][..tiles.per_row];
        for (pair, blocks) in pairs.into_iter().zip(levels.places.as_chunks::<2>().0) {
            for (change, &block) in [pair, _mm_unpackhi_epi64(pair, pair)]
                .into_iter()
                .zip(blocks)
            {
                let word = &mut row[usize::from(block)];
                let counts = _mm_add_epi16(_mm_cvtsi64_si128(word.cast_signed()), change);
                *word = _mm_cvtsi128_si64(counts).cast_unsigned();
            }
        }
        let has_change = !is_empty(_mm256_or_si256(reach, leave));
        *tiles.dirty |= u8::from(has_change) << level;
    }
}

/// Adds the bytes of each level's total to `delta` and empties them.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn add_levels(totals: &mut [__m256i], delta: &mut [i32; 11]) {
    // A byte holds its total plus 128 once its top bit is turned, and the 32 bytes add 4096
    // together.
    let turn = _mm256_set1_epi8(i8::MIN);
    let zero = _mm256_setzero_si256();
    for (total, delta) in totals.iter_mut().zip(delta) {
        let sums = _mm256_sad_epu8(_mm256_xor_si256(*total, turn), zero);
        let halves = _mm_add_epi64(
            _mm256_castsi256_si128(sums),
            _mm256_extracti128_si256::<1>(sums),
        );
        let sum = _mm_add_epi64(halves, _mm_unpackhi_epi64(halves, halves));
        *delta += _mm_cvtsi128_si32(sum) - 4096;
        *total = zero;
    }
}

/// Gives one run to the pixels in `inc` and takes one off those in `dec`, which have one. No pixel
/// is in both.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn step(count: [__m256i; 6], inc: __m256i, dec: __m256i) -> [__m256i; 6] {
    let mut carry = _mm256_or_si256(dec, inc);
    count.map(|plane| {
        let now = _mm256_xor_si256(plane, carry);
        carry = _mm256_and_si256(carry, _mm256_xor_si256(plane, dec));
        now
    })
}

/// Gives one run to the pixels in `inc` and takes one off those in `dec`, and adds to `levels` the
/// pixels that reach each level and takes off those that leave it. No pixel is in both. `WIDE`
/// counts the levels from 7 on as well, without `GAINS` no pixel is in `inc`, and `TILED` keeps the
/// histogram of tiles. Returns the counts after the change.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn change_counts<const WIDE: bool, const GAINS: bool, const TILED: bool>(
    count: [__m256i; 6],
    inc: __m256i,
    dec: __m256i,
    mut levels: Levels<'_, '_>,
) -> [__m256i; 6] {
    // A pixel without a run has none to lose: its count stays, as in the form for single blocks.
    let [c0, c1, c2, c3, c4, c5] = count;
    let from_16 = _mm256_or_si256(c4, c5);
    let from_8 = _mm256_or_si256(from_16, c3);
    let from_4 = _mm256_or_si256(from_8, c2);
    let not_0 = _mm256_or_si256(c0, c1);
    let count_now = step(
        count,
        inc,
        _mm256_and_si256(dec, _mm256_or_si256(from_4, not_0)),
    );

    // Level `k` gains the pixels that go from `k` runs to `k + 1` and loses those that come back.
    // Level 0 also loses the pixels whose run leaves when they have none, again as single blocks
    // do.
    let one = without(c0, c1);
    let two = without(c1, c0);
    let three = _mm256_and_si256(c0, c1);
    let up_0 = without(inc, from_4);
    let down_0 = without(dec, from_4);
    change_level::<GAINS, TILED>(&mut levels, 0, without(up_0, not_0), without(down_0, c1));
    change_level::<GAINS, TILED>(
        &mut levels,
        1,
        _mm256_and_si256(up_0, one),
        _mm256_and_si256(down_0, two),
    );
    change_level::<GAINS, TILED>(
        &mut levels,
        2,
        _mm256_and_si256(up_0, two),
        _mm256_and_si256(down_0, three),
    );
    // Most groups have no pixel that gains a fourth run or loses one of four and more.
    let high = _mm256_or_si256(
        _mm256_and_si256(inc, _mm256_or_si256(three, from_4)),
        _mm256_and_si256(dec, from_4),
    );
    if SKIP_QUIET_LEVELS && is_empty(high) {
        return count_now;
    }
    let up_4 = _mm256_and_si256(without(inc, from_8), c2);
    let down_4 = _mm256_and_si256(without(dec, from_8), c2);
    change_level::<GAINS, TILED>(
        &mut levels,
        3,
        _mm256_and_si256(up_0, three),
        without(down_4, not_0),
    );
    change_level::<GAINS, TILED>(
        &mut levels,
        4,
        without(up_4, not_0),
        _mm256_and_si256(down_4, one),
    );
    change_level::<GAINS, TILED>(
        &mut levels,
        5,
        _mm256_and_si256(up_4, one),
        _mm256_and_si256(down_4, two),
    );
    change_level::<GAINS, TILED>(
        &mut levels,
        6,
        _mm256_and_si256(up_4, two),
        _mm256_and_si256(down_4, three),
    );
    if WIDE {
        let higher = _mm256_or_si256(
            _mm256_and_si256(inc, _mm256_or_si256(_mm256_and_si256(three, c2), from_8)),
            _mm256_and_si256(dec, from_8),
        );
        if SKIP_QUIET_LEVELS && is_empty(higher) {
            return count_now;
        }
        let not_8 = _mm256_or_si256(from_16, c2);
        let up_8 = _mm256_and_si256(without(inc, not_8), c3);
        let down_8 = _mm256_and_si256(without(dec, not_8), c3);
        change_level::<GAINS, TILED>(
            &mut levels,
            7,
            _mm256_and_si256(up_4, three),
            without(down_8, not_0),
        );
        change_level::<GAINS, TILED>(
            &mut levels,
            8,
            without(up_8, not_0),
            _mm256_and_si256(down_8, one),
        );
        change_level::<GAINS, TILED>(
            &mut levels,
            9,
            _mm256_and_si256(up_8, one),
            _mm256_and_si256(down_8, two),
        );
        change_level::<GAINS, TILED>(
            &mut levels,
            10,
            _mm256_and_si256(up_8, two),
            _mm256_and_si256(down_8, three),
        );
    }
    count_now
}

/// Whether the levels from 3 on are left out for a group in which no pixel changes there.
const SKIP_QUIET_LEVELS: bool = true;

fearless_simd::kernel!(
    /// Records the transitions in `words_of` of the blocks of `core`, for as many blocks as `found`
    /// has room for, takes the runs that leave off their counters and adds the changes of each level
    /// to `delta`. `WIDE` counts the levels from 7 on as well, and `TILED` keeps the histogram in
    /// `tiles`.
    fn record_kernel<'a, const WIDE: bool, const TILED: bool>(
        avx2: Avx2,
        core: &mut [BitSlicedCore],
        words_of: Words<'a>,
        em: &EpochMasks,
        tiles: Tiles<'a>,
        delta: &mut [i32; 11],
        found: Found<'a>,
    ) -> Lanes {
        let mut tiles = tiles;
        let mut blocks = words_of.tr_blocks;
        let none = 0;
        let groups = found.at.len().min(MOST_BLOCKS / GROUP);
        let places = &mut found.at[..groups];
        let (starts, paused) = (&mut found.starts[..groups], &mut found.paused[..groups]);
        let mut with = Lanes {
            starts: 0,
            paused: 0,
            deep: 0,
        };
        let now_cm = splat6(&em.now_cm);
        let wf_ncm = splat6(&em.wf_ncm);
        let window_counts = splat(if em.wf_thresh == 0 { 0 } else { !0 });
        let mut totals = [_mm256_setzero_si256(); 11];
        let levels = if WIDE { 11 } else { 7 };
        let mut in_a_byte = 0;
        for group in 0..groups {
            if blocks == 0 {
                break;
            }
            if in_a_byte == MOST_GROUPS_IN_A_BYTE {
                add_levels(&mut totals[..levels], delta);
                in_a_byte = 0;
            }
            in_a_byte += 1;
            let (place, taken) = next_four(&mut blocks);
            let at = place.map(|block| block as usize);
            let four = [&core[at[0]], &core[at[1]], &core[at[2]], &core[at[3]]];
            let rising = _mm256_and_si256(words_at(words_of.rise, at), taken);
            let falling = _mm256_and_si256(words_at(words_of.fall, at), taken);
            // Which blocks lose a run is hard to predict, so there is no branch on it, and the
            // ring, which is seldom in a cache, is only read for those that do.
            let exp = at.map(|block| {
                let loses = words_of.exp_blocks >> block & 1 != 0;
                *select_unpredictable(loses, &words_of.leaving[block], &none)
            });
            let exp = _mm256_and_si256(load(&exp), taken);
            let count = six_planes(four.map(|block| &block.cnt));
            let last = six_planes(four.map(|block| &block.last_tr_off));
            let [has_dir, last_dir] = planes(four.map(|block| [block.has_dir, block.last_dir]));

            // A transition in the direction of the pixel's last one goes on with its run while that
            // last one is inside the counting window, and starts a run after a pause when it is
            // not.
            let tr = _mm256_or_si256(rising, falling);
            let same = without(
                _mm256_and_si256(tr, has_dir),
                _mm256_xor_si256(last_dir, falling),
            );
            let mut inside = _mm256_or_si256(last[0], wf_ncm[0]);
            for (&plane, &ncm) in last[1..].iter().zip(&wf_ncm[1..]) {
                inside = _mm256_or_si256(
                    _mm256_and_si256(plane, inside),
                    _mm256_and_si256(ncm, _mm256_or_si256(plane, inside)),
                );
            }
            let inside = _mm256_and_si256(inside, window_counts);
            let ns = without(tr, _mm256_and_si256(same, inside));
            let pn = without(same, inside);

            let has_dir = _mm256_or_si256(has_dir, tr);
            let last_dir = _mm256_or_si256(without(last_dir, tr), falling);
            let mut last_now = last;
            for (plane, &cm) in last_now.iter_mut().zip(&now_cm) {
                *plane =
                    _mm256_xor_si256(*plane, _mm256_and_si256(_mm256_xor_si256(*plane, cm), tr));
            }

            // A pixel whose run leaves while another starts keeps its count. The others lose or
            // gain one.
            let levels = Levels {
                totals: &mut totals,
                places: tiles.places_of::<TILED>(at),
                tiles: &mut tiles,
            };
            let count_now = change_counts::<WIDE, true, TILED>(
                count,
                without(ns, exp),
                without(exp, ns),
                levels,
            );

            // The last lane first: where an entry names a block several times, its first lane holds
            // the block's changes and is written last.
            for pair in 0..3 {
                let counts = words([count_now[2 * pair], count_now[2 * pair + 1]]);
                let lasts = words([last_now[2 * pair], last_now[2 * pair + 1]]);
                for lane in (0..GROUP).rev() {
                    let block = &mut core[at[lane]];
                    block.cnt.as_chunks_mut::<2>().0[pair] = counts[lane];
                    block.last_tr_off.as_chunks_mut::<2>().0[pair] = lasts[lane];
                }
            }
            let directions = words([has_dir, last_dir]);
            for lane in (0..GROUP).rev() {
                let block = &mut core[at[lane]];
                [block.has_dir, block.last_dir] = directions[lane];
            }

            places[group] = place;
            store(&mut starts[group], ns);
            store(&mut paused[group], pn);
            with.starts |= lanes_with_bits(ns) << (GROUP * group);
            with.paused |= lanes_with_bits(pn) << (GROUP * group);
            let [_, n1, n2, n3, n4, n5] = count_now;
            let six = _mm256_or_si256(
                _mm256_or_si256(_mm256_and_si256(n2, n1), n3),
                _mm256_or_si256(n4, n5),
            );
            with.deep |= lanes_with_bits(six) << (GROUP * group);
        }
        add_levels(&mut totals[..levels], delta);
        with
    }
);

fearless_simd::kernel!(
    /// Takes the runs in `leaving` off the counters of the blocks of `core` in `blocks` and adds the
    /// changes of each level to `delta`. `WIDE` counts the levels from 7 on as well, and `TILED`
    /// keeps the histogram in `tiles`.
    fn leave_kernel<'a, const WIDE: bool, const TILED: bool>(
        avx2: Avx2,
        core: &mut [BitSlicedCore],
        blocks: u64,
        leaving: &[u64],
        tiles: Tiles<'a>,
        delta: &mut [i32; 11],
    ) {
        let mut tiles = tiles;
        let mut blocks = blocks;
        let zero = _mm256_setzero_si256();
        let mut totals = [zero; 11];
        let levels = if WIDE { 11 } else { 7 };
        let mut in_a_byte = 0;
        while blocks != 0 {
            if in_a_byte == MOST_GROUPS_IN_A_BYTE {
                add_levels(&mut totals[..levels], delta);
                in_a_byte = 0;
            }
            in_a_byte += 1;
            let (place, taken) = next_four(&mut blocks);
            let at = place.map(|block| block as usize);
            let leaving = _mm256_and_si256(words_at(leaving, at), taken);
            let four = [&core[at[0]], &core[at[1]], &core[at[2]], &core[at[3]]];
            let count = six_planes(four.map(|block| &block.cnt));
            let levels = Levels {
                totals: &mut totals,
                places: tiles.places_of::<TILED>(at),
                tiles: &mut tiles,
            };
            let count_now = change_counts::<WIDE, false, TILED>(count, zero, leaving, levels);
            for pair in 0..3 {
                let counts = words([count_now[2 * pair], count_now[2 * pair + 1]]);
                for lane in (0..GROUP).rev() {
                    core[at[lane]].cnt.as_chunks_mut::<2>().0[pair] = counts[lane];
                }
            }
        }
        add_levels(&mut totals[..levels], delta);
    }
);

fearless_simd::kernel!(
    /// Takes `shift`, which is below 64, off the offsets of the last transitions of every block.
    /// They stop at 0.
    fn move_offsets_kernel(avx2: Avx2, core: &mut [[BitSlicedCore; GROUP]], shift: u32) {
        let digit = |place: u32| splat(if (shift >> place) & 1 == 0 { 0 } else { !0 });
        let shift = [digit(0), digit(1), digit(2), digit(3), digit(4), digit(5)];
        for four in core {
            let mut last = six_planes(four.each_ref().map(|block| &block.last_tr_off));
            let mut borrow = _mm256_setzero_si256();
            for (plane, &less) in last.iter_mut().zip(&shift) {
                let differs = _mm256_xor_si256(*plane, less);
                *plane = _mm256_xor_si256(differs, borrow);
                // Where the two digits are the same, the borrow stays. Else it is the digit of `less`.
                let change = _mm256_and_si256(differs, _mm256_xor_si256(borrow, less));
                borrow = _mm256_xor_si256(borrow, change);
            }
            for pair in 0..3 {
                let lasts = words([
                    without(last[2 * pair], borrow),
                    without(last[2 * pair + 1], borrow),
                ]);
                for (block, lasts) in four.iter_mut().zip(lasts) {
                    block.last_tr_off.as_chunks_mut::<2>().0[pair] = lasts;
                }
            }
        }
    }
);

/// Takes `shift` off the offsets of the last transitions of every block in `core`, which stop at 0.
pub(super) fn move_offsets(avx2: Avx2, core: &mut [BitSlicedCore], shift: u32) {
    let (groups, rest) = core.as_chunks_mut::<GROUP>();
    let rest = if shift < 64 {
        move_offsets_kernel(avx2, groups, shift);
        rest
    } else {
        core
    };
    for block in rest {
        saturating_sub_const_u6(&mut block.last_tr_off, shift);
    }
}

/// The places of the bits that are set in `word`, the lowest first.
fn bits(mut word: u64) -> impl Iterator<Item = usize> {
    core::iter::from_fn(move || {
        let place = (word != 0).then(|| word.trailing_zeros() as usize)?;
        word &= word - 1;
        Some(place)
    })
}

/// Does what the loops over single blocks do for one pass: see the module's description.
///
/// `out_ns` and `out_pn` get the starts and the starts after a pause of each block with a
/// transition that they have room for when `WRITE_NS_PN` is set.
pub(super) fn record_tile_pass<const WRITE_NS_PN: bool>(
    avx2: Avx2,
    bs: &mut BitSlicedBand,
    pass: &TilePass<'_>,
    acc: &mut BsDeltaAcc,
    newest: &mut u16,
    out_ns: &mut [u64],
    out_pn: &mut [u64],
) {
    debug_assert!(pass.blocks <= MOST_BLOCKS && pass.local0 + pass.blocks <= bs.tile_blocks);
    let quiet = QuietPass {
        blk0: pass.blk0,
        blocks: pass.blocks,
        old_ring_row: pass.old_ring_base + pass.local0,
        exp_blocks: pass.exp_blocks & !pass.tr_blocks,
        max_ring: pass.max_ring,
    };
    record_leaving_runs(avx2, bs, &quiet, acc);
    // Room for the blocks with transitions, so that a pass with few of them sets up few words.
    match pass.tr_blocks.count_ones() {
        0 => {}
        1..=16 => changed_pass::<4, WRITE_NS_PN>(avx2, bs, pass, acc, newest, out_ns, out_pn),
        17..=32 => changed_pass::<8, WRITE_NS_PN>(avx2, bs, pass, acc, newest, out_ns, out_pn),
        _ => changed_pass::<16, WRITE_NS_PN>(avx2, bs, pass, acc, newest, out_ns, out_pn),
    }
}

/// The blocks of one tile of a counter that have no transition in a frame and lose the runs which
/// started in the frame that leaves the counting window.
pub(super) struct QuietPass {
    /// The first block as the band counts it, and the number of blocks, at most 64.
    pub(super) blk0: usize,
    pub(super) blocks: usize,
    /// Where the words of the frame that leaves the window start in the ring for the first block.
    pub(super) old_ring_row: usize,
    /// The blocks that lose runs, one bit each, counted from `blk0`.
    pub(super) exp_blocks: u64,
    pub(super) max_ring: usize,
}

/// Takes the runs that leave the counting window off the counters of blocks without a transition,
/// as the loop over the blocks that only lose runs does.
pub(super) fn record_leaving_runs(
    avx2: Avx2,
    bs: &mut BitSlicedBand,
    runs: &QuietPass,
    acc: &mut BsDeltaAcc,
) {
    let lose = runs.exp_blocks;
    if lose == 0 {
        return;
    }
    let old_row = &bs.start_ring[runs.old_ring_row..][..runs.blocks];
    let blocks = runs.blk0..runs.blk0 + runs.blocks;
    let per_row = bs.tile_hist_bpr;
    let tiles = Tiles::of(
        &mut bs.tile_hist,
        per_row,
        &bs.tile_hist_bx,
        &mut bs.tile_hist_dirty,
        blocks.clone(),
    );
    let core = &mut bs.core[blocks];
    debug_assert!(per_row == 0 || runs.max_ring <= 7);
    let delta = &mut acc.delta;
    match (per_row != 0, runs.max_ring > 7) {
        (true, _) => leave_kernel::<false, true>(avx2, core, lose, old_row, tiles, delta),
        (false, true) => leave_kernel::<true, false>(avx2, core, lose, old_row, tiles, delta),
        (false, false) => leave_kernel::<false, false>(avx2, core, lose, old_row, tiles, delta),
    }
}

/// The blocks with transitions of [`record_tile_pass`], for at most `GROUPS` groups of them.
fn changed_pass<const GROUPS: usize, const WRITE_NS_PN: bool>(
    avx2: Avx2,
    bs: &mut BitSlicedBand,
    pass: &TilePass<'_>,
    acc: &mut BsDeltaAcc,
    newest: &mut u16,
    out_ns: &mut [u64],
    out_pn: &mut [u64],
) {
    let old_base = pass.old_ring_base + pass.local0;
    let now_base = pass.em.now_ring_base + pass.local0;

    let words = Words {
        tr_blocks: pass.tr_blocks,
        rise: pass.rise,
        fall: &pass.fall[..pass.rise.len()],
        leaving: &bs.start_ring[old_base..][..pass.blocks],
        exp_blocks: pass.exp_blocks,
    };
    let blocks = pass.blk0..pass.blk0 + pass.blocks;
    let per_row = bs.tile_hist_bpr;
    let tiles = Tiles::of(
        &mut bs.tile_hist,
        per_row,
        &bs.tile_hist_bx,
        &mut bs.tile_hist_dirty,
        blocks.clone(),
    );
    let core = &mut bs.core[blocks];
    let (em, delta) = (pass.em, &mut acc.delta);
    debug_assert!(per_row == 0 || pass.max_ring <= 7);
    let mut at = [[0_u32; GROUP]; GROUPS];
    let mut starts = [[0_u64; GROUP]; GROUPS];
    let mut paused = [[0_u64; GROUP]; GROUPS];
    let found = Found {
        at: &mut at,
        starts: &mut starts,
        paused: &mut paused,
    };
    let lanes = match (per_row != 0, pass.max_ring > 7) {
        (true, _) => record_kernel::<false, true>(avx2, core, words, em, tiles, delta, found),
        (false, true) => record_kernel::<true, false>(avx2, core, words, em, tiles, delta, found),
        (false, false) => record_kernel::<false, false>(avx2, core, words, em, tiles, delta, found),
    };

    // The frame that leaves and this frame may share a row of the ring. Its words have been read.
    let (at, starts, paused) = (
        at.as_flattened(),
        starts.as_flattened(),
        paused.as_flattened(),
    );
    let mut new_starts = 0_u64;
    for place in bits(lanes.starts) {
        let i = at[place] as usize;
        bs.start_ring[now_base + i] = starts[place];
        new_starts |= 1_u64 << i;
    }
    let all_levels = bs_all_levels_mask(pass.max_ring);
    for place in bits(lanes.starts & lanes.deep) {
        if *newest == all_levels {
            break;
        }
        let block = &bs.core[pass.blk0 + at[place] as usize];
        *newest |= bs_active_levels_mask(&block.cnt, pass.max_ring);
    }
    // The pauses in the order of the blocks, as the loop over single blocks notes them.
    for place in bits(lanes.paused) {
        let block = pass.blk0 + at[place] as usize;
        bs.record_paused_block(block, paused[place], pass.now, pass.em, acc);
    }
    if WRITE_NS_PN {
        let picked = pass.tr_blocks.count_ones() as usize;
        for (&i, (&starts, &paused)) in at.iter().zip(starts.iter().zip(paused)).take(picked) {
            let i = i as usize;
            if i < out_ns.len() && i < out_pn.len() {
                out_ns[i] = starts;
                out_pn[i] = paused;
            }
        }
    }
    if new_starts != 0 {
        bs.commit_tile_starts_bmp(pass.now, pass.em, pass.local0, new_starts);
    }
}

#[cfg(test)]
mod tests {
    use super::super::counting::run_bs_masked_tr;
    use super::super::counting_bs::BS_RING_W;
    use super::*;

    /// The words that no pass may change.
    const UNTOUCHED: u64 = 0xA5A5_5A5A_A5A5_5A5A;

    struct Random(u64);

    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, limit: u64) -> u64 {
            self.next() % limit
        }

        /// A word with no bit, a few, half, most or all of them.
        fn word(&mut self) -> u64 {
            match self.below(8) {
                0 | 1 => 0,
                2 => self.next() & self.next() & self.next() & self.next(),
                3 => 1 << self.below(64),
                4 | 5 => self.next(),
                6 => self.next() | self.next() | self.next(),
                _ => !0,
            }
        }
    }

    /// The form that runs on every processor: the loop over the blocks that only lose runs, then
    /// the loop over the blocks with transitions.
    fn plain_pass<const WRITE_NS_PN: bool>(
        bs: &mut BitSlicedBand,
        pass: &TilePass<'_>,
        acc: &mut BsDeltaAcc,
        newest: &mut u16,
        out_ns: &mut [u64],
        out_pn: &mut [u64],
    ) {
        if bs.has_tile_hist() {
            return plain_pass_with_tiles(bs, pass, acc, newest);
        }
        let mut leaving = pass.exp_blocks & !pass.tr_blocks;
        while leaving != 0 {
            let i = leaving.trailing_zeros() as usize;
            leaving &= leaving - 1;
            let exp = bs.start_ring[pass.old_ring_base + pass.local0 + i];
            if exp != 0 {
                bs.dec_block_exp_acc(pass.blk0 + i, exp, pass.max_ring, acc);
            }
        }
        run_bs_masked_tr::<WRITE_NS_PN>(
            bs,
            pass.blk0,
            pass.local0,
            pass.old_ring_base,
            pass.tr_blocks,
            pass.exp_blocks,
            pass.rise,
            pass.fall,
            pass.now,
            pass.em,
            pass.max_ring,
            acc,
            newest,
            out_ns,
            out_pn,
        );
    }

    /// The loops over single blocks for a counter with a histogram of tiles, as
    /// `record_bs_tile_inner` has them.
    fn plain_pass_with_tiles(
        bs: &mut BitSlicedBand,
        pass: &TilePass<'_>,
        acc: &mut BsDeltaAcc,
        newest: &mut u16,
    ) {
        let old_base = pass.old_ring_base + pass.local0;
        let now_base = pass.em.now_ring_base + pass.local0;
        let mut leaving = pass.exp_blocks & !pass.tr_blocks;
        while leaving != 0 {
            let i = leaving.trailing_zeros() as usize;
            leaving &= leaving - 1;
            let exp = bs.start_ring[old_base + i];
            if exp != 0 {
                bs.dec_block_exp_acc_t::<true>(pass.blk0 + i, exp, pass.max_ring, acc);
            }
        }
        let all_levels = bs_all_levels_mask(pass.max_ring);
        let mut starts = 0_u64;
        let mut changed = pass.tr_blocks;
        while changed != 0 {
            let i = changed.trailing_zeros() as usize;
            changed &= changed - 1;
            let blk = pass.blk0 + i;
            let exp = if (pass.exp_blocks >> i) & 1 == 0 {
                0
            } else {
                bs.start_ring[old_base + i]
            };
            let (ns, _, deep) = bs.record_block_tile_no_store_acc_t::<true>(
                blk,
                pass.rise[i],
                pass.fall[i],
                exp,
                pass.now,
                pass.em,
                pass.max_ring,
                acc,
            );
            if ns != 0 {
                bs.start_ring[now_base + i] = ns;
                starts |= 1 << i;
                if deep && *newest != all_levels {
                    *newest |= bs_active_levels_mask(&bs.core[blk].cnt, pass.max_ring);
                }
            }
        }
        if starts != 0 {
            bs.commit_tile_starts_bmp(pass.now, pass.em, pass.local0, starts);
        }
    }

    fn assert_same(plain: &BitSlicedBand, wide: &BitSlicedBand, what: &str) {
        for (blk, (a, b)) in plain.core.iter().zip(&wide.core).enumerate() {
            assert_eq!(a.cnt, b.cnt, "{what}: counts of block {blk}");
            assert_eq!(
                a.last_tr_off, b.last_tr_off,
                "{what}: last transitions of block {blk}"
            );
            assert_eq!(
                (a.has_dir, a.last_dir),
                (b.has_dir, b.last_dir),
                "{what}: directions of block {blk}"
            );
            assert_eq!(
                (a.pause_any, a.blk_newest_pause),
                (b.pause_any, b.blk_newest_pause),
                "{what}: pauses of block {blk}"
            );
        }
        assert_eq!(
            plain.tile_hist, wide.tile_hist,
            "{what}: histogram of tiles"
        );
        assert_eq!(
            plain.tile_hist_dirty, wide.tile_hist_dirty,
            "{what}: levels of the histogram with a change"
        );
        assert_eq!(plain.start_ring, wide.start_ring, "{what}: ring");
        assert_eq!(
            plain.slot_frame, wide.slot_frame,
            "{what}: frames of the ring"
        );
        assert_eq!(
            plain.tile_has_start, wide.tile_has_start,
            "{what}: blocks with starts"
        );
        assert_eq!(plain.pause_blocks, wide.pause_blocks, "{what}: pauses");
        assert_eq!(
            format!("{:?}", plain.pause_undo),
            format!("{:?}", wide.pause_undo),
            "{what}: overwritten pauses"
        );
        assert_eq!(
            (
                plain.band_epoch,
                plain.band_newest_pause,
                plain.pause_undo_max_frame
            ),
            (
                wide.band_epoch,
                wide.band_newest_pause,
                wide.pause_undo_max_frame
            ),
            "{what}: frames of the band"
        );
        assert_eq!(
            plain.pause_undo_blk_bmp, wide.pause_undo_blk_bmp,
            "{what}: blocks with overwritten pauses"
        );
    }

    /// What the frames of one comparison have in common.
    #[derive(Clone, Copy, Debug)]
    struct Case {
        /// The blocks of the band and of each of its tiles.
        band_blocks: usize,
        tile_blocks: usize,
        /// The blocks that the passes take.
        blk0: usize,
        blocks: usize,
        /// The frames of the counting window.
        window: u32,
        max_ring: usize,
        frames: u32,
        seed: u64,
        /// The blocks of a row when the counter keeps a histogram of tiles, or 0.
        tiles_per_row: usize,
    }

    impl Case {
        fn new_band(&self) -> BitSlicedBand {
            let mut band = BitSlicedBand::new_tiled(self.band_blocks * 64, self.tile_blocks);
            if self.tiles_per_row != 0 {
                band.enable_tile_hist(self.tiles_per_row * 64);
            }
            band
        }
    }

    /// The transitions of one frame for the blocks of `case`. Transitions against the last
    /// direction start a run each time, so the counts climb as far as the window lets them.
    /// Transitions in the last direction go on with a run or start one after a pause.
    fn transitions(random: &mut Random, band: &BitSlicedBand, case: Case) -> (Vec<u64>, Vec<u64>) {
        let mut rise = vec![0_u64; case.blocks];
        let mut fall = vec![0_u64; case.blocks];
        let frame_kind = random.below(10);
        if frame_kind == 0 {
            return (rise, fall);
        }
        for i in 0..case.blocks {
            let changed = if frame_kind == 1 { !0 } else { random.word() };
            let last_falling = band.core[case.blk0 + i].last_dir;
            let falling = match random.below(4) {
                0 => random.next(),
                1 => last_falling,
                _ => !last_falling,
            };
            fall[i] = changed & falling;
            rise[i] = changed & !falling;
        }
        (rise, fall)
    }

    /// Gives the row that leaves bits for pixels whose runs are gone from the counters already, as
    /// in a ring that was not emptied. Returns the blocks that got some.
    fn leave_more(
        random: &mut Random,
        bands: [&mut BitSlicedBand; 2],
        row: usize,
        blocks: usize,
    ) -> u64 {
        let more: Vec<u64> = (0..blocks)
            .map(|_| {
                if random.below(3) == 0 {
                    random.word()
                } else {
                    0
                }
            })
            .collect();
        for band in bands {
            for (starts, more) in band.start_ring[row..].iter_mut().zip(&more) {
                *starts |= more;
            }
        }
        (0..blocks).fold(0, |with, i| with | u64::from(more[i] != 0) << i)
    }

    /// Runs the same frames through both forms and compares the counters, the ring and what the
    /// passes tell their caller after each pass.
    fn compare<const WRITE_NS_PN: bool>(avx2: Avx2, case: Case) {
        let mut random = Random(case.seed | 1);
        let mut plain = case.new_band();
        let mut wide = plain.clone();
        let (tile, local0) = plain.tile_pos(case.blk0);
        let tile_blocks = plain.tile_blocks;
        let n = case.blocks;
        let mut cur_wf = 1;
        let mut batch_end = 0;
        for now in 1..=case.frames {
            let what = format!("{case:?}, frame {now}");
            let new_wf = (now + 1).saturating_sub(case.window).max(1);
            if now > batch_end {
                batch_end = now + u32::try_from(random.below(4)).expect("small");
                plain.begin_batch_frames(now, batch_end, new_wf);
                wide.begin_batch_frames(now, batch_end, new_wf);
            }
            let old_wf = core::mem::replace(&mut cur_wf, new_wf);
            if random.below(3) == 0 {
                plain.clear_tile_hist_dirty();
                wide.clear_tile_hist_dirty();
            }
            let mut em = plain.ensure_tile_epoch(tile, now, new_wf);
            wide.ensure_tile_epoch(tile, now, new_wf);
            if random.below(40) == 0 {
                // No last transition counts as inside the window.
                em.wf_thresh = 0;
                em.wf_ncm = [0; 6];
            }
            let old_slot = (old_wf as usize) % BS_RING_W;
            let has_old_slot = new_wf == old_wf + 1 && plain.slot_frame[old_slot] == old_wf;
            let mut leaving = if has_old_slot {
                plain.tile_local_bitmap_u64(tile, old_slot, local0, n)
            } else {
                0
            };
            // Not with a histogram of tiles: the form for single blocks takes such a pixel off a tile
            // that may have none, and a test build stops there.
            if has_old_slot && case.tiles_per_row == 0 && random.below(8) == 0 {
                let row = (tile * BS_RING_W + old_slot) * tile_blocks + local0;
                leaving |= leave_more(&mut random, [&mut plain, &mut wide], row, n);
            }
            let (rise, fall) = transitions(&mut random, &plain, case);
            let changed = (0..n).fold(0, |with, i| with | u64::from((rise[i] | fall[i]) != 0) << i);
            // One pass for all blocks, or two passes that share the blocks as a pair of counters
            // does.
            let second = match random.below(3) {
                0 => 0,
                1 => random.next(),
                _ => random.word(),
            };
            for part in [!second, second] {
                // Now and then the words of the transitions end after the last block that has one.
                let last_changed = (changed & part).bit_width() as usize;
                let given = if random.below(4) == 0 {
                    last_changed
                } else {
                    n
                };
                let pass = TilePass {
                    blk0: case.blk0,
                    local0,
                    blocks: n,
                    old_ring_base: (tile * BS_RING_W + old_slot) * tile_blocks,
                    tr_blocks: changed & part,
                    exp_blocks: leaving & part,
                    rise: &rise[..given],
                    fall: &fall[..given],
                    now,
                    em: &em,
                    max_ring: case.max_ring,
                };
                let (mut plain_acc, mut wide_acc) = (BsDeltaAcc::ZERO, BsDeltaAcc::ZERO);
                let mut newest = [u16::from(random.below(3) == 0) << 5; 2];
                let mut plain_out = [vec![UNTOUCHED; n], vec![UNTOUCHED; n]];
                let mut wide_out = plain_out.clone();
                {
                    let [ns, pn] = &mut plain_out;
                    plain_pass::<WRITE_NS_PN>(
                        &mut plain,
                        &pass,
                        &mut plain_acc,
                        &mut newest[0],
                        ns,
                        pn,
                    );
                    let [ns, pn] = &mut wide_out;
                    record_tile_pass::<WRITE_NS_PN>(
                        avx2,
                        &mut wide,
                        &pass,
                        &mut wide_acc,
                        &mut newest[1],
                        ns,
                        pn,
                    );
                }
                assert_same(&plain, &wide, &what);
                assert_eq!(
                    plain_acc.flush(),
                    wide_acc.flush(),
                    "{what}: changes of the levels"
                );
                assert_eq!(newest[0], newest[1], "{what}: levels with a new run");
                assert_eq!(plain_out, wide_out, "{what}: starts for the caller");
            }
        }
    }

    #[test]
    fn the_offsets_of_four_blocks_move_as_those_of_one() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut random = Random(0x0FF5_E701);
        for blocks in [0, 1, 3, 4, 5, 8, 31] {
            let core: Vec<_> = (0..blocks)
                .map(|_| BitSlicedCore {
                    cnt: core::array::from_fn(|_| random.next()),
                    last_tr_off: core::array::from_fn(|_| random.next() | random.next()),
                    has_dir: random.next(),
                    last_dir: random.next(),
                    ..BitSlicedCore::default()
                })
                .collect();
            for shift in (0..=65).chain([u32::MAX]) {
                let mut wide = core.clone();
                move_offsets(avx2, &mut wide, shift);
                let mut plain = core.clone();
                for block in &mut plain {
                    saturating_sub_const_u6(&mut block.last_tr_off, shift);
                }
                assert_eq!(
                    format!("{wide:?}"),
                    format!("{plain:?}"),
                    "{blocks}, {shift}"
                );
            }
        }
    }

    #[test]
    fn four_blocks_at_once_leave_what_single_blocks_leave() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut seed = 0x5EED_0001_u64;
        // Every number of blocks up to two groups, with and without a last group that is not full,
        // and the most that one pass takes.
        for blocks in (1..=9).chain([15, 16, 17, 59, 60, 61, 63, 64]) {
            for (window, max_ring) in [(1, 7), (2, 11), (5, 7), (25, 11), (25, 7), (60, 11)] {
                seed += 1;
                let case = Case {
                    band_blocks: blocks,
                    tile_blocks: blocks,
                    blk0: 0,
                    blocks,
                    window,
                    max_ring,
                    frames: 3 * window + 70,
                    seed,
                    tiles_per_row: 0,
                };
                compare::<false>(avx2, case);
                compare::<true>(avx2, case);
            }
        }
    }

    #[test]
    fn a_pass_inside_a_later_tile_leaves_the_other_blocks_alone() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        for (seed, (blk0, blocks)) in [(130, 22), (120, 60), (61, 59), (179, 1), (60, 8)]
            .into_iter()
            .enumerate()
        {
            for (window, max_ring) in [(24, 7), (50, 11)] {
                let case = Case {
                    band_blocks: 180,
                    tile_blocks: 60,
                    blk0,
                    blocks,
                    window,
                    max_ring,
                    frames: 200,
                    seed: 0xB10C_0000 + seed as u64,
                    tiles_per_row: 0,
                };
                compare::<false>(avx2, case);
                compare::<true>(avx2, case);
            }
        }
    }

    #[test]
    fn a_histogram_of_tiles_gets_what_single_blocks_give_it() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        // Tiles of one row, of two rows, whose blocks share the words of the histogram in pairs,
        // and of three rows, and a pass over a part of a later tile.
        let cases = [
            (30, 30, 0, 30),
            (60, 30, 0, 60),
            (60, 30, 60, 60),
            (9, 3, 0, 9),
            (64, 32, 64, 64),
            (60, 30, 75, 22),
        ];
        for (seed, (tile_blocks, per_row, blk0, blocks)) in cases.into_iter().enumerate() {
            for window in [1, 3, 24, 40] {
                let case = Case {
                    band_blocks: 3 * tile_blocks,
                    tile_blocks,
                    blk0,
                    blocks,
                    window,
                    max_ring: 7,
                    frames: 2 * window + 90,
                    seed: 0x711E_0000 + 16 * seed as u64 + u64::from(window),
                    tiles_per_row: per_row,
                };
                compare::<false>(avx2, case);
            }
        }
    }

    #[test]
    fn counts_reach_every_plane_and_come_back() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        // Every frame turns every pixel against its last direction, so each count climbs to the
        // length of the window, past 31, and the pass after the last transition takes one run off
        // every pixel.
        for max_ring in [7, 11] {
            let blocks = 8;
            let mut plain = BitSlicedBand::new_tiled(blocks * 64, blocks);
            let mut wide = plain.clone();
            let window = 60;
            let mut cur_wf = 1;
            for now in 1..=200_u32 {
                let new_wf = (now + 1).saturating_sub(window).max(1);
                plain.begin_batch_frames(now, now, new_wf);
                wide.begin_batch_frames(now, now, new_wf);
                let em = plain.ensure_tile_epoch(0, now, new_wf);
                wide.ensure_tile_epoch(0, now, new_wf);
                let old_slot = (cur_wf as usize) % BS_RING_W;
                let has_old_slot = new_wf == cur_wf + 1 && plain.slot_frame[old_slot] == cur_wf;
                let leaving = if has_old_slot {
                    plain.tile_local_bitmap_u64(0, old_slot, 0, blocks)
                } else {
                    0
                };
                let quiet = now > 130;
                let fall: Vec<u64> = (0..blocks)
                    .map(|i| if quiet { 0 } else { !plain.core[i].last_dir })
                    .collect();
                let rise: Vec<u64> = fall
                    .iter()
                    .map(|&falling| if quiet { 0 } else { !falling })
                    .collect();
                let pass = TilePass {
                    blk0: 0,
                    local0: 0,
                    blocks,
                    old_ring_base: old_slot * blocks,
                    tr_blocks: if quiet { 0 } else { 0xFF },
                    exp_blocks: leaving,
                    rise: &rise,
                    fall: &fall,
                    now,
                    em: &em,
                    max_ring,
                };
                let (mut plain_acc, mut wide_acc) = (BsDeltaAcc::ZERO, BsDeltaAcc::ZERO);
                let mut newest = [0_u16; 2];
                plain_pass::<false>(
                    &mut plain,
                    &pass,
                    &mut plain_acc,
                    &mut newest[0],
                    &mut [],
                    &mut [],
                );
                record_tile_pass::<false>(
                    avx2,
                    &mut wide,
                    &pass,
                    &mut wide_acc,
                    &mut newest[1],
                    &mut [],
                    &mut [],
                );
                let what = format!("ring {max_ring}, frame {now}");
                assert_same(&plain, &wide, &what);
                assert_eq!(
                    plain_acc.flush(),
                    wide_acc.flush(),
                    "{what}: changes of the levels"
                );
                assert_eq!(newest[0], newest[1], "{what}: levels with a new run");
                if now <= 130 {
                    assert_eq!(
                        super::super::counting_bs::extract_u6(&wide.core[3].cnt, 17),
                        now.min(window),
                        "{what}: runs of a pixel"
                    );
                }
                cur_wf = new_wf;
            }
            assert!(
                wide.core.iter().all(|block| block.cnt == [0; 6]),
                "every run has left the window"
            );
        }
    }

    #[test]
    fn a_row_shared_by_the_frame_that_leaves_and_this_frame_is_read_first() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        // No counting window is long enough for this, so the counters come from ordinary frames and
        // the last pass is told that its own row holds the runs that leave.
        for seed in 0..20_u64 {
            let blocks = 11;
            let case = Case {
                band_blocks: blocks,
                tile_blocks: blocks,
                blk0: 0,
                blocks,
                window: 12,
                max_ring: 11,
                frames: 40,
                seed: 0x5A3E_0000 + seed,
                tiles_per_row: 0,
            };
            let mut random = Random(case.seed);
            let mut plain = BitSlicedBand::new_tiled(blocks * 64, blocks);
            let mut wide;
            let mut cur_wf = 1;
            for now in 1..=case.frames {
                let new_wf = (now + 1).saturating_sub(case.window).max(1);
                plain.begin_batch_frames(now, now, new_wf);
                let em = plain.ensure_tile_epoch(0, now, new_wf);
                let old_slot = (cur_wf as usize) % BS_RING_W;
                let now_slot = (now as usize) % BS_RING_W;
                let last = now == case.frames;
                let has_old_slot = new_wf == cur_wf + 1 && plain.slot_frame[old_slot] == cur_wf;
                let leaving = if has_old_slot {
                    plain.tile_local_bitmap_u64(0, old_slot, 0, blocks)
                } else {
                    0
                };
                if last {
                    // Move the runs that leave into this frame's row.
                    for i in 0..blocks {
                        plain.start_ring[now_slot * blocks + i] =
                            plain.start_ring[old_slot * blocks + i];
                    }
                }
                wide = plain.clone();
                let (rise, fall) = transitions(&mut random, &plain, case);
                let mut changed = 0_u64;
                for i in 0..blocks {
                    changed |= u64::from((rise[i] | fall[i]) != 0) << i;
                }
                let pass = TilePass {
                    blk0: 0,
                    local0: 0,
                    blocks,
                    old_ring_base: if last { now_slot } else { old_slot } * blocks,
                    tr_blocks: changed,
                    exp_blocks: leaving,
                    rise: &rise,
                    fall: &fall,
                    now,
                    em: &em,
                    max_ring: case.max_ring,
                };
                let (mut plain_acc, mut wide_acc) = (BsDeltaAcc::ZERO, BsDeltaAcc::ZERO);
                let mut newest = [0_u16; 2];
                let mut plain_out = [vec![UNTOUCHED; blocks], vec![UNTOUCHED; blocks]];
                let mut wide_out = plain_out.clone();
                let [ns, pn] = &mut plain_out;
                plain_pass::<true>(&mut plain, &pass, &mut plain_acc, &mut newest[0], ns, pn);
                let [ns, pn] = &mut wide_out;
                record_tile_pass::<true>(
                    avx2,
                    &mut wide,
                    &pass,
                    &mut wide_acc,
                    &mut newest[1],
                    ns,
                    pn,
                );
                let what = format!("seed {seed}, frame {now}");
                assert_same(&plain, &wide, &what);
                assert_eq!(
                    plain_acc.flush(),
                    wide_acc.flush(),
                    "{what}: changes of the levels"
                );
                assert_eq!(newest[0], newest[1], "{what}: levels with a new run");
                assert_eq!(plain_out, wide_out, "{what}: starts for the caller");
                cur_wf = new_wf;
            }
        }
    }
}
