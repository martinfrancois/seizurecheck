//! The red transitions each pixel made in the counting window, kept once for
//! all pixels that made the same ones.
//!
//! Pixels that turn together have the same list of dates and origins. A pixel
//! holds the number of an entry in one [`Histories`] table, 4 bytes, in place
//! of its own list. An entry is the newest transition of a list and the number
//! of the entry that holds the ones before it.
//!
//! The table knows nothing of the pixels that point into it, so several planes
//! of numbers can share one table, and [`Histories::make_room`] takes all of
//! them.
//!
//! `docs/adr/0570-pixels-that-turned-together-share-one-red-history.md` in the
//! repository has the proof that sharing and shortening the lists changes no
//! count.

use crate::flash::clock::FrameNumber;
use std::collections::VecDeque;
use std::ops::Range;

/// One red transition: the frame of its crossing and the frame it started from.
/// A pixel's next transition starts at the crossing of the one before or later.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Event {
    pub(super) date: FrameNumber,
    pub(super) origin: FrameNumber,
}

/// The number of an entry in a table. [`NO_HISTORY`] and every number below
/// the table's oldest entry stand for a pixel without a transition in the
/// window.
pub(super) type HistoryId = u32;

/// The number of a pixel without a transition. No entry ever has it.
pub(super) const NO_HISTORY: HistoryId = 0;

/// The highest number the oldest entry may have before the entries are
/// numbered again. It leaves as many numbers again for one date's new entries.
const RENUMBER_FROM: HistoryId = 1 << 31;

#[derive(Clone, Copy, Debug)]
struct Entry {
    event: Event,
    /// The entry with the transitions before this one.
    before: HistoryId,
    /// How many transitions the list has from this one on, this one included.
    /// Entries further along `before` belong to other pixels' longer lists.
    length: u32,
}

/// Every list of transitions that a pixel may still have in the window.
#[derive(Clone, Debug)]
pub(super) struct Histories {
    /// The entries in the order they were made.
    entries: Vec<Entry>,
    /// The number of the first of `entries`.
    oldest: HistoryId,
    /// The dates with entries, each with the number of its first entry.
    dates: VecDeque<(FrameNumber, HistoryId)>,
}

impl Default for Histories {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            oldest: NO_HISTORY + 1,
            dates: VecDeque::new(),
        }
    }
}

impl Histories {
    /// The number the next entry gets.
    fn next(&self) -> HistoryId {
        u32::try_from(self.entries.len())
            .ok()
            .and_then(|made| self.oldest.checked_add(made))
            .expect("one window has fewer different histories than 2^31")
    }

    fn entry(&self, id: HistoryId) -> Option<&Entry> {
        self.entries.get(id.checked_sub(self.oldest)? as usize)
    }

    /// Drops the entries of the dates before `from`. Their numbers are never
    /// given out again, so a pixel that still holds one reads as a pixel
    /// without a transition in the window.
    pub(super) fn expire(&mut self, from: FrameNumber) {
        while self.dates.front().is_some_and(|&(date, _)| date < from) {
            self.dates.pop_front();
        }
        let oldest = self
            .dates
            .front()
            .map_or_else(|| self.next(), |&(_, first)| first);
        if oldest != self.oldest {
            self.entries.drain(..(oldest - self.oldest) as usize);
            self.oldest = oldest;
        }
    }

    /// Numbers the entries from 1 again once the numbers run high, in the
    /// table and in every plane of `planes`, which must be all planes that
    /// point into this table. A number of a dropped entry becomes
    /// [`NO_HISTORY`].
    pub(super) fn make_room<'a>(&mut self, planes: impl IntoIterator<Item = &'a mut [HistoryId]>) {
        if self.oldest < RENUMBER_FROM {
            return;
        }
        // The numbers of dropped entries are at most `down`, so they become 0,
        // and the others keep their order.
        let down = self.oldest - 1;
        for id in planes.into_iter().flatten() {
            *id = id.saturating_sub(down);
        }
        for entry in &mut self.entries {
            entry.before = entry.before.saturating_sub(down);
        }
        for (_, first) in &mut self.dates {
            *first -= down;
        }
        self.oldest = 1;
    }

    /// The transitions of the list `id`, newest first, without the dropped
    /// ones.
    fn events(&self, id: HistoryId) -> impl Iterator<Item = Event> + '_ {
        let length = self.entry(id).map_or(0, |entry| entry.length) as usize;
        std::iter::successors(self.entry(id), move |entry| self.entry(entry.before))
            .take(length)
            .map(|entry| entry.event)
    }

    /// Starts the entries of the date `date`, the newest so far.
    fn start(&mut self, date: FrameNumber) {
        if self.dates.back().is_none_or(|&(newest, _)| newest != date) {
            self.dates.push_back((date, self.next()));
        }
    }

    fn push(&mut self, entry: Entry) -> HistoryId {
        let id = self.next();
        self.entries.push(entry);
        id
    }

    /// How many entries the table holds.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    /// An empty table whose next entry has the number `oldest`.
    #[cfg(test)]
    pub(super) fn starting_at(oldest: HistoryId) -> Self {
        Self {
            oldest,
            ..Self::default()
        }
    }
}

/// How a new transition joins the ones before it. Neither frame ever goes back
/// from one frame of the video to the next; [`Cohort::keep`] relies on that.
#[derive(Clone, Copy, Debug)]
pub(super) struct Joining {
    /// The oldest frame of the counting window.
    pub(super) from: FrameNumber,
    /// The oldest frame whose run a transition of the same direction merges
    /// into, for a rule set that merges.
    pub(super) merge_from: Option<FrameNumber>,
}

/// The pixels of one part of the frame whose lists became the same at the
/// newest frame.
#[derive(Clone, Copy, Debug)]
struct Group {
    /// The entry with the transitions before the newest.
    before: HistoryId,
    /// Whether only the newest of those stays, because the new transition
    /// refreshes the one before it.
    merges: bool,
    origin: FrameNumber,
    pixels: usize,
    /// How many of [`Gathered::stretches`] are its own.
    stretches: usize,
    /// One more than the place of the next group with the same `before`, or 0.
    next: u32,
}

/// The new transitions of one part of the frame, sorted into groups.
#[derive(Debug, Default)]
pub(super) struct Gathered {
    /// For each entry of the table, and first for no entry, one more than the
    /// place of the newest group that continues it, or 0.
    heads: Vec<u32>,
    groups: Vec<Group>,
    /// Pixels of one group next to each other, in the order of the pixels, each
    /// with the place of its group.
    stretches: Vec<(Range<usize>, u32)>,
    /// Whether any transition merged into an earlier one.
    pub(super) merged: bool,
}

/// One pixel's new transition.
#[derive(Clone, Copy, Debug)]
pub(super) struct Arriving {
    pub(super) pixel: usize,
    pub(super) origin: FrameNumber,
    /// The first frame of the unbroken change the transition belongs to. An
    /// earlier transition does not count with it.
    pub(super) continuous_from: FrameNumber,
    /// Whether the rule set counts the transition. One that it does not count
    /// ends the pixel's list.
    pub(super) counts: bool,
}

impl Gathered {
    fn clear(&mut self, histories: &Histories) {
        self.heads.clear();
        self.heads.resize(histories.entries.len() + 1, 0);
        self.groups.clear();
        self.stretches.clear();
        self.merged = false;
    }

    /// The place of the group that continues `before` from `origin`, a new one
    /// if there is none.
    fn group(
        &mut self,
        histories: &Histories,
        before: HistoryId,
        origin: FrameNumber,
        merges: impl FnOnce() -> bool,
    ) -> u32 {
        let head = if before == NO_HISTORY {
            0
        } else {
            (before - histories.oldest) as usize + 1
        };
        let mut next = self.heads[head];
        while next != 0 {
            let group = &self.groups[next as usize - 1];
            if group.origin == origin {
                return next - 1;
            }
            next = group.next;
        }
        let place = u32::try_from(self.groups.len()).expect("fewer groups than histories");
        self.groups.push(Group {
            before,
            merges: merges(),
            origin,
            pixels: 0,
            stretches: 0,
            next: self.heads[head],
        });
        self.heads[head] = place + 1;
        place
    }

    /// Sorts the transitions of the part of the frame that starts at pixel
    /// `first` into groups. `ids` are the part's pixels. A pixel whose
    /// transition does not count loses its list here; the others get their new
    /// one from [`Self::store`].
    pub(super) fn gather(
        &mut self,
        histories: &Histories,
        joining: Joining,
        first: usize,
        ids: &mut [HistoryId],
        arriving: impl Iterator<Item = Arriving>,
    ) {
        self.clear(histories);
        // The transition before and its group: most neighbours are alike.
        let mut like = None;
        for Arriving {
            pixel,
            origin,
            continuous_from,
            counts,
        } in arriving
        {
            let id = &mut ids[pixel - first];
            if !counts || origin < joining.from {
                if *id != NO_HISTORY {
                    *id = NO_HISTORY;
                }
                continue;
            }
            let this = (*id, origin, continuous_from);
            let place = match like {
                Some((other, place)) if other == this => place,
                _ => {
                    let continues = histories
                        .entry(*id)
                        .is_some_and(|entry| entry.event.date >= continuous_from.max(joining.from));
                    let before = if continues { *id } else { NO_HISTORY };
                    self.group(histories, before, origin, || {
                        joining.merge_from.is_some_and(|merge_from| {
                            histories
                                .events(before)
                                .nth(1)
                                .is_some_and(|event| event.date >= merge_from)
                        })
                    })
                }
            };
            like = Some((this, place));
            let group = &mut self.groups[place as usize];
            group.pixels += 1;
            self.merged |= group.merges;
            match self.stretches.last_mut() {
                Some((stretch, last)) if stretch.end == pixel && *last == place => stretch.end += 1,
                _ => {
                    group.stretches += 1;
                    self.stretches.push((pixel..pixel + 1, place));
                }
            }
        }
    }

    /// Gives the pixels of the part that starts at pixel `first` their new
    /// lists: `places` holds the group of the frame for each group of the part,
    /// and `lists` the list of each group of the frame.
    pub(super) fn store(
        &self,
        places: &[u32],
        lists: &[HistoryId],
        first: usize,
        ids: &mut [HistoryId],
    ) {
        for (stretch, place) in &self.stretches {
            ids[stretch.start - first..stretch.end - first]
                .fill(lists[places[*place as usize] as usize]);
        }
    }
}

/// The groups of the whole frame in the order of their lists, so that groups
/// with the same newest transitions follow each other.
#[derive(Debug, Default)]
pub(super) struct Cohort {
    /// The groups of all parts, each once.
    all: Gathered,
    /// For each part, the place in `all` of each of its groups.
    places: Vec<Vec<u32>>,
    /// The lists with the newest transition, `cap` places for each group, the
    /// rest of a shorter list empty.
    lists: Vec<Event>,
    /// The places of the groups in the order of their lists.
    order: Vec<u32>,
    /// How many pixels the groups before each place of `order` have, and all of
    /// them at the end.
    pixels_before: Vec<usize>,
    /// The same for the stretches of the groups in `spans`.
    spans_before: Vec<usize>,
    spans: Vec<Range<usize>>,
    /// For each place of `order`, the most transitions with which the group was
    /// part of a cohort over the area limit.
    reach: Vec<usize>,
    /// For each group of `all`, the entry its pixels point to from now on.
    ids: Vec<HistoryId>,
    cap: usize,
}

impl Cohort {
    /// Joins the groups of `parts` whose transitions have the date `date`, each
    /// with a list of at most `cap` transitions.
    pub(super) fn join(
        &mut self,
        histories: &Histories,
        parts: &[Gathered],
        date: FrameNumber,
        cap: usize,
    ) {
        self.cap = cap;
        self.all.clear(histories);
        self.places.resize_with(parts.len(), Vec::new);
        for (part, places) in parts.iter().zip(&mut self.places) {
            places.clear();
            for group in &part.groups {
                let place = self
                    .all
                    .group(histories, group.before, group.origin, || group.merges);
                places.push(place);
                let joined = &mut self.all.groups[place as usize];
                joined.pixels += group.pixels;
                joined.stretches += group.stretches;
            }
        }
        self.lists.clear();
        for group in &self.all.groups {
            let end = self.lists.len() + cap;
            self.lists.push(Event {
                date,
                origin: group.origin,
            });
            let kept = if group.merges { 1 } else { cap - 1 };
            self.lists
                .extend(histories.events(group.before).take(kept.min(cap - 1)));
            self.lists.resize(end, Event::default());
        }
        let groups = u32::try_from(self.all.groups.len()).expect("fewer groups than histories");
        self.order.clear();
        self.order.extend(0..groups);
        let lists = &self.lists;
        let list = |place: u32| &lists[place as usize * cap..][..cap];
        self.order
            .sort_unstable_by(|&a, &b| list(a).cmp(list(b)).then(a.cmp(&b)));
        self.pixels_before.clear();
        self.pixels_before.push(0);
        let mut pixels = 0;
        for &place in &self.order {
            pixels += self.all.groups[place as usize].pixels;
            self.pixels_before.push(pixels);
        }
        self.reach.clear();
        self.reach.resize(self.order.len(), 0);
    }

    /// The list of the group at `at` in the order.
    fn list(&self, at: usize) -> &[Event] {
        &self.lists[self.order[at] as usize * self.cap..][..self.cap]
    }

    /// The groups whose newest `count` transitions are the same, as ranges of
    /// places in the order.
    pub(super) fn sharing(&self, count: usize) -> impl Iterator<Item = Range<usize>> + '_ {
        let mut start = 0;
        std::iter::from_fn(move || {
            (start < self.order.len()).then(|| {
                let first = &self.list(start)[..count];
                let end = (start + 1..self.order.len())
                    .find(|&at| self.list(at)[..count] != *first)
                    .unwrap_or(self.order.len());
                let range = start..end;
                start = end;
                range
            })
        })
    }

    /// The transition at `place` of the lists of `groups`, 0 the newest.
    pub(super) fn event(&self, groups: &Range<usize>, place: usize) -> Event {
        self.list(groups.start)[place]
    }

    /// How many pixels `groups` have.
    pub(super) fn pixels(&self, groups: &Range<usize>) -> usize {
        self.pixels_before[groups.end] - self.pixels_before[groups.start]
    }

    /// Sorts the stretches of the pixels by the order of the groups, for the
    /// groups for which `wanted` holds. `parts` are the ones of [`Self::join`].
    pub(super) fn place_spans(&mut self, parts: &[Gathered], wanted: impl Fn(usize) -> bool) {
        self.spans_before.clear();
        self.spans_before.push(0);
        // Where the next stretch of each group goes, or none for its stretches.
        let mut next = vec![None; self.order.len()];
        let mut spans = 0;
        for (at, &place) in self.order.iter().enumerate() {
            if wanted(at) {
                next[place as usize] = Some(spans);
                spans += self.all.groups[place as usize].stretches;
            }
            self.spans_before.push(spans);
        }
        self.spans.clear();
        self.spans.resize(spans, 0..0);
        if spans == 0 {
            return;
        }
        for (part, places) in parts.iter().zip(&self.places) {
            for (stretch, group) in &part.stretches {
                if let Some(at) = &mut next[places[*group as usize] as usize] {
                    self.spans[*at] = stretch.clone();
                    *at += 1;
                }
            }
        }
    }

    /// The pixels of `groups`, which [`Self::place_spans`] wanted.
    pub(super) fn spans(&self, groups: &Range<usize>) -> &[Range<usize>] {
        &self.spans[self.spans_before[groups.start]..self.spans_before[groups.end]]
    }

    /// Notes that the pixels of `groups` with their newest `count` transitions
    /// were over the area limit.
    pub(super) fn reached(&mut self, groups: Range<usize>, count: usize) {
        self.reach[groups].fill(count);
    }

    /// Adds the lists of the groups to the table, each only as far as a later
    /// cohort can use it, and returns the list of each group for
    /// [`Gathered::store`], with the groups of each part.
    ///
    /// The pixels of a later cohort that reaches back over this date have the
    /// same transitions from this date back. So they were in one of today's
    /// cohorts with that many transitions, and it was over the limit as well.
    /// The transitions beyond [`Self::reached`] therefore decide no later count.
    /// Where runs merge, the newest transition and one that a later one can
    /// still refresh stay too, because they decide what the next one does.
    pub(super) fn keep(
        &mut self,
        histories: &mut Histories,
        merge_from: Option<FrameNumber>,
    ) -> (&[Vec<u32>], &[HistoryId]) {
        self.ids.clear();
        self.ids.resize(self.all.groups.len(), NO_HISTORY);
        // The entry that holds the first transitions of the list at hand, for
        // each length, once one was made.
        let mut made = vec![NO_HISTORY; self.cap + 1];
        for at in 0..self.order.len() {
            let same = if at == 0 {
                0
            } else {
                self.list(at)
                    .iter()
                    .zip(self.list(at - 1))
                    .take_while(|(a, b)| a == b)
                    .count()
            };
            made[same + 1..].fill(NO_HISTORY);
            let list = self.list(at);
            let decides_next = merge_from.map_or(0, |merge_from| {
                let can_refresh = list.get(1).is_some_and(|event| event.date >= merge_from);
                1 + usize::from(can_refresh)
            });
            let length = self.reach[at].max(decides_next);
            if length == 0 {
                continue;
            }
            if made[length] == NO_HISTORY {
                let event = list[0];
                let group = &self.all.groups[self.order[at] as usize];
                histories.start(event.date);
                made[length] = histories.push(Entry {
                    event,
                    before: group.before,
                    length: u32::try_from(length).expect("a rule count fits in u32"),
                });
            }
            self.ids[self.order[at] as usize] = made[length];
        }
        (&self.places, &self.ids)
    }
}
