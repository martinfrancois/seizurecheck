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
pub(super) struct RecentPlanes(VecDeque<(u32, Vec<u32>)>);

impl RecentPlanes {
    fn push(&mut self, number: u32, plane: &[u32]) {
        let mut stored = if self.0.len() == RETAINED_PLANES {
            self.0.pop_front().expect("a full history").1
        } else {
            Vec::new()
        };
        stored.clear();
        stored.extend_from_slice(plane);
        self.0.push_back((number, stored));
    }
}

impl PatternDetector {
    /// Returns the dropped pixels when each possible kept area is below every applicable
    /// limit and no held pattern or stripe turn can affect the result.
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
    ) -> Option<Dropped> {
        self.recent.push(number, luminance);
        if repeated && range.0 != range.1 {
            self.repeat(number, luminance);
            if self.hold.at(number).is_some() {
                return None;
            }
        }
        let critical = self.key.critical_difference;
        if !critical.has_possible_edge(range.0, range.1) {
            return Some(Dropped::default());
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
            return Some(Dropped::default());
        }

        let (_, dropped) = self.scan_map(
            luminance,
            false,
            bands,
            &mut staging.chains,
            &mut staging.samples,
            &mut staging.dot_rows,
        );
        let mapped = self.map.iter().filter(|p| p.pairs > 0).count() as u64;
        if !exceeds(mapped) {
            return Some(dropped);
        }
        let mature = self.mature_pixels(number, timeline, end?, bands, staging)?;
        (!exceeds(mature) && !exceeds(mapped - mature)).then_some(dropped)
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
        if self.recent.0.front()?.0 > first {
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
        let recent = core::mem::take(&mut self.recent);
        let mut mature = 0;
        let mut complete = true;
        for (past, (stored, plane)) in (first..number).rev().zip(recent.0.iter().rev().skip(1)) {
            if past != *stored {
                complete = false;
                break;
            }
            self.scan_map(
                plane,
                false,
                bands,
                &mut staging.chains,
                &mut staging.samples,
                &mut staging.dot_rows,
            );
            mature += mark_mature(&mut seen, &self.map, past, first, cutoff, &oldest);
        }
        self.recent = recent;
        complete.then_some(mature)
    }
}

/// Visit one earlier appearance of each pixel. A zero marker means the current
/// pixel has been classified already or was absent from the candidate map.
fn mark_mature(
    seen: &mut [u32],
    map: &[super::MapPixel],
    past: u32,
    first: u32,
    cutoff: u32,
    oldest: &[u32],
) -> u64 {
    let mut mature = 0;
    for (seen, pixel) in seen.iter_mut().zip(map) {
        if *seen == 0 {
            continue;
        }
        if past < oldest[(*seen - first) as usize] {
            *seen = 0;
        } else if pixel.pairs > 0 {
            if past <= cutoff {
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
                let pixel = super::super::MapPixel::with_pairs(u8::from(presence(past)));
                mature += mark_mature(&mut seen, &[pixel], past, first, cutoff, &oldest);
            }
            assert_eq!(mature, u64::from(onset <= cutoff), "presence {mask:b}");
        }
    }
}
