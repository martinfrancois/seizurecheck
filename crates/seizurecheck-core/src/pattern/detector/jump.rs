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

/// Single-threaded fused luminance + 16x16 `block_ranges` + `(min_l, max_l)` for use inside
/// outer frame-parallel witness workers (zero nested Rayon barriers, zero heap allocs).
pub(crate) fn witness_frame_with_blocks_serial(
    frame: &Frame,
    photometer: &Photometer,
    lum: &mut Vec<u32>,
    block_ranges: &mut Vec<(u32, u32)>,
    codes: &mut Vec<[u8; 3]>,
) -> (u32, u32) {
    let width = frame.width();
    let height = frame.height();
    let pixels = width * height;
    if lum.len() != pixels {
        lum.resize(pixels, 0);
    }
    let band_rows = crate::bands::BAND_ROWS;
    let block_cols = width.div_ceil(band_rows);
    let block_rows = height.div_ceil(band_rows);
    let total_blocks = block_rows * block_cols;
    if block_ranges.len() != total_blocks {
        block_ranges.resize(total_blocks, (u32::MAX, 0));
    }
    let mut f_lo = u32::MAX;
    let mut f_hi = 0_u32;
    if frame.format().bit_depth.bits() == 8 && photometer.has_fast_own_8() {
        for (band_idx, (dst, brow)) in lum
            .chunks_mut(width * band_rows)
            .zip(block_ranges.chunks_mut(block_cols))
            .enumerate()
        {
            let first_row = crate::bands::Bands::first_row(band_idx);
            codes.resize(dst.len(), [0_u8; 3]);
            rgb_band_into_8(frame, first_row, codes);
            photometer.replay_row(codes, dst);
            brow.fill((u32::MAX, 0));
            for row_slice in dst.chunks_exact(width) {
                for (bx, chunk) in row_slice.chunks(band_rows).enumerate() {
                    let (mut lo, mut hi) = brow[bx];
                    for &v in chunk {
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                    brow[bx] = (lo, hi);
                    f_lo = f_lo.min(lo);
                    f_hi = f_hi.max(hi);
                }
            }
        }
        return (f_lo, f_hi);
    }
    codes.resize(width, [0_u8; 3]);
    let mut red = vec![false; width];
    for (by, (band_slice, brow)) in lum
        .chunks_mut(width * band_rows)
        .zip(block_ranges.chunks_mut(block_cols))
        .enumerate()
    {
        brow.fill((u32::MAX, 0));
        let first_row = by * band_rows;
        for (dy, out) in band_slice.chunks_exact_mut(width).enumerate() {
            rgb_row_into(frame, first_row + dy, codes);
            if photometer
                .measure_band_own_8(codes, out, &mut red)
                .is_none()
            {
                for (&rgb, light) in codes.iter().zip(out.iter_mut()) {
                    *light = photometer.luminance(rgb.map(u16::from));
                }
            }
            for (bx, chunk) in out.chunks(band_rows).enumerate() {
                let (mut lo, mut hi) = brow[bx];
                for &v in chunk {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
                brow[bx] = (lo, hi);
                f_lo = f_lo.min(lo);
                f_hi = f_hi.max(hi);
            }
        }
    }
    (f_lo, f_hi)
}

pub(crate) fn witness_frame_with_blocks(
    frame: &Frame,
    photometer: &Photometer,
    bands: &Bands,
    lum: &mut Vec<u32>,
    block_ranges: &mut Vec<(u32, u32)>,
) -> (u32, u32) {
    let width = frame.width();
    let height = frame.height();
    let pixels = width * height;
    if lum.len() != pixels {
        lum.resize(pixels, 0);
    }
    let band_rows = crate::bands::BAND_ROWS;
    let block_cols = width.div_ceil(band_rows);
    let block_rows = height.div_ceil(band_rows);
    let total_blocks = block_rows * block_cols;
    if block_ranges.len() != total_blocks {
        block_ranges.resize(total_blocks, (u32::MAX, 0));
    }
    if frame.format().bit_depth.bits() == 8 && photometer.has_fast_own_8() {
        let jobs: Vec<_> = bands
            .of_mut(lum)
            .zip(block_ranges.chunks_mut(block_cols))
            .enumerate()
            .collect();
        let stats = bands.run_scratch(
            jobs,
            Vec::<[u8; 3]>::new,
            |codes, (band_idx, (dst, brow))| {
                let first_row = crate::bands::Bands::first_row(band_idx);
                codes.resize(dst.len(), [0_u8; 3]);
                rgb_band_into_8(frame, first_row, codes);
                photometer.replay_row(codes, dst);
                brow.fill((u32::MAX, 0));
                let mut b_lo = u32::MAX;
                let mut b_hi = 0_u32;
                for row_slice in dst.chunks_exact(width) {
                    for (bx, chunk) in row_slice.chunks(band_rows).enumerate() {
                        let (mut lo, mut hi) = brow[bx];
                        for &v in chunk {
                            lo = lo.min(v);
                            hi = hi.max(v);
                        }
                        brow[bx] = (lo, hi);
                        b_lo = b_lo.min(lo);
                        b_hi = b_hi.max(hi);
                    }
                }
                (b_lo, b_hi)
            },
        );
        return stats
            .into_iter()
            .fold((u32::MAX, 0_u32), |(lo, hi), (a, b)| (lo.min(a), hi.max(b)));
    }
    bands.map(lum, |start, dst| {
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
    let mut f_lo = u32::MAX;
    let mut f_hi = 0_u32;
    for (by, band_slice) in lum.chunks(width * band_rows).enumerate() {
        let brow = &mut block_ranges[by * block_cols..(by + 1) * block_cols];
        brow.fill((u32::MAX, 0));
        for row_slice in band_slice.chunks_exact(width) {
            for (bx, chunk) in row_slice.chunks(band_rows).enumerate() {
                let (mut lo, mut hi) = brow[bx];
                for &v in chunk {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
                brow[bx] = (lo, hi);
                f_lo = f_lo.min(lo);
                f_hi = f_hi.max(hi);
            }
        }
    }
    (f_lo, f_hi)
}

pub(crate) fn witness_frame(frame: &Frame, photometer: &Photometer, bands: &Bands) -> Vec<u32> {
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

/// Lightweight stillness-phase checkpoint (`~64` bytes instead of a ~45 MB `PatternDetector`).
#[derive(Clone, Debug, Default)]
pub(crate) struct PhaseState {
    pub(crate) reference: u32,
    pub(crate) latest: u32,
    pub(crate) recent: VecDeque<(u32, Arc<Frame>)>,
    pub(crate) failed: bool,
}

impl PhaseState {
    pub(crate) fn held(&self, gap: u32) -> bool {
        self.latest != 0 && self.latest + 1 >= gap
    }

    pub(crate) fn update(&mut self, number: u32, gap: u32, turn: u32) {
        if !self.held(gap) {
            self.reference = 0;
        } else if self.reference < turn {
            self.reference = number;
        }
    }

    pub(crate) fn reset_after_empty_gap(&mut self) {
        self.reference = 0;
        self.latest = 0;
        self.recent.clear();
        self.failed = false;
    }

    /// Advances this lightweight stillness-phase tracker by one frame, invoking `check_frame`
    /// only when the last proven sighting expired and an untested frame must be witnessed.
    pub(crate) fn advance_one(
        &mut self,
        number: u32,
        presence: Result<bool, Arc<Frame>>,
        time_on_screen: crate::rule_set::Interval,
        timeline: &Timeline,
        mut check_frame: impl FnMut(u32, &Frame) -> bool,
    ) {
        let gap = timeline.oldest_within(number, time_on_screen);
        let turn = timeline.oldest_within(number, MOTION_LOOKBACK);
        match presence {
            Ok(true) => {
                self.recent.clear();
                self.latest = number;
            }
            Ok(false) => {}
            Err(frame) => self.recent.push_back((number, frame)),
        }
        while self.recent.front().is_some_and(|(k, _)| *k + 1 < gap) {
            self.recent.pop_front();
        }
        if self.recent.len() > 32 {
            self.failed = true;
            self.recent.clear();
        }
        if !self.held(gap) && !self.failed {
            while let Some((k, frame)) = self.recent.pop_back() {
                if k + 1 < gap {
                    break;
                }
                if check_frame(k, &frame) {
                    self.latest = k;
                    break;
                }
            }
            self.recent.clear();
        }
        self.update(number, gap, turn);
    }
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
            self.latest = 0;
        } else if self.reference < turn {
            self.reference = number;
        }
    }

    pub(super) const fn allows_peer_resync(&self, other: &Self) -> bool {
        (self.aligned && other.aligned)
            || (self.aligned == other.aligned
                && self.reference == other.reference
                && self.latest == other.latest
                && self.failed == other.failed)
    }
}

static ZZ: std::sync::Mutex<std::collections::BTreeMap<u32, u32>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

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

    pub(crate) fn copy_phase_state(&mut self, from: &PhaseState) -> Option<()> {
        let to = self.trial.as_mut()?;
        if from.failed {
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

    pub(crate) fn trial_stride_state(&self) -> Option<(u32, bool)> {
        self.trial.as_ref().map(|t| (t.latest, t.failed))
    }

    /// Returns the frames in `trial.recent` (newest-first, with `k + 1 >= gap`) that
    /// [`Self::advance_reference_with_witness`] will need to witness on frame `number` when
    /// `presence` is not `Ok(true)`, allowing the caller to batch-witness them in parallel.
    pub(crate) fn trial_recent_needed_for(
        &self,
        number: u32,
        is_known_true: bool,
        timeline: &Timeline,
    ) -> Option<Vec<(u32, Arc<Frame>)>> {
        if is_known_true {
            return None;
        }
        let trial = self.trial.as_ref()?;
        if trial.failed || trial.recent.is_empty() {
            return None;
        }
        let gap = timeline.oldest_within(number, self.key.time_on_screen);
        if trial.held(gap) && number + 1 != trial.from {
            return None;
        }
        let mut out = Vec::new();
        for (k, frame) in trial.recent.iter().rev() {
            if *k + 1 < gap {
                break;
            }
            out.push((*k, Arc::clone(frame)));
        }
        (!out.is_empty()).then_some(out)
    }

    pub(crate) fn advance_reference_with_witness(
        &mut self,
        number: u32,
        presence: Result<bool, Arc<Frame>>,
        timeline: &Timeline,
        witness: &mut dyn FnMut(u32, &Frame) -> bool,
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
                if witness(k, &plane) {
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
        let width = self.width;
        let critical = self.key.critical_difference;
        let band = self.band;
        let least_pairs = self.key.least_pairs;
        let checkerboards_exempt = self.key.checkerboards_exempt;
        let lum = &mut staging.witness_lum;
        let block_ranges = &mut staging.witness_blocks;
        let scratch = staging.witness_scratch.get_or_insert_with(Default::default);
        self.advance_reference_with_witness(number, presence, timeline, &mut |k, plane| {
            let range = witness_frame_with_blocks(plane, photometer, bands, lum, block_ranges);
            let found = super::has_any_pattern_pixel_with_blocks(
                lum,
                width,
                range,
                Some(block_ranges),
                critical,
                &band,
                least_pairs,
                checkerboards_exempt,
                bands,
                scratch,
            );
            on_witness(k, found);
            found
        });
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

    /// Advances this detector's active trial state when `synced_motion_with_peer` is enabled
    /// (reading `peer`'s already-updated `motion` and `plateau` instead of stale local state).
    pub(crate) fn check_trial_with_synced_motion(
        &mut self,
        number: u32,
        repeated: bool,
        timeline: &Timeline,
        peer: &Self,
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
        let counts = peer.motion.as_ref().map(MotionWindow::counts);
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
        trial.plateau |= !peer.plateau.has_any_runs;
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
            if number == trial.from && peer.motion.is_some() {
                // `peer` already called `mark_earlier_tracks()` at `trial.from`.
            } else if number == trial.from || (number - trial.from).is_multiple_of(8) {
                trial.no_tracks = peer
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
    // The oldest reading that still counts is of the frame before the memory. A frame is read
    // before it can renew the reference, so the reference must be fresh one frame earlier.
    pub(crate) fn history_due(requested: u32, timeline: &Timeline) -> u32 {
        let turn = timeline.oldest_within(requested, MOTION_LOOKBACK);
        let new = timeline.oldest_within(turn.saturating_sub(2).max(1), MOTION_LOOKBACK);
        let old = timeline.oldest_within(turn.saturating_sub(1).max(1), MOTION_LOOKBACK);
        let mut map = ZZ.lock().expect("zz");
        let kept = map.entry(new).or_insert(old);
        *kept = (*kept).max(old);
        new
    }

    pub(crate) fn history_settled_before(&self, deadline: u32) -> bool {
        if let Some(k) = self.trial.as_ref().and_then(|trial| trial.settled)
            && k >= deadline
            && ZZ.lock().expect("zz").get(&deadline).is_some_and(|&old| k < old)
        {
            eprintln!("ZZLATE true deadline {deadline} settled {k}");
        }
        self.trial
            .as_ref()
            .is_none_or(|trial| trial.settled.is_some_and(|k| k < deadline))
    }
}

#[cfg(test)]
mod tests {
    use super::{MOTION_LOOKBACK, PatternDetector, Timeline};
    use crate::frame::TimeBase;
    use crate::rule_set::Interval;

    const GAP: Interval = Interval::fraction(1, 2);

    /// 400 frames at 60 frames per second, of which frame 200 is shown for `shown` frame times.
    fn with_a_long_frame(shown: i64) -> Timeline {
        let mut timeline = Timeline::new(TimeBase::new(1, 60).expect("a time base"));
        for number in 1..=400 {
            timeline.push(number + if number > 200 { shown - 1 } else { 0 });
        }
        timeline
    }

    /// A late start can take another picture as its reference than a reading from the beginning.
    /// The last start that is accepted must have renewed it before the oldest reading that counts.
    #[test]
    fn an_accepted_late_start_has_a_fresh_reference_in_every_reading_that_counts() {
        for shown in [1, 20, 31, 40, 60, 90] {
            let timeline = with_a_long_frame(shown);
            for requested in 180..=400 {
                let settled = PatternDetector::history_due(requested, &timeline) - 1;
                // Every tile has been empty for a gap by then, so the reference is at least as old.
                let Some(reference) = timeline.oldest_within(settled.max(1), GAP).checked_sub(2)
                else {
                    continue;
                };
                let oldest = timeline.oldest_within(requested, MOTION_LOOKBACK) - 1;
                let fresh = (reference + 1..oldest)
                    .any(|number| reference < timeline.oldest_within(number, MOTION_LOOKBACK));
                assert!(fresh, "frame 200 shown for {shown}, frame {requested}");
            }
        }
    }
}
