//! A detailed replay can start late if all earlier dependencies expire
//! before the first requested measurement. Preserve the stillness phase
//! explicitly because it survives every gap shorter than the exposure time.

use super::{Bands, MotionWindow, PatternDetector, Staging, Timeline};
use crate::conversion::{rgb_band_into_8, rgb_row_into};
use crate::frame::Frame;
use crate::pattern::MOTION_LOOKBACK;
use crate::photometry::Photometer;
use std::collections::VecDeque;
use std::sync::Arc;

fn witness(frame: &Frame, photometer: &Photometer, bands: &Bands) -> Vec<u32> {
    let width = frame.width();
    let mut lum = vec![0; width * frame.height()];
    if frame.format().bit_depth.bits() == 8 && photometer.has_fast_own_8() {
        let jobs: Vec<_> = bands.of_mut(&mut lum).enumerate().collect();
        bands.run_scratch(jobs, Vec::<[u8; 3]>::new, |codes, (band_idx, dst)| {
            let first_row = crate::bands::Bands::first_row(band_idx);
            codes.resize(dst.len(), [0_u8; 3]);
            rgb_band_into_8(frame, first_row, codes);
            photometer.replay_row(codes, dst);
        });
        return lum;
    }
    bands.map(&mut lum, |start, dst| {
        let mut row = vec![[0u8; 3]; width];
        let mut red = vec![false; width];
        for (y, out) in (start / width..).zip(dst.chunks_exact_mut(width)) {
            rgb_row_into(frame, y, &mut row);
            if photometer.measure_band_own_8(&row, out, &mut red).is_none() {
                for (&rgb, light) in row.iter().zip(out) {
                    *light = photometer.luminance(rgb.map(u16::from));
                }
            }
        }
    });
    lum
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "pulse, plateau and stillness histories expire independently"
)]
#[derive(Clone, Debug)]
pub(super) struct Trial {
    from: u32,
    reference: u32,
    latest: u32,
    recent: VecDeque<(u32, Arc<Frame>)>,
    tile_last: Vec<u32>,
    aligned: bool,
    no_tracks: bool,
    plateau: bool,
    settled: Option<u32>,
    failed: bool,
}

impl Trial {
    fn held(&self, gap: u32) -> bool {
        self.latest != 0 && self.latest + 1 >= gap
    }
    fn update(&mut self, number: u32, gap: u32, turn: u32) {
        if !self.held(gap) {
            self.reference = 0;
        } else if self.reference < turn {
            self.reference = number;
        }
    }
}

impl PatternDetector {
    pub(crate) fn trial(&mut self, from: u32) {
        self.trial = Some(Box::new(Trial {
            from,
            reference: 0,
            latest: 0,
            recent: VecDeque::new(),
            tile_last: vec![from; self.tiles.count()],
            aligned: false,
            no_tracks: false,
            plateau: false,
            settled: None,
            failed: false,
        }));
    }

    pub(crate) fn copy_phase(&mut self, source: &Self) -> Option<()> {
        let to = self.trial.as_mut()?;
        let from = source.trial.as_ref()?;
        if from.failed || self.key != source.key {
            return None;
        }
        to.reference = from.reference;
        to.latest = from.latest;
        to.recent.clone_from(&from.recent);
        Some(())
    }

    // A showing in the preceding gap keeps the stillness reference alive.
    // Check the most recent untested plane first when the last witness expires.
    pub(crate) fn advance_reference(
        &mut self,
        number: u32,
        presence: Result<bool, Arc<Frame>>,
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
        photometer: &Photometer,
    ) {
        self.advance_reference_noting(
            number,
            presence,
            timeline,
            bands,
            staging,
            photometer,
            &mut |_, _| {},
        );
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "frame number, presence witness, timeline, worker pool, staging, photometer and observer"
    )]
    pub(crate) fn advance_reference_noting(
        &mut self,
        number: u32,
        presence: Result<bool, Arc<Frame>>,
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
        photometer: &Photometer,
        on_witness: &mut dyn FnMut(u32, bool),
    ) {
        let mut trial = self.trial.take().unwrap();
        let gap = timeline.oldest_within(number, self.key.time_on_screen);
        let turn = timeline.oldest_within(number, MOTION_LOOKBACK);
        // A proven sighting covers the intervening unknown maps. Only newer
        // pictures matter the next time the exposure expires.
        match presence {
            Ok(true) => {
                trial.recent.clear();
                trial.latest = number;
            }
            Ok(false) => {}
            Err(frame) => trial.recent.push_back((number, frame)),
        }
        while trial.recent.front().is_some_and(|(k, _)| *k + 1 < gap) {
            trial.recent.pop_front();
        }
        if trial.recent.len() > 32 {
            trial.failed = true;
            trial.recent.clear();
        }
        if (!trial.held(gap) || number + 1 == trial.from) && !trial.failed {
            while let Some((k, plane)) = trial.recent.pop_back() {
                if k + 1 < gap {
                    break;
                }
                let plane = witness(&plane, photometer, bands);
                self.scan_map(
                    &plane,
                    false,
                    bands,
                    &mut staging.chains,
                    &mut staging.samples,
                    &mut staging.dot_rows,
                );
                let found = self.map.iter().any(|p| p.pairs != 0);
                on_witness(k, found);
                if found {
                    trial.latest = k;
                    break;
                }
            }
            trial.recent.clear();
        }
        trial.update(number, gap, turn);
        if number + 1 == trial.from {
            self.clear_map(false);
        }
        self.trial = Some(trial);
    }

    pub(crate) fn check_trial(
        &mut self,
        number: u32,
        repeated: bool,
        timeline: &Timeline,
        peer: Option<&Self>,
    ) {
        let Some(trial) = self.trial.as_mut() else {
            return;
        };
        if trial.failed || trial.settled.is_some() {
            return;
        }
        if trial.from == number && repeated {
            trial.failed = true;
            return;
        }
        let gap = timeline.oldest_within(number, self.key.time_on_screen);
        let turn = timeline.oldest_within(number, MOTION_LOOKBACK);
        let counts = self.motion.as_ref().map(MotionWindow::counts);
        if !trial.aligned {
            if counts.is_some_and(|c| c.iter().any(|&k| k != 0)) {
                trial.latest = number;
                trial.update(number, gap, turn);
                self.stillness.reference_at = trial.reference;
                trial.aligned = true;
            } else if gap > trial.from {
                trial.aligned = true;
            } else {
                trial.update(number, gap, turn);
            }
        }
        trial.plateau |= !peer.map_or(self.plateau.has_any_runs, |d| d.plateau.has_any_runs);
        // Once a tile has held no pixel for a full gap it has forgotten
        // its edges, stripe movement, onsets and accumulated code changes.
        let mut waiting = false;
        for (tile, last) in trial.tile_last.iter_mut().enumerate() {
            if *last == 0 {
                continue;
            }
            if counts.is_some_and(|c| c[tile] != 0) {
                *last = number;
            } else if *last + 1 < gap {
                *last = 0;
                continue;
            }
            waiting = true;
        }
        if !trial.no_tracks {
            if number == trial.from
                && let Some(motion) = self.motion.as_mut()
            {
                motion.mark_earlier_tracks();
            } else if number == trial.from || (number - trial.from).is_multiple_of(8) {
                trial.no_tracks = self
                    .motion
                    .as_ref()
                    .is_none_or(MotionWindow::tracks_replaced);
            }
        }
        if !waiting && trial.aligned && trial.plateau && trial.no_tracks {
            trial.settled = Some(number);
        }
    }

    // Leave one turn memory for a fresh reference and another for the old
    // readings to expire. Past this deadline, reading more cannot help.
    pub(crate) fn history_due(requested: u32, timeline: &Timeline) -> u32 {
        let turn = timeline.oldest_within(requested, MOTION_LOOKBACK);
        timeline.oldest_within(turn.saturating_sub(1).max(1), MOTION_LOOKBACK)
    }

    pub(crate) fn history_settled_before(&self, deadline: u32) -> bool {
        self.trial
            .as_ref()
            .is_none_or(|trial| trial.settled.is_some_and(|k| k < deadline))
    }
}
