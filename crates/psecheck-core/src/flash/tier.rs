//! The strength of each pixel's runs, for a relaxed tier that allows more
//! flashes while they stay gentle.
//!
//! A run's strength is the largest change between the luminance before its
//! first member and any of its members. What "before" means is decided in
//! `docs/adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md`.

use super::clock::FrameNumber;
use super::counting::{Counter, FlashArea};
use super::detection::Direction;
use crate::rule_set::StrengthLimit;

/// What the pixels with at least some number of runs show at one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Flashing {
    /// Those of the pixels that have a run stronger than the limit inside
    /// the counting window.
    pub(crate) strong: FlashArea,
    /// Whether any of the pixels started a run at this frame.
    pub(crate) run_started: bool,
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
}

impl RunStrengths {
    /// The strengths of the runs of `pixels` pixels against `limit`.
    pub(crate) fn new(pixels: usize, limit: StrengthLimit) -> Self {
        Self {
            limit,
            before: vec![0; pixels],
            strong: vec![0; pixels],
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
    ) {
        for (pixel, transition) in transitions.iter().enumerate() {
            if transition.is_none() {
                continue;
            }
            let run = counter.run_frame(pixel, 0);
            if run == now {
                self.before[pixel] = origins[pixel];
            }
            // A later member can lie on either side of where the run began.
            let before = self.before[pixel];
            let darker = before.min(luminance[pixel]);
            let brighter = before.max(luminance[pixel]);
            if self.limit.is_exceeded(darker, brighter) {
                self.strong[pixel] = run;
            }
        }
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
        };
        counter.for_each_with_runs(runs, window_from, |pixel, column, row| {
            if self.strong[pixel] >= window_from {
                flashing.strong.include(column, row);
            }
            flashing.run_started |= counter.run_frame(pixel, 0) == now;
        });
        flashing
    }
}
