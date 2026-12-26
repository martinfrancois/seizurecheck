//! Motion: each tile is stationary, changing or flowing, from the flips of its pixels, the
//! moves of their stripes' ends and the way the edges of its neighbourhood moved.
//!
//! `docs/architecture/pattern-model.md`, section "Motion", is the design, and
//! `docs/adr/0100-pattern-motion-classes-from-polarity-flips.md` the decision. The shares and
//! the window are seizurecheck's own: no source gives a speed or a measure of smoothness.

mod support;

use std::collections::VecDeque;

use super::band::{CHAIN_PERIOD_UNITS, PERIOD_UNITS};
use super::frame_map::{BandTiles, MapPixel, TileRole, Tiles};
use super::level::{Levels, NO_LEVEL, StripeKey, StripeMemo};
use super::scan::{DIRECTIONS, OUT_OF_REACH, steps};
use super::still::Still;
use crate::bands::Bands;
use crate::rule_set::{CriticalDifference, Interval};

/// The flips of a tile are summed over the frames that started less than this before the
/// frame judged.
pub(crate) const WINDOW: Interval = Interval::fraction(1, 2);

/// Retention of continuously supported observed turns, separate from counts and pulses.
/// See docs/adr/0269-retain-observed-turns-only-while-their-support-corresponds.md.
pub(crate) const TURN_MEMORY: Interval = Interval::fraction(1, 1);

/// A tile is moving when at least this share of its pattern pixels flipped within the window.
/// `stripes_turn` counts stripe moves toward the same share.
const MOVED_SHARE: (u32, u32) = (1, 2);

/// A tile flashes when returning pixels and pulse evidence reach this share of its pattern
/// pixels within the window. See [`follow`] and [`pulse_weight`].
const RETURNED_SHARE: (u32, u32) = (1, 2);

/// A moving tile flows when at least this share of its flips have a side in its main direction.
// Turning patterns and pans across unequal stripes are partly changing at these shares, and
// stay so, see
// `docs/adr/0117-turning-patterns-and-pans-across-unequal-stripes-stay-partly-changing.md`.
const SIDED_SHARE: (u32, u32) = (1, 4);

/// ... and the flips against that direction are at most this share of those with it ...
/// `stripes_turn` also bounds by it how often a tile's stripes may change width against how
/// often both their ends moved the same way, and `mark_edges` how many edges may move against
/// the way the edges of a flow go over the window.
const AGAINST_SHARE: (u32, u32) = (1, 4);

/// ... and at most this share of all flips were deep.
const DEEP_SHARE: (u32, u32) = (1, 4);

/// A flip is deep when the nearer end of the stripe the pixel left is at least this share of
/// that stripe's width, less one, away.
const DEEP_PIXEL: (u32, u32) = (1, 4);

/// A tile reads a turn, an agreement or stripes without ends when at least this share of its
/// pattern pixels do, the share of [`MOVED_SHARE`].
const READ_SHARE: (u32, u32) = MOVED_SHARE;

/// The edges of a neighbourhood agree on a way when the square of the difference between those
/// that moved forward and those that moved back is more than this many times their sum: the
/// difference is more than three standard deviations of what edges that each move either way
/// with equal chance give.
// `docs/adr/0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md` has the
// measurements with 2 and with 4.
const AGREED_SQUARE: u64 = 9;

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
/// both ends, stripes that changed width and stripes that stepped back, see [`follow`].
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
const PULSED: usize = RESIZED + 1;
const COUNTERS: usize = PULSED + 1;

/// What the pixels of one tile saw and read at one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Seen {
    /// The edges that moved, by [`edge_move`].
    moves: [u32; EDGE_MOVES],
    /// The pattern pixels whose stripe has an end in a tile that turned, agreed or pulsed within
    /// the window, by [`TURNED`], [`AGREED`] and [`PULSING`], and those whose stripe has no end
    /// in reach, by [`ENDLESS`].
    read: [u32; READINGS],
}

/// An edge moves forward or back along a direction.
const WAYS: usize = 2;
/// An edge rises from a dark to a light stripe along its line, or falls.
const KINDS: usize = 2;

/// Own-tile and neighbourhood vote histories remain independently eligible.
const SCOPES: usize = 2;
/// Edges of either kind move either way.
const MOVES_PER_DIRECTION: usize = KINDS * WAYS;
/// The edge moves along each of the four directions.
const EDGE_MOVES: usize = MOVES_PER_DIRECTION * DIRECTIONS.len();
/// The moves of a flow: either way along each of the four directions, both kinds together.
const FLOW_MOVES: usize = WAYS * DIRECTIONS.len();
const TURNED: usize = 0;
const AGREED: usize = 1;
/// A tile whose stripes pulse is marked as one that turned, and as one that pulses, which a
/// tile reads whatever the grey code values show of its edges.
const PULSING: usize = AGREED + 1;
// A direction always has sign -1, 0 or 1. The spare value stands for an
// unknown vote from before a bounded pass. Its first successor can be a turn.
const UNKNOWN_WAY: i8 = 2;
// A normal track stores at most LAST_FRAME_NUMBER (2^30 - 1).
const UNKNOWN_STEP: u32 = 1 << 30;
// stripe_move always resets a pair of nonzero pending steps before returning.
const UNKNOWN_PENDING: Pending = [i8::MIN; 2];

const MARKS: usize = PULSING + 1;
const ENDLESS: usize = MARKS;
const READINGS: usize = ENDLESS + 1;

/// The entry of [`Seen::moves`] for an edge that rises from a dark to a light stripe along a
/// line of `direction`, or falls, and moved forward along it, or back. Each direction counts
/// apart: forward along the rows and forward along the diagonal from the top right to the
/// bottom left point to opposite sides of the screen, so a pan across stripes whose pixels take
/// either as their primary direction moves its edges forward along one and back along the other.
fn edge_move(direction: usize, rising: bool, forward: bool) -> usize {
    MOVES_PER_DIRECTION * direction + WAYS * usize::from(rising) + usize::from(forward)
}

impl Seen {
    fn add(&mut self, new: &Self) {
        for (sum, new) in self.moves.iter_mut().zip(new.moves) {
            *sum += new;
        }
        for (sum, new) in self.read.iter_mut().zip(new.read) {
            *sum += new;
        }
    }

    fn add_moves(&mut self, new: &Self) {
        for (sum, new) in self.moves.iter_mut().zip(new.moves) {
            *sum += new;
        }
    }

    fn sub_moves(&mut self, old: &Self) {
        for (sum, old) in self.moves.iter_mut().zip(old.moves) {
            *sum -= old;
        }
    }
}

/// One frame as the motion stage reads it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Planes<'a> {
    /// The frame map of the frame before.
    pub(crate) before: Option<&'a [MapPixel]>,
    /// The frame map of the frame.
    pub(crate) now: &'a [MapPixel],
    /// Optional `(last, gap_from)` presence history used to test whether a pixel absent on
    /// `before` returned within `gap_from` (`last[i] != 0 && last[i] + 1 >= gap_from`), or
    /// `None` when no pixel can be returned (frame 1, identical repeat, or skipped counters).
    pub(crate) last_and_gap: Option<(&'a [u32], u32)>,
    /// The luminance of the frame, in units of 1/65,536 cd/m2.
    pub(crate) luminance: &'a [u32],
    /// The width of the frame, in pixels.
    pub(crate) width: usize,
    /// The change of a stripe's level that is a step.
    pub(crate) critical: CriticalDifference,
}

/// Completed current-frame marks, read without changing motion history.
#[derive(Clone, Copy, Debug)]
struct Marks<'a> {
    /// Per tile, what [`readable`] gives.
    tiles: &'a [u8],
    /// Per tile, directions with a retained observed frame turn.
    extended: &'a [u8],
    /// The bits that any tile has, so that a frame in which no tile did a thing looks up no
    /// tile for it.
    any: u8,
}

impl Marks<'_> {
    fn at(self, tile: usize, direction: usize) -> u8 {
        let observed = if self.extended[tile] & bit(direction) != 0 {
            bit(TURNED)
        } else {
            0
        };
        self.tiles[tile] | observed
    }
}

/// The bit of [`readable`] for entry `kind` of a tile's marks.
const fn bit(kind: usize) -> u8 {
    1 << kind
}

/// What the current frame reads after its motion counts and window marks are complete.
/// Turns age from their observation; an agreement describes this frame's completed window.
fn readable(marked: [u32; MARKS], number: u32, from: u32) -> u8 {
    let recent = |kind: usize| {
        let from = if kind == AGREED { number } else { from };
        read_from(marked[kind], from)
    };
    (0..MARKS)
        .filter(|&kind| recent(kind))
        .fold(0, |bits, kind| bits | bit(kind))
}

/// Whether a mark made at frame `at`, 0 for never, is read in a window that starts at frame
/// `from`: the observation itself lies in the window.
const fn read_from(at: u32, from: u32) -> bool {
    at != 0 && at >= from
}

/// The tile of a pixel from two tables, so that the pixels of a frame look up tiles without a
/// division: [`Tiles::of`] divides twice.
#[derive(Clone, Debug)]
struct TileOf {
    /// Per column of the frame, its column of tiles.
    column: Vec<usize>,
    /// Per row of the frame, the first tile of its row of tiles.
    row: Vec<usize>,
}

impl TileOf {
    /// The tables for the tiles `tiles` of a frame of `width` by `height` pixels.
    fn new(tiles: Tiles, width: usize, height: usize) -> Self {
        Self {
            column: (0..width).map(|column| tiles.of(column, 0)).collect(),
            row: (0..height).map(|row| tiles.of(0, row)).collect(),
        }
    }

    /// The tile that holds the pixel at `column` and `row`, as [`Tiles::of`] gives it.
    fn of(&self, column: usize, row: usize) -> usize {
        self.row[row] + self.column[column]
    }
}

/// Whether a pixel is a pattern pixel in both frames, with the same primary direction, so its
/// flips and stripe moves can be read from the two.
fn comparable(before: MapPixel, now: MapPixel) -> bool {
    before.pairs > 0 && now.pairs > 0 && before.primary() == now.primary()
}

/// Whether both ends of a pixel's stripe are at the sample where they were. A stripe that slides by
/// about one sample a frame has frames in which each end moves by one, so an end that moved by one
/// does not show that the stripe stays.
fn ends_stay(before: MapPixel, now: MapPixel) -> bool {
    before.to_start == now.to_start && before.to_end == now.to_end
}

/// Whether a pixel that an edge left was a pattern pixel found along `direction` in the frame
/// before and is one found at right angles to it now: one that turned from the line's stripes to
/// those that parts moving opposite ways leave between their edges, and counts no move. See
/// `docs/adr/0218-an-edge-counts-where-it-arrives-when-the-pixel-it-left-turns-across-the-line.md`.
fn turned_across(before: MapPixel, now: MapPixel, direction: usize) -> bool {
    before.pairs > 0
        && now.pairs > 0
        && before.primary() == direction
        && now.primary() == DIRECTIONS[direction].across().index()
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
    } else if start == 0 && end != 0 && outside(-steps(now.to_start) - 1) {
        Some(StripeMove::OneEnd { back: end > 0 })
    } else if end == 0 && start != 0 && outside(steps(now.to_end) + 1) {
        Some(StripeMove::OneEnd { back: start > 0 })
    } else {
        None
    };
    if done.is_some() {
        *pending = [0; 2];
    }
    done
}

/// A plane of tracks for [`MotionWindow::push_sharing_tracks`] to write the new tracks into,
/// which then holds the tracks of the frame before, alongside per-band dirty masks and optional
/// tile roles so dropped tiles already at `Track::default()` skip redundant zero-fills.
#[derive(Debug)]
pub(crate) struct SpareTracks(Vec<Track>, [u64; 2], Option<(Tiles, Vec<TileRole>)>);

impl Default for SpareTracks {
    fn default() -> Self {
        Self(Vec::new(), [!0; 2], None)
    }
}

/// What a pixel follows of its stripe's level: the level at the stripe's last step, or when the
/// pixel began to follow it, and that step's frame and way, frame 0 for none.
///
/// The way is the top bit of the step's frame, so that a track costs 8 bytes per pixel, not 12:
/// the analysis ends before frame 2^30 (`LAST_FRAME_NUMBER`), so no frame number needs that bit.
/// The next bit says that another stripe may have given the level, see [`Track::may_be_another`].
/// Alone, without a frame, that bit is [`UNKNOWN_STEP`], so a track without a step says it with
/// the bit of the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Track {
    level: u32,
    step_and_way: u32,
}

// A track of 12 bytes costs every pixel 4 bytes more per detector and 4 for the spare plane, see
// docs/adr/0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md.
const _: () = assert!(size_of::<Track>() == 8);

impl Track {
    /// The bit of [`Self::step_and_way`] that is set when the step went up.
    const UP: u32 = 1 << 31;

    /// The bit of [`Self::step_and_way`] of a track with a step that [`Self::may_be_another`].
    const FROM_ANOTHER: u32 = UNKNOWN_STEP;

    /// The track a pixel takes over from `source` in the frame before.
    fn taken(carried: &[Self], source: Source) -> Self {
        let mut track = carried[source.pixel];
        if source.may_be_another {
            track.mark_another();
        }
        track
    }

    /// Notes that another stripe may have given the level. An unknown track needs no note.
    fn mark_another(&mut self) {
        match self.step() {
            UNKNOWN_STEP => {}
            0 => self.step_and_way = Self::UP,
            _ => self.step_and_way |= Self::FROM_ANOTHER,
        }
    }

    /// Whether a [`Source`] that may be another stripe gave the track. A step keeps this, unless
    /// both ends of the stripe stay where they were in that frame: the levels before and after a
    /// step back can both come from stripes that move past, however little the path moved in the
    /// last frames before it.
    fn may_be_another(self) -> bool {
        match self.step() {
            UNKNOWN_STEP => false,
            0 => self.up(),
            _ => self.step_and_way & Self::FROM_ANOTHER != 0,
        }
    }

    fn stepped(level: u32, step: u32, up: bool) -> Self {
        debug_assert!(step < Self::UP, "a frame number below 2^31");
        Self {
            level,
            step_and_way: step | if up { Self::UP } else { 0 },
        }
    }

    /// The frame of the last step, 0 for none.
    fn step(self) -> u32 {
        match self.step_and_way & !Self::UP {
            UNKNOWN_STEP => UNKNOWN_STEP,
            step => step & !Self::FROM_ANOTHER,
        }
    }

    /// Whether the last step went up.
    fn up(self) -> bool {
        self.step_and_way & Self::UP != 0
    }
}

impl Default for Track {
    fn default() -> Self {
        Self::stepped(NO_LEVEL, 0, false)
    }
}

/// The shift a pulse track can follow without checking neighbouring levels, in scan samples.
const PULSE_SHIFT: i16 = 2;

/// Least distance between stripe ends such that every candidate interval overlaps at the middle.
const UNIQUE_SPAN: u32 = PULSE_SHIFT.unsigned_abs() as u32 * 2;

/// The narrowest stripe, in samples, that a pulse track follows over a larger shift. The level
/// of a narrower one changes with where its soft edges fall between the samples.
const SHIFTED_SAMPLES: isize = 7;

/// The most samples that give the level a neighbouring stripe is compared by, so that the work
/// for a pixel does not grow with the width of its stripe.
const COMPARED_SAMPLES: isize = 8;

/// How many stripes of a pixel's polarity are looked at on each side for the level it had before.
/// A steady pattern that moves about a period a frame shows a pixel's path another stripe in every
/// frame, so a level that goes one way and back within 0.5 s at 60 frames a second has its two
/// steps at most 15 stripes apart.
const STRIPES_IN_VIEW: usize = 15;

/// The pixel of the frame before whose track a pixel takes over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Source {
    pixel: usize,
    /// The stripe is a [`Moved`] one, so stripes of steady levels that move past could have given
    /// the levels followed.
    may_be_another: bool,
    /// See [`Moved::equal_and_even`].
    equal_and_even: bool,
}

impl Source {
    /// A source whose stripe is known to be the pixel's own.
    const fn own(pixel: usize) -> Self {
        Self {
            pixel,
            may_be_another: false,
            equal_and_even: false,
        }
    }
}

/// Where a stripe lay in the frame before that moved by [`PULSE_SHIFT`] or more at one end at
/// least, and not by exactly that much at both.
#[derive(Clone, Copy, Debug)]
pub(super) struct Moved {
    /// How far the first and the last sample lay before or after those of now, in samples.
    first: isize,
    last: isize,
    /// The next stripe on each side has exactly the level of this one, and all of them are as wide
    /// as the gaps between them and as in the frame before. A step in this very frame then counts,
    /// as in `docs/adr/0455-count-a-displayed-pulse-during-a-pan.md`. With other widths it would
    /// fail steady pans that pass, see
    /// `docs/adr/0509-compare-the-levels-of-sliding-stripes-with-a-tolerance.md`.
    equal_and_even: bool,
}

/// The first and the last sample of a stripe, in samples along the line from the pixel followed.
type Ends = (isize, isize);

/// The ends of the stripe of `map`, the sample `at`, when both lie in reach.
fn ends(map: MapPixel, at: isize) -> Option<Ends> {
    (map.to_start != OUT_OF_REACH && map.to_end != OUT_OF_REACH)
        .then(|| (at - steps(map.to_start), at + steps(map.to_end)))
}

/// The ends of the stripe that touches the stripe `(start, end)` in `plane`, after it when
/// `after` and before it otherwise, and whether it is light. Its pixel must have a pattern in the
/// direction of `map`.
fn beside(
    plane: &[MapPixel],
    map: MapPixel,
    at: impl Fn(isize) -> Option<usize>,
    (start, end): Ends,
    after: bool,
) -> Option<(Ends, bool)> {
    let next = if after { end + 1 } else { start - 1 };
    let pixel = plane[at(next)?];
    if !comparable(pixel, map) {
        return None;
    }
    Some((ends(pixel, next)?, pixel.light()))
}

/// The ends of the stripe in the frame before that the pixel's stripe `(start, end)` came from:
/// the one of its polarity with the least shift, whose width differs by at most one sample. Only
/// the stripe at the middle of the current one and those that touch it can be nearer than half a
/// period, so the work does not grow with the width of the stripe.
fn shifted_from(
    before: &[MapPixel],
    map: MapPixel,
    at: impl Fn(isize) -> Option<usize> + Copy,
    (start, end): Ends,
) -> Option<Ends> {
    if end - start + 1 < SHIFTED_SAMPLES {
        return None;
    }
    let middle = start + (end - start) / 2;
    let there = before[at(middle)?];
    if !comparable(there, map) {
        return None;
    }
    let under = ends(there, middle)?;
    let (from, to) = if there.light() == map.light() {
        under
    } else {
        let side = |after| {
            beside(before, map, at, under, after)
                .filter(|&(_, light)| light == map.light())
                .map(|(ends, _)| ends)
        };
        let shift = |ends: Ends| (start - ends.0).abs();
        match (side(false), side(true)) {
            (Some(left), Some(right)) if shift(left) == shift(right) => return None,
            (Some(left), Some(right)) if shift(right) < shift(left) => right,
            (Some(left), _) => left,
            (None, right) => right?,
        }
    };
    let (shift, end_shift) = (start - from, end - to);
    (shift.abs().max(end_shift.abs()) >= isize::from(PULSE_SHIFT) && (shift - end_shift).abs() <= 1)
        .then_some((from, to))
}

/// The level by which neighbouring stripes are compared: the mean of up to
/// [`COMPARED_SAMPLES`] samples spread over the stripe, without its first and last one where it
/// has three or more.
fn compared_level(
    luminance: &[u32],
    at: impl Fn(isize) -> Option<usize>,
    (start, end): Ends,
) -> Option<u32> {
    let trim = isize::from(end - start >= 2);
    let (start, end) = (start + trim, end - trim);
    let last = (end - start).min(COMPARED_SAMPLES - 1);
    let mut sum = 0_u64;
    for sample in 0..=last {
        let offset = (end - start) * sample / last.max(1);
        sum += u64::from(luminance[at(start + offset)?]);
    }
    let samples = u64::try_from(last + 1).expect("a few samples");
    Some(u32::try_from(sum / samples).expect("a mean of u32 values"))
}

/// Whether two levels differ by less than half a step.
fn level_with(critical: CriticalDifference, one: u32, other: u32) -> bool {
    2 * u64::from(one.abs_diff(other)) < critical.step_from(one.min(other))
}

/// Carry a pulse two samples as in `docs/adr/0239-follow-pulsing-stripes-two-samples.md`.
/// A larger shift needs agreement from the neighbouring stripes too. A pan can make one
/// stripe appear to pulse when its neighbours stay at different levels.
/// See `docs/adr/0455-count-a-displayed-pulse-during-a-pan.md` and
/// `docs/adr/0509-compare-the-levels-of-sliding-stripes-with-a-tolerance.md`.
#[inline]
fn carried_from(
    planes: Planes<'_>,
    map: MapPixel,
    place: (usize, usize),
    moved: &mut StripeMemo<Option<Moved>>,
) -> Option<Source> {
    let before = planes.before?;
    if map.pairs == 0 || map.to_start == OUT_OF_REACH || map.to_end == OUT_OF_REACH {
        return None;
    }
    let period = u64::from(map.period()) * (PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS));
    if period <= 2 * u64::from(PULSE_SHIFT.unsigned_abs()) * DIRECTIONS[map.primary()].step() {
        return None;
    }
    let at = |shift| along_line(planes, map, place, shift);
    let matches = |shift| {
        at(shift).filter(|&source| {
            let other = before[source];
            other.to_start == map.to_start
                && other.to_end == map.to_end
                && other.light() == map.light()
                && comparable(other, map)
        })
    };
    let short = isize::from(PULSE_SHIFT);
    match (matches(-short), matches(short)) {
        (Some(source), None) | (None, Some(source)) => return Some(Source::own(source)),
        (Some(_), Some(_)) => return None,
        (None, None) => {}
    }

    let own = ends(map, 0)?;
    let key = stripe_key(map, at, own)?;
    let Moved {
        first,
        last,
        equal_and_even,
    } = moved.of(key, place, || moved_from(planes, before, map, at, own))?;
    let distance = u64::try_from(first.unsigned_abs()).expect("a distance along a line");
    if 2 * distance * DIRECTIONS[map.primary()].step() >= period {
        return None;
    }
    // A stripe that was one sample narrower has its last one for the last pixel of now.
    let pixel = at(first.min(own.1 + last))?;
    (comparable(before[pixel], map) && before[pixel].light() == map.light()).then_some(Source {
        pixel,
        may_be_another: true,
        equal_and_even,
    })
}

/// The stripe `(start, end)` of `map` as a key.
fn stripe_key(
    map: MapPixel,
    at: impl Fn(isize) -> Option<usize>,
    (start, end): Ends,
) -> Option<StripeKey> {
    Some(StripeKey {
        first: at(start)?,
        last: at(end)?,
        direction: map.primary(),
        light: map.light(),
    })
}

/// Where the pixel's stripe `own` came from, if its neighbours have about its level. Everything
/// here is the same for each pixel of the stripe.
fn moved_from(
    planes: Planes<'_>,
    before: &[MapPixel],
    map: MapPixel,
    at: impl Fn(isize) -> Option<usize> + Copy,
    own: Ends,
) -> Option<Moved> {
    let then = shifted_from(before, map, at, own)?;
    let here = compared_level(planes.luminance, at, own)?;
    let width = own.1 - own.0 + 1;
    let mut equal_and_even = then.1 - then.0 + 1 == width;
    for after in [false, true] {
        let next = next_alike(planes.now, map, at, own, after)?;
        let level = compared_level(planes.luminance, at, next)?;
        if !level_with(planes.critical, here, level) {
            return None;
        }
        equal_and_even &= level == here && (next.0 - own.0).abs() == 2 * width;
    }
    Some(Moved {
        first: then.0 - own.0,
        last: then.1 - own.1,
        equal_and_even,
    })
}

/// The pixel `shift` samples along the line of `map`, whose pixel is at `place`.
#[inline]
fn along_line(
    planes: Planes<'_>,
    map: MapPixel,
    (column, row): (usize, usize),
    shift: isize,
) -> Option<usize> {
    let width = planes.width;
    if map.primary() == super::scan::Direction::Rows.index() {
        let x = column.checked_add_signed(shift).filter(|&x| x < width)?;
        return Some(row * width + x);
    }
    let height = planes.now.len() / width;
    let along = DIRECTIONS[map.primary()].along();
    let (x, y) = step(column, row, along, shift, width, height)?;
    Some(y * width + x)
}

/// The ends of the nearest stripe of the polarity of `map` after the stripe `own`, or before it.
fn next_alike(
    plane: &[MapPixel],
    map: MapPixel,
    at: impl Fn(isize) -> Option<usize> + Copy,
    own: Ends,
    after: bool,
) -> Option<Ends> {
    let (between, light) = beside(plane, map, at, own, after)?;
    let (next, next_light) = beside(plane, map, at, between, after)?;
    (light != map.light() && next_light == map.light()).then_some(next)
}

/// Whether a stripe near the pixel's own still has the level that the pixel's track had before:
/// one of the same polarity that is a whole step darker than the pixel's stripe `own`, or a whole
/// step `brighter`. The levels of steady stripes that move past stay in view like that. When
/// the stripes pulse, they all left the earlier level.
fn earlier_level_in_view(
    planes: Planes<'_>,
    map: MapPixel,
    at: impl Fn(isize) -> Option<usize> + Copy,
    own: Ends,
    brighter: bool,
) -> bool {
    let Some(here) = compared_level(planes.luminance, at, own) else {
        return false;
    };
    for after in [false, true] {
        let mut from = own;
        for _ in 0..STRIPES_IN_VIEW {
            let Some(next) = next_alike(planes.now, map, at, from, after) else {
                break;
            };
            from = next;
            let Some(other) = compared_level(planes.luminance, at, next) else {
                break;
            };
            let step = planes.critical.step_from(here.min(other));
            if (other > here) == brighter && u64::from(other.abs_diff(here)) >= step {
                return true;
            }
        }
    }
    false
}

/// Follows the level of a pixel's stripe to `level` at frame `number`, whose window starts at
/// frame `oldest`, and whether the stripe stepped back: by the critical difference one way after
/// a step the other way within the window. `level` is `None` when the pixel has no matching
/// stripe in the frame before. The pixel then forgets its level and last step.
///
/// A stripe that gets lighter and darker in place moves no edge and flips no pixel. Its level
/// steps one way and back. One step is a change of exposure or a fade, and a stripe whose level
/// steps back within 0.5 s pulses, as a flash does. The level is that of one stripe, so a stripe
/// that drifts keeps it and a stripe that another one replaces starts over, see
/// `docs/adr/0226-a-tile-whose-stripes-step-one-way-and-back-is-changing.md`.
/// Outcome of watching a synced peer critical difference during [`MotionWindow::push_sharing_tracks_with_repeat_and_watch`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum MotionPeerDiverge {
    /// Zero `critical.is_reached` calls in `Levels` or `follow` disagreed with the watched peer.
    #[default]
    None,
    /// At least one `Levels` or `follow` check disagreed during non-repeat `count_band`.
    /// `spare.0` holds the exact pre-frame tracks so the peer can recompute only pulse tracks & counts.
    CountBand,
    /// At least one `Levels` check disagreed during first-repeat `settle_repeat_tracks`.
    /// Carries the exact pixel indices that had `track.level == NO_LEVEL` before settling.
    SettleRepeat(Vec<usize>),
}

/// `in_place` says that both ends of the pixel's stripe stayed where they were since the frame
/// before.
fn follow(
    track: &mut Track,
    level: Option<u32>,
    in_place: bool,
    critical: CriticalDifference,
    peer_watch: Option<(u32, CriticalDifference)>,
    any_peer_diverge: &mut bool,
    (number, oldest): (u32, u32),
) -> bool {
    let Some(level) = level.filter(|&level| level != NO_LEVEL) else {
        if *track != Track::default() {
            *track = Track::default();
        }
        return false;
    };
    if level == track.level {
        return false;
    }
    if track.level == NO_LEVEL {
        // A path that starts while the stripe moves past others starts with the note.
        let may_be_another = track.may_be_another();
        *track = Track::stepped(level, 0, false);
        if may_be_another {
            track.mark_another();
        }
        return false;
    }
    let up = level > track.level;
    let (darker, brighter) = if up {
        (track.level, level)
    } else {
        (level, track.level)
    };
    let reached = critical.is_reached(darker, brighter);
    if let Some((cutoff, peer_crit)) = peer_watch
        && darker >= cutoff
        && peer_crit.is_reached(darker, brighter) != reached
    {
        *any_peer_diverge = true;
    }
    if !reached {
        return false;
    }
    let back = track.step() >= oldest.max(1) && track.up() != up;
    let may_be_another = track.may_be_another() && !in_place;
    *track = Track::stepped(level, number, up);
    if may_be_another {
        track.mark_another();
    }
    back
}

/// [`follow`] for the pixel `map` at `place`: where another stripe may have given the level, a
/// step back counts only when no stripe in view keeps the earlier level, or for the case of
/// [`Moved::equal_and_even`].
#[expect(
    clippy::too_many_arguments,
    reason = "the arguments of follow and the pixel they belong to"
)]
#[inline]
fn follow_from(
    planes: Planes<'_>,
    map: MapPixel,
    place: (usize, usize),
    source: Option<Source>,
    track: &mut Track,
    level: Option<u32>,
    in_place: bool,
    kept: &mut [StripeMemo<bool>; 2],
    peer_watch: Option<(u32, CriticalDifference)>,
    any_peer_diverge: &mut bool,
    frames: (u32, u32),
) -> bool {
    let earlier = track.level;
    let may_be_another = track.may_be_another();
    let back = follow(
        track,
        level,
        in_place,
        planes.critical,
        peer_watch,
        any_peer_diverge,
        frames,
    );
    if !back || !may_be_another || source.is_some_and(|source| source.equal_and_even) {
        return back;
    }
    let at = |shift| along_line(planes, map, place, shift);
    let Some((own, key)) = ends(map, 0).and_then(|own| Some((own, stripe_key(map, at, own)?)))
    else {
        return true;
    };
    let brighter = earlier > track.level;
    !kept[usize::from(brighter)].of(key, place, || {
        earlier_level_in_view(planes, map, at, own, brighter)
    })
}

/// A single-sample pulse represents half its repeated pair, so a narrow line contributes
/// evidence for the pattern rather than just its own width. This weight changes no area.
/// See docs/adr/0244-count-single-sample-pulses.md.
fn pulse_weight(map: MapPixel) -> u32 {
    if map.stripe_width() != 0 {
        return 1;
    }
    let period = u64::from(map.period()) * (PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS));
    u32::try_from(period / (2 * DIRECTIONS[map.primary()].step()))
        .expect("a stripe period fits in u32")
        .max(1)
}

/// What one band of rows gives [`MotionWindow::push`]: per tile it reaches, the counters, the
/// pattern pixels and what they saw and read.
type OfBand = (BandTiles<Counters>, BandTiles<u32>, BandTiles<Seen>);

/// Per-band summary returned by [`count_band`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "five independent per-band boolean flags aggregated once per frame"
)]
#[derive(Clone, Copy, Default)]
struct CountBandFlags {
    has_data: bool,
    any_unsettled: bool,
    wrote_dirty: bool,
    peer_diverge: bool,
    has_unknown: bool,
}

/// Counts the pixels of the band that starts at row `first_row`, whose stripe moves so far are
/// `pending`, as [`MotionWindow::push`] does for the frame.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "frame planes, band slices, tiles, frame numbers, worker levels and reusable band tallies"
)]
fn count_band(
    planes: Planes<'_>,
    band: usize,
    first_row: usize,
    now_bands: Option<[u64; 2]>,
    role_hints: Option<(&[TileRole], Option<&[TileRole]>)>,
    spare_roles: Option<&[TileRole]>,
    has_pushed: bool,
    skip_window_counters: bool,
    (pending_dirty, tracks_dirty): (bool, bool),
    (pending, tracks, carried): (&mut [Pending], &mut [Track], &[Track]),
    tiles: Tiles,
    tile_of: &TileOf,
    (number, oldest): (u32, u32),
    peer_watch: Option<(u32, CriticalDifference)>,
    levels: &mut Levels,
    of_band: &mut OfBand,
) -> CountBandFlags {
    let Planes {
        before,
        now,
        last_and_gap,
        luminance,
        width,
        critical,
    } = planes;
    let band_start = first_row * width;
    let band_empty = if let Some(mask) = now_bands
        && band < 128
    {
        ((mask[band >> 6] >> (band & 63)) & 1) == 0
    } else {
        !now[band_start..band_start + pending.len()]
            .iter()
            .any(|m| m.pairs != 0)
    };
    if band_empty {
        if pending_dirty {
            pending.fill([0; 2]);
        }
        if tracks_dirty {
            tracks.fill(Track::default());
        }
        return CountBandFlags::default();
    }
    let height = now.len() / width;
    levels.reset(width, height, first_row, critical);
    levels.set_peer_watch(peer_watch);
    let rows = pending.len() / width;
    let (counters, present, seen) = of_band;
    if !skip_window_counters {
        counters.reset(tiles, first_row, rows);
    }
    present.reset(tiles, first_row, rows);
    seen.reset(tiles, first_row, rows);
    let mut any_unsettled = false;
    let mut follow_diverged = false;
    let mut has_unknown = false;
    let use_roles = role_hints.filter(|(now_r, _)| now_r.len() == tiles.count());
    let mut band_col_active = [0_u64; 8];
    let tile_cols = tiles.columns;
    let tile_side = tiles.side;
    if let Some((now_roles, _)) = use_roles
        && rows > 0
    {
        let first_ty = first_row / tile_side;
        let last_ty = (first_row + rows - 1) / tile_side;
        for ty in first_ty..=last_ty {
            let base = ty * tile_cols;
            for tx in 0..tile_cols.min(512) {
                if now_roles[base + tx] != TileRole::Dropped {
                    band_col_active[tx >> 6] |= 1_u64 << (tx & 63);
                }
            }
        }
    }
    let rows_of = pending
        .chunks_exact_mut(width)
        .zip(tracks.chunks_exact_mut(width));
    for (row, (pending_row, tracks_row)) in (first_row..).zip(rows_of) {
        let row_base = row * width;
        let row_tile = tile_of.row[row];
        if let Some((now_roles, before_roles)) = use_roles {
            let row_roles = &now_roles[row_tile..row_tile + tile_cols];
            let spare_row_roles = spare_roles
                .filter(|sr| sr.len() == tiles.count())
                .map(|sr| &sr[row_tile..row_tile + tile_cols]);
            if !row_roles.iter().any(|&r| r != TileRole::Dropped) {
                if pending_dirty {
                    pending_row.fill([0; 2]);
                }
                if tracks_dirty
                    && spare_row_roles.is_none_or(|sr| sr.iter().any(|&r| r != TileRole::Dropped))
                {
                    tracks_row.fill(Track::default());
                }
                levels.skip_row(row);
                continue;
            }
            let before_row_roles = before_roles
                .filter(|br| has_pushed && br.len() == tiles.count())
                .map(|br| &br[row_tile..row_tile + tile_cols]);
            levels.begin_row(row);
            for (tx, &role) in row_roles.iter().enumerate() {
                let x0 = tx * tile_side;
                let x1 = (x0 + tile_side).min(width);
                if role == TileRole::Dropped {
                    if pending_dirty
                        && before_row_roles.is_none_or(|br| br[tx] != TileRole::Dropped)
                    {
                        pending_row[x0..x1].fill([0; 2]);
                    }
                    if tracks_dirty && spare_row_roles.is_none_or(|sr| sr[tx] != TileRole::Dropped)
                    {
                        tracks_row[x0..x1].fill(Track::default());
                    }
                    if tx >= 512 || ((band_col_active[tx >> 6] >> (tx & 63)) & 1) != 0 {
                        levels.skip_range(row, x0..x1);
                    }
                    continue;
                }
                let own = row_tile + tx;
                let before_dropped = before_row_roles.is_some_and(|br| br[tx] == TileRole::Dropped);
                let tile_present = present.of_tile(own);
                let tile_seen = seen.of_tile(own);
                let mut local_present = 0_u32;
                let mut local_endless = 0_u32;
                if before_dropped {
                    let mut local_returned = 0_u32;
                    let mut local_pulsed = 0_u32;
                    for column in x0..x1 {
                        let pending = &mut pending_row[column];
                        let track = &mut tracks_row[column];
                        let pixel = row_base + column;
                        let map = now[pixel];
                        *pending = [0; 2];
                        if map.pairs == 0 {
                            *track = Track::default();
                            levels.skip_in_row(column);
                            continue;
                        }
                        let source = carried_from(planes, map, (column, row), &mut levels.moved);
                        if let Some(source) = source {
                            *track = Track::taken(carried, source);
                            let level = Some(levels.of_in_row(luminance, now, map, column, row));
                            // This tile had no pattern in the frame before.
                            let in_place = false;
                            let unknown_step = track.step() == UNKNOWN_STEP;
                            has_unknown |= unknown_step;
                            let pulsed = unknown_step
                                || follow_from(
                                    planes,
                                    map,
                                    (column, row),
                                    Some(source),
                                    track,
                                    level,
                                    in_place,
                                    &mut levels.kept,
                                    peer_watch,
                                    &mut follow_diverged,
                                    (number, oldest),
                                );
                            any_unsettled |= track.level == NO_LEVEL;
                            if !skip_window_counters && pulsed {
                                local_pulsed += pulse_weight(map);
                            }
                        } else {
                            *track = Track::default();
                            levels.skip_in_row(column);
                            any_unsettled = true;
                        }
                        local_present += 1;
                        if !skip_window_counters {
                            local_endless += u32::from(
                                map.to_start == OUT_OF_REACH && map.to_end == OUT_OF_REACH,
                            );
                            if let Some((last, gap_from)) = last_and_gap {
                                let l = last[pixel];
                                if l != 0 && l + 1 >= gap_from {
                                    local_returned += 1;
                                }
                            }
                        }
                    }
                    *tile_present += local_present;
                    if !skip_window_counters {
                        tile_seen.read[ENDLESS] += local_endless;
                        let tile = counters.of_tile(own);
                        tile[RETURNED] += local_returned;
                        tile[PULSED] += local_pulsed;
                    }
                    continue;
                }
                if skip_window_counters {
                    for column in x0..x1 {
                        let pending = &mut pending_row[column];
                        let track = &mut tracks_row[column];
                        let pixel = row_base + column;
                        let map = now[pixel];
                        if map.pairs == 0 {
                            *pending = [0; 2];
                            *track = Track::default();
                            levels.skip_in_row(column);
                            continue;
                        }
                        let kept = before
                            .map(|b| b[pixel])
                            .filter(|&b| comparable(b, map) && b.light() == map.light());
                        if kept.is_none() {
                            *pending = [0; 2];
                        }
                        let held = kept.is_some_and(|b| {
                            b.to_start.abs_diff(map.to_start) <= 1
                                && b.to_end.abs_diff(map.to_end) <= 1
                        });
                        let source = if held {
                            Some(Source::own(pixel))
                        } else {
                            carried_from(planes, map, (column, row), &mut levels.moved)
                        };
                        let level = if let Some(source) = source {
                            *track = Track::taken(carried, source);
                            Some(levels.of_in_row(luminance, now, map, column, row))
                        } else {
                            levels.skip_in_row(column);
                            None
                        };
                        let in_place = kept.is_some_and(|before| ends_stay(before, map));
                        let unknown_step = source.is_some() && track.step() == UNKNOWN_STEP;
                        has_unknown |= unknown_step;
                        if !unknown_step {
                            let _ = follow(
                                track,
                                level,
                                in_place,
                                critical,
                                peer_watch,
                                &mut follow_diverged,
                                (number, oldest),
                            );
                        }
                        any_unsettled |= track.level == NO_LEVEL;
                        local_present += 1;
                        if let Some(before_px) = kept {
                            let direction = map.primary();
                            let along = DIRECTIONS[direction].along();
                            let at = |steps: isize| {
                                step(column, row, along, steps, width, height)
                                    .map(|(c, r)| r * width + c)
                            };
                            let left_behind = |steps: isize| {
                                at(steps).is_some_and(|other| {
                                    before.is_some_and(|b| {
                                        turned_across(b[other], now[other], direction)
                                    })
                                })
                            };
                            see_moves(map, before_px, left_behind, tile_seen);
                            if *pending != UNKNOWN_PENDING
                                && (*pending != [0; 2]
                                    || before_px.to_start != map.to_start
                                    || before_px.to_end != map.to_end)
                            {
                                let outside = |steps: isize| {
                                    at(steps).is_none_or(|other| now[other].pairs == 0)
                                };
                                let _ = stripe_move(before_px, map, pending, outside);
                            }
                        }
                    }
                    *tile_present += local_present;
                    continue;
                }
                let tile = counters.of_tile(own);
                for column in x0..x1 {
                    let pending = &mut pending_row[column];
                    let track = &mut tracks_row[column];
                    let pixel = row_base + column;
                    let map = now[pixel];
                    if map.pairs == 0 {
                        *pending = [0; 2];
                        *track = Track::default();
                        levels.skip_in_row(column);
                        continue;
                    }
                    let before_px_opt = before.map(|before| before[pixel]);
                    let kept = before_px_opt
                        .filter(|&before| comparable(before, map) && before.light() == map.light());
                    if kept.is_none() {
                        *pending = [0; 2];
                    }
                    // The pixel kept its stripe: both ends within a sample of where they were.
                    let held = kept.is_some_and(|before| {
                        before.to_start.abs_diff(map.to_start) <= 1
                            && before.to_end.abs_diff(map.to_end) <= 1
                    });
                    let source = if held {
                        Some(Source::own(pixel))
                    } else {
                        carried_from(planes, map, (column, row), &mut levels.moved)
                    };
                    let level = if let Some(source) = source {
                        *track = Track::taken(carried, source);
                        Some(levels.of_in_row(luminance, now, map, column, row))
                    } else {
                        levels.skip_in_row(column);
                        None
                    };
                    let in_place = kept.is_some_and(|before| ends_stay(before, map));
                    let unknown_step = source.is_some() && track.step() == UNKNOWN_STEP;
                    has_unknown |= unknown_step;
                    let pulsed = unknown_step
                        || follow_from(
                            planes,
                            map,
                            (column, row),
                            source,
                            track,
                            level,
                            in_place,
                            &mut levels.kept,
                            peer_watch,
                            &mut follow_diverged,
                            (number, oldest),
                        );
                    any_unsettled |= track.level == NO_LEVEL;
                    local_present += 1;
                    let direction = map.primary();
                    let at = |steps: isize| {
                        if direction == 0 {
                            column
                                .checked_add_signed(steps)
                                .filter(|&c| c < width)
                                .map(|c| row_base + c)
                        } else {
                            step(
                                column,
                                row,
                                DIRECTIONS[direction].along(),
                                steps,
                                width,
                                height,
                            )
                            .map(|(c, r)| r * width + c)
                        }
                    };
                    if let Some(before_px) = kept {
                        let left_behind = |steps: isize| {
                            at(steps).is_some_and(|other| {
                                before.is_some_and(|before| {
                                    turned_across(before[other], now[other], direction)
                                })
                            })
                        };
                        see_moves(map, before_px, left_behind, tile_seen);
                    }
                    local_endless +=
                        u32::from(map.to_start == OUT_OF_REACH && map.to_end == OUT_OF_REACH);
                    if let Some((last, gap_from)) = last_and_gap
                        && before_px_opt.is_some_and(|b| b.pairs == 0)
                    {
                        let l = last[pixel];
                        if l != 0 && l + 1 >= gap_from {
                            tile[RETURNED] += 1;
                        }
                    }
                    if pulsed {
                        tile[PULSED] += pulse_weight(map);
                    }
                    if let Some(before) = kept {
                        let outside =
                            |steps: isize| at(steps).is_none_or(|other| now[other].pairs == 0);
                        let side =
                            |back: bool| direction + if back { MOVED_BACK } else { MOVED_FORWARD };
                        if *pending == UNKNOWN_PENDING {
                            if before.to_start != map.to_start
                                || before.to_end != map.to_end
                                || outside(-steps(map.to_start) - 1)
                                || outside(steps(map.to_end) + 1)
                            {
                                tile[MOVED_FORWARD + direction] += 1;
                            }
                            continue;
                        }
                        if *pending != [0; 2]
                            || before.to_start != map.to_start
                            || before.to_end != map.to_end
                        {
                            match stripe_move(before, map, pending, outside) {
                                Some(StripeMove::BothEnds { back }) => {
                                    tile[side(back)] += 1;
                                    tile[BOTH_ENDS] += 1;
                                }
                                Some(StripeMove::OneEnd { back }) => tile[side(back)] += 1,
                                Some(StripeMove::Resized) => tile[RESIZED] += 1,
                                None => {}
                            }
                        }
                        continue;
                    }
                    let Some((direction, back, forward, deep)) =
                        before_px_opt.and_then(|before| flip(before, map))
                    else {
                        continue;
                    };
                    tile[FLIP] += 1;
                    tile[DEEP] += u32::from(deep);
                    tile[BACK + direction] += u32::from(back);
                    tile[FORWARD + direction] += u32::from(forward);
                }
                *tile_present += local_present;
                tile_seen.read[ENDLESS] += local_endless;
            }
            continue;
        }
        if !now[row_base..row_base + width].iter().any(|m| m.pairs != 0) {
            if pending_dirty {
                pending_row.fill([0; 2]);
            }
            if tracks_dirty {
                tracks_row.fill(Track::default());
            }
            levels.skip_row(row);
            continue;
        }
        for (column, (pending, track)) in pending_row.iter_mut().zip(tracks_row).enumerate() {
            let pixel = row_base + column;
            let map = now[pixel];
            if map.pairs == 0 {
                *pending = [0; 2];
                *track = Track::default();
                levels.skip(column, row);
                continue;
            }
            let before_px_opt = before.map(|before| before[pixel]);
            let kept = before_px_opt
                .filter(|&before| comparable(before, map) && before.light() == map.light());
            if kept.is_none() {
                *pending = [0; 2];
            }
            // The pixel kept its stripe: both ends within a sample of where they were.
            let held = kept.is_some_and(|before| {
                before.to_start.abs_diff(map.to_start) <= 1
                    && before.to_end.abs_diff(map.to_end) <= 1
            });
            let source = if held {
                Some(Source::own(pixel))
            } else {
                carried_from(planes, map, (column, row), &mut levels.moved)
            };
            let level = if let Some(source) = source {
                *track = Track::taken(carried, source);
                Some(levels.of(luminance, now, map, column, row))
            } else {
                levels.skip(column, row);
                None
            };
            // A missing correspondence resets the level. Until then, an
            // unknown track can pulse on every observation.
            let in_place = kept.is_some_and(|before| ends_stay(before, map));
            let unknown_step = source.is_some() && track.step() == UNKNOWN_STEP;
            has_unknown |= unknown_step;
            let pulsed = unknown_step
                || follow_from(
                    planes,
                    map,
                    (column, row),
                    source,
                    track,
                    level,
                    in_place,
                    &mut levels.kept,
                    peer_watch,
                    &mut follow_diverged,
                    (number, oldest),
                );
            any_unsettled |= track.level == NO_LEVEL;
            let own = row_tile + tile_of.column[column];
            *present.of_tile(own) += 1;
            let direction = map.primary();
            let along = DIRECTIONS[direction].along();
            let beside = |steps: isize| step(column, row, along, steps, width, height);
            let at = |steps: isize| beside(steps).map(|(column, row)| row * width + column);
            let left_behind = |steps: isize| {
                at(steps).is_some_and(|other| {
                    before.is_some_and(|before| turned_across(before[other], now[other], direction))
                })
            };
            if skip_window_counters {
                if let Some(before_px) = kept {
                    see_moves(map, before_px, left_behind, seen.of_tile(own));
                    if *pending != UNKNOWN_PENDING
                        && (*pending != [0; 2]
                            || before_px.to_start != map.to_start
                            || before_px.to_end != map.to_end)
                    {
                        let outside =
                            |steps: isize| at(steps).is_none_or(|other| now[other].pairs == 0);
                        let _ = stripe_move(before_px, map, pending, outside);
                    }
                }
                continue;
            }
            see(map, kept, left_behind, seen.of_tile(own));
            let tile = counters.of_tile(own);
            if let Some((last, gap_from)) = last_and_gap
                && before_px_opt.is_some_and(|b| b.pairs == 0)
            {
                let l = last[pixel];
                if l != 0 && l + 1 >= gap_from {
                    tile[RETURNED] += 1;
                }
            }
            if pulsed {
                tile[PULSED] += pulse_weight(map);
            }
            if let Some(before) = kept {
                let outside = |steps: isize| at(steps).is_none_or(|other| now[other].pairs == 0);
                let side = |back: bool| direction + if back { MOVED_BACK } else { MOVED_FORWARD };
                if *pending == UNKNOWN_PENDING {
                    // With both ends unchanged, only the outside test can
                    // finish a pending move. Include every possible move.

                    if before.to_start != map.to_start
                        || before.to_end != map.to_end
                        || outside(-steps(map.to_start) - 1)
                        || outside(steps(map.to_end) + 1)
                    {
                        tile[MOVED_FORWARD + direction] += 1;
                    }
                    continue;
                }
                if *pending != [0; 2]
                    || before.to_start != map.to_start
                    || before.to_end != map.to_end
                {
                    match stripe_move(before, map, pending, outside) {
                        Some(StripeMove::BothEnds { back }) => {
                            tile[side(back)] += 1;
                            tile[BOTH_ENDS] += 1;
                        }
                        Some(StripeMove::OneEnd { back }) => tile[side(back)] += 1,
                        Some(StripeMove::Resized) => tile[RESIZED] += 1,
                        None => {}
                    }
                }
                continue;
            }
            let Some((direction, back, forward, deep)) =
                before_px_opt.and_then(|before| flip(before, map))
            else {
                continue;
            };
            tile[FLIP] += 1;
            tile[DEEP] += u32::from(deep);
            tile[BACK + direction] += u32::from(back);
            tile[FORWARD + direction] += u32::from(forward);
        }
    }
    CountBandFlags {
        has_data: true,
        any_unsettled,
        wrote_dirty: true,
        peer_diverge: follow_diverged || levels.any_peer_diverge(),
        has_unknown,
    }
}

/// Count edge moves for a pixel that kept its polarity and primary direction.
#[inline]
fn see_moves(
    map: MapPixel,
    before: MapPixel,
    left_behind: impl Fn(isize) -> bool,
    seen: &mut Seen,
) {
    let direction = map.primary();
    if before.to_start == 0 && map.to_start != 0 {
        seen.moves[edge_move(direction, map.light(), false)] += 1;
    } else if arrived(before.to_start, map.to_start) && left_behind(-steps(before.to_start) - 1) {
        seen.moves[edge_move(direction, map.light(), true)] += 1;
    }
    if before.to_end == 0 && map.to_end != 0 {
        seen.moves[edge_move(direction, !map.light(), true)] += 1;
    } else if arrived(before.to_end, map.to_end) && left_behind(steps(before.to_end) + 1) {
        seen.moves[edge_move(direction, !map.light(), false)] += 1;
    }
}

/// Count edge moves and unreachable stripe ends without reading temporal marks.
/// `kept` is the prior entry with matching polarity and direction. An edge leaving
/// a pixel counts there; an arriving edge counts only when the pixel it left turned
/// across the scanner line, so each move counts once. `left_behind` checks that case.
fn see(
    map: MapPixel,
    kept: Option<MapPixel>,
    left_behind: impl Fn(isize) -> bool,
    seen: &mut Seen,
) {
    if let Some(before) = kept {
        see_moves(map, before, left_behind, seen);
    }
    seen.read[ENDLESS] += u32::from(map.to_start == OUT_OF_REACH && map.to_end == OUT_OF_REACH);
}

/// Read the two stripe ends and the sample past each, where either side can count an edge.
fn endpoint_marks(map: MapPixel, marks: Marks<'_>, tile_at: impl Fn(isize) -> Option<usize>) -> u8 {
    if marks.any == 0 {
        return 0;
    }
    let start = (map.to_start != OUT_OF_REACH).then(|| -steps(map.to_start));
    let end = (map.to_end != OUT_OF_REACH).then(|| steps(map.to_end));
    [
        start,
        start.map(|start| start - 1),
        end,
        end.map(|end| end + 1),
    ]
    .into_iter()
    .flatten()
    .filter_map(tile_at)
    .fold(0, |read, tile| read | marks.at(tile, map.primary()))
}

/// Reuses endpoint marks only within one row of one completed-frame read.
#[derive(Default)]
struct RowEndpointMarks {
    last: Option<((usize, usize), u8)>,
}

impl RowEndpointMarks {
    fn read(
        &mut self,
        column: usize,
        width: usize,
        map: MapPixel,
        read: impl FnOnce() -> u8,
    ) -> u8 {
        let ends = if map.pairs != 0
            && DIRECTIONS[map.primary()] == super::scan::Direction::Rows
            && map.to_start != OUT_OF_REACH
            && map.to_end != OUT_OF_REACH
        {
            column.checked_sub(usize::from(map.to_start)).zip(
                column
                    .checked_add(usize::from(map.to_end))
                    .filter(|&end| end < width),
            )
        } else {
            None
        };
        // Equal endpoints read the same four coordinates under this row's immutable marks.
        if let (Some(ends), Some((previous, marked))) = (ends, self.last)
            && ends == previous
        {
            return marked;
        }
        let marked = read();
        self.last = ends.map(|ends| (ends, marked));
        marked
    }
}

/// Whether an end of a stripe moved onto a pixel that kept its polarity: it was `before` samples
/// away, in reach, and is `now` 0.
fn arrived(before: u16, now: u16) -> bool {
    before != 0 && before != OUT_OF_REACH && now == 0
}

/// The edges of `moves` as a [`Flow`]. A flow counts both kinds together, so the window keeps
/// only these.
fn flow_of(moves: &Moves) -> Flow {
    let mut flow = [0; FLOW_MOVES];
    for direction in 0..DIRECTIONS.len() {
        for forward in [false, true] {
            flow[flow_move(direction, forward)] = moves[edge_move(direction, false, forward)]
                + moves[edge_move(direction, true, forward)];
        }
    }
    flow
}

/// The entry of a [`Flow`] for the edges that moved forward along `direction`, or back.
fn flow_move(direction: usize, forward: bool) -> usize {
    WAYS * direction + usize::from(forward)
}

/// Whether the edges of `flow` went one way along the direction that holds the most of them:
/// they agree, and at most [`AGAINST_SHARE`] as many moved against the way as with it.
fn went_one_way(flow: &Flow) -> bool {
    let direction = first_largest(|direction| {
        flow[flow_move(direction, false)] + flow[flow_move(direction, true)]
    });
    flow_way(flow, direction).is_some()
}

/// The way the edges of `flow` went along `direction`, 1 forward and -1 back: they agree, and at
/// most [`AGAINST_SHARE`] as many moved against the way as with it.
fn flow_way(flow: &Flow, direction: usize) -> Option<i8> {
    let (back, forward) = (
        flow[flow_move(direction, false)],
        flow[flow_move(direction, true)],
    );
    agreed_way(u64::from(back), u64::from(forward))
        .filter(|_| at_most(back.min(forward), AGAINST_SHARE, back.max(forward)))
}

/// The way the edges of one sense agree on, 1 for forward and -1 for back, when `forward` of
/// them moved forward and `back` of them back, see [`AGREED_SQUARE`].
fn agreed_way(back: u64, forward: u64) -> Option<i8> {
    let difference = back.abs_diff(forward);
    (difference * difference > AGREED_SQUARE * (back + forward)).then_some(if forward > back {
        1
    } else {
        -1
    })
}

/// Adds the counters of `new` to `sum`.
fn add_counters(sum: &mut Counters, new: &Counters) {
    for (sum, new) in sum.iter_mut().zip(new) {
        *sum += new;
    }
}

/// One frame of the window: its number and what its pixels counted per tile.
#[derive(Clone, Debug, Default)]
struct WindowFrame {
    number: u32,
    counters: Vec<Counters>,
    /// Per tile, the edges of its neighbourhood that moved at the frame, then its own.
    flows: Vec<[Flow; 2]>,
}

/// The edges that moved, by [`edge_move`].
type Moves = [u32; EDGE_MOVES];

/// The edges that moved back and forward along each direction, rising and falling together, by
/// [`flow_move`].
type Flow = [u32; FLOW_MOVES];

/// The way of the falling and of the rising edges, per direction.
type Ways = [[i8; KINDS]; DIRECTIONS.len()];

/// The actual vote selection, independent of aggregate window marks.
#[derive(Clone, Copy, Debug, Default)]
struct Observation {
    at: u32,
    way: i8,
}

/// The earlier observation remains attached to the retained turn's kind and scope.
#[derive(Clone, Copy, Debug, Default)]
struct RetainedTurn {
    at: u32,
    earlier: u32,
    kind: usize,
}

/// Whether the candidate stripe's two endpoints match, expressed relative to the
/// source stripe's endpoints in scan-line samples.
#[inline]
fn matching_ends(source: MapPixel, candidate: MapPixel, start: i32, end: i32) -> bool {
    (start.abs() <= 1 && end.abs() <= 1)
        || (start == end
            && start.abs() == i32::from(PULSE_SHIFT)
            && u64::from(source.period().min(candidate.period()))
                * (PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS))
                > 2 * u64::from(PULSE_SHIFT.unsigned_abs()) * DIRECTIONS[source.primary()].step())
}

/// A unique complete stripe interval reachable within the existing carry distance.
/// Repeated samples of one interval count once. Its endpoints can lie outside the vote tile.
/// Returns `(x, y, index)` of the matched pixel in `other`.
#[inline]
fn counterpart(
    map: MapPixel,
    point: (usize, usize),
    other: &[MapPixel],
    width: usize,
    height: usize,
) -> Option<(usize, usize, usize)> {
    if map.pairs == 0
        || map.period() == 0
        || map.to_start == OUT_OF_REACH
        || map.to_end == OUT_OF_REACH
    {
        return None;
    }
    let direction = DIRECTIONS[map.primary()];
    let (across, down) = direction.along();
    let mut found: Option<(i32, i32, usize, usize, usize)> = None;
    for shift in -PULSE_SHIFT..=PULSE_SHIFT {
        let steps = isize::from(shift);
        let Some(x) = point
            .0
            .checked_add_signed(across * steps)
            .filter(|&x| x < width)
        else {
            continue;
        };
        let Some(y) = point
            .1
            .checked_add_signed(down * steps)
            .filter(|&y| y < height)
        else {
            continue;
        };
        let idx = y * width + x;
        let next = other[idx];
        if !comparable(map, next)
            || next.period() == 0
            || next.light() != map.light()
            || next.to_start == OUT_OF_REACH
            || next.to_end == OUT_OF_REACH
        {
            continue;
        }
        let start = i32::from(shift) - i32::from(next.to_start);
        let end = i32::from(shift) + i32::from(next.to_end);
        let d0 = start + i32::from(map.to_start);
        let d1 = end - i32::from(map.to_end);
        if !matching_ends(map, next, d0, d1) {
            continue;
        }
        // All admitted intervals contain the middle sample of a stripe of at least five
        // samples. They therefore name one interval on this line.
        if map.stripe_width() >= UNIQUE_SPAN {
            return Some((x, y, idx));
        }
        if let Some((old_start, old_end, _, _, _)) = found {
            if (old_start, old_end) != (start, end) {
                return None;
            }
        } else {
            found = Some((start, end, x, y, idx));
        }
    }
    found.map(|(_, _, x, y, idx)| (x, y, idx))
}

#[inline]
fn corresponds(
    map: MapPixel,
    point: (usize, usize),
    origin: &[MapPixel],
    other: &[MapPixel],
    width: usize,
    height: usize,
) -> bool {
    let now = other[point.1 * width + point.0];
    if map == now
        && map.pairs > 0
        && map.period() > 0
        && map.to_start != OUT_OF_REACH
        && map.to_end != OUT_OF_REACH
        && (map.to_start | map.to_end) != 0
    {
        return true;
    }
    if comparable(map, now)
        && map.period() > 0
        && now.period() > 0
        && map.to_start != OUT_OF_REACH
        && map.to_end != OUT_OF_REACH
        && now.to_start != OUT_OF_REACH
        && now.to_end != OUT_OF_REACH
    {
        let same_polarity = map.light() == now.light();
        let start = i32::from(map.to_start) - i32::from(now.to_start);
        let end = i32::from(now.to_end) - i32::from(map.to_end);
        let matches = same_polarity && matching_ends(map, now, start, end);
        // Every reachable position lies on this candidate's stripe. Its width also
        // makes the reverse match unique whenever this candidate matches.
        if i32::from(now.to_start.min(now.to_end)) >= i32::from(PULSE_SHIFT) {
            return matches;
        }
        if matches {
            // At identical endpoints another same-polarity interval would need an
            // intervening opposite sample. Only a one-sample stripe can be ambiguous.
            if start == 0 && end == 0 && map.stripe_width() > 0 {
                return true;
            }
            if map.stripe_width() >= UNIQUE_SPAN && now.stripe_width() >= UNIQUE_SPAN {
                return true;
            }
        }
    }
    let Some((tx, ty, target)) = counterpart(map, point, other, width, height) else {
        return false;
    };
    // The matching bounds are symmetric. The source pixel therefore matches in
    // reverse, and a wide target has at most one distinct matching interval.
    if other[target].stripe_width() >= UNIQUE_SPAN {
        return true;
    }
    let Some((bx, by, back)) = counterpart(other[target], (tx, ty), origin, width, height) else {
        return false;
    };
    let source = origin[back];
    if source.stripe_width() != map.stripe_width() {
        return false;
    }
    let direction = DIRECTIONS[map.primary()];
    let along = direction.along();
    let start = step(point.0, point.1, along, -steps(map.to_start), width, height);
    let back_start = step(bx, by, along, -steps(source.to_start), width, height);
    start.is_some() && start == back_start
}

/// What a tile keeps of the way its edges went over the window, to read the turns that no single
/// frame shows.
#[derive(Clone, Copy, Debug, Default)]
struct WindowWays {
    /// Per direction, the way its edges last went over the window, as [`flow_way`] reads it: 1
    /// forward, -1 back, 0 for none since the tile last held no pattern pixel.
    way: [i8; DIRECTIONS.len()],
    /// Per direction, the frame at which the edges of one frame last turned, 0 for never, and
    /// the way they turned to.
    frame_turn: [(u32, i8); DIRECTIONS.len()],
    /// The frame at which the tile last held no pattern pixel, 0 for never. The window's ways
    /// count once the window holds no frame from before it.
    forgot: u32,
}

/// The counters of the frames of the last 0.5 s and their sums, per tile, and what the edges of
/// each tile did so far.
#[expect(
    clippy::struct_excessive_bools,
    reason = "tracks four independent per-window frame/track state flags"
)]
#[derive(Clone, Debug)]
pub(crate) struct MotionWindow {
    uncertain_from: Option<u32>,
    tiles: Tiles,
    /// The frames in the window, oldest first.
    frames: VecDeque<WindowFrame>,
    sums: Vec<Counters>,
    /// The pattern pixels per tile at the newest frame.
    present: Vec<u32>,
    /// What the pixels of each tile saw and read at the newest frame.
    seen: Vec<Seen>,
    /// Per tile, the sums of `seen` over the tile and its neighbours inside the frame.
    around: Vec<Seen>,
    /// Horizontal scratch for separable [`Self::sum_around`].
    horiz_around: Vec<Seen>,
    /// Vertical column accumulator scratch for separable [`Self::sum_around`].
    col_acc_around: Vec<Seen>,
    /// Whether the previous frame already settled `present`, `tracks`, `pending`,
    /// and `seen.read[ENDLESS]` for a repeated frame (`before == now`, no returned pixels).
    repeat_settled: bool,
    /// Whether at least one frame has been pushed to this window.
    has_pushed: bool,
    /// Whether any pattern pixel ended the previous non-repeat frame with `track.level == NO_LEVEL`.
    any_unsettled_tracks: bool,
    /// Per tile, the edges that moved over the frames of the window: first those of its
    /// neighbourhood, then its own.
    moved: Vec<[Flow; 2]>,
    /// Frames that left the window, for reuse.
    spare: Vec<WindowFrame>,
    /// Per pixel, how far its stripe's ends moved since its last stripe move.
    pending: Vec<Pending>,
    /// Per-band dirty bitmask for `pending` (bit `b` set iff band `b` may contain non-zero entries).
    band_pending_dirty: [u64; 2],
    /// Per pixel, what it follows of its stripe's level.
    tracks: Vec<Track>,
    /// True iff at least one pixel in `tracks` currently holds `UNKNOWN_STEP`.
    has_unknown_tracks: bool,
    /// Per-band dirty bitmask for `tracks` (bit `b` set iff band `b` may contain non-default entries).
    band_tracks_dirty: [u64; 2],
    /// Optional per-tile roles matching `tracks` (every `TileRole::Dropped` tile is guaranteed to
    /// contain only `Track::default()`), ping-ponged with [`SpareTracks`].
    tracks_roles: Option<Vec<TileRole>>,
    /// Per tile and direction, the way the rising and the falling edges of its neighbourhood
    /// last agreed on along that direction: 1 forward, -1 back, 0 for none since the tile last
    /// held no pattern pixel.
    way: Vec<Ways>,
    /// Per tile, the ways its edges went over the window.
    window_ways: Vec<WindowWays>,
    /// Per tile, the frame at which its edges last turned and last agreed on a way over the
    /// window, by [`TURNED`] and [`AGREED`]; 0 for never.
    marked: Vec<[u32; MARKS]>,
    observations: Vec<[[[Observation; KINDS]; SCOPES]; DIRECTIONS.len()]>,
    retained: Vec<[[RetainedTurn; SCOPES]; DIRECTIONS.len()]>,
    extended_turns: Vec<u8>,
    /// Per-tile bitmask of tiles whose `extended_turns[tile]` is currently non-zero.
    extended_turns_mask: Vec<u64>,
    /// Per tile, what the pixels of the newest frame read from it, see [`readable`].
    readable: Vec<u8>,
    /// The tile of each pixel of the frame.
    tile_of: TileOf,
    /// Reusable per-band tallies kept across frames.
    band_scratch: Vec<OfBand>,
    /// Reusable support-needed bitmasks, combined tile masks, and per-band support scratch.
    support_needed: Vec<u8>,
    support_tiles_mask: Vec<u64>,
    support_masks: Vec<support::Mask>,
    support_band_scratch: Vec<BandTiles<support::Mask>>,
    /// Outcome of optional peer critical-difference watching on the most recent push.
    last_peer_diverge: MotionPeerDiverge,
}

impl MotionWindow {
    /// A window for frames of `pixels` pixels in rows of `width`, with the tiles `tiles`.
    pub(crate) fn new(tiles: Tiles, width: usize, pixels: usize) -> Self {
        Self {
            tiles,
            uncertain_from: None,
            frames: VecDeque::new(),
            sums: vec![[0; COUNTERS]; tiles.count()],
            present: vec![0; tiles.count()],
            seen: vec![Seen::default(); tiles.count()],
            around: Vec::with_capacity(tiles.count()),
            horiz_around: vec![Seen::default(); tiles.count()],
            col_acc_around: vec![Seen::default(); tiles.columns],
            repeat_settled: false,
            has_pushed: false,
            any_unsettled_tracks: false,
            moved: vec![[[0; FLOW_MOVES]; 2]; tiles.count()],
            spare: Vec::new(),
            pending: vec![[0; 2]; pixels],
            band_pending_dirty: [0; 2],
            tracks: vec![Track::default(); pixels],
            has_unknown_tracks: false,
            band_tracks_dirty: [0; 2],
            tracks_roles: Some(vec![TileRole::Dropped; tiles.count()]),
            way: vec![[[0; KINDS]; DIRECTIONS.len()]; tiles.count()],
            window_ways: vec![WindowWays::default(); tiles.count()],
            marked: vec![[0; MARKS]; tiles.count()],
            observations: vec![
                [[[Observation::default(); KINDS]; SCOPES]; DIRECTIONS.len()];
                tiles.count()
            ],
            retained: vec![[[RetainedTurn::default(); SCOPES]; DIRECTIONS.len()]; tiles.count()],
            extended_turns: vec![0; tiles.count()],
            extended_turns_mask: vec![0; tiles.count().div_ceil(64)],
            readable: Vec::with_capacity(tiles.count()),
            tile_of: TileOf::new(tiles, width, pixels / width),
            band_scratch: Vec::new(),
            support_needed: Vec::new(),
            support_tiles_mask: vec![0; tiles.count().div_ceil(64)],
            support_masks: Vec::new(),
            support_band_scratch: Vec::new(),
            last_peer_diverge: MotionPeerDiverge::None,
        }
    }

    pub(crate) const fn last_peer_diverge(&self) -> &MotionPeerDiverge {
        &self.last_peer_diverge
    }

    /// Returns whether this motion window and `other` are both completely quiet and expired
    /// relative to `oldest` (`WINDOW`) before frame `number`, with identical empty-gap metadata
    /// so motion sharing can re-sync.
    pub(crate) fn can_resync_with(&self, other: &Self, oldest: u32, number: u32) -> bool {
        let mark_expired = |m: &[u32; MARKS]| {
            (0..MARKS).all(|kind| {
                if kind == AGREED {
                    m[kind] < number
                } else {
                    m[kind] < oldest
                }
            })
        };
        self.uncertain_from == other.uncertain_from
            && self.has_pushed == other.has_pushed
            && self.repeat_settled == other.repeat_settled
            && !self.any_unsettled_tracks
            && !other.any_unsettled_tracks
            && self.band_pending_dirty == [0; 2]
            && other.band_pending_dirty == [0; 2]
            && self.band_tracks_dirty == [0; 2]
            && other.band_tracks_dirty == [0; 2]
            && self.sums.iter().all(|s| *s == [0; COUNTERS])
            && other.sums.iter().all(|s| *s == [0; COUNTERS])
            && self.moved.iter().all(|m| *m == [[0; FLOW_MOVES]; 2])
            && other.moved.iter().all(|m| *m == [[0; FLOW_MOVES]; 2])
            && self.marked.iter().all(mark_expired)
            && other.marked.iter().all(mark_expired)
            && self
                .way
                .iter()
                .all(|w| *w == [[0; KINDS]; DIRECTIONS.len()])
            && other
                .way
                .iter()
                .all(|w| *w == [[0; KINDS]; DIRECTIONS.len()])
            && self.extended_turns == other.extended_turns
            && self.window_ways.len() == other.window_ways.len()
            && self
                .window_ways
                .iter()
                .zip(&other.window_ways)
                .all(|(a, b)| {
                    a.way == [0; DIRECTIONS.len()]
                        && b.way == [0; DIRECTIONS.len()]
                        && a.forgot == b.forgot
                        && a.frame_turn.iter().all(|&(at, _)| at < oldest)
                        && b.frame_turn.iter().all(|&(at, _)| at < oldest)
                })
            && !self.has_active_support()
            && !other.has_active_support()
    }

    fn has_active_support(&self) -> bool {
        self.support_tiles_mask.iter().any(|&w| w != 0)
    }

    #[inline]
    fn set_support_tile_bit(&mut self, tile: usize) {
        self.support_tiles_mask[tile >> 6] |= 1_u64 << (tile & 63);
    }

    #[inline]
    fn clear_support_tile_bit(&mut self, tile: usize) {
        self.support_tiles_mask[tile >> 6] &= !(1_u64 << (tile & 63));
    }

    pub(crate) fn counts(&self) -> &[u32] {
        &self.present
    }

    // Carry the unknown marker through every possible predecessor. A nonempty
    // level keeps a repeat from settling the track before correspondence ends.
    pub(crate) fn mark_earlier_tracks(&mut self) {
        self.tracks.fill(Track::stepped(0, UNKNOWN_STEP, false));
        self.has_unknown_tracks = !self.tracks.is_empty();
        self.band_tracks_dirty = [!0; 2];
        self.tracks_roles = None;
    }

    pub(crate) fn tracks_replaced(&self) -> bool {
        debug_assert_eq!(
            !self.has_unknown_tracks,
            self.tracks.iter().all(|t| t.step() != UNKNOWN_STEP)
        );
        !self.has_unknown_tracks
    }

    pub(crate) fn uncertain(tiles: Tiles, width: usize, pixels: usize, at: u32) -> Self {
        let mut w = Self::new(tiles, width, pixels);
        w.uncertain_from = Some(at);
        w.pending.fill(UNKNOWN_PENDING);
        w.band_pending_dirty = [!0; 2];
        w.tracks.fill(Track::stepped(NO_LEVEL, UNKNOWN_STEP, false));
        w.has_unknown_tracks = !w.tracks.is_empty();
        w.band_tracks_dirty = [!0; 2];
        w.tracks_roles = None;
        w.way.fill([[UNKNOWN_WAY; KINDS]; DIRECTIONS.len()]);
        for ways in &mut w.window_ways {
            ways.way.fill(UNKNOWN_WAY);
        }
        w.observations.fill(
            [[[Observation {
                at,
                way: UNKNOWN_WAY,
            }; KINDS]; SCOPES]; DIRECTIONS.len()],
        );
        if at != 0 {
            for tile in 0..tiles.count() {
                w.set_support_tile_bit(tile);
            }
        }
        w
    }

    // Overcount all uncertain pulses and moves. Ignoring stillness counts
    // every return. If even the sum of moves and flips is too small for a
    // turn, their direction and the number of resizes are immaterial.
    pub(crate) fn stationary_upper(&self, tile: usize) -> bool {
        let n = self.present[tile];
        let sums = &self.sums[tile];
        let moves: u32 = (0..DIRECTIONS.len())
            .map(|d| sums[MOVED_BACK + d] + sums[MOVED_FORWARD + d])
            .sum();
        n > 0
            && !at_least(sums[FLIP] + moves, MOVED_SHARE, n)
            && !at_least(sums[RETURNED] + sums[PULSED], RETURNED_SHARE, n)
            && [ENDLESS, TURNED, PULSING]
                .iter()
                .all(|&k| !at_least(self.seen[tile].read[k], READ_SHARE, n))
    }

    /// Starts after `empty` frames without a mapped pattern pixel. Every earlier count is
    /// zero and every tile last forgot its directions at frame `empty`.
    pub(crate) fn after_empty_frames(
        tiles: Tiles,
        width: usize,
        pixels: usize,
        empty: u32,
    ) -> Self {
        let mut window = Self::new(tiles, width, pixels);
        for ways in &mut window.window_ways {
            ways.forgot = empty;
        }
        window
    }

    /// Counts the flips of frame `number`, whose planes are `planes`, against the frame before,
    /// and drops the frames older than `oldest` from the window. The pixels are counted on the
    /// threads of `bands`, and the counts of the bands add up in the order of the bands, so the
    /// result is the same on any number of threads.
    #[cfg(test)]
    pub(crate) fn push(&mut self, number: u32, planes: Planes<'_>, oldest: u32, bands: &Bands) {
        self.push_with_turn_memory(number, planes, oldest, oldest, bands);
    }

    /// [`Self::push`] with the turn memory from frame `turn_from`.
    #[cfg(test)]
    pub(crate) fn push_with_turn_memory(
        &mut self,
        number: u32,
        planes: Planes<'_>,
        oldest: u32,
        turn_from: u32,
        bands: &Bands,
    ) {
        let spare = &mut SpareTracks::default();
        self.push_sharing_tracks(number, planes, oldest, turn_from, bands, spare);
    }

    /// Does what `push` does, with the turn memory from frame `turn_from`. The new tracks go
    /// into `spare` first, which then holds the tracks of the frame before.
    #[cfg(test)]
    pub(crate) fn push_sharing_tracks(
        &mut self,
        number: u32,
        planes: Planes<'_>,
        oldest: u32,
        turn_from: u32,
        bands: &Bands,
        spare: &mut SpareTracks,
    ) {
        self.push_sharing_tracks_with_repeat(
            number, planes, false, oldest, turn_from, bands, spare, true, None,
        );
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "frame planes, repeat flag, window bounds, thread bands, shared spare tracks and active-band mask"
    )]
    pub(crate) fn push_sharing_tracks_with_repeat(
        &mut self,
        number: u32,
        planes: Planes<'_>,
        same_frame_repeat: bool,
        oldest: u32,
        turn_from: u32,
        bands: &Bands,
        spare: &mut SpareTracks,
        read_marks: bool,
        now_bands: Option<[u64; 2]>,
    ) {
        self.push_sharing_tracks_with_roles(
            number,
            planes,
            same_frame_repeat,
            oldest,
            turn_from,
            bands,
            spare,
            read_marks,
            now_bands,
            None,
            None,
        );
    }

    /// Full track-sharing push entry point accepting optional `(now_roles, before_roles)` tile
    /// masks to skip empty tiles inside active bands in [`count_band`].
    #[expect(
        clippy::too_many_arguments,
        reason = "forwards to push_sharing_tracks_with_options with full window counters"
    )]
    pub(crate) fn push_sharing_tracks_with_roles(
        &mut self,
        number: u32,
        planes: Planes<'_>,
        same_frame_repeat: bool,
        oldest: u32,
        turn_from: u32,
        bands: &Bands,
        spare: &mut SpareTracks,
        read_marks: bool,
        now_bands: Option<[u64; 2]>,
        role_hints: Option<(&[TileRole], Option<&[TileRole]>)>,
        peer_watch: Option<(u32, CriticalDifference)>,
    ) {
        self.push_sharing_tracks_with_options(
            number,
            planes,
            same_frame_repeat,
            oldest,
            turn_from,
            bands,
            spare,
            read_marks,
            false,
            now_bands,
            role_hints,
            peer_watch,
        );
    }

    /// Full track-sharing push entry point with optional `skip_window_counters` elision for
    /// far-history `history_only` frames (`num < oldest_within(next_cur, TURN_MEMORY)`).
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "frame planes, repeat flag, window bounds, thread bands, shared spare tracks, far-history counter skip, active-band mask, tile roles and optional peer watch"
    )]
    pub(crate) fn push_sharing_tracks_with_options(
        &mut self,
        number: u32,
        planes: Planes<'_>,
        same_frame_repeat: bool,
        oldest: u32,
        turn_from: u32,
        bands: &Bands,
        spare: &mut SpareTracks,
        read_marks: bool,
        skip_window_counters: bool,
        now_bands: Option<[u64; 2]>,
        role_hints: Option<(&[TileRole], Option<&[TileRole]>)>,
        peer_watch: Option<(u32, CriticalDifference)>,
    ) {
        let skip_window_counters = skip_window_counters && !read_marks;
        self.last_peer_diverge = MotionPeerDiverge::None;
        while let Some(front) = self.frames.pop_front_if(|front| front.number < oldest) {
            if !front.counters.is_empty() {
                for (sum, old) in self.sums.iter_mut().zip(&front.counters) {
                    for (sum, old) in sum.iter_mut().zip(old) {
                        *sum -= old;
                    }
                }
            }
            for (sum, old) in self.moved.iter_mut().zip(&front.flows) {
                for (sum, old) in sum.iter_mut().flatten().zip(old.iter().flatten()) {
                    *sum -= old;
                }
            }
            self.spare.push(front);
        }
        let tiles = self.tiles;
        let is_repeat = same_frame_repeat && self.has_pushed;
        let now_roles_for_support = role_hints
            .map(|(nr, _)| nr)
            .filter(|nr| nr.len() == tiles.count());
        if is_repeat && self.repeat_settled {
            // Subsequent repeats have unchanged tracks, support, counts, and flows.
        } else if is_repeat {
            // First repeat frame (`before == now`, no returned pixels, identical luminance):
            // flips, stripe moves, edge moves, and pulses are all zero; only support
            // correspondence and uninitialized (`NO_LEVEL`) pulse tracks can change.
            self.advance_support_masked(planes, true, None, role_hints, bands);
            if self.any_unsettled_tracks {
                let diverged_pixels = self.settle_repeat_tracks(planes, bands, peer_watch);
                if !diverged_pixels.is_empty() {
                    self.last_peer_diverge = MotionPeerDiverge::SettleRepeat(diverged_pixels);
                }
                self.any_unsettled_tracks = false;
            }
            self.repeat_settled = true;
        } else {
            let mut frame = self.spare.pop().unwrap_or_default();
            frame.number = number;
            frame.counters.clear();
            if !skip_window_counters {
                frame.counters.resize(self.tiles.count(), [0; COUNTERS]);
            }
            self.present.fill(0);
            self.seen.fill(Seen::default());
            let SpareTracks(tracks, spare_dirty, spare_roles_opt) = spare;
            let prev_len = tracks.len();
            if prev_len != self.tracks.len() {
                tracks.resize(self.tracks.len(), Track::default());
                *spare_dirty = [!0; 2];
                *spare_roles_opt = None;
            }
            let spare_roles = spare_roles_opt.as_ref().and_then(|(st, sr)| {
                (*st == tiles && sr.len() == tiles.count()).then_some(sr.as_slice())
            });
            let pending_dirty_mask = self.band_pending_dirty;
            let tracks_dirty_mask = *spare_dirty;
            let height = planes.now.len() / planes.width;
            let num_bands = height.div_ceil(crate::bands::BAND_ROWS);
            let skip_bands = num_bands <= 128
                && now_bands == Some([0; 2])
                && pending_dirty_mask == [0; 2]
                && tracks_dirty_mask == [0; 2];
            let any_support = self.fill_support_needed_masked(now_roles_for_support);
            let (next_dirty, any_unsettled, any_peer_diverge, any_unknown) = if skip_bands {
                if any_support {
                    self.run_support_scan_and_clear(planes, same_frame_repeat, role_hints, bands);
                }
                ([0_u64; 2], false, false, false)
            } else {
                self.band_scratch.resize_with(num_bands, OfBand::default);
                let has_pushed = self.has_pushed;
                let Self {
                    tile_of,
                    tracks: carried_tracks,
                    pending,
                    band_scratch,
                    present,
                    seen,
                    support_needed,
                    support_tiles_mask,
                    support_masks,
                    support_band_scratch,
                    observations,
                    retained,
                    ..
                } = self;
                let carried = carried_tracks.as_slice();
                let mut run_count = || {
                    let jobs: Vec<_> = bands
                        .of_mut(pending)
                        .zip(bands.of_mut(tracks.as_mut_slice()))
                        .zip(band_scratch.iter_mut())
                        .enumerate()
                        .filter_map(|(band, slices)| {
                            let band_active = match now_bands {
                                Some(mask) if band < 128 => {
                                    ((mask[band >> 6] >> (band & 63)) & 1) != 0
                                }
                                _ => true,
                            };
                            let pd = band >= 128
                                || ((pending_dirty_mask[band >> 6] >> (band & 63)) & 1) != 0;
                            let td = band >= 128
                                || ((tracks_dirty_mask[band >> 6] >> (band & 63)) & 1) != 0;
                            (band_active || pd || td).then_some((band, pd, td, slices))
                        })
                        .collect();
                    if jobs.is_empty() {
                        return ([0_u64; 2], false, false, false);
                    }
                    let band_flags = bands.run_scratch(
                        jobs,
                        || Levels::new(planes.width, height, 0, planes.critical),
                        |levels, (band, pd, td, ((pending, tracks), of_band))| {
                            (
                                band,
                                count_band(
                                    planes,
                                    band,
                                    Bands::first_row(band),
                                    now_bands,
                                    role_hints,
                                    spare_roles,
                                    has_pushed,
                                    skip_window_counters,
                                    (pd, td),
                                    (pending, tracks, carried),
                                    tiles,
                                    tile_of,
                                    (number, oldest),
                                    peer_watch,
                                    levels,
                                    of_band,
                                ),
                            )
                        },
                    );
                    let mut next_dirty = [0_u64; 2];
                    let mut any_unsettled = false;
                    let mut any_peer_diverge = false;
                    let mut any_unknown = false;
                    for (band, flags) in band_flags {
                        let (of_band_counters, of_band_present, of_band_seen) = &band_scratch[band];
                        if flags.wrote_dirty && band < 128 {
                            next_dirty[band >> 6] |= 1_u64 << (band & 63);
                        }
                        if flags.has_data {
                            if !skip_window_counters {
                                of_band_counters.add_into(&mut frame.counters, add_counters);
                            }
                            of_band_present.add_into(present, |sum, new| *sum += new);
                            of_band_seen.add_into(seen, Seen::add);
                        }
                        any_unsettled |= flags.any_unsettled;
                        any_peer_diverge |= flags.peer_diverge;
                        any_unknown |= flags.has_unknown;
                    }
                    if num_bands > 128 {
                        next_dirty = [!0; 2];
                    }
                    (next_dirty, any_unsettled, any_peer_diverge, any_unknown)
                };
                if any_support {
                    let (count_out, ()) = bands.join(run_count, || {
                        scan_and_clear_support_fields(
                            planes,
                            same_frame_repeat,
                            role_hints,
                            tiles,
                            tile_of,
                            bands,
                            support_needed,
                            support_tiles_mask,
                            support_masks,
                            support_band_scratch,
                            observations,
                            retained,
                        );
                    });
                    count_out
                } else {
                    run_count()
                }
            };
            if any_peer_diverge {
                self.last_peer_diverge = MotionPeerDiverge::CountBand;
            }
            self.band_pending_dirty = next_dirty;
            *spare_dirty = next_dirty;
            core::mem::swap(&mut self.tracks, tracks);
            self.has_unknown_tracks = any_unknown;
            core::mem::swap(&mut self.band_tracks_dirty, spare_dirty);
            let old_self_roles = self.tracks_roles.take();
            let reused_buf = spare_roles_opt.take().map(|(_, v)| v);
            *spare_roles_opt = old_self_roles.map(|r| (tiles, r));
            self.tracks_roles = if skip_bands {
                let mut v = reused_buf.unwrap_or_default();
                v.clear();
                v.resize(tiles.count(), TileRole::Dropped);
                Some(v)
            } else if let Some((now_r, _)) = role_hints.filter(|(nr, _)| nr.len() == tiles.count())
            {
                let mut v = reused_buf.unwrap_or_default();
                v.clear();
                v.extend_from_slice(now_r);
                Some(v)
            } else {
                None
            };
            if skip_bands {
                self.around.resize(self.seen.len(), Seen::default());
                self.around.fill(Seen::default());
                frame.flows.clear();
                frame.flows.resize(self.tiles.count(), [[0; FLOW_MOVES]; 2]);
            } else {
                if !skip_window_counters {
                    for (sum, new) in self.sums.iter_mut().zip(&frame.counters) {
                        add_counters(sum, new);
                    }
                }
                self.sum_around();
                frame.flows.clear();
                frame.flows.extend(
                    self.around
                        .iter()
                        .zip(&self.seen)
                        .map(|(around, alone)| [flow_of(&around.moves), flow_of(&alone.moves)]),
                );
                for (sum, new) in self.moved.iter_mut().zip(&frame.flows) {
                    for (sum, new) in sum.iter_mut().flatten().zip(new.iter().flatten()) {
                        *sum += new;
                    }
                }
            }
            self.frames.push_back(frame);
            self.any_unsettled_tracks = any_unsettled;
            self.repeat_settled = false;
            self.has_pushed = true;
        }
        self.mark_edges_with_options(number, oldest, read_marks, skip_window_counters);
        if read_marks {
            self.read_completed(
                planes,
                number,
                oldest,
                turn_from,
                bands,
                is_repeat,
                now_bands,
                now_roles_for_support,
            );
        } else {
            // The next picture must read marks even when it repeats this one.
            self.readable.clear();
        }
    }

    /// Initializes any `NO_LEVEL` pulse track on a first repeat frame in place.
    /// When `peer_watch` is `Some` and any band disagrees with the watched critical difference,
    /// returns the exact pixel indices that held `NO_LEVEL` before settling.
    fn settle_repeat_tracks(
        &mut self,
        planes: Planes<'_>,
        bands: &Bands,
        peer_watch: Option<(u32, CriticalDifference)>,
    ) -> Vec<usize> {
        let width = planes.width;
        let height = planes.now.len() / width;
        let jobs = bands
            .of(planes.now)
            .zip(bands.of_mut(&mut self.tracks))
            .enumerate()
            .collect();
        let watch_active = peer_watch.is_some();
        let track_unknown = self.has_unknown_tracks;
        let band_out = bands.run_scratch(
            jobs,
            || Levels::new(width, height, 0, planes.critical),
            |levels, (band, (map_band, track_band))| -> (bool, Vec<usize>, bool) {
                let needs_settle = map_band
                    .iter()
                    .zip(track_band.iter())
                    .any(|(map, track)| map.pairs != 0 && track.level == NO_LEVEL);
                if !needs_settle {
                    let band_unknown =
                        track_unknown && track_band.iter().any(|t| t.step() == UNKNOWN_STEP);
                    return (false, Vec::new(), band_unknown);
                }
                let first_row = Bands::first_row(band);
                levels.reset(width, height, first_row, planes.critical);
                levels.set_peer_watch(peer_watch);
                let mut touched = Vec::new();
                let mut band_unknown = false;
                for (row_offset, (map_row, track_row)) in map_band
                    .chunks_exact(width)
                    .zip(track_band.chunks_exact_mut(width))
                    .enumerate()
                {
                    let row = first_row + row_offset;
                    for (column, (&map, track)) in map_row.iter().zip(track_row).enumerate() {
                        if map.pairs != 0 && track.level == NO_LEVEL {
                            if watch_active {
                                touched.push(row * width + column);
                            }
                            let level = levels.of(planes.luminance, planes.now, map, column, row);
                            *track = Track::stepped(level, 0, false);
                        } else {
                            levels.skip(column, row);
                            if track_unknown && track.step() == UNKNOWN_STEP {
                                band_unknown = true;
                            }
                        }
                    }
                }
                if levels.any_peer_diverge() {
                    (true, touched, band_unknown)
                } else {
                    (false, Vec::new(), band_unknown)
                }
            },
        );
        if track_unknown {
            self.has_unknown_tracks = band_out.iter().any(|(_, _, u)| *u);
        }
        let mut diverged = Vec::new();
        if band_out.iter().any(|(d, _, _)| *d) {
            for (_, pixels, _) in band_out {
                diverged.extend(pixels);
            }
        }
        diverged
    }

    /// Recomputes ONLY the pulse tracks and `PULSED` tile counters/sums for the newest frame
    /// cloned from a peer whose non-repeat `count_band` diverged on `critical`. Reads exact
    /// pre-frame tracks from `carried` (the peer's `spare.0` after its swap).
    #[expect(
        clippy::too_many_lines,
        reason = "recomputes band-parallel pulse tracks and PULSED counters from carried pre-frame tracks on rare peer divergence"
    )]
    pub(crate) fn recompute_tracks_and_pulses_from_carried(
        &mut self,
        number: u32,
        planes: Planes<'_>,
        oldest: u32,
        carried_spare: &SpareTracks,
        bands: &Bands,
        now_bands: Option<[u64; 2]>,
    ) {
        let carried = &carried_spare.0;
        let Some(back) = self.frames.back_mut() else {
            return;
        };
        for (sum, cnt) in self.sums.iter_mut().zip(back.counters.iter_mut()) {
            sum[PULSED] -= cnt[PULSED];
            cnt[PULSED] = 0;
        }
        let width = planes.width;
        let height = planes.now.len() / width;
        let tiles = self.tiles;
        let tile_of = &self.tile_of;
        let jobs = bands.of_mut(&mut self.tracks).enumerate().collect();
        let results = bands.run_scratch(
            jobs,
            || Levels::new(width, height, 0, planes.critical),
            |levels, (band, track_band)| -> (BandTiles<u32>, bool, bool) {
                let first_row = Bands::first_row(band);
                let band_start = first_row * width;
                let band_empty = if let Some(mask) = now_bands
                    && band < 128
                {
                    ((mask[band >> 6] >> (band & 63)) & 1) == 0
                } else {
                    !planes.now[band_start..band_start + track_band.len()]
                        .iter()
                        .any(|m| m.pairs != 0)
                };
                if band_empty {
                    track_band.fill(Track::default());
                    return (BandTiles::default(), false, false);
                }
                let rows = track_band.len() / width;
                let mut pulsed_band = BandTiles::<u32>::new(tiles, first_row, rows);
                levels.reset(width, height, first_row, planes.critical);
                let mut any_unsettled = false;
                let mut has_unknown = false;
                let mut dummy_div = false;
                for (row, track_row) in (first_row..).zip(track_band.chunks_exact_mut(width)) {
                    let row_base = row * width;
                    if !planes.now[row_base..row_base + width]
                        .iter()
                        .any(|m| m.pairs != 0)
                    {
                        track_row.fill(Track::default());
                        levels.skip_row(row);
                        continue;
                    }
                    let row_tile = tile_of.row[row];
                    for (column, track) in track_row.iter_mut().enumerate() {
                        let pixel = row_base + column;
                        let map = planes.now[pixel];
                        if map.pairs == 0 {
                            *track = Track::default();
                            levels.skip(column, row);
                            continue;
                        }
                        let kept = planes
                            .before
                            .map(|b| b[pixel])
                            .filter(|&b| comparable(b, map) && b.light() == map.light());
                        let held = kept.is_some_and(|b| {
                            b.to_start.abs_diff(map.to_start) <= 1
                                && b.to_end.abs_diff(map.to_end) <= 1
                        });
                        let source = if held {
                            Some(Source::own(pixel))
                        } else {
                            carried_from(planes, map, (column, row), &mut levels.moved)
                        };
                        let level = if let Some(source) = source {
                            *track = Track::taken(carried, source);
                            Some(levels.of(planes.luminance, planes.now, map, column, row))
                        } else {
                            levels.skip(column, row);
                            None
                        };
                        let in_place = kept.is_some_and(|before| ends_stay(before, map));
                        let unknown_step = source.is_some() && track.step() == UNKNOWN_STEP;
                        has_unknown |= unknown_step;
                        let pulsed = unknown_step
                            || follow_from(
                                planes,
                                map,
                                (column, row),
                                source,
                                track,
                                level,
                                in_place,
                                &mut levels.kept,
                                None,
                                &mut dummy_div,
                                (number, oldest),
                            );
                        any_unsettled |= track.level == NO_LEVEL;
                        if pulsed {
                            let own = row_tile + tile_of.column[column];
                            *pulsed_band.of_tile(own) += pulse_weight(map);
                        }
                    }
                }
                (pulsed_band, any_unsettled, has_unknown)
            },
        );
        let mut any_unsettled = false;
        let mut any_unknown = false;
        let mut pulsed_totals = vec![0_u32; self.tiles.count()];
        for (pulsed_band, band_unsettled, band_unknown) in results {
            any_unsettled |= band_unsettled;
            any_unknown |= band_unknown;
            pulsed_band.add_into(&mut pulsed_totals, |dst, add| *dst += add);
        }
        for ((sum, cnt), add) in self
            .sums
            .iter_mut()
            .zip(back.counters.iter_mut())
            .zip(pulsed_totals)
        {
            cnt[PULSED] += add;
            sum[PULSED] += add;
        }
        self.any_unsettled_tracks = any_unsettled;
        self.has_unknown_tracks = any_unknown;
        self.last_peer_diverge = MotionPeerDiverge::None;
    }

    /// Re-runs [`Self::settle_repeat_tracks`] on `no_level_pixels` after cloning a peer whose
    /// first-repeat settle pass diverged on `critical`.
    pub(crate) fn resync_settle_repeat_from_pixels(
        &mut self,
        planes: Planes<'_>,
        no_level_pixels: &[usize],
        bands: &Bands,
    ) {
        for &px in no_level_pixels {
            if let Some(track) = self.tracks.get_mut(px) {
                track.level = NO_LEVEL;
            }
        }
        let _ = self.settle_repeat_tracks(planes, bands, None);
        self.last_peer_diverge = MotionPeerDiverge::None;
    }

    /// Read completed marks in private band counts. This pass cannot change tracks,
    /// pending movement, observations or retained history.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "planes, window bounds, thread pool, repeat flag, active-band mask and tile roles with interior fast path"
    )]
    fn read_completed(
        &mut self,
        planes: Planes<'_>,
        number: u32,
        oldest: u32,
        turn_from: u32,
        bands: &Bands,
        repeat: bool,
        now_bands: Option<[u64; 2]>,
        now_roles: Option<&[TileRole]>,
    ) {
        let mut changed = self.readable.is_empty();
        self.readable.resize(self.marked.len(), 0);
        for (bits, &marked) in self.readable.iter_mut().zip(&self.marked) {
            let next = readable(marked, number, oldest);
            changed |= next != *bits;
            *bits = next;
        }
        let tile_count = self.tiles.count();
        let mask_words = tile_count.div_ceil(64);
        if self.extended_turns_mask.len() != mask_words {
            self.extended_turns_mask.resize(mask_words, 0);
        }
        let mut any_extended = false;
        for wi in 0..mask_words {
            let support_word = self.support_tiles_mask[wi];
            let mut active_word = support_word | self.extended_turns_mask[wi];
            let mut next_ext_word = 0_u64;
            while active_word != 0 {
                let bit_idx = active_word.trailing_zeros() as usize;
                active_word &= active_word - 1;
                let tile = wi * 64 + bit_idx;
                if tile >= tile_count {
                    break;
                }
                let mut next = 0_u8;
                if ((support_word >> bit_idx) & 1) != 0 {
                    for (direction, events) in self.retained[tile].iter().enumerate() {
                        if events.iter().any(|event| {
                            event.earlier > 0
                                && event.kind < KINDS
                                && read_from(event.at, turn_from)
                        }) {
                            next |= bit(direction);
                        }
                    }
                }
                if next != 0 {
                    next_ext_word |= 1_u64 << bit_idx;
                    any_extended = true;
                }
                let extended = &mut self.extended_turns[tile];
                changed |= next != *extended;
                *extended = next;
            }
            self.extended_turns_mask[wi] = next_ext_word;
        }
        if repeat {
            if !changed {
                return;
            }
            for seen in &mut self.seen {
                seen.read[..MARKS].fill(0);
            }
        }
        let marks = Marks {
            tiles: &self.readable,
            extended: &self.extended_turns,
            any: self.readable.iter().fold(0, |any, tile| any | tile)
                | if any_extended { bit(TURNED) } else { 0 },
        };
        if marks.any == 0 {
            return;
        }
        let tile_of = &self.tile_of;
        let tiles = self.tiles;
        let tile_side = tiles.side;
        let tile_cols = tiles.columns;
        let width = planes.width;
        let height = planes.now.len() / width;
        let num_bands = height.div_ceil(crate::bands::BAND_ROWS);
        if num_bands <= 128 && now_bands == Some([0; 2]) {
            return;
        }
        let use_roles = now_roles.filter(|r| r.len() == tile_count);
        self.band_scratch.resize_with(num_bands, OfBand::default);
        let jobs = bands
            .of(planes.now)
            .zip(self.band_scratch.iter_mut())
            .enumerate()
            .collect();
        let active = bands.run(jobs, |(band, (pixels, (_, _, reads)))| {
            let band_empty = if let Some(mask) = now_bands
                && band < 128
            {
                ((mask[band >> 6] >> (band & 63)) & 1) == 0
            } else {
                !pixels.iter().any(|m| m.pairs != 0)
            };
            if band_empty {
                return false;
            }
            let first_row = Bands::first_row(band);
            reads.reset(tiles, first_row, pixels.len() / width);
            for (row, line) in (first_row..).zip(pixels.chunks_exact(width)) {
                let row_tile = tile_of.row[row];
                let row_roles = use_roles.map(|r| &r[row_tile..row_tile + tile_cols]);
                if let Some(rr) = row_roles {
                    if !rr.iter().any(|&r| r != TileRole::Dropped) {
                        continue;
                    }
                } else if !line.iter().any(|m| m.pairs != 0) {
                    continue;
                }
                let y0 = (row / tile_side) * tile_side;
                let y1 = (y0 + tile_side).min(height);
                let dy_up = row - y0;
                let dy_down = y1 - 1 - row;
                let mut endpoints = RowEndpointMarks::default();
                for tx in 0..tile_cols {
                    if row_roles.is_some_and(|rr| rr[tx] == TileRole::Dropped) {
                        endpoints = RowEndpointMarks::default();
                        continue;
                    }
                    let own = row_tile + tx;
                    let x0 = tx * tile_side;
                    let x1 = (x0 + tile_side).min(width);
                    let mut local_read = [0_u32; MARKS];
                    for (offset, &map) in line[x0..x1].iter().enumerate() {
                        if map.pairs == 0 {
                            endpoints = RowEndpointMarks::default();
                            continue;
                        }
                        let has_start = map.to_start != OUT_OF_REACH;
                        let has_end = map.to_end != OUT_OF_REACH;
                        if !has_start && !has_end {
                            continue;
                        }
                        let column = x0 + offset;
                        let dir = map.primary();
                        let s_reach = if has_start {
                            usize::from(map.to_start) + 1
                        } else {
                            0
                        };
                        let e_reach = if has_end {
                            usize::from(map.to_end) + 1
                        } else {
                            0
                        };
                        let dx_left = offset;
                        let dx_right = x1 - 1 - column;
                        let inside_own = match DIRECTIONS[dir] {
                            super::scan::Direction::Rows => {
                                s_reach <= dx_left && e_reach <= dx_right
                            }
                            super::scan::Direction::Columns => {
                                s_reach <= dy_up && e_reach <= dy_down
                            }
                            super::scan::Direction::DownRight => {
                                s_reach <= dx_left
                                    && s_reach <= dy_up
                                    && e_reach <= dx_right
                                    && e_reach <= dy_down
                            }
                            super::scan::Direction::DownLeft => {
                                s_reach <= dx_right
                                    && s_reach <= dy_up
                                    && e_reach <= dx_left
                                    && e_reach <= dy_down
                            }
                        };
                        let marked = if inside_own {
                            marks.at(own, dir)
                        } else {
                            let tile_at = |distance| {
                                step(
                                    column,
                                    row,
                                    DIRECTIONS[dir].along(),
                                    distance,
                                    width,
                                    height,
                                )
                                .map(|(x, y)| tile_of.of(x, y))
                            };
                            endpoints
                                .read(column, width, map, || endpoint_marks(map, marks, tile_at))
                        };
                        if marked != 0 {
                            for (kind, count) in local_read.iter_mut().enumerate() {
                                *count += u32::from(marked & bit(kind) != 0);
                            }
                        }
                    }
                    if local_read.iter().any(|&c| c != 0) {
                        let read = &mut reads.of_tile(own).read;
                        for (dst, add) in read.iter_mut().take(MARKS).zip(local_read) {
                            *dst += add;
                        }
                    }
                }
            }
            true
        });
        for ((_, _, reads), is_active) in self.band_scratch.iter().zip(active) {
            if is_active {
                reads.add_into(&mut self.seen, Seen::add);
            }
        }
    }

    /// Adds up, per tile, what the tile and its neighbours inside the frame saw at the newest
    /// frame, into `around`, via a two-pass separable 3x3 sliding window.
    fn sum_around(&mut self) {
        let Tiles { columns, rows, .. } = self.tiles;
        let seen = &self.seen;
        self.around.resize(seen.len(), Seen::default());
        if columns == 0 || rows == 0 {
            return;
        }
        self.horiz_around.resize(seen.len(), Seen::default());
        for row in 0..rows {
            let src = &seen[row * columns..(row + 1) * columns];
            let dst = &mut self.horiz_around[row * columns..(row + 1) * columns];
            let mut acc = Seen::default();
            for s in &src[..2.min(columns)] {
                acc.add_moves(s);
            }
            for col in 0..columns {
                dst[col] = acc;
                if col >= 1 {
                    acc.sub_moves(&src[col - 1]);
                }
                if col + 2 < columns {
                    acc.add_moves(&src[col + 2]);
                }
            }
        }
        self.col_acc_around.resize(columns, Seen::default());
        self.col_acc_around.fill(Seen::default());
        for row in 0..2.min(rows) {
            let src = &self.horiz_around[row * columns..(row + 1) * columns];
            for (acc, s) in self.col_acc_around.iter_mut().zip(src) {
                acc.add_moves(s);
            }
        }
        for row in 0..rows {
            self.around[row * columns..(row + 1) * columns].copy_from_slice(&self.col_acc_around);
            if row >= 1 {
                let leaving = &self.horiz_around[(row - 1) * columns..row * columns];
                for (acc, s) in self.col_acc_around.iter_mut().zip(leaving) {
                    acc.sub_moves(s);
                }
            }
            if row + 2 < rows {
                let entering = &self.horiz_around[(row + 2) * columns..(row + 3) * columns];
                for (acc, s) in self.col_acc_around.iter_mut().zip(entering) {
                    acc.add_moves(s);
                }
            }
        }
    }

    /// End extra eligibility when either side of the selected support loses correspondence.
    /// Clearing observations before new votes also checks the history preceding a reversal.
    #[cfg(test)]
    fn advance_support(&mut self, planes: Planes<'_>, same_map: bool, bands: &Bands) {
        if !self.fill_support_needed_full() {
            return;
        }
        support::scan_needed_into(
            planes,
            &self.support_needed,
            same_map,
            None,
            self.tiles,
            &self.tile_of,
            bands,
            &mut self.support_band_scratch,
            &mut self.support_masks,
        );
        let needed = &self.support_needed;
        let masks = &self.support_masks;
        for tile in 0..self.tiles.count() {
            if needed[tile] == 0 {
                continue;
            }
            let around = self
                .tiles
                .neighbours(tile)
                .fold(masks[tile].failed, |mask, (_, near)| {
                    mask | masks[near].failed
                });
            let mut still_remembers = false;
            for direction in 0..DIRECTIONS.len() {
                let own_bad = masks[tile].failed & bit(direction) != 0
                    || masks[tile].present & bit(direction) == 0;
                for (scope, bad) in [own_bad, around & bit(direction) != 0]
                    .into_iter()
                    .enumerate()
                {
                    if bad {
                        self.observations[tile][direction][scope] = [Observation::default(); KINDS];
                        self.retained[tile][direction][scope] = RetainedTurn::default();
                    } else if self.remembers(tile, direction, scope) {
                        still_remembers = true;
                    }
                }
            }
            if still_remembers {
                self.support_tiles_mask[tile >> 6] |= 1_u64 << (tile & 63);
            } else {
                self.support_tiles_mask[tile >> 6] &= !(1_u64 << (tile & 63));
            }
        }
    }

    /// Bitmask-accelerated [`Self::advance_support`] for production push paths.
    fn advance_support_masked(
        &mut self,
        planes: Planes<'_>,
        same_map: bool,
        now_roles: Option<&[TileRole]>,
        role_hints: Option<(&[TileRole], Option<&[TileRole]>)>,
        bands: &Bands,
    ) {
        if !self.fill_support_needed_masked(now_roles) {
            return;
        }
        self.run_support_scan_and_clear(planes, same_map, role_hints, bands);
    }

    fn run_support_scan_and_clear(
        &mut self,
        planes: Planes<'_>,
        same_map: bool,
        role_hints: Option<(&[TileRole], Option<&[TileRole]>)>,
        bands: &Bands,
    ) {
        scan_and_clear_support_fields(
            planes,
            same_map,
            role_hints,
            self.tiles,
            &self.tile_of,
            bands,
            &self.support_needed,
            &mut self.support_tiles_mask,
            &mut self.support_masks,
            &mut self.support_band_scratch,
            &mut self.observations,
            &mut self.retained,
        );
    }

    /// Populates `self.support_needed` by scanning only tiles set in `self.support_tiles_mask`.
    /// When `now_roles` is `Some` (non-repeat push), clears any dropped tile's observations and
    /// retained turns immediately because `forget_ways` wipes them before `read_completed`.
    fn fill_support_needed_masked(&mut self, now_roles: Option<&[TileRole]>) -> bool {
        if !self.has_active_support() {
            return false;
        }
        let count = self.tiles.count();
        self.support_needed.resize(count, 0);
        self.support_needed.fill(0);
        let mut any = false;
        for word_idx in 0..self.support_tiles_mask.len() {
            let mut word = self.support_tiles_mask[word_idx];
            while word != 0 {
                let bit_idx = word.trailing_zeros() as usize;
                word &= word - 1;
                let tile = word_idx * 64 + bit_idx;
                if tile >= count {
                    break;
                }
                if now_roles.is_some_and(|nr| nr[tile] == TileRole::Dropped) {
                    self.observations[tile] =
                        [[[Observation::default(); KINDS]; SCOPES]; DIRECTIONS.len()];
                    self.retained[tile] = [[RetainedTurn::default(); SCOPES]; DIRECTIONS.len()];
                    self.clear_support_tile_bit(tile);
                    continue;
                }
                let mut tile_any = false;
                for direction in 0..DIRECTIONS.len() {
                    for scope in 0..SCOPES {
                        if !self.remembers(tile, direction, scope) {
                            continue;
                        }
                        any = true;
                        tile_any = true;
                        self.support_needed[tile] |= bit(direction);
                        if scope == 1 {
                            for (_, near) in self.tiles.neighbours(tile) {
                                self.support_needed[near] |= bit(direction);
                            }
                        }
                    }
                }
                if !tile_any {
                    self.clear_support_tile_bit(tile);
                }
            }
        }
        any
    }

    /// Full scan fallback for direct `advance_support` tests that mutate `observations`/`retained`.
    #[cfg(test)]
    fn fill_support_needed_full(&mut self) -> bool {
        let count = self.tiles.count();
        self.support_needed.resize(count, 0);
        self.support_needed.fill(0);
        let mut any = false;
        for tile in 0..count {
            for direction in 0..DIRECTIONS.len() {
                for scope in 0..SCOPES {
                    if !self.remembers(tile, direction, scope) {
                        continue;
                    }
                    any = true;
                    self.support_needed[tile] |= bit(direction);
                    if scope == 1 {
                        for (_, near) in self.tiles.neighbours(tile) {
                            self.support_needed[near] |= bit(direction);
                        }
                    }
                }
            }
        }
        any
    }

    /// Whether the tile holds a retained turn or an observed way along `direction` in `scope`.
    fn remembers(&self, tile: usize, direction: usize, scope: usize) -> bool {
        self.retained[tile][direction][scope].at != 0
            || self.observations[tile][direction][scope]
                .iter()
                .any(|observation| observation.at != 0)
    }

    /// Marks the tiles whose edges turned at frame `number`: agreed on the way along a direction
    /// against the one they last agreed on along it. Marks, too, the tiles whose edges, rising
    /// and falling together, went one way over the frames of the window along the direction that
    /// holds the most of them: a tile flows by the flips of the window, and a slow pan across
    /// slanted stripes moves too few edges in one frame to agree. A pan moves both kinds of edge
    /// the same way and few against it, the share a flowing tile's flips may go against their
    /// direction. The edges that noise moves at still stripes agree over the many moves of a
    /// window by a small majority.
    ///
    /// A tile turns, too, when its edges went over the window one way along a direction, by the
    /// same test, against the way they last went over it: half a pixel across slanted stripes,
    /// or a move of a few pixels every few seconds, moves too few edges in a frame to agree, and
    /// enough in 0.5 s. When the edges of one frame turned to that way along that direction and
    /// that turn is still read, the window's turn is that one again and is not marked. See
    /// `docs/adr/0220-a-tile-turns-when-the-way-its-edges-went-over-the-window-turns.md`.
    ///
    /// One edge that moves says little: noise and compression move the ends of still stripes
    /// by a sample here and there. The rising edges of a tile and its neighbours are counted
    /// together, and the falling ones, because a pattern that moves moves them the same way, and
    /// one that changes width moves each kind its own way. Where parts of a pattern move
    /// opposite ways inside one neighbourhood, its edges cancel, so the edges of the tile alone
    /// count where those of the neighbourhood do not agree. The way has no time limit: a pattern
    /// that moved one way and moves back later changed direction, however long it rested between
    /// the two. A tile that holds no pattern pixel forgets its way, so that a pattern does not
    /// turn against the pattern of another scene. See
    /// `docs/adr/0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md`.
    #[cfg(test)]
    fn mark_edges(&mut self, number: u32, oldest: u32) {
        self.mark_edges_with_options(number, oldest, true, false);
    }

    fn mark_edges_with_options(
        &mut self,
        number: u32,
        oldest: u32,
        read_marks: bool,
        skip_window_counters: bool,
    ) {
        let check_frame_turns = !self.repeat_settled;
        for tile in 0..self.tiles.count() {
            if !skip_window_counters {
                self.mark_pulse(tile, number);
            }
            if self.moved[tile][0] != [0; FLOW_MOVES] || self.moved[tile][1] != [0; FLOW_MOVES] {
                if read_marks && self.moved[tile].iter().any(went_one_way) {
                    self.marked[tile][AGREED] = number;
                }
                self.mark_window_turn(tile, number, oldest);
            }
            if check_frame_turns
                && (self.around[tile].moves != [0; EDGE_MOVES]
                    || self.seen[tile].moves != [0; EDGE_MOVES])
            {
                for direction in 0..DIRECTIONS.len() {
                    for rising in [false, true] {
                        self.mark_frame_turn(tile, direction, rising, number, skip_window_counters);
                    }
                }
            }
            if self.present[tile] == 0 {
                if self.repeat_settled {
                    // This tile was empty in the preceding identical map, too.
                    self.window_ways[tile].forgot = number;
                } else {
                    self.forget_ways(tile, number);
                }
            }
        }
    }

    /// Marks the tile as turned and pulsing at frame `number` when its stripes pulse.
    fn mark_pulse(&mut self, tile: usize, number: u32) {
        // A tile whose stripes pulse turns, so a tile inside a stripe that does not pulse
        // reads the pulse of its neighbours from the tiles at the stripe's ends.
        let present = self.present[tile];
        if present > 0 && at_least(self.sums[tile][PULSED], RETURNED_SHARE, present) {
            self.marked[tile][TURNED] = number;
            self.marked[tile][PULSING] = number;
        }
    }

    /// Marks the tile as turned at frame `number` when its edges went over the window one way
    /// along a direction against the way they last went over it, and keeps the new way. The
    /// turn is not marked when the edges of one frame turned to that way and that turn is still
    /// read from frame `oldest`.
    fn mark_window_turn(&mut self, tile: usize, number: u32, oldest: u32) {
        let window = &mut self.window_ways[tile];
        let [around, alone] = &self.moved[tile];
        // Frames from before the tile held no pattern pixel would bring back the way it forgot.
        // Before a full window of observations, its way remains unknown.
        if window.forgot >= oldest || self.uncertain_from.is_some_and(|n| oldest <= n) {
            return;
        }
        for direction in 0..DIRECTIONS.len() {
            let Some(way) = flow_way(around, direction).or_else(|| flow_way(alone, direction))
            else {
                continue;
            };
            let (at, to) = window.frame_turn[direction];
            if (window.way[direction] == -way || window.way[direction] == UNKNOWN_WAY)
                && (self.uncertain_from.is_some() || !(to == way && read_from(at, oldest)))
            {
                self.marked[tile][TURNED] = number;
            }
            window.way[direction] = way;
        }
    }

    /// Marks the tile as turned at frame `number` when its edges of one kind, the falling ones
    /// or with `rising` the rising ones, agreed on a way along `direction` against the one they
    /// last agreed on. The edges of the neighbourhood count first, and those of the tile alone
    /// where the neighbourhood does not agree. The way is kept, as an observation of its scope
    /// too, and a turn of the scope is retained.
    fn mark_frame_turn(
        &mut self,
        tile: usize,
        direction: usize,
        rising: bool,
        number: u32,
        skip_window_counters: bool,
    ) {
        let sense = usize::from(rising);
        let way_of = |moves: &Moves| {
            let of_kind = |forward: bool| u64::from(moves[edge_move(direction, rising, forward)]);
            agreed_way(of_kind(false), of_kind(true))
        };
        let at_frame = way_of(&self.around[tile].moves)
            .map(|way| (way, 1))
            .or_else(|| way_of(&self.seen[tile].moves).map(|way| (way, 0)));
        let Some((way, scope)) = at_frame else {
            return;
        };
        let previous = self.observations[tile][direction][scope][sense];
        if !skip_window_counters
            && previous.at > 0
            && (previous.way == -way || previous.way == UNKNOWN_WAY)
        {
            self.retained[tile][direction][scope] = RetainedTurn {
                at: number,
                earlier: previous.at,
                kind: sense,
            };
        }
        self.observations[tile][direction][scope][sense] = Observation { at: number, way };
        if number != 0 {
            self.set_support_tile_bit(tile);
        }
        let last = &mut self.way[tile][direction][sense];
        if *last == -way || *last == UNKNOWN_WAY {
            self.marked[tile][TURNED] = number;
            self.window_ways[tile].frame_turn[direction] = (number, way);
        }
        *last = way;
    }

    /// Forgets the ways of a tile that holds no pattern pixel at frame `number`.
    fn forget_ways(&mut self, tile: usize, number: u32) {
        self.way[tile] = [[0; KINDS]; DIRECTIONS.len()];
        self.observations[tile] = [[[Observation::default(); KINDS]; SCOPES]; DIRECTIONS.len()];
        self.retained[tile] = [[RetainedTurn::default(); SCOPES]; DIRECTIONS.len()];
        self.clear_support_tile_bit(tile);
        let window = &mut self.window_ways[tile];
        window.way = [0; DIRECTIONS.len()];
        window.forgot = number;
    }

    /// The class of every tile at the newest frame, into `out`. `still` holds what the
    /// stillness stage shows of each tile at that frame.
    pub(crate) fn classes(&self, still: &[Still], out: &mut Vec<Class>) -> bool {
        out.resize(self.tiles.count(), Class::Stationary);
        let mut changed = false;
        for (tile, (class, &still)) in out.iter_mut().zip(still).enumerate() {
            let next = self.class(tile, still);
            changed |= next != *class;
            *class = next;
        }
        changed
    }

    /// The class of `tile`: by its own flips, except that
    ///
    /// * a tile is changing when its stripes turn, or when its pixels read that the edges of
    ///   their stripes turned. A stationary tile whose edges `still` shows in place is not:
    ///   compression moves the sample of an edge across the middle between two stripes that stay
    ///   where they are. It is changing all the same when its pixels read a pulse;
    /// * pixels that came back after an absence do not count where `still` shows the stripes
    ///   unchanged, unless the tile would flow without them: a flowing tile counts toward no
    ///   limit, and this reading only makes changing tiles stationary, see
    ///   `docs/adr/0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md`;
    /// * a stationary tile is changing when the stripes of its pixels have no end in reach;
    /// * a flowing tile is changing when its flips and those of the tile its stripes continue
    ///   into go against each other, or when its pixels read no edges that agreed on a way over
    ///   the window: the flips that noise causes at soft edges can have one side, and no edge
    ///   moves with them.
    fn class(&self, tile: usize, still: Still) -> Class {
        let present = self.present[tile];
        let counted = &self.sums[tile];
        let mut without_returned = *counted;
        without_returned[RETURNED] = 0;
        let sums = if still.unchanged && classify(&without_returned, present) != Class::Flowing {
            &without_returned
        } else {
            counted
        };
        let reads = |kind: usize| at_least(self.seen[tile].read[kind], READ_SHARE, present);
        let turned = || stripes_turn(sums, present) || reads(TURNED);
        match classify(sums, present) {
            Class::Stationary
                if present > 0 && ((!still.in_place && turned()) || reads(PULSING)) =>
            {
                Class::Changing
            }
            Class::Flowing if present > 0 && turned() => Class::Changing,
            Class::Stationary if present > 0 && reads(ENDLESS) => Class::Changing,
            Class::Flowing if self.turns_against_ahead(tile) || !reads(AGREED) => Class::Changing,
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

/// Scans requested support correspondence into `support_masks` and clears failed observations and
/// retained turns across active tiles in `support_tiles_mask`. Split as a free function so
/// [`MotionWindow::push_sharing_tracks_with_options`] can overlap it with [`count_band`] via
/// disjoint field borrows in `bands.join`.
#[expect(
    clippy::too_many_arguments,
    reason = "disjoint field borrows of MotionWindow support state for bands.join overlap with count_band"
)]
fn scan_and_clear_support_fields(
    planes: Planes<'_>,
    same_map: bool,
    role_hints: Option<(&[TileRole], Option<&[TileRole]>)>,
    tiles: Tiles,
    tile_of: &TileOf,
    bands: &Bands,
    support_needed: &[u8],
    support_tiles_mask: &mut [u64],
    support_masks: &mut Vec<support::Mask>,
    support_band_scratch: &mut Vec<BandTiles<support::Mask>>,
    observations: &mut [[[[Observation; KINDS]; SCOPES]; DIRECTIONS.len()]],
    retained: &mut [[[RetainedTurn; SCOPES]; DIRECTIONS.len()]],
) {
    support::scan_needed_into(
        planes,
        support_needed,
        same_map,
        role_hints,
        tiles,
        tile_of,
        bands,
        support_band_scratch,
        support_masks,
    );
    let count = tiles.count();
    let masks = support_masks.as_slice();
    for (word_idx, mask_word) in support_tiles_mask.iter_mut().enumerate() {
        let mut word = *mask_word;
        while word != 0 {
            let bit_idx = word.trailing_zeros() as usize;
            word &= word - 1;
            let tile = word_idx * 64 + bit_idx;
            if tile >= count {
                break;
            }
            if support_needed[tile] == 0 {
                continue;
            }
            let around = tiles
                .neighbours(tile)
                .fold(masks[tile].failed, |mask, (_, near)| {
                    mask | masks[near].failed
                });
            let mut still_remembers = false;
            for direction in 0..DIRECTIONS.len() {
                let own_bad = masks[tile].failed & bit(direction) != 0
                    || masks[tile].present & bit(direction) == 0;
                for (scope, bad) in [own_bad, around & bit(direction) != 0]
                    .into_iter()
                    .enumerate()
                {
                    if bad {
                        observations[tile][direction][scope] = [Observation::default(); KINDS];
                        retained[tile][direction][scope] = RetainedTurn::default();
                    } else if retained[tile][direction][scope].at != 0
                        || observations[tile][direction][scope]
                            .iter()
                            .any(|o| o.at != 0)
                    {
                        still_remembers = true;
                    }
                }
            }
            if !still_remembers {
                *mask_word &= !(1_u64 << bit_idx);
            }
        }
    }
}

/// The column and row of the pixel `steps` samples along a line of step `along` from the pixel at
/// `column` and `row`, if it lies inside the frame.
fn step(
    column: usize,
    row: usize,
    (across, down): (isize, isize),
    steps: isize,
    width: usize,
    height: usize,
) -> Option<(usize, usize)> {
    let column = column
        .checked_add_signed(across * steps)
        .filter(|&column| column < width)?;
    let row = row
        .checked_add_signed(down * steps)
        .filter(|&row| row < height)?;
    Some((column, row))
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
    let flashing = at_least(sums[RETURNED] + sums[PULSED], RETURNED_SHARE, present);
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
        AGREED, BACK, BOTH_ENDS, Class, Counters, DEEP, EDGE_MOVES, ENDLESS, FLIP, FORWARD, MARKS,
        MOVED_BACK, MOVED_FORWARD, MotionWindow, PULSING, Planes, RESIZED, RETURNED,
        RowEndpointMarks, StripeMove, TURNED, TileOf, Track, agreed_way, classify, edge_move, flip,
        flow_of, follow, stripe_move,
    };
    use crate::bands::Bands;
    use crate::pattern::frame_map::{MapPixel, Tiles};
    use crate::pattern::level::{NO_LEVEL, StripeMemo};
    use crate::pattern::scan::Direction;
    use crate::pattern::scan::tests::CRITICAL;
    use crate::pattern::still::Still;
    use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;

    /// The direction the stripes of the test frames are found along.
    const ROWS: usize = Direction::Rows.index();

    #[test]
    fn issue_299_a_larger_shift_needs_a_stripe_of_seven_samples() {
        for samples in [6_u8, 7] {
            let width = 8 * usize::from(samples);
            let row = |shift: u8| {
                (0..width)
                    .map(|x| {
                        let position = u8::try_from(x).expect("a short row") + shift;
                        let offset = position % samples;
                        MapPixel::on_stripe(
                            (position / samples).is_multiple_of(2),
                            offset,
                            samples - offset - 1,
                        )
                        .with_period(2 * u32::from(samples) * 16)
                    })
                    .collect::<Vec<_>>()
            };
            let now = row(0);
            let luminance = now
                .iter()
                .map(|map| u32::from(map.light()))
                .collect::<Vec<_>>();
            for (shift, distance) in [(3, 3_isize), (2 * samples - 3, -3)] {
                let before = row(shift);
                let planes = Planes {
                    before: Some(&before),
                    now: &now,
                    last_and_gap: None,
                    luminance: &luminance,
                    width,
                    critical: CRITICAL,
                };
                for (x, &map) in now
                    .iter()
                    .enumerate()
                    .skip(width / 2)
                    .take(usize::from(samples))
                {
                    let expected = if samples == 7 {
                        x.checked_add_signed(-distance)
                    } else {
                        None
                    };
                    assert_eq!(
                        super::carried_from(planes, map, (x, 0), &mut StripeMemo::new(width))
                            .map(|source| source.pixel),
                        expected
                    );
                }
            }
        }
    }

    #[test]
    fn a_track_remembers_that_another_stripe_may_have_given_it() {
        let cd = |level: u32| level * LUMINANCE_UNITS_PER_CD_M2;
        let from = |may_be_another| super::Source {
            pixel: 0,
            may_be_another,
            equal_and_even: false,
        };
        let step_to = |track: &mut Track, level, in_place, number| {
            follow(
                track,
                Some(level),
                in_place,
                CRITICAL,
                None,
                &mut false,
                (number, 1),
            )
        };
        // The note has its place before the first step too, and does not change the step.
        for (step, up) in [(0, false), (1, true), (7, false), ((1 << 30) - 1, true)] {
            let track = Track::stepped(cd(100), step, up);
            assert!(!track.may_be_another());
            assert_eq!(Track::taken(&[track], from(false)), track);
            let noted = Track::taken(&[track], from(true));
            assert!(noted.may_be_another(), "step {step}");
            assert_eq!((noted.step(), noted.level), (step, cd(100)));
            assert!(step == 0 || noted.up() == up);
            assert_eq!(Track::taken(&[noted], from(false)), noted);
        }
        // Steps of a stripe that moves keep it, and a step in place ends it.
        let mut track = Track::taken(&[Track::stepped(cd(100), 0, false)], from(true));
        assert!(!step_to(&mut track, cd(80), false, 3));
        assert!(track.may_be_another() && track.step() == 3 && !track.up());
        assert!(step_to(&mut track, cd(100), false, 5));
        assert!(track.may_be_another() && track.step() == 5 && track.up());
        assert!(step_to(&mut track, cd(80), true, 7));
        assert!(!track.may_be_another() && track.step() == 7 && !track.up());
        // A path that starts with such a stripe has the note from its first level on, and one that
        // gets no level has none.
        let mut track = Track::taken(&[Track::default()], from(true));
        assert!(!step_to(&mut track, cd(100), false, 3));
        assert!(track.may_be_another() && track.level == cd(100) && track.step() == 0);
        let mut track = Track::taken(&[Track::default()], from(true));
        assert!(!step_to(&mut track, NO_LEVEL, false, 3));
        assert_eq!(track, Track::default());
        // A track with an unknown step takes no note.
        let unknown = Track::stepped(cd(100), super::UNKNOWN_STEP, false);
        assert_eq!(Track::taken(&[unknown], from(true)), unknown);
    }

    #[test]
    fn a_larger_shift_stays_below_half_a_period_and_a_sample_of_width() {
        // Light stripes start every 20 samples and are `light` wide in the frame looked at. The
        // frame before has them `shift` samples to the left and `then` wide.
        let row = |light: usize, shift: usize| {
            (0..120_usize)
                .map(|x| {
                    let at = (x + shift) % 20;
                    let (lit, into, samples) = if at < light {
                        (true, at, light)
                    } else {
                        (false, at - light, 20 - light)
                    };
                    let short = |steps: usize| u8::try_from(steps).expect("a short stripe");
                    MapPixel::on_stripe(lit, short(into), short(samples - into - 1))
                        .with_period(20 * 16)
                })
                .collect::<Vec<_>>()
        };
        let now = row(8, 0);
        let luminance = vec![0; now.len()];
        for (then, shift, expected) in [
            (8, 9, true),
            (8, 10, false),
            (9, 3, true),
            (7, 3, true),
            (10, 3, false),
            (6, 3, false),
        ] {
            let before = row(then, shift);
            let planes = Planes {
                before: Some(&before),
                now: &now,
                last_and_gap: None,
                luminance: &luminance,
                width: now.len(),
                critical: CRITICAL,
            };
            let source = super::carried_from(planes, now[63], (63, 0), &mut StripeMemo::new(8));
            assert_eq!(
                source.map(|source| source.pixel),
                expected.then_some(63 - shift),
                "{then} samples wide, moved by {shift}"
            );
        }
    }

    #[test]
    fn a_stripe_steps_back_by_the_critical_difference_within_the_window() {
        let cd = |cd_m2: u32| cd_m2 * LUMINANCE_UNITS_PER_CD_M2;
        // The levels of a stripe from frame 1 on, whose window starts `reach` frames back:
        // whether each frame stepped back.
        let followed = |levels: &[u32], reach: u32, held: bool| {
            let mut track = Track::default();
            (1..)
                .zip(levels)
                .map(|(number, &level): (u32, &u32)| {
                    let oldest = number.saturating_sub(reach).max(1);
                    let mut dummy = false;
                    follow(
                        &mut track,
                        held.then_some(level),
                        true,
                        CRITICAL,
                        None,
                        &mut dummy,
                        (number, oldest),
                    )
                })
                .collect::<Vec<_>>()
        };
        // Down by 20 cd/m2 at frame 3 and up by 20 at frame 5: a step back.
        let pulse = [cd(100), cd(90), cd(80), cd(90), cd(100)];
        assert_eq!(
            followed(&pulse, 15, true),
            [false, false, false, false, true]
        );
        // Down at frame 3 and up only after the window has left it: two steps, none back.
        assert_eq!(followed(&pulse, 1, true), [false; 5]);
        // A stripe that another one replaces every frame starts over.
        assert_eq!(followed(&pulse, 15, false), [false; 5]);
        // Down by 19.99 cd/m2 and back is no step; a drift that goes on steps once.
        let drift = [cd(100), cd(80) + 1, cd(100), cd(80), cd(60)];
        assert_eq!(followed(&drift, 15, true), [false; 5]);
        // A step up after one up is no step back.
        let up = [cd(20), cd(40), cd(60)];
        assert_eq!(followed(&up, 15, true), [false; 3]);
    }

    #[test]
    fn the_tables_give_the_tile_of_every_pixel() {
        // Tiles of 3 and of 20 pixels do not divide a frame of 24 by 40 pixels.
        let (width, height) = (24, 40);
        for side in [3, 16, 20] {
            let tiles = Tiles::new(side, width, height);
            let tile_of = TileOf::new(tiles, width, height);
            let pixels = (0..height).flat_map(|row| (0..width).map(move |column| (column, row)));
            for (column, row) in pixels {
                assert_eq!(
                    tile_of.of(column, row),
                    tiles.of(column, row),
                    "tiles of {side}, column {column}, row {row}"
                );
            }
        }
        // Tiles of 20 pixels: two columns and two rows of them, the second column 4 pixels wide.
        let tile_of = TileOf::new(Tiles::new(20, width, height), width, height);
        let at = [
            (0, 0),
            (19, 19),
            (20, 19),
            (23, 0),
            (19, 20),
            (0, 39),
            (20, 20),
            (23, 39),
        ];
        assert_eq!(
            at.map(|(column, row)| tile_of.of(column, row)),
            [0, 0, 1, 1, 2, 2, 3, 3]
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "thread-count invariance test builds synthetic sequence and checks window outputs"
    )]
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
        // Per tile of the newest frame (at=3): pattern pixels and exact returned pixels (absent on
        // at=2, present on at=3, and last seen on at=0 or at=1 with `gap_from = 1`).
        let mut last_by_frame = vec![vec![0_u32; pixels]; frames.len()];
        for n in 1..frames.len() {
            let mut last = last_by_frame[n - 1].clone();
            for i in 0..pixels {
                if frames[n - 1][i].pairs != 0 && frames[n][i].pairs == 0 {
                    last[i] = u32::try_from(n).expect("frame");
                }
            }
            last_by_frame[n] = last;
        }
        let newest = [
            (3, vec![(40, 8), (47, 9), (104, 3)]),
            (20, vec![(0, 370), (1, 73), (2, 369), (3, 74)]),
        ];
        for (side, newest) in newest {
            let tiles = Tiles::new(side, width, height);
            let pushed = |threads: usize| {
                let threads = NonZeroUsize::new(threads).expect("at least one thread");
                let bands = Bands::with_threads(width, threads).expect("threads");
                let mut window = MotionWindow::new(tiles, width, pixels);
                let mut before = None;
                let luminance = vec![0; pixels];
                for (idx, now) in frames.iter().enumerate() {
                    let number = u32::try_from(idx + 1).expect("frame");
                    let planes = Planes {
                        before,
                        now,
                        last_and_gap: (idx > 0).then_some((last_by_frame[idx].as_slice(), 1)),
                        luminance: &luminance,
                        width,
                        critical: CRITICAL,
                    };
                    window.push(number, planes, 0, &bands);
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
            assert!(on_one.seen.iter().any(|seen| seen.moves != [0; EDGE_MOVES]));
            let counted = &on_one.frames.back().expect("the newest frame").counters;
            let last_ref = &last_by_frame[frames.len() - 1];
            let prev_ref = &frames[frames.len() - 2];
            let now_ref = &frames[frames.len() - 1];
            let mut expected_ret = vec![0_u32; tiles.count()];
            for y in 0..height {
                for x in 0..width {
                    let i = y * width + x;
                    if prev_ref[i].pairs == 0
                        && now_ref[i].pairs != 0
                        && last_ref[i] != 0
                        && last_ref[i] + 1 >= 1
                    {
                        expected_ret[tiles.of(x, y)] += 1;
                    }
                }
            }
            for (tile, present) in newest {
                assert_eq!(
                    on_one.present[tile], present,
                    "tiles of {side}, tile {tile}"
                );
                assert_eq!(
                    counted[tile][RETURNED], expected_ret[tile],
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
                    (&on_more.present, &on_more.pending),
                    (&on_one.present, &on_one.pending),
                    "tiles of {side}, {threads} threads"
                );
                assert_eq!(
                    (&on_more.seen, &on_more.way, &on_more.marked),
                    (&on_one.seen, &on_one.way, &on_one.marked),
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
    /// pixels in each, all of which read edges that agreed on a way, as those of a pattern that
    /// moves do. [`sums`] counts the flips along columns, from the top down.
    fn two_tiles(top: Counters, bottom: Counters) -> MotionWindow {
        let mut window = MotionWindow::new(Tiles::new(16, 16, 32), 16, 16 * 32);
        window.sums = vec![top, bottom];
        window.present = vec![100, 100];
        for seen in &mut window.seen {
            seen.read[AGREED] = 100;
        }
        window
    }

    /// The class of a tile with 100 pattern pixels and `sums`, of which `reading` read the
    /// thing of entry `kind`, and all read agreeing edges unless `kind` is [`AGREED`].
    fn class_reading(sums: Counters, kind: usize, reading: u32) -> Class {
        let mut window = two_tiles(sums, self::sums(0, 0, 0, 0, 0));
        window.seen[0].read[kind] = reading;
        window.class(0, Still::default())
    }

    const UNCHANGED: Still = Still {
        in_place: true,
        unchanged: true,
    };

    #[test]
    fn a_turn_does_not_count_where_the_edges_are_shown_in_place() {
        let quiet = sums(0, 0, 0, 0, 0);
        let class = |still| {
            let mut window = two_tiles(quiet, quiet);
            window.seen[0].read[TURNED] = 50;
            window.class(0, still)
        };
        let in_place = Still {
            in_place: true,
            unchanged: false,
        };
        assert_eq!(class(Still::default()), Class::Changing);
        assert_eq!(class(in_place), Class::Stationary);
        // Stripes without ends stay changing, and so does a tile half of whose pixels flipped.
        let mut window = two_tiles(quiet, quiet);
        window.seen[0].read[ENDLESS] = 50;
        assert_eq!(window.class(0, in_place), Class::Changing);
        assert_eq!(
            two_tiles(sums(50, 0, 0, 0, 0), quiet).class(0, in_place),
            Class::Changing
        );
    }

    #[test]
    fn a_tile_that_flows_by_its_flips_turns_wherever_its_edges_are_shown() {
        let class = |still| {
            let mut window = two_tiles(sums(60, 60, 0, 0, 0), sums(0, 0, 0, 0, 0));
            window.seen[0].read[TURNED] = 50;
            window.class(0, still)
        };
        assert_eq!(class(Still::default()), Class::Changing);
        assert_eq!(class(UNCHANGED), Class::Changing);
    }

    #[test]
    fn a_pulse_read_from_the_ends_of_the_stripes_counts_where_the_edges_are_shown_in_place() {
        let quiet = sums(0, 0, 0, 0, 0);
        let class = |pulsing| {
            let mut window = two_tiles(quiet, quiet);
            window.seen[0].read[TURNED] = 50;
            window.seen[0].read[PULSING] = pulsing;
            window.class(0, UNCHANGED)
        };
        assert_eq!(class(49), Class::Stationary);
        assert_eq!(class(50), Class::Changing);
    }

    #[test]
    fn returned_pixels_count_where_the_tile_would_flow_without_them() {
        // A flowing tile counts toward no limit, so stripes shown unchanged do not make one.
        let quiet = sums(0, 0, 0, 0, 0);
        let flows = two_tiles(sums(60, 60, 0, 0, 0), quiet);
        assert_eq!(flows.class(0, UNCHANGED), Class::Flowing);
        let returned = two_tiles(sums(60, 60, 0, 0, 50), quiet);
        assert_eq!(returned.class(0, UNCHANGED), Class::Changing);
    }

    #[test]
    fn returned_pixels_do_not_count_where_the_stripes_are_shown_unchanged() {
        let returned = sums(0, 0, 0, 0, 50);
        let class = |in_place, unchanged| {
            two_tiles(returned, sums(0, 0, 0, 0, 0)).class(
                0,
                Still {
                    in_place,
                    unchanged,
                },
            )
        };
        assert_eq!(class(false, false), Class::Changing);
        // The place alone does not say that the stripes kept their contrast.
        assert_eq!(class(true, false), Class::Changing);
        assert_eq!(class(true, true), Class::Stationary);
    }

    #[test]
    fn edges_agree_from_more_than_three_standard_deviations() {
        // 16 edges of one tile line by line: 14 one way and 2 the other differ by 12, and 12
        // squared is 144, 9 times 16. One more the main way is over it.
        assert_eq!(agreed_way(2, 14), None);
        assert_eq!(agreed_way(2, 15), Some(1));
        assert_eq!(agreed_way(15, 2), Some(-1));
        // Nine edges that all moved the same way differ by exactly three standard deviations,
        // and ten by more.
        assert_eq!(agreed_way(0, 9), None);
        assert_eq!(agreed_way(0, 10), Some(1));
        assert_eq!(agreed_way(0, 0), None);
        // As many each way never agree, however many.
        assert_eq!(agreed_way(5_000, 5_000), None);
    }

    #[test]
    fn a_tile_is_changing_when_half_of_its_pixels_read_a_turn() {
        let still = sums(0, 0, 0, 0, 0);
        assert_eq!(class_reading(still, TURNED, 49), Class::Stationary);
        assert_eq!(class_reading(still, TURNED, 50), Class::Changing);
        let drift = sums(60, 60, 0, 0, 0);
        assert_eq!(class_reading(drift, TURNED, 49), Class::Flowing);
        assert_eq!(class_reading(drift, TURNED, 50), Class::Changing);
    }

    #[test]
    fn a_flowing_tile_needs_half_of_its_pixels_to_read_edges_that_agree() {
        // The flips of noise at soft edges can have one side, and no edge moves with them.
        let drift = sums(60, 60, 0, 0, 0);
        assert_eq!(class_reading(drift, AGREED, 50), Class::Flowing);
        assert_eq!(class_reading(drift, AGREED, 49), Class::Changing);
        // A tile that does not flow by its flips needs no agreement.
        assert_eq!(
            class_reading(sums(0, 0, 0, 0, 0), AGREED, 0),
            Class::Stationary
        );
    }

    #[test]
    fn a_stationary_tile_is_changing_when_half_of_its_pixels_read_no_end() {
        let still = sums(0, 0, 0, 0, 0);
        assert_eq!(class_reading(still, ENDLESS, 49), Class::Stationary);
        assert_eq!(class_reading(still, ENDLESS, 50), Class::Changing);
        // A pattern that flows is judged by its edges.
        let drift = sums(60, 60, 0, 0, 0);
        assert_eq!(class_reading(drift, ENDLESS, 100), Class::Flowing);
    }

    /// The side of the frames of [`Stripes`], three tiles of 16 pixels, so the tile in the
    /// middle has all eight neighbours.
    const SIDE: usize = 48;

    /// Upright stripes 8 pixels wide over a frame of [`SIDE`] pixels a side.
    #[derive(Clone, Copy)]
    struct Stripes {
        /// The column at which a light stripe starts, for the rows above row `split` and for
        /// the rows from there on.
        starts: [usize; 2],
        split: usize,
        /// Whether the frame holds the pattern at all.
        shown: bool,
    }

    /// Still stripes.
    const STILL: Stripes = Stripes {
        starts: [0, 0],
        split: 24,
        shown: true,
    };

    /// [`STILL`] moved forward by `pixels`.
    fn moved(pixels: usize) -> Stripes {
        Stripes {
            starts: [pixels, pixels],
            ..STILL
        }
    }

    impl Stripes {
        /// The frame map.
        fn map(self) -> Vec<MapPixel> {
            (0..SIDE * SIDE)
                .map(|pixel| {
                    if !self.shown {
                        return MapPixel::with_pairs(0);
                    }
                    let start = self.starts[usize::from(pixel / SIDE >= self.split)];
                    let along = (pixel % SIDE + 16 - start) % 16;
                    let to_start = u8::try_from(along % 8).expect("below 8");
                    MapPixel::on_stripe(along < 8, to_start, 7 - to_start)
                })
                .collect()
        }
    }

    /// The window after `frames`, one tile of 16 pixels a side at a time, with every frame in
    /// the window that started at most `reach` frames before the newest, and at frame 1 at the
    /// earliest, as in a video.
    fn shown(frames: &[Stripes], reach: u32) -> MotionWindow {
        let maps: Vec<_> = frames.iter().map(|frame| frame.map()).collect();
        shown_maps(&maps, reach)
    }

    /// The window of [`shown`] after the frame maps `maps`.
    fn shown_maps(maps: &[Vec<MapPixel>], reach: u32) -> MotionWindow {
        let bands = Bands::new(SIDE);
        let mut window = MotionWindow::new(Tiles::new(16, SIDE, SIDE), SIDE, SIDE * SIDE);
        let luminance = vec![0; SIDE * SIDE];
        let mut before = None;
        for (number, now) in (1..).zip(maps) {
            let planes = Planes {
                before,
                now,
                last_and_gap: None,
                luminance: &luminance,
                width: SIDE,
                critical: CRITICAL,
            };
            window.push(number, planes, number.saturating_sub(reach).max(1), &bands);
            before = Some(now.as_slice());
        }
        window
    }

    /// The way the falling and the rising edges of each tile last agreed on along the rows.
    fn along_rows(window: &MotionWindow) -> Vec<[i8; 2]> {
        window.way.iter().map(|ways| ways[ROWS]).collect()
    }

    /// The classes of the nine tiles.
    fn classes(window: &MotionWindow) -> Vec<Class> {
        let mut classes = Vec::new();
        window.classes(&vec![Still::default(); window.tiles.count()], &mut classes);
        classes
    }

    #[test]
    fn row_endpoints_read_one_stripe_once_and_keep_zero_marks() {
        let mut endpoints = RowEndpointMarks::default();
        let mut reads = 0;
        // One stripe crosses a tile boundary. Every pixel still receives its marks.
        for column in 8_u8..24 {
            let map = MapPixel::on_stripe(true, column - 8, 23 - column);
            assert_eq!(
                endpoints.read(usize::from(column), 48, map, || {
                    reads += 1;
                    3
                }),
                3
            );
        }
        assert_eq!(reads, 1);
        // The same start with a different end is a different stripe. Zero is cacheable.
        for column in 8_u8..23 {
            let map = MapPixel::on_stripe(false, column - 8, 22 - column);
            assert_eq!(
                endpoints.read(usize::from(column), 48, map, || {
                    reads += 1;
                    0
                }),
                0
            );
        }
        assert_eq!(reads, 2);
        // A different row has a new cache even when its endpoints have the same columns.
        let mut next_row = RowEndpointMarks::default();
        assert_eq!(
            next_row.read(8, 48, MapPixel::on_stripe(true, 0, 14), || 1),
            1
        );
    }

    #[test]
    fn row_endpoints_bypass_other_directions_and_unreachable_ends() {
        let mut endpoints = RowEndpointMarks::default();
        let row = MapPixel::on_stripe(true, 0, 1);
        for direction in [
            Direction::Columns,
            Direction::DownRight,
            Direction::DownLeft,
        ] {
            let map = row.along(direction);
            assert_eq!(endpoints.read(8, 48, row, || 3), 3);
            assert_eq!(endpoints.read(8, 48, map, || 1), 1);
            assert_eq!(endpoints.read(8, 48, map, || 2), 2);
        }
        for (column, width, map) in [
            (
                8,
                48,
                MapPixel::on_stripe(true, 0, 1).reaching(super::OUT_OF_REACH, 1),
            ),
            (
                8,
                48,
                MapPixel::on_stripe(true, 0, 1).reaching(0, super::OUT_OF_REACH),
            ),
            (0, 48, MapPixel::on_stripe(true, 1, 1)),
            (47, 48, MapPixel::on_stripe(true, 0, 1)),
            (usize::MAX, usize::MAX, MapPixel::on_stripe(true, 0, 1)),
            (8, 48, MapPixel::with_pairs(0)),
        ] {
            assert_eq!(endpoints.read(column, width, map, || 1), 1);
            assert_eq!(endpoints.read(column, width, map, || 2), 2);
        }
    }

    #[test]
    fn row_endpoints_keep_frame_edge_and_direction_specific_marks() {
        let mut endpoints = RowEndpointMarks::default();
        let marks = super::Marks {
            tiles: &[0, 2, 0],
            extended: &[1, 0, 2],
            any: 3,
        };
        // Rows read the retained turn in tile 0, but not the column turn in tile 2.
        for (start, end, expected) in [(0_u8, 7_u8, 1), (8, 23, 3), (24, 31, 2), (32, 47, 2)] {
            for column in start..=end {
                let map = MapPixel::on_stripe(true, column - start, end - column);
                let marked = endpoints.read(usize::from(column), 48, map, || {
                    super::endpoint_marks(map, marks, |distance| {
                        usize::from(column)
                            .checked_add_signed(distance)
                            .filter(|&x| x < 48)
                            .map(|x| x / 16)
                    })
                });
                assert_eq!(marked, expected);
            }
        }
    }

    #[test]
    fn row_endpoints_use_each_rows_completed_marks_across_bands_and_frames() {
        let width = 35;
        let height = 35;
        let now: Vec<_> = (0..width * height)
            .map(|pixel| {
                let column = u8::try_from(pixel % width).expect("below 35");
                MapPixel::on_stripe(true, column, 34 - column)
            })
            .collect();
        let luminance = vec![0; width * height];
        for threads in [1, 2, 3, 16] {
            let bands = Bands::with_threads(width, NonZeroUsize::new(threads).expect("nonzero"))
                .expect("threads");
            // Seven-row tiles cross the sixteen-row bands, including the partial final band.
            let mut window = MotionWindow::new(Tiles::new(7, width, height), width, width * height);
            for (row, marked) in window.marked.as_chunks_mut::<5>().0.iter_mut().enumerate() {
                marked.fill([[1, 0, 0], [0, 1, 0], [1, 1, 1], [0, 0, 0], [1, 0, 0]][row]);
            }
            let planes = Planes {
                before: None,
                now: &now,
                last_and_gap: None,
                luminance: &luminance,
                width,
                critical: CRITICAL,
            };
            window.read_completed(planes, 1, 1, 1, &bands, false, None, None);
            assert_eq!(window.seen.len(), 25);
            for (row, expected) in window.seen.as_chunks::<5>().0.iter().zip([
                [49, 0, 0, 0],
                [0, 49, 0, 0],
                [49, 49, 49, 0],
                [0, 0, 0, 0],
                [49, 0, 0, 0],
            ]) {
                assert!(row.iter().all(|seen| seen.read == expected));
            }
            window.seen.fill(super::Seen::default());
            window.marked.fill([0, 2, 0]);
            window.read_completed(planes, 2, 1, 1, &bands, false, None, None);
            assert!(window.seen.iter().all(|seen| seen.read == [0, 49, 0, 0]));
        }
    }

    #[test]
    fn current_frame_agreement_is_read_from_completed_window() {
        let forward = shown(&[STILL, moved(1)], 14);
        assert_eq!(forward.marked[4][AGREED], 2);
        assert_eq!(forward.seen[4].moves[edge_move(ROWS, true, true)], 16);
        assert_eq!(forward.seen[4].read[AGREED], 256);
    }

    #[test]
    fn current_frame_reversal_is_read_without_a_duplicate_frame() {
        let back = shown(&[STILL, moved(1), STILL], 14);
        assert_eq!(back.marked[4][TURNED], 3);
        assert_eq!(back.seen[4].moves[edge_move(ROWS, true, false)], 16);
        assert_eq!(back.seen[4].read[TURNED], 256);
        assert_eq!(classes(&back), vec![Class::Changing; 9]);
        assert_eq!(
            back.seen[4].read[AGREED], 0,
            "the completed window cancels the two moves"
        );
    }

    #[test]
    fn edges_that_move_one_way_agree_and_those_that_move_back_turn() {
        // Every edge moves forward by a pixel: the tile in the middle holds a rising and a
        // falling edge on each of its 16 rows.
        let forward = shown(&[STILL, moved(1)], 14);
        assert_eq!(forward.seen[4].moves[edge_move(ROWS, true, true)], 16);
        assert_eq!(forward.seen[4].moves[edge_move(ROWS, false, true)], 16);
        assert_eq!(forward.seen[4].moves[edge_move(ROWS, true, false)], 0);
        assert_eq!(along_rows(&forward), vec![[1, 1]; 9]);
        assert_eq!(forward.marked, vec![[0, 2, 0]; 9]);
        // One move is no turn: a slow drift moves every edge one way.
        let drifted = shown(&[STILL, moved(1), moved(1)], 14);
        assert_eq!(classes(&drifted), vec![Class::Stationary; 9]);
        assert_eq!(drifted.seen[4].read[AGREED], 256);
        // The move back is one, and the pixels of the frame after read it. Over the window the
        // two moves cancel, so the edges last agreed at frame 2.
        let back = shown(&[STILL, moved(1), STILL, STILL], 14);
        assert_eq!(along_rows(&back), vec![[-1, -1]; 9]);
        assert_eq!(back.marked, vec![[3, 2, 0]; 9]);
        assert_eq!(back.seen[4].read[TURNED], 256);
        assert_eq!(classes(&back), vec![Class::Changing; 9]);
    }

    #[test]
    fn an_edge_counts_where_it_arrives_when_the_pixel_it_left_is_found_across_the_line() {
        // Every edge moves forward by a pixel, and the last pixel of each stripe before the move
        // is found along the columns after it, as where parts of a pattern that jump opposite
        // ways meet. The first pixel of each stripe after the move sees the edge arrive.
        let left = |replace: MapPixel| {
            let mut after = moved(1).map();
            for (column, pixel) in (0..SIDE).cycle().zip(after.iter_mut()) {
                if column % 8 == 7 {
                    *pixel = replace;
                }
            }
            shown_maps(&[STILL.map(), after], 14)
        };
        let across = MapPixel::on_stripe(true, 0, 40).along(Direction::Columns);
        let window = left(across);
        assert_eq!(window.seen[4].moves[edge_move(ROWS, true, true)], 16);
        assert_eq!(window.seen[4].moves[edge_move(ROWS, false, true)], 16);
        assert_eq!(window.seen[4].moves[edge_move(ROWS, true, false)], 0);
        assert_eq!(window.seen[4].moves[edge_move(ROWS, false, false)], 0);
        assert_eq!(along_rows(&window), vec![[1, 1]; 9]);
        // A pixel that left the pattern, or is found along a diagonal, may be noise, and the
        // move counts nowhere.
        for replace in [MapPixel::with_pairs(0), across.along(Direction::DownRight)] {
            let window = left(replace);
            assert_eq!(window.seen[4].moves, [0; EDGE_MOVES]);
        }
    }

    #[test]
    fn a_turn_is_read_while_its_observation_lies_in_the_window() {
        let frames = |rest: usize| {
            let mut frames = vec![STILL, moved(1), STILL];
            frames.extend(vec![STILL; rest]);
            frames
        };
        // The turn is at frame 3. Frame 17 still includes it; frame 18 starts at frame 4.
        assert_eq!(classes(&shown(&frames(14), 14)), vec![Class::Changing; 9]);
        assert_eq!(classes(&shown(&frames(15), 14)), vec![Class::Stationary; 9]);
    }

    #[test]
    fn edges_turn_however_long_they_rested() {
        // 100 frames between the move and the move back, far more than the window.
        let mut frames = vec![STILL, moved(1)];
        frames.extend(vec![moved(1); 100]);
        frames.extend([STILL, STILL]);
        // The move back at frame 103 is alone in its window, also at frame 104.
        let window = shown(&frames, 14);
        assert_eq!(window.marked, vec![[103, 104, 0]; 9]);
        assert_eq!(classes(&window), vec![Class::Changing; 9]);
    }

    #[test]
    fn edges_that_move_a_few_at_a_frame_agree_over_the_window() {
        // In every frame one more row of the last row of tiles moves forward by a pixel, with
        // the 3 rising and the 3 falling edges of its 48 pixels. More than 9 edges must move
        // one way to agree, so no frame agrees on its own and no tile gets a way. Over 2 frames
        // 12 edges moved in the neighbourhoods that span the 3 columns of tiles and hold that
        // row: those of the tiles in the middle column of the last two rows.
        let frames: Vec<_> = (0..=2)
            .map(|rows| Stripes {
                starts: [0, 1],
                split: SIDE - rows,
                ..STILL
            })
            .collect();
        let after_one = shown(&frames[..2], 14);
        assert_eq!(after_one.marked, vec![[0; MARKS]; 9]);
        let after_two = shown(&frames, 14);
        assert_eq!(along_rows(&after_two), vec![[0; 2]; 9]);
        let agreed: Vec<_> = after_two
            .marked
            .iter()
            .map(|marked| marked[AGREED])
            .collect();
        assert_eq!(agreed, [0, 0, 0, 0, 3, 0, 0, 3, 0]);
        // A window of 1 frame holds 6 of the moves.
        assert_eq!(shown(&frames, 0).marked, vec![[0; MARKS]; 9]);
    }

    #[test]
    fn rising_and_falling_edges_agree_over_the_window_when_they_move_the_same_way() {
        // What the window sums of the tile in the middle and its neighbourhood make of edges
        // that moved, in the order falling back, falling forward, rising back, rising forward.
        let agreed = |moves: [u32; 4]| {
            let mut window = shown(&[STILL], 14);
            let mut along = [0; EDGE_MOVES];
            for ((rising, forward), count) in
                [(false, false), (false, true), (true, false), (true, true)]
                    .into_iter()
                    .zip(moves)
            {
                along[edge_move(ROWS, rising, forward)] = count;
            }
            window.moved[4] = [flow_of(&along); 2];
            window.mark_edges(2, 1);
            window.marked[4][AGREED]
        };
        // 10 edges one way agree and 9 do not, whatever their kind.
        assert_eq!(agreed([0, 5, 0, 5]), 2);
        assert_eq!(agreed([0, 5, 0, 4]), 0);
        assert_eq!(agreed([10, 0, 0, 0]), 2);
        // Rising edges that move one way and falling ones that move the other are stripes that
        // change width, and no flow.
        assert_eq!(agreed([0, 20, 20, 0]), 0);
        // At most a quarter as many may move against the way as with it: 10 against 40, and not
        // 11, though 40 against 11 agree by the sign test.
        assert_eq!(agreed([0, 40, 10, 0]), 2);
        assert_eq!(agreed([0, 40, 11, 0]), 0);
        assert_eq!(agreed_way(11, 40), Some(1));
    }

    #[test]
    fn edges_along_two_directions_count_apart() {
        // A pan across stripes halfway between the rows and the diagonal from the top right to
        // the bottom left: the pixels found along the rows see their edges move forward, those
        // found along the diagonal see theirs move back, 10 of each kind along each.
        let down_left = Direction::DownLeft.index();
        let mut moves = [0; EDGE_MOVES];
        for rising in [false, true] {
            moves[edge_move(ROWS, rising, true)] = 10;
            moves[edge_move(down_left, rising, false)] = 10;
        }
        let mut window = shown(&[STILL], 14);
        window.moved[4] = [flow_of(&moves); 2];
        window.around[4].moves = moves;
        window.mark_edges(2, 1);
        // The edges went one way along the rows, which hold as many as the diagonal and come
        // first, and each direction keeps its own way, so nothing turned.
        assert_eq!(window.marked[4], [0, 2, 0]);
        assert_eq!(window.way[4][ROWS], [1, 1]);
        assert_eq!(window.way[4][down_left], [-1, -1]);
        // The same moves the next frame are no turn either.
        window.mark_edges(3, 1);
        assert_eq!(window.marked[4], [0, 3, 0]);
    }

    #[test]
    fn edges_that_move_too_few_at_a_frame_turn_over_the_window() {
        // In every frame one more row of the last row of tiles moves forward by a pixel, as in
        // `edges_that_move_a_few_at_a_frame_agree_over_the_window`, and then row by row back:
        // no frame agrees on its own, and the window does, one way and then the other.
        let forward: Vec<_> = (0..=8)
            .map(|rows| Stripes {
                starts: [0, 1],
                split: SIDE - rows,
                shown: true,
            })
            .collect();
        let mut frames = forward.clone();
        frames.extend(forward.iter().rev().skip(1).copied());
        let back = shown(&frames, 4);
        assert_eq!(along_rows(&back), vec![[0, 0]; 9]);
        // At frame 13 the window of 5 frames holds 4 rows that moved back and 1 forward.
        assert_eq!(back.marked[7][TURNED], 13);
        assert_eq!(classes(&back)[7], Class::Changing);
        // Moving forward alone is no turn.
        let one_way = shown(&forward, 4);
        assert_eq!(one_way.marked[7][TURNED], 0);
    }

    #[test]
    fn a_tile_that_held_no_pattern_forgets_the_way_of_its_edges() {
        // The pattern leaves for a frame between the two moves, as at a cut to another scene
        // and back.
        let gone = Stripes {
            shown: false,
            ..STILL
        };
        let window = shown(&[STILL, moved(1), gone, moved(1), STILL, STILL], 14);
        assert_eq!(along_rows(&window), vec![[-1, -1]; 9]);
        assert!(window.marked.iter().all(|marked| marked[TURNED] == 0));
        // The window forgets too: the move forward before the cut is still in it when the
        // pattern moves back 5 pixels after it.
        let mut frames = vec![STILL, moved(1), gone, moved(5)];
        frames.extend((0..5).rev().map(moved));
        let window = shown(&frames, 14);
        assert!(window.marked.iter().all(|marked| marked[TURNED] == 0));
    }

    #[test]
    fn the_window_takes_a_way_again_once_it_holds_no_frame_from_before_the_tile_forgot() {
        let mut moves = [0; EDGE_MOVES];
        for rising in [false, true] {
            moves[edge_move(ROWS, rising, true)] = 10;
        }
        let mut window = shown(&[STILL], 14);
        window.moved[4] = [flow_of(&moves); 2];
        window.window_ways[4].forgot = 5;
        window.mark_edges(19, 5);
        assert_eq!(window.window_ways[4].way[ROWS], 0);
        window.mark_edges(20, 6);
        assert_eq!(window.window_ways[4].way[ROWS], 1);
    }

    #[test]
    fn edges_that_move_opposite_ways_in_one_neighbourhood_do_not_agree() {
        // The upper 24 rows of the frame move forward and the lower 24 back. The neighbours of
        // the tile in the middle are the whole frame: as many edges each way, and the tile itself
        // holds 8 rows of each half.
        let apart = Stripes {
            starts: [1, 15],
            ..STILL
        };
        let window = shown(&[STILL, apart], 14);
        assert_eq!(along_rows(&window)[4], [0, 0]);
        // The tile above it counts rows 0 to 31, 24 of them forward, and the tile below it rows
        // 16 to 47, 24 of them back.
        assert_eq!(along_rows(&window)[1], [1, 1]);
        assert_eq!(along_rows(&window)[7], [-1, -1]);
    }

    #[test]
    fn the_edges_of_a_tile_alone_agree_where_its_neighbourhood_does_not() {
        // The upper 16 rows move forward and the 32 below them back. The tile in the middle of
        // the upper row counts rows 0 to 31 among its neighbours, 16 each way, and its own 16
        // rows all moved forward.
        let apart = Stripes {
            starts: [1, 15],
            split: 16,
            ..STILL
        };
        let window = shown(&[STILL, apart], 14);
        assert_eq!(along_rows(&window)[1], [1, 1]);
        // The tile in the middle counts the whole frame, 32 of 48 rows back.
        assert_eq!(along_rows(&window)[4], [-1, -1]);
    }

    #[test]
    fn a_pixel_whose_stripe_has_no_end_in_reach_reads_no_end() {
        // A frame of pixels that are all `to_start` and `to_end` samples from the ends of their
        // stripe: what the tile in the middle read, and the classes.
        let read = |to_start: u16, to_end: u16| {
            let map = vec![MapPixel::on_stripe(true, 0, 0).reaching(to_start, to_end); SIDE * SIDE];
            let luminance = vec![0; SIDE * SIDE];
            let mut window = MotionWindow::new(Tiles::new(16, SIDE, SIDE), SIDE, SIDE * SIDE);
            let planes = Planes {
                before: None,
                now: &map,
                last_and_gap: None,
                luminance: &luminance,
                width: SIDE,
                critical: CRITICAL,
            };
            window.push(1, planes, 0, &Bands::new(SIDE));
            (window.seen[4].read[ENDLESS], classes(&window))
        };
        // `OUT_OF_REACH` from either end is out of reach, a sample less from one of them is not.
        let near = super::OUT_OF_REACH - 1;
        assert_eq!(
            read(super::OUT_OF_REACH, super::OUT_OF_REACH),
            (256, vec![Class::Changing; 9])
        );
        assert_eq!(
            read(near, super::OUT_OF_REACH),
            (0, vec![Class::Stationary; 9])
        );
        assert_eq!(
            read(super::OUT_OF_REACH, near),
            (0, vec![Class::Stationary; 9])
        );
    }

    #[test]
    fn a_tile_without_pattern_pixels_is_stationary_whatever_was_read() {
        let mut window = two_tiles(sums(0, 0, 0, 0, 0), sums(0, 0, 0, 0, 0));
        window.present = vec![0, 100];
        assert_eq!(window.class(0, Still::default()), Class::Stationary);
    }

    #[test]
    fn a_flowing_tile_is_changing_when_the_tile_its_stripes_continue_into_turns_back() {
        // The top tile's flips are all back: its pixels sat at the start of their stripes,
        // which continue into the bottom tile. There, half the flips go each way.
        let end = sums(60, 60, 0, 0, 0);
        let window = two_tiles(end, sums(100, 40, 40, 20, 0));
        assert_eq!(classify(&end, 100), Class::Flowing);
        assert_eq!(window.class(0, Still::default()), Class::Changing);
        // Together 75 with and 18 against still flow; 19 against do not.
        assert_eq!(
            two_tiles(end, sums(40, 15, 18, 0, 0)).class(0, Still::default()),
            Class::Flowing
        );
        assert_eq!(
            two_tiles(end, sums(40, 15, 19, 0, 0)).class(0, Still::default()),
            Class::Changing
        );
    }

    #[test]
    fn a_flowing_tile_is_judged_only_with_the_tile_ahead_of_it() {
        // Forward flips sat at the end of their stripes, which continue upwards, outside the
        // frame here. The bottom tile turns back, and the top one keeps flowing.
        let end = sums(60, 0, 60, 0, 0);
        assert_eq!(
            two_tiles(end, sums(100, 40, 40, 20, 0)).class(0, Still::default()),
            Class::Flowing
        );
        // A drift: the tile ahead flips the same way, deep flips or not.
        assert_eq!(
            two_tiles(sums(60, 60, 0, 0, 0), sums(100, 50, 0, 50, 0)).class(0, Still::default()),
            Class::Flowing
        );
        // A tile ahead that flows the other way turns the tile back too.
        assert_eq!(
            two_tiles(sums(60, 60, 0, 0, 0), sums(300, 0, 300, 0, 0)).class(0, Still::default()),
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
            window(with_moves(still, 40, 11, 0)).class(0, Still::default()),
            Class::Changing
        );
        // At most a quarter against the main way is no turn.
        assert_eq!(
            window(with_moves(still, 40, 10, 0)).class(0, Still::default()),
            Class::Stationary
        );
        // Fewer than half of the pattern pixels moved.
        assert_eq!(
            window(with_moves(still, 30, 19, 0)).class(0, Still::default()),
            Class::Stationary
        );
        // Exactly half did.
        assert_eq!(
            window(with_moves(still, 30, 20, 0)).class(0, Still::default()),
            Class::Changing
        );
        // Flips count toward both: 11 back flips and 40 moves forward.
        assert_eq!(
            window(with_moves(sums(11, 11, 0, 0, 0), 0, 40, 0)).class(0, Still::default()),
            Class::Changing
        );
    }

    #[test]
    fn a_flowing_tile_whose_stripes_move_to_and_fro_is_changing() {
        // The end tile of a pattern whose cut stripe is narrower than the next: only the flips
        // of one way have a side, and the stripe moves show both ways.
        let one_sided = sums(60, 0, 30, 0, 0);
        let still = sums(0, 0, 0, 0, 0);
        assert_eq!(
            two_tiles(one_sided, still).class(0, Still::default()),
            Class::Flowing
        );
        assert_eq!(
            two_tiles(with_moves(one_sided, 40, 20, 0), still).class(0, Still::default()),
            Class::Changing
        );
        // Moves the same way as the flips leave it flowing.
        assert_eq!(
            two_tiles(with_moves(one_sided, 0, 60, 0), still).class(0, Still::default()),
            Class::Flowing
        );
    }

    #[test]
    fn stripes_that_change_width_as_often_as_they_move_are_noise() {
        // 51 moves of both ends, and up to a quarter of that many stripes resized.
        let still = sums(0, 0, 0, 0, 0);
        let window = |resized| {
            two_tiles(with_moves(still, 40, 11, resized), still).class(0, Still::default())
        };
        assert_eq!(window(12), Class::Changing);
        assert_eq!(window(13), Class::Stationary);
    }

    #[test]
    fn stripe_moves_never_make_a_tile_flow() {
        // A slow drift: every pixel's stripe moved one way, and fewer than half flipped.
        let drift = with_moves(sums(20, 20, 0, 0, 0), 300, 0, 0);
        assert_eq!(classify(&drift, 100), Class::Stationary);
        assert_eq!(
            two_tiles(drift, sums(0, 0, 0, 0, 0)).class(0, Still::default()),
            Class::Stationary
        );
    }

    #[test]
    fn a_tile_whose_pixels_return_is_changing_whatever_it_flips() {
        assert_eq!(classify(&sums(100, 100, 0, 0, 50), 100), Class::Changing);
        assert_eq!(classify(&sums(0, 0, 0, 0, 50), 100), Class::Changing);
        assert_eq!(classify(&sums(0, 0, 0, 0, 49), 100), Class::Stationary);
    }
    // These map-level controls test mark association, not spatial pattern admission.
    #[test]
    fn unrelated_support_does_not_extend_another_directions_turn() {
        let anchor = 16 * SIDE + 16;
        for retain_unrelated in [false, true] {
            let mut maps: Vec<_> = [STILL, moved(1), STILL]
                .into_iter()
                .map(Stripes::map)
                .collect();
            let unrelated = MapPixel::on_stripe(true, 3, 4).along(Direction::DownRight);
            for map in &mut maps {
                map[anchor] = unrelated;
            }
            let mut window = shown_maps(&maps, 14);
            assert_eq!(window.marked[4][TURNED], 3);
            assert_eq!(window.way[4][Direction::DownRight.index()], [0, 0]);
            let mut replaced: Vec<_> = (0..SIDE * SIDE)
                .map(|pixel| {
                    let along = pixel / SIDE % 16;
                    let start = u8::try_from(along % 8).expect("within stripe");
                    MapPixel::on_stripe(along < 8, start, 7 - start).along(Direction::Columns)
                })
                .collect();
            if retain_unrelated {
                replaced[anchor] = unrelated;
            }
            let luminance = vec![0; SIDE * SIDE];
            let bands = Bands::new(SIDE);
            for (number, oldest, before) in
                [(4, 1, maps[2].as_slice()), (20, 6, replaced.as_slice())]
            {
                window.push_with_turn_memory(
                    number,
                    Planes {
                        before: Some(before),
                        now: &replaced,
                        last_and_gap: None,
                        luminance: &luminance,
                        width: SIDE,
                        critical: CRITICAL,
                    },
                    oldest,
                    1,
                    &bands,
                );
            }
            assert_eq!(window.marked[4][TURNED], 3);
            assert_eq!(
                window.readable[4] & super::bit(TURNED),
                0,
                "unrelated surviving diagonal match: {retain_unrelated}"
            );
            assert_eq!(
                window.extended_turns[4], 0,
                "no originating direction continues, unrelated match: {retain_unrelated}"
            );
        }
    }

    #[test]
    fn old_pulse_refresh_does_not_rearm_extended_memory_after_replacement() {
        let maps = STILL.map();
        let bands = Bands::new(SIDE);
        let mut window = MotionWindow::new(Tiles::new(16, SIDE, SIDE), SIDE, SIDE * SIDE);
        for (number, light) in [(1, 100), (2, 100), (3, 50), (4, 100)] {
            let luminance: Vec<_> = maps
                .iter()
                .map(|m| {
                    if m.light() {
                        light * LUMINANCE_UNITS_PER_CD_M2
                    } else {
                        0
                    }
                })
                .collect();
            window.push_with_turn_memory(
                number,
                Planes {
                    before: (number > 1).then_some(maps.as_slice()),
                    now: &maps,
                    last_and_gap: None,
                    luminance: &luminance,
                    width: SIDE,
                    critical: CRITICAL,
                },
                1,
                1,
                &bands,
            );
        }
        assert_eq!(
            window.marked[4][TURNED], 4,
            "an observed pulse before replacement"
        );
        let replaced: Vec<_> = (0..SIDE * SIDE)
            .map(|pixel| {
                let along = pixel / SIDE % 16;
                let start = u8::try_from(along % 8).expect("within stripe");
                MapPixel::on_stripe(along < 8, start, 7 - start).along(Direction::Columns)
            })
            .collect();
        let luminance: Vec<_> = replaced
            .iter()
            .map(|m| {
                if m.light() {
                    100 * LUMINANCE_UNITS_PER_CD_M2
                } else {
                    0
                }
            })
            .collect();
        window.push_with_turn_memory(
            5,
            Planes {
                before: Some(&maps),
                now: &replaced,
                last_and_gap: None,
                luminance: &luminance,
                width: SIDE,
                critical: CRITICAL,
            },
            1,
            1,
            &bands,
        );
        assert_eq!(
            window.frames.back().expect("frame5").counters[4][super::PULSED],
            0
        );
        assert_eq!(
            window.marked[4][TURNED], 5,
            "the retained pulse sum refreshed the date"
        );
        assert_eq!(window.marked[4][PULSING], 5);
        window.push_with_turn_memory(
            21,
            Planes {
                before: Some(&replaced),
                now: &replaced,
                last_and_gap: None,
                luminance: &luminance,
                width: SIDE,
                critical: CRITICAL,
            },
            7,
            1,
            &bands,
        );
        assert_eq!(
            window.readable[4] & super::bit(TURNED),
            0,
            "a refresh from pre-replacement pulse evidence must not regain the extra lifetime"
        );
        assert_eq!(
            window.extended_turns[4], 0,
            "no observed frame turn to extend"
        );
    }

    fn scanner_replacement_maps() -> (Vec<Vec<MapPixel>>, Vec<Vec<u32>>) {
        use crate::pattern::{
            band::Band,
            frame_map::{self, MapRule},
            scan::Chains,
        };
        use crate::viewing_condition::ViewingCondition;
        let (width, height) = (1920, 1080);
        let band = Band::new(ViewingCondition::Default, 1920, 1080);
        let tiles = Tiles::new(band.tile, width, height);
        let bands = Bands::new(width);
        let mut chains = Chains::new(width, height);
        let mut staged = Vec::new();
        let mut roles = Vec::new();
        let mut maps = Vec::new();
        let mut levels = Vec::new();
        for frame in [0, 15, 45, 50] {
            let luminance: Vec<_> = (0..width * height)
                .map(|pixel| {
                    let (x, y) = (pixel % width, pixel / width);
                    let replaced = frame >= 45 && y % 16 >= 12;
                    let along = if replaced && frame < 50 { y } else { x };
                    let period = if replaced && frame >= 50 { 24 } else { 20 };
                    let shift = usize::from(frame == 15);
                    let cd = if !(96..696).contains(&x) {
                        50
                    } else if (along + shift) % period < period / 2 {
                        200
                    } else {
                        0
                    };
                    cd * LUMINANCE_UNITS_PER_CD_M2
                })
                .collect();
            let mut map = vec![MapPixel::default(); width * height];
            frame_map::build(
                &mut chains,
                |chains: &mut Chains, direction| {
                    chains.scan(direction, &luminance, CRITICAL, &band, &bands, &mut staged);
                },
                tiles,
                MapRule {
                    strong_pairs: 6,
                    finest: band.finest,
                    checkerboards_exempt: true,
                    dot_pitch: None,
                },
                &bands,
                &mut map,
                &mut roles,
            );
            maps.push(map);
            levels.push(luminance);
        }
        let sample = 332 * width + 320;
        let initial = maps[0][sample];
        let replacement = maps[3][sample];
        assert!(initial.pairs > 0 && replacement.pairs > 0);
        assert!(initial.period() > 0 && replacement.period() > 0);
        assert_eq!((initial.primary(), replacement.primary()), (ROWS, ROWS));
        assert_eq!((initial.to_start, initial.to_end), (0, 9));
        assert_eq!((replacement.to_start, replacement.to_end), (8, 3));
        (maps, levels)
    }

    #[test]
    fn scanner_replacement_cannot_inherit_an_extended_turn() {
        use crate::pattern::band::Band;
        use crate::viewing_condition::ViewingCondition;
        let (width, height) = (1920, 1080);
        let band = Band::new(ViewingCondition::Default, 1920, 1080);
        let tiles = Tiles::new(band.tile, width, height);
        let bands = Bands::new(width);
        let (maps, levels) = scanner_replacement_maps();
        let tile = tiles.of(320, 320);
        let mut window = MotionWindow::new(tiles, width, width * height);
        let phase = |frame| match frame {
            0..15 | 30..45 => 0,
            15..30 => 1,
            45..50 => 2,
            _ => 3,
        };
        for frame in 0_u32..65 {
            let now = phase(frame);
            window.push_with_turn_memory(
                frame + 1,
                Planes {
                    before: (frame > 0).then(|| maps[phase(frame - 1)].as_slice()),
                    now: &maps[now],
                    last_and_gap: None,
                    luminance: &levels[now],
                    width,
                    critical: CRITICAL,
                },
                (frame + 1).saturating_sub(14).max(1),
                (frame + 1).saturating_sub(29).max(1),
                &bands,
            );
            if frame == 44 {
                assert_eq!(
                    window.extended_turns[tile] & super::bit(ROWS),
                    1,
                    "the original support has an eligible retained reversal before replacement"
                );
            }
            if frame == 59 {
                assert!(window.present[tile] > 0, "replacement remains admitted");
                assert_eq!(window.window_ways[tile].frame_turn[ROWS].0, 31);
                assert_eq!(window.readable[tile] & super::bit(TURNED), 0);
                assert_eq!(
                    window.extended_turns[tile] & super::bit(ROWS),
                    0,
                    "new scanner-admitted stripes must not inherit the turn at frame 31"
                );
            }
        }

        // Replacement coincides with the opposing move. Continuity must cover the earlier
        // observation too, rather than beginning at the newly observed reversal.
        let mut window = MotionWindow::new(tiles, width, width * height);
        let phase = |frame| match frame {
            0..15 => 0,
            15..20 => 1,
            _ => 2,
        };
        for frame in 0_u32..23 {
            let now = phase(frame);
            window.push_with_turn_memory(
                frame + 1,
                Planes {
                    before: (frame > 0).then(|| maps[phase(frame - 1)].as_slice()),
                    now: &maps[now],
                    last_and_gap: None,
                    luminance: &levels[now],
                    width,
                    critical: CRITICAL,
                },
                (frame + 1).saturating_sub(14).max(1),
                1,
                &bands,
            );
            if frame == 19 {
                assert!(
                    window.observations[tile][ROWS]
                        .iter()
                        .flatten()
                        .any(|observation| observation.at > 0)
                );
            }
            if frame == 21 {
                assert!(window.present[tile] > 0);
                assert_eq!(
                    window.window_ways[tile].frame_turn[ROWS].0, 21,
                    "the legacy rule observes the opposing movement"
                );
                assert_eq!(
                    window.extended_turns[tile] & super::bit(ROWS),
                    0,
                    "the replacement broke the earlier observation's support"
                );
            }
        }
    }

    #[test]
    fn extra_turn_requires_the_same_kind_and_vote_scope() {
        for (first_scope, second_scope, first_kind, second_kind, expected) in [
            (0, 0, 0, 0, 3),
            (1, 1, 1, 1, 3),
            (0, 1, 0, 0, 0),
            (1, 0, 0, 0, 0),
            (1, 1, 0, 1, 0),
        ] {
            let mut window = MotionWindow::new(Tiles::new(16, SIDE, SIDE), SIDE, SIDE * SIDE);
            window
                .around
                .resize(window.tiles.count(), super::Seen::default());
            window.present[4] = 256;
            for (at, scope, kind, forward) in [
                (2, first_scope, first_kind, false),
                (3, second_scope, second_kind, true),
            ] {
                window.seen.fill(super::Seen::default());
                window.around.fill(super::Seen::default());
                let counts = if scope == 0 {
                    &mut window.seen[4]
                } else {
                    &mut window.around[4]
                };
                counts.moves[edge_move(ROWS, kind == 1, forward)] = 16;
                window.mark_edges(at, 1);
            }
            let event = window.retained[4][ROWS][second_scope];
            assert_eq!(event.at, expected);
            if expected > 0 {
                assert_eq!((event.earlier, event.kind), (2, second_kind));
            }
        }
    }

    fn scanned_row_stripes(lengths: &[usize], shift: usize) -> Vec<MapPixel> {
        use crate::pattern::{
            band::Band,
            frame_map::{self, MapRule},
            scan::Chains,
        };
        use crate::viewing_condition::ViewingCondition;
        let (width, height) = (128, 32);
        let band = Band::new(ViewingCondition::Default, 128, 32);
        let bands = Bands::new(width);
        let tiles = Tiles::new(band.tile, width, height);
        let period: usize = lengths.iter().sum();
        let luminance: Vec<_> = (0..width * height)
            .map(|pixel| {
                let mut position = (pixel % width + shift) % period;
                let mut light = true;
                for &length in lengths {
                    if position < length {
                        break;
                    }
                    position -= length;
                    light = !light;
                }
                if light {
                    200 * LUMINANCE_UNITS_PER_CD_M2
                } else {
                    0
                }
            })
            .collect();
        let mut chains = Chains::new(width, height);
        let mut map = vec![MapPixel::default(); width * height];
        frame_map::build(
            &mut chains,
            |chains: &mut Chains, direction| {
                chains.scan(
                    direction,
                    &luminance,
                    CRITICAL,
                    &band,
                    &bands,
                    &mut Vec::new(),
                );
            },
            tiles,
            MapRule {
                strong_pairs: 6,
                finest: band.finest,
                checkerboards_exempt: true,
                dot_pitch: None,
            },
            &bands,
            &mut map,
            &mut Vec::new(),
        );
        map
    }

    #[test]
    fn same_pixel_correspondence_respects_scanner_interval_width() {
        let (width, height) = (128, 32);
        let point = (40, 16);
        let pixel = point.1 * width + point.0;
        let narrow = scanned_row_stripes(&[1, 1, 1, 2, 2, 3, 3, 4, 4, 4, 4, 3, 3, 2, 2, 1], 0);
        let sample = narrow[pixel];
        let alternative = narrow[pixel + 2];
        assert!(sample.pairs > 0 && alternative.pairs > 0);
        assert_eq!((sample.primary(), alternative.primary()), (ROWS, ROWS));
        assert_eq!(
            (
                sample.to_start,
                sample.to_end,
                alternative.to_start,
                alternative.to_end
            ),
            (0, 0, 0, 0)
        );
        assert_eq!(sample.light(), alternative.light());
        assert!(
            sample.period() > 64 && alternative.period() > 64,
            "the actual chain mean admits a two-sample carry despite the narrow local stripes"
        );
        assert!(
            !super::corresponds(sample, point, &narrow, &narrow, width, height),
            "identical single-sample stripes have an ambiguous two-sample alternative"
        );
        for lengths in [&[2, 2][..], &[5, 5][..]] {
            let map = scanned_row_stripes(lengths, 0);
            let moved = scanned_row_stripes(lengths, 1);
            for x in 32..64 {
                let point = (x, 16);
                let pixel = point.1 * width + point.0;
                let sample = map[pixel];
                assert!(sample.pairs > 0 && sample.period() > 0);
                assert_eq!(sample.primary(), ROWS);
                assert!(sample.stripe_width() >= 1);
                let ok = |s, a, b| super::corresponds(s, point, a, b, width, height);
                assert!(ok(sample, &map, &map));
                assert!(ok(sample, &map, &moved));
                assert!(ok(moved[pixel], &moved, &map));
            }
        }
    }

    #[test]
    fn wide_stripes_match_a_two_sample_carry_and_reject_larger_shifts() {
        let (width, height) = (128, 32);
        let wide = scanned_row_stripes(&[5, 5], 0);
        for shift in [2, 3, 4] {
            let shifted = scanned_row_stripes(&[5, 5], shift);
            for x in 32..64 {
                let i = 16 * width + x;
                assert_eq!(
                    super::corresponds(wide[i], (x, 16), &wide, &shifted, width, height),
                    shift == 2,
                    "wide stripe shifted by {shift} at column {x}",
                );
            }
        }
    }
}

#[cfg(test)]
mod retention_tests;

#[cfg(test)]
mod probe_tests {
    use super::*;
    use crate::pattern::scan::tests::CRITICAL;
    use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "generate matching maps, luminance and return histories for the two windows"
    )]
    fn motion_bound_only_credits_tiles_shown_stationary() {
        let mut seed = 0xc254_b378_71da_4099_u64;
        let mut rand = || {
            seed ^= seed << 17;
            seed ^= seed >> 31;
            seed ^= seed << 8;
            seed
        };
        let (width, height) = (32, 24);
        let pixels = width * height;
        let bands = Bands::new(width);
        let mut credited = 0;
        let mut changing = 0;
        for trial in 0..24 {
            let tiles = Tiles::new(4 + (trial % 5), width, height);
            let mut actual = MotionWindow::new(tiles, width, pixels);
            let mut conservative = MotionWindow::uncertain(tiles, width, pixels, 20);
            let mut previous: Vec<MapPixel> = Vec::new();
            let mut prior = vec![0; pixels];
            for n in 1..=75_u32 {
                let oldest = n.saturating_sub(7).max(1);
                let turn_from = n.saturating_sub(15).max(1);
                let mut map = Vec::with_capacity(pixels);
                let mut lum = Vec::with_capacity(pixels);
                for (i, last) in prior.iter_mut().enumerate() {
                    let (x, y) = (i % width, i / width);
                    let band = tiles.of(x, y);
                    let wave = (band + trial as usize) % 7;
                    let shift = match wave {
                        0 => 0,
                        1 => {
                            if n < 30 {
                                0
                            } else {
                                4
                            }
                        }
                        2 => n % 15 / 3,
                        3 => n % 3,
                        4 => n / 12,
                        5 => n % 24 / 5,
                        _ => u32::try_from(rand() % 8).unwrap(),
                    };
                    let random = rand();
                    let coord = if trial % 2 == 0 { x } else { y };
                    let pos = (coord + shift as usize) % 8;
                    let bright = pos < 4;
                    let light = if n % 2 == 0 && wave == 5 { 40 } else { 99 };
                    let delta = u32::try_from(random % 10).unwrap();
                    let v = if bright { light } else { 3 };
                    lum.push((v + delta) * LUMINANCE_UNITS_PER_CD_M2);
                    let empty = (wave == 0 && n == 30)
                        || (wave == 3 && n % 9 == 2)
                        || (wave == 6 && random % 8 < 2);
                    let p = if empty {
                        if n > 1 && previous[i].pairs != 0 {
                            *last = n - 1;
                        }
                        MapPixel::default()
                    } else {
                        let edge = u8::try_from(pos % 4).unwrap();
                        MapPixel::on_stripe(bright, edge, 3 - edge)
                            .along(DIRECTIONS[(trial % 2) as usize])
                            .with_period(128)
                    };
                    map.push(p);
                }
                let frame = Planes {
                    before: if n == 1 { None } else { Some(&previous) },
                    now: &map,
                    last_and_gap: (n > 1).then_some((&prior, oldest)),
                    luminance: &lum,
                    width,
                    critical: CRITICAL,
                };
                actual.push_with_turn_memory(n, frame, oldest, turn_from, &bands);
                if n > 20 {
                    conservative.push_with_turn_memory(n, frame, oldest, turn_from, &bands);
                }
                if n >= 37 {
                    for tile in 0..tiles.count() {
                        if conservative.stationary_upper(tile) {
                            credited += 1;
                            for still in [
                                Still::default(),
                                Still {
                                    unchanged: true,
                                    in_place: true,
                                },
                                Still {
                                    unchanged: false,
                                    in_place: true,
                                },
                            ] {
                                assert_eq!(
                                    actual.class(tile, still),
                                    Class::Stationary,
                                    "trial {trial} frame {n} tile {tile}"
                                );
                            }
                        } else if actual.class(tile, Still::default()) == Class::Changing {
                            changing += 1;
                        }
                    }
                }
                previous = map;
            }
        }
        assert!(credited > 100);
        assert!(changing > 100);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test exercising tile sizes, uncertain init and repeat frames"
    )]
    fn wave192_count_band_tile_role_skipping_matches_full_bit_exact() {
        use super::super::frame_map::TileRole;
        use super::super::motion::SpareTracks;

        // Exercise both 16px tiles (1 tile-row/band) and 8px tiles (2 tile-rows/band) as well as
        // `MotionWindow::uncertain` (UNKNOWN_PENDING initial state) with sparse active tiles
        // moving across bands, alternating empty/active, and repeat frames.
        let width = 96;
        let height = 48;
        let pixels = width * height;
        let bands = Bands::with_threads(width, core::num::NonZeroUsize::new(2).unwrap()).unwrap();

        for (tile_side, start_uncertain) in [(16_usize, false), (8_usize, false), (16_usize, true)]
        {
            let tiles = Tiles::new(u32::try_from(tile_side).unwrap(), width, height);
            let mut full = if start_uncertain {
                MotionWindow::uncertain(tiles, width, pixels, 1)
            } else {
                MotionWindow::new(tiles, width, pixels)
            };
            let mut fast = if start_uncertain {
                MotionWindow::uncertain(tiles, width, pixels, 1)
            } else {
                MotionWindow::new(tiles, width, pixels)
            };
            let mut spare_full = SpareTracks::default();
            let mut spare_fast = SpareTracks::default();

            let mut prev_map = vec![MapPixel::default(); pixels];
            let mut prev_roles = vec![TileRole::Dropped; tiles.count()];
            let mut prev_lum = vec![0_u32; pixels];
            let mut last = vec![0_u32; pixels];

            for n in 1..=18_u32 {
                let is_repeat = n == 6 || n == 7 || n == 14;
                let oldest = n.saturating_sub(6).max(1);
                let turn_from = n.saturating_sub(12).max(1);
                let mut map = vec![MapPixel::default(); pixels];
                let mut roles = vec![TileRole::Dropped; tiles.count()];
                let mut lum = vec![0_u32; pixels];

                if is_repeat {
                    map.clone_from(&prev_map);
                    roles.clone_from(&prev_roles);
                    lum.clone_from(&prev_lum);
                } else {
                    for ty in 0..tiles.rows {
                        for tx in 0..tiles.columns {
                            let active = match n {
                                1..=4 => (tx == 1 && ty == 0) || (tx == 4 && ty == tiles.rows - 1),
                                5 => tx == 2 && ty == 0,
                                8..=10 => (tx == 1 && ty == 0) || (tx == 3 && ty == 1 % tiles.rows),
                                11 => false,
                                12..=15 => {
                                    (tx + usize::try_from(n).unwrap()) % 4 == 0 && ty % 2 == 0
                                }
                                _ => tx == 0 && ty == 0,
                            };
                            if !active {
                                continue;
                            }
                            roles[ty * tiles.columns + tx] = TileRole::Pattern;
                            let y0 = ty * tile_side;
                            let y1 = (y0 + tile_side).min(height);
                            let x0 = tx * tile_side;
                            let x1 = (x0 + tile_side).min(width);
                            for y in y0..y1 {
                                for x in x0..x1 {
                                    let idx = y * width + x;
                                    let pos = (x + usize::try_from(n).unwrap()) % 4;
                                    let light = pos < 2;
                                    let v = if light { 90 } else { 5 };
                                    lum[idx] = v * LUMINANCE_UNITS_PER_CD_M2;
                                    let edge = u8::try_from(pos % 2).unwrap();
                                    map[idx] = MapPixel::on_stripe(light, edge, 1 - edge)
                                        .along(DIRECTIONS[0])
                                        .with_period(64);
                                }
                            }
                        }
                    }
                    if n > 1 {
                        for i in 0..pixels {
                            if prev_map[i].pairs != 0 && map[i].pairs == 0 {
                                last[i] = n - 1;
                            }
                        }
                    }
                }
                let mut now_bands = [0_u64; 2];
                for y in 0..height {
                    if map[y * width..(y + 1) * width].iter().any(|m| m.pairs != 0) {
                        let b = y / crate::bands::BAND_ROWS;
                        now_bands[b >> 6] |= 1_u64 << (b & 63);
                    }
                }
                let frame = Planes {
                    before: if n == 1 { None } else { Some(&prev_map) },
                    now: &map,
                    last_and_gap: (n > 1 && !is_repeat).then_some((&last, oldest)),
                    luminance: &lum,
                    width,
                    critical: CRITICAL,
                };
                full.push_sharing_tracks_with_roles(
                    n,
                    frame,
                    is_repeat,
                    oldest,
                    turn_from,
                    &bands,
                    &mut spare_full,
                    true,
                    Some(now_bands),
                    None,
                    None,
                );
                let before_roles = (n > 1).then_some(if is_repeat {
                    roles.as_slice()
                } else {
                    prev_roles.as_slice()
                });
                fast.push_sharing_tracks_with_roles(
                    n,
                    frame,
                    is_repeat,
                    oldest,
                    turn_from,
                    &bands,
                    &mut spare_fast,
                    true,
                    Some(now_bands),
                    Some((roles.as_slice(), before_roles)),
                    None,
                );

                assert_eq!(
                    fast.counts(),
                    full.counts(),
                    "tile_side={tile_side} uncertain={start_uncertain} frame {n}: counts mismatch"
                );
                let still = vec![Still::default(); tiles.count()];
                let mut cls_full = vec![Class::Stationary; tiles.count()];
                let mut cls_fast = vec![Class::Stationary; tiles.count()];
                let ch_full = full.classes(&still, &mut cls_full);
                let ch_fast = fast.classes(&still, &mut cls_fast);
                assert_eq!(
                    (ch_fast, &cls_fast),
                    (ch_full, &cls_full),
                    "tile_side={tile_side} uncertain={start_uncertain} frame {n}: classes mismatch"
                );

                if !is_repeat {
                    prev_map = map;
                    prev_roles = roles;
                    prev_lum = lum;
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "multi-regime differential test covering skip-window counters and support masks"
    )]
    fn wave197_skip_window_counters_support_mask_and_before_dropped_match_full_bit_exact() {
        use super::SpareTracks;
        use crate::pattern::frame_map::TileRole;
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use core::num::NonZeroUsize;

        let width = 96_usize;
        let height = 64_usize;
        let pixels = width * height;
        let tiles = Tiles::new(16, width, height);
        // Simulate 25fps: WINDOW = 13 frames (0.5s), TURN_MEMORY = 25 frames (1.0s).
        // Query frames at 45..=50 (and again at 90..=95), eliding window counters whenever
        // `n < oldest_within(next_cur, TURN_MEMORY)`.
        let queried_windows: [(u32, u32); 2] = [(45, 50), (90, 95)];
        let is_queried = |n: u32| {
            queried_windows
                .iter()
                .any(|&(lo, hi)| (lo..=hi).contains(&n))
        };
        let next_queried = |n: u32| -> Option<u32> {
            queried_windows
                .iter()
                .flat_map(|&(lo, hi)| lo..=hi)
                .find(|&q| q > n)
        };

        for threads in [1_usize, 4] {
            let bands =
                Bands::with_threads(width, NonZeroUsize::new(threads).expect("non-zero")).unwrap();
            let mut full = MotionWindow::new(tiles, width, pixels);
            let mut fast = MotionWindow::new(tiles, width, pixels);
            let mut spare_full = SpareTracks::default();
            let mut spare_fast = SpareTracks::default();
            let mut prev_map = vec![MapPixel::default(); pixels];
            let mut prev_roles = vec![TileRole::Dropped; tiles.count()];
            let mut prev_lum = vec![0_u32; pixels];
            let mut last = vec![0_u32; pixels];

            for n in 1..=96_u32 {
                let oldest = n.saturating_sub(12).max(1);
                let turn_from = n.saturating_sub(24).max(1);
                let is_repeat = n == 15 || n == 46 || n == 70;
                let mut map = vec![MapPixel::default(); pixels];
                let mut roles = vec![TileRole::Dropped; tiles.count()];
                let mut lum = vec![0_u32; pixels];

                if is_repeat {
                    map.clone_from(&prev_map);
                    roles.clone_from(&prev_roles);
                    lum.clone_from(&prev_lum);
                } else {
                    // Tiles oscillate, drift, reverse, pulse, disappear and reappear across
                    // far-history and queried regimes to exercise every branch:
                    // - tile (0,0): oscillating drift + reversal (triggers observations + retained)
                    // - tile (2,1): appears/disappears (exercises before_dropped & dropped support clear)
                    // - tile (4,2): stationary pulsing stripe (exercises unbounded track.level memory)
                    // - tile (1,3): slow stripe_move (exercises unbounded pending memory)
                    let active_tiles = [
                        (0_usize, 0_usize, true),
                        (1, 0, true),
                        (2, 1, (n % 7) < 4),
                        (4, 2, true),
                        (1, 3, true),
                    ];
                    for &(tx, ty, on) in &active_tiles {
                        if !on {
                            continue;
                        }
                        roles[ty * tiles.columns + tx] = TileRole::Pattern;
                        let x0 = tx * tiles.side;
                        let y0 = ty * tiles.side;
                        let phase: usize = match (tx, ty) {
                            (0 | 1, 0) => {
                                // Drift forward for 6 frames, then reverse for 6 frames.
                                let cyc = (n as usize) % 12;
                                if cyc < 6 { cyc } else { 12 - cyc }
                            }
                            (1, 3) => (n as usize / 3) % 4,
                            _ => 0,
                        };
                        let bright_cd = if (tx, ty) == (4, 2) && (n % 8) >= 4 {
                            160
                        } else {
                            80
                        };
                        let dark_cd = 10_u32;
                        for dy in 0..tiles.side {
                            let y = y0 + dy;
                            for dx in 0..tiles.side {
                                let x = x0 + dx;
                                let idx = y * width + x;
                                let pos = (x + phase) % 6;
                                let light = pos < 3;
                                let to_start = u8::try_from(pos % 3).unwrap();
                                let to_end = 2 - to_start;
                                map[idx] = MapPixel::on_stripe(light, to_start, to_end)
                                    .along(DIRECTIONS[0])
                                    .with_period(96);
                                lum[idx] = (if light { bright_cd } else { dark_cd })
                                    * LUMINANCE_UNITS_PER_CD_M2;
                            }
                        }
                    }
                    if n > 1 {
                        for i in 0..pixels {
                            if prev_map[i].pairs != 0 && map[i].pairs == 0 {
                                last[i] = n - 1;
                            }
                        }
                    }
                }
                let mut now_bands = [0_u64; 2];
                for y in 0..height {
                    if map[y * width..(y + 1) * width].iter().any(|m| m.pairs != 0) {
                        let b = y / crate::bands::BAND_ROWS;
                        now_bands[b >> 6] |= 1_u64 << (b & 63);
                    }
                }
                let frame = Planes {
                    before: if n == 1 { None } else { Some(&prev_map) },
                    now: &map,
                    last_and_gap: (n > 1 && !is_repeat).then_some((&last, oldest)),
                    luminance: &lum,
                    width,
                    critical: CRITICAL,
                };
                full.push_sharing_tracks_with_roles(
                    n,
                    frame,
                    is_repeat,
                    oldest,
                    turn_from,
                    &bands,
                    &mut spare_full,
                    true,
                    Some(now_bands),
                    None,
                    None,
                );
                let cur = is_queried(n);
                let skip_counters =
                    !cur && next_queried(n).is_none_or(|q| n < q.saturating_sub(24).max(1));
                let before_roles = (n > 1).then_some(if is_repeat {
                    roles.as_slice()
                } else {
                    prev_roles.as_slice()
                });
                let fast_frame = Planes {
                    last_and_gap: if skip_counters {
                        None
                    } else {
                        frame.last_and_gap
                    },
                    ..frame
                };
                fast.push_sharing_tracks_with_options(
                    n,
                    fast_frame,
                    is_repeat,
                    oldest,
                    turn_from,
                    &bands,
                    &mut spare_fast,
                    cur,
                    skip_counters,
                    Some(now_bands),
                    Some((roles.as_slice(), before_roles)),
                    None,
                );
                assert_eq!(
                    fast.counts(),
                    full.counts(),
                    "threads={threads} frame={n}: counts mismatch"
                );
                assert_eq!(
                    fast.tracks, full.tracks,
                    "threads={threads} frame={n}: tracks mismatch"
                );
                assert_eq!(
                    fast.pending, full.pending,
                    "threads={threads} frame={n}: pending mismatch"
                );
                if cur {
                    assert_eq!(
                        fast.sums, full.sums,
                        "threads={threads} frame={n}: sums mismatch on queried frame"
                    );
                    assert_eq!(
                        fast.readable, full.readable,
                        "threads={threads} frame={n}: readable mismatch on queried frame"
                    );
                    assert_eq!(
                        fast.extended_turns, full.extended_turns,
                        "threads={threads} frame={n}: extended_turns mismatch on queried frame"
                    );
                    let still = vec![Still::default(); tiles.count()];
                    let mut cls_full = vec![Class::Stationary; tiles.count()];
                    let mut cls_fast = vec![Class::Stationary; tiles.count()];
                    let ch_full = full.classes(&still, &mut cls_full);
                    let ch_fast = fast.classes(&still, &mut cls_fast);
                    assert_eq!(
                        (ch_fast, &cls_fast),
                        (ch_full, &cls_full),
                        "threads={threads} frame={n}: classes mismatch on queried frame"
                    );
                }
                if !is_repeat {
                    prev_map = map;
                    prev_roles = roles;
                    prev_lum = lum;
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 205 differential fuzz verifying MotionWindow active-band filtering, SpareTracks spare_roles ping-pong, retained skip, and Stillness tile skip"
    )]
    fn wave205_motion_active_band_filter_spare_roles_and_still_tile_skip_bit_exact() {
        use super::super::frame_map::{MapPixel, TileRole, Tiles};
        use super::super::still::{Observed, Still, StillMode, Stillness};
        use super::SpareTracks;
        use crate::bands::{BAND_ROWS, Bands};
        use crate::pattern::GreyCodes;
        use std::num::NonZeroUsize;
        use std::sync::Arc;

        // Deterministic PRNG (xorshift64) for differential fuzzing.
        let mut seed = 0x5EED_2050_A1B2_C3D4_u64;
        let mut next_u64 = || -> u64 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };

        let width = 128_usize;
        let height = 96_usize; // 6 bands
        let pixels = width * height;
        let bands = Bands::with_threads(width, NonZeroUsize::new(4).unwrap()).unwrap();

        // Part A: Differential fuzz of MotionWindow active-band job filtering, SpareTracks
        // `spare_roles` ping-pong (with TWO detectors sharing ONE SpareTracks, including
        // different tile grids 16px and 24px!), and `skip_window_counters` `retained` elision.
        let tiles_a = Tiles::new(16, width, height);
        let tiles_b = Tiles::new(24, width, height);
        let mut full_a = MotionWindow::new(tiles_a, width, pixels);
        let mut fast_a = MotionWindow::new(tiles_a, width, pixels);
        let mut full_b = MotionWindow::new(tiles_b, width, pixels);
        let mut fast_b = MotionWindow::new(tiles_b, width, pixels);
        let mut shared_spare_fast = SpareTracks::default();

        let mut prev_map_a = vec![MapPixel::default(); pixels];
        let mut prev_roles_a = vec![TileRole::Dropped; tiles_a.count()];
        let mut prev_map_b = vec![MapPixel::default(); pixels];
        let mut prev_roles_b = vec![TileRole::Dropped; tiles_b.count()];
        let mut prev_lum = vec![20 * 65_536_u32; pixels];
        let query_frame = 55_u32;
        let turn_start = query_frame - 25; // TURN_MEMORY = 25 frames at 25fps

        for n in 1_u32..=75 {
            let oldest = n.saturating_sub(12).max(1);
            let turn_from = n.saturating_sub(24).max(1);
            let is_repeat = n > 1 && n % 11 == 0;
            let (map_a, roles_a, bands_a, map_b, roles_b, bands_b, lum) = if is_repeat {
                let mut ba = [0_u64; 2];
                for y in 0..height {
                    if prev_map_a[y * width..(y + 1) * width]
                        .iter()
                        .any(|m| m.pairs != 0)
                    {
                        ba[(y / BAND_ROWS) >> 6] |= 1_u64 << ((y / BAND_ROWS) & 63);
                    }
                }
                let mut bb = [0_u64; 2];
                for y in 0..height {
                    if prev_map_b[y * width..(y + 1) * width]
                        .iter()
                        .any(|m| m.pairs != 0)
                    {
                        bb[(y / BAND_ROWS) >> 6] |= 1_u64 << ((y / BAND_ROWS) & 63);
                    }
                }
                (
                    prev_map_a.clone(),
                    prev_roles_a.clone(),
                    ba,
                    prev_map_b.clone(),
                    prev_roles_b.clone(),
                    bb,
                    prev_lum.clone(),
                )
            } else {
                let mut ma = vec![MapPixel::default(); pixels];
                let mut ra = vec![TileRole::Dropped; tiles_a.count()];
                let mut ba = [0_u64; 2];
                let mut mb = vec![MapPixel::default(); pixels];
                let mut rb = vec![TileRole::Dropped; tiles_b.count()];
                let mut bb = [0_u64; 2];
                let mut l = vec![20 * 65_536_u32; pixels];
                let phase = usize::try_from(n % 4).unwrap_or(0);
                // Sparse random active tiles for A (16px) and disjoint/overlapping tiles for B (24px)
                for ty in 0..tiles_a.rows {
                    for tx in 0..tiles_a.columns {
                        if (next_u64() % 5) == 0 {
                            ra[ty * tiles_a.columns + tx] = TileRole::Pattern;
                            let y0 = ty * tiles_a.side;
                            let y1 = (y0 + tiles_a.side).min(height);
                            let x0 = tx * tiles_a.side;
                            let x1 = (x0 + tiles_a.side).min(width);
                            for y in y0..y1 {
                                ba[(y / BAND_ROWS) >> 6] |= 1_u64 << ((y / BAND_ROWS) & 63);
                                for x in x0..x1 {
                                    let stripe = usize::midpoint(x, phase);
                                    let light = stripe.is_multiple_of(2);
                                    let off = u8::try_from((x + phase) % 2).unwrap_or(0);
                                    ma[y * width + x] = MapPixel::on_stripe(light, off, 1 - off);
                                    l[y * width + x] =
                                        if light { 120 * 65_536 } else { 20 * 65_536 };
                                }
                            }
                        }
                    }
                }
                for ty in 0..tiles_b.rows {
                    for tx in 0..tiles_b.columns {
                        if (next_u64() % 4) == 0 {
                            rb[ty * tiles_b.columns + tx] = TileRole::Pattern;
                            let y0 = ty * tiles_b.side;
                            let y1 = (y0 + tiles_b.side).min(height);
                            let x0 = tx * tiles_b.side;
                            let x1 = (x0 + tiles_b.side).min(width);
                            for y in y0..y1 {
                                bb[(y / BAND_ROWS) >> 6] |= 1_u64 << ((y / BAND_ROWS) & 63);
                                for x in x0..x1 {
                                    let stripe = usize::midpoint(y, phase);
                                    let light = stripe.is_multiple_of(2);
                                    let off = u8::try_from((y + phase) % 2).unwrap_or(0);
                                    mb[y * width + x] = MapPixel::on_stripe(light, off, 1 - off);
                                }
                            }
                        }
                    }
                }
                (ma, ra, ba, mb, rb, bb, l)
            };

            let cur = n >= query_frame;
            let skip_counters = !cur && n < turn_start;

            // Detector A: unskipped reference (fresh SpareTracks, no role hints, no band mask, no skip)
            let frame_a = Planes {
                before: (n > 1).then_some(prev_map_a.as_slice()),
                now: &map_a,
                last_and_gap: None,
                luminance: &lum,
                width,
                critical: CRITICAL,
            };
            let mut ref_spare_a = SpareTracks::default();
            full_a.push_sharing_tracks_with_options(
                n,
                frame_a,
                is_repeat,
                oldest,
                turn_from,
                &bands,
                &mut ref_spare_a,
                true,
                false,
                None,
                None,
                None,
            );
            let before_ra = (n > 1).then_some(if is_repeat {
                roles_a.as_slice()
            } else {
                prev_roles_a.as_slice()
            });
            fast_a.push_sharing_tracks_with_options(
                n,
                frame_a,
                is_repeat,
                oldest,
                turn_from,
                &bands,
                &mut shared_spare_fast,
                cur,
                skip_counters,
                Some(bands_a),
                Some((roles_a.as_slice(), before_ra)),
                None,
            );

            // Detector B (24px tiles!) shares the EXACT SAME `shared_spare_fast` immediately after A!
            let frame_b = Planes {
                before: (n > 1).then_some(prev_map_b.as_slice()),
                now: &map_b,
                last_and_gap: None,
                luminance: &lum,
                width,
                critical: CRITICAL,
            };
            let mut ref_spare_b = SpareTracks::default();
            full_b.push_sharing_tracks_with_options(
                n,
                frame_b,
                is_repeat,
                oldest,
                turn_from,
                &bands,
                &mut ref_spare_b,
                true,
                false,
                None,
                None,
                None,
            );
            let earlier_roles_b = (n > 1).then_some(if is_repeat {
                roles_b.as_slice()
            } else {
                prev_roles_b.as_slice()
            });
            fast_b.push_sharing_tracks_with_options(
                n,
                frame_b,
                is_repeat,
                oldest,
                turn_from,
                &bands,
                &mut shared_spare_fast,
                cur,
                skip_counters,
                Some(bands_b),
                Some((roles_b.as_slice(), earlier_roles_b)),
                None,
            );

            assert_eq!(fast_a.tracks, full_a.tracks, "frame {n}: A tracks mismatch");
            assert_eq!(
                fast_a.pending, full_a.pending,
                "frame {n}: A pending mismatch"
            );
            assert_eq!(
                fast_a.counts(),
                full_a.counts(),
                "frame {n}: A counts mismatch"
            );
            assert_eq!(fast_b.tracks, full_b.tracks, "frame {n}: B tracks mismatch");
            assert_eq!(
                fast_b.pending, full_b.pending,
                "frame {n}: B pending mismatch"
            );
            assert_eq!(
                fast_b.counts(),
                full_b.counts(),
                "frame {n}: B counts mismatch"
            );
            if cur {
                assert_eq!(fast_a.sums, full_a.sums, "frame {n}: A sums mismatch");
                assert_eq!(
                    fast_a.extended_turns, full_a.extended_turns,
                    "frame {n}: A extended_turns mismatch"
                );
                assert_eq!(fast_b.sums, full_b.sums, "frame {n}: B sums mismatch");
                assert_eq!(
                    fast_b.extended_turns, full_b.extended_turns,
                    "frame {n}: B extended_turns mismatch"
                );
                let still_a = vec![Still::default(); tiles_a.count()];
                let mut ca_fast = vec![Class::Stationary; tiles_a.count()];
                let mut ca_full = vec![Class::Stationary; tiles_a.count()];
                assert_eq!(
                    (fast_a.classes(&still_a, &mut ca_fast), &ca_fast),
                    (full_a.classes(&still_a, &mut ca_full), &ca_full),
                    "frame {n}: A classes mismatch"
                );
                let still_b = vec![Still::default(); tiles_b.count()];
                let mut peer_cls_fast = vec![Class::Stationary; tiles_b.count()];
                let mut peer_cls_full = vec![Class::Stationary; tiles_b.count()];
                assert_eq!(
                    (fast_b.classes(&still_b, &mut peer_cls_fast), &peer_cls_fast),
                    (full_b.classes(&still_b, &mut peer_cls_full), &peer_cls_full),
                    "frame {n}: B classes mismatch"
                );
            }
            if !is_repeat {
                prev_map_a = map_a;
                prev_roles_a = roles_a;
                prev_map_b = map_b;
                prev_roles_b = roles_b;
                prev_lum = lum;
            }
        }

        // Part B: Differential fuzz of Stillness `tile_any_held` + `roles` dropped-tile skipping
        // across tile_side = 16, 24 (band-straddling!), and 32 (2 bands per tile row!), and
        // across Full, HoldOnly, and SkipAll -> HoldOnly -> Full transitions.
        let grey = GreyCodes::new((0..=255_u32).map(|v| v * v * 200).collect());
        for tile_side in [16_u32, 24, 32] {
            let tiles = Tiles::new(tile_side, width, height);
            let mut full_still = Stillness::new(tiles, width, pixels, grey.clone());
            let mut fast_still = Stillness::new(tiles, width, pixels, grey.clone());
            let mut prev_map = vec![MapPixel::default(); pixels];
            let mut last = vec![0_u32; pixels];
            let mut last_non_empty = 0_u32;
            let mut prev_lum_arc = Arc::new(vec![20 * 65_536_u32; pixels]);
            let mut prev_roles = vec![TileRole::Dropped; tiles.count()];
            let mut prev_bands = [0_u64; 2];

            for n in 1_u32..=45 {
                let gap_from = n.saturating_sub(4).max(1);
                let memory_from = n.saturating_sub(8).max(1);
                let same_lum = n > 1 && n % 9 == 0;
                let (map, roles, map_bands, lum_arc) = if same_lum {
                    (
                        prev_map.clone(),
                        prev_roles.clone(),
                        prev_bands,
                        Arc::clone(&prev_lum_arc),
                    )
                } else {
                    let mut m = vec![MapPixel::default(); pixels];
                    let mut r = vec![TileRole::Dropped; tiles.count()];
                    let mut mb = [0_u64; 2];
                    let mut lum = vec![40 * 40 * 200_u32; pixels];
                    let all_empty = n == 20 || n == 21;
                    if !all_empty {
                        for ty in 0..tiles.rows {
                            for tx in 0..tiles.columns {
                                if (next_u64() % 4) == 0 {
                                    r[ty * tiles.columns + tx] = TileRole::Pattern;
                                    let y0 = ty * tiles.side;
                                    let y1 = (y0 + tiles.side).min(height);
                                    let x0 = tx * tiles.side;
                                    let x1 = (x0 + tiles.side).min(width);
                                    for y in y0..y1 {
                                        mb[(y / BAND_ROWS) >> 6] |= 1_u64 << ((y / BAND_ROWS) & 63);
                                        let light = (y / 2).is_multiple_of(2);
                                        let code = if light { 200_u32 } else { 40_u32 };
                                        for x in x0..x1 {
                                            m[y * width + x] = MapPixel::on_stripe(light, 0, 1);
                                            lum[y * width + x] = code * code * 200;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    (m, r, mb, Arc::new(lum))
                };
                for i in 0..pixels {
                    if prev_map[i].pairs != 0 && map[i].pairs == 0 {
                        last[i] = n - 1;
                    }
                }
                let map_non_empty = map_bands != [0; 2];
                if map_non_empty {
                    last_non_empty = n;
                }
                let any_held_exact =
                    map_non_empty || (last_non_empty != 0 && last_non_empty + 1 >= gap_from);
                let obs = Observed {
                    number: n,
                    map: &map,
                    last: &last,
                    gap_from,
                    memory_from,
                    luminance: &lum_arc,
                    least_change: 20 * 65_536,
                };
                full_still.history_only = false;
                full_still.skip_mode = StillMode::Full;
                full_still.observe_with_hint_and_roles(
                    obs,
                    same_lum,
                    None,
                    None,
                    Some(&lum_arc),
                    None,
                    None,
                    Some(any_held_exact),
                    &bands,
                );

                let cur = n >= 32;
                fast_still.history_only = !cur;
                fast_still.skip_mode = if n < 10 {
                    StillMode::SkipAll
                } else if n < 17 {
                    StillMode::HoldOnly
                } else {
                    StillMode::Full
                };
                fast_still.observe_with_hint_and_roles(
                    obs,
                    same_lum,
                    Some(map_bands),
                    Some(roles.as_slice()),
                    Some(&lum_arc),
                    None,
                    None,
                    Some(any_held_exact),
                    &bands,
                );
                if cur {
                    assert!(
                        !fast_still.skip_ambiguous(),
                        "tile_side={tile_side} frame {n}: horizontal stripes must not flag ambiguity"
                    );
                    assert_eq!(
                        fast_still.still(),
                        full_still.still(),
                        "tile_side={tile_side} frame {n}: Stillness tile-skip must match unskipped reference bit-exact"
                    );
                }
                prev_map = map;
                prev_roles = roles;
                prev_bands = map_bands;
                prev_lum_arc = lum_arc;
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "reference comparison covering all 4 directions, endpoints, and retained-turn expiry"
    )]
    fn pruned_read_completed_interior_fast_path_and_extended_mask_match_naive_reference() {
        use super::{
            AGREED, MARKS, Marks, PULSING, RetainedTurn, TURNED, TileOf, bit, endpoint_marks,
            readable, step,
        };
        use crate::pattern::frame_map::TileRole;

        let width = 48_usize;
        let height = 40_usize;
        let pixels = width * height;
        let tiles = Tiles::new(16, width, height);
        let tile_of = TileOf::new(tiles, width, height);
        let bands = Bands::with_threads(width, core::num::NonZeroUsize::new(2).unwrap()).unwrap();

        // Build a map exercising all 4 directions, interior stripes, tile-boundary stripes,
        // single-sided OUT_OF_REACH stripes, and double OUT_OF_REACH stripes, plus dropped tiles.
        let mut map = vec![MapPixel::default(); pixels];
        let mut roles = vec![TileRole::Dropped; tiles.count()];
        let mut now_bands = [0_u64; 2];
        for ty in 0..tiles.rows {
            for tx in 0..tiles.columns {
                let tile = ty * tiles.columns + tx;
                if (tx + ty) % 2 == 1 {
                    continue; // Dropped tile
                }
                roles[tile] = TileRole::Pattern;
                let y0 = ty * tiles.side;
                let y1 = (y0 + tiles.side).min(height);
                let x0 = tx * tiles.side;
                let x1 = (x0 + tiles.side).min(width);
                for y in y0..y1 {
                    let b = y / crate::bands::BAND_ROWS;
                    now_bands[b >> 6] |= 1_u64 << (b & 63);
                    for x in x0..x1 {
                        let idx = y * width + x;
                        let dir = DIRECTIONS[(x + y + tile) % 4];
                        let (ts, te) = match (x - x0 + y - y0) % 7 {
                            0 => (OUT_OF_REACH, OUT_OF_REACH),
                            1 => (OUT_OF_REACH, 1),
                            2 => (1, OUT_OF_REACH),
                            3 => (0, 0),
                            4 => (2, 2),
                            5 => (4, 5),
                            _ => (1, 2),
                        };
                        map[idx] = MapPixel::on_stripe((x + y) % 2 == 0, 0, 0)
                            .reaching(ts, te)
                            .along(dir);
                    }
                }
            }
        }
        let lum = vec![0_u32; pixels];
        let planes = Planes {
            before: None,
            now: &map,
            last_and_gap: None,
            luminance: &lum,
            width,
            critical: CRITICAL,
        };

        let mut window = MotionWindow::new(tiles, width, pixels);
        for t in 0..tiles.count() {
            window.marked[t] = [
                if t % 3 == 0 { 5 } else { 0 },
                if t % 2 == 0 { 10 } else { 0 },
                if t % 4 == 1 { 6 } else { 0 },
            ];
            if t % 2 == 0 {
                window.retained[t][t % 4][0] = RetainedTurn {
                    at: 4,
                    earlier: 2,
                    kind: 0,
                };
                window.set_support_tile_bit(t);
            }
        }

        // Run round 1 (active retained turns) and round 2 (after clearing support_tiles_mask on
        // tile 0 and advancing turn_from so retained turns expire -> verifies extended_turns_mask
        // clears previously non-zero extended_turns!).
        for (round, (number, oldest, turn_from, clear_tile0)) in
            [(10_u32, 5_u32, 3_u32, false), (10, 5, 6, true)]
                .into_iter()
                .enumerate()
        {
            if clear_tile0 {
                window.retained[0] = [[RetainedTurn::default(); SCOPES]; DIRECTIONS.len()];
                window.clear_support_tile_bit(0);
            }
            window.seen.fill(super::Seen::default());
            window.read_completed(
                planes,
                number,
                oldest,
                turn_from,
                &bands,
                false,
                Some(now_bands),
                Some(&roles),
            );

            // Naive reference computation for every pixel.
            let ref_readable: Vec<u8> = window
                .marked
                .iter()
                .map(|&m| readable(m, number, oldest))
                .collect();
            let mut ref_extended = vec![0_u8; tiles.count()];
            for (tile, ext) in ref_extended.iter_mut().enumerate() {
                for (dir, events) in window.retained[tile].iter().enumerate() {
                    if events.iter().any(|ev| {
                        ev.earlier > 0 && ev.kind < super::KINDS && ev.at != 0 && ev.at >= turn_from
                    }) {
                        *ext |= bit(dir);
                    }
                }
            }
            assert_eq!(
                window.extended_turns, ref_extended,
                "round {round} extended_turns"
            );
            let ref_marks = Marks {
                tiles: &ref_readable,
                extended: &ref_extended,
                any: ref_readable.iter().fold(0, |a, &b| a | b)
                    | if ref_extended.iter().any(|&b| b != 0) {
                        bit(TURNED)
                    } else {
                        0
                    },
            };
            let mut ref_reads = vec![[0_u32; MARKS]; tiles.count()];
            for row in 0..height {
                for col in 0..width {
                    let m = map[row * width + col];
                    if m.pairs == 0 {
                        continue;
                    }
                    let tile_at = |dist| {
                        step(
                            col,
                            row,
                            DIRECTIONS[m.primary()].along(),
                            dist,
                            width,
                            height,
                        )
                        .map(|(x, y)| tile_of.of(x, y))
                    };
                    let marked = endpoint_marks(m, ref_marks, tile_at);
                    let own = tile_of.of(col, row);
                    for (kind, slot) in ref_reads[own].iter_mut().enumerate() {
                        *slot += u32::from(marked & bit(kind) != 0);
                    }
                }
            }
            for (t, expected) in ref_reads.iter().enumerate() {
                assert_eq!(
                    window.seen[t].read[..MARKS],
                    *expected,
                    "round {round} tile {t} read mismatch (TURNED={TURNED}, AGREED={AGREED}, PULSING={PULSING})"
                );
            }
        }
    }

    #[test]
    fn o1_tracks_replaced_matches_full_scan_across_lifecycle() {
        let width = 32_usize;
        let height = 32_usize;
        let pixels = width * height;
        let tiles = Tiles::new(16, width, height);
        let bands = Bands::with_threads(width, core::num::NonZeroUsize::new(2).unwrap()).unwrap();
        let mut window = MotionWindow::new(tiles, width, pixels);
        let mut spare = SpareTracks::default();
        let lum = vec![80 * LUMINANCE_UNITS_PER_CD_M2; pixels];
        let empty = vec![MapPixel::default(); pixels];
        let mut active = vec![MapPixel::default(); pixels];
        for y in 0..16 {
            for x in 0..16 {
                let s = u8::try_from(x % 4).unwrap();
                active[y * width + x] = MapPixel::on_stripe(x % 8 < 4, s, 3 - s);
            }
        }
        assert!(
            window.tracks_replaced(),
            "fresh window has no unknown tracks"
        );

        window.mark_earlier_tracks();
        assert!(
            !window.tracks_replaced(),
            "mark_earlier_tracks sets unknown tracks"
        );

        // Non-repeat push with active map keeps unknown tracks only where carried from before.
        let p1 = Planes {
            before: Some(&active),
            now: &active,
            last_and_gap: None,
            luminance: &lum,
            width,
            critical: CRITICAL,
        };
        window.push_sharing_tracks_with_options(
            1, p1, false, 1, 1, &bands, &mut spare, true, false, None, None, None,
        );
        assert!(
            !window.tracks_replaced(),
            "carried tracks keep UNKNOWN_STEP"
        );

        // Empty frame replaces every track with Track::default() -> O(1) true!
        let p2 = Planes {
            before: Some(&active),
            now: &empty,
            last_and_gap: None,
            luminance: &lum,
            width,
            critical: CRITICAL,
        };
        window.push_sharing_tracks_with_options(
            2,
            p2,
            false,
            1,
            1,
            &bands,
            &mut spare,
            true,
            false,
            Some([0; 2]),
            None,
            None,
        );
        assert!(
            window.tracks_replaced(),
            "empty frame clears all unknown tracks"
        );

        // Uncertain window settled by repeat frame:
        let mut unc = MotionWindow::uncertain(tiles, width, pixels, 5);
        assert!(
            !unc.tracks_replaced(),
            "uncertain window starts with UNKNOWN_STEP"
        );
        let full_active = vec![MapPixel::on_stripe(true, 1, 1); pixels];
        unc.has_pushed = true;
        unc.any_unsettled_tracks = true;
        let p_rep = Planes {
            before: Some(&full_active),
            now: &full_active,
            last_and_gap: None,
            luminance: &lum,
            width,
            critical: CRITICAL,
        };
        unc.push_sharing_tracks_with_options(
            6, p_rep, true, 1, 1, &bands, &mut spare, true, false, None, None, None,
        );
        assert!(
            unc.tracks_replaced(),
            "repeat settle over all NO_LEVEL pixels clears UNKNOWN_STEP"
        );
    }
}
