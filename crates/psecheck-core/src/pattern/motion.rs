//! Motion: each tile is stationary, changing or flowing, from the flips of its pixels and the
//! moves of their stripes' ends.
//!
//! `docs/architecture/pattern-model.md`, section "Motion", is the design, and
//! `docs/adr/0100-pattern-motion-classes-from-polarity-flips.md` the decision. The shares and
//! the window are psecheck's own: no source gives a speed or a measure of smoothness.

use std::collections::VecDeque;

use super::frame_map::{BandTiles, MapPixel, Tiles};
use super::scan::DIRECTIONS;
use crate::bands::Bands;
use crate::rule_set::Interval;

/// The flips of a tile are summed over the frames that started less than this before the
/// frame judged.
pub(crate) const WINDOW: Interval = Interval::fraction(1, 2);

/// A tile is moving when at least this share of its pattern pixels flipped within the window.
/// `stripes_turn` counts stripe moves toward the same share.
const MOVED_SHARE: (u32, u32) = (1, 2);

/// A tile is flashing when at least this share of its pattern pixels returned after an absence
/// within the window.
const RETURNED_SHARE: (u32, u32) = (1, 2);

/// A moving tile flows when at least this share of its flips have a side in its main direction.
// Turning patterns and pans across unequal stripes are partly changing at these shares, and
// stay so, see
// `docs/adr/0117-turning-patterns-and-pans-across-unequal-stripes-stay-partly-changing.md`.
const SIDED_SHARE: (u32, u32) = (1, 4);

/// ... and the flips against that direction are at most this share of those with it ...
/// `stripes_turn` also bounds by it how often a tile's stripes may change width against how
/// often both their ends moved the same way.
const AGAINST_SHARE: (u32, u32) = (1, 4);

/// ... and at most this share of all flips were deep.
const DEEP_SHARE: (u32, u32) = (1, 4);

/// A flip is deep when the nearer end of the stripe the pixel left is at least this share of
/// that stripe's width, less one, away.
const DEEP_PIXEL: (u32, u32) = (1, 4);

/// What a tile's pattern did over the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    /// Neither changing nor flowing.
    Stationary,
    /// Changes direction, oscillates, flashes or reverses in contrast.
    Changing,
    /// Flows smoothly in one direction.
    Flowing,
}

/// The counters of one tile at one frame: back and forward flips per direction, back and
/// forward stripe moves per direction, then flips, deep flips, returned pixels, stripe moves of
/// both ends and stripes that changed width.
type Counters = [u32; COUNTERS];

const BACK: usize = 0;
const FORWARD: usize = BACK + DIRECTIONS.len();
const MOVED_BACK: usize = FORWARD + DIRECTIONS.len();
const MOVED_FORWARD: usize = MOVED_BACK + DIRECTIONS.len();
const FLIP: usize = MOVED_FORWARD + DIRECTIONS.len();
const DEEP: usize = FLIP + 1;
const RETURNED: usize = DEEP + 1;
const BOTH_ENDS: usize = RETURNED + 1;
const RESIZED: usize = BOTH_ENDS + 1;
const COUNTERS: usize = RESIZED + 1;

/// Whether a pixel is a pattern pixel in both frames, with the same primary direction, so its
/// flips and stripe moves can be read from the two.
fn comparable(before: MapPixel, now: MapPixel) -> bool {
    before.pairs > 0 && now.pairs > 0 && before.primary() == now.primary()
}

/// How a pixel moved between the frame before and this one.
fn flip(before: MapPixel, now: MapPixel) -> Option<(usize, bool, bool, bool)> {
    if !comparable(before, now) || before.light() == now.light() {
        return None;
    }
    let left = before.stripe_width();
    let joined = now.stripe_width();
    let sided = left >= joined;
    let (numerator, denominator) = DEEP_PIXEL;
    let nearer = u32::from(before.to_start.min(before.to_end));
    // A stripe that kept both its ends reversed in contrast: no drift slower than half a period
    // a frame flips a pixel without moving an end of its stripe. Without this, a tile that
    // holds only the first or last pixels of reversing stripes sees one side and no deep flip,
    // and flows, see `docs/adr/0176-a-flip-that-keeps-its-stripe-s-ends-is-a-reversal.md`.
    let in_place = before.to_start == now.to_start && before.to_end == now.to_end;
    let deep = sided && (in_place || denominator * nearer >= numerator * left);
    let back = sided && !deep && before.to_start < before.to_end;
    let forward = sided && !deep && before.to_end < before.to_start;
    Some((now.primary(), back, forward, deep))
}

/// How far the start and the end of a pixel's stripe moved forward along the line since the
/// pixel's last stripe move, in samples.
type Pending = [i8; 2];

/// What the ends of a pixel's stripe did since the pixel's last stripe move. `back` has the sense
/// of a flip: a stripe that moves forward makes back flips at its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StripeMove {
    /// Both ends moved the same way.
    BothEnds { back: bool },
    /// The one end inside the pattern moved; the other is where the pattern ends.
    OneEnd { back: bool },
    /// The ends moved opposite ways: the stripe got wider or narrower.
    Resized,
}

/// What the stripe of a pixel that kept its polarity did, once both its ends have moved since the
/// pixel's last stripe move, or the one end that lies inside the pattern has.
/// `outside(steps)` says whether the sample `steps` along the line from the pixel lies outside
/// the frame or is no pattern pixel.
///
/// Stripes much wider than a tile leave tiles between their edges that no edge crosses when they
/// move to and fro by a little, and such a tile has no flip to tell an oscillation from a still
/// pattern. Every pixel of the stripe sees its ends move. Noise moves the two ends of a stripe
/// each on its own, so it resizes a stripe as often as it moves it, and a pattern that moves
/// moves both ends the same way, see
/// `docs/adr/0179-a-tile-whose-stripes-move-to-and-fro-is-changing.md`.
fn stripe_move(
    before: MapPixel,
    now: MapPixel,
    pending: &mut Pending,
    outside: impl Fn(isize) -> bool,
) -> Option<StripeMove> {
    let start = i32::from(before.to_start) - i32::from(now.to_start);
    let end = i32::from(now.to_end) - i32::from(before.to_end);
    let add = |sum: i8, step: i32| {
        i8::try_from((i32::from(sum) + step).clamp(i8::MIN.into(), i8::MAX.into()))
            .expect("clamped to i8")
    };
    *pending = [add(pending[0], start), add(pending[1], end)];
    let [start, end] = *pending;
    let done = if start != 0 && end != 0 {
        Some(if start.signum() == end.signum() {
            StripeMove::BothEnds { back: start > 0 }
        } else {
            StripeMove::Resized
        })
    } else if start == 0 && end != 0 && outside(-isize::from(now.to_start) - 1) {
        Some(StripeMove::OneEnd { back: end > 0 })
    } else if end == 0 && start != 0 && outside(isize::from(now.to_end) + 1) {
        Some(StripeMove::OneEnd { back: start > 0 })
    } else {
        None
    };
    if done.is_some() {
        *pending = [0; 2];
    }
    done
}

/// Counts the pixels of the band that starts at row `first_row`, whose stripe moves so far are
/// `pending`, as [`MotionWindow::push`] does for the frame: the counters and the pattern pixels
/// of the tiles the band reaches.
fn count_band(
    before: Option<&[MapPixel]>,
    now: &[MapPixel],
    returned: &[bool],
    width: usize,
    first_row: usize,
    pending: &mut [Pending],
    tiles: Tiles,
) -> (BandTiles<Counters>, BandTiles<u32>) {
    let height = now.len() / width;
    let rows = pending.len() / width;
    let mut counters: BandTiles<Counters> = BandTiles::new(tiles, first_row, rows);
    let mut present = BandTiles::new(tiles, first_row, rows);
    for (pixel, pending) in (first_row * width..).zip(pending.iter_mut()) {
        let map = now[pixel];
        let kept = before
            .map(|before| before[pixel])
            .filter(|&before| comparable(before, map) && before.light() == map.light());
        if kept.is_none() {
            *pending = [0; 2];
        }
        if map.pairs == 0 {
            continue;
        }
        let (column, row) = (pixel % width, pixel / width);
        *present.of(column, row) += 1;
        let tile = counters.of(column, row);
        if returned[pixel] {
            tile[RETURNED] += 1;
        }
        if let Some(before) = kept {
            let direction = map.primary();
            let along = DIRECTIONS[direction].along();
            let outside = |steps: isize| {
                sample(column, row, along, steps, width, height)
                    .is_none_or(|other| now[other].pairs == 0)
            };
            let side = |back: bool| direction + if back { MOVED_BACK } else { MOVED_FORWARD };
            match stripe_move(before, map, pending, outside) {
                Some(StripeMove::BothEnds { back }) => {
                    tile[side(back)] += 1;
                    tile[BOTH_ENDS] += 1;
                }
                Some(StripeMove::OneEnd { back }) => tile[side(back)] += 1,
                Some(StripeMove::Resized) => tile[RESIZED] += 1,
                None => {}
            }
            continue;
        }
        let Some((direction, back, forward, deep)) =
            before.and_then(|before| flip(before[pixel], map))
        else {
            continue;
        };
        tile[FLIP] += 1;
        tile[DEEP] += u32::from(deep);
        tile[BACK + direction] += u32::from(back);
        tile[FORWARD + direction] += u32::from(forward);
    }
    (counters, present)
}

/// Adds the counters of `new` to `sum`.
fn add_counters(sum: &mut Counters, new: &Counters) {
    for (sum, new) in sum.iter_mut().zip(new) {
        *sum += new;
    }
}

/// The counters of the frames of the last 0.5 s and their sums, per tile.
#[derive(Debug)]
pub(crate) struct MotionWindow {
    tiles: Tiles,
    /// The frames in the window, oldest first: frame number and counters per tile.
    frames: VecDeque<(u32, Vec<Counters>)>,
    sums: Vec<Counters>,
    /// The pattern pixels per tile at the newest frame.
    present: Vec<u32>,
    /// Counter arrays of frames that left the window, for reuse.
    spare: Vec<Vec<Counters>>,
    /// Per pixel, how far its stripe's ends moved since its last stripe move.
    pending: Vec<Pending>,
}

impl MotionWindow {
    pub(crate) fn new(tiles: Tiles, pixels: usize) -> Self {
        Self {
            tiles,
            frames: VecDeque::new(),
            sums: vec![[0; COUNTERS]; tiles.count()],
            present: vec![0; tiles.count()],
            spare: Vec::new(),
            pending: vec![[0; 2]; pixels],
        }
    }

    /// Counts the flips of frame `number` against the frame before, `returned` being the pixels
    /// that came back after an absence, and drops the frames older than `oldest` from the window.
    /// The pixels are counted on the threads of `bands`, and the counts of the bands add up in
    /// the order of the bands, so the result is the same on any number of threads.
    #[expect(
        clippy::too_many_arguments,
        reason = "one step of the detector with its inputs; a struct would serve this call alone"
    )]
    pub(crate) fn push(
        &mut self,
        number: u32,
        before: Option<&[MapPixel]>,
        now: &[MapPixel],
        returned: &[bool],
        width: usize,
        oldest: u32,
        bands: &Bands,
    ) {
        while let Some(&(front, _)) = self.frames.front()
            && front < oldest
        {
            let (_, counters) = self.frames.pop_front().expect("a front frame");
            for (sum, old) in self.sums.iter_mut().zip(&counters) {
                for (sum, old) in sum.iter_mut().zip(old) {
                    *sum -= old;
                }
            }
            self.spare.push(counters);
        }
        let mut counters = self.spare.pop().unwrap_or_default();
        counters.clear();
        counters.resize(self.tiles.count(), [0; COUNTERS]);
        self.present.fill(0);
        let tiles = self.tiles;
        let jobs = bands.of_mut(&mut self.pending).enumerate().collect();
        let of_bands = bands.run(jobs, |(band, pending)| {
            let first_row = Bands::first_row(band);
            count_band(before, now, returned, width, first_row, pending, tiles)
        });
        for (of_band_counters, of_band_present) in &of_bands {
            of_band_counters.add_into(&mut counters, add_counters);
            of_band_present.add_into(&mut self.present, |sum, new| *sum += new);
        }
        for (sum, new) in self.sums.iter_mut().zip(&counters) {
            add_counters(sum, new);
        }
        self.frames.push_back((number, counters));
    }

    /// The class of every tile at the newest frame, into `out`.
    pub(crate) fn classes(&self, out: &mut Vec<Class>) {
        out.clear();
        out.extend((0..self.tiles.count()).map(|tile| self.class(tile)));
    }

    /// The class of `tile`: by its own flips, except that a tile is changing when its stripes
    /// turn, and a flowing tile is changing when its flips and those of the tile its stripes
    /// continue into go against each other.
    fn class(&self, tile: usize) -> Class {
        let sums = &self.sums[tile];
        match classify(sums, self.present[tile]) {
            Class::Stationary | Class::Flowing if stripes_turn(sums, self.present[tile]) => {
                Class::Changing
            }
            Class::Flowing if self.turns_against_ahead(tile) => Class::Changing,
            class => class,
        }
    }

    /// Whether the flips of `tile` and of the tile ahead of it together go against the tile's
    /// main direction more than a flowing tile's may. The tile ahead is the next one along the
    /// main direction on the side the stripes continue to: a back flip sat at the start of its
    /// stripe, so the stripe goes on along the line. A tile that holds only the first or last
    /// pixels of stripes that oscillate sees flips on one side, and the tile ahead sees both,
    /// see `docs/adr/0177-an-end-tile-of-a-pattern-is-judged-with-the-tile-its-stripes-continue-into.md`.
    fn turns_against_ahead(&self, tile: usize) -> bool {
        let sums = &self.sums[tile];
        let main = main_direction(sums);
        let (columns, rows) = DIRECTIONS[main].along();
        // The side of the tile's own flips decides which way is with it, also where the tile
        // ahead flips more the other way.
        let (with, against, ahead) = if sums[BACK + main] >= sums[FORWARD + main] {
            (BACK + main, FORWARD + main, (columns, rows))
        } else {
            (FORWARD + main, BACK + main, (-columns, -rows))
        };
        self.tiles.beside(tile, ahead).is_some_and(|ahead| {
            let ahead = &self.sums[ahead];
            !at_most(
                sums[against] + ahead[against],
                AGAINST_SHARE,
                sums[with] + ahead[with],
            )
        })
    }
}

/// The pixel `steps` samples along a line of step `along` from the pixel at `column` and `row`,
/// if it lies inside the frame.
fn sample(
    column: usize,
    row: usize,
    (across, down): (isize, isize),
    steps: isize,
    width: usize,
    height: usize,
) -> Option<usize> {
    let column = column
        .checked_add_signed(across * steps)
        .filter(|&column| column < width)?;
    let row = row
        .checked_add_signed(down * steps)
        .filter(|&row| row < height)?;
    Some(row * width + column)
}

/// Whether the stripes of a tile moved to and fro: its flips and stripe moves together are at
/// least [`MOVED_SHARE`] of its pattern pixels, those with a side go against their main direction
/// by more than [`AGAINST_SHARE`] of those with it, and its stripes changed width at most
/// [`AGAINST_SHARE`] as often as both their ends moved the same way. A tile at the end of a
/// pattern whose cut stripe is narrower than the next one sees a side only for the flips of one
/// way, and its stripe moves show the other. A stripe move alone never makes a tile flow, so a slow drift
/// stays stationary, see
/// `docs/adr/0179-a-tile-whose-stripes-move-to-and-fro-is-changing.md`.
fn stripes_turn(sums: &Counters, present: u32) -> bool {
    if !at_most(sums[RESIZED], AGAINST_SHARE, sums[BOTH_ENDS]) {
        return false;
    }
    let moves: u32 = (0..DIRECTIONS.len())
        .map(|direction| sums[MOVED_BACK + direction] + sums[MOVED_FORWARD + direction])
        .sum();
    if present == 0 || !at_least(sums[FLIP] + moves, MOVED_SHARE, present) {
        return false;
    }
    let sided = |direction: usize| {
        (
            sums[BACK + direction] + sums[MOVED_BACK + direction],
            sums[FORWARD + direction] + sums[MOVED_FORWARD + direction],
        )
    };
    let (back, forward) = sided(first_largest(|direction| {
        let (back, forward) = sided(direction);
        back + forward
    }));
    let (with, against) = (back.max(forward), back.min(forward));
    with > 0 && !at_most(against, AGAINST_SHARE, with)
}

/// Whether `part` is at least `share` of `whole`.
fn at_least(part: u32, (numerator, denominator): (u32, u32), whole: u32) -> bool {
    u64::from(denominator) * u64::from(part) >= u64::from(numerator) * u64::from(whole)
}

/// Whether `part` is at most `share` of `whole`.
fn at_most(part: u32, (numerator, denominator): (u32, u32), whole: u32) -> bool {
    u64::from(denominator) * u64::from(part) <= u64::from(numerator) * u64::from(whole)
}

/// The main direction of a tile's sums: the most flips with a side, the first of the four on a
/// tie.
fn main_direction(sums: &Counters) -> usize {
    first_largest(|index| sums[BACK + index] + sums[FORWARD + index])
}

/// The direction with the largest `count`, the first of the four on a tie.
fn first_largest(count: impl Fn(usize) -> u32) -> usize {
    DIRECTIONS
        .iter()
        .map(|direction| direction.index())
        .rev()
        .max_by_key(|&index| count(index))
        .expect("four directions")
}

/// The class of a tile with `present` pattern pixels and the window's sums.
fn classify(sums: &Counters, present: u32) -> Class {
    if present == 0 {
        return Class::Stationary;
    }
    let moved = sums[FLIP];
    let flashing = at_least(sums[RETURNED], RETURNED_SHARE, present);
    let enough = at_least(moved, MOVED_SHARE, present);
    let main = main_direction(sums);
    let (back, forward) = (sums[BACK + main], sums[FORWARD + main]);
    let (with, against) = (back.max(forward), back.min(forward));
    let flowing = enough
        && !flashing
        && with > 0
        && at_least(with + against, SIDED_SHARE, moved)
        && at_most(against, AGAINST_SHARE, with)
        && at_most(sums[DEEP], DEEP_SHARE, moved);
    if flowing {
        Class::Flowing
    } else if flashing || enough {
        Class::Changing
    } else {
        Class::Stationary
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use super::{
        BACK, BOTH_ENDS, Class, Counters, DEEP, FLIP, FORWARD, MOVED_BACK, MOVED_FORWARD,
        MotionWindow, RESIZED, RETURNED, StripeMove, classify, flip, stripe_move,
    };
    use crate::bands::Bands;
    use crate::pattern::frame_map::{MapPixel, Tiles};

    #[test]
    fn the_window_is_the_same_on_any_number_of_threads() {
        // 40 rows make two whole bands and one of 8 rows. Tiles of 3 pixels cross the edges of
        // the bands, and tiles of 20 pixels are taller than a band.
        let (width, height) = (24, 40);
        let pixels = width * height;
        let frame = |at: usize| -> Vec<MapPixel> {
            (0..pixels)
                .map(|pixel| {
                    if (pixel + at).is_multiple_of(13) {
                        return MapPixel::with_pairs(0);
                    }
                    let light = (pixel / 5 + at / 2).is_multiple_of(3);
                    let to_start = u8::try_from((pixel + at) % 5).expect("below 5");
                    let to_end = u8::try_from((pixel * 3 + 2 * at) % 5).expect("below 5");
                    MapPixel::on_stripe(light, to_start, to_end)
                })
                .collect()
        };
        let frames: Vec<Vec<MapPixel>> = (0..4).map(frame).collect();
        let returned: Vec<bool> = (0..pixels).map(|pixel| pixel.is_multiple_of(11)).collect();
        // Per tile of the newest frame: its pattern pixels and the returned ones among them,
        // worked out from the frames above apart from the code. For tiles of 3, two tiles of rows
        // 15 to 17, across the edge of the first two bands, and one of the last row.
        let newest = [
            (3, vec![(40, 8, 1), (47, 9, 2), (104, 3, 0)]),
            (20, vec![(0, 370, 33), (1, 73, 8), (2, 369, 32), (3, 74, 8)]),
        ];
        for (side, newest) in newest {
            let tiles = Tiles::new(side, width, height);
            let pushed = |threads: usize| {
                let threads = NonZeroUsize::new(threads).expect("at least one thread");
                let bands = Bands::with_threads(width, threads).expect("threads");
                let mut window = MotionWindow::new(tiles, pixels);
                let mut before = None;
                for (number, now) in (1..).zip(&frames) {
                    window.push(number, before, now, &returned, width, 0, &bands);
                    before = Some(now.as_slice());
                }
                window
            };
            let on_one = pushed(1);
            assert!(
                on_one
                    .sums
                    .iter()
                    .any(|sums| sums[FLIP] > 0 && sums[MOVED_BACK] > 0)
            );
            let (_, counted) = on_one.frames.back().expect("the newest frame");
            for (tile, present, returned) in newest {
                assert_eq!(
                    on_one.present[tile], present,
                    "tiles of {side}, tile {tile}"
                );
                assert_eq!(
                    counted[tile][RETURNED], returned,
                    "tiles of {side}, tile {tile}"
                );
            }
            for threads in [2, 3, 16] {
                let on_more = pushed(threads);
                assert_eq!(
                    on_more.sums, on_one.sums,
                    "tiles of {side}, {threads} threads"
                );
                assert_eq!(
                    on_more.present, on_one.present,
                    "tiles of {side}, {threads} threads"
                );
                assert_eq!(
                    on_more.pending, on_one.pending,
                    "tiles of {side}, {threads} threads"
                );
            }
        }
    }

    fn sums(flips: u32, back: u32, forward: u32, deep: u32, returned: u32) -> Counters {
        let mut sums = Counters::default();
        sums[FLIP] = flips;
        sums[BACK + 1] = back;
        sums[FORWARD + 1] = forward;
        sums[DEEP] = deep;
        sums[RETURNED] = returned;
        sums
    }

    #[test]
    fn half_of_the_pixels_must_flip_to_move() {
        assert_eq!(classify(&sums(49, 49, 0, 0, 0), 100), Class::Stationary);
        assert_eq!(classify(&sums(50, 50, 0, 0, 0), 100), Class::Flowing);
    }

    #[test]
    fn a_quarter_of_the_flips_must_have_a_side() {
        assert_eq!(classify(&sums(100, 25, 0, 0, 0), 100), Class::Flowing);
        assert_eq!(classify(&sums(100, 24, 0, 0, 0), 100), Class::Changing);
    }

    #[test]
    fn flips_against_the_direction_are_at_most_a_quarter_of_those_with_it() {
        assert_eq!(classify(&sums(100, 40, 10, 0, 0), 100), Class::Flowing);
        assert_eq!(classify(&sums(100, 40, 11, 0, 0), 100), Class::Changing);
    }

    #[test]
    fn at_most_a_quarter_of_the_flips_are_deep() {
        assert_eq!(classify(&sums(100, 50, 0, 25, 0), 100), Class::Flowing);
        assert_eq!(classify(&sums(100, 50, 0, 26, 0), 100), Class::Changing);
    }

    #[test]
    fn a_flip_that_keeps_both_ends_of_its_stripe_is_deep() {
        // The first two pixels of a stripe 10 wide. Reversed in contrast, the stripe keeps its
        // ends; drifted by one pixel, the pixel sits at the other end of the stripe it joined.
        let (light, dark) = (true, false);
        for to_start in [0, 1] {
            let before = MapPixel::on_stripe(light, to_start, 9 - to_start);
            let reversed = MapPixel::on_stripe(dark, to_start, 9 - to_start);
            let drifted = MapPixel::on_stripe(dark, 9 - to_start, to_start);
            assert_eq!(flip(before, reversed), Some((0, false, false, true)));
            assert_eq!(flip(before, drifted), Some((0, true, false, false)));
        }
    }

    /// A window over two tiles, one above the other, with the given sums and 100 pattern
    /// pixels in each. [`sums`] counts the flips along columns, from the top down.
    fn two_tiles(top: Counters, bottom: Counters) -> MotionWindow {
        let mut window = MotionWindow::new(Tiles::new(16, 16, 32), 16 * 32);
        window.sums = vec![top, bottom];
        window.present = vec![100, 100];
        window
    }

    #[test]
    fn a_flowing_tile_is_changing_when_the_tile_its_stripes_continue_into_turns_back() {
        // The top tile's flips are all back: its pixels sat at the start of their stripes,
        // which continue into the bottom tile. There, half the flips go each way.
        let end = sums(60, 60, 0, 0, 0);
        let window = two_tiles(end, sums(100, 40, 40, 20, 0));
        assert_eq!(classify(&end, 100), Class::Flowing);
        assert_eq!(window.class(0), Class::Changing);
        // Together 75 with and 18 against still flow; 19 against do not.
        assert_eq!(
            two_tiles(end, sums(40, 15, 18, 0, 0)).class(0),
            Class::Flowing
        );
        assert_eq!(
            two_tiles(end, sums(40, 15, 19, 0, 0)).class(0),
            Class::Changing
        );
    }

    #[test]
    fn a_flowing_tile_is_judged_only_with_the_tile_ahead_of_it() {
        // Forward flips sat at the end of their stripes, which continue upwards, outside the
        // frame here. The bottom tile turns back, and the top one keeps flowing.
        let end = sums(60, 0, 60, 0, 0);
        assert_eq!(
            two_tiles(end, sums(100, 40, 40, 20, 0)).class(0),
            Class::Flowing
        );
        // A drift: the tile ahead flips the same way, deep flips or not.
        assert_eq!(
            two_tiles(sums(60, 60, 0, 0, 0), sums(100, 50, 0, 50, 0)).class(0),
            Class::Flowing
        );
        // A tile ahead that flows the other way turns the tile back too.
        assert_eq!(
            two_tiles(sums(60, 60, 0, 0, 0), sums(300, 0, 300, 0, 0)).class(0),
            Class::Changing
        );
    }

    #[test]
    fn a_stripe_moves_once_both_its_ends_have_moved_the_same_way() {
        // A pixel 4 samples from the start of a light stripe 10 wide, inside a pattern.
        let inside = |_| false;
        let mut pending = [0; 2];
        let at = |to_start| MapPixel::on_stripe(true, to_start, 9 - to_start);
        // The start moves forward by one: the pixel waits for the end.
        let narrower = MapPixel::on_stripe(true, 3, 5);
        assert_eq!(stripe_move(at(4), narrower, &mut pending, inside), None);
        assert_eq!(pending, [1, 0]);
        // Then the end follows: the stripe moved forward, which makes back flips.
        assert_eq!(
            stripe_move(narrower, at(3), &mut pending, inside),
            Some(StripeMove::BothEnds { back: true })
        );
        assert_eq!(pending, [0, 0]);
        // Both ends back at once.
        assert_eq!(
            stripe_move(at(3), at(4), &mut pending, inside),
            Some(StripeMove::BothEnds { back: false })
        );
        // A stripe that widens on both sides has not moved.
        let wider = MapPixel::on_stripe(true, 5, 6);
        assert_eq!(
            stripe_move(at(4), wider, &mut pending, inside),
            Some(StripeMove::Resized)
        );
        assert_eq!(pending, [0, 0]);
    }

    #[test]
    fn a_stripe_at_the_end_of_a_pattern_moves_with_its_one_end_inside_it() {
        // The sample before the stripe's start lies outside the pattern, so the start stays
        // where the pattern ends and the end alone moves.
        let outside_before_the_start = |steps: isize| steps < 0;
        let mut pending = [0; 2];
        let before = MapPixel::on_stripe(true, 4, 5);
        let longer = MapPixel::on_stripe(true, 4, 6);
        assert_eq!(
            stripe_move(before, longer, &mut pending, outside_before_the_start),
            Some(StripeMove::OneEnd { back: true })
        );
        // Inside the pattern, the same move is half of one.
        assert_eq!(stripe_move(before, longer, &mut pending, |_| false), None);
    }

    /// Sums with `moved_back` and `moved_forward` stripe moves of both ends along columns on top
    /// of [`sums`], and `resized` stripes.
    fn with_moves(
        mut sums: Counters,
        moved_back: u32,
        moved_forward: u32,
        resized: u32,
    ) -> Counters {
        sums[MOVED_BACK + 1] = moved_back;
        sums[MOVED_FORWARD + 1] = moved_forward;
        sums[BOTH_ENDS] = moved_back + moved_forward;
        sums[RESIZED] = resized;
        sums
    }

    #[test]
    fn a_stationary_tile_whose_stripes_move_to_and_fro_is_changing() {
        // No flip at all: the tile lies between the edges of its stripes.
        let still = sums(0, 0, 0, 0, 0);
        assert_eq!(classify(&still, 100), Class::Stationary);
        let window = |moves| two_tiles(moves, still);
        assert_eq!(
            window(with_moves(still, 40, 11, 0)).class(0),
            Class::Changing
        );
        // At most a quarter against the main way is no turn.
        assert_eq!(
            window(with_moves(still, 40, 10, 0)).class(0),
            Class::Stationary
        );
        // Fewer than half of the pattern pixels moved.
        assert_eq!(
            window(with_moves(still, 30, 19, 0)).class(0),
            Class::Stationary
        );
        // Exactly half did.
        assert_eq!(
            window(with_moves(still, 30, 20, 0)).class(0),
            Class::Changing
        );
        // Flips count toward both: 11 back flips and 40 moves forward.
        assert_eq!(
            window(with_moves(sums(11, 11, 0, 0, 0), 0, 40, 0)).class(0),
            Class::Changing
        );
    }

    #[test]
    fn a_flowing_tile_whose_stripes_move_to_and_fro_is_changing() {
        // The end tile of a pattern whose cut stripe is narrower than the next: only the flips
        // of one way have a side, and the stripe moves show both ways.
        let one_sided = sums(60, 0, 30, 0, 0);
        let still = sums(0, 0, 0, 0, 0);
        assert_eq!(two_tiles(one_sided, still).class(0), Class::Flowing);
        assert_eq!(
            two_tiles(with_moves(one_sided, 40, 20, 0), still).class(0),
            Class::Changing
        );
        // Moves the same way as the flips leave it flowing.
        assert_eq!(
            two_tiles(with_moves(one_sided, 0, 60, 0), still).class(0),
            Class::Flowing
        );
    }

    #[test]
    fn stripes_that_change_width_as_often_as_they_move_are_noise() {
        // 51 moves of both ends, and up to a quarter of that many stripes resized.
        let still = sums(0, 0, 0, 0, 0);
        let window = |resized| two_tiles(with_moves(still, 40, 11, resized), still).class(0);
        assert_eq!(window(12), Class::Changing);
        assert_eq!(window(13), Class::Stationary);
    }

    #[test]
    fn stripe_moves_never_make_a_tile_flow() {
        // A slow drift: every pixel's stripe moved one way, and fewer than half flipped.
        let drift = with_moves(sums(20, 20, 0, 0, 0), 300, 0, 0);
        assert_eq!(classify(&drift, 100), Class::Stationary);
        assert_eq!(
            two_tiles(drift, sums(0, 0, 0, 0, 0)).class(0),
            Class::Stationary
        );
    }

    #[test]
    fn a_tile_whose_pixels_return_is_changing_whatever_it_flips() {
        assert_eq!(classify(&sums(100, 100, 0, 0, 50), 100), Class::Changing);
        assert_eq!(classify(&sums(0, 0, 0, 0, 50), 100), Class::Changing);
        assert_eq!(classify(&sums(0, 0, 0, 0, 49), 100), Class::Stationary);
    }
}
