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
use super::red_histories::{Arriving, Cohort, Gathered, Histories, HistoryId, Joining, NO_HISTORY};
use super::spans::OverTheLimit;
use super::stages::{GradualRed, RedDetectionStage};
use crate::bands::Bands;
use crate::flash::admission::{FinePatternFilter, FrameSize, Scratch, solid_block_cover_sparse};
use crate::flash::clock::FrameNumber;
use crate::flash::counting::{Bounds, FlashArea};
use crate::flash::detection::Direction;
use crate::flash::red::{Difference, ExcursionSource};
use crate::pattern::mark_bit_range;
use crate::rule_set::{AreaLimit, ISO_9241_391, ISO_UNCOUNTED_RUNS, Interval, Region};
use crate::viewing_condition::Window;
use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::ops::Range;

/// One gradual red transition captured sparsely during multi-frame batched execution.
///
/// A list of them starts with the transitions of the reading with breaks, in the order of the
/// pixels. Where the unbroken reading of the red share differs, [`add_differences`] puts entries
/// behind them, so the last entry of a list says whether there are any.
#[derive(Clone, Copy, Debug)]
pub(super) struct SparseRedEvent {
    /// See [`pixel_number`]. A list can hold several of these for every pixel.
    pub(super) pixel: u32,
    pub(super) direction: Direction,
    pub(super) origin_frame: FrameNumber,
    pub(super) continuous_from: FrameNumber,
    pub(super) part: Part,
}

const _: () = assert!(size_of::<SparseRedEvent>() == 16);

impl SparseRedEvent {
    #[inline]
    pub(super) fn pixel(&self) -> usize {
        self.pixel as usize
    }
}

/// A pixel's place in the frame as an event holds it.
///
/// The rule sets that measure windows refuse a frame of more than 2^32 pixels. For the others such a
/// frame needs hundreds of gigabytes of state before the first event.
#[inline]
pub(super) fn pixel_number(place: usize) -> u32 {
    u32::try_from(place).expect("a pixel number fits in 32 bits")
}

/// Which count of the red share an entry is for, see ADR 0500.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Part {
    /// The count with breaks, and the unbroken one unless a later entry has the pixel too.
    Broken,
    /// The unbroken count alone.
    Unbroken,
    /// Neither: the unbroken count has no transition at the pixel.
    Gone,
}

/// Puts what the unbroken reading changes in a band behind the transitions in `events`.
/// `first` is the first pixel of the band.
pub(super) fn add_differences(
    events: &mut Vec<SparseRedEvent>,
    first: usize,
    differences: &[Difference],
) {
    events.extend(differences.iter().map(|difference| {
        let of = difference.unbroken;
        SparseRedEvent {
            pixel: pixel_number(first + difference.pixel as usize),
            direction: of.map_or(Direction::Rising, |of| of.direction),
            origin_frame: of.map_or(0, |of| of.origin_frame),
            continuous_from: of.map_or(0, |of| of.continuous_from),
            part: if of.is_some() {
                Part::Unbroken
            } else {
                Part::Gone
            },
        }
    }));
}

/// Keeps the entries of [`add_differences`] behind the transitions, after more transitions were
/// added from place `added` on.
pub(super) fn put_differences_last(events: &mut [SparseRedEvent], added: usize) {
    if added > 0 && events[added - 1].part != Part::Broken {
        events.sort_by_key(|event| event.part != Part::Broken);
    }
}

/// The transitions of the reading with breaks in `events`, and the entries of the other one.
fn parted(events: &[SparseRedEvent]) -> (&[SparseRedEvent], &[SparseRedEvent]) {
    debug_assert!(
        events.is_sorted_by_key(|event| (event.part != Part::Broken, event.pixel())),
        "the entries that differ come after all transitions, each kind in the order of the pixels"
    );
    if events.last().is_none_or(|last| last.part == Part::Broken) {
        return (events, &[]);
    }
    events.split_at(events.partition_point(|event| event.part == Part::Broken))
}

/// The transitions of the unbroken reading.
pub(super) fn unbroken(events: &[SparseRedEvent]) -> Cow<'_, [SparseRedEvent]> {
    let (broken, others) = parted(events);
    if others.is_empty() {
        return Cow::Borrowed(broken);
    }
    let mut merged = Vec::with_capacity(events.len());
    let mut broken = broken.iter().peekable();
    for other in others {
        while let Some(event) = broken.next_if(|event| event.pixel() < other.pixel()) {
            merged.push(*event);
        }
        broken.next_if(|event| event.pixel() == other.pixel());
        if other.part == Part::Unbroken {
            merged.push(*other);
        }
    }
    merged.extend(broken);
    Cow::Owned(merged)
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
#[derive(Clone, Debug, Default)]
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
#[derive(Clone, Debug)]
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

#[derive(Debug)]
pub(super) struct Cohorts {
    pub(super) settings: Settings,
    admitted: Vec<Option<Direction>>,
    sparse_bits: [Vec<u64>; 2],
    cover_bits: [Vec<u64>; 2],
    tile_counts: Vec<u32>,
    /// The histories of the pixels, each kept once. The dates are those of the
    /// frames on which enough pixels turned for a cohort.
    histories: Histories,
    /// The entry of `histories` for each pixel. Empty until the first such
    /// frame.
    ids: Vec<HistoryId>,
    // A later event starts a new history if the preceding dates have all expired.
    newest: FrameNumber,
    /// The newest transitions of each part of the frame.
    parts: Vec<Gathered>,
    cohort: Cohort,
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
    /// The count of the unbroken reading of the red share, while it can differ from this one. See
    /// ADR 0500.
    unbroken: Option<Box<Cohorts>>,
    /// The last frame at which the transitions of the two differed.
    last_difference: FrameNumber,
}

/// What a count has counted, without its buffers.
impl Clone for Cohorts {
    fn clone(&self) -> Self {
        Self {
            histories: self.histories.clone(),
            ids: self.ids.clone(),
            newest: self.newest,
            live: self.live.clone(),
            iso: self.iso.clone(),
            plain_groups: self.plain_groups.clone(),
            merged: self.merged,
            count: self.count,
            area: self.area,
            unbroken: self.unbroken.clone(),
            last_difference: self.last_difference,
            ..Self::new(self.settings)
        }
    }
}

impl Cohorts {
    pub(super) fn new(settings: Settings) -> Self {
        Self {
            settings,
            admitted: Vec::new(),
            sparse_bits: [Vec::new(), Vec::new()],
            cover_bits: [Vec::new(), Vec::new()],
            tile_counts: Vec::new(),
            histories: Histories::default(),
            ids: Vec::new(),
            newest: 0,
            parts: Vec::new(),
            cohort: Cohort::default(),
            selected: Vec::new(),
            live: Vec::new(),
            iso: None,
            plain_groups: None,
            scratch: Scratch::default(),
            scratch1: Scratch::default(),
            merged: false,
            count: 0,
            area: None,
            unbroken: None,
            last_difference: 0,
        }
    }

    /// Whether the count also keeps the crossings without merging them.
    fn keeps_every_crossing(&self) -> bool {
        self.settings.merge_interval == ISO_9241_391.luminance_flash.merge_interval
            && self.settings.admission == CohortAdmission::EveryPixel
            && self.settings.limit.region == Region::WholeFrame
    }

    /// The count of the unbroken reading, if it has to take the newest frame. It parts from this
    /// one at the first frame where the transitions `differ`, before this one takes the frame.
    /// `totals` are the transitions of the two readings there.
    fn unbroken_count(
        &mut self,
        differ: bool,
        totals: [usize; 2],
        number: FrameNumber,
        window_from: FrameNumber,
    ) -> Option<Box<Self>> {
        if differ && self.unbroken.is_none() {
            // Where no pixel has a history and too few pixels turn to give them one, both counts
            // stay as empty as they are.
            let stays_empty = !self.is_active_at(window_from)
                && !self.keeps_every_crossing()
                && !totals.iter().any(|&total| self.settings.exceeds(total));
            if !stays_empty {
                self.unbroken = Some(Box::new(self.clone()));
            }
        }
        if differ && self.unbroken.is_some() {
            self.last_difference = number;
        }
        self.unbroken.take()
    }

    /// The larger count decides. The two are the same again once the last frame at which their
    /// transitions differed has left the window.
    fn take_larger(&mut self, unbroken: Box<Self>, window_from: FrameNumber) {
        self.count = self.count.max(unbroken.count);
        self.area = self.area.or(unbroken.area);
        self.merged |= unbroken.merged;
        if self.last_difference >= window_from {
            self.unbroken = Some(unbroken);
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
        if !self.keeps_every_crossing() {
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
            plain.histories.clone_from(&self.histories);
            plain.ids.clone_from(&self.ids);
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
        self.histories = Histories::default();
        self.ids = Vec::new();
        self.parts = Vec::new();
        self.cohort = Cohort::default();
        self.selected = Vec::new();
        self.live = Vec::new();
        self.iso = None;
        self.plain_groups = None;
        self.scratch = Scratch::default();
        self.scratch1 = Scratch::default();
        self.unbroken = None;
    }

    /// Whether no pixel cohort history is live at `window_from`.
    pub(super) fn is_inactive_at(&self, window_from: FrameNumber) -> bool {
        self.unbroken.is_none() && (self.newest == 0 || self.newest < window_from)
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
        reason = "mirrors advance_sparse inputs without flattening per-band event slices"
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
        let differ = slices
            .iter()
            .any(|slice| !parted(slice.as_ref()).1.is_empty());
        if !differ && self.unbroken.is_none() {
            self.count_sparse_slices(slices, total_events, pixels, number, arrival, frame, bands);
            return;
        }
        let events = |slices: &[&[SparseRedEvent]]| slices.iter().map(|slice| slice.len()).sum();
        let broken: Vec<_> = slices
            .iter()
            .map(|slice| parted(slice.as_ref()).0)
            .collect();
        let others: Vec<_> = slices
            .iter()
            .map(|slice| unbroken(slice.as_ref()))
            .collect();
        let others: Vec<_> = others.iter().map(AsRef::as_ref).collect();
        let totals: [usize; 2] = [events(&broken), events(&others)];
        let from = arrival.window_from;
        let count = self.unbroken_count(differ, totals, number, from);
        self.count_sparse_slices(&broken, totals[0], pixels, number, arrival, frame, bands);
        if let Some(mut count) = count {
            count.count_sparse_slices(&others, totals[1], pixels, number, arrival, frame, bands);
            self.take_larger(count, from);
        }
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "handles both EveryPixel and CoarseBlocks admission on sparse red events identically to dense advance"
    )]
    fn count_sparse_slices<S: AsRef<[SparseRedEvent]>>(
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
                .flat_map(|slice| slice.as_ref().iter().map(SparseRedEvent::pixel)),
        ) {
            plain.count_sparse_slices(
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
        self.expire(from);
        if total_events > 0 {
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
                                    let row = ev.pixel() / frame.width;
                                    let col = ev.pixel() - row * frame.width;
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
                                            let row = ev.pixel() / frame.width;
                                            let col = ev.pixel() - row * frame.width;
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
                                            let row = ev.pixel() / frame.width;
                                            let col = ev.pixel() - row * frame.width;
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
                    let cover_bits = std::mem::take(&mut self.cover_bits);
                    let counts = |ev: &SparseRedEvent| {
                        let origin_ok = !use_origin_filter || ev.origin_frame < from || {
                            let off = (ev.origin_frame - from) as usize;
                            off >= span || origin_filter[off]
                        };
                        let d = usize::from(ev.direction == Direction::Falling);
                        origin_ok
                            && (!check_admitted
                                || cover_has[d] && {
                                    let row = ev.pixel() / frame.width;
                                    let col = ev.pixel() - row * frame.width;
                                    (cover_bits[d][row * words + (col >> 6)] >> (col & 63)) & 1 != 0
                                })
                    };
                    let counts = &counts;
                    let parts: Vec<(Range<usize>, &[SparseRedEvent])> = slices
                        .iter()
                        .filter_map(|slice| {
                            let events = slice.as_ref();
                            let range = events.first()?.pixel()..events.last()?.pixel() + 1;
                            Some((range, events))
                        })
                        .collect();
                    self.record(
                        &parts,
                        |events| {
                            events.iter().map(move |ev| Arriving {
                                pixel: ev.pixel(),
                                origin: ev.origin_frame,
                                continuous_from: ev.continuous_from,
                                counts: counts(ev),
                            })
                        },
                        pixels,
                        number,
                        arrival,
                        frame,
                        (total_events >= 65_536).then_some(bands),
                    );
                    self.cover_bits = cover_bits;
                } else if self.newest > 0 {
                    self.forget(slices);
                }
            } else if self.newest > 0 {
                self.forget(slices);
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
        let differ = stage.differs_at(number);
        if !differ && self.unbroken.is_none() {
            self.count_stage(stage, number, arrival, frame, bands);
            return;
        }
        let others = stage.unbroken_events(number, frame.width);
        let total = others.iter().map(Vec::len).sum();
        let from = arrival.window_from;
        let broken = if stage.any_transition {
            stage.transition_count
        } else {
            0
        };
        let count = self.unbroken_count(differ, [broken, total], number, from);
        self.count_stage(stage, number, arrival, frame, bands);
        if let Some(mut count) = count {
            let pixels = frame.width * frame.height;
            count.count_sparse_slices(&others, total, pixels, number, arrival, frame, bands);
            self.take_larger(count, from);
        }
    }

    fn count_stage(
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
            plain.count_stage(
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
        match stage
            .gradual
            .as_ref()
            .expect("a stage of a gradual reading")
        {
            GradualRed::SingleChannel(legs) => self.advance_plane(
                legs.as_slice(),
                &stage.transitions,
                total,
                number,
                arrival,
                frame,
                bands,
            ),
            GradualRed::RedShare { states, .. } => self.advance_plane(
                states,
                &stage.transitions,
                total,
                number,
                arrival,
                frame,
                bands,
            ),
        }
    }

    /// Counts the newest frame: `raw` holds the transition of each pixel, and
    /// `total` how many there are.
    #[expect(
        clippy::too_many_arguments,
        reason = "the newest frame's transitions, dates and size, each from another stage"
    )]
    fn advance_plane(
        &mut self,
        legs: &(impl ExcursionSource + Sync + ?Sized),
        raw: &[Option<Direction>],
        total: usize,
        number: FrameNumber,
        arrival: Arrival,
        frame: FrameSize,
        bands: &Bands,
    ) {
        let from = arrival.window_from;
        self.live.retain(|record| record.origin >= from);
        self.expire(from);
        if total > 0 {
            let counts = self.settings.exceeds(total)
                && self.settings.admission.admit(
                    raw,
                    frame,
                    &mut self.scratch,
                    &mut self.admitted,
                    bands,
                )
                && self
                    .settings
                    .exceeds(self.admitted.iter().flatten().count());
            if counts {
                self.record_plane(legs, raw, number, arrival, frame);
            } else if self.newest > 0 {
                // Even the whole picture has too few transitions for a cohort
                // on this date. The pixels that have one begin afresh next time.
                self.forget_plane(raw);
            }
        }
        self.finish_frame(from, frame.width);
    }

    /// Drops what expired before `from`.
    fn expire(&mut self, from: FrameNumber) {
        self.histories.expire(from);
        if self.newest < from {
            self.newest = 0;
        }
    }

    /// The pixels of `slices` begin afresh with their next transition.
    fn forget<S: AsRef<[SparseRedEvent]>>(&mut self, slices: &[S]) {
        for event in slices.iter().flat_map(AsRef::as_ref) {
            self.ids[event.pixel()] = NO_HISTORY;
        }
    }

    /// The pixels with a transition begin afresh with their next one.
    fn forget_plane(&mut self, transitions: &[Option<Direction>]) {
        for (id, event) in self.ids.iter_mut().zip(transitions) {
            if event.is_some() {
                *id = NO_HISTORY;
            }
        }
    }

    /// Counts the admitted transitions of the whole frame.
    fn record_plane(
        &mut self,
        legs: &(impl ExcursionSource + Sync + ?Sized),
        raw: &[Option<Direction>],
        number: FrameNumber,
        arrival: Arrival,
        frame: FrameSize,
    ) {
        let admitted = std::mem::take(&mut self.admitted);
        self.record(
            &[(0..legs.len(), ())],
            |()| {
                raw.iter()
                    .zip(&admitted)
                    .enumerate()
                    .filter(|(_, (event, _))| event.is_some())
                    .map(move |(pixel, (_, admitted))| Arriving {
                        pixel,
                        origin: legs.origin_frame(pixel),
                        continuous_from: legs.continuous_from(pixel),
                        counts: admitted.is_some(),
                    })
            },
            legs.len(),
            number,
            arrival,
            frame,
            None,
        );
        self.admitted = admitted;
    }

    /// Adds the transitions of the newest frame to the histories of their
    /// pixels and measures the cohorts they form. Each of `parts` is a range of
    /// pixels, in the order of the pixels, with the events that `arriving`
    /// reads. With `bands`, the parts run side by side.
    #[expect(
        clippy::too_many_arguments,
        reason = "the newest frame's transitions, dates and size, each from another stage"
    )]
    fn record<E: Copy + Send + Sync, I: Iterator<Item = Arriving>>(
        &mut self,
        parts: &[(Range<usize>, E)],
        arriving: impl Fn(E) -> I + Sync,
        pixels: usize,
        number: FrameNumber,
        arrival: Arrival,
        frame: FrameSize,
        bands: Option<&Bands>,
    ) {
        let joining = Joining {
            from: arrival.window_from,
            merge_from: arrival.merge_from,
        };
        self.newest = number;
        self.histories.make_room([self.ids.as_mut_slice()]);
        self.ids.resize(pixels, NO_HISTORY);
        let mut gathered = std::mem::take(&mut self.parts);
        gathered.resize_with(parts.len(), Gathered::default);

        let histories = &self.histories;
        let jobs = split(&mut self.ids, parts.iter().map(|(range, _)| range))
            .into_iter()
            .zip(parts)
            .zip(&mut gathered)
            .collect();
        run(bands, jobs, |((ids, (range, events)), part)| {
            part.gather(histories, joining, range.start, ids, arriving(*events));
        });
        self.merged |= gathered.iter().any(|part| part.merged);

        let mut cohort = std::mem::take(&mut self.cohort);
        cohort.join(&self.histories, &gathered, number, self.settings.cap);
        self.measure_groups(&mut cohort, &gathered, joining.from, frame);

        let (places, lists) = cohort.keep(&mut self.histories, joining.merge_from);
        let jobs = split(&mut self.ids, parts.iter().map(|(range, _)| range))
            .into_iter()
            .zip(parts)
            .zip(gathered.iter().zip(places))
            .collect();
        run(bands, jobs, |((ids, (range, _)), (part, places))| {
            part.store(places, lists, range.start, ids);
        });
        self.cohort = cohort;
        self.parts = gathered;
    }

    fn measure_groups(
        &mut self,
        cohort: &mut Cohort,
        parts: &[Gathered],
        from: FrameNumber,
        frame: FrameSize,
    ) {
        let cap = self.settings.cap;
        // Only pixels that share the newest transition with enough others can
        // be part of a cohort.
        let mut wanted = Vec::new();
        for groups in cohort.sharing(1) {
            let exceeds = self.settings.exceeds(cohort.pixels(&groups));
            wanted.resize(groups.end, exceeds);
        }
        cohort.place_spans(parts, |at| wanted[at]);
        let mut measured: HashMap<(Range<usize>, bool), Option<OverTheLimit>> = HashMap::new();
        for count in 1..=cap {
            let need_area = count == cap;
            let mut qualified = false;
            let sharing: Vec<_> = cohort.sharing(count).collect();
            for groups in sharing {
                let origin = cohort.event(&groups, count - 1).origin;
                if origin < from || !self.settings.exceeds(cohort.pixels(&groups)) {
                    continue;
                }
                let spans = cohort.spans(&groups);
                let area = *measured
                    .entry((groups.clone(), need_area))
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
                    if let Some(remembered) = &mut self.plain_groups {
                        PlainGroup::remember(
                            remembered,
                            spans,
                            count,
                            origin,
                            frame.width * frame.height,
                            cap,
                        );
                        cohort.reached(groups, count);
                        continue;
                    }
                    cohort.reached(groups, count);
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
            // Each longer history is a subset of a group at this length, and
            // its oldest transition started no later than this one's.
            if !qualified {
                break;
            }
        }
    }
}

/// The parts of `ids` with the pixels of `ranges`, which follow each other.
fn split<'a>(
    ids: &'a mut [HistoryId],
    ranges: impl Iterator<Item = &'a Range<usize>>,
) -> Vec<&'a mut [HistoryId]> {
    let (mut rest, mut passed) = (ids, 0);
    ranges
        .map(|range| {
            let part = std::mem::take(&mut rest);
            let (part, after) = part[range.start - passed..].split_at_mut(range.len());
            (rest, passed) = (after, range.end);
            part
        })
        .collect()
}

/// Does `work` for each job, side by side on `bands` where there are any.
fn run<J: Send>(bands: Option<&Bands>, jobs: Vec<J>, work: impl Fn(J) + Sync) {
    match bands {
        Some(bands) => {
            bands.run(jobs, work);
        }
        None => jobs.into_iter().for_each(work),
    }
}

impl Settings {
    /// Whether a count with these settings counts what one with `other`
    /// counts. Area limits that state the same share in other numbers, such
    /// as ITU-R's 25/100 and Ofcom's 1/4, count alike, so those rule sets
    /// share one count and its histories.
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
    use crate::analysis::red_histories::Event;
    use crate::frame::{TimeBase, Timestamp};
    use crate::rule_set::{BalanceLimit, Comparison};
    use crate::viewing_condition::StatedField;
    use core::num::NonZeroUsize;
    use std::collections::BTreeMap;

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
                        pixel: pixel_number(pixel),
                        direction: if number.is_multiple_of(2) {
                            Direction::Rising
                        } else {
                            Direction::Falling
                        },
                        origin_frame: number - 1,
                        continuous_from: 1,
                        part: Part::Broken,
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

    /// The count with a list of transitions for each pixel, none of them shared
    /// or shortened: what [`Cohorts`] must agree with.
    struct Unshared {
        settings: Settings,
        histories: Vec<Vec<Event>>,
        /// Every cohort over the limit whose first origin is in the window, with
        /// its pixels.
        found: Vec<(Certificate, Vec<Range<usize>>)>,
        merged: bool,
    }

    impl Unshared {
        fn new(settings: Settings, pixels: usize) -> Self {
            Self {
                settings,
                histories: vec![Vec::new(); pixels],
                found: Vec::new(),
                merged: false,
            }
        }

        fn advance(
            &mut self,
            events: &[SparseRedEvent],
            number: FrameNumber,
            arrival: Arrival,
            frame: FrameSize,
        ) -> (u32, Option<OverTheLimit>, bool) {
            let from = arrival.window_from;
            let cap = self.settings.cap;
            let mut raw = vec![None; frame.width * frame.height];
            for event in events {
                raw[event.pixel()] = Some(event.direction);
            }
            let mut admitted = Vec::new();
            let coarse = self.settings.admission.admit(
                &raw,
                frame,
                &mut Scratch::default(),
                &mut admitted,
                &Bands::new(frame.width),
            ) && self.settings.exceeds(admitted.iter().flatten().count());
            for event in events {
                let history = &mut self.histories[event.pixel()];
                if !coarse || admitted[event.pixel()].is_none() || event.origin_frame < from {
                    history.clear();
                    continue;
                }
                if history
                    .first()
                    .is_some_and(|newest| newest.date < event.continuous_from.max(from))
                {
                    history.clear();
                }
                if let (Some(second), Some(merge_from)) = (history.get(1), arrival.merge_from)
                    && second.date >= merge_from
                {
                    self.merged = true;
                    history.truncate(1);
                }
                history.insert(
                    0,
                    Event {
                        date: number,
                        origin: event.origin_frame,
                    },
                );
                history.truncate(cap);
            }
            self.found.retain(|(found, _)| found.origin >= from);
            for count in 1..=cap {
                let mut cohorts = BTreeMap::<&[Event], Vec<Range<usize>>>::new();
                for event in events {
                    if let Some(newest) = self.histories[event.pixel()].get(..count) {
                        let pixels = event.pixel()..event.pixel() + 1;
                        cohorts.entry(newest).or_default().push(pixels);
                    }
                }
                for (newest, spans) in cohorts {
                    let origin = newest[count - 1].origin;
                    if origin >= from
                        && self.settings.exceeds(spans.len())
                        && let Some(area) = self.settings.measure(
                            &spans,
                            frame,
                            count == cap,
                            &mut Vec::new(),
                            &mut Vec::new(),
                            &mut Scratch::default(),
                        )
                    {
                        let found = Certificate {
                            count,
                            origin,
                            area,
                        };
                        self.found.push((found, spans));
                    }
                }
            }
            let count = self.found.iter().map(|(found, _)| found.count).max();
            let area = self
                .found
                .iter()
                .filter(|(found, _)| found.count == cap)
                .map(|(found, _)| found.area)
                .reduce(OverTheLimit::combine);
            let count = u32::try_from(count.unwrap_or(0)).unwrap();
            (count, area, self.merged)
        }
    }

    /// Random numbers from a fixed seed, by xorshift64.
    struct Random(u64);

    impl Random {
        fn below(&mut self, end: u32) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            u32::try_from((self.0 >> 32) % u64::from(end)).unwrap()
        }

        fn one_in(&mut self, n: u32) -> bool {
            self.below(n) == 0
        }
    }

    /// Settings of each kind a rule set has, on a frame of 96 by 48 pixels.
    fn kinds_of_settings() -> [(&'static str, Settings); 5] {
        let share = |region, numerator, denominator, comparison| AreaLimit {
            region,
            numerator,
            denominator,
            comparison,
        };
        let whole = share(Region::WholeFrame, 1, 16, Comparison::MoreThan);
        let window = share(test_window_region(), 1, 8, Comparison::OrMore);
        let every_pixel = Settings {
            detection: 0,
            admission: CohortAdmission::EveryPixel,
            limit: whole,
            window: Window::whole(96, 48),
            cap: 7,
            merge_interval: None,
        };
        let in_a_window = Settings {
            limit: window,
            window: Window::whole(64, 32),
            ..every_pixel
        };
        let blocks = CohortAdmission::CoarseBlocks(FinePatternFilter {
            block: 4,
            balance_box: 8,
            balance: BalanceLimit::share(1, 3),
        });
        let merge_interval = Some(Interval::fraction(1, 15));
        [
            ("seven on the whole frame", every_pixel),
            (
                "eleven on the whole frame",
                Settings {
                    cap: 11,
                    ..every_pixel
                },
            ),
            (
                "merged on the whole frame",
                Settings {
                    merge_interval,
                    ..every_pixel
                },
            ),
            (
                "merged in a window",
                Settings {
                    merge_interval,
                    cap: 5,
                    ..in_a_window
                },
            ),
            (
                "blocks in a window",
                Settings {
                    admission: blocks,
                    ..in_a_window
                },
            ),
        ]
    }

    const RANDOM_FRAME: FrameSize = FrameSize {
        width: 96,
        height: 48,
    };

    /// The transitions of frame `number`: some of `patches` turn, mostly from
    /// one origin each, and single pixels turn on their own. `crossed` holds
    /// the frame of each pixel's newest transition, and the next one starts
    /// there or later, as the excursions of `flash/red.rs` do.
    fn random_events(
        random: &mut Random,
        patches: &[[usize; 4]],
        crossed: &mut [FrameNumber],
        number: FrameNumber,
    ) -> Vec<SparseRedEvent> {
        let mut turned = BTreeMap::new();
        let direction = |random: &mut Random| {
            if random.one_in(2) {
                Direction::Rising
            } else {
                Direction::Falling
            }
        };
        for &[top, bottom, left, right] in patches {
            if random.one_in(3) {
                continue;
            }
            let way = direction(random);
            let origin = number.saturating_sub(random.below(4)).max(1);
            let broken = if random.one_in(12) { number - 1 } else { 0 };
            let ragged = random.one_in(4);
            for row in top..bottom {
                for column in left..right {
                    let origin = if ragged && random.one_in(3) {
                        number.saturating_sub(random.below(3)).max(1)
                    } else {
                        origin
                    };
                    turned.insert(row * RANDOM_FRAME.width + column, (way, origin, broken));
                }
            }
        }
        for _ in 0..random.below(400) {
            let pixel = random.below(96 * 48) as usize;
            let origin = number.saturating_sub(random.below(6)).max(1);
            turned.insert(pixel, (direction(random), origin, random.below(number)));
        }
        turned
            .into_iter()
            .map(
                |(pixel, (direction, origin, continuous_from))| SparseRedEvent {
                    pixel: pixel_number(pixel),
                    direction,
                    origin_frame: origin.max(std::mem::replace(&mut crossed[pixel], number)),
                    continuous_from,
                    part: Part::Broken,
                },
            )
            .collect()
    }

    fn random_patches(random: &mut Random) -> Vec<[usize; 4]> {
        (0..=random.below(5))
            .map(|_| {
                let top = random.below(40) as usize;
                let left = random.below(80) as usize;
                let bottom = (top + 4 + random.below(40) as usize).min(48);
                let right = (left + 4 + random.below(90) as usize).min(96);
                [top, bottom, left, right]
            })
            .collect()
    }

    /// The proof of docs/adr/0570-pixels-that-turned-together-share-one-red-history.md,
    /// tried on random transitions: the shared histories give the count, the
    /// area and the merge mark of a list for each pixel, through every way the
    /// analysis hands the transitions over. These frames are too small for
    /// their parts to be recorded side by side.
    #[test]
    fn shared_histories_count_like_a_list_for_each_pixel() {
        let frame = RANDOM_FRAME;
        let pixels = frame.width * frame.height;
        let alone = Bands::new(frame.width);
        let four = Bands::with_threads(frame.width, NonZeroUsize::new(4).unwrap()).unwrap();
        for (kind, settings) in kinds_of_settings() {
            let mut most = 0;
            for seed in 1..=24_u64 {
                let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
                let mut unshared = Unshared::new(settings, pixels);
                // The sparse way in one part, in one part per band, and the dense way.
                let mut shared = [(); 3].map(|()| Cohorts::new(settings));
                // The numbers of the entries start over in the first frames.
                shared[1].histories = Histories::starting_at((1 << 31) - 3);
                let mut patches = random_patches(&mut random);
                let mut crossed = vec![0; pixels];
                let window = 6 + random.below(20);
                let mut number = 1;
                let mut merge_from = 1;
                for _ in 0..80 {
                    // Now and then a gap that every transition falls out of.
                    number += if random.one_in(25) { window + 2 } else { 1 };
                    if random.one_in(15) {
                        patches = random_patches(&mut random);
                    }
                    let events = if random.one_in(10) {
                        Vec::new()
                    } else {
                        random_events(&mut random, &patches, &mut crossed, number)
                    };
                    let from = number.saturating_sub(window).max(1);
                    merge_from = number
                        .saturating_sub(random.below(3))
                        .max(from)
                        .max(merge_from);
                    let merge_from = settings.merge_interval.map(|_| merge_from);
                    let arrival = make_arrival(u64::from(number), from, merge_from);
                    let expected = unshared.advance(&events, number, arrival, frame);
                    most = most.max(expected.0);

                    let mut in_bands = vec![Vec::new(); 3];
                    let mut raw = vec![None; pixels];
                    let mut legs = TestExcursions(vec![(0, 0); pixels]);
                    for event in &events {
                        in_bands[event.pixel() / frame.width / 16].push(*event);
                        raw[event.pixel()] = Some(event.direction);
                        legs.0[event.pixel()] = (event.origin_frame, event.continuous_from);
                    }
                    let total = events.len();
                    let [first, second, third] = &mut shared;
                    first.advance_sparse(&events, pixels, number, arrival, frame, &alone);
                    second.advance_sparse_bands(
                        &in_bands, total, pixels, number, arrival, frame, &four,
                    );
                    third.advance_plane(&legs, &raw, total, number, arrival, frame, &alone);
                    for (way, cohorts) in shared.iter().enumerate() {
                        assert_eq!(
                            (cohorts.count, cohorts.area, cohorts.merged),
                            expected,
                            "{kind}, seed {seed}, frame {number}, way {way}"
                        );
                    }
                }
            }
            // The sequences reach the count that fails.
            assert_eq!(most as usize, settings.cap, "{kind}");
        }
    }

    /// For docs/adr/0500-red-transitions-are-counted-a-second-time-without-starting-again.md: with the
    /// entries of the unbroken reading behind the transitions, a count gives the larger
    /// result of two that each take one reading from the start.
    #[test]
    fn a_count_of_both_readings_is_the_larger_of_two_counts() {
        let frame = RANDOM_FRAME;
        let pixels = frame.width * frame.height;
        let bands = Bands::new(frame.width);
        for (kind, settings) in kinds_of_settings() {
            let mut unbroken_decides = 0;
            for seed in 1..=24_u64 {
                let mut random = Random(seed.wrapping_mul(0xd1b5_4a32_d192_ed03));
                let mut both = Cohorts::new(settings);
                let mut apart = [(); 2].map(|()| Cohorts::new(settings));
                let patches = random_patches(&mut random);
                let mut crossed = vec![0; pixels];
                let window = 6 + random.below(20);
                let mut merge_from = 1;
                for number in 2..=160 {
                    let events = random_events(&mut random, &patches, &mut crossed, number);
                    let from = number.saturating_sub(window).max(1);
                    merge_from = number
                        .saturating_sub(random.below(3))
                        .max(from)
                        .max(merge_from);
                    let merge_from = settings.merge_interval.map(|_| merge_from);
                    let arrival = make_arrival(u64::from(number), from, merge_from);
                    // Stretches with differences and without take turns, so that the second count
                    // starts and ends.
                    let differs = number / 30 % 2 == 1 && !random.one_in(3);
                    let (top, left) = (random.below(30) as usize, random.below(60) as usize);
                    let is_other = |pixel: usize| {
                        differs
                            && (top..top + 18).contains(&(pixel / frame.width))
                            && (left..left + 36).contains(&(pixel % frame.width))
                    };
                    // In the rectangle the reading with breaks loses its transitions, or starts
                    // its sequence again at them.
                    let lost = random.one_in(2);
                    let of_broken: Vec<_> = events
                        .iter()
                        .filter(|event| !(lost && is_other(event.pixel())))
                        .map(|event| SparseRedEvent {
                            continuous_from: if is_other(event.pixel()) {
                                number - 1
                            } else {
                                event.continuous_from
                            },
                            ..*event
                        })
                        .collect();
                    let mut listed = of_broken.clone();
                    listed.extend(events.iter().filter(|event| is_other(event.pixel())).map(
                        |event| SparseRedEvent {
                            part: Part::Unbroken,
                            ..*event
                        },
                    ));
                    both.advance_sparse(&listed, pixels, number, arrival, frame, &bands);
                    for (count, events) in apart.iter_mut().zip([&of_broken, &events]) {
                        count.advance_sparse(events, pixels, number, arrival, frame, &bands);
                    }
                    let [broken, unbroken] = &apart;
                    assert_eq!(
                        both.count,
                        broken.count.max(unbroken.count),
                        "{kind}, seed {seed}, frame {number}"
                    );
                    assert_eq!(
                        (both.area, both.merged),
                        (
                            broken.area.or(unbroken.area),
                            broken.merged || unbroken.merged
                        ),
                        "{kind}, seed {seed}, frame {number}"
                    );
                    unbroken_decides += u32::from(unbroken.count > broken.count);
                }
            }
            assert!(unbroken_decides > 0, "{kind}");
        }
    }

    /// A merge mark stays, and random transitions set it for both readings within a few frames.
    /// Here the reading with breaks has no transition.
    #[test]
    fn a_merge_under_the_unbroken_reading_alone_is_marked() {
        let frame = RANDOM_FRAME;
        let pixels = frame.width * frame.height;
        let bands = Bands::new(frame.width);
        for (kind, settings) in kinds_of_settings() {
            let merges = settings.merge_interval.is_some();
            let mut both = Cohorts::new(settings);
            let mut unbroken = Cohorts::new(settings);
            for number in 2..=9 {
                let events = |part| -> Vec<_> {
                    (0..pixels)
                        .map(|pixel| SparseRedEvent {
                            pixel: pixel_number(pixel),
                            direction: if number % 2 == 0 {
                                Direction::Falling
                            } else {
                                Direction::Rising
                            },
                            origin_frame: number - 1,
                            continuous_from: 0,
                            part,
                        })
                        .collect()
                };
                let merge_from = merges.then_some((number - 2).max(1));
                let arrival = make_arrival(u64::from(number), 1, merge_from);
                for (count, part) in [(&mut both, Part::Unbroken), (&mut unbroken, Part::Broken)] {
                    count.advance_sparse(&events(part), pixels, number, arrival, frame, &bands);
                }
                assert_eq!(
                    (both.count, both.area, both.merged),
                    (unbroken.count, unbroken.area, unbroken.merged),
                    "{kind}, frame {number}"
                );
            }
            assert_eq!(both.merged, merges, "{kind}");
        }
    }

    /// [`shared_histories_count_like_a_list_for_each_pixel`] on frames with 65,536 transitions and
    /// more, whose parts are recorded side by side. Each pixel of the random frames becomes a square
    /// of `SIDE` by `SIDE` pixels, so the lists of the small frame still give the expected count, and
    /// its area once scaled.
    #[test]
    fn shared_histories_gathered_on_four_threads_count_like_lists() {
        const SIDE: usize = 5;
        let small = RANDOM_FRAME;
        let large = FrameSize {
            width: small.width * SIDE,
            height: small.height * SIDE,
        };
        let pixels = large.width * large.height;
        let four = Bands::with_threads(large.width, NonZeroUsize::new(4).unwrap()).unwrap();
        // The kinds whose area limit is a share of the whole frame, which scales.
        for (kind, settings) in &kinds_of_settings()[..3] {
            let (mut most, mut side_by_side) = (0, 0);
            for seed in 1..=6_u64 {
                let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
                let mut unshared = Unshared::new(*settings, small.width * small.height);
                let mut shared = Cohorts::new(Settings {
                    window: Window::whole(480, 240),
                    ..*settings
                });
                // The smaller patches give parts of the whole frame histories of their own.
                let mut patches = vec![[0, small.height, 0, small.width]];
                patches.extend(random_patches(&mut random));
                let mut crossed = vec![0; small.width * small.height];
                let window = 6 + random.below(20);
                let mut merge_from = 1;
                for number in 2..=60 {
                    let events = random_events(&mut random, &patches, &mut crossed, number);
                    let from = number.saturating_sub(window).max(1);
                    merge_from = number
                        .saturating_sub(random.below(3))
                        .max(from)
                        .max(merge_from);
                    let merge_from = settings.merge_interval.map(|_| merge_from);
                    let arrival = make_arrival(u64::from(number), from, merge_from);
                    let (count, area, merged) = unshared.advance(&events, number, arrival, small);
                    most = most.max(count);

                    let mut in_bands = vec![Vec::new(); large.height / 16];
                    for (row, band) in (0..large.height).map(|row| (row, row / 16)) {
                        let first = row / SIDE * small.width;
                        let on_row = first..first + small.width;
                        for event in events
                            .iter()
                            .filter(|event| on_row.contains(&event.pixel()))
                        {
                            let left = row * large.width + (event.pixel() - first) * SIDE;
                            in_bands[band].extend((left..left + SIDE).map(|pixel| {
                                SparseRedEvent {
                                    pixel: pixel_number(pixel),
                                    ..*event
                                }
                            }));
                        }
                    }
                    let total = events.len() * SIDE * SIDE;
                    side_by_side += u32::from(total >= 65_536);
                    shared.advance_sparse_bands(
                        &in_bands, total, pixels, number, arrival, large, &four,
                    );
                    let scale = u32::try_from(SIDE).unwrap();
                    let area = area.map(|area| OverTheLimit {
                        area_pixels: area.area_pixels * u64::from(scale * scale),
                        bounds: Bounds {
                            left: area.bounds.left * scale,
                            top: area.bounds.top * scale,
                            right: area.bounds.right * scale,
                            bottom: area.bounds.bottom * scale,
                        },
                        window: area.window,
                    });
                    assert_eq!(
                        (shared.count, shared.area, shared.merged),
                        (count, area, merged),
                        "{kind}, seed {seed}, frame {number}"
                    );
                }
            }
            assert_eq!(most as usize, settings.cap, "{kind}");
            assert!(side_by_side > 100, "{kind}: {side_by_side} frames");
        }
    }

    /// ISO 9241-391 also counts without the merge and leaves out the pixels
    /// with 130 or more transitions. That second count starts from a copy of
    /// the shared histories.
    #[test]
    fn shared_histories_count_like_lists_under_both_iso_readings() {
        let rule = ISO_9241_391.luminance_flash;
        let settings = Settings {
            detection: 0,
            admission: CohortAdmission::EveryPixel,
            limit: rule.area,
            window: Window::whole(96, 48),
            cap: 7,
            merge_interval: rule.merge_interval,
        };
        let frame = RANDOM_FRAME;
        let pixels = frame.width * frame.height;
        let bands = Bands::new(frame.width);
        let window = 144;
        let (mut reached, mut left_out, mut only_plain) = (0, false, false);
        for seed in 1..=6_u64 {
            let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let mut merging = Unshared::new(settings, pixels);
            let mut plain = Unshared::new(
                Settings {
                    merge_interval: None,
                    ..settings
                },
                pixels,
            );
            let mut crossings = vec![VecDeque::new(); pixels];
            let mut cohorts = Cohorts::new(settings);
            let mut patches = random_patches(&mut random);
            // One patch that turns on every frame reaches the upper bound.
            patches.push([0, 48, 0, 40]);
            let mut crossed = vec![0; pixels];
            let mut number = 1;
            for step in 0..400 {
                number += if step == 330 { window + 2 } else { 1 };
                let mut events = random_events(&mut random, &patches[..1], &mut crossed, number);
                events.retain(|event| event.pixel() % 96 >= 40);
                if step < 250 {
                    events.extend((0..pixels).filter(|pixel| pixel % 96 < 40).map(|pixel| {
                        SparseRedEvent {
                            pixel: pixel_number(pixel),
                            direction: Direction::Rising,
                            origin_frame: number - 1,
                            continuous_from: 1,
                            part: Part::Broken,
                        }
                    }));
                    events.sort_unstable_by_key(SparseRedEvent::pixel);
                }
                let from = number.saturating_sub(window - 1).max(1);
                let merge_from = Some(number.saturating_sub(2).max(1));
                let arrival = make_arrival(u64::from(number), from, merge_from);
                for event in &events {
                    crossings[event.pixel()].push_back(number);
                }
                for dates in &mut crossings {
                    while dates.front().is_some_and(|&date| date < from) {
                        dates.pop_front();
                    }
                }
                let (mut count, area, merged) = merging.advance(&events, number, arrival, frame);
                let mut most = area.map_or(0, |area| area.area_pixels);
                let no_merge = Arrival {
                    merge_from: None,
                    ..arrival
                };
                plain.advance(&events, number, no_merge, frame);
                for (found, spans) in &plain.found {
                    let all = spans.iter().map(Range::len).sum::<usize>();
                    let left = spans
                        .iter()
                        .flat_map(Clone::clone)
                        .filter(|&pixel| crossings[pixel].len() < 130)
                        .count();
                    left_out |= left < all;
                    if settings.exceeds(left) {
                        count = count.max(u32::try_from(found.count).unwrap());
                        if found.count == 7 {
                            only_plain |= area.is_none();
                            most = most.max(left as u64);
                        }
                    }
                }
                cohorts.advance_sparse(&events, pixels, number, arrival, frame, &bands);
                let got = cohorts.area.map_or(0, |area| area.area_pixels);
                assert_eq!(
                    (cohorts.count, got, cohorts.merged),
                    (count, most, merged),
                    "seed {seed}, frame {number}"
                );
                reached = reached.max(count);
            }
        }
        assert_eq!((reached, left_out, only_plain), (7, true, true));
    }

    /// One 4-byte number per pixel holds the history of a picture that turns
    /// as a whole, and the table has one entry per date.
    #[test]
    fn pixels_that_turn_together_hold_one_history() {
        let frame = FrameSize {
            width: 256,
            height: 256,
        };
        let pixels = frame.width * frame.height;
        let bands = Bands::with_threads(frame.width, NonZeroUsize::new(4).unwrap()).unwrap();
        let (_, settings) = kinds_of_settings()[0];
        let mut cohorts = Cohorts::new(settings);
        for number in 2..=60 {
            // Above 65,536 transitions the parts of the frame run side by side.
            let events: Vec<Vec<_>> = (0..16)
                .map(|band| {
                    (band * 4096..(band + 1) * 4096)
                        .map(|pixel| SparseRedEvent {
                            pixel: pixel_number(pixel),
                            direction: Direction::Rising,
                            origin_frame: number - 1,
                            continuous_from: 1,
                            part: Part::Broken,
                        })
                        .collect()
                })
                .collect();
            let from = number.saturating_sub(29).max(1);
            let arrival = make_arrival(u64::from(number), from, None);
            cohorts.advance_sparse_bands(&events, pixels, pixels, number, arrival, frame, &bands);
        }
        assert_eq!(cohorts.count, 7);
        assert_eq!(size_of_val(cohorts.ids.as_slice()), 4 * pixels);
        assert_eq!(cohorts.histories.len(), 30);
        assert!(cohorts.ids.iter().all(|id| *id == cohorts.ids[0]));
    }

    /// Transitions that no cohort can use leave nothing in the table, however
    /// many different histories they would make.
    #[test]
    fn histories_too_rare_for_a_cohort_take_no_entry() {
        let frame = RANDOM_FRAME;
        let pixels = frame.width * frame.height;
        let bands = Bands::new(frame.width);
        let (_, settings) = kinds_of_settings()[0];
        let mut cohorts = Cohorts::new(settings);
        for number in 100..160 {
            let events: Vec<_> = (0..pixels)
                .map(|pixel| SparseRedEvent {
                    pixel: pixel_number(pixel),
                    direction: Direction::Rising,
                    // Fewer than one pixel in 16 has any one of these.
                    origin_frame: number - u32::try_from(pixel % 29).unwrap(),
                    continuous_from: 1,
                    part: Part::Broken,
                })
                .collect();
            let arrival = make_arrival(u64::from(number), number - 29, None);
            cohorts.advance_sparse(&events, pixels, number, arrival, frame, &bands);
            assert_eq!(cohorts.count, 0);
            assert_eq!(cohorts.histories.len(), 0);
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
