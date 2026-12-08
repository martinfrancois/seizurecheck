//! The pattern detector: every stage of the pattern check for one luminance plane and one set of
//! parameters, with the state it keeps between frames.
//!
//! Rule sets whose parameters are equal share one detector, see "The check in one pass" in
//! `docs/architecture/pattern-model.md`. Each frame is scanned when it arrives. Its patterns are
//! measured when the next frame arrives, because a pattern pixel is on screen once the frame
//! that shows it has ended 0.5 s or more after the pixel became one.

mod held;
pub(super) mod plateau;

use super::area::{self, AreaScratch, FramePatterns, PixelStats};
use super::band::Band;
use super::frame_map::{self, Dropped, MapPixel, MapRule, TileRole, Tiles};
use super::motion::{Class, MotionWindow, Planes};
use super::scan::{Chains, Staging};
use super::still::{GreyCodes, Observed, Stillness};
use super::timeline::Timeline;
use crate::bands::Bands;
use crate::flash::counting::Bounds;
use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
use crate::rule_set::{CriticalDifference, Interval};

/// What makes two detectors the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DetectorKey {
    /// The photometry stage whose luminance the detector reads.
    pub(crate) photometry: usize,
    /// The difference two neighbouring stripes need.
    pub(crate) critical_difference: CriticalDifference,
    /// The fewest stripe pairs any of its rule sets counts.
    pub(crate) least_pairs: u8,
    /// Whether checkerboards are not counted.
    pub(crate) checkerboards_exempt: bool,
    /// How long a pattern must have been on screen to count.
    pub(crate) time_on_screen: Interval,
}

/// A frame whose patterns are measured when the next frame arrives.
#[derive(Clone, Copy, Debug)]
struct Pending {
    number: u32,
    dropped: Dropped,
}

/// A full-frame pattern established by the repeated luminance plane.
#[derive(Clone, Copy, Debug)]
pub(super) struct HeldPattern {
    pub(super) stats: PixelStats,
    pub(super) bounds: Bounds,
    pub(super) mature: bool,
}

/// A partial held observation at one pair threshold. The two increments contain
/// only pixels absent from the corresponding native count.
#[derive(Debug, Default)]
pub(super) struct DotArea {
    pub(super) components: Vec<HeldPattern>,
    pub(super) mature_added: u64,
    pub(super) short_added: u64,
    pub(super) short_removed: u64,
}

/// The patterns of one frame, as the rule sets read them.
#[derive(Debug)]
pub(crate) struct Measured<'a> {
    /// The frame's number, from 1.
    pub(crate) number: u32,
    /// What the tile tests dropped.
    pub(crate) dropped: Dropped,
    /// The patterns on screen.
    pub(crate) patterns: &'a FramePatterns,
    /// The held full-frame pattern and whether it has reached the time on screen.
    pub(super) held: Option<HeldPattern>,
    pub(super) dots: Vec<DotArea>,
    /// The pair counts the patterns' pixels are counted at, the detector's.
    pairs: &'a [u8],
}

impl Measured<'_> {
    pub(super) fn pair_index(&self, least: u8) -> usize {
        self.pairs
            .iter()
            .position(|&asked| asked == least)
            .expect("the detector counts the rule's pairs")
    }
}

/// One detector and its state.
#[derive(Debug)]
pub(crate) struct PatternDetector {
    pub(crate) key: DetectorKey,
    /// The pair counts its rule sets ask for, fewest first. The first is `key.least_pairs`.
    pub(crate) pairs: Vec<u8>,
    width: usize,
    band: Band,
    tiles: Tiles,
    map: Vec<MapPixel>,
    /// What each tile of `map` does in the pattern area.
    roles: Vec<TileRole>,
    before: Vec<MapPixel>,
    /// The frame at which each pixel became a pattern pixel, from 1; 0 for never.
    first: Vec<u32>,
    /// The frame at which it last was one; 0 for never.
    last: Vec<u32>,
    motion: MotionWindow,
    classes: Vec<Class>,
    stillness: Stillness,
    plateau: plateau::PlateauMotion,
    hold: held::Hold,
    pending: Option<Pending>,
    area: AreaScratch,
    found: FramePatterns,
}

impl PatternDetector {
    /// A detector for frames of `pixels` pixels in rows of `width`. `grey` holds the grey codes
    /// of the photometric model whose luminance the detector reads.
    pub(crate) fn new(
        key: DetectorKey,
        band: Band,
        width: usize,
        pixels: usize,
        grey: GreyCodes,
    ) -> Self {
        let tiles = Tiles::new(band.tile, width, pixels / width);
        Self {
            key,
            pairs: vec![key.least_pairs],
            width,
            band,
            tiles,
            map: vec![MapPixel::default(); pixels],
            roles: Vec::new(),
            before: Vec::new(),
            first: vec![0; pixels],
            last: vec![0; pixels],
            motion: MotionWindow::new(tiles, width, pixels),
            classes: Vec::new(),
            stillness: Stillness::new(tiles, width, pixels, grey),
            plateau: plateau::PlateauMotion::default(),
            hold: held::Hold::default(),
            pending: None,
            area: AreaScratch::default(),
            found: FramePatterns::default(),
        }
    }

    /// Asks for the pixels with `pairs` or more to be counted apart.
    pub(crate) fn ask_for(&mut self, pairs: u8) {
        if !self.pairs.contains(&pairs) {
            self.pairs.push(pairs);
            self.pairs.sort_unstable();
        }
    }

    /// A repeat also establishes that the pending frame was the first picture of this hold.
    pub(crate) fn repeat(&mut self, number: u32, plane: &[u32]) {
        self.hold
            .repeat(number, plane, self.width, self.key, &self.band, &self.pairs);
    }

    /// Scans frame `number`, the newest frame of `timeline`, whose luminance is `luminance`.
    pub(crate) fn scan(
        &mut self,
        number: u32,
        luminance: &[u32],
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
    ) {
        let Staging {
            chains,
            samples,
            returned,
            dot_rows,
            tracks,
        } = staging;
        let (pattern_plane, dot_pitch) =
            super::dot_rows::plane(luminance, &self.band, bands, dot_rows);
        let chains =
            chains.get_or_insert_with(|| Chains::new(self.width, luminance.len() / self.width));
        let has_before = number > 1;
        if has_before {
            core::mem::swap(&mut self.map, &mut self.before);
            self.map.resize(self.before.len(), MapPixel::default());
        }
        let critical = self.key.critical_difference;
        let band = &self.band;
        let dropped = frame_map::build(
            chains,
            |chains, direction| {
                chains.scan(direction, pattern_plane, critical, band, bands, samples);
            },
            self.tiles,
            MapRule {
                strong_pairs: self.key.least_pairs,
                finest: self.band.finest,
                checkerboards_exempt: self.key.checkerboards_exempt,
                dot_pitch,
            },
            bands,
            &mut self.map,
            &mut self.roles,
        );
        // An absence counts as a gap while the frame after the last showing started less than
        // the time on screen ago.
        let gap_from = timeline.oldest_within(number, self.key.time_on_screen);
        returned.resize(luminance.len(), false);
        // Each pixel reads and writes only its own entries, so each band writes its own pixels.
        let jobs = bands
            .of(&self.map)
            .zip(bands.of_mut(&mut self.first))
            .zip(bands.of_mut(&mut self.last))
            .zip(bands.of_mut(returned.as_mut_slice()))
            .collect();
        bands.run(jobs, |(((map, first), last), returned)| {
            for (((map, first), last), returned) in map.iter().zip(first).zip(last).zip(returned) {
                *returned = false;
                if map.pairs == 0 {
                    continue;
                }
                let gap = *last != 0 && *last + 1 >= gap_from;
                *returned = gap && *last + 1 != number;
                if !gap {
                    *first = number;
                }
                *last = number;
            }
        });
        let window_from = timeline.oldest_within(number, super::motion::WINDOW);
        let planes = Planes {
            before: has_before.then_some(self.before.as_slice()),
            now: &self.map,
            returned: returned.as_slice(),
            luminance: pattern_plane,
            width: self.width,
            critical: self.key.critical_difference,
        };
        let turn_from = timeline.oldest_within(number, super::motion::TURN_MEMORY);
        self.motion
            .push_sharing_tracks(number, planes, window_from, turn_from, bands, tracks);
        self.stillness.observe(
            Observed {
                number,
                map: &self.map,
                last: &self.last,
                gap_from,
                memory_from: turn_from,
                luminance,
                least_change: i64::from(self.key.critical_difference.least_change_cd_m2)
                    * i64::from(LUMINANCE_UNITS_PER_CD_M2),
            },
            bands,
        );
        self.motion
            .classes(self.stillness.still(), &mut self.classes);
        self.plateau.observe(
            luminance,
            self.key.critical_difference,
            number,
            turn_from,
            bands,
        );
        self.pending = Some(Pending { number, dropped });
    }

    /// Measures the patterns of the frame scanned last, which ended at `end` in ticks of the
    /// timeline, on the threads of `bands`. `None` when no frame waits.
    pub(crate) fn measure(
        &mut self,
        end: i128,
        timeline: &Timeline,
        bands: &Bands,
    ) -> Option<Measured<'_>> {
        let pending = self.pending.take()?;
        let on_screen_from = timeline.newest_before(end, self.key.time_on_screen);
        area::find(
            &self.map,
            &self.plateau.claim,
            &self.first,
            on_screen_from,
            &self.classes,
            &self.roles,
            self.width,
            self.tiles,
            &self.pairs,
            bands,
            &mut self.area,
            &mut self.found,
        );
        let observation = self.hold.at(pending.number);
        let (held, dots) = match observation {
            Some(held::Observation::Stripes(stats))
                if self.classes.iter().all(|c| *c == Class::Stationary) =>
            {
                let bounds = Bounds {
                    left: 0,
                    top: 0,
                    right: u32::try_from(self.width).expect("a frame width"),
                    bottom: u32::try_from(self.map.len() / self.width).expect("a frame height"),
                };
                (
                    Some(HeldPattern {
                        stats: *stats,
                        bounds,
                        mature: stats.onset <= on_screen_from,
                    }),
                    Vec::new(),
                )
            }
            Some(held::Observation::Dots(panel)) => (
                None,
                panel.areas(&held::Native {
                    width: self.width,
                    tiles: self.tiles,
                    classes: &self.classes,
                    map: &self.map,
                    first: &self.first,
                    area: &self.area,
                    claims: &self.plateau.claim,
                    pairs: &self.pairs,
                    on_screen_from,
                }),
            ),
            _ => (None, Vec::new()),
        };
        Some(Measured {
            dots,
            held,
            number: pending.number,
            dropped: pending.dropped,
            patterns: &self.found,
            pairs: &self.pairs,
        })
    }

    /// The band the detector measures periods against.
    pub(crate) fn band(&self) -> &Band {
        &self.band
    }
}
