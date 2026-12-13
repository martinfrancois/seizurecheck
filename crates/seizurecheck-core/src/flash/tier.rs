//! The strength of each pixel's runs, for a relaxed tier that allows more
//! flashes while they stay gentle.
//!
//! A run's strength is the largest change between the luminance before its
//! first member and any of its members. What "before" means is decided in
//! `docs/adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md`.

use super::clock::FrameNumber;
use super::counting::{Counter, FlashArea, HeadSlot, RunReadings};
use super::detection::Direction;
use crate::bands::Bands;
use crate::rule_set::StrengthLimit;

/// One band's slices of [`RunStrengths`]: the luminance each pixel's newest run started
/// from, the first frame of that run stronger than the limit, and whether it started after a
/// pause.
pub(crate) type StrengthBand<'a> = (&'a mut [u32], &'a mut [FrameNumber], &'a mut [bool]);

/// What the pixels with at least some number of runs show at one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Flashing {
    /// Those of the pixels that have a run stronger than the limit inside
    /// the counting window.
    pub(crate) strong: FlashArea,
    /// Whether any of the pixels started a run at this frame.
    pub(crate) run_started: bool,
    /// The same under the lenient reading of the direction, where a run
    /// that started after a pause is no run, see
    /// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
    pub(crate) run_started_without_pauses: bool,
}

/// How strong the newest runs of every pixel are, against one limit.
#[derive(Clone, Debug)]
pub(crate) struct RunStrengths {
    limit: StrengthLimit,
    /// Per pixel, the luminance its newest run started from.
    before: Vec<u32>,
    /// Per pixel, the first frame of its newest run that is stronger than
    /// the limit, or 0 when it has had none.
    pub(crate) strong: Vec<FrameNumber>,
    /// Per pixel, whether that run started after a pause. The ring can drop
    /// the run while it is still inside the counting window, so this is kept
    /// with the frame.
    pub(crate) strong_after_a_pause: Vec<bool>,
}

impl RunStrengths {
    /// The strengths of the runs of `pixels` pixels against `limit`.
    pub(crate) fn new(pixels: usize, limit: StrengthLimit) -> Self {
        Self {
            limit,
            before: vec![0; pixels],
            strong: vec![0; pixels],
            strong_after_a_pause: vec![false; pixels],
        }
    }

    /// Splits the strength history into mutable per-band slices for fused recording.
    pub(crate) fn split_bands_mut(
        &mut self,
        bands: &Bands,
    ) -> (StrengthLimit, Vec<StrengthBand<'_>>) {
        let slices = bands
            .of_mut(&mut self.before)
            .zip(bands.of_mut(&mut self.strong))
            .zip(bands.of_mut(&mut self.strong_after_a_pause))
            .map(|((before, strong), after_pause)| (before, strong, after_pause))
            .collect();
        (self.limit, slices)
    }

    /// Updates one band's run strengths directly from L1-hot band slices after
    /// `BandRing::record` updated `place0` and `uniform` for this band.
    #[expect(
        clippy::too_many_arguments,
        reason = "strength limit, mutable band histories, band transitions/origins/luminance and newest runs"
    )]
    pub(crate) fn record_band(
        limit: StrengthLimit,
        before: &mut [u32],
        strong: &mut [FrameNumber],
        after_pause: &mut [bool],
        transitions: &[Option<Direction>],
        origins: &[u32],
        luminance: &[u32],
        place0: &[HeadSlot],
        uniform: &[bool],
        now: FrameNumber,
    ) {
        for (block, directions) in transitions.chunks(64).enumerate() {
            if directions.iter().all(Option::is_none) {
                continue;
            }
            let start = block * 64;
            let is_uniform = uniform[block];
            let rep_run = place0[start].head;
            for (offset, direction) in directions.iter().enumerate() {
                if direction.is_none() {
                    continue;
                }
                let local = start + offset;
                let run_val = if is_uniform {
                    rep_run
                } else {
                    place0[local].head
                };
                let run = run_val.frame();
                if run == now {
                    before[local] = origins[local];
                }
                let darker = before[local].min(luminance[local]);
                let brighter = before[local].max(luminance[local]);
                if limit.is_exceeded(darker, brighter) {
                    strong[local] = run;
                    after_pause[local] = run_val.started_after_a_pause();
                }
            }
        }
    }

    /// Takes the transitions of frame `now`, after `counter` took them.
    ///
    /// `origins` holds the luminance each transition is measured from and
    /// `luminance` the luminance at `now`.
    #[expect(
        clippy::too_many_arguments,
        reason = "transitions, optional band flags, origins, luminance, counter, frame number and bands"
    )]
    pub(crate) fn record(
        &mut self,
        transitions: &[Option<Direction>],
        band_any: Option<&[bool]>,
        origins: &[u32],
        luminance: &[u32],
        counter: &Counter,
        now: FrameNumber,
        bands: &Bands,
    ) {
        // Keep all three histories in the same band; a wrong offset reads another pixel's run.
        // See docs/adr/0276-record-relaxed-tier-strength-on-row-bands.md.
        let limit = self.limit;
        let jobs: Vec<_> = bands
            .of_mut(&mut self.before)
            .zip(bands.of_mut(&mut self.strong))
            .zip(bands.of_mut(&mut self.strong_after_a_pause))
            .enumerate()
            .filter_map(|(index, item)| {
                if band_any.is_some_and(|flags| !flags[index]) {
                    return None;
                }
                Some((index, item))
            })
            .collect();
        bands.run(jobs, |(index, ((before, strong), after_pause))| {
            let first = Bands::first_row(index) * bands.width();
            for (block, directions) in transitions[first..][..before.len()].chunks(64).enumerate() {
                if directions.iter().all(Option::is_none) {
                    continue;
                }
                let start = block * 64;
                for (offset, direction) in directions.iter().enumerate() {
                    if direction.is_none() {
                        continue;
                    }
                    let local = start + offset;
                    let pixel = first + local;
                    let run = counter.run_frame(pixel, 0);
                    if run == now {
                        before[local] = origins[pixel];
                    }
                    // A later member can lie on either side of where the run began.
                    let darker = before[local].min(luminance[pixel]);
                    let brighter = before[local].max(luminance[pixel]);
                    if limit.is_exceeded(darker, brighter) {
                        strong[local] = run;
                        after_pause[local] = counter.started_after_a_pause(pixel, 0);
                    }
                }
            }
        });
    }

    /// What the pixels with at least `runs` runs from `window_from` on show
    /// at frame `now`, where `counter` holds their runs. The bands of
    /// `bands` measure their own pixels, and their areas join in any order.
    pub(crate) fn measure(
        &self,
        counter: &Counter,
        runs: usize,
        window_from: FrameNumber,
        now: FrameNumber,
        bands: &Bands,
    ) -> Flashing {
        let empty = || Flashing {
            strong: FlashArea::default(),
            run_started: false,
            run_started_without_pauses: false,
        };
        let join = |all: Flashing, band: Flashing| Flashing {
            strong: all.strong.join(band.strong),
            run_started: all.run_started | band.run_started,
            run_started_without_pauses: all.run_started_without_pauses
                | band.run_started_without_pauses,
        };
        if !counter.pauses_matter(window_from) {
            // Without a pause inside the window every reading has the same
            // runs.
            let mut flashing = counter
                .fold_bands_with_runs(
                    runs,
                    window_from,
                    bands,
                    empty,
                    |flashing, pixel, column, row| {
                        flashing.run_started |= counter.run_frame(pixel, 0) == now;
                        if self.strong[pixel] >= window_from {
                            flashing.strong.include(column, row);
                        }
                    },
                )
                .into_iter()
                .fold(empty(), join);
            flashing.run_started_without_pauses = flashing.run_started;
            flashing.strong.under = [flashing.strong.pixels; RunReadings::COUNT];
            return flashing;
        }
        let place = runs - 1;
        counter
            .fold_bands_with_runs(
                runs,
                window_from,
                bands,
                empty,
                |flashing, pixel, column, row| {
                    let started = counter.run_frame(pixel, 0) == now;
                    flashing.run_started |= started;
                    let has_runs_without_pauses =
                        counter.run_counts_under(pixel, place, RunReadings::WITHOUT_PAUSES);
                    flashing.run_started_without_pauses |= started
                        && has_runs_without_pauses
                        && counter.run_counts_under(pixel, 0, RunReadings::WITHOUT_PAUSES);
                    let strong = self.strong[pixel];
                    if strong >= window_from {
                        // A strong run that started after a pause is no run
                        // under the lenient reading: its members continue a
                        // run older than the window, which is no strong run
                        // of the window. A newer strong run would have taken
                        // its place here.
                        let strong_without_pauses =
                            has_runs_without_pauses && !self.strong_after_a_pause[pixel];
                        flashing.strong.include(column, row);
                        flashing.strong.count_under([
                            true,
                            strong_without_pauses,
                            true,
                            strong_without_pauses,
                        ]);
                    }
                },
            )
            .into_iter()
            .fold(empty(), join)
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use super::*;
    use crate::rule_set::{Comparison, StrengthLimit};

    #[test]
    fn strength_history_keeps_origins_and_pauses_across_partial_bands() {
        // Five pixel roles do not repeat at the 112-pixel band boundary.
        let pixels = 7 * 35;
        let unit = 65_536;
        let limit = StrengthLimit {
            change_cd_m2: 40,
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        };
        for threads in [1, 2, 3, 16] {
            let bands =
                Bands::with_threads(7, NonZeroUsize::new(threads).expect("positive threads"))
                    .expect("worker pool");
            let mut counter = Counter::new(7, pixels, &[6], None);
            let mut strengths = RunStrengths::new(pixels, limit);
            for (now, window_from) in [(1, 1), (2, 1), (3, 1), (20, 10)] {
                let mut transitions = vec![None; pixels];
                let mut origins = vec![0; pixels];
                let mut luminance = vec![0; pixels];
                for pixel in 0..pixels {
                    let group = pixel % 5;
                    if group == 0 || now == 3 {
                        continue;
                    }
                    transitions[pixel] = Some(if group == 3 {
                        Direction::Falling
                    } else {
                        Direction::Rising
                    });
                    origins[pixel] = if now == 20 || group == 3 { 100 } else { 10 } * unit;
                    luminance[pixel] = match (now, group) {
                        (1, 3) => 80,
                        (1, _) => 30,
                        (2, 1 | 4) => 50,
                        (2, 2) => 70,
                        (2 | 20, 3) => 0,
                        (20, _) => 150,
                        _ => unreachable!(),
                    } * unit;
                }
                counter.record(&transitions, None, now, window_from, None, &bands);
                strengths.record(
                    &transitions,
                    None,
                    &origins,
                    &luminance,
                    &counter,
                    now,
                    &bands,
                );
                for pixel in 0..pixels {
                    let group = pixel % 5;
                    let before = if group == 0 {
                        0
                    } else if now == 20 || group == 3 {
                        100
                    } else {
                        10
                    };
                    let strong = if group == 0 || now == 1 || (now < 20 && matches!(group, 1 | 4)) {
                        0
                    } else if now == 20 {
                        20
                    } else {
                        1
                    };
                    assert_eq!(
                        strengths.before[pixel],
                        before * unit,
                        "origin: {threads}/{now}/{pixel}"
                    );
                    assert_eq!(
                        strengths.strong[pixel], strong,
                        "strength: {threads}/{now}/{pixel}"
                    );
                    assert_eq!(
                        strengths.strong_after_a_pause[pixel],
                        now == 20 && group != 0,
                        "pause: {threads}/{now}/{pixel}"
                    );
                }
            }
        }
    }
}
