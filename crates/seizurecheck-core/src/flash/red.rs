//! Red transition detection: whether a pixel changed between a saturated red
//! and a colour far enough from it on the CIE 1976 u'v' diagram.
//!
//! The rule is decided in
//! `docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md`.

use core::cmp::Ordering;

use super::clock::FrameNumber;
use super::detection::Direction;
use crate::conversion::CodeValues;
use crate::photometry::{
    ExactChromaticity, Photometer, RedTest, component_changed, is_saturated_red,
};
use crate::rule_set::ChromaticityDistance;

/// What the red test reads of one frame under one photometric model.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RedPlanes<'a, C> {
    /// Whether each pixel is a saturated red under the red test the stage
    /// goes by.
    pub(crate) saturated_red: &'a [bool],
    /// The R'G'B' code values of each pixel, which its chromaticity comes
    /// from.
    pub(crate) code_values: &'a [C],
}

impl<C> RedPlanes<'_, C> {
    /// The `pixels` pixels of the planes from `first` on.
    pub(crate) fn band(self, first: usize, pixels: usize) -> Self {
        Self {
            saturated_red: &self.saturated_red[first..][..pixels],
            code_values: &self.code_values[first..][..pixels],
        }
    }
}

/// A red transition of one pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RedTransition {
    direction: Direction,
    /// Whether the colour on the other side of the saturated red is black,
    /// which has no chromaticity.
    against_black: bool,
}

/// The red transition of `pixel` at the newest frame, if it has one.
///
/// A red transition needs an earlier frame, among those a luminance
/// transition is compared with, at which the pixel was on the other side of
/// the saturated-red test and far from its colour now. The newest such frame
/// decides. Chromaticity is measured only once the saturated-red flags
/// differ, which is rare, so a frame without red costs one comparison per
/// pixel and earlier frame.
///
/// A pixel whose code values are the same as in the frame before has no
/// transition at this frame, although the earlier frame is still among
/// those. The transition is dated at the frames in which the pixel
/// changes, which is what the admission rules compare between pixels:
/// without this, the synchrony gate adds a pixel that turned red up to 66 ms
/// ago to an area that changes now. See
/// `docs/adr/0071-a-transition-is-dated-at-the-frames-in-which-the-pixel-changes.md`.
fn transition<C: CodeValues>(
    pixel: usize,
    now: RedPlanes<'_, C>,
    earlier: &[RedPlanes<'_, C>],
    photometer: &Photometer,
    distance: ChromaticityDistance,
    last_now: &mut Option<(C, Option<ExactChromaticity>)>,
    last_pair: &mut Option<(C, C, bool, bool)>,
) -> Option<RedTransition> {
    let red = now.saturated_red[pixel];
    let before = earlier.first()?;
    let now_code = now.code_values[pixel];
    if before.code_values[pixel] == now_code {
        return None;
    }
    let mut colour_now: Option<Option<ExactChromaticity>> = None;
    for frame in earlier {
        if frame.saturated_red[pixel] == red {
            continue;
        }
        let then_code = frame.code_values[pixel];
        let (separated, against_black) = if let Some((c_now, c_then, sep, blk)) = *last_pair
            && c_now == now_code
            && c_then == then_code
        {
            (sep, blk)
        } else {
            let colour = *colour_now.get_or_insert_with(|| {
                if let Some((cached_code, cached_colour)) = *last_now
                    && cached_code == now_code
                {
                    cached_colour
                } else {
                    let measured = photometer.chromaticity(now_code.rgb());
                    *last_now = Some((now_code, measured));
                    measured
                }
            });
            let colour_then = photometer.chromaticity(then_code.rgb());
            let sep = distance.separates(colour, colour_then);
            let blk = colour.is_none() || colour_then.is_none();
            *last_pair = Some((now_code, then_code, sep, blk));
            (sep, blk)
        };
        if separated {
            return Some(RedTransition {
                direction: if red {
                    Direction::Rising
                } else {
                    Direction::Falling
                },
                against_black,
            });
        }
    }
    None
}

/// What red detection found at one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Detected {
    /// Whether any pixel has a red transition.
    pub(crate) any: bool,
    /// Whether any red transition was between a saturated red and black.
    pub(crate) against_black: bool,
}

/// The red transition of every pixel of a band of the newest frame.
///
/// `now` holds the band at the newest frame and `earlier` the same band at
/// the earlier frames it is compared with, newest first. `transitions` gets one
/// transition or `None` per pixel of the band.
pub(crate) fn detect<C: CodeValues>(
    now: RedPlanes<'_, C>,
    earlier: &[RedPlanes<'_, C>],
    photometer: &Photometer,
    distance: ChromaticityDistance,
    transitions: &mut [Option<Direction>],
) -> Detected {
    let mut detected = Detected::default();
    // Most frames have no pixel that changed sides of the saturated-red
    // test, and comparing whole bands finds that out faster than a pass over
    // the pixels.
    if earlier
        .iter()
        .all(|frame| frame.saturated_red == now.saturated_red)
    {
        transitions.fill(None);
        return detected;
    }
    let mut last_now = None;
    let mut last_pair = None;
    for (pixel, transition_of_pixel) in transitions.iter_mut().enumerate() {
        let found = transition(
            pixel,
            now,
            earlier,
            photometer,
            distance,
            &mut last_now,
            &mut last_pair,
        );
        if let Some(found) = found {
            detected.any = true;
            detected.against_black |= found.against_black;
        }
        *transition_of_pixel = found.map(|found| found.direction);
    }
    detected
}

/// What the count of synchronized excursions reads of a pixel at a frame
/// where the pixel has a transition.
pub(crate) trait Excursion {
    /// The last frame that showed the colour the transition is measured
    /// from.
    fn origin_frame(&self) -> FrameNumber;
    /// The newest break in the pixel's sequence of transitions.
    fn continuous_from(&self) -> FrameNumber;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Channel {
    Red,
    Green,
    Blue,
}

/// A monotone excursion in one linear-light component. The two fixed light
/// values can be recovered from the other components of the current sample.
///
/// Whether the origin was a saturated red and whether the leg emitted its
/// transition share one byte, so that a leg takes 12 bytes per pixel, not 16.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ChannelLeg {
    origin: u16,
    /// The last frame before movement away from the extreme.
    origin_frame: FrameNumber,
    /// The newest break in the sequence of qualifying legs on this axis.
    continuous_from: FrameNumber,
    channel: Option<Channel>,
    /// [`Self::ORIGIN_RED`] and [`Self::EMITTED`].
    marks: u8,
}

// A larger leg costs every pixel under WCAG 4 bytes, see
// docs/adr/0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md.
const _: () = assert!(size_of::<ChannelLeg>() == 12);

impl ChannelLeg {
    /// The mark of a leg whose origin was a saturated red.
    const ORIGIN_RED: u8 = 1;
    /// The mark of a leg that emitted its transition.
    const EMITTED: u8 = 2;

    const fn origin_red(self) -> bool {
        self.marks & Self::ORIGIN_RED != 0
    }

    const fn emitted(self) -> bool {
        self.marks & Self::EMITTED != 0
    }

    #[expect(
        clippy::inline_always,
        reason = "with two widths of code values the loop over the pixels calls this from two \
                  places and no longer inlines it; with `ShareExtrema::advance` that cost 1% more \
                  instructions on red frames of 10-bit video"
    )]
    #[inline(always)]
    fn advance(
        &mut self,
        before: [u16; 3],
        now: [u16; 3],
        before_red: bool,
        now_red: bool,
        number: FrameNumber,
        light: &[u32],
    ) -> Option<[u16; 3]> {
        let changed = |i: usize| component_changed(light, before[i], now[i]);
        let channel = match (changed(0), changed(1), changed(2)) {
            (false, false, false) => return None,
            (true, false, false) => Channel::Red,
            (false, true, false) => Channel::Green,
            (false, false, true) => Channel::Blue,
            _ => {
                self.continuous_from = number;
                self.channel = None;
                return None;
            }
        };
        let index = channel as usize;
        let previous = before[index];
        if self.channel != Some(channel)
            || (now[index] > previous && self.origin > previous)
            || (now[index] < previous && self.origin < previous)
        {
            if self.channel != Some(channel) || !self.emitted() {
                self.continuous_from = number;
            }
            self.origin_frame = number - 1;
            self.channel = Some(channel);
            self.origin = previous;
            self.marks = if before_red { Self::ORIGIN_RED } else { 0 };
        }
        if self.emitted() || self.origin_red() == now_red {
            return None;
        }
        let mut origin = now;
        origin[index] = self.origin;
        Some(origin)
    }
}

/// Visits changed code values, skipping a whole stretch when both pictures agree.
fn changed_pixels<C: CodeValues>(
    before: &[C],
    now: &[C],
    mut visit: impl FnMut(usize, [u16; 3], [u16; 3]),
) {
    const BLOCK: usize = 64;
    for (block, (before, now)) in before.chunks(BLOCK).zip(now.chunks(BLOCK)).enumerate() {
        if before == now {
            continue;
        }
        for (offset, (&shown, &seen)) in before.iter().zip(now).enumerate() {
            if shown != seen {
                visit(block * BLOCK + offset, shown.rgb(), seen.rgb());
            }
        }
    }
}

/// Adds red transitions whose endpoints lie on one observed monotone RGB leg.
/// A change to a second channel ends the comparison at its previous sample.
pub(crate) fn detect_single_channel<C: CodeValues>(
    number: FrameNumber,
    legs: &mut [ChannelLeg],
    before: RedPlanes<'_, C>,
    now: RedPlanes<'_, C>,
    photometer: &Photometer,
    distance: ChromaticityDistance,
    transitions: &mut [Option<Direction>],
) -> bool {
    let mut added = false;
    changed_pixels(before.code_values, now.code_values, |i, shown, seen| {
        let leg = &mut legs[i];
        let Some(origin) = leg.advance(
            shown,
            seen,
            before.saturated_red[i],
            now.saturated_red[i],
            number,
            photometer.table(),
        ) else {
            return;
        };
        if let (Some(start), Some(end)) = (
            photometer.chromaticity(origin),
            photometer.chromaticity(seen),
        ) && distance.separates(Some(start), Some(end))
        {
            transitions[i] = Some(if now.saturated_red[i] {
                Direction::Rising
            } else {
                Direction::Falling
            });
            leg.marks |= ChannelLeg::EMITTED;
            added = true;
        }
    });
    added
}

impl Excursion for ChannelLeg {
    fn origin_frame(&self) -> FrameNumber {
        self.origin_frame
    }

    fn continuous_from(&self) -> FrameNumber {
        self.continuous_from
    }
}

/// What a pixel has shown since its newest frame without light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    /// No light yet.
    #[default]
    Dark,
    /// Light, and no red transition yet. `red` says whether the pixel has
    /// shown a saturated red.
    Before { red: bool },
    /// The last red transition went this way. `countered` says whether the
    /// share has moved back from its extreme since.
    After {
        direction: Direction,
        countered: bool,
    },
}

/// Where one pixel stands between the peaks and valleys of its red share,
/// the `R / (R + G + B)` of WCAG's working definition of a red flash. A red
/// transition runs from one turning point of the share to the next, however
/// many frames that takes and whichever components change. See
/// `docs/adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ShareExtrema {
    /// At a transition, the turning point it is measured from. After the
    /// share has moved back from `extreme`, the state farthest back since:
    /// the lowest share since a peak, the highest since a valley. Before
    /// the first transition, the state with the lowest share.
    turning: [u16; 3],
    /// The state with the highest share since a rise began, or the lowest
    /// since a fall began. Before the first transition, the saturated red
    /// with the highest share, once the pixel has shown one.
    extreme: [u16; 3],
    /// The last frame that showed `turning`. While the pixel holds a
    /// colour, this and `extreme_frame` wait for its next change.
    origin_frame: FrameNumber,
    /// The last frame that showed `extreme`.
    extreme_frame: FrameNumber,
    /// The newest break in the sequence of transitions: a frame without
    /// light, which has no red share, or the origin of a transition that
    /// follows a reversal that was not one.
    continuous_from: FrameNumber,
    phase: Phase,
}

impl Excursion for ShareExtrema {
    fn origin_frame(&self) -> FrameNumber {
        self.origin_frame
    }

    fn continuous_from(&self) -> FrameNumber {
        self.continuous_from
    }
}

/// How the red shares of two states with light compare, on the light of
/// [`Photometer::share_light`]. `r / (r + o)` against `r' / (r' + o')` is
/// `r * o'` against `r' * o`, where `o` is the green and blue light
/// together: the two sides differ by `r * s' - r' * s` with the sums `s`
/// and `s'` of the three components, which are above zero for any light,
/// also where a component of BT.709 light is below zero. A component stays
/// below 2^49, so a product stays below 2^100.
fn compare_shares(
    [red, green, blue]: [i64; 3],
    [other_red, other_green, other_blue]: [i64; 3],
) -> Ordering {
    let product = |one: i64, other: i64| i128::from(one) * i128::from(other);
    product(red, other_green + other_blue).cmp(&product(other_red, green + blue))
}

/// The photometer and the red test that a reading of the red share goes by.
#[derive(Clone, Copy)]
pub(crate) struct RedShares<'a> {
    pub(crate) photometer: &'a Photometer,
    pub(crate) test: RedTest,
}

/// One sample of a pixel that differs from the frame before.
#[derive(Clone, Copy)]
struct Sample<'a> {
    before: [u16; 3],
    now: [u16; 3],
    now_red: bool,
    number: FrameNumber,
    photometer: &'a Photometer,
    /// The red test `now_red` and the red shares go by.
    test: RedTest,
    distance: ChromaticityDistance,
}

impl Sample<'_> {
    /// The light the red share of `state` is taken from.
    fn light(&self, state: [u16; 3]) -> [i64; 3] {
        self.photometer.share_light(self.test, state)
    }

    /// Whether the sample is more than the chromaticity distance from
    /// `state`, which has light as the sample does.
    fn is_far_from(&self, state: [u16; 3]) -> bool {
        let photometer = self.photometer;
        self.distance.separates(
            photometer.chromaticity(state),
            photometer.chromaticity(self.now),
        )
    }
}

impl ShareExtrema {
    /// A `Dark` state carrying a prior darkness break at `continuous_from`.
    pub(crate) fn with_continuous_from(continuous_from: FrameNumber) -> Self {
        Self {
            continuous_from,
            ..Self::default()
        }
    }

    /// Takes a sample and gives the transition it completes.
    #[expect(
        clippy::inline_always,
        reason = "with two widths of code values the loop over the pixels calls this from two \
                  places and no longer inlines it; with `ChannelLeg::advance` that cost 1% more \
                  instructions on red frames of 10-bit video"
    )]
    #[inline(always)]
    fn advance(&mut self, sample: &Sample<'_>) -> Option<Direction> {
        let Sample {
            before,
            now,
            now_red,
            number,
            ..
        } = *sample;
        let is_own_grey = sample.test == RedTest::Own && now[0] == now[1] && now[1] == now[2];
        if is_own_grey {
            let light = sample.photometer.table()[usize::from(now[0])];
            if light == 0 {
                *self = Self {
                    continuous_from: number,
                    ..Self::default()
                };
                return None;
            }
            if let Phase::Before { red: false } = self.phase
                && self.turning[0] == self.turning[1]
                && self.turning[1] == self.turning[2]
            {
                if before == self.extreme {
                    self.extreme_frame = number - 1;
                }
                self.turning = now;
                self.origin_frame = number;
                return None;
            }
        }
        let seen = sample.light(now);
        if seen == [0; 3] {
            *self = Self {
                continuous_from: number,
                ..Self::default()
            };
            return None;
        }
        // A held colour changes nothing here, so the last frame that showed
        // a kept colour is set at the change away from it.
        match self.phase {
            Phase::Dark => {
                let shown = sample.light(before);
                if shown == [0; 3] {
                    self.start(now, number, now_red);
                    return None;
                }
                let red = is_saturated_red(shown);
                self.start(before, number - 1, red);
                self.first_transition(sample, seen, red)
            }
            Phase::Before { red } => {
                if before == self.turning {
                    self.origin_frame = number - 1;
                }
                if before == self.extreme {
                    self.extreme_frame = number - 1;
                }
                self.first_transition(sample, seen, red)
            }
            Phase::After {
                direction,
                countered,
            } => {
                if before == self.extreme {
                    self.extreme_frame = number - 1;
                }
                if countered && before == self.turning {
                    self.origin_frame = number - 1;
                }
                self.next_transition(sample, seen, direction, countered)
            }
        }
    }

    /// The first colour with light is the lowest and the highest share so
    /// far.
    fn start(&mut self, first: [u16; 3], frame: FrameNumber, red: bool) {
        self.turning = first;
        self.extreme = first;
        self.origin_frame = frame;
        self.extreme_frame = frame;
        self.phase = Phase::Before { red };
    }

    /// Before the first transition a rise is measured from the lowest share
    /// so far and a fall from the saturated red with the highest. A pixel
    /// that has shown no red needs no highest share, because its first red
    /// has it.
    fn first_transition(
        &mut self,
        sample: &Sample<'_>,
        seen: [i64; 3],
        red_shown: bool,
    ) -> Option<Direction> {
        let Sample {
            now,
            now_red,
            number,
            ..
        } = *sample;
        let lowest = sample.light(self.turning);
        if now_red {
            if !is_saturated_red(lowest) && sample.is_far_from(self.turning) {
                // The lowest share so far stays the turning point.
                self.extreme = now;
                self.extreme_frame = number;
                return Some(self.enter(Direction::Rising));
            }
            let highest = sample.light(self.extreme);
            if !red_shown || compare_shares(seen, highest) != Ordering::Less {
                self.extreme = now;
                self.extreme_frame = number;
                self.phase = Phase::Before { red: true };
            }
        } else if red_shown && sample.is_far_from(self.extreme) {
            self.turn(now, number);
            return Some(self.enter(Direction::Falling));
        }
        if compare_shares(seen, lowest) != Ordering::Greater {
            self.turning = now;
            self.origin_frame = number;
        }
        None
    }

    /// A sample at or beyond the extreme becomes the extreme. A reversal
    /// makes a turning point only when it is itself a red transition, so a
    /// small dip does not hide a larger excursion, as for luminance in
    /// `docs/adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md`.
    /// Unlike a luminance, an extreme of the share can lie nearer to the
    /// colours beyond a reversal than a later state does. So the state
    /// farthest back since the extreme is a turning point as well, once a
    /// sample is a red transition from it.
    fn next_transition(
        &mut self,
        sample: &Sample<'_>,
        seen: [i64; 3],
        direction: Direction,
        countered: bool,
    ) -> Option<Direction> {
        let Sample {
            now,
            now_red,
            number,
            ..
        } = *sample;
        // `entered` says whether the sample lies on the side of the
        // saturated-red test that the last transition entered.
        let (back, entered, reversed) = match direction {
            Direction::Rising => (Ordering::Less, now_red, Direction::Falling),
            Direction::Falling => (Ordering::Greater, !now_red, Direction::Rising),
        };
        if compare_shares(seen, sample.light(self.extreme)) != back {
            self.extreme = now;
            self.extreme_frame = number;
            self.enter(direction);
            return None;
        }
        if !entered && sample.is_far_from(self.extreme) {
            self.turn(now, number);
            return Some(self.enter(reversed));
        }
        if countered {
            let farthest_back = sample.light(self.turning);
            if entered
                && is_saturated_red(farthest_back) != now_red
                && sample.is_far_from(self.turning)
            {
                // The reversal before this one was no red transition, so
                // the sequence of transitions starts again here.
                self.continuous_from = self.origin_frame;
                self.extreme = now;
                self.extreme_frame = number;
                return Some(self.enter(direction));
            }
            if compare_shares(seen, farthest_back) == back.reverse() {
                return None;
            }
        }
        self.turning = now;
        self.origin_frame = number;
        self.phase = Phase::After {
            direction,
            countered: true,
        };
        None
    }

    /// The extreme becomes the turning point, and `now` the first sample
    /// of the change away from it.
    fn turn(&mut self, now: [u16; 3], number: FrameNumber) {
        self.turning = self.extreme;
        self.origin_frame = self.extreme_frame;
        self.extreme = now;
        self.extreme_frame = number;
    }

    /// Starts the stretch after a transition in `direction`, or after a new
    /// extreme, in which the share has not moved back yet.
    fn enter(&mut self, direction: Direction) -> Direction {
        self.phase = Phase::After {
            direction,
            countered: false,
        };
        direction
    }
}

/// Adds the red transitions between the turning points of each pixel's red
/// share. A transition is dated at the first frame that is on the other
/// side of the saturated-red test from the turning point and far enough
/// from it. `shares` names the red test the planes hold, which the shares
/// follow.
pub(crate) fn detect_share_extrema<C: CodeValues>(
    number: FrameNumber,
    states: &mut [ShareExtrema],
    before: RedPlanes<'_, C>,
    now: RedPlanes<'_, C>,
    shares: RedShares<'_>,
    distance: ChromaticityDistance,
    transitions: &mut [Option<Direction>],
) -> bool {
    let mut added = false;
    changed_pixels(before.code_values, now.code_values, |i, shown, seen| {
        let found = states[i].advance(&Sample {
            before: shown,
            now: seen,
            now_red: now.saturated_red[i],
            number,
            photometer: shares.photometer,
            test: shares.test,
            distance,
        });
        if found.is_some() {
            transitions[i] = found;
            added = true;
        }
    });
    added
}

/// Whether any changed pixel in a greyscale band has zero light in `table`.
pub(crate) fn any_changed_to_dark<C: CodeValues>(before: &[C], now: &[C], table: &[u32]) -> bool {
    let max_index = table.len() - 1;
    let mut found = false;
    changed_pixels(before, now, |_, _, seen| {
        if table[usize::from(seen[0]).min(max_index)] == 0 {
            found = true;
        }
    });
    found
}

/// Records `number` in `last_dark` for every changed pixel in a greyscale band
/// whose new sample has zero light in `table`.
pub(crate) fn record_grey_darkness<C: CodeValues>(
    number: FrameNumber,
    before: &[C],
    now: &[C],
    table: &[u32],
    last_dark: &mut [FrameNumber],
) {
    let max_index = table.len() - 1;
    changed_pixels(before, now, |i, _, seen| {
        if table[usize::from(seen[0]).min(max_index)] == 0 {
            last_dark[i] = number;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour::{Primaries, Range};
    use crate::frame::BitDepth;
    use crate::photometry::PhotometricModel;
    use crate::rule_set::ITU_R_BT1702_3;

    /// Compares eager `detect_share_extrema` from frame 1 against lazy
    /// `record_grey_darkness` + materialization on the first non-grey frame.
    fn assert_lazy_matches_eager(photometer: &Photometer, test: RedTest, frames: &[Vec<[u8; 3]>]) {
        let pixels = frames[0].len();
        let distance = ITU_R_BT1702_3.red_flash.chromaticity_distance;
        let shares = RedShares { photometer, test };
        let is_red = |rgb: [u16; 3]| match test {
            RedTest::Own => photometer.luminance_and_own_red(rgb).1,
            RedTest::Bt709 => photometer.is_red_in_bt709(rgb),
        };
        let mut eager_states = vec![ShareExtrema::default(); pixels];
        let mut lazy_states: Vec<ShareExtrema> = Vec::new();
        let mut last_dark: Vec<FrameNumber> = Vec::new();
        let mut ever_non_grey = false;

        for (idx, frame) in frames.iter().enumerate() {
            let number = u32::try_from(idx + 1).expect("frame index fits");
            let non_grey = frame.iter().any(|&[r, g, b]| r != g || g != b);
            ever_non_grey |= non_grey;
            if idx == 0 {
                continue;
            }
            let prev = &frames[idx - 1];
            let prev_red: Vec<bool> = prev.iter().map(|c| is_red(c.rgb())).collect();
            let now_red: Vec<bool> = frame.iter().map(|c| is_red(c.rgb())).collect();
            let before = RedPlanes {
                saturated_red: &prev_red,
                code_values: prev,
            };
            let now = RedPlanes {
                saturated_red: &now_red,
                code_values: frame,
            };

            let mut eager_tr = vec![None; pixels];
            let eager_any = detect_share_extrema(
                number,
                &mut eager_states,
                before,
                now,
                shares,
                distance,
                &mut eager_tr,
            );

            let mut lazy_tr = vec![None; pixels];
            let lazy_any = if ever_non_grey {
                if lazy_states.is_empty() {
                    lazy_states = if last_dark.is_empty() {
                        vec![ShareExtrema::default(); pixels]
                    } else {
                        last_dark
                            .drain(..)
                            .map(ShareExtrema::with_continuous_from)
                            .collect()
                    };
                }
                detect_share_extrema(
                    number,
                    &mut lazy_states,
                    before,
                    now,
                    shares,
                    distance,
                    &mut lazy_tr,
                )
            } else {
                if any_changed_to_dark(prev, frame, photometer.table()) {
                    if last_dark.is_empty() {
                        last_dark.resize(pixels, 0);
                    }
                    record_grey_darkness(number, prev, frame, photometer.table(), &mut last_dark);
                }
                false
            };

            assert_eq!(lazy_any, eager_any, "any mismatch at frame {number}");
            assert_eq!(lazy_tr, eager_tr, "transitions mismatch at frame {number}");
            if ever_non_grey {
                for i in 0..pixels {
                    if eager_tr[i].is_some() {
                        assert_eq!(
                            lazy_states[i].origin_frame(),
                            eager_states[i].origin_frame(),
                            "origin_frame mismatch for pixel {i} at frame {number}"
                        );
                        assert_eq!(
                            lazy_states[i].continuous_from(),
                            eager_states[i].continuous_from(),
                            "continuous_from mismatch for pixel {i} at frame {number}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn lazy_red_share_matches_eager_across_grey_dark_and_red_sequences() {
        // 7 pixels covering:
        // 0: grey -> black -> grey -> red -> grey -> red
        // 1: black -> grey -> red -> grey -> red
        // 2: grey -> grey -> red -> black -> red
        // 3: grey -> black -> grey -> grey (while other pixel turns non-grey) -> pink -> red
        // 4: black -> black -> grey -> red
        // 5: grey -> light_grey -> green -> red
        // 6: narrow-black (0) -> narrow-black (16) -> grey -> red
        let g = [128, 128, 128];
        let lg = [200, 200, 200];
        let b0 = [0, 0, 0];
        let b16 = [16, 16, 16];
        let red = [255, 0, 0];
        let pink = [200, 100, 100];
        let green = [0, 200, 0];
        let frames = vec![
            vec![g, b0, g, g, b0, g, b0],
            vec![b0, g, g, b0, b0, lg, b16],
            vec![g, g, g, lg, g, lg, g],
            vec![red, red, red, lg, red, green, red],
            vec![g, g, b0, pink, g, red, g],
            vec![red, red, red, red, red, g, red],
        ];
        for (model, range, primaries, test) in [
            (
                PhotometricModel::Srgb,
                Range::Full,
                Primaries::Bt709,
                RedTest::Own,
            ),
            (
                PhotometricModel::Bt1886,
                Range::Narrow,
                Primaries::Bt2020,
                RedTest::Own,
            ),
            (
                PhotometricModel::Bt1886,
                Range::Narrow,
                Primaries::Bt2020,
                RedTest::Bt709,
            ),
            (
                PhotometricModel::Srgb,
                Range::Full,
                Primaries::P3Cinema,
                RedTest::Bt709,
            ),
        ] {
            let photometer = Photometer::new(model, BitDepth::new(8).unwrap(), range, primaries);
            assert_lazy_matches_eager(&photometer, test, &frames);
        }
    }
}
