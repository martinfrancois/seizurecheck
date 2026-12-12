//! A detailed replay can start late if all earlier dependencies expire
//! before the first requested measurement. Preserve the stillness phase
//! explicitly because it survives every gap shorter than the exposure time.

use super::{Bands, BoundMapStatus, MotionWindow, PatternDetector, Staging, Timeline};
use crate::conversion::rgb_row_into;
use crate::frame::Frame;
use crate::pattern::MOTION_LOOKBACK;
use crate::photometry::Photometer;
use std::collections::VecDeque;
use std::sync::Arc;

pub(crate) type WitnessPlane = (Vec<u32>, u32, u32, Vec<(u32, u32)>);

fn witness(frame: &Frame, photometer: &Photometer, bands: &Bands) -> WitnessPlane {
    witness_multi(frame, &[photometer], bands)
        .into_iter()
        .next()
        .expect("one photometer")
}

/// Converts `frame` once into luminance + 16×16 block ranges for every photometer
/// in `photometers`, avoiding redundant YCbCr→RGB conversions across pattern stages.
pub(crate) fn witness_multi(
    frame: &Frame,
    photometers: &[&Photometer],
    bands: &Bands,
) -> Vec<WitnessPlane> {
    if photometers.is_empty() {
        return Vec::new();
    }
    let width = frame.width();
    let height = frame.height();
    let block_cols = width.div_ceil(crate::bands::BAND_ROWS);
    let block_rows = height.div_ceil(crate::bands::BAND_ROWS);
    let band_pixels = width * crate::bands::BAND_ROWS;
    let is_8bit = frame.format().bit_depth.bits() == 8;
    let fast8: Vec<bool> = photometers
        .iter()
        .map(|p| is_8bit && p.has_fast_own_8())
        .collect();
    let mut lums: Vec<Vec<u32>> = (0..photometers.len())
        .map(|_| vec![0; width * height])
        .collect();
    let mut blocks_all: Vec<Vec<(u32, u32)>> = (0..photometers.len())
        .map(|_| vec![(u32::MAX, 0); block_rows * block_cols])
        .collect();
    let mut per_band: Vec<Vec<(&Photometer, bool, &mut [u32], &mut [(u32, u32)])>> = (0
        ..block_rows)
        .map(|_| Vec::with_capacity(photometers.len()))
        .collect();
    for ((&photo, &f8), (lum, blocks)) in photometers
        .iter()
        .zip(&fast8)
        .zip(lums.iter_mut().zip(blocks_all.iter_mut()))
    {
        for (b, (dst, block_row)) in lum
            .chunks_mut(band_pixels)
            .zip(blocks.chunks_mut(block_cols))
            .enumerate()
        {
            per_band[b].push((photo, f8, dst, block_row));
        }
    }
    let jobs: Vec<_> = per_band.into_iter().enumerate().collect();
    let band_ranges = bands.run_scratch(
        jobs,
        || (vec![[0u8; 3]; width], vec![false; width]),
        |(row, red), (b, mut targets)| {
            let first_row = b * crate::bands::BAND_ROWS;
            let rows = (height - first_row).min(crate::bands::BAND_ROWS);
            for (_, _, _, block_row) in &mut targets {
                block_row.fill((u32::MAX, 0));
            }
            for r in 0..rows {
                rgb_row_into(frame, first_row + r, row);
                let row_off = r * width;
                for (photo, f8, dst, block_row) in &mut targets {
                    let out = &mut dst[row_off..row_off + width];
                    if *f8 {
                        photo.replay_row_with_blocks(row, out, block_row);
                    } else {
                        if photo.measure_band_own_8(row, out, red).is_none() {
                            for (&rgb, light) in row.iter().zip(out.iter_mut()) {
                                *light = photo.luminance(rgb.map(u16::from));
                            }
                        }
                        for (slot, chunk) in block_row
                            .iter_mut()
                            .zip(out.chunks(crate::bands::BAND_ROWS))
                        {
                            let (mut lo, mut hi) = *slot;
                            for &l in chunk {
                                lo = lo.min(l);
                                hi = hi.max(l);
                            }
                            *slot = (lo, hi);
                        }
                    }
                }
            }
            targets
                .iter()
                .map(|(_, _, _, block_row)| {
                    let (mut lo, mut hi) = (u32::MAX, 0_u32);
                    for &(blo, bhi) in block_row.iter() {
                        lo = lo.min(blo);
                        hi = hi.max(bhi);
                    }
                    (lo, hi)
                })
                .collect::<Vec<_>>()
        },
    );
    lums.into_iter()
        .zip(blocks_all)
        .enumerate()
        .map(|(slot, (lum, blocks))| {
            let (mut lo, mut hi) = (u32::MAX, 0_u32);
            for b in &band_ranges {
                lo = lo.min(b[slot].0);
                hi = hi.max(b[slot].1);
            }
            (lum, lo, hi, blocks)
        })
        .collect()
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
        self.trial_with_reference(from, 0, 0);
    }

    pub(crate) fn trial_with_reference(&mut self, from: u32, reference: u32, latest: u32) {
        self.trial = Some(Box::new(Trial {
            from,
            reference,
            latest,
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

    pub(crate) fn trial_reference_and_latest(&self) -> Option<(u32, u32)> {
        self.trial.as_ref().map(|t| (t.reference, t.latest))
    }

    pub(crate) fn will_test_current_frame(
        &self,
        number: u32,
        status: BoundMapStatus,
        timeline: &Timeline,
    ) -> bool {
        if status != BoundMapStatus::Unknown {
            return false;
        }
        let Some(trial) = self.trial.as_ref() else {
            return false;
        };
        if trial.failed || trial.recent.len() >= 32 {
            return false;
        }
        let gap = timeline.oldest_within(number, self.key.time_on_screen);
        !trial.held(gap) || number + 1 == trial.from
    }

    // A showing in the preceding gap keeps the stillness reference alive.
    // Check the most recent untested plane first when the last witness expires.
    #[expect(
        clippy::too_many_arguments,
        reason = "frame, optional precomputed current-frame witness, pass-1 map status, timeline, bands, staging and photometer"
    )]
    pub(crate) fn advance_reference(
        &mut self,
        number: u32,
        frame: Arc<Frame>,
        precomputed_current: Option<&WitnessPlane>,
        status: BoundMapStatus,
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
        photometer: &Photometer,
    ) {
        let mut trial = self.trial.take().unwrap();
        let gap = timeline.oldest_within(number, self.key.time_on_screen);
        let turn = timeline.oldest_within(number, MOTION_LOOKBACK);
        while trial.recent.front().is_some_and(|(k, _)| *k + 1 < gap) {
            trial.recent.pop_front();
        }
        match status {
            BoundMapStatus::NonEmpty => {
                trial.latest = number;
                trial.recent.clear();
            }
            BoundMapStatus::EmptyZeroDrop | BoundMapStatus::EmptyWithDrop => {}
            BoundMapStatus::Unknown => {
                trial.recent.push_back((number, frame));
                if trial.recent.len() > 32 {
                    trial.failed = true;
                    trial.recent.clear();
                }
            }
        }
        if (!trial.held(gap) || number + 1 == trial.from) && !trial.failed {
            while let Some((k, plane_arc)) = trial.recent.pop_back() {
                if k + 1 < gap {
                    break;
                }
                let owned;
                let (plane, lo, hi, blocks): (&[u32], u32, u32, &[(u32, u32)]) = if k == number
                    && let Some((p, lo, hi, b)) = precomputed_current
                {
                    (p.as_slice(), *lo, *hi, b.as_slice())
                } else {
                    owned = witness(&plane_arc, photometer, bands);
                    (owned.0.as_slice(), owned.1, owned.2, owned.3.as_slice())
                };
                if !self.key.critical_difference.has_possible_edge(lo, hi) {
                    continue;
                }
                let (non_empty, _) = self.has_non_empty_map_with_peer(
                    plane,
                    Some(hi),
                    Some(blocks),
                    None,
                    bands,
                    &mut staging.chains,
                    &mut staging.samples,
                    &mut staging.dot_rows,
                );
                if non_empty {
                    trial.latest = k;
                    break;
                }
            }
            trial.recent.clear();
        }
        trial.update(number, gap, turn);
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
            if std::env::var_os("PSE_DIAG").is_some() {
                eprintln!(
                    "[diag] trial settled at frame {number} (from={}, delta={})",
                    trial.from,
                    number - trial.from
                );
            }
            trial.settled = Some(number);
        }
    }

    // Allow one turn memory for a fresh reference and another to expire
    // the old readings. Pulse votes and marks each live half that long.
    pub(crate) fn validated(&self, number: u32, timeline: &Timeline) -> bool {
        let Some(trial) = self.trial.as_ref() else {
            return true;
        };
        let turn = timeline.oldest_within(number, MOTION_LOOKBACK);
        let prev = timeline.oldest_within(turn.saturating_sub(1).max(1), MOTION_LOOKBACK);
        trial.settled.is_some_and(|k| k < prev)
    }
}
