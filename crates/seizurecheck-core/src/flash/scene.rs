//! Scene changes: frames in which most pixels have a strong transition at
//! once, counted like the transitions of one pixel.
//!
//! The model is decided in
//! `docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md`,
//! which scene changes continue one another in
//! `docs/adr/0338-a-scene-change-continues-the-one-before-only-in-one-direction.md`,
//! and which slow changes count with them in
//! `docs/adr/0530-an-inversion-counts-however-long-it-takes.md`.

use super::clock::FrameNumber;
use super::counting::{Counter, RunReadings};
use super::detection::Direction;
use crate::bands::Bands;
use crate::rule_set::{AreaLimit, SceneChangeRule, StrengthLimit};

/// The scene changes of one video under one rule.
#[derive(Clone, Debug)]
pub(crate) struct SceneChanges {
    rule: SceneChangeRule,
    /// The one of the rule's strength limits that applies to the content.
    strength: StrengthLimit,
    /// The scene changes made within the lookback of the rule.
    abrupt: SceneRuns,
    /// The same scene changes together with the slow inversions, when the
    /// rule counts those.
    with_slow: Option<SlowInversions>,
}

/// Runs of scene changes, kept like the runs of a frame of one pixel.
#[derive(Clone, Debug)]
struct SceneRuns {
    /// The counter merges successive transitions of one direction, so
    /// [`Self::record`] hands it a scene change that continues the one
    /// before with that one's direction, and every other scene change with
    /// the opposite one.
    counter: Counter,
    /// The direction most of the frame took in the latest scene change,
    /// `None` for an inversion or before the first, and the direction that
    /// scene change was handed to the counter with.
    latest: Option<(Option<Direction>, Direction)>,
}

impl SceneRuns {
    fn new(run_limit: u32) -> Self {
        Self {
            counter: Counter::new(1, 1, &[run_limit], None),
            latest: None,
        }
    }

    /// Records a scene change of `direction`, `None` for an inversion, at
    /// frame `at`.
    fn record(&mut self, direction: Option<Direction>, at: FrameNumber, window_from: FrameNumber) {
        let handed_over = match self.latest {
            Some((before, handed_over)) if direction.is_some() && direction == before => {
                handed_over
            }
            Some((_, handed_over)) => handed_over.opposite(),
            None => Direction::Rising,
        };
        self.latest = Some((direction, handed_over));
        self.counter.record(
            &[Some(handed_over)],
            None,
            at,
            window_from,
            None,
            &whole_frame(),
        );
    }
}

/// The scene changes and the inversions that take longer than the lookback,
/// in one count.
#[derive(Clone, Debug)]
struct SlowInversions {
    runs: SceneRuns,
    /// The latest change of most of the frame, counted or not.
    change: Option<PictureChange>,
}

/// A change of most of the frame within the lookback.
#[derive(Clone, Copy, Debug)]
struct SceneChange {
    /// Its direction, or `None` for an inversion.
    direction: Option<Direction>,
}

/// A change of most of the frame, which can take many frames.
#[derive(Clone, Debug)]
struct PictureChange {
    /// The first frame on which it was a change of most of the frame.
    at: FrameNumber,
    /// The last frame on which it went on.
    went_on: FrameNumber,
    /// The direction in which each pixel last took part in it.
    turned: StrongTurns,
    /// Whether [`SlowInversions::runs`] holds it, or a scene change within
    /// the lookback that came later.
    counted: bool,
    /// Whether it was counted as a slow inversion and no scene change has
    /// come since.
    counted_as_slow: bool,
}

impl SlowInversions {
    /// Takes the strong transitions between turning points of frame `now`
    /// and the scene change made within the lookback at that frame, if it
    /// is one. `lookback_from` is the oldest frame of that lookback. Returns
    /// the pixels that took part when the frame holds a slow inversion.
    fn record(
        &mut self,
        turns: Option<StrongTurns>,
        abrupt: Option<SceneChange>,
        area: AreaLimit,
        frame_pixels: u64,
        now: FrameNumber,
        [lookback_from, window_from]: [FrameNumber; 2],
    ) -> Option<u64> {
        let turns = turns.filter(|turns| area.is_exceeded(turns.pixels(), frame_pixels));
        let mut slow = None;
        // Whether the change before paused for less than the lookback.
        let moving = turns.is_some()
            && self
                .change
                .as_ref()
                .is_some_and(|change| change.went_on >= lookback_from);
        if let Some(turns) = turns {
            let taking_part = turns.pixels();
            let continued = self.change.as_mut().filter(|change| {
                area.is_exceeded(change.turned.the_same_way(&turns), frame_pixels)
            });
            if let Some(change) = continued {
                change.turned.follow(&turns);
                change.went_on = now;
            } else {
                let inverts = turns.direction(area, frame_pixels).is_none()
                    && self.change.as_ref().is_some_and(|change| {
                        area.is_exceeded(change.turned.the_other_way(&turns), frame_pixels)
                    });
                if inverts
                    && let Some(before) = &self.change
                    && !before.counted
                    && before.at >= window_from
                    && before.turned.direction(area, frame_pixels).is_none()
                {
                    // Undone by this one, the change before was an inversion too.
                    self.runs.record(None, before.at, window_from);
                }
                if inverts && abrupt.is_none() {
                    self.runs.record(None, now, window_from);
                    slow = Some(taking_part);
                }
                self.change = Some(PictureChange {
                    at: now,
                    went_on: now,
                    turned: turns,
                    counted: inverts,
                    counted_as_slow: slow.is_some(),
                });
            }
        }
        if let Some(SceneChange { direction }) = abrupt {
            // A scene change in the middle of a slow change is a part of it, and
            // an inversion counts from the first frame of the slow change.
            let part_of = self.change.as_mut().filter(|_| moving);
            let (counted, at) = part_of.map_or((false, now), |change| {
                let inverts = direction.is_none()
                    && change.turned.direction(area, frame_pixels).is_none()
                    && change.at >= window_from;
                let first = !change.counted && inverts;
                (change.counted_as_slow, if first { change.at } else { now })
            });
            if let Some(change) = &mut self.change {
                change.counted = true;
                change.counted_as_slow = false;
            }
            if !counted {
                self.runs.record(direction, at, window_from);
            }
        }
        slow
    }
}

/// The pixels of a frame that have a strong transition, by direction, one
/// bit per pixel in the bands of the frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct StrongTurns {
    pub(crate) bands: Vec<BandTurns>,
}

/// The strong transitions of one band, 64 pixels to a word. Without one, a
/// band can hold no words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BandTurns {
    pub(crate) rising: Vec<u64>,
    pub(crate) falling: Vec<u64>,
}

/// The strong transitions of 64 pixels of a band. Hardly any frame has enough of them to be looked
/// at, and most blocks have none, so a frame keeps only the blocks that have one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StrongBlock {
    pub(crate) block: u32,
    pub(crate) rising: u64,
    pub(crate) falling: u64,
}

impl BandTurns {
    /// The transitions of a band of `blocks` blocks, without words where no block has one.
    fn of_blocks(blocks: usize, strong: &[StrongBlock]) -> Self {
        if strong.is_empty() {
            return Self::default();
        }
        let mut turns = Self {
            rising: vec![0; blocks],
            falling: vec![0; blocks],
        };
        for of_block in strong {
            turns.rising[of_block.block as usize] = of_block.rising;
            turns.falling[of_block.block as usize] = of_block.falling;
        }
        turns
    }

    /// The transitions of one band that are stronger than `strength`.
    fn of(
        strength: StrengthLimit,
        transitions: &[Option<Direction>],
        origins: &[u32],
        luminance: &[u32],
    ) -> Self {
        let blocks = transitions.len().div_ceil(64);
        let mut turns = Self {
            rising: vec![0; blocks],
            falling: vec![0; blocks],
        };
        for (block, ((transitions, origins), luminance)) in transitions
            .chunks(64)
            .zip(origins.chunks(64))
            .zip(luminance.chunks(64))
            .enumerate()
        {
            if transitions.iter().all(Option::is_none) {
                continue;
            }
            for (bit, ((transition, &origin), &now)) in
                transitions.iter().zip(origins).zip(luminance).enumerate()
            {
                match transition {
                    Some(Direction::Rising) if strength.is_exceeded(origin, now) => {
                        turns.rising[block] |= 1 << bit;
                    }
                    Some(Direction::Falling) if strength.is_exceeded(now, origin) => {
                        turns.falling[block] |= 1 << bit;
                    }
                    _ => {}
                }
            }
        }
        turns
    }

    /// The pixels that `count` finds in the words of both.
    fn in_both(&self, other: &Self, count: impl Fn([u64; 2], [u64; 2]) -> u64) -> u64 {
        let words = self.rising.iter().zip(&self.falling);
        words
            .zip(other.rising.iter().zip(&other.falling))
            .map(|((&rose, &fell), (&rises, &falls))| count([rose, fell], [rises, falls]))
            .sum()
    }
}

impl StrongTurns {
    /// The transitions of a frame from the blocks of each band that have one. `blocks_of` gives the
    /// number of blocks of a band.
    pub(crate) fn of_blocks(
        strong: &[Vec<StrongBlock>],
        blocks_of: impl Fn(usize) -> usize,
    ) -> Self {
        let bands = strong.iter().enumerate();
        Self {
            bands: bands
                .map(|(band, strong)| BandTurns::of_blocks(blocks_of(band), strong))
                .collect(),
        }
    }

    /// The pixels that rise and those that fall.
    fn counts(&self) -> [u64; 2] {
        let ones =
            |words: &[u64]| -> u64 { words.iter().map(|word| u64::from(word.count_ones())).sum() };
        self.bands.iter().fold([0; 2], |[rising, falling], band| {
            [rising + ones(&band.rising), falling + ones(&band.falling)]
        })
    }

    /// The pixels that take part.
    fn pixels(&self) -> u64 {
        let [rising, falling] = self.counts();
        rising + falling
    }

    fn direction(&self, area: AreaLimit, frame_pixels: u64) -> Option<Direction> {
        let [rising, falling] = self.counts();
        direction_of(area, rising, falling, frame_pixels)
    }

    /// The pixels that go the same way in both.
    fn the_same_way(&self, other: &Self) -> u64 {
        self.in_both(other, |[rose, fell], [rises, falls]| {
            u64::from(((rose & rises) | (fell & falls)).count_ones())
        })
    }

    /// The pixels that go opposite ways in the two.
    fn the_other_way(&self, other: &Self) -> u64 {
        self.in_both(other, |[rose, fell], [rises, falls]| {
            u64::from(((rose & falls) | (fell & rises)).count_ones())
        })
    }

    fn in_both(&self, other: &Self, count: impl Fn([u64; 2], [u64; 2]) -> u64 + Copy) -> u64 {
        self.bands
            .iter()
            .zip(&other.bands)
            .map(|(one, two)| one.in_both(two, count))
            .sum()
    }

    /// Gives each pixel of `next` the direction it has there and keeps the
    /// others.
    fn follow(&mut self, next: &Self) {
        for (band, next) in self.bands.iter_mut().zip(&next.bands) {
            if band.rising.is_empty() {
                band.clone_from(next);
                continue;
            }
            let words = band.rising.iter_mut().zip(&mut band.falling);
            for ((rose, fell), (rises, falls)) in words.zip(next.rising.iter().zip(&next.falling)) {
                *rose = (*rose & !falls) | rises;
                *fell = (*fell & !rises) | falls;
            }
        }
    }
}

/// The direction of a change in which `rising` and `falling` pixels take
/// part: the one whose pixels break `area` alone while those of the other do
/// not. `None` is an inversion, see
/// `docs/adr/0338-a-scene-change-continues-the-one-before-only-in-one-direction.md`.
fn direction_of(
    area: AreaLimit,
    rising: u64,
    falling: u64,
    frame_pixels: u64,
) -> Option<Direction> {
    match (
        area.is_exceeded(rising, frame_pixels),
        area.is_exceeded(falling, frame_pixels),
    ) {
        (true, false) => Some(Direction::Rising),
        (false, true) => Some(Direction::Falling),
        (true, true) | (false, false) => None,
    }
}

impl SceneChanges {
    /// No scene change yet, for content that `strength` applies to.
    pub(crate) fn new(rule: SceneChangeRule, strength: StrengthLimit) -> Self {
        Self {
            rule,
            strength,
            abrupt: SceneRuns::new(rule.run_limit),
            with_slow: rule.slow_inversions.then(|| SlowInversions {
                runs: SceneRuns::new(rule.run_limit),
                change: None,
            }),
        }
    }

    /// The strength limit applied to transitions taking part in a scene change.
    pub(crate) const fn strength(&self) -> StrengthLimit {
        self.strength
    }

    /// Counts strong rising and falling transitions in one band.
    pub(crate) fn count_band(
        strength: StrengthLimit,
        transitions: &[Option<Direction>],
        origins: &[u32],
        luminance: &[u32],
    ) -> (u64, u64) {
        let mut rising: u64 = 0;
        let mut falling: u64 = 0;
        for ((tr_blk, org_blk), lum_blk) in transitions
            .chunks(64)
            .zip(origins.chunks(64))
            .zip(luminance.chunks(64))
        {
            if tr_blk.iter().all(Option::is_none) {
                continue;
            }
            for ((transition, &origin), &luminance) in tr_blk.iter().zip(org_blk).zip(lum_blk) {
                match transition {
                    Some(Direction::Rising) if strength.is_exceeded(origin, luminance) => {
                        rising += 1;
                    }
                    Some(Direction::Falling) if strength.is_exceeded(luminance, origin) => {
                        falling += 1;
                    }
                    _ => {}
                }
            }
        }
        (rising, falling)
    }

    /// Counts strong rising and falling transitions in one band from compact 64-pixel `(rise, fall)` bitsets.
    pub(crate) fn count_band_bits(
        strength: StrengthLimit,
        rise: &[u64],
        fall: &[u64],
        origins: &[u32],
        luminance: &[u32],
    ) -> (u64, u64) {
        let mut rising: u64 = 0;
        let mut falling: u64 = 0;
        for (blk, (&rw, &fw)) in rise.iter().zip(fall).enumerate() {
            if (rw | fw) == 0 {
                continue;
            }
            let base = blk * 64;
            let mut rbits = rw;
            while rbits != 0 {
                let off = rbits.trailing_zeros() as usize;
                rbits &= rbits - 1;
                let i = base + off;
                if strength.is_exceeded(origins[i], luminance[i]) {
                    rising += 1;
                }
            }
            let mut fbits = fw;
            while fbits != 0 {
                let off = fbits.trailing_zeros() as usize;
                fbits &= fbits - 1;
                let i = base + off;
                if strength.is_exceeded(luminance[i], origins[i]) {
                    falling += 1;
                }
            }
        }
        (rising, falling)
    }

    /// The strong rising and falling transitions of a frame.
    /// `origins` holds the luminance each transition is measured from and
    /// `luminance` that of the frame. A band whose flag in `band_any` is not
    /// set has no transition.
    pub(crate) fn count_frame(
        &self,
        transitions: &[Option<Direction>],
        band_any: Option<&[bool]>,
        origins: &[u32],
        luminance: &[u32],
        bands: &Bands,
    ) -> (u64, u64) {
        let strength = self.strength;
        let jobs: Vec<_> = bands
            .of(transitions)
            .zip(bands.of(origins))
            .zip(bands.of(luminance))
            .enumerate()
            .filter_map(|(band, item)| band_any.is_none_or(|flags| flags[band]).then_some(item))
            .collect();
        bands
            .run(jobs, |((transitions, origins), luminance)| {
                Self::count_band(strength, transitions, origins, luminance)
            })
            .into_iter()
            .fold((0, 0), |(r, f), (br, bf)| (r + br, f + bf))
    }

    /// The strong transitions of a frame by pixel, from what
    /// [`Self::count_frame`] takes.
    pub(crate) fn turns_of_frame(
        &self,
        transitions: &[Option<Direction>],
        band_any: Option<&[bool]>,
        origins: &[u32],
        luminance: &[u32],
        bands: &Bands,
    ) -> StrongTurns {
        let strength = self.strength;
        let jobs: Vec<_> = bands
            .of(transitions)
            .zip(bands.of(origins))
            .zip(bands.of(luminance))
            .enumerate()
            .collect();
        StrongTurns {
            bands: bands.run(jobs, |(band, ((transitions, origins), luminance))| {
                if band_any.is_none_or(|flags| flags[band]) {
                    BandTurns::of(strength, transitions, origins, luminance)
                } else {
                    BandTurns::default()
                }
            }),
        }
    }

    /// Whether transitions on `pixels` pixels are enough of the frame for a
    /// scene change.
    pub(crate) fn is_most_of_the_frame(&self, pixels: u64, frame_pixels: u64) -> bool {
        self.rule.area.is_exceeded(pixels, frame_pixels)
    }

    /// Takes the transitions of frame `now` and returns how many pixels took
    /// part in a scene change, when the frame holds one. `lookback_from` is
    /// the oldest frame inside the lookback that ends at `now`, and
    /// `window_from` the oldest inside the counting window.
    ///
    /// `rising` and `falling` are the pixels with a transition within the
    /// lookback stronger than the rule's strength, and `turns` those with a
    /// transition as strong between turning points, or `None` when they are
    /// not enough for one. Only a rule with slow inversions reads `turns`.
    ///
    /// A scene change has a direction when the pixels of that direction
    /// alone are a scene change and those of the other are not. Otherwise
    /// it is an inversion: parts of the picture brighten while others
    /// darken, so it continues no scene change and none continues it. With the direction of its larger
    /// part, a picture with equal parts that inverts would be one run and
    /// pass at any rate, see ADR 0338.
    pub(crate) fn record(
        &mut self,
        (rising, falling): (u64, u64),
        turns: Option<StrongTurns>,
        frame_pixels: u64,
        now: FrameNumber,
        [lookback_from, window_from]: [FrameNumber; 2],
    ) -> Option<u64> {
        let area = self.rule.area;
        let abrupt = area
            .is_exceeded(rising + falling, frame_pixels)
            .then(|| SceneChange {
                direction: direction_of(area, rising, falling, frame_pixels),
            });
        if let Some(SceneChange { direction }) = abrupt {
            self.abrupt.record(direction, now, window_from);
        }
        let from = [lookback_from, window_from];
        let slow = self
            .with_slow
            .as_mut()
            .and_then(|slow| slow.record(turns, abrupt, area, frame_pixels, now, from));
        abrupt.map(|_| rising + falling).or(slow)
    }

    /// The runs that decide the rule, either of which can break it. With
    /// the slow inversions, a scene change can count from an earlier frame
    /// than without, and so leave the window earlier.
    fn runs(&self) -> impl Iterator<Item = &SceneRuns> {
        core::iter::once(&self.abrupt).chain(self.with_slow.as_ref().map(|slow| &slow.runs))
    }

    /// The admitted scene-change count, saturated at one above its limit.
    pub(crate) fn count(&self, window_from: FrameNumber) -> u32 {
        (1..=self.rule.run_limit + 1)
            .take_while(|&count| {
                self.runs().any(|runs| {
                    runs.counter
                        .flash_area_as_applied(
                            usize::try_from(count).expect("a count fits in usize"),
                            window_from,
                            &whole_frame(),
                        )
                        .pixels
                        > 0
                })
            })
            .last()
            .unwrap_or(0)
    }

    /// Whether more runs of scene changes than the rule allows began among
    /// the frames from `window_from` on, the oldest frame inside the
    /// counting window.
    pub(crate) fn are_over_the_limit(&self, window_from: FrameNumber) -> bool {
        self.are_over_the_limit_under(window_from, RunReadings::default(), false)
    }

    /// [`Self::are_over_the_limit`] under `readings`, and without the slow
    /// inversions when `abrupt_alone`.
    pub(crate) fn are_over_the_limit_under(
        &self,
        window_from: FrameNumber,
        readings: RunReadings,
        abrupt_alone: bool,
    ) -> bool {
        let limit = usize::try_from(self.rule.run_limit).expect("a count fits in usize") + 1;
        self.runs()
            .take(if abrupt_alone { 1 } else { 2 })
            .any(|runs| {
                runs.counter
                    .flash_area(limit, window_from, &whole_frame())
                    .pixels_under(readings)
                    > 0
            })
    }
}

/// The bands of the counter of scene changes, which counts the frame as a
/// whole: one ring, one pixel wide, worked on by the calling thread.
fn whole_frame() -> Bands {
    Bands::new(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule_set::NHK_JBA_2020;

    #[test]
    fn the_blocks_with_strong_turns_make_the_words_of_their_bands() {
        let of_block = |block, rising, falling| StrongBlock {
            block,
            rising,
            falling,
        };
        let strong = [
            vec![of_block(1, 5, 2), of_block(2, 0, 1 << 63)],
            vec![],
            vec![of_block(0, 1, 0)],
        ];
        // The last band has fewer rows.
        let turns = StrongTurns::of_blocks(&strong, |band| [3, 3, 1][band]);
        let band = |rising: &[u64], falling: &[u64]| BandTurns {
            rising: rising.to_vec(),
            falling: falling.to_vec(),
        };
        assert_eq!(
            turns.bands,
            [
                band(&[0, 5, 0], &[0, 2, 1 << 63]),
                BandTurns::default(),
                band(&[1], &[0]),
            ]
        );
        assert_eq!(turns.counts(), [3, 2]);
    }

    #[test]
    fn a_slow_change_before_a_later_scene_change_is_not_counted_afterwards() {
        const PIXELS: u64 = 64;
        let rule = NHK_JBA_2020
            .scene_change
            .expect("the guideline limits scene changes");
        let mut changes = SceneChanges::new(rule, rule.strength);
        let turns = |rising: u64| {
            Some(StrongTurns {
                bands: vec![BandTurns {
                    rising: vec![rising],
                    falling: vec![!rising],
                }],
            })
        };
        let half = u64::MAX >> 32;
        // A slow change of both halves, a scene change within 66 ms in which
        // too few pixels pass the strength since their turning point, and a
        // slow change back. The counter takes frames in their order, so the
        // first can't follow the second into it.
        assert_eq!(changes.record((0, 0), turns(half), PIXELS, 1, [1, 1]), None);
        assert_eq!(
            changes.record((32, 32), None, PIXELS, 5, [4, 1]),
            Some(PIXELS)
        );
        assert_eq!(
            changes.record((0, 0), turns(!half), PIXELS, 9, [8, 1]),
            Some(PIXELS)
        );
        assert_eq!(changes.count(1), 2);
    }
}
