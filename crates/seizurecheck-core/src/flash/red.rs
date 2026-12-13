//! Red transition detection: whether a pixel changed between a saturated red
//! and a colour far enough from it on the CIE 1976 u'v' diagram.
//!
//! The rule is decided in
//! `docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md`.

use core::cmp::Ordering;

use super::clock::FrameNumber;
use super::detection::{Direction, pack_flags_64};
use crate::bands::same;
use crate::colour::Primaries;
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
/// For BT.709 primaries, every non-zero colour with `2 * R >= 5 * (G + B)` (`R/(R+G+B) >= 5/7`)
/// lies within CIE 1976 u'v' distance `0.1824 < 0.2 = 1/5` of every saturated red (`R >= 4*(G+B)`).
/// Because projective maps preserve convex hulls, the maximum distance is attained at extreme
/// vertices and no exact chromaticity calculation is needed.
#[inline]
fn bt709_within_fifth_of_saturated_red(code: [u16; 3], table: &[u32; 256]) -> bool {
    let r = u64::from(table[usize::from(code[0].min(255))]);
    let g = u64::from(table[usize::from(code[1].min(255))]);
    let b = u64::from(table[usize::from(code[2].min(255))]);
    r > 0 && r * 4 >= (g + b) * 9
}

#[expect(
    clippy::too_many_arguments,
    reason = "per-pixel sampled red transition check sharing caller-owned chromaticity caches"
)]
fn transition<C: CodeValues>(
    pixel: usize,
    now: RedPlanes<'_, C>,
    earlier: &[RedPlanes<'_, C>],
    photometer: &Photometer,
    bt709_fifth_table: Option<&[u32; 256]>,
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
    if !red
        && let Some(table) = bt709_fifth_table
        && bt709_within_fifth_of_saturated_red(now_code.rgb(), table)
    {
        return None;
    }
    let mut colour_now: Option<Option<ExactChromaticity>> = None;
    for frame in earlier {
        if frame.saturated_red[pixel] == red {
            continue;
        }
        let then_code = frame.code_values[pixel];
        if red
            && let Some(table) = bt709_fifth_table
            && bt709_within_fifth_of_saturated_red(then_code.rgb(), table)
        {
            continue;
        }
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
    transitions.fill(None);
    let Some((before, rest)) = earlier.split_first() else {
        return detected;
    };
    let bt709_fifth_table: Option<&[u32; 256]> = if photometer.primaries() == Primaries::Bt709
        && distance.numerator == 1
        && distance.denominator == 5
    {
        photometer.table().try_into().ok()
    } else {
        None
    };
    let mut last_now = None;
    let mut last_pair = None;
    let mut visit = |pixel: usize| {
        if let Some(found) = transition(
            pixel,
            now,
            earlier,
            photometer,
            bt709_fifth_table,
            distance,
            &mut last_now,
            &mut last_pair,
        ) {
            detected.any = true;
            detected.against_black |= found.against_black;
            transitions[pixel] = Some(found.direction);
        }
    };
    let (blocks, tail) = now.saturated_red.as_chunks::<8>();
    // A byte is nonzero only if the pixel changed sides of the red test.
    // At 25 frames per second the lookback fits two earlier frames.
    let word = |flags: &[bool; 8]| u64::from_le_bytes(flags.map(u8::from));
    let first = before.saturated_red.as_chunks::<8>().0;
    for (i, (current, previous)) in blocks.iter().zip(first).enumerate() {
        let red = word(current);
        let mut candidates = red ^ word(previous);
        for plane in rest {
            candidates |= red ^ word(&plane.saturated_red.as_chunks::<8>().0[i]);
        }
        while candidates != 0 {
            visit(i * 8 + candidates.trailing_zeros() as usize / 8);
            candidates &= candidates - 1;
        }
    }
    for i in 0..tail.len() {
        visit(blocks.len() * 8 + i);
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

/// Per-pixel excursion lookup for synchronized red cohorts.
pub(crate) trait ExcursionSource {
    fn len(&self) -> usize;
    fn origin_frame(&self, index: usize) -> FrameNumber;
    fn continuous_from(&self, index: usize) -> FrameNumber;
}

impl<T: Excursion> ExcursionSource for [T] {
    fn len(&self) -> usize {
        self.len()
    }

    fn origin_frame(&self, index: usize) -> FrameNumber {
        self[index].origin_frame()
    }

    fn continuous_from(&self, index: usize) -> FrameNumber {
        self[index].continuous_from()
    }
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
    pub(crate) continuous_from: FrameNumber,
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

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "inlined into both 8-bit and wide single-channel band loops"
    )]
    fn advance_single(
        &mut self,
        channel: Channel,
        before: [u16; 3],
        now: [u16; 3],
        before_red: bool,
        now_red: bool,
        number: FrameNumber,
    ) -> Option<[u16; 3]> {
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

    #[cfg(test)]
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
        self.advance_single(channel, before, now, before_red, now_red, number)
    }
}

/// Maps each 8-bit code value to a monotonic light-equivalence class so
/// `class[a] != class[b]` holds iff `table[a] != table[b]`.
pub(crate) fn light_classes_8(table: &[u32]) -> Option<[u8; 256]> {
    if table.len() != 256 || !table.is_sorted() {
        return None;
    }
    let mut classes = [0_u8; 256];
    let mut current = 0_u8;
    for i in 1..256 {
        if table[i] != table[i - 1] {
            current += 1;
        }
        classes[i] = current;
    }
    Some(classes)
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

#[inline]
#[expect(
    clippy::too_many_arguments,
    reason = "single-channel leg transition emission shared by 8-bit and wide loops"
)]
fn emit_single_channel(
    leg: &mut ChannelLeg,
    channel: Channel,
    shown: [u16; 3],
    seen: [u16; 3],
    before_red: bool,
    now_red: bool,
    number: FrameNumber,
    photometer: &Photometer,
    distance: ChromaticityDistance,
    transition: &mut Option<Direction>,
) -> bool {
    let Some(origin) = leg.advance_single(channel, shown, seen, before_red, now_red, number) else {
        return false;
    };
    if photometer.primaries() == Primaries::Bt709
        && distance.numerator == 1
        && distance.denominator == 5
        && let Ok(table) = <&[u32; 256]>::try_from(photometer.table())
    {
        let other_end = if now_red { origin } else { seen };
        if bt709_within_fifth_of_saturated_red(other_end, table) {
            return false;
        }
    }
    if let (Some(start), Some(end)) = (
        photometer.chromaticity(origin),
        photometer.chromaticity(seen),
    ) && distance.separates(Some(start), Some(end))
    {
        *transition = Some(if now_red {
            Direction::Rising
        } else {
            Direction::Falling
        });
        leg.marks |= ChannelLeg::EMITTED;
        return true;
    }
    false
}

/// Adds red transitions whose endpoints lie on one observed monotone RGB leg.
/// A change to a second channel ends the comparison at its previous sample.
///
/// `active` holds one bit per pixel of the band: bit `i` is set iff
/// `legs[i].channel.is_some()`. When >= 2 channels change and bit `i` is clear,
/// `legs[i]` is untouched because `continuous_from` is overwritten before it
/// can ever be read on a future single-channel leg.
#[expect(
    clippy::too_many_arguments,
    reason = "frame number, band leg state, active bitset, before/now planes, photometer, classes, distance and output"
)]
pub(crate) fn detect_single_channel<C: CodeValues>(
    number: FrameNumber,
    legs: &mut [ChannelLeg],
    active: &mut [u64],
    before: RedPlanes<'_, C>,
    now: RedPlanes<'_, C>,
    shares: RedShares<'_>,
    classes_8: Option<&[u8; 256]>,
    no_red_either: bool,
    distance: ChromaticityDistance,
    changed_mask: Option<&[u64]>,
    transitions: &mut [Option<Direction>],
) -> bool {
    const BLOCK: usize = 64;
    let photometer = shares.photometer;
    if let (Some(before_8), Some(now_8), Some(classes)) = (
        C::as_bytes(before.code_values),
        C::as_bytes(now.code_values),
        classes_8,
    ) {
        return detect_single_channel_8(
            number,
            legs,
            active,
            before_8,
            now_8,
            before.saturated_red,
            now.saturated_red,
            shares,
            classes,
            no_red_either,
            distance,
            changed_mask,
            transitions,
        );
    }
    let light = photometer.table();
    let mut added = false;
    for (block_idx, (before_blk, now_blk)) in before
        .code_values
        .chunks(BLOCK)
        .zip(now.code_values.chunks(BLOCK))
        .enumerate()
    {
        if before_blk == now_blk {
            continue;
        }
        let mut active_word = active[block_idx];
        let mut word_changed = false;
        let base = block_idx * BLOCK;
        for (offset, (&shown, &seen)) in before_blk.iter().zip(now_blk).enumerate() {
            if shown == seen {
                continue;
            }
            let shown = shown.rgb();
            let seen = seen.rgb();
            let c0 = component_changed(light, shown[0], seen[0]);
            let c1 = component_changed(light, shown[1], seen[1]);
            let c2 = component_changed(light, shown[2], seen[2]);
            let count = u8::from(c0) + u8::from(c1) + u8::from(c2);
            if count == 0 {
                continue;
            }
            let bit = 1_u64 << offset;
            if count > 1 {
                if active_word & bit != 0 {
                    active_word &= !bit;
                    word_changed = true;
                    let leg = &mut legs[base + offset];
                    leg.continuous_from = number;
                    leg.channel = None;
                }
                continue;
            }
            let channel = if c0 {
                Channel::Red
            } else if c1 {
                Channel::Green
            } else {
                Channel::Blue
            };
            if active_word & bit == 0 {
                active_word |= bit;
                word_changed = true;
            }
            let i = base + offset;
            added |= emit_single_channel(
                &mut legs[i],
                channel,
                shown,
                seen,
                before.saturated_red[i],
                now.saturated_red[i],
                number,
                photometer,
                distance,
                &mut transitions[i],
            );
        }
        if word_changed {
            active[block_idx] = active_word;
        }
    }
    added
}

/// Whether a non-red leg on `channel` that moved from `shown` to `seen` can never reach a
/// saturated red in the content's own primaries by going on along that channel: either it
/// moves away from red, or even the extreme code value of the channel stays below
/// `R >= 4 * (G + B)` with the other two components held.
#[inline]
fn leg_is_doomed_8(
    channel: Channel,
    shown: [u8; 3],
    seen: [u8; 3],
    table: &[u32; 256],
    min_light: u64,
    max_light: u64,
) -> bool {
    match channel {
        Channel::Red => {
            seen[0] < shown[0]
                || max_light
                    < 4 * (u64::from(table[usize::from(seen[1])])
                        + u64::from(table[usize::from(seen[2])]))
        }
        Channel::Green => {
            seen[1] > shown[1] || {
                let r = u64::from(table[usize::from(seen[0])]);
                r == 0 || r < 4 * (min_light + u64::from(table[usize::from(seen[2])]))
            }
        }
        Channel::Blue => {
            seen[2] > shown[2] || {
                let r = u64::from(table[usize::from(seen[0])]);
                r == 0 || r < 4 * (u64::from(table[usize::from(seen[1])]) + min_light)
            }
        }
    }
}

/// The bounds `(low, high)` such that `classes[a] != classes[b]` holds iff
/// `a.clamp(low, high) != b.clamp(low, high)`, when the classes change at every code value
/// from their first change to their last.
fn class_clamp_8(classes: &[u8; 256]) -> Option<(u8, u8)> {
    let steps = || (1..256).filter(|&i| classes[i] != classes[i - 1]);
    let first = steps().next()?;
    let last = steps().next_back()?;
    (steps().count() == last - first + 1)
        .then(|| Some((u8::try_from(first - 1).ok()?, u8::try_from(last).ok()?)))
        .flatten()
}

#[expect(
    clippy::too_many_arguments,
    reason = "specialized 8-bit single-channel band scan"
)]
#[expect(
    clippy::too_many_lines,
    reason = "per-pixel single-channel leg scan; the block skip, change mask and leg updates share one block's values (ADR 0310)"
)]
fn detect_single_channel_8(
    number: FrameNumber,
    legs: &mut [ChannelLeg],
    active: &mut [u64],
    before_codes: &[[u8; 3]],
    now_codes: &[[u8; 3]],
    before_red: &[bool],
    now_red: &[bool],
    shares: RedShares<'_>,
    classes: &[u8; 256],
    no_red_either: bool,
    distance: ChromaticityDistance,
    changed_mask: Option<&[u64]>,
    transitions: &mut [Option<Direction>],
) -> bool {
    const BLOCK: usize = 64;
    let photometer = shares.photometer;
    let table: &[u32; 256] = photometer
        .table()
        .try_into()
        .expect("8-bit classes imply a 256-entry table");
    let own_test = shares.test == RedTest::Own;
    let min_light = u64::from(table[0]);
    let max_light = u64::from(table[255]);
    let class_clamp = class_clamp_8(classes);
    let mut added = false;
    for (block_idx, (before_blk, now_blk)) in before_codes
        .chunks(BLOCK)
        .zip(now_codes.chunks(BLOCK))
        .enumerate()
    {
        let mut active_word = active[block_idx];
        let pre_mask = changed_mask.map(|masks| masks[block_idx]);
        if pre_mask == Some(0) {
            continue;
        }
        if pre_mask.is_none() && same(before_blk.as_flattened(), now_blk.as_flattened()) {
            continue;
        }
        let sparse_mask = pre_mask.filter(|&m| m.count_ones() <= 8);
        let mut word_changed = false;
        let base = block_idx * BLOCK;
        let mut cand_mask = if let Some(mask) = sparse_mask {
            mask
        } else if let Some((low, high)) = class_clamp {
            let mut flags = [0_u8; BLOCK];
            if active_word == 0 && own_test && no_red_either {
                for ((flag, &shown), &seen) in flags.iter_mut().zip(before_blk).zip(now_blk) {
                    let r0 = shown[0].clamp(low, high);
                    let r1 = seen[0].clamp(low, high);
                    let g0 = shown[1].clamp(low, high);
                    let g1 = seen[1].clamp(low, high);
                    let b0 = shown[2].clamp(low, high);
                    let b1 = seen[2].clamp(low, high);
                    let sum = u8::from(r0 != r1) + u8::from(g0 != g1) + u8::from(b0 != b1);
                    #[expect(
                        clippy::needless_bitwise_bool,
                        reason = "branch-free direction check enables auto-vectorization"
                    )]
                    let toward_red = (r1 > r0) | (g1 < g0) | (b1 < b0);
                    *flag = u8::from((sum == 1) && toward_red);
                }
                pack_flags_64(&flags, now_blk.len())
            } else {
                let mut multi = [0_u8; BLOCK];
                for (((flag, mflag), &shown), &seen) in flags
                    .iter_mut()
                    .zip(multi.iter_mut())
                    .zip(before_blk)
                    .zip(now_blk)
                {
                    let r0 = shown[0].clamp(low, high);
                    let r1 = seen[0].clamp(low, high);
                    let g0 = shown[1].clamp(low, high);
                    let g1 = seen[1].clamp(low, high);
                    let b0 = shown[2].clamp(low, high);
                    let b1 = seen[2].clamp(low, high);
                    let sum = u8::from(r0 != r1) + u8::from(g0 != g1) + u8::from(b0 != b1);
                    *flag = u8::from(sum == 1);
                    *mflag = u8::from(sum > 1);
                }
                if active_word != 0 {
                    let multi_mask = pack_flags_64(&multi, now_blk.len());
                    if active_word & multi_mask != 0 {
                        active_word &= !multi_mask;
                        word_changed = true;
                    }
                }
                pack_flags_64(&flags, now_blk.len())
            }
        } else {
            let mut mask = 0_u64;
            let mut multi_mask = 0_u64;
            for (offset, (&shown, &seen)) in before_blk.iter().zip(now_blk).enumerate() {
                let c0 = classes[usize::from(shown[0])] != classes[usize::from(seen[0])];
                let c1 = classes[usize::from(shown[1])] != classes[usize::from(seen[1])];
                let c2 = classes[usize::from(shown[2])] != classes[usize::from(seen[2])];
                let count = u8::from(c0) + u8::from(c1) + u8::from(c2);
                mask |= u64::from(count == 1) << offset;
                multi_mask |= u64::from(count > 1) << offset;
            }
            if active_word & multi_mask != 0 {
                active_word &= !multi_mask;
                word_changed = true;
            }
            mask
        };
        while cand_mask != 0 {
            let offset = cand_mask.trailing_zeros() as usize;
            cand_mask &= cand_mask - 1;
            let shown = before_blk[offset];
            let seen = now_blk[offset];
            let bit = 1_u64 << offset;
            let c0 = classes[usize::from(shown[0])] != classes[usize::from(seen[0])];
            let c1 = classes[usize::from(shown[1])] != classes[usize::from(seen[1])];
            let c2 = classes[usize::from(shown[2])] != classes[usize::from(seen[2])];
            let count = u8::from(c0) + u8::from(c1) + u8::from(c2);
            if count == 0 {
                continue;
            }
            if count > 1 {
                if active_word & bit != 0 {
                    // Lazy clear: the next fresh start overwrites `legs[i]` completely without
                    // reading stale fields, avoiding a DRAM miss on multi-channel changes.
                    active_word &= !bit;
                    word_changed = true;
                }
                continue;
            }
            let i = base + offset;
            let (b_red, n_red) = if no_red_either {
                (false, false)
            } else {
                (before_red[i], now_red[i])
            };
            let channel = if c0 {
                Channel::Red
            } else if c1 {
                Channel::Green
            } else {
                Channel::Blue
            };
            if active_word & bit == 0 {
                // Under `RedTest::Own`, a fresh non-red monotonic single-channel leg that
                // cannot possibly reach `R > 0 && R >= 4*(G + B)` by continuing along its
                // channel can never emit, and any reversal or channel switch overwrites
                // `continuous_from`. Skipping it avoids reading or writing `legs[i]`.
                if own_test
                    && !b_red
                    && !n_red
                    && leg_is_doomed_8(channel, shown, seen, table, min_light, max_light)
                {
                    continue;
                }
                active_word |= bit;
                word_changed = true;
                let marks = if b_red { ChannelLeg::ORIGIN_RED } else { 0 };
                legs[i] = ChannelLeg {
                    origin: u16::from(shown[channel as usize]),
                    origin_frame: number - 1,
                    continuous_from: number,
                    channel: Some(channel),
                    marks,
                };
                if b_red == n_red {
                    continue;
                }
            }
            added |= emit_single_channel(
                &mut legs[i],
                channel,
                shown.map(u16::from),
                seen.map(u16::from),
                b_red,
                n_red,
                number,
                photometer,
                distance,
                &mut transitions[i],
            );
            // A leg that has emitted nothing, did not start at a saturated red and cannot reach
            // one along its channel ends without emitting, and its next start overwrites all of
            // it, as for a leg never started.
            let leg = &legs[i];
            if own_test
                && !n_red
                && !leg.emitted()
                && !leg.origin_red()
                && leg_is_doomed_8(channel, shown, seen, table, min_light, max_light)
            {
                active_word &= !bit;
                word_changed = true;
            }
        }
        if word_changed {
            active[block_idx] = active_word;
        }
    }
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
    pub(crate) continuous_from: FrameNumber,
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
            if !red_shown || compare_shares(seen, sample.light(self.extreme)) != Ordering::Less {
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

const PHASE_DARK: u8 = 0;
const PHASE_BEFORE_NOT_RED: u8 = 1;
const PHASE_BEFORE_ZERO_RED: u8 = 2;
const PHASE_BEFORE_RED: u8 = 3;
const PHASE_AFTER_RISING: u8 = 4;
const PHASE_AFTER_RISING_COUNTERED: u8 = 5;
const PHASE_AFTER_FALLING: u8 = 6;
const PHASE_AFTER_FALLING_COUNTERED: u8 = 7;

/// Hot 4-byte per-pixel state for 8-bit own-primaries red-share tracking:
/// `[turning_r, turning_g, turning_b, phase]`. Halves DRAM streaming traffic
/// (8.3 MB at 1080p vs 16.6 MB) because `origin_frame` is only touched when
/// `turning` changes or matches `shown`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HotShare8 {
    turning: [u8; 3],
    phase: u8,
}

/// Cold 12-byte per-pixel state touched only on dark, saturated-red, or post-transition pixels.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ColdShare8 {
    extreme: [u8; 3],
    _pad: u8,
    extreme_frame: FrameNumber,
    pub(crate) continuous_from: FrameNumber,
}

const _: () = assert!(size_of::<HotShare8>() == 4);
const _: () = assert!(size_of::<ColdShare8>() == 12);

impl ShareExtrema {
    fn from_8(hot: HotShare8, origin_frame: FrameNumber, cold: ColdShare8) -> Self {
        let phase = match hot.phase {
            PHASE_DARK => Phase::Dark,
            PHASE_BEFORE_NOT_RED | PHASE_BEFORE_ZERO_RED => Phase::Before { red: false },
            PHASE_BEFORE_RED => Phase::Before { red: true },
            PHASE_AFTER_RISING => Phase::After {
                direction: Direction::Rising,
                countered: false,
            },
            PHASE_AFTER_RISING_COUNTERED => Phase::After {
                direction: Direction::Rising,
                countered: true,
            },
            PHASE_AFTER_FALLING => Phase::After {
                direction: Direction::Falling,
                countered: false,
            },
            _ => Phase::After {
                direction: Direction::Falling,
                countered: true,
            },
        };
        Self {
            turning: hot.turning.map(u16::from),
            extreme: cold.extreme.map(u16::from),
            origin_frame,
            extreme_frame: cold.extreme_frame,
            continuous_from: cold.continuous_from,
            phase,
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "8-bit video code values are in 0..=255"
    )]
    fn to_8(self, table: &[u32; 256]) -> (HotShare8, FrameNumber, ColdShare8) {
        let turning = self.turning.map(|c| c as u8);
        let phase = match self.phase {
            Phase::Dark => PHASE_DARK,
            Phase::Before { red: false } => {
                if table[usize::from(turning[0])] == 0 {
                    PHASE_BEFORE_ZERO_RED
                } else {
                    PHASE_BEFORE_NOT_RED
                }
            }
            Phase::Before { red: true } => PHASE_BEFORE_RED,
            Phase::After {
                direction: Direction::Rising,
                countered: false,
            } => PHASE_AFTER_RISING,
            Phase::After {
                direction: Direction::Rising,
                countered: true,
            } => PHASE_AFTER_RISING_COUNTERED,
            Phase::After {
                direction: Direction::Falling,
                countered: false,
            } => PHASE_AFTER_FALLING,
            Phase::After {
                direction: Direction::Falling,
                countered: true,
            } => PHASE_AFTER_FALLING_COUNTERED,
        };
        (
            HotShare8 { turning, phase },
            self.origin_frame,
            ColdShare8 {
                extreme: self.extreme.map(|c| c as u8),
                _pad: 0,
                extreme_frame: self.extreme_frame,
                continuous_from: self.continuous_from,
            },
        )
    }
}

const SHARE_RATIO_SCALE: u64 = 8_192;
const SHARE_RATIO_SENTINEL: u16 = 0x7FFF;
const SHARE_WAS_TURNING_BIT: u16 = 0x8000;

/// Encodes an upper bound on `h.turning`'s red-to-other ratio (`ceil(R * 8192 / (G + B))`) into
/// bits 0..15, and whether `seen == h.turning` into bit 15. Any non-idle phase or ratio near 4
/// stores [`SHARE_RATIO_SENTINEL`], forcing the exact `ShareBand::advance` path.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped strictly below SHARE_RATIO_SENTINEL (0x7FFF) before cast to u16"
)]
fn encode_min_ratio(h: HotShare8, seen: [u8; 3], table: &[u32; 256]) -> u16 {
    let base_phase = h.phase & 7;
    let q = if base_phase == PHASE_BEFORE_ZERO_RED {
        0_u16
    } else if base_phase == PHASE_BEFORE_NOT_RED {
        let tr = u64::from(table[usize::from(h.turning[0])]);
        let to = u64::from(table[usize::from(h.turning[1])])
            + u64::from(table[usize::from(h.turning[2])]);
        if to == 0 {
            SHARE_RATIO_SENTINEL
        } else {
            let ceil = (tr * SHARE_RATIO_SCALE).div_ceil(to);
            if ceil < u64::from(SHARE_RATIO_SENTINEL) {
                ceil as u16
            } else {
                SHARE_RATIO_SENTINEL
            }
        }
    } else {
        SHARE_RATIO_SENTINEL
    };
    if q < SHARE_RATIO_SENTINEL && seen == h.turning {
        q | SHARE_WAS_TURNING_BIT
    } else {
        q
    }
}

/// Storage for per-pixel red-share extrema: hot/warm/cold split for 8-bit own-primaries video,
/// full `ShareExtrema` otherwise.
#[derive(Debug, Default)]
pub(crate) enum ShareStates {
    #[default]
    Empty,
    EightOwn {
        hot: Vec<HotShare8>,
        origins: Vec<FrameNumber>,
        cold: Vec<ColdShare8>,
        min_ratio: Vec<u16>,
    },
    General(Vec<ShareExtrema>),
}

impl ShareStates {
    pub(crate) fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    pub(crate) fn init_eight_own(&mut self, pixels: usize, last_dark: &[FrameNumber]) {
        let hot = vec![HotShare8::default(); pixels];
        let origins = vec![0_u32; pixels];
        let mut cold = vec![ColdShare8::default(); pixels];
        let min_ratio = vec![SHARE_RATIO_SENTINEL; pixels];
        if !last_dark.is_empty() {
            for (slot, &dark_at) in cold.iter_mut().zip(last_dark) {
                slot.continuous_from = dark_at;
            }
        }
        *self = Self::EightOwn {
            hot,
            origins,
            cold,
            min_ratio,
        };
    }

    pub(crate) fn init_general(&mut self, pixels: usize, last_dark: &[FrameNumber]) {
        let mut states = vec![ShareExtrema::default(); pixels];
        if !last_dark.is_empty() {
            for (state, &dark_at) in states.iter_mut().zip(last_dark) {
                *state = ShareExtrema::with_continuous_from(dark_at);
            }
        }
        *self = Self::General(states);
    }
}

impl ExcursionSource for ShareStates {
    fn len(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::EightOwn { hot, .. } => hot.len(),
            Self::General(states) => states.len(),
        }
    }

    fn origin_frame(&self, index: usize) -> FrameNumber {
        match self {
            Self::Empty => 0,
            Self::EightOwn { origins, .. } => origins[index],
            Self::General(states) => states[index].origin_frame(),
        }
    }

    fn continuous_from(&self, index: usize) -> FrameNumber {
        match self {
            Self::Empty => 0,
            Self::EightOwn { cold, .. } => cold[index].continuous_from,
            Self::General(states) => states[index].continuous_from(),
        }
    }
}

/// The light of 8-bit code values in the content's own primaries.
#[inline]
fn light_8(table: &[u32; 256], code: [u8; 3]) -> [u64; 3] {
    code.map(|c| u64::from(table[usize::from(c)]))
}

/// [`compare_shares`] on own-primaries light from a 256-entry table: entries are at most
/// 2^30, so each product stays below 2^61.
#[inline]
fn compare_shares_8(
    [red, green, blue]: [u64; 3],
    [other_red, other_green, other_blue]: [u64; 3],
) -> Ordering {
    (red * (other_green + other_blue)).cmp(&(other_red * (green + blue)))
}

/// [`ShareExtrema::advance`] for a pixel after a falling red transition and a sample with
/// light that is no saturated red, where no chromaticity decides. Returns `false`, with the
/// state untouched, when the turning point is a saturated red, whose distance decides.
#[inline]
fn after_falling_not_red_8(
    hot: &mut HotShare8,
    origin_frame: &mut FrameNumber,
    cold: &mut ColdShare8,
    shown: [u8; 3],
    seen: [u8; 3],
    table: &[u32; 256],
    number: FrameNumber,
) -> bool {
    let countered = hot.phase == PHASE_AFTER_FALLING_COUNTERED;
    let seen_light = light_8(table, seen);
    if compare_shares_8(seen_light, light_8(table, cold.extreme)) != Ordering::Greater {
        if countered && shown == hot.turning {
            *origin_frame = number - 1;
        }
        cold.extreme = seen;
        cold.extreme_frame = number;
        hot.phase = PHASE_AFTER_FALLING;
        return true;
    }
    if countered {
        let turning_light = light_8(table, hot.turning);
        let [red, green, blue] = turning_light;
        if red > 0 && red >= 4 * (green + blue) {
            return false;
        }
        if shown == cold.extreme {
            cold.extreme_frame = number - 1;
        }
        if compare_shares_8(seen_light, turning_light) == Ordering::Less {
            if shown == hot.turning {
                *origin_frame = number - 1;
            }
            return true;
        }
    } else if shown == cold.extreme {
        cold.extreme_frame = number - 1;
    }
    hot.turning = seen;
    *origin_frame = number;
    hot.phase = PHASE_AFTER_FALLING_COUNTERED;
    true
}

/// [`ShareExtrema::advance`] for a pixel after a rising red transition and a sample with
/// light that is no saturated red, when the sample's share reaches the extreme. Returns
/// `false`, with the state untouched, when it falls short, where the distance decides.
#[inline]
fn after_rising_not_red_8(
    hot: &mut HotShare8,
    origin_frame: &mut FrameNumber,
    cold: &mut ColdShare8,
    shown: [u8; 3],
    seen: [u8; 3],
    table: &[u32; 256],
    number: FrameNumber,
) -> bool {
    if compare_shares_8(light_8(table, seen), light_8(table, cold.extreme)) == Ordering::Less {
        return false;
    }
    if hot.phase == PHASE_AFTER_RISING_COUNTERED && shown == hot.turning {
        *origin_frame = number - 1;
    }
    cold.extreme = seen;
    cold.extreme_frame = number;
    hot.phase = PHASE_AFTER_RISING;
    true
}

/// One independent 8-bit share detector on a band of the shared RGB input.
pub(crate) struct ShareBand<'a> {
    pub(crate) hot: &'a mut [HotShare8],
    pub(crate) origins: &'a mut [FrameNumber],
    pub(crate) cold: &'a mut [ColdShare8],
    pub(crate) min_ratio: &'a mut [u16],
    pub(crate) table: &'a [u32; 256],
    pub(crate) flags: &'a [bool],
    pub(crate) no_red_now: bool,
    pub(crate) photometer: &'a Photometer,
    pub(crate) distance: ChromaticityDistance,
    pub(crate) transitions: &'a mut [Option<Direction>],
}

impl ShareBand<'_> {
    /// Before the first rise the endpoints bracket all seen shares.
    /// After a rise with a counter, only a new high can discard the low
    /// without checking its distance from the current red.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "both calls in the paired loop use halves of the same packed light values"
    )]
    fn red_range(
        &mut self,
        i: usize,
        number: FrameNumber,
        shown: [u8; 3],
        seen: [u8; 3],
        red: u64,
        other: u64,
    ) -> bool {
        let hot = &mut self.hot[i];
        let cold = &mut self.cold[i];
        let first = hot.phase == PHASE_BEFORE_RED;
        let [lr, lg, lb] = light_8(self.table, hot.turning);
        let [hr, hg, hb] = light_8(self.table, cold.extreme);
        let low = red * (lg + lb) <= lr * other;
        let high = red * (hg + hb) >= hr * other;
        if shown == hot.turning {
            self.origins[i] = number - 1;
        }
        if (first || !high)
            && (lr == 0 || lr < 4 * (lg + lb))
            && Self::beyond(
                self.photometer,
                self.distance,
                self.table,
                hot.turning,
                seen,
                true,
            )
        {
            if !first {
                cold.continuous_from = self.origins[i];
            }
            cold.extreme = seen;
            cold.extreme_frame = number;
            hot.phase = PHASE_AFTER_RISING;
            self.transitions[i] = Some(Direction::Rising);
            return true;
        }
        if high {
            cold.extreme = seen;
            cold.extreme_frame = number;
            if !first {
                hot.phase = PHASE_AFTER_RISING;
                return false;
            }
        } else if shown == cold.extreme {
            cold.extreme_frame = number - 1;
        }
        if low {
            hot.turning = seen;
            self.origins[i] = number;
        }
        false
    }

    #[inline]
    fn beyond(
        photometer: &Photometer,
        distance: ChromaticityDistance,
        table: &[u32; 256],
        point: [u8; 3],
        seen: [u8; 3],
        seen_red: bool,
    ) -> bool {
        if photometer.primaries() == Primaries::Bt709
            && distance.numerator == 1
            && distance.denominator == 5
        {
            let non_red = if seen_red { point } else { seen };
            if bt709_within_fifth_of_saturated_red(non_red.map(u16::from), table) {
                return false;
            }
        }
        distance.separates(
            photometer.chroma8_exact(point),
            photometer.chroma8_exact(seen),
        )
    }

    /// Resolve a coloured change directly in the byte representation.
    /// The first turning point can itself be red. Later, only the counter
    /// to an established extreme can restart a same-direction sequence.
    fn coloured(
        &mut self,
        i: usize,
        number: FrameNumber,
        shown: [u8; 3],
        seen: [u8; 3],
        red: bool,
    ) -> Option<Direction> {
        let hot = &mut self.hot[i];
        let cold = &mut self.cold[i];
        let origin = &mut self.origins[i];
        let light = light_8(self.table, seen);
        let saturated = |[r, g, b]: [u64; 3]| r > 0 && r >= 4 * (g + b);
        let far =
            |point| Self::beyond(self.photometer, self.distance, self.table, point, seen, red);
        if shown == cold.extreme {
            cold.extreme_frame = number - 1;
        }
        if hot.phase <= PHASE_BEFORE_RED {
            if shown == hot.turning {
                *origin = number - 1;
            }
            if red {
                let lowest = light_8(self.table, hot.turning);
                if !saturated(lowest) && far(hot.turning) {
                    cold.extreme = seen;
                    cold.extreme_frame = number;
                    hot.phase = PHASE_AFTER_RISING;
                    return Some(Direction::Rising);
                }
                if hot.phase != PHASE_BEFORE_RED
                    || compare_shares_8(light, light_8(self.table, cold.extreme)) != Ordering::Less
                {
                    cold.extreme = seen;
                    cold.extreme_frame = number;
                }
                hot.phase = PHASE_BEFORE_RED;
                if compare_shares_8(light, lowest) != Ordering::Greater {
                    hot.turning = seen;
                    *origin = number;
                }
            } else if far(cold.extreme) {
                hot.turning = cold.extreme;
                *origin = cold.extreme_frame;
                cold.extreme = seen;
                cold.extreme_frame = number;
                hot.phase = PHASE_AFTER_FALLING;
                return Some(Direction::Falling);
            } else if compare_shares_8(light, light_8(self.table, hot.turning)) != Ordering::Greater
            {
                hot.turning = seen;
                *origin = number;
            }
            return None;
        }
        let rising = hot.phase < PHASE_AFTER_FALLING;
        let countered = hot.phase & 1 != 0;
        if countered && shown == hot.turning {
            *origin = number - 1;
        }
        let back = if rising {
            Ordering::Less
        } else {
            Ordering::Greater
        };
        if compare_shares_8(light, light_8(self.table, cold.extreme)) != back {
            cold.extreme = seen;
            cold.extreme_frame = number;
            hot.phase &= !1;
            return None;
        }
        if rising != red && far(cold.extreme) {
            hot.turning = cold.extreme;
            *origin = cold.extreme_frame;
            cold.extreme = seen;
            cold.extreme_frame = number;
            hot.phase = if red {
                PHASE_AFTER_RISING
            } else {
                PHASE_AFTER_FALLING
            };
            return Some(if red {
                Direction::Rising
            } else {
                Direction::Falling
            });
        }
        if countered {
            let turn = light_8(self.table, hot.turning);
            if rising == red && saturated(turn) != red && far(hot.turning) {
                cold.continuous_from = *origin;
                cold.extreme = seen;
                cold.extreme_frame = number;
                hot.phase &= !1;
                return Some(if red {
                    Direction::Rising
                } else {
                    Direction::Falling
                });
            }
            if compare_shares_8(light, turn) == back.reverse() {
                return None;
            }
        }
        hot.turning = seen;
        *origin = number;
        hot.phase |= 1;
        None
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the specialised phase updates and the general advance share one pixel and its history"
    )]
    fn advance(
        &mut self,
        i: usize,
        number: FrameNumber,
        shown: [u8; 3],
        seen: [u8; 3],
        now_red: bool,
        min_nonzero: usize,
    ) -> bool {
        let table = self.table;
        let hot = &mut self.hot;
        let cold = &mut self.cold;
        let origins = &mut self.origins;
        let h = &mut hot[i];
        if !now_red {
            let seen_r_zero = usize::from(seen[0]) < min_nonzero;
            // Any dark pixel resets every phase to `PHASE_DARK` without invoking `ShareExtrema`.
            if seen_r_zero
                && usize::from(seen[1]) < min_nonzero
                && usize::from(seen[2]) < min_nonzero
            {
                if h.phase != PHASE_DARK {
                    *h = HotShare8::default();
                    origins[i] = 0;
                }
                cold[i] = ColdShare8 {
                    continuous_from: number,
                    ..ColdShare8::default()
                };
                return false;
            }
            // A non-red counter to a fall cannot emit before another red.
            // That red outweighs every such counter, so retain only the minimum.
            if h.phase == PHASE_AFTER_FALLING {
                h.turning = cold[i].extreme;
                origins[i] = cold[i].extreme_frame;
                h.phase = 8 | if usize::from(h.turning[0]) < min_nonzero {
                    PHASE_BEFORE_ZERO_RED
                } else {
                    PHASE_BEFORE_NOT_RED
                };
            }
            match h.phase & 7 {
                PHASE_DARK => {
                    if usize::from(shown[0]) < min_nonzero
                        && usize::from(shown[1]) < min_nonzero
                        && usize::from(shown[2]) < min_nonzero
                    {
                        h.turning = seen;
                        origins[i] = number;
                        h.phase = if seen_r_zero {
                            PHASE_BEFORE_ZERO_RED
                        } else {
                            PHASE_BEFORE_NOT_RED
                        };
                        return false;
                    }
                }
                PHASE_BEFORE_ZERO_RED => {
                    if !seen_r_zero {
                        if shown == h.turning {
                            origins[i] = number - 1;
                        }
                        return false;
                    }
                    h.turning = seen;
                    origins[i] = number;
                    return false;
                }
                PHASE_BEFORE_NOT_RED => {
                    if seen_r_zero {
                        h.turning = seen;
                        origins[i] = number;
                        h.phase = (h.phase & 8) | PHASE_BEFORE_ZERO_RED;
                        return false;
                    }
                    if shown == h.turning {
                        origins[i] = number - 1;
                    }
                    if seen[0] == seen[1] && seen[1] == seen[2] {
                        // Grey pixel has exact red share 1/3 (R / (G + B) = 1/2).
                        let t = h.turning;
                        if t[0] == t[1] && t[1] == t[2] {
                            h.turning = seen;
                            origins[i] = number;
                            return false;
                        }
                        let base_red = u64::from(table[usize::from(t[0])]);
                        let base_other = u64::from(table[usize::from(t[1])])
                            + u64::from(table[usize::from(t[2])]);
                        if base_other <= 2 * base_red {
                            h.turning = seen;
                            origins[i] = number;
                        }
                        return false;
                    }
                    let seen_red = table[usize::from(seen[0])];
                    let seen_other = table[usize::from(seen[1])] + table[usize::from(seen[2])];
                    let base_red = table[usize::from(h.turning[0])];
                    let base_other =
                        table[usize::from(h.turning[1])] + table[usize::from(h.turning[2])];
                    // Table entries are <= MAX_LIGHT = 2^30, so seen_red * base_other <= 2^61 fits u64.
                    if u64::from(seen_red) * u64::from(base_other)
                        <= u64::from(base_red) * u64::from(seen_other)
                    {
                        h.turning = seen;
                        origins[i] = number;
                    }
                    return false;
                }
                PHASE_AFTER_FALLING | PHASE_AFTER_FALLING_COUNTERED => {
                    if after_falling_not_red_8(
                        h,
                        &mut origins[i],
                        &mut cold[i],
                        shown,
                        seen,
                        table,
                        number,
                    ) {
                        return false;
                    }
                }
                #[expect(
                    clippy::collapsible_match,
                    reason = "a guard cannot borrow `h` mutably while `h.phase` is matched"
                )]
                PHASE_AFTER_RISING | PHASE_AFTER_RISING_COUNTERED => {
                    if after_rising_not_red_8(
                        h,
                        &mut origins[i],
                        &mut cold[i],
                        shown,
                        seen,
                        table,
                        number,
                    ) {
                        return false;
                    }
                }
                _ => {}
            }
        }
        if h.phase & 8 != 0 {
            cold[i].extreme = h.turning;
            cold[i].extreme_frame = origins[i];
            h.phase = PHASE_AFTER_FALLING;
        }
        if h.phase != PHASE_DARK {
            if let Some(direction) = self.coloured(i, number, shown, seen, now_red) {
                self.transitions[i] = Some(direction);
                return true;
            }
            return false;
        }
        let mut state = ShareExtrema::from_8(*h, origins[i], cold[i]);
        let found = state.advance(&Sample {
            before: shown.map(u16::from),
            now: seen.map(u16::from),
            now_red,
            number,
            photometer: self.photometer,
            test: RedTest::Own,
            distance: self.distance,
        });
        (*h, origins[i], cold[i]) = state.to_8(table);

        if found.is_some() {
            self.transitions[i] = found;
        }
        found.is_some()
    }
}

/// Visit changed RGB values once. If neither detector has seen red yet,
/// both need only the order of two red shares, each under its own transfer table.
#[expect(
    clippy::too_many_lines,
    reason = "paired two-table red share fast path with unchanged-block and monotone-ratio pruning"
)]
pub(crate) fn share_pair(
    number: FrameNumber,
    before: &[[u8; 3]],
    now: &[[u8; 3]],
    changed_mask: Option<&[u64]>,
    a: &mut ShareBand<'_>,
    b: &mut ShareBand<'_>,
) -> (bool, bool) {
    // Each channel occupies a 32-bit lane. Even the sum of green and blue
    // fits in a lane because no channel exceeds 2^30.
    let both: [u64; 256] =
        core::array::from_fn(|i| u64::from(a.table[i]) | (u64::from(b.table[i]) << 32));
    let lights = |[r, g, b]: [u8; 3]| {
        (
            both[usize::from(r)],
            both[usize::from(g)] + both[usize::from(b)],
        )
    };
    let min_a = a.table.iter().position(|&v| v > 0).unwrap_or(256);
    let min_b = b.table.iter().position(|&v| v > 0).unwrap_or(256);
    let min_both = min_a.max(min_b);
    let mut any_a = false;
    let mut any_b = false;
    for (block, (shown, seen)) in before.chunks(64).zip(now.chunks(64)).enumerate() {
        let mut mask = if let Some(masks) = changed_mask {
            masks[block]
        } else {
            let mut flags = [0_u8; 64];
            for ((flag, prior), current) in flags.iter_mut().zip(shown).zip(seen) {
                *flag = u8::from(prior != current);
            }
            pack_flags_64(&flags, seen.len())
        };
        while mask != 0 {
            let offset = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let i = block * 64 + offset;
            let prior = shown[offset];
            let current = seen[offset];
            let red_a = !a.no_red_now && a.flags[i];
            let red_b = !b.no_red_now && b.flags[i];
            let ra = a.min_ratio[i];
            let rb = b.min_ratio[i];
            if !red_a && !red_b {
                let qa = ra & !SHARE_WAS_TURNING_BIT;
                let qb = rb & !SHARE_WAS_TURNING_BIT;
                if qa < SHARE_RATIO_SENTINEL && qb < SHARE_RATIO_SENTINEL {
                    let skip_both = if (qa | qb) == 0 && usize::from(current[0]) >= min_both {
                        true
                    } else {
                        let (current_red, other) = lights(current);
                        let sra = current_red & 0xffff_ffff;
                        let srb = current_red >> 32;
                        let skip_a = if qa == 0 {
                            sra > 0
                        } else {
                            sra * SHARE_RATIO_SCALE > u64::from(qa) * (other & 0xffff_ffff)
                        };
                        let skip_b = if qb == 0 {
                            srb > 0
                        } else {
                            srb * SHARE_RATIO_SCALE > u64::from(qb) * (other >> 32)
                        };
                        skip_a && skip_b
                    };
                    if skip_both {
                        if ra != qa {
                            a.origins[i] = number - 1;
                            a.min_ratio[i] = qa;
                        }
                        if rb != qb {
                            b.origins[i] = number - 1;
                            b.min_ratio[i] = qb;
                        }
                        continue;
                    }
                }
            }
            let first = a.hot[i];
            let second = b.hot[i];
            let idle = |phase: u8| (phase & 7).wrapping_sub(PHASE_BEFORE_NOT_RED) <= 1;
            let range =
                |phase: u8| matches!(phase, PHASE_AFTER_RISING_COUNTERED | PHASE_BEFORE_RED);
            if !red_a
                && !red_b
                && (usize::from(current[0]) >= min_both)
                && idle(first.phase)
                && idle(second.phase)
            {
                // A positive red share exceeds any zero minimum. The same
                // product test handles both with no special case for zero.
                let (current_red, other) = lights(current);
                let [ar, ag, ab] = light_8(a.table, first.turning);
                let [br, bg, bb] = light_8(b.table, second.turning);
                let better_a =
                    (current_red & 0xffff_ffff) * (ag + ab) <= ar * (other & 0xffff_ffff);
                let better_b = (current_red >> 32) * (bg + bb) <= br * (other >> 32);
                let refresh_a = better_a || (prior == first.turning);
                let refresh_b = better_b || (prior == second.turning);
                if refresh_a || refresh_b {
                    if better_a {
                        a.hot[i].turning = current;
                    }
                    if better_b {
                        b.hot[i].turning = current;
                    }
                    if refresh_a {
                        a.origins[i] = number - u32::from(!better_a);
                    }
                    if refresh_b {
                        b.origins[i] = number - u32::from(!better_b);
                    }
                }
            } else if red_a & red_b & range(first.phase) & range(second.phase) {
                let (red, other) = lights(current);
                any_a |= a.red_range(
                    i,
                    number,
                    prior,
                    current,
                    red & 0xffff_ffff,
                    other & 0xffff_ffff,
                );
                any_b |= b.red_range(i, number, prior, current, red >> 32, other >> 32);
            } else {
                any_a |= a.advance(i, number, prior, current, red_a, min_a);
                any_b |= b.advance(i, number, prior, current, red_b, min_b);
            }
            if a.hot[i] != first || ra & SHARE_WAS_TURNING_BIT != 0 {
                a.min_ratio[i] = encode_min_ratio(a.hot[i], current, a.table);
            } else if ra < SHARE_RATIO_SENTINEL && current == a.hot[i].turning {
                a.min_ratio[i] = ra | SHARE_WAS_TURNING_BIT;
            }
            if b.hot[i] != second || rb & SHARE_WAS_TURNING_BIT != 0 {
                b.min_ratio[i] = encode_min_ratio(b.hot[i], current, b.table);
            } else if rb < SHARE_RATIO_SENTINEL && current == b.hot[i].turning {
                b.min_ratio[i] = rb | SHARE_WAS_TURNING_BIT;
            }
        }
    }
    (any_a, any_b)
}

#[expect(
    clippy::too_many_arguments,
    reason = "8-bit share history and frame inputs"
)]
pub(crate) fn detect_share_extrema_8_own(
    number: FrameNumber,
    hot: &mut [HotShare8],
    origins: &mut [FrameNumber],
    cold: &mut [ColdShare8],
    min_ratio: &mut [u16],
    before: RedPlanes<'_, [u8; 3]>,
    now: RedPlanes<'_, [u8; 3]>,
    table: &[u32; 256],
    no_red_now: bool,
    photometer: &Photometer,
    distance: ChromaticityDistance,
    changed_mask: Option<&[u64]>,
    transitions: &mut [Option<Direction>],
) -> bool {
    let mut band = ShareBand {
        hot,
        origins,
        cold,
        min_ratio,
        table,
        flags: now.saturated_red,
        no_red_now,
        photometer,
        distance,
        transitions,
    };
    let min_nonzero = table.iter().position(|&v| v > 0).unwrap_or(256);
    let mut added = false;
    for (block, (shown, seen)) in before
        .code_values
        .chunks(64)
        .zip(now.code_values.chunks(64))
        .enumerate()
    {
        let mut mask = if let Some(masks) = changed_mask {
            masks[block]
        } else {
            let mut flags = [0_u8; 64];
            for ((flag, x), y) in flags.iter_mut().zip(shown).zip(seen) {
                *flag = u8::from(x != y);
            }
            pack_flags_64(&flags, seen.len())
        };
        while mask != 0 {
            let offset = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let i = block * 64 + offset;
            let current = seen[offset];
            let now_red = !no_red_now && band.flags[i];
            let r = band.min_ratio[i];
            if !now_red {
                let q = r & !SHARE_WAS_TURNING_BIT;
                if q < SHARE_RATIO_SENTINEL {
                    let skip = if q == 0 {
                        usize::from(current[0]) >= min_nonzero
                    } else {
                        let sr = u64::from(table[usize::from(current[0])]);
                        let so = u64::from(table[usize::from(current[1])])
                            + u64::from(table[usize::from(current[2])]);
                        sr * SHARE_RATIO_SCALE > u64::from(q) * so
                    };
                    if skip {
                        if r != q {
                            band.origins[i] = number - 1;
                            band.min_ratio[i] = q;
                        }
                        continue;
                    }
                }
            }
            let prev_hot = band.hot[i];
            added |= band.advance(i, number, shown[offset], current, now_red, min_nonzero);
            let new_hot = band.hot[i];
            if new_hot == prev_hot {
                let q = r & !SHARE_WAS_TURNING_BIT;
                if q < SHARE_RATIO_SENTINEL {
                    band.min_ratio[i] = if current == new_hot.turning {
                        q | SHARE_WAS_TURNING_BIT
                    } else {
                        q
                    };
                }
            } else {
                band.min_ratio[i] = encode_min_ratio(new_hot, current, table);
            }
        }
    }
    added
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

    fn random_red_frames_8(pixels: usize) -> Vec<Vec<[u8; 3]>> {
        let palette: [[u8; 3]; 16] = [
            [0, 0, 0],
            [15, 15, 15],
            [16, 16, 16],
            [16, 16, 120],
            [16, 120, 16],
            [80, 80, 80],
            [200, 200, 200],
            [255, 0, 0],
            [235, 16, 16],
            [220, 40, 40],
            [220, 100, 40],
            [220, 100, 100],
            [180, 100, 100],
            [240, 16, 16],
            [100, 20, 20],
            [255, 255, 255],
        ];
        let mut seed = 0xfeed_face_cafe_babe_u64;
        let mut frames: Vec<Vec<[u8; 3]>> = Vec::new();
        for f in 0_usize..24 {
            let mut frame = vec![[0_u8; 3]; pixels];
            for (i, slot) in frame.iter_mut().enumerate() {
                if f > 0 && i / 64 == 1 && f.is_multiple_of(4) {
                    *slot = frames[f - 1][i];
                } else if f > 0 && f % 3 == 1 {
                    let mut pixel = frames[f - 1][i];
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let ch = usize::try_from(seed >> 62).expect("2 bits") % 3;
                    let pick = usize::try_from(seed >> 56).expect("byte");
                    pixel[ch] = palette[pick % palette.len()][ch];
                    *slot = pixel;
                } else {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let pick = usize::try_from(seed >> 56).expect("byte");
                    *slot = palette[pick % palette.len()];
                }
            }
            frames.push(frame);
        }
        frames
    }

    #[test]
    fn class_clamp_8_matches_classes() {
        let mut plateau = [0_u32; 256];
        for (i, light) in plateau.iter_mut().enumerate() {
            *light = u32::try_from(i.clamp(20, 240)).expect("byte");
        }
        let mut tables = vec![plateau.to_vec()];
        for (model, range) in [
            (PhotometricModel::Bt1886, Range::Narrow),
            (PhotometricModel::OfcomTable, Range::Narrow),
            (PhotometricModel::Srgb, Range::Full),
        ] {
            let photometer =
                Photometer::new(model, BitDepth::new(8).unwrap(), range, Primaries::Bt709);
            tables.push(photometer.table().to_vec());
        }
        let mut clamped = 0;
        for table in tables {
            let classes = light_classes_8(&table).expect("8-bit monotonic table");
            let Some((low, high)) = class_clamp_8(&classes) else {
                continue;
            };
            clamped += 1;
            for a in 0..=255_u8 {
                for b in 0..=255_u8 {
                    assert_eq!(
                        classes[usize::from(a)] != classes[usize::from(b)],
                        a.clamp(low, high) != b.clamp(low, high),
                    );
                }
            }
        }
        assert!(clamped >= 2);
        let mut interior = [0_u8; 256];
        for (i, class) in interior.iter_mut().enumerate() {
            *class = u8::try_from(i.min(100) + i.saturating_sub(101)).expect("byte");
        }
        assert_eq!(class_clamp_8(&interior), None);
    }

    #[test]
    fn sampled_red_matches_each_pixel_across_word_and_band_edges() {
        let photometer = Photometer::new(
            PhotometricModel::Bt1886,
            BitDepth::new(8).unwrap(),
            Range::Narrow,
            Primaries::Bt709,
        );
        let distance = ITU_R_BT1702_3.red_flash.chromaticity_distance;
        let frames = random_red_frames_8(139);
        let flags: Vec<Vec<_>> = frames
            .iter()
            .map(|codes| {
                codes
                    .iter()
                    .map(|&c| photometer.luminance_and_own_red(c.rgb()).1)
                    .collect()
            })
            .collect();
        let planes: Vec<_> = frames
            .iter()
            .zip(&flags)
            .map(|(codes, red)| RedPlanes {
                saturated_red: red,
                code_values: codes,
            })
            .collect();
        let mut actual = vec![Some(Direction::Falling); 139];
        for (number, now) in planes.iter().enumerate().skip(4) {
            for count in 0..=4 {
                let earlier: Vec<_> = planes[..number].iter().rev().copied().take(count).collect();
                let found = detect(*now, &earlier, &photometer, distance, &mut actual);
                let mut expected = Detected::default();
                for (index, &direction) in actual.iter().enumerate() {
                    let each = transition(
                        index,
                        *now,
                        &earlier,
                        &photometer,
                        None,
                        distance,
                        &mut None,
                        &mut None,
                    );
                    assert_eq!(direction, each.map(|t| t.direction));
                    if let Some(t) = each {
                        expected.any = true;
                        expected.against_black |= t.against_black;
                    }
                }
                assert_eq!(found, expected);
            }
        }
    }

    #[test]
    fn fast_single_channel_8_matches_reference() {
        let pixels = 131;
        let frames = random_red_frames_8(pixels);
        let distance = ITU_R_BT1702_3.red_flash.chromaticity_distance;
        for (model, range) in [
            (PhotometricModel::Bt1886, Range::Narrow),
            (PhotometricModel::OfcomTable, Range::Narrow),
            (PhotometricModel::Srgb, Range::Full),
        ] {
            let photometer =
                Photometer::new(model, BitDepth::new(8).unwrap(), range, Primaries::Bt709);
            let classes = light_classes_8(photometer.table()).expect("8-bit monotonic table");
            let mut expected_legs = vec![ChannelLeg::default(); pixels];
            let mut actual_legs = vec![ChannelLeg::default(); pixels];
            let mut active = vec![0_u64; pixels.div_ceil(64)];
            for idx in 1..frames.len() {
                let number = u32::try_from(idx + 1).expect("frame fits");
                let prev = &frames[idx - 1];
                let curr = &frames[idx];
                let prev_red: Vec<bool> = prev
                    .iter()
                    .map(|c| photometer.luminance_and_own_red(c.rgb()).1)
                    .collect();
                let curr_red: Vec<bool> = curr
                    .iter()
                    .map(|c| photometer.luminance_and_own_red(c.rgb()).1)
                    .collect();
                let mut expected_tr = vec![None; pixels];
                let mut expected_any = false;
                for i in 0..pixels {
                    if prev[i] != curr[i]
                        && let Some(origin) = expected_legs[i].advance(
                            prev[i].rgb(),
                            curr[i].rgb(),
                            prev_red[i],
                            curr_red[i],
                            number,
                            photometer.table(),
                        )
                        && let (Some(s), Some(e)) = (
                            photometer.chromaticity(origin),
                            photometer.chromaticity(curr[i].rgb()),
                        )
                        && distance.separates(Some(s), Some(e))
                    {
                        expected_tr[i] = Some(if curr_red[i] {
                            Direction::Rising
                        } else {
                            Direction::Falling
                        });
                        expected_legs[i].marks |= ChannelLeg::EMITTED;
                        expected_any = true;
                    }
                }
                let before = RedPlanes {
                    saturated_red: &prev_red,
                    code_values: prev,
                };
                let now = RedPlanes {
                    saturated_red: &curr_red,
                    code_values: curr,
                };
                let no_red_either = !prev_red.contains(&true) && !curr_red.contains(&true);
                let mut actual_tr = vec![None; pixels];
                let actual_any = detect_single_channel(
                    number,
                    &mut actual_legs,
                    &mut active,
                    before,
                    now,
                    RedShares {
                        photometer: &photometer,
                        test: RedTest::Own,
                    },
                    Some(&classes),
                    no_red_either,
                    distance,
                    None,
                    &mut actual_tr,
                );
                assert_eq!(actual_any, expected_any);
                assert_eq!(actual_tr, expected_tr);
                for i in 0..pixels {
                    if expected_tr[i].is_some() {
                        assert_eq!(
                            actual_legs[i].origin_frame(),
                            expected_legs[i].origin_frame()
                        );
                        assert_eq!(
                            actual_legs[i].continuous_from(),
                            expected_legs[i].continuous_from()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn fast_share_extrema_8_own_matches_reference() {
        let pixels = 131;
        let frames = random_red_frames_8(pixels);
        let distance = ITU_R_BT1702_3.red_flash.chromaticity_distance;
        for (model, range) in [
            (PhotometricModel::Bt1886, Range::Narrow),
            (PhotometricModel::OfcomTable, Range::Narrow),
            (PhotometricModel::Srgb, Range::Full),
        ] {
            let photometer =
                Photometer::new(model, BitDepth::new(8).unwrap(), range, Primaries::Bt709);
            let table: &[u32; 256] = photometer.table().try_into().expect("256 entries");
            let shares = RedShares {
                photometer: &photometer,
                test: RedTest::Own,
            };
            let mut expected_states = vec![ShareExtrema::default(); pixels];
            let mut hot = vec![HotShare8::default(); pixels];
            let mut origins = vec![0_u32; pixels];
            let mut cold = vec![ColdShare8::default(); pixels];
            let mut min_ratio = vec![SHARE_RATIO_SENTINEL; pixels];
            for idx in 1..frames.len() {
                let number = u32::try_from(idx + 1).expect("frame fits");
                let prev = &frames[idx - 1];
                let curr = &frames[idx];
                let prev_red: Vec<bool> = prev
                    .iter()
                    .map(|c| photometer.luminance_and_own_red(c.rgb()).1)
                    .collect();
                let curr_red: Vec<bool> = curr
                    .iter()
                    .map(|c| photometer.luminance_and_own_red(c.rgb()).1)
                    .collect();
                let before = RedPlanes {
                    saturated_red: &prev_red,
                    code_values: prev,
                };
                let now = RedPlanes {
                    saturated_red: &curr_red,
                    code_values: curr,
                };
                let mut expected_tr = vec![None; pixels];
                let expected_any = detect_share_extrema(
                    number,
                    &mut expected_states,
                    before,
                    now,
                    shares,
                    distance,
                    &mut expected_tr,
                );
                let no_red_now = !curr_red.contains(&true);
                let mut actual_tr = vec![None; pixels];
                let actual_any = detect_share_extrema_8_own(
                    number,
                    &mut hot,
                    &mut origins,
                    &mut cold,
                    &mut min_ratio,
                    before,
                    now,
                    table,
                    no_red_now,
                    &photometer,
                    distance,
                    None,
                    &mut actual_tr,
                );
                assert_eq!(actual_any, expected_any);
                assert_eq!(actual_tr, expected_tr);
                for i in 0..pixels {
                    if expected_tr[i].is_some() {
                        assert_eq!(origins[i], expected_states[i].origin_frame());
                        assert_eq!(
                            cold[i].continuous_from,
                            expected_states[i].continuous_from()
                        );
                    }
                }
            }
        }
    }
    fn share_test_frames(pixels: usize) -> Vec<Vec<[u8; 3]>> {
        let mut frames = Vec::new();
        for j in 0_u8..100 {
            frames.push(
                (0..pixels)
                    .map(|i| {
                        let x = u8::try_from(i % 194).unwrap();
                        let r = if i % 2 == 0 { 16 } else { 17 + x };
                        let g = 17 + x;
                        match j {
                            0..=2 => [r, g, g],
                            3..=7 => [r, g, 45 + x],
                            8..=20 => [g + 18, g, g],
                            21..=24 => [g + 19, g, g],
                            25 => [235, 16, 16],
                            26 => [16, 16, 16],
                            _ => [17 + (j * 2).abs_diff(x), 150, g],
                        }
                    })
                    .collect::<Vec<[u8; 3]>>(),
            );
        }
        frames
    }

    fn check_share_histories(frames: &[Vec<[u8; 3]>]) {
        let pixels = frames[0].len();
        let distance = ITU_R_BT1702_3.red_flash.chromaticity_distance;
        let photos = [PhotometricModel::Bt1886, PhotometricModel::OfcomTable].map(|model| {
            Photometer::new(
                model,
                BitDepth::new(8).unwrap(),
                Range::Narrow,
                Primaries::Bt709,
            )
        });
        let mut states = [0, 1].map(|_| {
            (
                vec![HotShare8::default(); pixels],
                vec![0_u32; pixels],
                vec![ColdShare8::default(); pixels],
                vec![SHARE_RATIO_SENTINEL; pixels],
                vec![ShareExtrema::default(); pixels],
            )
        });
        for idx in 1..frames.len() {
            let number = u32::try_from(idx + 1).unwrap();
            let prev = &frames[idx - 1];
            let curr = &frames[idx];
            let flags = photos.each_ref().map(|photo| {
                curr.iter()
                    .map(|c| photo.luminance_and_own_red(c.rgb()).1)
                    .collect::<Vec<_>>()
            });
            let mut transitions = [0, 1].map(|_| vec![None; pixels]);
            let [mut first, mut second]: [ShareBand<'_>; 2] = [0, 1]
                .into_iter()
                .zip(states.iter_mut())
                .zip(transitions.iter_mut())
                .map(|((k, (hot, origins, cold, min_ratio, _)), tr)| ShareBand {
                    hot,
                    origins,
                    cold,
                    min_ratio,
                    table: photos[k].table().try_into().unwrap(),
                    flags: &flags[k],
                    no_red_now: !flags[k].contains(&true),
                    photometer: &photos[k],
                    distance,
                    transitions: tr,
                })
                .collect::<Vec<_>>()
                .try_into()
                .ok()
                .unwrap_or_else(|| unreachable!());
            let (a, b) = share_pair(number, prev, curr, None, &mut first, &mut second);
            for k in 0..2 {
                let (_, origins, cold, _, expected_states) = &mut states[k];
                let prior: Vec<_> = prev
                    .iter()
                    .map(|c| photos[k].luminance_and_own_red(c.rgb()).1)
                    .collect();
                let mut expected = vec![None; pixels];
                let any = detect_share_extrema(
                    number,
                    expected_states,
                    RedPlanes {
                        saturated_red: &prior,
                        code_values: prev,
                    },
                    RedPlanes {
                        saturated_red: &flags[k],
                        code_values: curr,
                    },
                    RedShares {
                        photometer: &photos[k],
                        test: RedTest::Own,
                    },
                    distance,
                    &mut expected,
                );
                assert_eq!(any, [a, b][k]);
                assert_eq!(expected, transitions[k]);
                for i in 0..pixels {
                    if expected[i].is_some() {
                        assert_eq!(origins[i], expected_states[i].origin_frame());
                        assert_eq!(
                            cold[i].continuous_from,
                            expected_states[i].continuous_from()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn paired_share_matches_both_scalar_histories() {
        let pixels = 1031;
        let mut frames = share_test_frames(pixels);
        let mut seed = 6_172_849_u32;
        for i in 0..500 {
            frames.push(
                (0..pixels)
                    .map(|_| {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        let [a, b, c, _] = seed.to_le_bytes();
                        match i % 41 {
                            0 | 9 | 18 => [235, 16, 16],
                            1 | 19 => [25, 225, 114],
                            8 | 10 => [235, 99, 16],
                            16 => [16; 3],
                            _ => [a, b, c],
                        }
                    })
                    .collect(),
            );
        }
        frames.extend(random_red_frames_8(pixels));
        check_share_histories(&frames);
    }

    #[test]
    fn saturated_pairs_keep_both_extremes_and_dates() {
        let pixels = 257;
        let mut frames = share_test_frames(pixels);
        for sequence in 0..32 {
            for step in 0..26 {
                let mut frame = Vec::with_capacity(pixels);
                for i in 0..pixels {
                    let key = 17 * i + 13 * sequence;
                    let noise = (key * 37 + step * 11) % 27;
                    let channel = u8::try_from(noise).unwrap();
                    let high = u8::try_from(190 + key % 44).unwrap();
                    frame.push(match step {
                        0 => [16; 3],
                        1 if (i + sequence) % 2 == 0 => [18, 200, 235],
                        2..=4 => [high, 16, 16],
                        6..=8 => [high, 38, 22],
                        12 => [high, 64, 78],
                        14..=16 => [high, 28, 22],
                        24 => [17, 210, 185],
                        25 => [235, 16, 16],
                        _ => [high, 16 + channel, 48 - channel],
                    });
                }
                frames.push(frame);
            }
        }
        frames.extend(random_red_frames_8(pixels));
        check_share_histories(&frames);
    }
}
