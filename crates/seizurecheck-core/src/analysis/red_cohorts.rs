//! Red excursions with common observed origins and crossing dates, under
//! WCAG and the four broadcast rule sets. Each area measurement expires with
//! its own oldest leg. Changes elsewhere in the picture leave that
//! measurement and its pixels' histories alone.
//! See docs/adr/0280-count-synchronized-single-channel-red-excursions.md
//! for the count and its legs along one component, and
//! docs/adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md
//! for the legs between turning points of the red share, and
//! docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md
//! for the count per pixel.

use super::counting::{AdmissionRule, Arrival};
use super::spans::OverTheLimit;
use super::stages::{GradualRed, RedDetectionStage};
use crate::bands::Bands;
use crate::flash::admission::{FinePatternFilter, FrameSize, Scratch, solid_block_cover_sparse};
use crate::flash::clock::FrameNumber;
use crate::flash::counting::{Bounds, FlashArea};
use crate::flash::detection::Direction;
use crate::flash::red::ExcursionSource;
use crate::pattern::mark_bit_range;
use crate::rule_set::{AreaLimit, ISO_9241_391, ISO_UNCOUNTED_RUNS, Interval, Region};
use crate::viewing_condition::Window;
use std::collections::{HashMap, VecDeque};
use std::ops::Range;

/// One gradual red transition captured sparsely during multi-frame batched execution.
#[derive(Clone, Copy, Debug)]
pub(super) struct SparseRedEvent {
    pub(super) pixel: usize,
    pub(super) direction: Direction,
    pub(super) origin_frame: FrameNumber,
    pub(super) continuous_from: FrameNumber,
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
struct Event {
    date: FrameNumber,
    origin: FrameNumber,
}

#[derive(Clone, Copy, Debug)]
struct Certificate {
    count: usize,
    origin: FrameNumber,
    area: OverTheLimit,
}

/// ISO also counts the synchronized legs without a merge. A pixel can reach
/// the upper bound even when the last seven legs have common origins.
/// Keep one bit per pixel and crossing date rather than 130 pairs of dates.
/// See ADR 0456.
#[derive(Debug, Default)]
struct Iso {
    crossings: VecDeque<(FrameNumber, Vec<u64>)>,
    counts: Vec<u32>,
    excluded: Vec<u64>,
    plain: Option<Box<Cohorts>>,
}

impl Iso {
    fn advance(
        &mut self,
        from: FrameNumber,
        number: FrameNumber,
        pixels: usize,
        changes: impl Iterator<Item = usize>,
    ) {
        while self.crossings.front().is_some_and(|(date, _)| *date < from) {
            let (_, mask) = self.crossings.pop_front().expect("expired date");
            for (block, mut bits) in mask.into_iter().enumerate() {
                while bits != 0 {
                    let pixel = block * 64 + bits.trailing_zeros() as usize;
                    self.counts[pixel] -= 1;
                    if self.counts[pixel] < ISO_UNCOUNTED_RUNS {
                        self.excluded[block] &= !(1 << (pixel % 64));
                    }
                    bits &= bits - 1;
                }
            }
        }
        let mut mask = Vec::new();
        for pixel in changes {
            if mask.is_empty() {
                mask.resize(pixels.div_ceil(64), 0_u64);
                self.counts.resize(pixels, 0);
                self.excluded.resize(mask.len(), 0);
            }
            let bit = 1 << (pixel % 64);
            mask[pixel / 64] |= bit;
            self.counts[pixel] += 1;
            if self.counts[pixel] >= ISO_UNCOUNTED_RUNS {
                self.excluded[pixel / 64] |= bit;
            }
        }
        if !mask.is_empty() {
            self.crossings.push_back((number, mask));
        }
    }
}

/// A group keeps its own membership until the first origin expires. A pixel
/// temporarily over the upper bound can qualify again on a held frame.
/// Identical groups share the latest expiry for each length of history.
#[derive(Debug)]
struct PlainGroup {
    members: Vec<u64>,
    origins: Vec<FrameNumber>,
}

impl PlainGroup {
    fn remember(
        groups: &mut Vec<Self>,
        spans: &[Range<usize>],
        count: usize,
        origin: FrameNumber,
        pixels: usize,
        cap: usize,
    ) {
        let mut members = vec![0_u64; pixels.div_ceil(64)];
        for span in spans {
            mark_bit_range(&mut members, span.start, span.end);
        }
        if let Some(group) = groups.iter_mut().find(|group| group.members == members) {
            group.origins[count - 1] = group.origins[count - 1].max(origin);
        } else {
            let mut origins = vec![0; cap];
            origins[count - 1] = origin;
            groups.push(Self { members, origins });
        }
    }

    /// The members left after `excluded`, 64 to a word.
    fn remaining<'a>(&'a self, excluded: &'a [u64]) -> impl Iterator<Item = u64> + 'a {
        self.members
            .iter()
            .zip(excluded)
            .map(|(&members, &over)| members & !over)
    }

    /// How many members are left.
    fn count(&self, excluded: &[u64]) -> u64 {
        self.remaining(excluded)
            .map(|word| u64::from(word.count_ones()))
            .sum()
    }

    /// The area of the members left, or `None` without one.
    fn area(&self, excluded: &[u64], width: usize) -> Option<OverTheLimit> {
        let mut area = FlashArea::default();
        for (block, mut bits) in self.remaining(excluded).enumerate() {
            // The pixels of a word on one row lie between its first and its last.
            while bits != 0 {
                let first = block * 64 + bits.trailing_zeros() as usize;
                let row = first / width;
                let row_end = ((row + 1) * width - block * 64).min(64);
                let on_row = bits & (u64::MAX >> (64 - row_end));
                let last = block * 64 + on_row.ilog2() as usize;
                area.include_row(
                    row,
                    first % width,
                    last % width + 1,
                    on_row.count_ones() as usize,
                );
                bits &= !on_row;
            }
        }
        Some(OverTheLimit {
            area_pixels: area.pixels,
            bounds: area.bounds?,
            window: None,
        })
    }
}

/// Which pixels with a gradual red transition a count reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CohortAdmission {
    /// Every one, for a rule set that counts the flash area per pixel.
    EveryPixel,
    /// Those in a solid block of their direction, for WCAG's fine-pattern
    /// test.
    CoarseBlocks(FinePatternFilter),
}

impl CohortAdmission {
    /// The admission of the gradual red counts under a rule set's admission
    /// rule, or `None` where the rule set counts no gradual red change.
    pub(super) const fn of(rule: AdmissionRule) -> Option<Self> {
        match rule {
            AdmissionRule::All => Some(Self::EveryPixel),
            AdmissionRule::FinePattern(filter) => Some(Self::CoarseBlocks(filter)),
            // A synchrony gate reads no gradual red change.
            AdmissionRule::SynchronyGate { .. } => None,
        }
    }

    /// Copies the transitions it reads to `admitted` and returns whether any
    /// is left.
    fn admit(
        self,
        transitions: &[Option<Direction>],
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut Vec<Option<Direction>>,
        bands: &Bands,
    ) -> bool {
        match self {
            Self::EveryPixel => {
                admitted.clear();
                admitted.extend_from_slice(transitions);
                transitions.iter().any(Option::is_some)
            }
            Self::CoarseBlocks(filter) => {
                filter.coarse_events(transitions, frame, scratch, admitted, bands)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Settings {
    pub(super) detection: usize,
    pub(super) admission: CohortAdmission,
    pub(super) limit: AreaLimit,
    pub(super) window: Window,
    pub(super) cap: usize,
    pub(super) merge_interval: Option<Interval>,
}

#[inline]
fn blk_is_live(live_blk: &[u64], pixel: usize) -> bool {
    let blk = pixel >> 6;
    (live_blk[blk >> 6] >> (blk & 63)) & 1 != 0
}

#[inline]
fn mark_blk_live(live_blk: &mut [u64], pixel: usize) {
    let blk = pixel >> 6;
    live_blk[blk >> 6] |= 1_u64 << (blk & 63);
}

#[derive(Debug)]
pub(super) struct Cohorts {
    pub(super) settings: Settings,
    admitted: Vec<Option<Direction>>,
    sparse_bits: [Vec<u64>; 2],
    cover_bits: [Vec<u64>; 2],
    tile_counts: Vec<u32>,
    // One slice per pixel, most recent event first. Allocated on the first
    // coarse excursion. Zero dates mean the pixel has fewer than cap events.
    history: Vec<Event>,
    // 1 bit per 64-pixel block (~4 KiB for 1080p, L1D-resident). Every pixel
    // whose block bit is 0 has `history[i * cap + k].date <= history_stale_max_date`.
    history_live_blk: Vec<u64>,
    // Maximum `Event.date` that may remain in `history` inside blocks whose bit
    // in `history_live_blk` is 0.
    history_stale_max_date: FrameNumber,
    // A later event starts a new history if the preceding dates have all expired.
    newest: FrameNumber,
    stretches: Vec<Range<usize>>,
    inline_stretches: Vec<(Range<usize>, [Event; 7])>,
    selected: Vec<bool>,
    live: Vec<Certificate>,
    iso: Option<Box<Iso>>,
    plain_groups: Option<Vec<PlainGroup>>,
    /// The buffers this count measures in, its own so that the counts
    /// advance at the same time.
    scratch: Scratch,
    /// Second reusable scratch buffer for parallel Rising/Falling `solid_block_cover_sparse`
    /// inside `bands.join`, avoiding per-frame allocations.
    scratch1: Scratch,
    pub(super) merged: bool,
    pub(super) count: u32,
    pub(super) area: Option<OverTheLimit>,
}

impl Cohorts {
    pub(super) fn new(settings: Settings) -> Self {
        Self {
            settings,
            admitted: Vec::new(),
            sparse_bits: [Vec::new(), Vec::new()],
            cover_bits: [Vec::new(), Vec::new()],
            tile_counts: Vec::new(),
            history: Vec::new(),
            history_live_blk: Vec::new(),
            history_stale_max_date: 0,
            newest: 0,
            stretches: Vec::new(),
            inline_stretches: Vec::new(),
            selected: Vec::new(),
            live: Vec::new(),
            iso: None,
            plain_groups: None,
            scratch: Scratch::default(),
            scratch1: Scratch::default(),
            merged: false,
            count: 0,
            area: None,
        }
    }

    /// Fork the seven-leg history just before a return can merge. Until
    /// then both readings are identical. Keep earlier crossing dates for
    /// variable-rate sequences that accelerate late in the second.
    fn prepare_iso(
        &mut self,
        number: FrameNumber,
        arrival: Arrival,
        pixels: usize,
        total: usize,
        changes: impl Iterator<Item = usize>,
    ) -> Option<&mut Self> {
        if self.settings.merge_interval != ISO_9241_391.luminance_flash.merge_interval
            || self.settings.admission != CohortAdmission::EveryPixel
            || self.settings.limit.region != Region::WholeFrame
        {
            return None;
        }
        let iso = self.iso.get_or_insert_with(Box::default);
        iso.advance(arrival.window_from, number, pixels, changes);
        if self.newest < arrival.window_from {
            iso.plain = None;
        } else if iso.plain.is_none()
            && self.settings.exceeds(total)
            && arrival
                .merge_from
                .is_some_and(|first| number.saturating_sub(first) >= 2)
        {
            let mut plain = Self::new(Settings {
                merge_interval: None,
                ..self.settings
            });
            plain.history.clone_from(&self.history);
            plain.history_live_blk.clone_from(&self.history_live_blk);
            plain.history_stale_max_date = self.history_stale_max_date;
            plain.newest = self.newest;
            plain.plain_groups = Some(Vec::new());
            iso.plain = Some(Box::new(plain));
        }
        iso.plain.as_deref_mut()
    }

    fn finish_frame(&mut self, from: FrameNumber, width: usize) {
        self.count = 0;
        self.area = None;
        for record in &self.live {
            self.count = self
                .count
                .max(u32::try_from(record.count).expect("a rule count fits in u32"));
            if record.count == self.settings.cap {
                self.area = Some(
                    self.area
                        .map_or(record.area, |old| old.combine(record.area)),
                );
            }
        }

        let Some(iso) = &mut self.iso else { return };
        let Some(groups) = iso
            .plain
            .as_mut()
            .and_then(|plain| plain.plain_groups.as_mut())
        else {
            return;
        };
        groups.retain(|group| group.origins.iter().any(|&date| date >= from));
        let mut largest: Option<(u64, &PlainGroup)> = None;
        for group in &*groups {
            let count = group
                .origins
                .iter()
                .rposition(|&date| date >= from)
                .expect("live group")
                + 1;
            let pixels = group.count(&iso.excluded);
            if !self
                .settings
                .limit
                .is_exceeded(pixels, self.settings.window.field_pixels())
            {
                continue;
            }
            self.count = self.count.max(u32::try_from(count).expect("rule count"));
            if count == self.settings.cap && largest.is_none_or(|(most, _)| most < pixels) {
                largest = Some((pixels, group));
            }
        }
        if let Some((pixels, group)) = largest
            && self.area.is_none_or(|old| old.area_pixels < pixels)
        {
            self.area = group.area(&iso.excluded, width);
        }
    }

    /// Releases heavy per-pixel cohort buffers once Pass 1 has ended, preserving `settings`,
    /// `merged`, `count`, and `area` for `finish()`.
    pub(super) fn release_pass1_buffers(&mut self) {
        self.admitted = Vec::new();
        self.sparse_bits = [Vec::new(), Vec::new()];
        self.cover_bits = [Vec::new(), Vec::new()];
        self.tile_counts = Vec::new();
        self.history = Vec::new();
        self.history_live_blk = Vec::new();
        self.history_stale_max_date = 0;
        self.stretches = Vec::new();
        self.inline_stretches = Vec::new();
        self.selected = Vec::new();
        self.live = Vec::new();
        self.iso = None;
        self.plain_groups = None;
        self.scratch = Scratch::default();
        self.scratch1 = Scratch::default();
    }

    /// Whether no pixel cohort history is live at `window_from`.
    pub(super) fn is_inactive_at(&self, window_from: FrameNumber) -> bool {
        self.newest == 0 || self.newest < window_from
    }

    /// Whether pixel cohort history or live certificates may still be active at `window_from`.
    pub(super) fn is_active_at(&self, window_from: FrameNumber) -> bool {
        !self.is_inactive_at(window_from) || !self.live.is_empty()
    }

    /// Exact equivalent of [`Self::advance`] using a sparse list of transitioning pixels
    /// sorted by pixel index, supporting both [`CohortAdmission::EveryPixel`] and
    /// [`CohortAdmission::CoarseBlocks`].
    pub(super) fn advance_sparse(
        &mut self,
        events: &[SparseRedEvent],
        pixels: usize,
        number: FrameNumber,
        arrival: Arrival,
        frame: FrameSize,
        bands: &Bands,
    ) {
        self.advance_sparse_slices(
            core::slice::from_ref(&events),
            events.len(),
            pixels,
            number,
            arrival,
            frame,
            bands,
        );
    }

    /// Zero-copy equivalent of [`Self::advance_sparse`] over per-band slices sorted by
    /// ascending band and pixel index.
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors advance_sparse inputs without flattening per-band event slices"
    )]
    pub(super) fn advance_sparse_bands(
        &mut self,
        band_events: &[Vec<SparseRedEvent>],
        total_events: usize,
        pixels: usize,
        number: FrameNumber,
        arrival: Arrival,
        frame: FrameSize,
        bands: &Bands,
    ) {
        self.advance_sparse_slices(
            band_events,
            total_events,
            pixels,
            number,
            arrival,
            frame,
            bands,
        );
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "handles both EveryPixel and CoarseBlocks admission on sparse red events identically to dense advance"
    )]
    fn advance_sparse_slices<S: AsRef<[SparseRedEvent]>>(
        &mut self,
        slices: &[S],
        total_events: usize,
        pixels: usize,
        number: FrameNumber,
        arrival: Arrival,
        frame: FrameSize,
        bands: &Bands,
    ) {
        if let Some(plain) = self.prepare_iso(
            number,
            arrival,
            pixels,
            total_events,
            slices
                .iter()
                .flat_map(|slice| slice.as_ref().iter().map(|ev| ev.pixel)),
        ) {
            plain.advance_sparse_slices(
                slices,
                total_events,
                pixels,
                number,
                Arrival {
                    merge_from: None,
                    ..arrival
                },
                frame,
                bands,
            );
        }
        let from = arrival.window_from;
        self.live.retain(|record| record.origin >= from);
        if self.newest > 0 && self.newest < from {
            self.history_stale_max_date = self.history_stale_max_date.max(self.newest);
            self.history_live_blk.fill(0);
            self.newest = 0;
        }
        let stale_all_expired = self.history_stale_max_date < from;
        if total_events > 0 {
            let cap = self.settings.cap;
            if self.settings.exceeds(total_events) {
                // When `merge_interval.is_none()`, every qualifying cohort at this or any later
                // frame shares the exact `(number, origin_frame)` entry written today. Any origin
                // whose pixel count does not exceed `settings.limit` can never participate in a
                // qualifying cohort now or in the future, so skip coarse admission, history
                // allocation, sorting, and measurement whenever no single origin exceeds `limit`.
                const MAX_ORIGIN_BUCKETS: usize = 64;
                let span = (number.saturating_sub(from) as usize) + 1;
                let mut origin_filter = [false; MAX_ORIGIN_BUCKETS];
                let use_origin_filter =
                    self.settings.merge_interval.is_none() && span <= MAX_ORIGIN_BUCKETS;
                let mut any_origin_qualifies = true;
                if use_origin_filter {
                    let mut origin_counts = [0_u32; MAX_ORIGIN_BUCKETS];
                    let mut overflow = false;
                    'count_origins: for slice in slices {
                        for ev in slice.as_ref() {
                            if ev.origin_frame >= from {
                                let off = (ev.origin_frame - from) as usize;
                                if off < span {
                                    origin_counts[off] += 1;
                                } else {
                                    overflow = true;
                                    break 'count_origins;
                                }
                            }
                        }
                    }
                    if overflow {
                        origin_filter[..span].fill(true);
                    } else {
                        any_origin_qualifies = false;
                        for (off, &c) in origin_counts[..span].iter().enumerate() {
                            if self.settings.exceeds(c as usize) {
                                origin_filter[off] = true;
                                any_origin_qualifies = true;
                            }
                        }
                    }
                }
                let words = frame.width.div_ceil(64);
                let mut cover_has = [false; 2];
                let mut cover_rows = [(usize::MAX, 0_usize); 2];
                let record_filtered = if any_origin_qualifies {
                    match self.settings.admission {
                        CohortAdmission::EveryPixel => true,
                        CohortAdmission::CoarseBlocks(filter) if filter.block <= 1 => true,
                        CohortAdmission::CoarseBlocks(filter) => {
                            let side = filter.block;
                            let plane_len = frame.height * words;
                            let mut dir_count = [0_usize; 2];
                            for bits in &mut self.sparse_bits {
                                if bits.len() != plane_len {
                                    bits.resize(plane_len, 0);
                                }
                            }
                            for slice in slices {
                                for ev in slice.as_ref() {
                                    let d = usize::from(ev.direction == Direction::Falling);
                                    let row = ev.pixel / frame.width;
                                    let col = ev.pixel - row * frame.width;
                                    self.sparse_bits[d][row * words + (col >> 6)] |=
                                        1_u64 << (col & 63);
                                    dir_count[d] += 1;
                                    cover_rows[d].0 = cover_rows[d].0.min(row);
                                    cover_rows[d].1 = cover_rows[d].1.max(row);
                                }
                            }
                            let side_usize = side as usize;
                            let min_px = side_usize * side_usize;
                            let run_d0 = dir_count[0] >= min_px
                                && cover_rows[0].1 + 1 >= cover_rows[0].0 + side_usize;
                            let run_d1 = dir_count[1] >= min_px
                                && cover_rows[1].1 + 1 >= cover_rows[1].0 + side_usize;
                            if run_d0 && run_d1 && !bands.is_single_threaded() {
                                let [bits0, bits1] = &self.sparse_bits;
                                let [cov0, cov1] = &mut self.cover_bits;
                                let scratch0 = &mut self.scratch;
                                let scratch1 = &mut self.scratch1;
                                let (r0_0, r1_0) = cover_rows[0];
                                let (r0_1, r1_1) = cover_rows[1];
                                let (h0, h1) = bands.join(
                                    || {
                                        solid_block_cover_sparse(
                                            bits0, r0_0, r1_0, frame, side_usize, scratch0, cov0,
                                        )
                                    },
                                    || {
                                        solid_block_cover_sparse(
                                            bits1, r0_1, r1_1, frame, side_usize, scratch1, cov1,
                                        )
                                    },
                                );
                                cover_has[0] = h0;
                                cover_has[1] = h1;
                            } else {
                                for d in 0..2 {
                                    let (r0, r1) = cover_rows[d];
                                    if dir_count[d] >= min_px && r1 + 1 >= r0 + side_usize {
                                        cover_has[d] = solid_block_cover_sparse(
                                            &self.sparse_bits[d],
                                            r0,
                                            r1,
                                            frame,
                                            side_usize,
                                            &mut self.scratch,
                                            &mut self.cover_bits[d],
                                        );
                                    }
                                }
                            }
                            for d in 0..2 {
                                let (r0, r1) = cover_rows[d];
                                if dir_count[d] > 0 {
                                    self.sparse_bits[d][r0 * words..(r1 + 1) * words].fill(0);
                                }
                            }
                            let coarse = cover_has[0] || cover_has[1];
                            if !coarse {
                                false
                            } else if use_origin_filter {
                                let mut adm_counts = [0_u32; MAX_ORIGIN_BUCKETS];
                                let mut overflow = false;
                                let mut admitted_total = 0_usize;
                                for slice in slices {
                                    for ev in slice.as_ref() {
                                        let d = usize::from(ev.direction == Direction::Falling);
                                        if cover_has[d] {
                                            let row = ev.pixel / frame.width;
                                            let col = ev.pixel - row * frame.width;
                                            if (self.cover_bits[d][row * words + (col >> 6)]
                                                >> (col & 63))
                                                & 1
                                                != 0
                                            {
                                                admitted_total += 1;
                                                if ev.origin_frame >= from {
                                                    let off = (ev.origin_frame - from) as usize;
                                                    if off < span {
                                                        adm_counts[off] += 1;
                                                    } else {
                                                        overflow = true;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                if overflow {
                                    self.settings.exceeds(admitted_total)
                                } else {
                                    let mut any_adm = false;
                                    for (off, &c) in adm_counts[..span].iter().enumerate() {
                                        let ok = self.settings.exceeds(c as usize);
                                        origin_filter[off] = ok;
                                        any_adm |= ok;
                                    }
                                    any_adm
                                }
                            } else {
                                let mut admitted_count = 0_usize;
                                for slice in slices {
                                    for ev in slice.as_ref() {
                                        let d = usize::from(ev.direction == Direction::Falling);
                                        if cover_has[d] {
                                            let row = ev.pixel / frame.width;
                                            let col = ev.pixel - row * frame.width;
                                            if (self.cover_bits[d][row * words + (col >> 6)]
                                                >> (col & 63))
                                                & 1
                                                != 0
                                            {
                                                admitted_count += 1;
                                            }
                                        }
                                    }
                                }
                                self.settings.exceeds(admitted_count)
                            }
                        }
                    }
                } else {
                    false
                };
                if record_filtered {
                    let check_admitted = matches!(
                        self.settings.admission,
                        CohortAdmission::CoarseBlocks(filter) if filter.block > 1
                    );
                    let use_inline = cap <= 7;
                    self.stretches.clear();
                    self.inline_stretches.clear();
                    self.newest = number;
                    self.history.resize(cap * pixels, Event::default());
                    let blk_words = pixels.div_ceil(64).div_ceil(64);
                    if self.history_live_blk.len() < blk_words {
                        self.history_live_blk.resize(blk_words, 0);
                    }
                    if total_events >= 65_536 && slices.len() > 1 && !bands.is_single_threaded() {
                        let mut hist_rest: &mut [Event] = &mut self.history;
                        let mut base_px = 0_usize;
                        let mut jobs: Vec<(&[SparseRedEvent], usize, &mut [Event])> =
                            Vec::with_capacity(slices.len());
                        for slice in slices {
                            let evs = slice.as_ref();
                            let (Some(first), Some(last)) = (evs.first(), evs.last()) else {
                                continue;
                            };
                            let start_px = first.pixel;
                            let end_px = last.pixel + 1;
                            let (_, after_skip) =
                                hist_rest.split_at_mut((start_px - base_px) * cap);
                            let (chunk, rest) = after_skip.split_at_mut((end_px - start_px) * cap);
                            hist_rest = rest;
                            base_px = end_px;
                            jobs.push((evs, start_px, chunk));
                        }
                        let cover_bits_ref = &self.cover_bits;
                        let origin_filter_ref = &origin_filter;
                        let live_blk_ref = self.history_live_blk.as_slice();
                        let parts = bands.run(jobs, |(evs, start_px, hist_chunk)| {
                            let mut local_inline: Vec<(Range<usize>, [Event; 7])> = Vec::new();
                            let mut local_stretches: Vec<Range<usize>> = Vec::new();
                            let mut local_dirty_blks: Vec<usize> = Vec::new();
                            let mut last_dirty_blk = usize::MAX;
                            let mut local_merged = false;
                            for ev in evs {
                                let i = ev.pixel;
                                let local_i = i - start_px;
                                let history = &mut hist_chunk[local_i * cap..][..cap];
                                let origin_ok = if ev.origin_frame < from {
                                    false
                                } else if use_origin_filter {
                                    let off = (ev.origin_frame - from) as usize;
                                    off >= span || origin_filter_ref[off]
                                } else {
                                    true
                                };
                                let admitted_ok = if check_admitted {
                                    let d = usize::from(ev.direction == Direction::Falling);
                                    if cover_has[d] {
                                        let row = i / frame.width;
                                        let col = i - row * frame.width;
                                        (cover_bits_ref[d][row * words + (col >> 6)] >> (col & 63))
                                            & 1
                                            != 0
                                    } else {
                                        false
                                    }
                                } else {
                                    true
                                };
                                let was_live = !stale_all_expired || blk_is_live(live_blk_ref, i);
                                if !admitted_ok || !origin_ok {
                                    if was_live {
                                        history.fill(Event::default());
                                    }
                                    continue;
                                }
                                if !was_live || history[0].date < ev.continuous_from.max(from) {
                                    history[1..].fill(Event::default());
                                } else if history.len() >= 2
                                    && arrival
                                        .merge_from
                                        .is_some_and(|mfrom| history[1].date >= mfrom)
                                {
                                    local_merged = true;
                                    history[1] = history[0];
                                    history[2..].fill(Event::default());
                                } else {
                                    history.copy_within(..cap - 1, 1);
                                }
                                history[0] = Event {
                                    date: number,
                                    origin: ev.origin_frame,
                                };
                                let blk = i >> 6;
                                if blk != last_dirty_blk {
                                    local_dirty_blks.push(blk);
                                    last_dirty_blk = blk;
                                }
                                if use_inline {
                                    let mut key = [Event::default(); 7];
                                    key[..cap].copy_from_slice(history);
                                    if let Some((stretch, prev_key)) = local_inline.last_mut()
                                        && stretch.end == i
                                        && *prev_key == key
                                    {
                                        stretch.end += 1;
                                    } else {
                                        local_inline.push((i..i + 1, key));
                                    }
                                } else if let Some(stretch) = local_stretches.last_mut()
                                    && stretch.end == i
                                    && hist_chunk[(local_i - 1) * cap..local_i * cap]
                                        == hist_chunk[local_i * cap..(local_i + 1) * cap]
                                {
                                    stretch.end += 1;
                                } else {
                                    local_stretches.push(i..i + 1);
                                }
                            }
                            (
                                local_merged,
                                local_dirty_blks,
                                local_inline,
                                local_stretches,
                            )
                        });
                        for (local_merged, local_dirty_blks, local_inline, local_stretches) in parts
                        {
                            self.merged |= local_merged;
                            for blk in local_dirty_blks {
                                self.history_live_blk[blk >> 6] |= 1_u64 << (blk & 63);
                            }
                            if use_inline {
                                for (range, key) in local_inline {
                                    if let Some((prev, prev_key)) = self.inline_stretches.last_mut()
                                        && prev.end == range.start
                                        && *prev_key == key
                                    {
                                        prev.end = range.end;
                                    } else {
                                        self.inline_stretches.push((range, key));
                                    }
                                }
                            } else {
                                for range in local_stretches {
                                    if let Some(prev) = self.stretches.last_mut()
                                        && prev.end == range.start
                                        && self.history[(range.start - 1) * cap..range.start * cap]
                                            == self.history
                                                [range.start * cap..(range.start + 1) * cap]
                                    {
                                        prev.end = range.end;
                                    } else {
                                        self.stretches.push(range);
                                    }
                                }
                            }
                        }
                    } else {
                        for slice in slices {
                            for ev in slice.as_ref() {
                                let i = ev.pixel;
                                let history = &mut self.history[i * cap..][..cap];
                                let origin_ok = if ev.origin_frame < from {
                                    false
                                } else if use_origin_filter {
                                    let off = (ev.origin_frame - from) as usize;
                                    off >= span || origin_filter[off]
                                } else {
                                    true
                                };
                                let admitted_ok = if check_admitted {
                                    let d = usize::from(ev.direction == Direction::Falling);
                                    if cover_has[d] {
                                        let row = i / frame.width;
                                        let col = i - row * frame.width;
                                        (self.cover_bits[d][row * words + (col >> 6)] >> (col & 63))
                                            & 1
                                            != 0
                                    } else {
                                        false
                                    }
                                } else {
                                    true
                                };
                                let was_live =
                                    !stale_all_expired || blk_is_live(&self.history_live_blk, i);
                                if !admitted_ok || !origin_ok {
                                    if was_live {
                                        history.fill(Event::default());
                                    }
                                    continue;
                                }
                                if !was_live || history[0].date < ev.continuous_from.max(from) {
                                    history[1..].fill(Event::default());
                                } else if history.len() >= 2
                                    && arrival
                                        .merge_from
                                        .is_some_and(|mfrom| history[1].date >= mfrom)
                                {
                                    self.merged = true;
                                    history[1] = history[0];
                                    history[2..].fill(Event::default());
                                } else {
                                    history.copy_within(..cap - 1, 1);
                                }
                                history[0] = Event {
                                    date: number,
                                    origin: ev.origin_frame,
                                };
                                mark_blk_live(&mut self.history_live_blk, i);
                                if use_inline {
                                    let mut key = [Event::default(); 7];
                                    key[..cap].copy_from_slice(history);
                                    if let Some((stretch, prev_key)) =
                                        self.inline_stretches.last_mut()
                                        && stretch.end == i
                                        && *prev_key == key
                                    {
                                        stretch.end += 1;
                                    } else {
                                        self.inline_stretches.push((i..i + 1, key));
                                    }
                                } else if let Some(stretch) = self.stretches.last_mut()
                                    && stretch.end == i
                                    && self.history[(i - 1) * cap..i * cap]
                                        == self.history[i * cap..(i + 1) * cap]
                                {
                                    stretch.end += 1;
                                } else {
                                    self.stretches.push(i..i + 1);
                                }
                            }
                        }
                    }
                    if use_inline {
                        if self.inline_stretches.len() >= 2048 && !bands.is_single_threaded() {
                            use rayon::prelude::ParallelSliceMut as _;
                            bands.install(|| {
                                self.inline_stretches
                                    .par_sort_unstable_by(|a, b| a.1.cmp(&b.1));
                            });
                        } else {
                            self.inline_stretches.sort_unstable_by_key(|a| a.1);
                        }
                        self.stretches
                            .extend(self.inline_stretches.iter().map(|(r, _)| r.clone()));
                    } else if self.stretches.len() >= 2048 && !bands.is_single_threaded() {
                        use rayon::prelude::ParallelSliceMut as _;
                        let hist_ref = &self.history;
                        bands.install(|| {
                            self.stretches.par_sort_unstable_by(|a, b| {
                                hist_ref[a.start * cap..][..cap]
                                    .cmp(&hist_ref[b.start * cap..][..cap])
                            });
                        });
                    } else {
                        self.stretches.sort_unstable_by(|a, b| {
                            self.history[a.start * cap..][..cap]
                                .cmp(&self.history[b.start * cap..][..cap])
                        });
                    }
                    self.measure_groups(from, frame, bands);
                } else if self.newest > 0 && self.newest >= from {
                    for slice in slices {
                        for ev in slice.as_ref() {
                            let i = ev.pixel;
                            if !stale_all_expired || blk_is_live(&self.history_live_blk, i) {
                                self.history[i * cap..][..cap].fill(Event::default());
                            }
                        }
                    }
                }
            } else if self.newest > 0 && self.newest >= from {
                for slice in slices {
                    for ev in slice.as_ref() {
                        let i = ev.pixel;
                        if !stale_all_expired || blk_is_live(&self.history_live_blk, i) {
                            self.history[i * cap..][..cap].fill(Event::default());
                        }
                    }
                }
            }
        }
        self.finish_frame(from, frame.width);
    }

    pub(super) fn advance(
        &mut self,
        stage: &RedDetectionStage,
        number: FrameNumber,
        arrival: Arrival,
        frame: FrameSize,
        bands: &Bands,
    ) {
        let changes = stage
            .transitions
            .iter()
            .enumerate()
            .filter_map(|(i, d)| d.map(|_| i));
        let total = if stage.any_transition {
            stage.transition_count
        } else {
            0
        };
        if let Some(plain) = self.prepare_iso(
            number,
            arrival,
            frame.width * frame.height,
            total,
            changes.take(total),
        ) {
            plain.advance(
                stage,
                number,
                Arrival {
                    merge_from: None,
                    ..arrival
                },
                frame,
                bands,
            );
        }
        let from = arrival.window_from;
        self.live.retain(|record| record.origin >= from);
        if self.newest > 0 && self.newest < from {
            self.history_stale_max_date = self.history_stale_max_date.max(self.newest);
            self.history_live_blk.fill(0);
            self.newest = 0;
        }
        let stale_all_expired = self.history_stale_max_date < from;
        if stage.any_transition {
            if self.settings.exceeds(stage.transition_count) {
                let coarse = self.settings.admission.admit(
                    &stage.transitions,
                    frame,
                    &mut self.scratch,
                    &mut self.admitted,
                    bands,
                );
                let pixels = || self.admitted.iter().filter(|event| event.is_some()).count();
                if coarse && self.settings.exceeds(pixels()) {
                    let raw = &stage.transitions;
                    match stage
                        .gradual
                        .as_ref()
                        .expect("a stage of a gradual reading")
                    {
                        GradualRed::SingleChannel(legs) => {
                            self.record(legs.as_slice(), raw, number, arrival);
                        }
                        GradualRed::RedShare { states, .. } => {
                            self.record(states, raw, number, arrival);
                        }
                    }
                    self.measure_groups(from, frame, bands);
                } else if self.newest > 0 && self.newest >= from {
                    // Even the whole picture has too few events to participate
                    // on this date. Affected pixels begin afresh next time.
                    for (i, (history, event)) in self
                        .history
                        .chunks_exact_mut(self.settings.cap)
                        .zip(&stage.transitions)
                        .enumerate()
                    {
                        if event.is_some()
                            && (!stale_all_expired || blk_is_live(&self.history_live_blk, i))
                        {
                            history.fill(Event::default());
                        }
                    }
                }
            } else if self.newest > 0 && self.newest >= from {
                // Even the whole picture has too few raw events to participate
                // on this date. Affected pixels begin afresh next time.
                for (i, (history, event)) in self
                    .history
                    .chunks_exact_mut(self.settings.cap)
                    .zip(&stage.transitions)
                    .enumerate()
                {
                    if event.is_some()
                        && (!stale_all_expired || blk_is_live(&self.history_live_blk, i))
                    {
                        history.fill(Event::default());
                    }
                }
            }
        }
        self.finish_frame(from, frame.width);
    }

    fn record(
        &mut self,
        legs: &(impl ExcursionSource + ?Sized),
        raw: &[Option<Direction>],
        number: FrameNumber,
        arrival: Arrival,
    ) {
        let from = arrival.window_from;
        let stale_all_expired = self.history_stale_max_date < from;
        self.stretches.clear();
        let cap = self.settings.cap;
        self.newest = number;
        self.history.resize(cap * legs.len(), Event::default());
        let blk_words = legs.len().div_ceil(64).div_ceil(64);
        if self.history_live_blk.len() < blk_words {
            self.history_live_blk.resize(blk_words, 0);
        }
        for (i, raw_event) in raw.iter().enumerate() {
            if raw_event.is_none() {
                continue;
            }
            let history = &mut self.history[i * cap..][..cap];
            let was_live = !stale_all_expired || blk_is_live(&self.history_live_blk, i);
            if self.admitted[i].is_none() || legs.origin_frame(i) < from {
                if was_live {
                    history.fill(Event::default());
                }
                continue;
            }
            if !was_live || history[0].date < legs.continuous_from(i).max(from) {
                history[1..].fill(Event::default());
            } else if history.len() >= 2
                && arrival
                    .merge_from
                    .is_some_and(|from| history[1].date >= from)
            {
                // A fast return refreshes the earlier run. Only the last
                // opposing leg and this return certify a fresh alternating suffix.
                self.merged = true;
                history[1] = history[0];
                history[2..].fill(Event::default());
            } else {
                history.copy_within(..cap - 1, 1);
            }
            history[0] = Event {
                date: number,
                origin: legs.origin_frame(i),
            };
            mark_blk_live(&mut self.history_live_blk, i);
            if let Some(stretch) = self.stretches.last_mut()
                && stretch.end == i
                && self.history[(i - 1) * cap..i * cap] == self.history[i * cap..(i + 1) * cap]
            {
                stretch.end += 1;
            } else {
                self.stretches.push(i..i + 1);
            }
        }
        self.stretches.sort_unstable_by(|a, b| {
            self.history[a.start * cap..][..cap].cmp(&self.history[b.start * cap..][..cap])
        });
    }

    fn measure_groups(&mut self, from: FrameNumber, frame: FrameSize, _bands: &Bands) {
        let cap = self.settings.cap;
        let mut measured: HashMap<(usize, usize, bool), Option<OverTheLimit>> = HashMap::new();
        for count in 1..=cap {
            let need_area = count == cap;
            let prefix = |range: &Range<usize>| &self.history[range.start * cap..][..count];
            let mut offset = 0;
            let mut qualified = false;
            for spans in self.stretches.chunk_by(|a, b| prefix(a) == prefix(b)) {
                let start = offset;
                offset += spans.len();
                let origin = prefix(&spans[0])[count - 1].origin;
                if origin < from || !self.settings.exceeds(spans.iter().map(Range::len).sum()) {
                    continue;
                }
                let area = *measured
                    .entry((start, offset, need_area))
                    .or_insert_with(|| {
                        self.settings.measure(
                            spans,
                            frame,
                            need_area,
                            &mut self.tile_counts,
                            &mut self.selected,
                            &mut self.scratch,
                        )
                    });
                if let Some(area) = area {
                    qualified = true;
                    if let Some(groups) = &mut self.plain_groups {
                        PlainGroup::remember(
                            groups,
                            spans,
                            count,
                            origin,
                            frame.width * frame.height,
                            cap,
                        );
                        continue;
                    }
                    // Identical measurements have the same participation count
                    // and window. Only their latest expiry can affect a report.
                    if !need_area {
                        if let Some(old) = self.live.iter_mut().find(|old| old.count == count) {
                            old.origin = old.origin.max(origin);
                        } else {
                            self.live.push(Certificate {
                                count,
                                origin,
                                area,
                            });
                        }
                    } else if let Some(old) = self
                        .live
                        .iter_mut()
                        .find(|old| old.count == count && old.area == area)
                    {
                        old.origin = old.origin.max(origin);
                    } else {
                        self.live.push(Certificate {
                            count,
                            origin,
                            area,
                        });
                    }
                }
            }
            // Each longer history is a subset of a group at this length.
            if !qualified {
                break;
            }
        }
    }
}

impl Settings {
    /// Whether a count with these settings counts what one with `other`
    /// counts. Area limits that state the same share in other numbers, such
    /// as ITU-R's 25/100 and Ofcom's 1/4, count alike, so those rule sets
    /// share one count and its history of 7 events per pixel.
    pub(super) fn counts_like(&self, other: &Self) -> bool {
        let (mine, theirs) = (self.limit, other.limit);
        Self {
            limit: theirs,
            ..*self
        } == *other
            && mine.region == theirs.region
            && mine.comparison == theirs.comparison
            && u64::from(mine.numerator) * u64::from(theirs.denominator)
                == u64::from(theirs.numerator) * u64::from(mine.denominator)
    }

    pub(super) fn exceeds(self, pixels: usize) -> bool {
        self.limit
            .is_exceeded(pixels as u64, self.window.field_pixels())
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the bounding box, the coarse tiles and the densest window are three tightening tests over the same spans and bounds"
    )]
    fn measure(
        self,
        spans: &[Range<usize>],
        frame: FrameSize,
        need_area: bool,
        tile_counts: &mut Vec<u32>,
        selected: &mut Vec<bool>,
        scratch: &mut Scratch,
    ) -> Option<OverTheLimit> {
        let exceeds = |pixels: u32| {
            self.limit
                .is_exceeded(u64::from(pixels), self.window.field_pixels())
        };
        let mut pixels = 0;
        let mut bounds = None::<Bounds>;
        for span in spans {
            pixels += span.len() as u64;
            let first = span.start;
            let last = span.end - 1;
            let top = first / frame.width;
            let bottom = last / frame.width;
            let (left, right) = if top == bottom {
                (first % frame.width, last % frame.width + 1)
            } else {
                (0, frame.width)
            };
            let rectangle = Bounds {
                left: u32::try_from(left).expect("a frame coordinate"),
                right: u32::try_from(right).expect("a frame coordinate"),
                top: u32::try_from(top).expect("a frame coordinate"),
                bottom: u32::try_from(bottom + 1).expect("a frame coordinate"),
            };
            bounds = Some(bounds.map_or(rectangle, |old| old.union(rectangle)));
        }
        let bounds = bounds.expect("nonempty measured area");
        if self.limit.region == Region::WholeFrame {
            return Some(OverTheLimit {
                area_pixels: pixels,
                window: None,
                bounds,
            });
        }
        let width = self
            .window
            .width
            .min(u32::try_from(frame.width).expect("a frame width"));
        let height = self
            .window
            .height
            .min(u32::try_from(frame.height).expect("a frame height"));
        if bounds.right - bounds.left <= width && bounds.bottom - bounds.top <= height {
            let left = bounds.right.saturating_sub(width);
            let top = bounds.bottom.saturating_sub(height);
            let window = Bounds {
                left,
                top,
                right: left + width,
                bottom: top + height,
            };
            return Some(OverTheLimit {
                area_pixels: pixels,
                window: Some(window),
                bounds,
            });
        }
        let tw = frame.width.div_ceil(crate::flash::window::COARSE_TILE);
        let th = frame.height.div_ceil(crate::flash::window::COARSE_TILE);
        tile_counts.clear();
        tile_counts.resize(th * tw, 0);
        for span in spans {
            let mut pos = span.start;
            while pos < span.end {
                let row = pos / frame.width;
                let col = pos - row * frame.width;
                let row_end = ((row + 1) * frame.width).min(span.end);
                let mut c = col;
                let c_end = col + (row_end - pos);
                let ty_off = (row / crate::flash::window::COARSE_TILE) * tw;
                while c < c_end {
                    let tx = c / crate::flash::window::COARSE_TILE;
                    let next_edge = ((tx + 1) * crate::flash::window::COARSE_TILE).min(c_end);
                    tile_counts[ty_off + tx] += u32::try_from(next_edge - c).expect("fits");
                    c = next_edge;
                }
                pos = row_end;
            }
        }
        let coarse = crate::flash::window::CoarseTiles::from_flat_counts(
            frame.width,
            frame.height,
            tile_counts,
        );
        let (lo_b, hi_b) = coarse.max_window_bounds(self.window.width, self.window.height);
        if !exceeds(hi_b) {
            return None;
        }
        if !need_area && exceeds(lo_b) {
            return Some(OverTheLimit {
                area_pixels: u64::from(lo_b),
                window: None,
                bounds,
            });
        }
        let crop = coarse.candidate_pixels(self.window.width, self.window.height, exceeds)?;
        let c_left = crop.left as usize;
        let c_right = crop.right as usize;
        let c_top = crop.top as usize;
        let c_bottom = crop.bottom as usize;
        let crop_w = c_right - c_left;
        let crop_h = c_bottom - c_top;
        selected.clear();
        selected.resize(crop_w * crop_h, false);
        for span in spans {
            let mut pos = span.start;
            while pos < span.end {
                let row = pos / frame.width;
                if row >= c_bottom {
                    break;
                }
                let row_end = ((row + 1) * frame.width).min(span.end);
                if row >= c_top {
                    let col = pos - row * frame.width;
                    let c_end = col + (row_end - pos);
                    let x0 = col.max(c_left);
                    let x1 = c_end.min(c_right);
                    if x0 < x1 {
                        let dst_row = (row - c_top) * crop_w;
                        selected[dst_row + (x0 - c_left)..dst_row + (x1 - c_left)].fill(true);
                    }
                }
                pos = row_end;
            }
        }
        let st_bands = Bands::new(crop_w);
        scratch.set.fill(crop_w, crop_h, &st_bands, |i| selected[i]);
        if !need_area {
            return scratch
                .set
                .any_window_exceeds(
                    self.window.width,
                    self.window.height,
                    None,
                    &st_bands,
                    exceeds,
                )
                .then_some(OverTheLimit {
                    area_pixels: 0,
                    window: None,
                    bounds,
                });
        }
        let (max_px, mut place) =
            scratch
                .set
                .densest_window_on(self.window.width, self.window.height, None, &st_bands);
        place.left += crop.left;
        place.right += crop.left;
        place.top += crop.top;
        place.bottom += crop.top;
        let area_pixels = u64::from(max_px);
        exceeds(max_px).then_some(OverTheLimit {
            area_pixels,
            window: Some(place),
            bounds,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::FrameTime;
    use crate::frame::{TimeBase, Timestamp};
    use crate::rule_set::{BalanceLimit, Comparison};
    use crate::viewing_condition::StatedField;
    use core::num::NonZeroUsize;

    struct TestExcursions(Vec<(FrameNumber, FrameNumber)>);

    impl ExcursionSource for TestExcursions {
        fn len(&self) -> usize {
            self.0.len()
        }

        fn origin_frame(&self, index: usize) -> FrameNumber {
            self.0[index].0
        }

        fn continuous_from(&self, index: usize) -> FrameNumber {
            self.0[index].1
        }
    }

    fn make_arrival(
        frame: u64,
        window_from: FrameNumber,
        merge_from: Option<FrameNumber>,
    ) -> Arrival {
        Arrival {
            at: FrameTime {
                frame,
                timestamp: Timestamp {
                    pts: i64::try_from(frame).expect("frame fits i64"),
                    time_base: TimeBase::new(1, 30).unwrap(),
                },
            },
            window_from,
            merge_from,
        }
    }

    #[test]
    fn iso_excludes_only_pixels_with_130_crossings_from_a_synchronized_area() {
        // The first row changes 130 times. On the second row only the last seven
        // changes occur. They qualify together while their crossing dates match.
        let rule = ISO_9241_391.luminance_flash;
        let settings = Settings {
            detection: 0,
            admission: CohortAdmission::EveryPixel,
            limit: rule.area,
            window: Window::whole(4, 2),
            cap: 7,
            merge_interval: rule.merge_interval,
        };
        let frame = FrameSize {
            width: 4,
            height: 2,
        };
        let bands = Bands::new(4);
        for (participating, expected) in [(6, None), (7, Some(3))] {
            let mut cohorts = Cohorts::new(settings);
            for number in 2..=131_u32 {
                let count = if number >= 125 { participating } else { 4 };
                let events: Vec<_> = (0..count)
                    .map(|pixel| SparseRedEvent {
                        pixel,
                        direction: if number.is_multiple_of(2) {
                            Direction::Rising
                        } else {
                            Direction::Falling
                        },
                        origin_frame: number - 1,
                        continuous_from: 1,
                    })
                    .collect();
                let arrival =
                    make_arrival(u64::from(number), 1, Some(number.saturating_sub(2).max(1)));
                cohorts.advance_sparse(&events, 8, number, arrival, frame, &bands);
                if number == 130 {
                    assert_eq!(cohorts.area.unwrap().area_pixels, 4);
                }
            }
            // Two remaining pixels cover exactly one quarter. Three exceed it.
            assert_eq!(cohorts.area.map(|area| area.area_pixels), expected);
            if let Some(area) = cohorts.area {
                assert_eq!((area.bounds.top, area.bounds.bottom), (1, 2));
            }
            // Once the first crossing expires, the seven common legs qualify again.
            let held = make_arrival(146, 3, Some(144));
            cohorts.advance_sparse(&[], 8, 146, held, frame, &bands);
            assert_eq!(cohorts.area.unwrap().area_pixels, participating as u64);
        }
    }

    fn test_window_region() -> Region {
        Region::Window {
            width: 64,
            height: 32,
            stated: StatedField {
                width_per_distance: 1,
                height_per_distance: 1,
            },
            also_stated: &[],
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "exercises interleaved admitted, rejected, merged, and expired cohort sequences across sparse, parallel, and dense paths"
    )]
    fn history_live_blk_and_hoisted_sparse_cover_match_unmasked_bit_exact() {
        let width = 128_usize;
        let height = 64_usize;
        let pixels = width * height;
        let frame = FrameSize { width, height };
        let st_bands = Bands::new(width);
        let par_bands = Bands::with_threads(width, NonZeroUsize::new(4).unwrap()).unwrap();
        let fine_filter = FinePatternFilter {
            block: 4,
            balance_box: 8,
            balance: BalanceLimit::share(1, 3),
        };
        let configs = [
            (
                "every_pixel_no_merge",
                Settings {
                    detection: 0,
                    admission: CohortAdmission::EveryPixel,
                    limit: AreaLimit {
                        region: Region::WholeFrame,
                        numerator: 1,
                        denominator: 16,
                        comparison: Comparison::MoreThan,
                    },
                    window: Window::whole(128, 64),
                    cap: 4,
                    merge_interval: None,
                },
            ),
            (
                "every_pixel_with_merge",
                Settings {
                    detection: 0,
                    admission: CohortAdmission::EveryPixel,
                    limit: AreaLimit {
                        region: test_window_region(),
                        numerator: 1,
                        denominator: 8,
                        comparison: Comparison::OrMore,
                    },
                    window: Window::whole(64, 32),
                    cap: 5,
                    merge_interval: Some(Interval::fraction(1, 15)),
                },
            ),
            (
                "coarse_blocks_4x4",
                Settings {
                    detection: 0,
                    admission: CohortAdmission::CoarseBlocks(fine_filter),
                    limit: AreaLimit {
                        region: test_window_region(),
                        numerator: 1,
                        denominator: 8,
                        comparison: Comparison::MoreThan,
                    },
                    window: Window::whole(64, 32),
                    cap: 4,
                    merge_interval: None,
                },
            ),
        ];

        for (label, settings) in configs {
            let mut fast_sparse = Cohorts::new(settings);
            let mut unmasked_sparse = Cohorts::new(settings);
            let mut dense = Cohorts::new(settings);
            let mut par_sparse = Cohorts::new(settings);
            assert!(
                !fast_sparse.is_active_at(1),
                "{label}: fresh cohort must be inactive"
            );

            for step in 1_u32..=20 {
                let (number, from, merge_from) = match step {
                    1..=11 => (
                        step,
                        1_u32,
                        (settings.merge_interval.is_some() && step == 7).then(|| step - 2),
                    ),
                    12..=20 => (
                        step + 20,
                        step + 10,
                        (settings.merge_interval.is_some() && step == 18).then(|| step + 18),
                    ),
                    _ => unreachable!(),
                };
                let arrival = make_arrival(u64::from(number), from, merge_from);
                let mut band_events: Vec<Vec<SparseRedEvent>> = vec![Vec::new(); 4];
                let mut raw_transitions = vec![None; pixels];
                let mut legs = TestExcursions(vec![(0, 0); pixels]);

                let push_px = |band_events: &mut [Vec<SparseRedEvent>],
                               raw_transitions: &mut [Option<Direction>],
                               legs: &mut TestExcursions,
                               row: usize,
                               col: usize,
                               dir: Direction,
                               origin_frame: FrameNumber,
                               continuous_from: FrameNumber| {
                    let px = row * width + col;
                    if raw_transitions[px].is_some() {
                        return;
                    }
                    raw_transitions[px] = Some(dir);
                    legs.0[px] = (origin_frame, continuous_from);
                    band_events[row / 16].push(SparseRedEvent {
                        pixel: px,
                        direction: dir,
                        origin_frame,
                        continuous_from,
                    });
                };

                match step {
                    1 | 2 => {
                        for col in 0..40 {
                            push_px(
                                &mut band_events,
                                &mut raw_transitions,
                                &mut legs,
                                2,
                                col,
                                Direction::Rising,
                                number,
                                from,
                            );
                        }
                    }
                    3..=8 => {
                        let dir = if step % 2 == 1 {
                            Direction::Rising
                        } else {
                            Direction::Falling
                        };
                        for row in 0..24 {
                            for col in 0..48 {
                                push_px(
                                    &mut band_events,
                                    &mut raw_transitions,
                                    &mut legs,
                                    row,
                                    col,
                                    dir,
                                    number.saturating_sub(1).max(from),
                                    from,
                                );
                            }
                        }
                        for row in 32..60 {
                            for col in (0..64).step_by(2) {
                                push_px(
                                    &mut band_events,
                                    &mut raw_transitions,
                                    &mut legs,
                                    row,
                                    col + (row & 1),
                                    Direction::Falling,
                                    from.saturating_sub(1),
                                    from,
                                );
                            }
                        }
                    }
                    9 => {
                        for col in 0..20 {
                            push_px(
                                &mut band_events,
                                &mut raw_transitions,
                                &mut legs,
                                4,
                                col,
                                Direction::Rising,
                                number,
                                from,
                            );
                            push_px(
                                &mut band_events,
                                &mut raw_transitions,
                                &mut legs,
                                48,
                                col,
                                Direction::Falling,
                                number,
                                from,
                            );
                        }
                    }
                    10 | 11 => {
                        let dir = if step == 10 {
                            Direction::Rising
                        } else {
                            Direction::Falling
                        };
                        for row in 0..24 {
                            for col in 0..48 {
                                push_px(
                                    &mut band_events,
                                    &mut raw_transitions,
                                    &mut legs,
                                    row,
                                    col,
                                    dir,
                                    number,
                                    from,
                                );
                            }
                        }
                    }
                    12 => {}
                    13..=15 => {
                        let dir = if step % 2 == 1 {
                            Direction::Rising
                        } else {
                            Direction::Falling
                        };
                        for row in 32..56 {
                            for col in 0..48 {
                                push_px(
                                    &mut band_events,
                                    &mut raw_transitions,
                                    &mut legs,
                                    row,
                                    col,
                                    dir,
                                    number,
                                    from,
                                );
                            }
                        }
                        for row in 0..16 {
                            for col in (0..48).step_by(2) {
                                push_px(
                                    &mut band_events,
                                    &mut raw_transitions,
                                    &mut legs,
                                    row,
                                    col + (row & 1),
                                    Direction::Falling,
                                    from.saturating_sub(1),
                                    from,
                                );
                            }
                        }
                    }
                    16..=20 => {
                        let dir = if step % 2 == 0 {
                            Direction::Rising
                        } else {
                            Direction::Falling
                        };
                        for row in 0..24 {
                            for col in 0..48 {
                                push_px(
                                    &mut band_events,
                                    &mut raw_transitions,
                                    &mut legs,
                                    row,
                                    col,
                                    dir,
                                    number,
                                    from,
                                );
                            }
                        }
                        for row in 32..56 {
                            for col in 0..48 {
                                push_px(
                                    &mut band_events,
                                    &mut raw_transitions,
                                    &mut legs,
                                    row,
                                    col,
                                    if dir == Direction::Rising {
                                        Direction::Falling
                                    } else {
                                        Direction::Rising
                                    },
                                    number,
                                    from,
                                );
                            }
                        }
                    }
                    _ => unreachable!(),
                }

                for b in &mut band_events {
                    b.sort_unstable_by_key(|e| e.pixel);
                }
                let total_ev: usize = band_events.iter().map(Vec::len).sum();
                let flat_events: Vec<SparseRedEvent> =
                    band_events.iter().flatten().copied().collect();

                // Force unmasked reference to treat every block as live so it NEVER skips `.fill`.
                unmasked_sparse.history_stale_max_date = u32::MAX;

                fast_sparse.advance_sparse(&flat_events, pixels, number, arrival, frame, &st_bands);
                unmasked_sparse.advance_sparse(
                    &flat_events,
                    pixels,
                    number,
                    arrival,
                    frame,
                    &st_bands,
                );
                par_sparse.advance_sparse_bands(
                    &band_events,
                    total_ev,
                    pixels,
                    number,
                    arrival,
                    frame,
                    &par_bands,
                );

                // Exercise the dense `record` + `measure_groups` + rejection path identically to `advance`.
                dense.live.retain(|record| record.origin >= from);
                if dense.newest > 0 && dense.newest < from {
                    dense.history_stale_max_date = dense.history_stale_max_date.max(dense.newest);
                    dense.history_live_blk.fill(0);
                    dense.newest = 0;
                }
                let dense_stale_expired = dense.history_stale_max_date < from;
                if total_ev > 0 {
                    if dense.settings.exceeds(total_ev) {
                        let coarse = dense.settings.admission.admit(
                            &raw_transitions,
                            frame,
                            &mut dense.scratch,
                            &mut dense.admitted,
                            &st_bands,
                        );
                        let adm_px = dense.admitted.iter().filter(|e| e.is_some()).count();
                        if coarse && dense.settings.exceeds(adm_px) {
                            dense.record(&legs, &raw_transitions, number, arrival);
                            dense.measure_groups(from, frame, &st_bands);
                        } else if dense.newest > 0 && dense.newest >= from {
                            for (i, (history, event)) in dense
                                .history
                                .chunks_exact_mut(dense.settings.cap)
                                .zip(&raw_transitions)
                                .enumerate()
                            {
                                if event.is_some()
                                    && (!dense_stale_expired
                                        || blk_is_live(&dense.history_live_blk, i))
                                {
                                    history.fill(Event::default());
                                }
                            }
                        }
                    } else if dense.newest > 0 && dense.newest >= from {
                        for (i, (history, event)) in dense
                            .history
                            .chunks_exact_mut(dense.settings.cap)
                            .zip(&raw_transitions)
                            .enumerate()
                        {
                            if event.is_some()
                                && (!dense_stale_expired || blk_is_live(&dense.history_live_blk, i))
                            {
                                history.fill(Event::default());
                            }
                        }
                    }
                }
                dense.count = 0;
                dense.area = None;
                for record in &dense.live {
                    dense.count = dense
                        .count
                        .max(u32::try_from(record.count).expect("a rule count fits in u32"));
                    if record.count == dense.settings.cap {
                        dense.area = Some(
                            dense
                                .area
                                .map_or(record.area, |old| old.combine(record.area)),
                        );
                    }
                }

                assert_eq!(
                    (fast_sparse.count, fast_sparse.area, fast_sparse.merged),
                    (
                        unmasked_sparse.count,
                        unmasked_sparse.area,
                        unmasked_sparse.merged
                    ),
                    "{label} step={step}: fast_sparse vs unmasked_sparse"
                );
                assert_eq!(
                    (par_sparse.count, par_sparse.area, par_sparse.merged),
                    (
                        unmasked_sparse.count,
                        unmasked_sparse.area,
                        unmasked_sparse.merged
                    ),
                    "{label} step={step}: par_sparse vs unmasked_sparse"
                );
                assert_eq!(
                    (dense.count, dense.area, dense.merged),
                    (
                        unmasked_sparse.count,
                        unmasked_sparse.area,
                        unmasked_sparse.merged
                    ),
                    "{label} step={step}: dense vs unmasked_sparse"
                );
            }
        }
    }

    #[test]
    fn hoisted_solid_block_cover_sparse_matches_fresh_scratch_across_sides() {
        let frame = FrameSize {
            width: 130,
            height: 40,
        };
        let words = frame.width.div_ceil(64);
        let plane_len = frame.height * words;
        let mut reused = Scratch::default();
        let mut cover_reused = Vec::new();
        for &(side, min_r, max_r, fill_rect) in &[
            (
                4_usize,
                2_usize,
                18_usize,
                Some((4_usize, 12_usize, 10_usize, 20_usize)),
            ),
            (3, 0, 39, Some((10, 15, 60, 70))),
            (5, 5, 30, None),
            (4, 10, 35, Some((12, 20, 100, 115))),
            (6, 0, 39, Some((0, 8, 0, 10))),
        ] {
            let mut bits = vec![0_u64; plane_len];
            if let Some((r0, r1, c0, c1)) = fill_rect {
                for r in r0..r1 {
                    for c in c0..c1 {
                        bits[r * words + (c >> 6)] |= 1_u64 << (c & 63);
                    }
                }
            }
            // Add scattered noise outside the solid block.
            for r in min_r..=max_r {
                let c = (r * 7) % frame.width;
                bits[r * words + (c >> 6)] |= 1_u64 << (c & 63);
            }
            let mut fresh = Scratch::default();
            let mut cover_fresh = Vec::new();
            let got = solid_block_cover_sparse(
                &bits,
                min_r,
                max_r,
                frame,
                side,
                &mut reused,
                &mut cover_reused,
            );
            let want = solid_block_cover_sparse(
                &bits,
                min_r,
                max_r,
                frame,
                side,
                &mut fresh,
                &mut cover_fresh,
            );
            assert_eq!(got, want, "side={side}");
            if want {
                assert_eq!(
                    cover_reused[min_r * words..(max_r + 1) * words],
                    cover_fresh[min_r * words..(max_r + 1) * words],
                    "side={side} cover_out mismatch"
                );
            }
        }
    }
}
