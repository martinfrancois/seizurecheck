//! [`count_band`](super::count_band) for eight pixels of a tile at once with AVX2.
//!
//! What every pixel needs is done for the whole block: which pixels kept their stripe, where the
//! others carry their track from, the level of the stripe and its step. What only a few pixels do, such as
//! an edge that moves or a stripe that pulses, is counted one pixel at a time.

use core::arch::x86_64::{
    __m256i, _mm_packs_epi16, _mm256_add_epi32, _mm256_adds_epi16, _mm256_and_si256,
    _mm256_andnot_si256, _mm256_blendv_epi8, _mm256_castps_si256, _mm256_castsi256_ps,
    _mm256_castsi256_si128, _mm256_cmpeq_epi32, _mm256_cmpgt_epi32, _mm256_cvtepi8_epi16,
    _mm256_extracti128_si256, _mm256_max_epu32, _mm256_min_epu32, _mm256_movemask_ps,
    _mm256_or_si256, _mm256_packs_epi32, _mm256_permute2x128_si256, _mm256_permute4x64_epi64,
    _mm256_set1_epi32, _mm256_setr_epi32, _mm256_setzero_si256, _mm256_shuffle_ps,
    _mm256_slli_epi32, _mm256_srli_epi32, _mm256_srli_si256, _mm256_sub_epi32,
    _mm256_unpackhi_epi32, _mm256_unpacklo_epi16, _mm256_unpacklo_epi32, _mm256_xor_si256,
};

use super::{
    BACK, BOTH_ENDS, Counters, DEEP, DEEP_PIXEL, ENDLESS, FLIP, FORWARD, MOVED_BACK, MOVED_FORWARD,
    PULSE_SHIFT, PULSED, Pending, Planes, RESIZED, RETURNED, Seen, Track, UNKNOWN_STEP,
    carried_from, edge_move, pulse_weight, step, turned_across,
};
use crate::bands::BAND_ROWS;
use crate::pattern::band::{CHAIN_PERIOD_UNITS, PERIOD_UNITS};
use crate::pattern::frame_map::{BandTiles, MapPixel, TileRole};
use crate::pattern::level::{Levels, NO_LEVEL};
use crate::pattern::scan::{DIRECTIONS, OUT_OF_REACH, steps};
use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
use crate::rule_set::CriticalDifference;

/// The pixels of a block.
const BLOCK: usize = 8;

/// What the blocks of a band have in common.
pub(super) struct Frame<'a> {
    planes: Planes<'a>,
    before: &'a [MapPixel],
    /// The tracks of the frame before.
    carried: &'a [Track],
    height: usize,
    number: u32,
    oldest: u32,
    peer_watch: Option<(u32, CriticalDifference)>,
    /// From this darker level on, a step is compared one pixel at a time.
    bright_from: u32,
    /// Below it, this change of the level is a step.
    least_change: u32,
}

impl<'a> Frame<'a> {
    pub(super) fn new(
        planes: Planes<'a>,
        before: &'a [MapPixel],
        carried: &'a [Track],
        number: u32,
        oldest: u32,
        peer_watch: Option<(u32, CriticalDifference)>,
    ) -> Self {
        let units = |cd_m2: u32| cd_m2.saturating_mul(LUMINANCE_UNITS_PER_CD_M2);
        let critical = planes.critical;
        let own = critical.darker_state_below_cd_m2.map_or(u32::MAX, units);
        Self {
            planes,
            before,
            carried,
            height: planes.now.len() / planes.width,
            number,
            oldest: oldest.max(1),
            peer_watch,
            bright_from: peer_watch.map_or(own, |(cutoff, _)| own.min(cutoff)),
            least_change: units(critical.least_change_cd_m2),
        }
    }

    /// The pixel `steps` along `direction` from the one at `column` and `row`, if the frame has it.
    fn beside(
        &self,
        direction: usize,
        (column, row): (usize, usize),
        steps: isize,
    ) -> Option<usize> {
        let (width, height) = (self.planes.width, self.height);
        let along = DIRECTIONS[direction].along();
        step(column, row, along, steps, width, height).map(|(column, row)| row * width + column)
    }

    /// The row of `plane` that is `down` rows from `row`, if the frame has it.
    fn row<T>(&self, plane: &'a [T], row: usize, down: isize) -> Option<&'a [T]> {
        let row = row
            .checked_add_signed(down)
            .filter(|&row| row < self.height)?;
        let width = self.planes.width;
        Some(&plane[row * width..][..width])
    }
}

/// One row of the frame, and the tiles it crosses.
#[derive(Clone, Copy)]
pub(super) struct Row<'a> {
    pub(super) at: usize,
    /// The first of its tiles.
    pub(super) tiles: usize,
    pub(super) side: usize,
    /// A dropped tile has no pattern pixel. Without roles, any tile may have one.
    pub(super) roles: Option<&'a [TileRole]>,
    /// The roles at the frame before, whose dropped tiles have no pattern pixel in its map.
    pub(super) roles_before: Option<&'a [TileRole]>,
    /// The roles at the frame whose tracks are overwritten.
    pub(super) roles_spare: Option<&'a [TileRole]>,
    pub(super) pending_dirty: bool,
    pub(super) tracks_dirty: bool,
}

/// Where the pixels of a band are counted.
pub(super) struct Tallies<'a> {
    /// `None` when the frame counts nothing toward the window.
    pub(super) counters: Option<&'a mut BandTiles<Counters>>,
    pub(super) present: &'a mut BandTiles<u32>,
    pub(super) seen: &'a mut BandTiles<Seen>,
}

/// What a band keeps of the stripes, so that the pixels of a stripe along one line look at its samples once.
#[derive(Default)]
pub(super) struct Lines {
    levels: Stripes,
    /// The luminance of both ends of a stripe, or `u32::MAX` where the ends differ.
    ends: Stripes,
}

impl Lines {
    /// Forgets every stripe, for a band of a frame of `width` pixels a row.
    pub(super) fn reset(&mut self, width: usize) {
        self.levels.reset(width);
        self.ends.reset(width);
    }
}

/// A value of the last stripe that each line showed in the band.
#[derive(Default)]
struct Stripes {
    /// The last stripe along the row, which has to be forgotten at the next one.
    of_row: Option<OfRow>,
    /// The last stripe along each line of the other directions. Neighbouring pixels of a row lie on
    /// neighbouring lines, so that a block finds its stripes side by side.
    of_lines: [OfLines; DIRECTIONS.len() - 1],
}

/// A stripe along a row by the columns of its ends, and its value.
#[derive(Clone, Copy)]
struct OfRow {
    first: i32,
    last: i32,
    value: u32,
}

/// A row that no stripe starts at, also none that starts above the frame.
const NO_STRIPE: u32 = i32::MIN.cast_unsigned();

/// For each line, a stripe by the rows of its ends, and its value.
#[derive(Default)]
struct OfLines {
    first: Vec<u32>,
    last: Vec<u32>,
    value: Vec<u32>,
}

impl Stripes {
    fn reset(&mut self, width: usize) {
        self.of_row = None;
        // A diagonal runs through the band from a column beside the frame, and a block reads past its last
        // pixel.
        let lines = width + 2 * BAND_ROWS + BLOCK;
        for OfLines { first, last, value } in &mut self.of_lines {
            last.resize(lines, 0);
            value.resize(lines, 0);
            first.clear();
            first.resize(lines, NO_STRIPE);
        }
    }

    /// The value of the stripe of each pixel in `wanted`, whose ends are in reach. `of(lane)` gives it from
    /// the samples of the stripe, and must depend on nothing but the ends.
    #[inline]
    #[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
    fn values(
        &mut self,
        (column, row): (usize, usize),
        in_band: usize,
        now: Maps,
        wanted: __m256i,
        mut of: impl FnMut(usize) -> u32,
    ) -> __m256i {
        let direction_of = _mm256_and_si256(now.low, _mm256_set1_epi32(0x300));
        let along_row = _mm256_cmpeq_epi32(direction_of, _mm256_setzero_si256());
        let mut values = _mm256_setzero_si256();

        let of_row = _mm256_and_si256(wanted, along_row);
        let mut rest = signs(of_row);
        if rest != 0 {
            let columns = _mm256_add_epi32(
                _mm256_set1_epi32(i32::try_from(column).expect("a column")),
                _mm256_setr_epi32(0, 1, 2, 3, 4, 5, 6, 7),
            );
            let first = _mm256_sub_epi32(columns, now.start);
            let last = _mm256_add_epi32(columns, now.end);
            let firsts: [i32; BLOCK] = bytemuck::cast(first);
            let lasts: [i32; BLOCK] = bytemuck::cast(last);
            let mut read = |rest: u32| {
                let lane = rest.trailing_zeros() as usize;
                OfRow {
                    first: firsts[lane],
                    last: lasts[lane],
                    value: of(lane),
                }
            };
            // The stripe of the block before often goes on.
            let mut stripe = self.of_row.unwrap_or_else(|| read(rest));
            loop {
                let same = _mm256_and_si256(
                    _mm256_cmpeq_epi32(first, _mm256_set1_epi32(stripe.first)),
                    _mm256_cmpeq_epi32(last, _mm256_set1_epi32(stripe.last)),
                );
                let same = _mm256_and_si256(same, of_row);
                let value = _mm256_set1_epi32(stripe.value.cast_signed());
                values = _mm256_or_si256(values, _mm256_and_si256(value, same));
                rest &= !signs(same);
                if rest == 0 {
                    break;
                }
                stripe = read(rest);
            }
            self.of_row = Some(stripe);
        }

        let others = _mm256_andnot_si256(along_row, wanted);
        if signs(others) == 0 {
            return values;
        }
        let rows = _mm256_set1_epi32(i32::try_from(row).expect("a row"));
        let first = _mm256_sub_epi32(rows, now.start);
        let last = _mm256_add_epi32(rows, now.end);
        for ((index, direction), lines) in (1_i32..).zip(&DIRECTIONS[1..]).zip(&mut self.of_lines) {
            let along = _mm256_cmpeq_epi32(direction_of, _mm256_set1_epi32(index << 8));
            let here = _mm256_and_si256(others, along);
            if signs(here) == 0 {
                continue;
            }
            let at = match direction.along().0 {
                0 => column + BAND_ROWS,
                1 => column + BAND_ROWS - in_band,
                _ => column + BAND_ROWS + in_band,
            };
            let block = |values: &[u32]| -> __m256i {
                bytemuck::cast(
                    *values[at..]
                        .first_chunk::<BLOCK>()
                        .expect("a block of lines"),
                )
            };
            let (first_then, last_then) = (block(&lines.first), block(&lines.last));
            let mut known = block(&lines.value);
            let same = _mm256_and_si256(
                _mm256_cmpeq_epi32(first_then, first),
                _mm256_cmpeq_epi32(last_then, last),
            );
            let fresh = _mm256_andnot_si256(same, here);
            let fresh_lanes = signs(fresh);
            if fresh_lanes != 0 {
                let mut read: [u32; BLOCK] = bytemuck::cast(known);
                for_each_lane(fresh_lanes, |lane| read[lane] = of(lane));
                known = bytemuck::cast(read);
                store(&mut lines.value[at..], &read);
                let first = _mm256_blendv_epi8(first_then, first, fresh);
                let last = _mm256_blendv_epi8(last_then, last, fresh);
                store(&mut lines.first[at..], &bytemuck::cast(first));
                store(&mut lines.last[at..], &bytemuck::cast(last));
            }
            values = _mm256_or_si256(values, _mm256_and_si256(known, here));
        }
        values
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Found {
    pub(super) any_unsettled: bool,
    pub(super) has_unknown: bool,
    pub(super) peer_diverge: bool,
}

/// The pixels of a block as 32-bit numbers, a vector for each field or group of fields.
#[derive(Clone, Copy)]
struct Maps {
    /// The pairs, the flags and the distance to the start, as [`MapPixel::bits`] has them.
    low: __m256i,
    start: __m256i,
    end: __m256i,
    period: __m256i,
}

/// The lower and the upper halves of eight 64-bit numbers, in their order.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn halves(words: [[u64; BLOCK / 2]; 2]) -> [__m256i; 2] {
    let [first, second] = words.map(|words| _mm256_castsi256_ps(bytemuck::cast(words)));
    [
        _mm256_shuffle_ps::<0b10_00_10_00>(first, second),
        _mm256_shuffle_ps::<0b11_01_11_01>(first, second),
    ]
    .map(|half| _mm256_permute4x64_epi64::<0b11_01_10_00>(_mm256_castps_si256(half)))
}

fn quarters<T: Copy>(values: &[T; BLOCK], bits: impl Fn(T) -> u64) -> [[u64; BLOCK / 2]; 2] {
    [0, BLOCK / 2].map(|from| core::array::from_fn(|index| bits(values[from + index])))
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn maps(pixels: &[MapPixel; BLOCK]) -> Maps {
    let [low, high] = halves(quarters(pixels, MapPixel::bits));
    let period_high = _mm256_and_si256(_mm256_slli_epi32::<4>(low), _mm256_set1_epi32(0xf_0000));
    Maps {
        low,
        start: _mm256_srli_epi32::<16>(low),
        end: _mm256_and_si256(high, _mm256_set1_epi32(0xffff)),
        period: _mm256_or_si256(_mm256_srli_epi32::<16>(high), period_high),
    }
}

/// The bit of each lane whose sign is set.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn signs(lanes: __m256i) -> u32 {
    _mm256_movemask_ps(_mm256_castsi256_ps(lanes)).cast_unsigned()
}

/// Calls `of` with each lane whose bit is set.
fn for_each_lane(mut lanes: u32, mut of: impl FnMut(usize)) {
    while lanes != 0 {
        of(lanes.trailing_zeros() as usize);
        lanes &= lanes - 1;
    }
}

/// The eight values of `row` from column `from` on, `nothing` for those outside the row.
#[inline]
fn window<'a, T: Copy>(
    row: &'a [T],
    from: isize,
    nothing: T,
    buffer: &'a mut [T; BLOCK],
) -> &'a [T; BLOCK] {
    let inside = usize::try_from(from)
        .ok()
        .and_then(|from| row.get(from..)?.first_chunk::<BLOCK>());
    if let Some(inside) = inside {
        return inside;
    }
    for (column, value) in (from..).zip(buffer.iter_mut()) {
        *value = usize::try_from(column)
            .ok()
            .and_then(|column| row.get(column).copied())
            .unwrap_or(nothing);
    }
    buffer
}

/// Writes the first values of a block to `to`, which is no longer than one.
#[inline]
fn store<T: Copy>(to: &mut [T], values: &[T; BLOCK]) {
    if let Some(whole) = to.first_chunk_mut::<BLOCK>() {
        *whole = *values;
    } else {
        for (to, value) in to.iter_mut().zip(values) {
            *to = *value;
        }
    }
}

/// The level and the last step of the tracks that the pixels of a block carry, and for which pixels.
#[derive(Clone, Copy)]
struct Tracks {
    level: __m256i,
    step: __m256i,
    from: __m256i,
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn tracks(row: &[Track], from: isize) -> [__m256i; 2] {
    let mut buffer = [Track::default(); BLOCK];
    let window = window(row, from, Track::default(), &mut buffer);
    halves(quarters(window, |track| {
        u64::from(track.level) | u64::from(track.step_and_way) << 32
    }))
}

/// Adds the tracks of the pixels in `need`, which did not keep their stripe, as
/// [`carried_from`](super::carried_from) finds them.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn carry_shifted(
    frame: &Frame<'_>,
    (column, row): (usize, usize),
    now: Maps,
    need: __m256i,
    carried: &mut Tracks,
    (in_band, ends): (usize, &mut Stripes),
) {
    let need = in_reach(now, need);
    let direction_of = _mm256_and_si256(now.low, _mm256_set1_epi32(0x300));
    let mut far = _mm256_setzero_si256();
    for (index, direction) in (0_i32..).zip(DIRECTIONS) {
        let along = _mm256_cmpeq_epi32(direction_of, _mm256_set1_epi32(index << 8));
        // The period in 1/16 pixel is longer than twice the shift both ways.
        let shift = u64::from(PULSE_SHIFT.unsigned_abs());
        let longest = 2 * shift * direction.step() * u64::from(CHAIN_PERIOD_UNITS) / PERIOD_UNITS;
        let longest = i32::try_from(longest).expect("a period of a few samples");
        let long = _mm256_cmpgt_epi32(now.period, _mm256_set1_epi32(longest));
        let here = _mm256_and_si256(need, _mm256_and_si256(along, long));
        if signs(here) == 0 {
            continue;
        }
        let (across, down) = direction.along();
        let mut found = [_mm256_setzero_si256(); 2];
        let shifts = [-isize::from(PULSE_SHIFT), isize::from(PULSE_SHIFT)];
        let from = |shift: isize| column.cast_signed() + across * shift;
        for (found, shift) in found.iter_mut().zip(shifts) {
            let Some(before) = frame.row(frame.before, row, down * shift) else {
                continue;
            };
            let mut buffer = [MapPixel::default(); BLOCK];
            let then = maps(window(
                before,
                from(shift),
                MapPixel::default(),
                &mut buffer,
            ));
            let zero = _mm256_setzero_si256();
            let present = _mm256_and_si256(then.low, _mm256_set1_epi32(0xff));
            let absent = _mm256_cmpeq_epi32(present, zero);
            let differ = _mm256_and_si256(
                _mm256_xor_si256(then.low, now.low),
                _mm256_set1_epi32(0xffff_0700_u32.cast_signed()),
            );
            let same = _mm256_and_si256(
                _mm256_cmpeq_epi32(differ, zero),
                _mm256_cmpeq_epi32(then.end, now.end),
            );
            *found = _mm256_and_si256(here, _mm256_andnot_si256(absent, same));
        }
        let one = _mm256_xor_si256(found[0], found[1]);
        for (found, shift) in found.into_iter().zip(shifts) {
            let only = _mm256_and_si256(found, one);
            if signs(only) == 0 {
                continue;
            }
            let tracks_row = frame.row(frame.carried, row, down * shift);
            let [level, step] = tracks(tracks_row.unwrap_or_default(), from(shift));
            carried.level = _mm256_blendv_epi8(carried.level, level, only);
            carried.step = _mm256_blendv_epi8(carried.step, step, only);
        }
        carried.from = _mm256_or_si256(carried.from, one);
        let none = _mm256_andnot_si256(_mm256_or_si256(found[0], found[1]), here);
        far = _mm256_or_si256(far, none);
    }
    // A larger shift needs a stripe of more than twice the samples that the short one leaves.
    let narrow = 2 * (i32::from(PULSE_SHIFT) + 1);
    let wide = _mm256_cmpgt_epi32(
        _mm256_add_epi32(now.start, now.end),
        _mm256_set1_epi32(narrow - 1),
    );
    let far = _mm256_and_si256(far, wide);
    if signs(far) == 0 {
        return;
    }
    // It also needs both ends of the stripe to have the luminance of the pixel, which few have.
    let pixel = row * frame.planes.width + column;
    let luminance = frame.planes.luminance;
    let of_ends = ends.values((column, row), in_band, now, far, |lane| {
        let map = frame.planes.now[pixel + lane];
        let of = |steps: isize| {
            let end = frame.beside(map.primary(), (column + lane, row), steps);
            end.map(|end| luminance[end])
        };
        match (of(-steps(map.to_start)), of(steps(map.to_end))) {
            (Some(start), Some(end)) if start == end => start,
            _ => u32::MAX,
        }
    });
    let mut buffer = [0; BLOCK];
    let luminance_row = &luminance[row * frame.planes.width..][..frame.planes.width];
    let here = bytemuck::cast(*window(luminance_row, column.cast_signed(), 0, &mut buffer));
    let far = signs(_mm256_and_si256(far, _mm256_cmpeq_epi32(of_ends, here)));
    if far == 0 {
        return;
    }
    let mut level: [u32; BLOCK] = bytemuck::cast(carried.level);
    let mut step: [u32; BLOCK] = bytemuck::cast(carried.step);
    let mut from: [u32; BLOCK] = bytemuck::cast(carried.from);
    for_each_lane(far, |lane| {
        let map = frame.planes.now[pixel + lane];
        if let Some(source) = carried_from(frame.planes, map, (column + lane, row)) {
            let track = frame.carried[source];
            (level[lane], step[lane], from[lane]) = (track.level, track.step_and_way, u32::MAX);
        }
    });
    *carried = Tracks {
        level: bytemuck::cast(level),
        step: bytemuck::cast(step),
        from: bytemuck::cast(from),
    };
}

/// Where neither end of a stripe is out of reach.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn in_reach(now: Maps, lanes: __m256i) -> __m256i {
    let out_of_reach = _mm256_set1_epi32(OUT_OF_REACH.into());
    let endless = _mm256_or_si256(
        _mm256_cmpeq_epi32(now.start, out_of_reach),
        _mm256_cmpeq_epi32(now.end, out_of_reach),
    );
    _mm256_andnot_si256(endless, lanes)
}

/// The levels of the stripes of the pixels in `wanted`, as [`Levels::of_in_row`] gives them.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn stripe_levels(
    frame: &Frame<'_>,
    (column, row): (usize, usize),
    now: Maps,
    wanted: __m256i,
    levels: &mut Levels,
    lines: &mut Stripes,
) -> __m256i {
    let none = _mm256_set1_epi32(NO_LEVEL.cast_signed());
    let wanted = in_reach(now, wanted);
    if signs(wanted) == 0 {
        return none;
    }
    let in_band = row - levels.first_row();
    let of_stripes = lines.values((column, row), in_band, now, wanted, |lane| {
        let at = column + lane;
        let here = frame.planes.now[row * frame.planes.width + at];
        levels.of_ends(frame.planes.luminance, here, at, row)
    });
    _mm256_blendv_epi8(none, of_stripes, wanted)
}

/// Takes the tracks to `level` as [`follow`](super::follow) does, and returns the lanes that stepped back.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn follow(frame: &Frame<'_>, tracks: &mut Tracks, level: __m256i, found: &mut Found) -> u32 {
    let none = _mm256_set1_epi32(NO_LEVEL.cast_signed());
    let changed = _mm256_andnot_si256(_mm256_cmpeq_epi32(level, tracks.level), tracks.from);
    if signs(changed) == 0 {
        return 0;
    }
    let either_none = _mm256_or_si256(
        _mm256_cmpeq_epi32(level, none),
        _mm256_cmpeq_epi32(tracks.level, none),
    );
    let begins = _mm256_and_si256(changed, either_none);
    let compared = _mm256_andnot_si256(either_none, changed);
    let darker = _mm256_min_epu32(level, tracks.level);
    let brighter = _mm256_max_epu32(level, tracks.level);
    let at_least = |values: __m256i, least: u32| {
        let least = _mm256_set1_epi32(least.cast_signed());
        _mm256_cmpeq_epi32(_mm256_max_epu32(values, least), values)
    };
    let bright = at_least(darker, frame.bright_from);
    let reached = at_least(_mm256_sub_epi32(brighter, darker), frame.least_change);
    let mut reached = _mm256_and_si256(compared, _mm256_andnot_si256(bright, reached));
    let bright = signs(_mm256_and_si256(compared, bright));
    if bright != 0 {
        let darker: [u32; BLOCK] = bytemuck::cast(darker);
        let brighter: [u32; BLOCK] = bytemuck::cast(brighter);
        let mut steps: [u32; BLOCK] = bytemuck::cast(reached);
        for_each_lane(bright, |lane| {
            let (darker, brighter) = (darker[lane], brighter[lane]);
            let own = frame.planes.critical.is_reached(darker, brighter);
            found.peer_diverge |= frame.peer_watch.is_some_and(|(cutoff, peer)| {
                darker >= cutoff && peer.is_reached(darker, brighter) != own
            });
            steps[lane] = if own { u32::MAX } else { 0 };
        });
        reached = bytemuck::cast(steps);
    }
    let up = _mm256_cmpeq_epi32(brighter, level);
    let way = _mm256_slli_epi32::<31>(up);
    // The step before was the other way, and it lies in the window.
    let turned = _mm256_xor_si256(tracks.step, way);
    let step_before = _mm256_and_si256(tracks.step, _mm256_set1_epi32((!Track::UP).cast_signed()));
    let in_window = at_least(step_before, frame.oldest);
    let back = signs(_mm256_and_si256(
        turned,
        _mm256_and_si256(in_window, reached),
    ));
    let stepped = _mm256_or_si256(_mm256_set1_epi32(frame.number.cast_signed()), way);
    let moved = _mm256_or_si256(begins, reached);
    tracks.level = _mm256_blendv_epi8(tracks.level, level, moved);
    tracks.step = _mm256_blendv_epi8(tracks.step, stepped, reached);
    tracks.step = _mm256_andnot_si256(begins, tracks.step);
    back
}

/// The eight pixels of a block, or those of them that the tile has.
struct Block<'a> {
    column: usize,
    row: usize,
    pending: &'a mut [Pending],
    tracks: &'a mut [Track],
}

/// Counts the pixels of a block. Without `COUNTED`, the frame counts nothing toward the window.
#[expect(
    clippy::too_many_lines,
    reason = "the steps of a pixel share the masks of its block, which a call would have to pass on"
)]
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn block<const COUNTED: bool>(
    frame: &Frame<'_>,
    block: Block<'_>,
    before_dropped: bool,
    (levels, lines): (&mut Levels, &mut Lines),
    (counters, present, seen): (&mut Counters, &mut u32, &mut Seen),
    found: &mut Found,
) {
    let Block {
        column,
        row,
        pending,
        tracks: tracks_out,
    } = block;
    let zero = _mm256_setzero_si256();
    let ones = _mm256_set1_epi32(-1);
    let width = frame.planes.width;
    let pixel = row * width + column;
    let from = column.cast_signed();
    let count = i32::try_from(pending.len()).expect("a block");
    let inside = _mm256_cmpgt_epi32(
        _mm256_set1_epi32(count),
        _mm256_setr_epi32(0, 1, 2, 3, 4, 5, 6, 7),
    );
    let mut buffer = [MapPixel::default(); BLOCK];
    let now_row = &frame.planes.now[row * width..][..width];
    let now = maps(window(now_row, from, MapPixel::default(), &mut buffer));
    let pairs = _mm256_set1_epi32(0xff);
    let absent = _mm256_cmpeq_epi32(_mm256_and_si256(now.low, pairs), zero);
    let shown = _mm256_andnot_si256(absent, inside);
    let shown_lanes = signs(shown);
    if shown_lanes == 0 {
        pending.fill([0; 2]);
        tracks_out.fill(Track::default());
        return;
    }
    *present += shown_lanes.count_ones();

    let before = if before_dropped {
        Maps {
            low: zero,
            start: zero,
            end: zero,
            period: zero,
        }
    } else {
        let mut buffer = [MapPixel::default(); BLOCK];
        let before_row = &frame.before[row * width..][..width];
        maps(window(before_row, from, MapPixel::default(), &mut buffer))
    };
    let was_absent = _mm256_cmpeq_epi32(_mm256_and_si256(before.low, pairs), zero);
    let both = _mm256_andnot_si256(was_absent, shown);
    let differ = _mm256_xor_si256(now.low, before.low);
    let lacks =
        |bits: i32| _mm256_cmpeq_epi32(_mm256_and_si256(differ, _mm256_set1_epi32(bits)), zero);
    let comparable = _mm256_and_si256(both, lacks(0x300));
    let same_light = lacks(0x400);
    let kept = _mm256_and_si256(comparable, same_light);
    let start_moved = _mm256_sub_epi32(before.start, now.start);
    let end_moved = _mm256_sub_epi32(now.end, before.end);
    let within_one = |moved: __m256i| {
        let from_zero = _mm256_sub_epi32(moved, ones);
        let two = _mm256_set1_epi32(2);
        _mm256_cmpeq_epi32(_mm256_min_epu32(from_zero, two), from_zero)
    };
    let in_reach = _mm256_and_si256(within_one(start_moved), within_one(end_moved));
    let held = _mm256_and_si256(kept, in_reach);

    let carried_row = &frame.carried[row * width..][..width];
    let [level, step] = tracks(carried_row, from);
    let mut carried = Tracks {
        level,
        step,
        from: held,
    };
    let need = _mm256_andnot_si256(held, shown);
    if signs(need) != 0 {
        let ends = (row - levels.first_row(), &mut lines.ends);
        carry_shifted(frame, (column, row), now, need, &mut carried, ends);
    }
    let none = _mm256_set1_epi32(NO_LEVEL.cast_signed());
    let level = stripe_levels(
        frame,
        (column, row),
        now,
        carried.from,
        levels,
        &mut lines.levels,
    );
    let step_of = _mm256_and_si256(carried.step, _mm256_set1_epi32((!Track::UP).cast_signed()));
    let unknown = _mm256_and_si256(
        carried.from,
        _mm256_cmpeq_epi32(step_of, _mm256_set1_epi32(UNKNOWN_STEP.cast_signed())),
    );
    let unknown_lanes = signs(unknown);
    found.has_unknown |= unknown_lanes != 0;
    let all_carried = carried.from;
    carried.from = _mm256_andnot_si256(unknown, all_carried);
    let pulsed = unknown_lanes | follow(frame, &mut carried, level, found);
    let level_out = _mm256_blendv_epi8(none, carried.level, all_carried);
    let step_out = _mm256_and_si256(carried.step, all_carried);
    let unsettled = _mm256_and_si256(shown, _mm256_cmpeq_epi32(level_out, none));
    found.any_unsettled |= signs(unsettled) != 0;
    let low = _mm256_unpacklo_epi32(level_out, step_out);
    let high = _mm256_unpackhi_epi32(level_out, step_out);
    let words: [[u32; BLOCK]; 2] = [
        bytemuck::cast(_mm256_permute2x128_si256::<0x20>(low, high)),
        bytemuck::cast(_mm256_permute2x128_si256::<0x31>(low, high)),
    ];
    let words: [[u32; 2]; BLOCK] = bytemuck::cast(words);
    store(
        tracks_out,
        &words.map(|[level, step_and_way]| Track {
            level,
            step_and_way,
        }),
    );

    let kept_lanes = signs(kept);
    let equal = |a: __m256i, b: __m256i| _mm256_cmpeq_epi32(a, b);
    let map_of = |lane: usize| frame.planes.now[pixel + lane];
    let before_of = |lane: usize| frame.before[pixel + lane];
    let place_of = |lane: usize| (column + lane, row);
    let out_of_reach = _mm256_set1_epi32(OUT_OF_REACH.into());
    if kept_lanes != 0 {
        // An edge leaves the pixel, or arrives at it from a pixel that turned across the line.
        let leaves = |then: __m256i, here: __m256i| {
            signs(_mm256_andnot_si256(
                equal(here, zero),
                _mm256_and_si256(kept, equal(then, zero)),
            ))
        };
        let arrives = |then: __m256i, here: __m256i| {
            let was_away = _mm256_or_si256(equal(then, zero), equal(then, out_of_reach));
            signs(_mm256_andnot_si256(
                was_away,
                _mm256_and_si256(kept, equal(here, zero)),
            ))
        };
        let left_behind = |lane: usize, direction: usize, steps: isize| {
            let other = frame.beside(direction, place_of(lane), steps);
            other.is_some_and(|other| {
                turned_across(frame.before[other], frame.planes.now[other], direction)
            })
        };
        for_each_lane(leaves(before.start, now.start), |lane| {
            let map = map_of(lane);
            seen.moves[edge_move(map.primary(), map.light(), false)] += 1;
        });
        for_each_lane(arrives(before.start, now.start), |lane| {
            let map = map_of(lane);
            if left_behind(lane, map.primary(), -steps(before_of(lane).to_start) - 1) {
                seen.moves[edge_move(map.primary(), map.light(), true)] += 1;
            }
        });
        for_each_lane(leaves(before.end, now.end), |lane| {
            let map = map_of(lane);
            seen.moves[edge_move(map.primary(), !map.light(), true)] += 1;
        });
        for_each_lane(arrives(before.end, now.end), |lane| {
            let map = map_of(lane);
            if left_behind(lane, map.primary(), steps(before_of(lane).to_end) + 1) {
                seen.moves[edge_move(map.primary(), !map.light(), false)] += 1;
            }
        });
    }

    let outside = |lane: usize, direction: usize, steps: isize| {
        let other = frame.beside(direction, place_of(lane), steps);
        other.is_none_or(|other| frame.planes.now[other].pairs == 0)
    };
    let mut pending_then = [[0; 2]; BLOCK];
    for (then, pending) in pending_then.iter_mut().zip(pending.iter()) {
        *then = *pending;
    }
    // The moves of the start and of the end in the lower and the upper half of each lane.
    let waits = _mm256_cvtepi8_epi16(bytemuck::cast(pending_then));
    let moved = _mm256_packs_epi32(start_moved, end_moved);
    let moved = _mm256_unpacklo_epi16(moved, _mm256_srli_si256::<8>(moved));
    let unknown_wait = [i16::from(i8::MIN); 2 * BLOCK];
    let unread = equal(waits, bytemuck::cast(unknown_wait));
    let waits_now = _mm256_and_si256(kept, _mm256_adds_epi16(waits, moved));
    let waits_now = _mm256_andnot_si256(unread, waits_now);
    let low_half = _mm256_set1_epi32(0xffff);
    let start_waits = _mm256_and_si256(waits_now, low_half);
    let no_start = equal(start_waits, zero);
    let no_end = equal(_mm256_srli_epi32::<16>(waits_now), zero);
    let mut finished = _mm256_andnot_si256(_mm256_or_si256(no_start, no_end), ones);
    let both_moved = signs(finished);
    let one_moved = signs(_mm256_xor_si256(no_start, no_end));
    let side =
        |direction: usize, back: bool| direction + if back { MOVED_BACK } else { MOVED_FORWARD };
    if both_moved != 0 && COUNTED {
        let start_sign = _mm256_slli_epi32::<16>(waits_now);
        let opposite = signs(_mm256_xor_si256(start_sign, waits_now));
        let start_back = !signs(start_sign);
        counters[RESIZED] += (both_moved & opposite).count_ones();
        let together = both_moved & !opposite;
        counters[BOTH_ENDS] += together.count_ones();
        for_each_lane(together, |lane| {
            counters[side(map_of(lane).primary(), start_back >> lane & 1 != 0)] += 1;
        });
    }
    if one_moved != 0 {
        let by_end = signs(no_start);
        let negative = (signs(_mm256_slli_epi32::<16>(waits_now)), signs(waits_now));
        let mut done = [0_u32; BLOCK];
        for_each_lane(one_moved, |lane| {
            let map = map_of(lane);
            let at_end = by_end >> lane & 1 != 0;
            let (past, negative) = if at_end {
                (-steps(map.to_start) - 1, negative.1)
            } else {
                (steps(map.to_end) + 1, negative.0)
            };
            if outside(lane, map.primary(), past) {
                done[lane] = u32::MAX;
                if COUNTED {
                    counters[side(map.primary(), negative >> lane & 1 == 0)] += 1;
                }
            }
        });
        finished = _mm256_or_si256(finished, bytemuck::cast(done));
    }
    let unread = _mm256_and_si256(unread, kept);
    let waits_now = _mm256_andnot_si256(finished, waits_now);
    let waits_now = _mm256_blendv_epi8(waits_now, waits, unread);
    let waits_now = _mm_packs_epi16(
        _mm256_castsi256_si128(waits_now),
        _mm256_extracti128_si256::<1>(waits_now),
    );
    store(pending, &bytemuck::cast(waits_now));
    if !COUNTED {
        return;
    }

    for_each_lane(signs(unread), |lane| {
        // With both ends unchanged, only the outside test can finish a pending move. Include every
        // possible move.
        let (map, before) = (map_of(lane), before_of(lane));
        let direction = map.primary();
        if before.to_start != map.to_start
            || before.to_end != map.to_end
            || outside(lane, direction, -steps(map.to_start) - 1)
            || outside(lane, direction, steps(map.to_end) + 1)
        {
            counters[MOVED_FORWARD + direction] += 1;
        }
    });
    let endless = _mm256_and_si256(equal(now.start, out_of_reach), equal(now.end, out_of_reach));
    seen.read[ENDLESS] += signs(_mm256_and_si256(shown, endless)).count_ones();
    for_each_lane(pulsed, |lane| {
        counters[PULSED] += pulse_weight(map_of(lane));
    });
    if let Some((last, gap_from)) = frame.planes.last_and_gap {
        let came = signs(_mm256_and_si256(shown, was_absent));
        for_each_lane(came, |lane| {
            let last = last[pixel + lane];
            counters[RETURNED] += u32::from(last != 0 && last + 1 >= gap_from);
        });
    }
    let flips = _mm256_andnot_si256(same_light, comparable);
    let flip_lanes = signs(flips);
    if flip_lanes == 0 {
        return;
    }
    // As `flip` says.
    let left = _mm256_add_epi32(before.start, before.end);
    let joined = _mm256_add_epi32(now.start, now.end);
    let sided = _mm256_andnot_si256(_mm256_cmpgt_epi32(joined, left), flips);
    let nearer = _mm256_min_epu32(before.start, before.end);
    let in_place = _mm256_and_si256(equal(start_moved, zero), equal(end_moved, zero));
    const { assert!(DEEP_PIXEL.0 == 1 && DEEP_PIXEL.1 == 1 << 2) };
    let shallow = _mm256_cmpgt_epi32(left, _mm256_slli_epi32::<2>(nearer));
    let deep = signs(_mm256_andnot_si256(
        _mm256_andnot_si256(in_place, shallow),
        sided,
    ));
    let one_way = signs(sided) & !deep;
    let back = one_way & signs(_mm256_cmpgt_epi32(before.end, before.start));
    let forward = one_way & signs(_mm256_cmpgt_epi32(before.start, before.end));
    counters[FLIP] += flip_lanes.count_ones();
    counters[DEEP] += deep.count_ones();
    for_each_lane(back, |lane| counters[BACK + map_of(lane).primary()] += 1);
    for_each_lane(forward, |lane| {
        counters[FORWARD + map_of(lane).primary()] += 1;
    });
}

fearless_simd::kernel!(
    /// Counts a row of the frame that crosses a tile with pattern pixels, as [`count_band`](super::count_band)
    /// does a pixel at a time.
    pub(super) fn row(
        avx2: Avx2,
        frame: &Frame<'_>,
        here: Row<'_>,
        pending: &mut [Pending],
        tracks: &mut [Track],
        levels: (&mut Levels, &mut Lines),
        tallies: Tallies<'_>,
    ) -> Found {
        let (levels, lines) = levels;
        let mut found = Found::default();
        let Tallies {
            mut counters,
            present,
            seen,
        } = tallies;
        (lines.levels.of_row, lines.ends.of_row) = (None, None);
        let of_pending = pending.chunks_mut(here.side);
        let of_tracks = tracks.chunks_mut(here.side);
        for (tile, (pending, tracks)) in of_pending.zip(of_tracks).enumerate() {
            let was_dropped = |roles: Option<&[TileRole]>| {
                roles.is_some_and(|roles| roles[tile] == TileRole::Dropped)
            };
            if was_dropped(here.roles) {
                if here.pending_dirty && !was_dropped(here.roles_before) {
                    pending.fill([0; 2]);
                }
                if here.tracks_dirty && !was_dropped(here.roles_spare) {
                    tracks.fill(Track::default());
                }
                continue;
            }
            let own = here.tiles + tile;
            let (present, seen) = (present.of_tile(own), seen.of_tile(own));
            let before_dropped = was_dropped(here.roles_before);
            let blocks = pending.chunks_mut(BLOCK).zip(tracks.chunks_mut(BLOCK));
            let columns = (tile * here.side..).step_by(BLOCK);
            if let Some(counters) = counters.as_deref_mut() {
                let counters = counters.of_tile(own);
                for (column, (pending, tracks)) in columns.zip(blocks) {
                    block::<true>(
                        frame,
                        Block {
                            column,
                            row: here.at,
                            pending,
                            tracks,
                        },
                        before_dropped,
                        (&mut *levels, &mut *lines),
                        (&mut *counters, &mut *present, &mut *seen),
                        &mut found,
                    );
                }
            } else {
                let mut unused = Counters::default();
                for (column, (pending, tracks)) in columns.zip(blocks) {
                    block::<false>(
                        frame,
                        Block {
                            column,
                            row: here.at,
                            pending,
                            tracks,
                        },
                        before_dropped,
                        (&mut *levels, &mut *lines),
                        (&mut unused, &mut *present, &mut *seen),
                        &mut found,
                    );
                }
            }
        }
        found
    }
);

#[cfg(test)]
mod tests {
    use super::super::{
        CountBandFlags, Counters, OfBand, Pending, Planes, Seen, Track, UNKNOWN_PENDING,
        UNKNOWN_STEP, count_band,
    };
    use crate::pattern::frame_map::{MapPixel, TileRole, Tiles};
    use crate::pattern::level::Levels;
    use crate::pattern::motion::TileOf;
    use crate::pattern::scan::OUT_OF_REACH;
    use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
    use crate::rule_set::{Comparison, CriticalDifference, MichelsonContrast};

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

    const CRITICAL: CriticalDifference = CriticalDifference {
        least_change_cd_m2: 20,
        darker_state_below_cd_m2: Some(160),
        bright_state_contrast: None,
    };

    /// The stripes of one frame: wide ones that move and change their light, with pixels that the map has
    /// otherwise, and a few that no map can have.
    struct Scene {
        width: usize,
        height: usize,
        stripe: u32,
        /// How many of 64 pixels are not as the stripes have them.
        noise: u32,
        /// The direction of every stripe, or `None` for a part of the frame with each.
        direction: Option<usize>,
        /// Whether half of the pixels have no end of their stripe in reach.
        endless: bool,
    }

    impl Scene {
        fn frame(
            &self,
            random: &mut Random,
            phase: [u32; 4],
            lights: [u32; 2],
            dropped: impl Fn(usize, usize) -> bool,
        ) -> (Vec<MapPixel>, Vec<u32>) {
            let pixels = (0..self.height).flat_map(|row| (0..self.width).map(move |x| (x, row)));
            pixels
                .map(|(column, row)| {
                    let direction = self.direction.unwrap_or((column / 23 + row / 7) % 4);
                    let (column_32, row_32) = (
                        u32::try_from(column).expect("a column"),
                        u32::try_from(row).expect("a row"),
                    );
                    let along = if direction == 0 { column_32 } else { row_32 } + phase[direction];
                    let (mut start, light) = (along % self.stripe, along / self.stripe % 2);
                    let mut end = self.stripe - 1 - start;
                    let wobble = if self.endless && random.below(2) == 0 {
                        60
                    } else {
                        random.below(64) * u32::from(random.below(64) < self.noise)
                    };
                    let mut light = light;
                    let mut pairs = 6;
                    let mut direction = u8::try_from(direction).expect("a direction");
                    let mut period = 32 * self.stripe;
                    match wobble {
                        0..20 => {}
                        20..28 => start += 1,
                        28..34 => end += 1,
                        34..38 => start = start.saturating_sub(1),
                        38..42 => end = end.saturating_sub(1),
                        42..46 => light ^= 1,
                        46..50 => pairs = 0,
                        50..54 => direction = (direction + 1) % 4,
                        54..56 => (start, end) = (0, 0),
                        56..58 => (start, end) = (random.below(40), random.below(40)),
                        58 => start = OUT_OF_REACH.into(),
                        59 => end = OUT_OF_REACH.into(),
                        60 => (start, end) = (OUT_OF_REACH.into(), OUT_OF_REACH.into()),
                        61 => period = random.of(&[0, 64, 65, 90, 91, 0xffff, 0x1_0000, 0xf_ffff]),
                        _ => end = random.below(3),
                    }
                    let flags = direction | u8::from(light == 1) << 2 | u8::from(wobble == 13) << 3;
                    let to = |distance: u32| u16::try_from(distance).expect("a distance");
                    let map = if pairs == 0 || dropped(column, row) {
                        MapPixel::default()
                    } else {
                        MapPixel::new(pairs, flags, to(start), to(end), period)
                    };
                    let grain = random.below(4) * random.below(5) * u32::from(self.noise > 0);
                    (map, lights[light as usize] + grain * 100_000)
                })
                .unzip()
        }
    }

    /// What a band leaves behind: its flags, the moves, the tracks and the sums of its tiles.
    type Left = (
        CountBandFlags,
        Vec<Pending>,
        Vec<Track>,
        Vec<Counters>,
        Vec<u32>,
        Vec<Seen>,
    );

    /// The form for AVX2 counts what the plain one counts, over frames that follow each other, for tiles
    /// and frames that are no multiple of a block, maps with every kind of change, and histories from
    /// before a bounded pass.
    #[test]
    #[expect(clippy::too_many_lines, reason = "one scene through both forms")]
    fn the_band_for_avx2_counts_what_the_plain_one_counts() {
        if crate::simd::avx2().is_none() {
            return;
        }
        let units = |cd_m2: u32| cd_m2 * LUMINANCE_UNITS_PER_CD_M2;
        let peer = CriticalDifference {
            bright_state_contrast: Some(MichelsonContrast {
                numerator: 1,
                denominator: 17,
                comparison: Comparison::OrMore,
            }),
            ..CRITICAL
        };
        let unbounded = CriticalDifference {
            darker_state_below_cd_m2: None,
            ..CRITICAL
        };
        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        let (mut pulses, mut moves, mut flips) = (0, 0, 0);
        for round in 0..400 {
            let scene = Scene {
                width: random.of(&[5, 16, 40, 97, 130]),
                height: random.of(&[16, 24, 33]),
                stripe: 1 + random.below(12),
                noise: random.of(&[0, 4, 32, 64]),
                direction: random.of(&[None, None, Some(0), Some(1), Some(2), Some(3)]),
                endless: random.below(8) == 0,
            };
            let (width, height) = (scene.width, scene.height);
            let pixels = width * height;
            let tiles = Tiles::new(random.of(&[8, 11, 16, 21]), width, height);
            let tile_of = TileOf::new(tiles, width, height);
            let mut roles_then = vec![TileRole::Pattern; tiles.count()];
            let mut roles_spare: Vec<TileRole> = roles_then.clone();
            let mut phase = [(); 4].map(|()| random.below(50) + 50);
            let (mut before, _) = scene.frame(&mut random, phase, [0; 2], |_, _| false);
            let unknown = random.below(4) == 0;
            let mut pending = vec![if unknown { UNKNOWN_PENDING } else { [0; 2] }; pixels];
            let mut carried = vec![Track::default(); pixels];
            if unknown {
                carried.fill(Track::stepped(units(70), UNKNOWN_STEP, false));
            }
            let (critical, peer_watch) = random.of(&[
                (CRITICAL, None),
                (CRITICAL, Some((units(160), peer))),
                (peer, Some((units(160), CRITICAL))),
                (unbounded, None),
            ]);
            let last: Vec<u32> = (0..pixels).map(|_| random.below(4)).collect();
            for number in 1..8 {
                let drops = random.below(4);
                let roles: Vec<TileRole> = (0..tiles.count())
                    .map(|_| {
                        if random.below(4) < drops {
                            TileRole::Dropped
                        } else {
                            random.of(&[TileRole::Pattern, TileRole::Edge(2)])
                        }
                    })
                    .collect();
                for phase in &mut phase {
                    *phase = phase.saturating_add_signed(random.of(&[0, 0, 1, -1, 2, -2, 3, 5]));
                }
                let lights = [
                    units(random.of(&[0, 10, 30, 100])),
                    units(random.of(&[30, 55, 150, 158, 165, 190, 10_000])),
                ];
                let (now, luminance) = scene.frame(&mut random, phase, lights, |column, row| {
                    roles[tiles.of(column, row)] == TileRole::Dropped
                });
                let planes = Planes {
                    before: Some(&before),
                    now: &now,
                    last_and_gap: (random.below(3) > 0).then_some((&last, random.of(&[1, 3]))),
                    luminance: &luminance,
                    width,
                    critical,
                };
                let uncounted = random.below(4) == 0;
                let hints = random.below(4) > 0;
                // The tracks that the frame overwrites, which a dropped tile then has none of.
                let overwritten: Vec<Track> = (0..pixels)
                    .map(|pixel| {
                        let dropped = roles_spare[tiles.of(pixel % width, pixel / width)];
                        if dropped == TileRole::Dropped {
                            Track::default()
                        } else {
                            Track::stepped(units(33), number, true)
                        }
                    })
                    .collect();
                let oldest = random.of(&[0, 1, number - 1, number]);
                let mut next: Option<Vec<Left>> = None;
                for may_use_avx2 in [false, true] {
                    let mut levels = Levels::new(width, height, 0, critical);
                    let mut lines = super::Lines::default();
                    let bands = (0..height.div_ceil(16))
                        .map(|band| {
                            let rows = 16 * band..(16 * band + 16).min(height);
                            let here = rows.start * width..rows.end * width;
                            let mut pending = pending[here.clone()].to_vec();
                            let mut tracks = overwritten[here].to_vec();
                            let mut of_band = OfBand::default();
                            let flags = count_band(
                                planes,
                                band,
                                rows.start,
                                None,
                                hints.then_some((&roles, Some(&roles_then))),
                                Some(&roles_spare),
                                number > 1,
                                uncounted,
                                (true, true),
                                (&mut pending, &mut tracks, &carried),
                                tiles,
                                &tile_of,
                                (number, oldest),
                                peer_watch,
                                (&mut levels, &mut lines),
                                &mut of_band,
                                may_use_avx2,
                            );
                            let mut counters = vec![Counters::default(); tiles.count()];
                            let mut present = vec![0; tiles.count()];
                            let mut seen = vec![Seen::default(); tiles.count()];
                            if flags.has_data {
                                if !uncounted {
                                    of_band
                                        .0
                                        .add_into(&mut counters, super::super::add_counters);
                                }
                                of_band.1.add_into(&mut present, |sum, new| *sum += new);
                                of_band.2.add_into(&mut seen, Seen::add);
                            }
                            (flags, pending, tracks, counters, present, seen)
                        })
                        .collect();
                    if let Some(plain) = &next {
                        assert_eq!(
                            *plain, bands,
                            "round {round}, frame {number}: {width} by {height} pixels, tiles of {}, stripes \
                             of {}",
                            tiles.side, scene.stripe
                        );
                    }
                    next = Some(bands);
                }
                let bands = next.expect("both forms");
                for (_, _, _, counters, _, _) in &bands {
                    for of_tile in counters {
                        pulses += of_tile[super::PULSED];
                        moves += of_tile[super::BOTH_ENDS];
                        flips += of_tile[super::FLIP];
                    }
                }
                pending = bands.iter().flat_map(|band| band.1.clone()).collect();
                carried = bands.iter().flat_map(|band| band.2.clone()).collect();
                before = now;
                roles_spare = core::mem::replace(&mut roles_then, roles);
            }
        }
        assert!(
            pulses > 1_000 && moves > 1_000 && flips > 1_000,
            "the scenes reach {pulses} pulses, {moves} moves and {flips} flips"
        );
    }
}
