//! Motion: each tile is stationary, changing or flowing, from the flips of its pixels.
//!
//! `docs/architecture/pattern-model.md`, section "Motion", is the design, and
//! `docs/adr/0100-pattern-motion-classes-from-polarity-flips.md` the decision. The shares and
//! the window are psecheck's own: no source gives a speed or a measure of smoothness.

use std::collections::VecDeque;

use super::frame_map::{MapPixel, Tiles};
use super::scan::DIRECTIONS;
use crate::rule_set::Interval;

/// The flips of a tile are summed over the frames that started less than this before the
/// frame judged.
pub(crate) const WINDOW: Interval = Interval::fraction(1, 2);

/// A tile is moving when at least this share of its pattern pixels flipped within the window.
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

/// The counters of one tile at one frame: back and forward flips per direction, then flips,
/// deep flips and returned pixels.
type Counters = [u32; COUNTERS];

const BACK: usize = 0;
const FORWARD: usize = BACK + DIRECTIONS.len();
const FLIP: usize = FORWARD + DIRECTIONS.len();
const DEEP: usize = FLIP + 1;
const RETURNED: usize = DEEP + 1;
const COUNTERS: usize = RETURNED + 1;

/// How a pixel moved between the frame before and this one.
fn flip(before: MapPixel, now: MapPixel) -> Option<(usize, bool, bool, bool)> {
    if before.pairs == 0
        || now.pairs == 0
        || before.primary() != now.primary()
        || before.light() == now.light()
    {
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
}

impl MotionWindow {
    pub(crate) fn new(tiles: Tiles) -> Self {
        Self {
            tiles,
            frames: VecDeque::new(),
            sums: vec![[0; COUNTERS]; tiles.count()],
            present: vec![0; tiles.count()],
            spare: Vec::new(),
        }
    }

    /// Counts the flips of frame `number` against the frame before, `returned` being the pixels
    /// that came back after an absence, and drops the frames older than `oldest` from the window.
    pub(crate) fn push(
        &mut self,
        number: u32,
        before: Option<&[MapPixel]>,
        now: &[MapPixel],
        returned: &[bool],
        width: usize,
        oldest: u32,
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
        for (pixel, &map) in now.iter().enumerate() {
            if map.pairs == 0 {
                continue;
            }
            let tile = self.tiles.of(pixel % width, pixel / width);
            self.present[tile] += 1;
            let tile = &mut counters[tile];
            if returned[pixel] {
                tile[RETURNED] += 1;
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
        for (sum, new) in self.sums.iter_mut().zip(&counters) {
            for (sum, new) in sum.iter_mut().zip(new) {
                *sum += new;
            }
        }
        self.frames.push_back((number, counters));
    }

    /// The class of every tile at the newest frame, into `out`.
    pub(crate) fn classes(&self, out: &mut Vec<Class>) {
        out.clear();
        out.extend((0..self.tiles.count()).map(|tile| self.class(tile)));
    }

    /// The class of `tile`: by its own flips, except that a flowing tile is changing when its
    /// flips and those of the tile its stripes continue into go against each other.
    fn class(&self, tile: usize) -> Class {
        match classify(&self.sums[tile], self.present[tile]) {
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
    DIRECTIONS
        .iter()
        .map(|direction| direction.index())
        .rev()
        .max_by_key(|&index| sums[BACK + index] + sums[FORWARD + index])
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
    use super::{
        BACK, Class, Counters, DEEP, FLIP, FORWARD, MotionWindow, RETURNED, classify, flip,
    };
    use crate::pattern::frame_map::{MapPixel, Tiles};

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
        let mut window = MotionWindow::new(Tiles::new(16, 16, 32));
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
    fn a_tile_whose_pixels_return_is_changing_whatever_it_flips() {
        assert_eq!(classify(&sums(100, 100, 0, 0, 50), 100), Class::Changing);
        assert_eq!(classify(&sums(0, 0, 0, 0, 50), 100), Class::Changing);
        assert_eq!(classify(&sums(0, 0, 0, 0, 49), 100), Class::Stationary);
    }
}
