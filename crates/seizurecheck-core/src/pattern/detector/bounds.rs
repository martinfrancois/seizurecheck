//! Bounds on pattern area that need no motion classes. An inconclusive frame requires
//! the detailed detector's history for the video.

use std::collections::VecDeque;

use super::{Dropped, PatternDetector, Projection, Staging, Timeline, plateau};
use crate::bands::Bands;
use crate::pattern::scan;

/// The number of earlier pictures kept for an exact presence check. An interval containing
/// more pictures goes through the detailed detector when its mapped area reaches a limit.
pub(crate) const RETAINED_PLANES: usize = 32;

#[derive(Clone, Debug, Default)]
struct RecentPlane {
    number: u32,
    values: Vec<u32>,
    has_presence: bool,
}

impl RecentPlane {
    /// Only presence counts when an earlier picture links two appearances.
    /// Once the map is known, its bits fit in the same allocation as luminance.
    fn store_presence(&mut self, map: &[super::MapPixel]) {
        self.values.clear();
        self.values.extend(map.chunks(32).map(|pixels| {
            pixels.iter().enumerate().fold(0, |word, (bit, pixel)| {
                word | (u32::from(pixel.pairs > 0) << bit)
            })
        }));
        self.has_presence = true;
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct RecentPlanes(VecDeque<RecentPlane>);

impl RecentPlanes {
    fn push(&mut self, number: u32, plane: &[u32]) {
        let mut stored = if self.0.len() == RETAINED_PLANES {
            self.0.pop_front().expect("a full history")
        } else {
            RecentPlane::default()
        };
        stored.number = number;
        stored.has_presence = false;
        stored.values.clear();
        stored.values.extend_from_slice(plane);
        self.0.push_back(stored);
    }
}

impl PatternDetector {
    /// Returns the dropped area and the young pixel count needed for short-pattern warnings.
    /// A zero count also stands for an area below every rule's limit. Mature patterns, held
    /// observations and bounded stripe turns need the detailed pass when a bound is inconclusive.
    #[expect(
        clippy::too_many_arguments,
        reason = "the source frame, timing, spatial limits and shared scan buffers"
    )]
    pub(crate) fn check_bound(
        &mut self,
        number: u32,
        timeline: &Timeline,
        end: Option<i128>,
        luminance: &[u32],
        range: (u32, u32),
        repeated: bool,
        bands: &Bands,
        staging: &mut Staging,
        exceeds: impl Fn(u64) -> bool,
    ) -> Option<(Dropped, u64)> {
        self.recent.push(number, luminance);
        if repeated && range.0 != range.1 {
            self.repeat(number, luminance);
            if self.hold.at(number).is_some() {
                return None;
            }
        }
        let critical = self.key.critical_difference;
        if !critical.has_possible_edge(range.0, range.1) {
            return Some((Dropped::default(), 0));
        }
        if plateau::possible_cross(luminance, self.width, critical, bands) {
            return None;
        }
        let projection = Projection::find(luminance, self.width, &self.band);
        let plane = projection.map_or(luminance, |p| {
            p.apply(luminance, bands, &mut staging.dot_rows)
        });
        let covered = scan::covered_pixels(
            plane,
            self.width,
            critical,
            &self.band,
            self.key.least_pairs,
            bands,
        );
        if !exceeds(covered as u64) {
            return Some((Dropped::default(), 0));
        }

        let (_, dropped) = self.scan_map(
            luminance,
            self.bounds_exact && number > 1,
            bands,
            &mut staging.chains,
            &mut staging.samples,
            &mut staging.dot_rows,
        );
        // While every picture of the stretch is scanned, the presence markers give the
        // exact onset of each pixel without replaying the retained planes. A picture the
        // bound settles before scanning breaks that, and the replay below takes over.
        let span = self.key.time_on_screen;
        if self.bounds_exact && number == self.bounds_seen + 1 {
            let gap_from = timeline.oldest_within(number, span);
            self.update_presence(number, gap_from, false, bands, &mut staging.returned);
            self.bounds_seen = number;
        } else {
            self.bounds_exact = false;
        }
        let mapped = self.map.iter().filter(|p| p.pairs > 0).count() as u64;
        if !exceeds(mapped) {
            return Some((dropped, 0));
        }
        let end = end?;
        let mature = if self.bounds_exact {
            let cutoff = timeline.newest_before(end, span);
            self.map
                .iter()
                .zip(&self.first)
                .filter(|(pixel, first)| pixel.pairs > 0 && **first <= cutoff)
                .count() as u64
        } else {
            self.mature_pixels(number, timeline, end, bands, staging)?
        };
        // Pixels too young for a pattern are counted across the frame, before motion
        // classes or pair thresholds enter the detailed calculation.
        (!exceeds(mature)).then_some((dropped, mapped - mature))
    }

    /// Follow each current pixel backwards over the same gaps as `update_presence`.
    /// Once an appearance reaches the maturity cutoff, earlier appearances cannot change
    /// its age class. The oldest possible link goes back one further gap from the cutoff.
    fn mature_pixels(
        &mut self,
        number: u32,
        timeline: &Timeline,
        end: i128,
        bands: &Bands,
        staging: &mut Staging,
    ) -> Option<u64> {
        let span = self.key.time_on_screen;
        let cutoff = timeline.newest_before(end, span);
        if cutoff == 0 {
            return Some(0);
        }
        if cutoff >= number {
            return Some(self.map.iter().filter(|p| p.pairs > 0).count() as u64);
        }
        let first = timeline
            .oldest_within(cutoff + 1, span)
            .saturating_sub(1)
            .max(1);
        if self.recent.0.front()?.number > first {
            return None;
        }
        let oldest: Vec<u32> = (first..=number)
            .map(|n| timeline.oldest_within(n, span).saturating_sub(1))
            .collect();
        let mut seen: Vec<u32> = self
            .map
            .iter()
            .map(|p| if p.pairs > 0 { number } else { 0 })
            .collect();
        let mut recent = core::mem::take(&mut self.recent);
        recent
            .0
            .back_mut()
            .expect("the current picture")
            .store_presence(&self.map);
        let mut mature = 0;
        let mut complete = true;
        for (past, frame) in (first..number).rev().zip(recent.0.iter_mut().rev().skip(1)) {
            if past != frame.number {
                complete = false;
                break;
            }
            if !frame.has_presence {
                self.scan_map(
                    &frame.values,
                    false,
                    bands,
                    &mut staging.chains,
                    &mut staging.samples,
                    &mut staging.dot_rows,
                );
                frame.store_presence(&self.map);
            }
            mature += mark_mature(&mut seen, &frame.values, past, first, cutoff, &oldest);
        }
        self.recent = recent;
        complete.then_some(mature)
    }
}

/// Visit one earlier appearance of each pixel. A zero marker means the current
/// pixel has been classified already or was absent from the candidate map.
fn mark_mature(
    seen: &mut [u32],
    presence: &[u32],
    past: u32,
    first: u32,
    cutoff: u32,
    oldest: &[u32],
) -> u64 {
    let mut mature = 0;
    // An absent pixel cannot extend a link. Its next appearance checks the same gap
    // against the most recent frame where it was present.
    for (block, &bits) in seen.chunks_mut(32).zip(presence) {
        let mut bits = bits;
        while bits != 0 {
            let index = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let seen = &mut block[index];
            if *seen == 0 {
                continue;
            }
            if past < oldest[(*seen - first) as usize] {
                *seen = 0;
            } else if past <= cutoff {
                mature += 1;
                *seen = 0;
            } else {
                *seen = past;
            }
        }
    }
    mature
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::TimeBase;
    use crate::rule_set::Interval;

    #[test]
    fn packed_presence_keeps_word_boundaries_and_clears_on_reuse() {
        let mut recent = RecentPlanes::default();
        let plane = vec![7; 67];
        let mut map = vec![super::super::MapPixel::default(); plane.len()];
        for i in [0, 30, 31, 32, 63, 66] {
            map[i] = super::super::MapPixel::with_pairs(3);
        }
        recent.push(1, &plane);
        let first = recent.0.back_mut().unwrap();
        first.store_presence(&map);
        assert_eq!(first.values, [0xc000_0001, 0x8000_0001, 4]);
        let mut seen = vec![3; 67];
        assert_eq!(mark_mature(&mut seen, &first.values, 2, 1, 2, &[0; 3]), 6);
        for (i, marker) in seen.iter().enumerate() {
            assert_eq!(*marker == 0, map[i].pairs > 0);
        }
        for n in 2..=u32::try_from(RETAINED_PLANES).unwrap() + 1 {
            recent.push(n, &plane);
        }
        let newest = recent.0.back().unwrap();
        assert!(!newest.has_presence);
        assert_eq!(newest.values, plane);
    }

    #[test]
    fn reverse_presence_matches_forward_history_across_variable_frame_gaps() {
        let mut timeline = Timeline::new(TimeBase::new(1, 30).unwrap());
        let times = [0, 1, 4, 10, 16, 17, 28, 31, 37, 49, 50, 53, 64, 66];
        for time in times {
            timeline.push(time);
        }
        let span = Interval::fraction(1, 2);
        let number = timeline.frames();
        let cutoff = timeline.newest_before(68, span);
        let first = timeline
            .oldest_within(cutoff + 1, span)
            .saturating_sub(1)
            .max(1);
        let oldest: Vec<_> = (first..=number)
            .map(|n| timeline.oldest_within(n, span).saturating_sub(1))
            .collect();
        for mask in 0..(1u32 << (number - 1)) {
            let presence = |n: u32| n == number || (mask & (1 << (n - 1))) != 0;
            let (mut onset, mut last) = (0, 0u32);
            for n in 1..=number {
                if presence(n) {
                    if last == 0 || last + 1 < timeline.oldest_within(n, span) {
                        onset = n;
                    }
                    last = n;
                }
            }
            let mut seen = [number];
            let mut mature = 0;
            for past in (first..number).rev() {
                let pixel = u32::from(presence(past));
                mature += mark_mature(&mut seen, &[pixel], past, first, cutoff, &oldest);
            }
            assert_eq!(mature, u64::from(onset <= cutoff), "presence {mask:b}");
        }
    }
}
