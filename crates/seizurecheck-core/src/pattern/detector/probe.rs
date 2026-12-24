//! A conservative motion bound for long stretches without clean restarts.
//!
//! Once the complete turn memory and two motion windows fit in the retained
//! pictures, only pulse tracks, pending moves and remembered directions can
//! still depend on older frames. The motion window treats those as unknown
//! until the normal tracking rules reset them. A tile gets credit only when
//! every possible motion history and stillness reading leave it stationary.
//! The ordinary replay handles all unresolved frames and every reported onset.

use super::{
    Bands, DetectorKey, MapPixel, MotionWindow, PatternDetector, Planes, Projection, Staging,
    TileRole, Tiles, Timeline,
};
#[cfg(test)]
use crate::pattern::motion::Class;
use crate::pattern::motion::{TURN_MEMORY, WINDOW};
use crate::pattern::scan_q::BoundPlane;
use std::collections::VecDeque;
use std::sync::Arc;

#[derive(Debug, Clone, Default)]
pub(super) struct Probe {
    pub(super) history: VecDeque<(u32, BoundPlane)>,
    state: Option<Box<State>>,
    key: Option<DetectorKey>,
    pub(super) mature: u64,
    pub(super) on_screen: u64,
    /// What the proof read of each tile on each frame it tried, for the tests.
    #[cfg(test)]
    tried: Vec<TriedFrame>,
}

/// One frame on which the proof ran, for the tests.
#[cfg(test)]
#[derive(Clone, Debug)]
pub(crate) struct TriedFrame {
    pub(crate) number: u32,
    /// Per tile, how many of its pixels have been a pattern long enough to count, and whether
    /// the proof found it stationary whatever the frames before its history held.
    pub(crate) tiles: Vec<(u64, bool)>,
}

#[derive(Clone, Debug)]
struct State {
    start: u32,
    through: u32,
    previous: Arc<Vec<MapPixel>>,
    last: Vec<u32>,
    motion: MotionWindow,
}

impl Probe {
    /// Drops the retained pictures and what they proved.
    fn forget(&mut self) {
        #[cfg(test)]
        let tried = core::mem::take(&mut self.tried);
        *self = Self::default();
        #[cfg(test)]
        {
            self.tried = tried;
        }
    }

    pub(super) fn ready(&self, n: u32) -> bool {
        self.history.len() == 32 && self.history.back().is_some_and(|(k, _)| *k == n)
    }
    pub(super) fn certified(&self, n: u32) -> u64 {
        if self.ready(n) { self.mature } else { 0 }
    }
}

impl PatternDetector {
    /// The frames on which the proof ran, in order.
    #[cfg(test)]
    pub(crate) fn tried_frames(&self) -> &[TriedFrame] {
        &self.probe.tried
    }

    /// Which tiles the detailed pass reads as stationary on the frame it scanned last.
    #[cfg(test)]
    pub(crate) fn stationary_tiles(&self) -> Vec<bool> {
        self.classes
            .iter()
            .map(|class| *class == Class::Stationary)
            .collect()
    }

    pub(crate) fn begin_probe(
        &mut self,
        n: u32,
        plane: &BoundPlane,
        eligible: bool,
        recycled: &mut Vec<BoundPlane>,
    ) {
        let probe = &mut self.probe;
        if !eligible || self.key.least_pairs != 6 || plane.len() > 2_100_000 {
            probe.forget();
            return;
        }
        if probe.key != Some(self.key) || probe.history.back().is_some_and(|(k, _)| *k + 1 != n) {
            probe.forget();
            probe.key = Some(self.key);
        }
        if probe
            .state
            .as_ref()
            .is_some_and(|s| n.saturating_sub(s.through) > 32)
        {
            probe.state = None;
        }
        if probe.history.len() == 32
            && let Some((_, old)) = probe.history.pop_front()
        {
            recycled.push(old);
        }
        probe.history.push_back((n, plane.clone()));
        probe.mature = 0;
        probe.on_screen = 0;
    }

    pub(crate) fn certified_mature(&self, n: u32) -> u64 {
        if self.probe.certified(n) > 0 {
            self.probe.on_screen
        } else {
            0
        }
    }

    pub(super) fn test_motion(
        &mut self,
        n: u32,
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
        mask: &[u32],
    ) -> Option<u64> {
        let first = self.probe.history.front()?.0;
        let oldest = timeline.oldest_within(n, WINDOW);
        let turn_from = timeline.oldest_within(n, TURN_MEMORY);
        if first >= turn_from
            || first >= timeline.oldest_within(oldest, WINDOW)
            || first >= timeline.oldest_within(oldest, self.key.time_on_screen)
        {
            return None;
        }
        // A repeat on the next frame could make this frame the start of a
        // held panel, changing the short exposure even before it matures.
        let mut hold = super::held::Hold::default();
        let last_lum = self.probe.history.back()?.1.materialize_u32(bands);
        hold.repeat(
            n + 1,
            &last_lum,
            self.width,
            self.key,
            &self.band,
            &self.pairs,
        );
        if hold.at(n).is_some() {
            return None;
        }
        let state = self.advance_probe(first, n, timeline, bands, staging)?;
        let width = self.width;
        let steady: Vec<_> = (0..self.tiles.count())
            .map(|tile| state.motion.stationary_upper(tile))
            .collect();
        self.probe.state = Some(state);
        let mut unknown = 0u64;
        let mut counts = vec![0u64; self.tiles.count()];
        for (i, &word) in mask.iter().enumerate() {
            let mut bits = word;
            while bits != 0 {
                let at = i * 32 + bits.trailing_zeros() as usize;
                let tile = self.tiles.of(at % width, at / width);
                unknown += u64::from(!steady[tile]);
                counts[tile] += 1;
                bits &= bits - 1;
            }
        }
        self.probe.on_screen = on_screen(self.tiles, &self.roles, &counts);
        #[cfg(test)]
        self.probe.tried.push(TriedFrame {
            number: n,
            tiles: counts.into_iter().zip(steady).collect(),
        });
        Some(unknown)
    }

    fn advance_probe(
        &mut self,
        first: u32,
        n: u32,
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
    ) -> Option<Box<State>> {
        let pixels = self.map.len();
        let width = self.width;
        let mut state = self
            .probe
            .state
            .take()
            .filter(|s| s.through + 1 >= first)
            .unwrap_or_else(|| {
                Box::new(State {
                    start: first,
                    through: first - 1,
                    previous: Arc::new(vec![MapPixel::default(); pixels]),
                    last: vec![0; pixels],
                    motion: MotionWindow::uncertain(self.tiles, width, pixels, first),
                })
            });
        let critical = self.key.critical_difference;
        let next = state.through + 1;
        let mut scratch = core::mem::take(&mut self.before);
        Arc::make_mut(&mut scratch).resize(pixels, MapPixel::default());
        for k in next..=n {
            let (_, lum_bp) = self.probe.history.get((k - first) as usize)?;
            let lum = lum_bp.materialize_u32(bands);
            if Projection::find(&lum, width, &self.band).is_some() {
                return None;
            }
            if k != n {
                core::mem::swap(&mut self.map, &mut scratch);
                let roles = core::mem::take(&mut self.roles);
                self.scan_map(
                    &lum,
                    false,
                    bands,
                    &mut staging.chains,
                    &mut staging.samples,
                    &mut staging.dot_rows,
                );
                core::mem::swap(&mut self.map, &mut scratch);
                self.roles = roles;
            }
            let map = if k == n { &self.map } else { &scratch };
            if state.start == k {
                state.previous = Arc::clone(map);
                for (last, px) in state.last.iter_mut().zip(map.iter()) {
                    // Assume an absent pixel was last present immediately
                    // before the first retained map. This can only add returns.
                    *last = if px.pairs == 0 { k - 1 } else { 0 };
                }
                state.through = k;
                continue;
            }
            let gap_from = timeline.oldest_within(k, self.key.time_on_screen);
            let jobs = bands
                .of_mut(&mut state.last)
                .zip(bands.of(&state.previous))
                .zip(bands.of(map))
                .collect();
            bands.run(jobs, |((last, prev), now)| {
                for ((last, prev), px) in last.iter_mut().zip(prev).zip(now) {
                    if prev.pairs != 0 && px.pairs == 0 {
                        *last = k - 1;
                    }
                }
            });
            let planes = Planes {
                before: Some(&state.previous),
                now: map,
                last_and_gap: Some((&state.last, gap_from)),
                luminance: &lum,
                width,
                critical,
            };
            state.motion.push_sharing_tracks_with_repeat(
                k,
                planes,
                false,
                timeline.oldest_within(k, WINDOW),
                timeline.oldest_within(k, TURN_MEMORY),
                bands,
                &mut staging.tracks,
                k == n,
                None,
            );
            if k == n {
                state.previous = Arc::clone(map);
            } else {
                core::mem::swap(&mut scratch, &mut state.previous);
            }
            state.through = k;
        }
        self.before = scratch;
        Some(state)
    }
}

fn on_screen(tiles: Tiles, roles: &[TileRole], counts: &[u64]) -> u64 {
    // As in area::components, an edge joins its supporting tile only if
    // that tile has a mature pixel. A short warning ends on the actual
    // on-screen count, which can exclude these orphaned edge pixels.
    let mut counted = 0;
    for (tile, &count) in counts.iter().enumerate() {
        if count == 0 {
            continue;
        }
        let belongs = match roles[tile] {
            TileRole::Pattern => true,
            TileRole::Dropped => false,
            TileRole::Edge(direction) => tiles.neighbours(tile).any(|(i, near)| {
                i == usize::from(direction) && roles[near] == TileRole::Pattern && counts[near] > 0
            }),
        };
        if belongs {
            counted += count;
        }
    }
    counted
}

#[cfg(test)]
mod tests {
    use super::{TileRole, Tiles, on_screen};

    #[test]
    fn motion_bound_counts_an_edge_only_with_its_mature_pattern() {
        let tiles = Tiles::new(8, 16, 8);
        let (direction, _) = tiles.neighbours(1).find(|&(_, near)| near == 0).unwrap();
        let roles = [
            TileRole::Pattern,
            TileRole::Edge(u8::try_from(direction).unwrap()),
        ];
        assert_eq!(on_screen(tiles, &roles, &[0, 22]), 0);
        assert_eq!(on_screen(tiles, &roles, &[8, 22]), 30);
    }
}
