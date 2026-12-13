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
use crate::flash::admission::{FinePatternFilter, FrameSize, Scratch};
use crate::flash::clock::FrameNumber;
use crate::flash::counting::Bounds;
use crate::flash::detection::Direction;
use crate::flash::red::ExcursionSource;
use crate::rule_set::{AreaLimit, Interval, Region};
use crate::viewing_condition::Window;
use std::collections::HashMap;
use std::ops::Range;

/// One gradual red transition captured sparsely during multi-frame batched execution.
#[derive(Clone, Copy, Debug)]
pub(super) struct SparseRedEvent {
    pub(super) pixel: usize,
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
    // One slice per pixel, most recent event first. Allocated on the first
    // coarse excursion. Zero dates mean the pixel has fewer than cap events.
    history: Vec<Event>,
    // A later event starts a new history if the preceding dates have all expired.
    newest: FrameNumber,
    stretches: Vec<Range<usize>>,
    selected: Vec<bool>,
    live: Vec<Certificate>,
    /// The buffers this count measures in, its own so that the counts
    /// advance at the same time.
    scratch: Scratch,
    pub(super) merged: bool,
    pub(super) count: u32,
    pub(super) area: Option<OverTheLimit>,
}

impl Cohorts {
    pub(super) fn new(settings: Settings) -> Self {
        Self {
            settings,
            admitted: Vec::new(),
            history: Vec::new(),
            newest: 0,
            stretches: Vec::new(),
            selected: Vec::new(),
            live: Vec::new(),
            scratch: Scratch::default(),
            merged: false,
            count: 0,
            area: None,
        }
    }

    /// Whether no pixel cohort history is live at `window_from`.
    pub(super) fn is_inactive_at(&self, window_from: FrameNumber) -> bool {
        self.newest == 0 || self.newest < window_from
    }

    /// Exact equivalent of [`Self::advance`] for [`CohortAdmission::EveryPixel`] using
    /// a sparse list of transitioning pixels sorted by pixel index.
    pub(super) fn advance_sparse(
        &mut self,
        events: &[SparseRedEvent],
        pixels: usize,
        number: FrameNumber,
        arrival: Arrival,
        frame: FrameSize,
        bands: &Bands,
    ) {
        debug_assert_eq!(self.settings.admission, CohortAdmission::EveryPixel);
        let from = arrival.window_from;
        self.live.retain(|record| record.origin >= from);
        if !events.is_empty() {
            let cap = self.settings.cap;
            if self.settings.exceeds(events.len()) {
                self.stretches.clear();
                self.newest = number;
                self.history.resize(cap * pixels, Event::default());
                for ev in events {
                    let i = ev.pixel;
                    let history = &mut self.history[i * cap..][..cap];
                    if ev.origin_frame < from {
                        history.fill(Event::default());
                        continue;
                    }
                    if history[0].date < ev.continuous_from.max(from) {
                        history.fill(Event::default());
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
                    if let Some(stretch) = self.stretches.last_mut()
                        && stretch.end == i
                        && self.history[(i - 1) * cap..i * cap]
                            == self.history[i * cap..(i + 1) * cap]
                    {
                        stretch.end += 1;
                    } else {
                        self.stretches.push(i..i + 1);
                    }
                }
                self.stretches.sort_unstable_by(|a, b| {
                    self.history[a.start * cap..][..cap].cmp(&self.history[b.start * cap..][..cap])
                });
                self.measure_groups(from, frame, bands);
            } else if self.newest >= from {
                for ev in events {
                    let i = ev.pixel;
                    self.history[i * cap..][..cap].fill(Event::default());
                }
            }
        }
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
    }

    pub(super) fn advance(
        &mut self,
        stage: &RedDetectionStage,
        number: FrameNumber,
        arrival: Arrival,
        frame: FrameSize,
        bands: &Bands,
    ) {
        let from = arrival.window_from;
        self.live.retain(|record| record.origin >= from);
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
                } else if self.newest >= from {
                    // Even the whole picture has too few events to participate
                    // on this date. Affected pixels begin afresh next time.
                    for (history, event) in self
                        .history
                        .chunks_exact_mut(self.settings.cap)
                        .zip(&stage.transitions)
                    {
                        if event.is_some() {
                            history.fill(Event::default());
                        }
                    }
                }
            } else if self.newest >= from {
                // Even the whole picture has too few raw events to participate
                // on this date. Affected pixels begin afresh next time.
                for (history, event) in self
                    .history
                    .chunks_exact_mut(self.settings.cap)
                    .zip(&stage.transitions)
                {
                    if event.is_some() {
                        history.fill(Event::default());
                    }
                }
            }
        }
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
    }

    fn record(
        &mut self,
        legs: &(impl ExcursionSource + ?Sized),
        raw: &[Option<Direction>],
        number: FrameNumber,
        arrival: Arrival,
    ) {
        let from = arrival.window_from;
        self.stretches.clear();
        let cap = self.settings.cap;
        self.newest = number;
        self.history.resize(cap * legs.len(), Event::default());
        for (i, raw_event) in raw.iter().enumerate() {
            if raw_event.is_none() {
                continue;
            }
            let history = &mut self.history[i * cap..][..cap];
            if self.admitted[i].is_none() || legs.origin_frame(i) < from {
                history.fill(Event::default());
                continue;
            }
            if history[0].date < legs.continuous_from(i).max(from) {
                history.fill(Event::default());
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

    fn measure_groups(&mut self, from: FrameNumber, frame: FrameSize, bands: &Bands) {
        let cap = self.settings.cap;
        let mut measured = HashMap::new();
        for count in 1..=cap {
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
                let area = *measured.entry((start, offset)).or_insert_with(|| {
                    self.settings.measure(
                        spans,
                        frame,
                        &mut self.selected,
                        &mut self.scratch,
                        bands,
                    )
                });
                if let Some(area) = area {
                    qualified = true;
                    // Identical measurements have the same participation count
                    // and window. Only their latest expiry can affect a report.
                    if let Some(old) = self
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

    fn exceeds(self, pixels: usize) -> bool {
        self.limit.is_exceeded(pixels as u64, self.window.pixels())
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the bounding box, the coarse tiles and the densest window are three tightening tests over the same spans and bounds"
    )]
    fn measure(
        self,
        spans: &[Range<usize>],
        frame: FrameSize,
        selected: &mut Vec<bool>,
        scratch: &mut Scratch,
        bands: &Bands,
    ) -> Option<OverTheLimit> {
        let exceeds = |pixels: u64| self.limit.is_exceeded(pixels, self.window.pixels());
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
        let mut band_counts = vec![vec![0_u32; tw]; th];
        for span in spans {
            let mut pos = span.start;
            while pos < span.end {
                let row = pos / frame.width;
                let col = pos % frame.width;
                let row_end = ((row + 1) * frame.width).min(span.end);
                let mut c = col;
                let c_end = col + (row_end - pos);
                while c < c_end {
                    let tx = c / crate::flash::window::COARSE_TILE;
                    let next_edge = ((tx + 1) * crate::flash::window::COARSE_TILE).min(c_end);
                    band_counts[row / crate::flash::window::COARSE_TILE][tx] +=
                        u32::try_from(next_edge - c).expect("fits");
                    c = next_edge;
                }
                pos = row_end;
            }
        }
        let coarse = crate::flash::window::CoarseTiles::from_band_counts(
            frame.width,
            frame.height,
            &band_counts,
        );
        if !exceeds(u64::from(
            coarse.max_window_upper_bound(self.window.width, self.window.height),
        )) {
            return None;
        }
        selected.resize(frame.width * frame.height, false);
        for span in spans {
            selected[span.clone()].fill(true);
        }
        scratch
            .set
            .fill(frame.width, frame.height, bands, |i| selected[i]);
        let (pixels, place) = scratch.set.densest_window_on(
            self.window.width,
            self.window.height,
            Some((pixels, bounds)),
            bands,
        );
        for span in spans {
            selected[span.clone()].fill(false);
        }
        let area_pixels = u64::from(pixels);
        exceeds(area_pixels).then_some(OverTheLimit {
            area_pixels,
            window: Some(place),
            bounds,
        })
    }
}
