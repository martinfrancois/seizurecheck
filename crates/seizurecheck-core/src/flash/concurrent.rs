//! The WCAG area exception for two separated bursts, see
//! `docs/adr/0282-bound-wcag-area-for-sequential-bursts.md`.

use std::collections::VecDeque;

use super::clock::FrameNumber;
use super::counting::Bounds;
use crate::bands::{Bands, same};
use crate::conversion::CodeValues;
use crate::photometry::component_changed;
use crate::rule_set::{AreaLimit, FlashRule};

/// The bounding rectangle of every change in displayed RGB, including changes
/// that did not reach a flash threshold. A partial rectangle already over the
/// area limit suffices to rule out a small rectangle for this picture.
pub(crate) fn changed_bounds<C: CodeValues>(
    width: usize,
    first_row: usize,
    before: &[C],
    now: &[C],
    light: &[u32],
    too_large: impl Fn(Bounds) -> bool,
) -> Option<Bounds> {
    let mut changed: Option<Bounds> = None;
    for (y, (old, new)) in before
        .chunks_exact(width)
        .zip(now.chunks_exact(width))
        .enumerate()
    {
        if same(old, new) {
            continue;
        }
        let moved = |(a, b): (&C, &C)| {
            let (a, b) = (a.rgb(), b.rgb());
            (0..3).any(|channel| component_changed(light, a[channel], b[channel]))
        };
        let mut pairs = old.iter().zip(new);
        let Some(left) = pairs.clone().position(moved) else {
            continue;
        };
        let right = pairs
            .rposition(moved)
            .expect("the row has a change in light")
            + 1;
        let top = u32::try_from(first_row + y).expect("frame height fits u32");
        let row = Bounds {
            left: u32::try_from(left).expect("frame width fits u32"),
            right: u32::try_from(right).expect("frame width fits u32"),
            top,
            bottom: top + 1,
        };
        let bounds = changed.map_or(row, |prior| prior.union(row));
        if too_large(bounds) {
            return Some(bounds);
        }
        changed = Some(bounds);
    }
    changed
}

/// Each entry stores the last frame of a run of identical rectangles. Holds
/// add no entry. Storage covers the counting second and its sampled lookback.
#[derive(Debug)]
pub(crate) struct SmallBursts {
    limit: AreaLimit,
    region_pixels: u64,
    changes: VecDeque<(FrameNumber, Bounds)>,
    /// Earliest possible motion of each sampled transition still counted.
    sampled: VecDeque<(FrameNumber, FrameNumber)>,
    /// The newest RGB change that the retained rectangles cannot cover.
    uncovered_through: FrameNumber,
    last_gradual: FrameNumber,
    within_limit: bool,
}

impl SmallBursts {
    pub(crate) fn for_rule(rule: &FlashRule, pixels: u64) -> Option<[Self; 2]> {
        rule.bounds_concurrent_area()
            .then(|| std::array::from_fn(|_| Self::new(rule.area, pixels)))
    }

    fn new(limit: AreaLimit, region_pixels: u64) -> Self {
        Self {
            limit,
            region_pixels,
            changes: VecDeque::new(),
            sampled: VecDeque::new(),
            uncovered_through: 0,
            last_gradual: 0,
            within_limit: true,
        }
    }

    fn too_large(&self, bounds: Bounds) -> bool {
        let pixels = u64::from(bounds.right - bounds.left) * u64::from(bounds.bottom - bounds.top);
        self.limit.is_exceeded(pixels, self.region_pixels)
    }

    /// Keep the full lookback of any sampled transition in this second.
    /// A gradual change between extrema can start arbitrarily far back.
    pub(crate) fn include_sources(
        &mut self,
        number: FrameNumber,
        window_from: FrameNumber,
        sampled_from: Option<FrameNumber>,
        gradual: bool,
    ) -> FrameNumber {
        if gradual {
            self.last_gradual = number;
        }
        while self
            .sampled
            .front()
            .is_some_and(|(at, _)| *at < window_from)
        {
            self.sampled.pop_front();
        }
        if let Some(from) = sampled_from {
            self.sampled.push_back((number, from));
        }
        self.sampled
            .front()
            .map_or(window_from, |&(_, from)| from.min(window_from))
    }

    pub(crate) fn picture_changes<C: CodeValues>(
        &self,
        bands: &Bands,
        before: &[C],
        now: &[C],
        light: &[u32],
    ) -> Option<Bounds> {
        let jobs = bands.of(before).zip(bands.of(now)).enumerate().collect();
        bands
            .run(jobs, |(index, (old, new))| {
                changed_bounds(
                    bands.width(),
                    Bands::first_row(index),
                    old,
                    new,
                    light,
                    |b| self.too_large(b),
                )
            })
            .into_iter()
            .flatten()
            .reduce(Bounds::union)
    }

    pub(crate) fn observe(
        &mut self,
        number: FrameNumber,
        window_from: FrameNumber,
        changed: Option<Bounds>,
    ) {
        while self
            .changes
            .front()
            .is_some_and(|(end, _)| *end < window_from)
        {
            let (end, _) = self.changes.pop_front().expect("the front exists");
            self.uncovered_through = self.uncovered_through.max(end);
        }
        if let Some(bounds) = changed {
            if self.too_large(bounds) {
                self.uncovered_through = number;
                self.changes.clear();
            } else if let Some((end, _)) = self.changes.back_mut().filter(|(_, b)| *b == bounds) {
                *end = number;
            } else {
                self.changes.push_back((number, bounds));
            }
        }
        self.within_limit = self.uncovered_through < window_from && self.fit_two_rectangles();
    }

    /// A gradual luminance transition blocks only the seconds that count it.
    /// Sampled lookback extends the RGB coverage, not the count itself.
    pub(crate) fn covers(&self, window_from: FrameNumber) -> bool {
        self.within_limit && self.last_gradual < window_from
    }

    /// Take the longest prefix whose union fits. Any valid first group ends
    /// no later, so shrinking its second group to the remaining suffix still fits.
    fn fit_two_rectangles(&self) -> bool {
        let mut current: Option<Bounds> = None;
        let mut split = false;
        for &(_, bounds) in &self.changes {
            let union = current.map_or(bounds, |prior| prior.union(bounds));
            if self.too_large(union) {
                if split {
                    return false;
                }
                split = true;
                current = Some(bounds);
            } else {
                current = Some(union);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule_set::WCAG_2_3_1;

    #[test]
    fn every_certified_window_bounds_the_overlap_of_pixel_activity() {
        // All four-frame sequences of change masks on three pixels. A
        // two-pixel rectangle fits. The separated end pixels test the gap
        // inside a rectangle, including when only those two pixels move.
        let bands = Bands::new(3);
        for sequence in 0..8_u32.pow(4) {
            for start in 0..4 {
                let mut bursts = SmallBursts::new(WCAG_2_3_1.luminance_flash.area, 8);
                let mut before = [[0; 3]; 3];
                let mut masks = Vec::new();
                for frame in 0..4 {
                    let mask = (sequence >> (3 * frame)) & 7;
                    let mut now = before;
                    for (x, pixel) in now.iter_mut().enumerate() {
                        if mask & (1 << x) != 0 {
                            pixel[0] ^= 1;
                        }
                    }
                    // The final observation advances the count window,
                    // including when the picture itself stayed still.
                    let from = if frame == 3 { start + 1 } else { 1 };
                    let changed =
                        bursts.picture_changes::<[u16; 3]>(&bands, &before, &now, &[0, 1]);
                    bursts.observe(frame + 1, from, changed);
                    before = now;
                    if frame >= start {
                        masks.push(mask);
                    }
                }
                let small = |group: &[u32]| {
                    let pixels = group.iter().fold(0, |union, &mask| union | mask);
                    pixels & 5 != 5
                };
                let any_split = (0..=masks.len()).any(|i| small(&masks[..i]) && small(&masks[i..]));
                assert_eq!(bursts.within_limit, any_split, "{sequence} from {start}");
                if any_split {
                    for t in 0..masks.len() {
                        let spans = (0..3)
                            .filter(|x| {
                                masks[..=t].iter().any(|m| m & (1 << x) != 0)
                                    && masks[t..].iter().any(|m| m & (1 << x) != 0)
                            })
                            .count();
                        assert!(spans <= 2);
                    }
                }
            }
        }
    }
}
