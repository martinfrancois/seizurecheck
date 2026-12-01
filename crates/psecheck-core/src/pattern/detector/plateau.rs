//! The bounded flat-stripe reading of ADR 0281.
#![deny(clippy::float_arithmetic)]

mod lattice;

use super::super::scan::LEAST_PAIRS;
use crate::rule_set::CriticalDifference;
use core::cmp::Ordering;
use lattice::{Fit, Pitch};

#[derive(Debug)]
struct Run {
    levels: [u32; 2],
    first_rises: bool,
    positions: Vec<u32>,
    pitch: Pitch,
    sampled_pitch: Pitch,
    direction: Ordering,
    last_move: u32,
    turn: u32,
    incoming: Vec<bool>,
    outgoing: Vec<bool>,
}

impl Run {
    fn pitch_at(&self, from: u32) -> Pitch {
        if self.last_move >= from {
            self.pitch
        } else {
            self.sampled_pitch
        }
    }

    fn corresponds(&self, previous: &Self, from: u32) -> bool {
        if self.levels != previous.levels
            || self.first_rises != previous.first_rises
            || self.positions.len() != previous.positions.len()
            || self.pitch.intersection(previous.pitch_at(from)).is_none()
        {
            return false;
        }
        self.positions
            .iter()
            .zip(&previous.positions)
            .enumerate()
            .all(|(i, (&now, &old))| {
                if now.abs_diff(old) > 1 {
                    return false;
                }
                // The nearest possible alternative of the same polarity lies two edges away.
                [i.checked_sub(2), i.checked_add(2)]
                    .into_iter()
                    .flatten()
                    .all(|j| {
                        self.positions.get(j).is_none_or(|p| p.abs_diff(old) > 1)
                            && previous
                                .positions
                                .get(j)
                                .is_none_or(|p| p.abs_diff(now) > 1)
                    })
            })
    }

    fn observe(&mut self, previous: &Self, frame: u32, from: u32) {
        let mut direction = Ordering::Equal;
        for (new, old) in self.positions.iter().zip(&previous.positions) {
            let step = new.cmp(old);
            if step != Ordering::Equal {
                if direction == step.reverse() {
                    return;
                }
                direction = step;
            }
        }
        self.pitch = self
            .sampled_pitch
            .intersection(previous.pitch_at(from))
            .expect("corresponding pitch");
        if previous.last_move >= from {
            self.last_move = previous.last_move;
            self.turn = previous.turn;
            self.direction = previous.direction;
            if direction != Ordering::Equal && direction == previous.direction.reverse() {
                self.turn = frame;
                self.incoming.clone_from(&previous.outgoing);
            } else {
                self.incoming.clone_from(&previous.incoming);
                self.outgoing.clone_from(&previous.outgoing);
            }
        }
        if direction != Ordering::Equal {
            self.direction = direction;
            self.last_move = frame;
            for (moved, (now, old)) in self
                .outgoing
                .iter_mut()
                .zip(self.positions.iter().zip(&previous.positions))
            {
                *moved |= now != old;
            }
        }
    }

    fn moved(&self, index: usize) -> bool {
        self.incoming[index] || self.outgoing[index]
    }
}

#[derive(Default)]
struct LineScan {
    edges: Vec<u32>,
    fit: Fit,
    runs: Vec<Run>,
}

impl LineScan {
    fn finish_levels(&mut self, levels: [u32; 2], first_rises: bool) {
        let mut start = 0;
        while self.edges.len() - start > 2 * LEAST_PAIRS {
            let (length, pitch) = self.fit.prefix(&self.edges[start..]);
            if length <= 2 * LEAST_PAIRS {
                start += 1;
                continue;
            }
            self.runs.push(Run {
                levels,
                first_rises: first_rises == start.is_multiple_of(2),
                positions: self.edges[start..start + length].to_vec(),
                pitch,
                sampled_pitch: pitch,
                direction: Ordering::Equal,
                last_move: 0,
                turn: 0,
                incoming: vec![false; length],
                outgoing: vec![false; length],
            });
            start += length - 1;
        }
        self.edges.clear();
    }

    fn read(
        &mut self,
        plane: &[u32],
        base: usize,
        stride: usize,
        length: usize,
        critical: CriticalDifference,
    ) {
        let mut last = plane[base];
        let mut levels = [last; 2];
        let mut first_rises = false;
        let mut admitted = false;
        for position in 1..length {
            let value = plane[base + position * stride];
            if value == last {
                continue;
            }
            let pair = [last.min(value), last.max(value)];
            if pair != levels {
                self.finish_levels(levels, first_rises);
                levels = pair;
                first_rises = value > last;
                admitted = critical.is_reached(pair[0], pair[1]);
            }
            if admitted {
                self.edges
                    .push(u32::try_from(position).expect("a frame dimension fits in u32"));
            }
            last = value;
        }
        self.finish_levels(levels, first_rises);
    }

    fn match_history(&mut self, previous: &[Run], frame: u32, from: u32) {
        for run in &mut self.runs {
            let start = run.positions[0];
            let lo = previous.partition_point(|p| p.positions[0] < start.saturating_sub(1));
            let mut candidates = previous[lo..]
                .iter()
                .take_while(|p| p.positions[0] <= start.saturating_add(1))
                .filter(|p| run.corresponds(p, from));
            if let Some(old) = candidates.next()
                && candidates.next().is_none()
            {
                // A retained run has at least four sample intervals. Successive runs can
                // share their end boundary, so two starts cannot both match one old start.
                run.observe(old, frame, from);
            }
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct PlateauMotion {
    lines: [Vec<Vec<Run>>; 2],
    /// Per-pixel row and column ownership, bounded by observed stripe edges.
    pub(super) claim: Vec<u8>,
}

pub(in crate::pattern) const BOTH_AXES: u8 = 3;

impl PlateauMotion {
    pub(super) fn observe(
        &mut self,
        plane: &[u32],
        width: usize,
        critical: CriticalDifference,
        frame: u32,
        from: u32,
    ) {
        let height = plane.len() / width;
        self.claim.clear();
        self.claim.resize(plane.len(), 0);
        let mut scan = LineScan::default();
        for (axis, (lines, length, stride)) in [(height, width, 1), (width, height, width)]
            .into_iter()
            .enumerate()
        {
            self.lines[axis].resize_with(lines, Vec::new);
            for (line, previous) in self.lines[axis].iter_mut().enumerate() {
                let base = if axis == 0 { line * width } else { line };
                scan.read(plane, base, stride, length, critical);
                scan.match_history(previous, frame, from);
                claim_between_moved_edges(&mut self.claim, &scan.runs, base, stride, axis, from);
                core::mem::swap(previous, &mut scan.runs);
                scan.runs.clear();
            }
        }
    }
}

/// Claims for `axis` the pixels of one line that lie between two neighbouring edges that both
/// moved, in each run that turned at frame `from` or later. The line starts at pixel `base` of
/// the plane and steps by `stride` pixels.
fn claim_between_moved_edges(
    claim: &mut [u8],
    runs: &[Run],
    base: usize,
    stride: usize,
    axis: usize,
    from: u32,
) {
    for run in runs {
        if run.turn < from {
            continue;
        }
        for (j, w) in run.positions.windows(2).enumerate() {
            if run.moved(j) && run.moved(j + 1) {
                for at in w[0]..w[1] {
                    claim[base + at as usize * stride] |= 1 << axis;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/fixtures/held_stripes.rs"]
mod held_stripes;

#[cfg(test)]
mod tests {
    use super::{BOTH_AXES, PlateauMotion};
    use crate::rule_set::CriticalDifference;

    const CRITICAL: CriticalDifference = CriticalDifference {
        least_change_cd_m2: 20,
        darker_state_below_cd_m2: None,
        bright_state_contrast: None,
    };

    // A held central square shares rows and columns with the moving outer stripes.
    fn picture(shift: usize) -> Vec<u32> {
        (0..96 * 96)
            .map(|i| {
                let (x, y) = (i % 96, i / 96);
                let center = (24..72).contains(&x) && (24..72).contains(&y);
                let phase = if center { 0 } else { shift };
                if ((x + y + phase) / 5) % 2 == 0 {
                    0
                } else {
                    200 << 16
                }
            })
            .collect()
    }

    #[test]
    fn the_supplement_owns_no_pixels_in_the_held_source_regions() {
        use super::held_stripes::HeldPart;
        use crate::colour::{Primaries, Range};
        use crate::frame::BitDepth;
        use crate::photometry::{Photometer, PhotometricModel};

        let meter = Photometer::new(
            PhotometricModel::Srgb,
            BitDepth::new(8).unwrap(),
            Range::Full,
            Primaries::Bt709,
        );
        let levels: Vec<_> = (0..256).map(|v| meter.luminance([v; 3])).collect();
        for part in [
            HeldPart::Center,
            HeldPart::LowerHalf,
            HeldPart::UnequalLowerHalf,
        ] {
            // The gray surround is constant. One visible sample beyond each side
            // presents the same observed boundaries as the full 1920 by 1080 drawing.
            let coords = (95..817).flat_map(|y| (95..1105).map(move |x| (x, y)));
            let mut motion = PlateauMotion::default();
            let mut any = false;
            for f in 0..180_u32 {
                let plane: Vec<_> = coords
                    .clone()
                    .map(|(x, y)| levels[usize::from(part.grey(f, x, y))])
                    .collect();
                motion.observe(
                    &plane,
                    1010,
                    CRITICAL,
                    f + 1,
                    (f + 1).saturating_sub(29).max(1),
                );
                for ((x, y), &mask) in coords.clone().zip(&motion.claim) {
                    if mask == BOTH_AXES {
                        assert!(
                            (96..1104).contains(&x) && (96..816).contains(&y) && !part.held(x, y),
                            "{part:?}, frame {f}, ({x},{y})"
                        );
                        any = true;
                    }
                }
            }
            assert!(any, "{part:?} never read any moving stripe");
        }
    }

    #[test]
    fn a_displacement_after_a_long_display_starts_a_fresh_leg() {
        use crate::frame::TimeBase;
        use crate::pattern::{motion::TURN_MEMORY, timeline::Timeline};

        for duplicate in [false, true] {
            let mut timeline = Timeline::new(TimeBase::new(1, 1000).expect("milliseconds"));
            let mut motion = PlateauMotion::default();
            for (pts, shift) in [(0, 0), (1100, 0), (1200, 1), (1300, 0)] {
                if pts == 1100 && !duplicate {
                    continue;
                }
                timeline.push(pts);
                let frame = timeline.frames();
                motion.observe(
                    &picture(shift),
                    96,
                    CRITICAL,
                    frame,
                    timeline.oldest_within(frame, TURN_MEMORY),
                );
                assert_eq!(motion.claim.contains(&BOTH_AXES), pts == 1300);
            }
        }
    }

    #[test]
    fn a_held_or_drifting_suffix_cannot_refresh_a_reversal() {
        use crate::frame::TimeBase;
        use crate::pattern::{motion::TURN_MEMORY, timeline::Timeline};

        // A shift at 100 ms reverses at 300 ms. Afterward, either hold the last
        // picture or continue in that direction. Also start a fresh history on
        // the returning picture, where the earlier displacement is unavailable.
        for drift in [false, true] {
            for duplicate in [false, true] {
                for start in [0, 300] {
                    let mut timeline = Timeline::new(TimeBase::new(1, 1000).expect("milliseconds"));
                    let mut motion = PlateauMotion::default();
                    let events = [
                        (0, 2),
                        (100, 1),
                        (300, 2),
                        (700, 2 + usize::from(drift)),
                        (1299, 2 + usize::from(drift)),
                        (1300, 2 + 2 * usize::from(drift)),
                    ];
                    for (pts, shift) in events.into_iter().filter(|&(pts, _)| pts >= start) {
                        for t in [
                            Some(pts),
                            duplicate.then_some(pts + 1).filter(|_| pts < 1299),
                        ]
                        .into_iter()
                        .flatten()
                        {
                            timeline.push(t);
                            let frame = timeline.frames();
                            let from = timeline.oldest_within(frame, TURN_MEMORY);
                            motion.observe(&picture(shift), 96, CRITICAL, frame, from);
                            assert_eq!(
                                motion.claim.contains(&BOTH_AXES),
                                start == 0 && (300..1300).contains(&t),
                                "timestamp {t} with history from {start}, drift {drift}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn only_moving_bounded_stripes_own_the_turn_until_its_observation_expires() {
        let mut motion = PlateauMotion::default();
        for (frame, shift, from) in [(1, 0, 1), (2, 1, 1), (3, 0, 1), (4, 0, 3), (5, 0, 4)] {
            motion.observe(&picture(shift), 96, CRITICAL, frame, from);
            let mut owns = false;
            for (i, sample) in motion.claim.iter().enumerate() {
                if *sample == BOTH_AXES {
                    assert!(!(24..72).contains(&(i % 96)) || !(24..72).contains(&(i / 96)));
                    owns = true;
                }
            }
            assert_eq!(owns, frame == 3 || frame == 4);
        }
    }
}
