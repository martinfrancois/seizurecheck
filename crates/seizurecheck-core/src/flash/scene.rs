//! Scene changes: frames in which most pixels have a strong transition at
//! once, counted like the transitions of one pixel.
//!
//! The model is decided in
//! `docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md`,
//! and which scene changes continue one another in
//! `docs/adr/0338-a-scene-change-continues-the-one-before-only-in-one-direction.md`.

use super::clock::FrameNumber;
use super::counting::{Counter, RunReadings};
use super::detection::Direction;
use crate::bands::Bands;
use crate::rule_set::{SceneChangeRule, StrengthLimit};

/// The scene changes of one video under one rule.
#[derive(Clone, Debug)]
pub(crate) struct SceneChanges {
    rule: SceneChangeRule,
    /// The one of the rule's strength limits that applies to the content.
    strength: StrengthLimit,
    /// The runs of scene changes, kept like the runs of a frame of one
    /// pixel. The counter merges successive transitions of one direction,
    /// so [`Self::record`] hands it a scene change that continues the one
    /// before with that one's direction, and every other scene change with
    /// the opposite one.
    counter: Counter,
    /// The direction most of the frame took in the latest scene change,
    /// `None` for an inversion or before the first, and the direction that
    /// scene change was handed to the counter with.
    latest: Option<(Option<Direction>, Direction)>,
}

impl SceneChanges {
    /// No scene change yet, for content that `strength` applies to.
    pub(crate) fn new(rule: SceneChangeRule, strength: StrengthLimit) -> Self {
        Self {
            rule,
            strength,
            counter: Counter::new(1, 1, &[rule.run_limit], None),
            latest: None,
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

    /// Records a frame from pre-accumulated strong `(rising, falling)` pixel counts.
    pub(crate) fn record_counts(
        &mut self,
        rising: u64,
        falling: u64,
        frame_pixels: u64,
        now: FrameNumber,
        window_from: FrameNumber,
    ) -> Option<u64> {
        let taking_part = rising + falling;
        if !self.rule.area.is_exceeded(taking_part, frame_pixels) {
            return None;
        }
        let area = self.rule.area;
        let direction = match (
            area.is_exceeded(rising, frame_pixels),
            area.is_exceeded(falling, frame_pixels),
        ) {
            (true, false) => Some(Direction::Rising),
            (false, true) => Some(Direction::Falling),
            (true, true) | (false, false) => None,
        };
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
            now,
            window_from,
            None,
            &whole_frame(),
        );
        Some(taking_part)
    }

    /// Takes the transitions of frame `now` and returns how many pixels took
    /// part in a scene change, when the frame is one. `window_from` is the
    /// oldest frame inside the counting window that ends at `now`.
    ///
    /// `origins` holds the luminance each transition is measured from and
    /// `luminance` the luminance at `now`. A pixel takes part with a
    /// transition stronger than the rule's strength, in either direction.
    ///
    /// The scene change has a direction when the pixels of that direction
    /// alone are a scene change and those of the other are not. Otherwise
    /// it is an inversion: parts of the picture brighten while others
    /// darken, so it continues no scene change and none continues it. With the direction of its larger
    /// part, a picture with equal parts that inverts would be one run and
    /// pass at any rate, see ADR 0338.
    #[expect(
        clippy::too_many_arguments,
        reason = "frame transitions, origins, luminance, size, frame number, window and thread bands"
    )]
    pub(crate) fn record(
        &mut self,
        transitions: &[Option<Direction>],
        band_any: Option<&[bool]>,
        origins: &[u32],
        luminance: &[u32],
        frame_pixels: u64,
        now: FrameNumber,
        window_from: FrameNumber,
        bands: &Bands,
    ) -> Option<u64> {
        let strength = self.strength;
        let jobs: Vec<_> = bands
            .of(transitions)
            .zip(bands.of(origins))
            .zip(bands.of(luminance))
            .enumerate()
            .filter_map(|(band_idx, item)| {
                if band_any.is_some_and(|flags| !flags[band_idx]) {
                    return None;
                }
                Some(item)
            })
            .collect();
        let counts = bands.run(jobs, |((transitions, origins), luminance)| {
            Self::count_band(strength, transitions, origins, luminance)
        });
        let (rising, falling) = counts
            .into_iter()
            .fold((0_u64, 0_u64), |(r, f), (br, bf)| (r + br, f + bf));
        self.record_counts(rising, falling, frame_pixels, now, window_from)
    }

    /// The admitted scene-change count, saturated at one above its limit.
    pub(crate) fn count(&self, window_from: FrameNumber) -> u32 {
        (1..=self.rule.run_limit + 1)
            .take_while(|&count| {
                self.counter
                    .flash_area_as_applied(
                        usize::try_from(count).expect("a count fits in usize"),
                        window_from,
                        &whole_frame(),
                    )
                    .pixels
                    > 0
            })
            .last()
            .unwrap_or(0)
    }

    /// Whether more runs of scene changes than the rule allows began among
    /// the frames from `window_from` on, the oldest frame inside the
    /// counting window.
    pub(crate) fn are_over_the_limit(&self, window_from: FrameNumber) -> bool {
        self.are_over_the_limit_under(window_from, RunReadings::default())
    }

    /// [`Self::are_over_the_limit`] under `readings`.
    pub(crate) fn are_over_the_limit_under(
        &self,
        window_from: FrameNumber,
        readings: RunReadings,
    ) -> bool {
        let runs = usize::try_from(self.rule.run_limit).expect("a count fits in usize") + 1;
        self.counter
            .flash_area(runs, window_from, &whole_frame())
            .pixels_under(readings)
            > 0
    }
}

/// The bands of the counter of scene changes, which counts the frame as a
/// whole: one ring, one pixel wide, worked on by the calling thread.
fn whole_frame() -> Bands {
    Bands::new(1)
}
