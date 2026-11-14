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
    let deep = sided && denominator * nearer >= numerator * left;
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
        out.extend(
            self.sums
                .iter()
                .zip(&self.present)
                .map(|(sums, &present)| classify(sums, present)),
        );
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

/// The class of a tile with `present` pattern pixels and the window's sums.
fn classify(sums: &Counters, present: u32) -> Class {
    if present == 0 {
        return Class::Stationary;
    }
    let moved = sums[FLIP];
    let flashing = at_least(sums[RETURNED], RETURNED_SHARE, present);
    let enough = at_least(moved, MOVED_SHARE, present);
    // The main direction: the most flips with a side, the first of the four on a tie.
    let main = DIRECTIONS
        .iter()
        .map(|direction| direction.index())
        .rev()
        .max_by_key(|&index| sums[BACK + index] + sums[FORWARD + index])
        .expect("four directions");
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
    use super::{BACK, Class, Counters, DEEP, FLIP, FORWARD, RETURNED, classify};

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
    fn a_tile_whose_pixels_return_is_changing_whatever_it_flips() {
        assert_eq!(classify(&sums(100, 100, 0, 0, 50), 100), Class::Changing);
        assert_eq!(classify(&sums(0, 0, 0, 0, 50), 100), Class::Changing);
        assert_eq!(classify(&sums(0, 0, 0, 0, 49), 100), Class::Stationary);
    }
}
