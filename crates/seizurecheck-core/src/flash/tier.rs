//! The strength of each pixel's runs, for a relaxed tier that allows more
//! flashes while they stay gentle.
//!
//! A run's strength is the largest change between the luminance before its
//! first member and any of its members. What "before" means is decided in
//! `docs/adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md`.

use super::clock::FrameNumber;
use super::counting::{Counter, FlashArea, RunReadings};
use super::detection::Direction;
use crate::bands::Bands;
use crate::rule_set::StrengthLimit;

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
    strong: Vec<FrameNumber>,
    /// Per pixel, whether that run started after a pause. The ring can drop
    /// the run while it is still inside the counting window, so this is kept
    /// with the frame.
    strong_after_a_pause: Vec<bool>,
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

    /// Takes the transitions of frame `now`, after `counter` took them.
    ///
    /// `origins` holds the luminance each transition is measured from and
    /// `luminance` the luminance at `now`.
    pub(crate) fn record(
        &mut self,
        transitions: &[Option<Direction>],
        origins: &[u32],
        luminance: &[u32],
        counter: &Counter,
        now: FrameNumber,
        bands: &Bands,
    ) {
        // Keep all three histories in the same band; a wrong offset reads another pixel's run.
        // See docs/adr/0276-record-relaxed-tier-strength-on-row-bands.md.
        let limit = self.limit;
        let jobs = bands
            .of_mut(&mut self.before)
            .zip(bands.of_mut(&mut self.strong))
            .zip(bands.of_mut(&mut self.strong_after_a_pause))
            .enumerate()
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
    /// at frame `now`, where `counter` holds their runs.
    pub(crate) fn measure(
        &self,
        counter: &Counter,
        runs: usize,
        window_from: FrameNumber,
        now: FrameNumber,
    ) -> Flashing {
        let mut flashing = Flashing {
            strong: FlashArea::default(),
            run_started: false,
            run_started_without_pauses: false,
        };
        if !counter.pauses_matter(window_from) {
            // Without a pause inside the window every reading has the same
            // runs.
            counter.for_each_with_runs(runs, window_from, |pixel, column, row| {
                flashing.run_started |= counter.run_frame(pixel, 0) == now;
                if self.strong[pixel] >= window_from {
                    flashing.strong.include(column, row);
                }
            });
            flashing.run_started_without_pauses = flashing.run_started;
            flashing.strong.under = [flashing.strong.pixels; RunReadings::COUNT];
            return flashing;
        }
        let place = runs - 1;
        counter.for_each_with_runs(runs, window_from, |pixel, column, row| {
            let started = counter.run_frame(pixel, 0) == now;
            flashing.run_started |= started;
            let has_runs_without_pauses =
                counter.run_counts_under(pixel, place, RunReadings::WITHOUT_PAUSES);
            flashing.run_started_without_pauses |= started
                && has_runs_without_pauses
                && counter.run_counts_under(pixel, 0, RunReadings::WITHOUT_PAUSES);
            let strong = self.strong[pixel];
            if strong >= window_from {
                // A strong run that started after a pause is no run under the
                // lenient reading: its members continue a run older than the
                // window, which is no strong run of the window. A newer
                // strong run would have taken its place here.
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
        });
        flashing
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
                counter.record(&transitions, now, window_from, None, &bands);
                strengths.record(&transitions, &origins, &luminance, &counter, now, &bands);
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
