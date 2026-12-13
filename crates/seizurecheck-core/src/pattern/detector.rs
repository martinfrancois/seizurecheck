//! The pattern detector: every stage of the pattern check for one luminance plane and one set of
//! parameters, with the state it keeps between frames.
//!
//! Rule sets whose parameters are equal share one detector, see "The check in one pass" in
//! `docs/architecture/pattern-model.md`. Each frame is scanned when it arrives. Its patterns are
//! measured when the next frame arrives, because a pattern pixel is on screen once the frame
//! that shows it has ended 0.5 s or more after the pixel became one.

mod bounds;
mod jump;
mod probe;
pub(crate) use bounds::{PreScanScratch, PreScanned, pre_scan_bound_pair, pre_scan_bound_single};
mod held;
pub(super) mod plateau;

use super::area::{self, AreaScratch, FramePatterns, PixelStats};
use super::band::Band;
use super::dot_rows::Projection;
use super::frame_map::{self, BandTiles, Dropped, MapPixel, MapRule, TileRole, TileTests, Tiles};
use super::motion::{Class, MotionWindow, Planes};
use super::scan::{ChainSample, Chains, Staging};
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
    classes_changed: bool,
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
#[derive(Clone, Debug, Default)]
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

    /// The same patterns, kept apart from the detector that measured them.
    pub(crate) fn to_owned(&self) -> OwnedMeasured {
        OwnedMeasured {
            number: self.number,
            dropped: self.dropped,
            patterns: self.patterns.clone(),
            held: self.held,
            dots: self.dots.clone(),
            pairs: self.pairs.to_vec(),
        }
    }
}

/// The patterns of one frame measured by another detector, until the rule sets read them.
#[derive(Clone, Debug)]
pub(crate) struct OwnedMeasured {
    number: u32,
    dropped: Dropped,
    patterns: FramePatterns,
    held: Option<HeldPattern>,
    dots: Vec<DotArea>,
    pairs: Vec<u8>,
}

impl OwnedMeasured {
    /// The frame's number, from 1.
    pub(crate) const fn number(&self) -> u32 {
        self.number
    }

    /// The patterns as the rule sets read them.
    pub(crate) fn as_measured(&self) -> Measured<'_> {
        Measured {
            number: self.number,
            dropped: self.dropped,
            patterns: &self.patterns,
            held: self.held,
            dots: self.dots.clone(),
            pairs: &self.pairs,
        }
    }
}

/// A peer detector whose critical difference agrees with this detector's on the
/// current frame's within-frame luminance range, after scanning this frame.
#[derive(Clone, Copy)]
pub(crate) struct SharedPeer<'a> {
    /// Peer detector already scanned on the current frame.
    pub(crate) detector: &'a PatternDetector,
    /// Whether `stillness` and `plateau` have identical history with `detector`
    /// through this frame, allowing this detector to read them directly.
    pub(crate) synced_state: bool,
}

/// One detector and its state.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "detector caches independent fast-path empty/elided/history-only state flags"
)]
pub(crate) struct PatternDetector {
    pub(crate) key: DetectorKey,
    /// The pair counts its rule sets ask for, fewest first. The first is `key.least_pairs`.
    pub(crate) pairs: Vec<u8>,
    width: usize,
    band: Band,
    tiles: Tiles,
    map: Vec<MapPixel>,
    recent: bounds::RecentPlanes,
    probe: probe::Probe,
    last_bound: bounds::LastBound,
    /// What each tile of `map` does in the pattern area.
    roles: Vec<TileRole>,
    /// Reusable per-band tile test counts for [`frame_map::build_with_scratch`].
    band_tests: Vec<BandTiles<TileTests>>,
    /// What the tile tests dropped on the most recently scanned frame.
    last_dropped: Dropped,
    /// Both maps have no pattern pixels after consecutive clears.
    both_maps_empty: bool,
    /// Whether `map` is currently all empty (`MapPixel::default()`).
    map_is_empty: bool,
    /// The verified dot rows of the most recently scanned frame.
    projection: Option<Projection>,
    before: Vec<MapPixel>,
    /// The frame at which each pixel became a pattern pixel, from 1; 0 for never.
    first: Vec<u32>,
    /// For an absent pixel, its last frame in the pattern, or 0 if it never appeared.
    last: Vec<u32>,
    /// Motion history starts at the first frame with a mapped pattern pixel.
    motion: Option<MotionWindow>,
    pub(crate) history_only: bool,
    /// When set alongside `history_only`, Pass 1 already proved this frame's pattern map is empty.
    pub(crate) known_empty_map: bool,
    /// True when the previous frame skipped `scan_map` via `known_empty_map`, so `last_dropped`
    /// was not measured and must not be reused on a repeated frame that needs reporting.
    last_map_elided: bool,
    pub(crate) reuse_min: Option<u32>,
    trial: Option<Box<jump::Trial>>,
    classes: Vec<Class>,
    stillness: Stillness,
    plateau: plateau::PlateauMotion,
    hold: held::Hold,
    pending: Option<Pending>,
    area: AreaScratch,
    /// The maturity cutoff used to count the current map and its stripe ownership.
    area_cutoff: Option<u32>,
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
            recent: bounds::RecentPlanes::default(),
            probe: probe::Probe::default(),
            last_bound: bounds::LastBound::None,
            roles: Vec::new(),
            band_tests: Vec::new(),
            last_dropped: Dropped::default(),
            both_maps_empty: false,
            map_is_empty: true,
            projection: None,
            before: Vec::new(),
            first: vec![0; pixels],
            last: vec![0; pixels],
            motion: None,
            history_only: false,
            known_empty_map: false,
            last_map_elided: false,
            reuse_min: None,
            trial: None,
            classes: vec![Class::Stationary; tiles.count()],
            stillness: Stillness::new(tiles, width, pixels, grey),
            plateau: plateau::PlateauMotion::default(),
            hold: held::Hold::default(),
            pending: None,
            area: AreaScratch::default(),
            area_cutoff: None,
            found: FramePatterns::default(),
        }
    }

    /// Asks for the pixels with `pairs` or more to be counted apart.
    pub(crate) fn ask_for(&mut self, pairs: u8) {
        if !self.pairs.contains(&pairs) {
            self.area_cutoff = None;
            self.pairs.push(pairs);
            self.pairs.sort_unstable();
        }
    }

    /// A repeat also establishes that the pending frame was the first picture of this hold.
    pub(crate) fn repeat(&mut self, number: u32, plane: &[u32]) {
        self.hold
            .repeat(number, plane, self.width, self.key, &self.band, &self.pairs);
    }

    /// Copies `stillness` and `plateau` from `peer` when within-frame luminance
    /// ranges first diverge after detachment.
    pub(crate) fn sync_stillness_and_plateau_from(&mut self, peer: &Self) {
        self.stillness = peer.stillness.clone();
        self.plateau = peer.plateau.clone();
    }

    /// The bounded flat-stripe claim state of this detector.
    pub(crate) fn plateau_claims(&self) -> &[u8] {
        &self.plateau.claim
    }

    /// Scans frame `number`, the newest frame of `timeline`, whose luminance is `luminance`.
    #[cfg(test)]
    #[expect(
        clippy::too_many_arguments,
        reason = "frame identity, luminance bounds, repeat hint, timeline, threads and shared staging"
    )]
    pub(crate) fn scan(
        &mut self,
        number: u32,
        luminance: &[u32],
        same_luminance_as_before: bool,
        range: (u32, u32),
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
    ) {
        self.scan_with_peer(
            number,
            luminance,
            same_luminance_as_before,
            range,
            timeline,
            bands,
            staging,
            None,
        );
    }

    /// Scans frame `number`, optionally reusing `shared`'s stateless `scan_map`
    /// output (and, when `synced_state` holds, its `stillness` and `plateau`).
    #[expect(
        clippy::too_many_arguments,
        reason = "frame identity, luminance bounds, repeat hint, timeline, threads, shared staging and peer"
    )]
    pub(crate) fn scan_with_peer(
        &mut self,
        number: u32,
        luminance: &[u32],
        same_luminance_as_before: bool,
        (frame_min, frame_max): (u32, u32),
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
        shared: Option<SharedPeer<'_>>,
    ) {
        let Staging {
            chains,
            samples,
            returned,
            dot_rows,
            tracks,
            bound_lines: _,
        } = staging;
        let has_before = number > 1;
        let critical = self.key.critical_difference;
        // Reusing a verdict here would miss the start of a mature pattern. See
        // docs/adr/0376-reuse-pattern-measurements-on-repeated-pictures.md.
        let can_reuse_map =
            same_luminance_as_before && has_before && (!self.last_map_elided || self.history_only);
        let synced_peer = shared.filter(|s| s.synced_state).map(|s| s.detector);
        // Stripe claims can expire on a repeat. A synced peer has already
        // advanced its claims, so follow its decision to discard the old sums
        // even when the last claim just expired.
        let can_reuse_area = synced_peer.map_or(!self.plateau.has_any_claim, |peer| {
            peer.pending.is_some() && peer.area_cutoff.is_some()
        });
        if !can_reuse_map || !can_reuse_area {
            self.area_cutoff = None;
        }
        let has_possible_edge = critical.has_possible_edge(frame_min, frame_max);
        let (pattern_plane, dropped) = if can_reuse_map {
            // Motion reads stripe levels from the same projection that produced the map.
            // Other detectors share the projection buffer and may have overwritten it.
            let plane = self.projection.map_or(luminance, |projection| {
                projection.apply(luminance, bands, dot_rows)
            });
            (plane, self.last_dropped)
        } else if !has_possible_edge || (self.known_empty_map && self.history_only) {
            self.clear_map(has_before);
            self.last_map_elided = self.known_empty_map && has_possible_edge;
            (luminance, Dropped::default())
        } else if let Some(shared) = shared {
            self.last_map_elided = false;
            self.copy_map_from(shared.detector, has_before, luminance, bands, dot_rows)
        } else {
            self.last_map_elided = false;
            self.scan_map(luminance, has_before, bands, chains, samples, dot_rows)
        };
        let turn_from = timeline.oldest_within(number, super::motion::TURN_MEMORY);
        if self.motion.is_none() && self.map_is_empty {
            self.pending = Some(Pending {
                number,
                dropped,
                classes_changed: false,
            });
            if synced_peer.is_none() {
                // Flat stripes can acquire ownership before any tile has enough pairs for its map.
                observe_plateau(
                    &mut self.plateau,
                    luminance,
                    critical,
                    number,
                    turn_from,
                    same_luminance_as_before && has_before,
                    has_possible_edge,
                    bands,
                );
            }
            return;
        }
        // An absence counts as a gap while the frame after the last showing started less than
        // the time on screen ago.
        let gap_from = timeline.oldest_within(number, self.key.time_on_screen);
        self.update_presence(number, gap_from, can_reuse_map, bands, returned);
        let window_from = timeline.oldest_within(number, super::motion::WINDOW);
        let classes_changed = self.update_motion_and_support(
            number,
            luminance,
            pattern_plane,
            same_luminance_as_before,
            has_possible_edge,
            gap_from,
            window_from,
            turn_from,
            synced_peer,
            returned,
            tracks,
            bands,
        );
        self.pending = Some(Pending {
            number,
            dropped,
            classes_changed,
        });
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "internal helper splitting motion/stillness/plateau update from scan_with_peer"
    )]
    fn update_motion_and_support(
        &mut self,
        number: u32,
        luminance: &[u32],
        pattern_plane: &[u32],
        same_luminance_as_before: bool,
        has_possible_edge: bool,
        gap_from: u32,
        window_from: u32,
        turn_from: u32,
        synced_peer: Option<&Self>,
        returned: &[bool],
        tracks: &mut super::motion::SpareTracks,
        bands: &Bands,
    ) -> bool {
        let has_before = number > 1;
        let can_reuse_map = same_luminance_as_before && has_before;
        let critical = self.key.critical_difference;
        let planes = Planes {
            before: has_before.then_some(if can_reuse_map {
                &self.map
            } else {
                &self.before
            }),
            now: &self.map,
            returned,
            luminance: pattern_plane,
            width: self.width,
            critical,
        };
        let motion = self.motion.get_or_insert_with(|| {
            MotionWindow::after_empty_frames(self.tiles, self.width, luminance.len(), number - 1)
        });
        self.stillness.history_only = self.history_only;
        if let Some(peer) = synced_peer {
            motion.push_sharing_tracks_with_repeat(
                number,
                planes,
                can_reuse_map,
                window_from,
                turn_from,
                bands,
                tracks,
                !self.history_only,
            );
            return !self.history_only && motion.classes(peer.stillness.still(), &mut self.classes);
        }
        let observed = Observed {
            number,
            map: &self.map,
            last: &self.last,
            gap_from,
            memory_from: turn_from,
            luminance,
            least_change: i64::from(critical.least_change_cd_m2)
                * i64::from(LUMINANCE_UNITS_PER_CD_M2),
        };
        let stillness = &mut self.stillness;
        let plateau = &mut self.plateau;
        // Motion, stillness, and plateau mutate disjoint state and read immutable planes,
        // so overlap them on the worker pool while keeping each stage deterministic.
        bands.join(
            || {
                motion.push_sharing_tracks_with_repeat(
                    number,
                    planes,
                    can_reuse_map,
                    window_from,
                    turn_from,
                    bands,
                    tracks,
                    !self.history_only,
                );
            },
            || {
                bands.join(
                    || stillness.observe_with_repeat(observed, same_luminance_as_before, bands),
                    || {
                        observe_plateau(
                            plateau,
                            luminance,
                            critical,
                            number,
                            turn_from,
                            same_luminance_as_before && has_before,
                            has_possible_edge,
                            bands,
                        );
                    },
                );
            },
        );
        !self.history_only && motion.classes(self.stillness.still(), &mut self.classes)
    }

    /// Measures the patterns of the frame scanned last, which ended at `end` in ticks of the
    /// timeline, on the threads of `bands`. `None` when no frame waits.
    #[cfg(test)]
    pub(crate) fn measure(
        &mut self,
        end: i128,
        timeline: &Timeline,
        bands: &Bands,
    ) -> Option<Measured<'_>> {
        self.measure_with_claims(end, timeline, bands, None)
    }

    /// The first pass already settled this frame. Keep its motion and hold
    /// history, but force a fresh area count if the next picture repeats.
    pub(crate) fn skip_area(&mut self) {
        self.pending = None;
        self.area_cutoff = None;
    }

    /// Measures the patterns of the frame scanned last, reading `shared_claims`
    /// when this detector's plateau state is synced with a peer.
    pub(crate) fn measure_with_claims(
        &mut self,
        end: i128,
        timeline: &Timeline,
        bands: &Bands,
        shared_claims: Option<&[u8]>,
    ) -> Option<Measured<'_>> {
        let pending = self.pending.take()?;
        let on_screen_from = timeline.newest_before(end, self.key.time_on_screen);
        let claims = shared_claims.unwrap_or(&self.plateau.claim);
        if self.map_is_empty {
            self.area.clear(self.tiles, &mut self.found);
        } else if self.area_cutoff.is_some_and(|previous| {
            previous <= on_screen_from && on_screen_from < self.area.next_onset
        }) {
            if pending.classes_changed {
                self.area.components(
                    [self.width, self.map.len() / self.width],
                    self.tiles,
                    &self.classes,
                    &self.roles,
                    &mut self.found,
                );
            }
        } else {
            area::find(
                &self.map,
                claims,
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
        }
        self.area_cutoff = Some(on_screen_from);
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
                    claims,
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

    /// Copies the stateless `scan_map` result from `peer` on a frame where both
    /// critical differences agree on every within-frame luminance pair.
    fn copy_map_from<'a>(
        &mut self,
        peer: &Self,
        has_before: bool,
        luminance: &'a [u32],
        bands: &Bands,
        dot_rows: &'a mut Vec<u32>,
    ) -> (&'a [u32], Dropped) {
        self.projection = peer.projection;
        let pattern_plane = self.projection.map_or(luminance, |projection| {
            projection.apply(luminance, bands, dot_rows)
        });
        if has_before {
            core::mem::swap(&mut self.map, &mut self.before);
            self.map.resize(peer.map.len(), MapPixel::default());
        }
        self.map.copy_from_slice(&peer.map);
        self.roles.clear();
        self.roles.extend_from_slice(&peer.roles);
        self.both_maps_empty = false;
        self.map_is_empty = peer.map_is_empty;
        self.last_dropped = peer.last_dropped;
        (pattern_plane, peer.last_dropped)
    }

    /// Clears the current frame map when no luminance pair in the frame can reach the critical
    /// difference.
    fn clear_map(&mut self, has_before: bool) {
        if has_before {
            if !(self.map_is_empty && self.both_maps_empty) {
                core::mem::swap(&mut self.map, &mut self.before);
                self.map.resize(self.before.len(), MapPixel::default());
                self.map.fill(MapPixel::default());
                self.both_maps_empty = self.map_is_empty;
            }
        } else if !self.map_is_empty {
            self.map.fill(MapPixel::default());
        }
        self.roles.resize(self.tiles.count(), TileRole::Dropped);
        self.roles.fill(TileRole::Dropped);
        self.map_is_empty = true;
        self.projection = None;
        self.last_dropped = Dropped::default();
    }

    /// Runs the full dot-row and four-direction chain scan into `self.map` and `self.roles`.
    fn scan_map<'a>(
        &mut self,
        luminance: &'a [u32],
        has_before: bool,
        bands: &Bands,
        chains: &mut Option<Chains>,
        samples: &mut Vec<ChainSample>,
        dot_rows: &'a mut Vec<u32>,
    ) -> (&'a [u32], Dropped) {
        let critical = self.key.critical_difference;
        let band = &self.band;
        self.projection = Projection::find(luminance, self.width, band);
        let pattern_plane = self.projection.map_or(luminance, |projection| {
            projection.apply(luminance, bands, dot_rows)
        });
        let chains =
            chains.get_or_insert_with(|| Chains::new(self.width, luminance.len() / self.width));
        if has_before {
            core::mem::swap(&mut self.map, &mut self.before);
            self.map.resize(self.before.len(), MapPixel::default());
        }
        let detailed = chains.detailed(
            pattern_plane,
            critical,
            band,
            bands,
            samples,
            self.reuse_min,
        );
        let dropped = frame_map::build_detailed(
            &detailed,
            self.tiles,
            MapRule {
                strong_pairs: self.key.least_pairs,
                finest: self.band.finest,
                checkerboards_exempt: self.key.checkerboards_exempt,
                dot_pitch: self.projection.map(|projection| projection.pitch),
            },
            bands,
            &mut self.map,
            &mut self.roles,
            &mut self.band_tests,
        );
        self.both_maps_empty = false;
        self.map_is_empty = self.roles.iter().all(|&role| role == TileRole::Dropped);
        self.last_dropped = dropped;
        (pattern_plane, dropped)
    }

    /// Updates per-pixel `first`, `last`, and `returned` presence markers for frame `number`.
    fn update_presence(
        &mut self,
        number: u32,
        gap_from: u32,
        can_reuse_map: bool,
        bands: &Bands,
        returned: &mut Vec<bool>,
    ) {
        returned.resize(self.map.len(), false);
        if can_reuse_map {
            returned.fill(false);
            return;
        }
        if number == 1 {
            bands.map(&mut self.first, |start, first| {
                for (first, map) in first.iter_mut().zip(&self.map[start..]) {
                    *first = u32::from(map.pairs != 0);
                }
            });
            returned.fill(false);
            return;
        }
        let jobs = bands
            .of(&self.map)
            .zip(bands.of(&self.before))
            .zip(bands.of_mut(&mut self.first))
            .zip(bands.of_mut(&mut self.last))
            .zip(bands.of_mut(returned.as_mut_slice()))
            .collect();
        bands.run(jobs, |((((map, before), first), last), returned)| {
            for i in 0..map.len() {
                returned[i] = false;
                if before[i].pairs != 0 {
                    if map[i].pairs == 0 {
                        last[i] = number - 1;
                    }
                } else if map[i].pairs != 0 {
                    let gap = last[i] != 0 && last[i] + 1 >= gap_from;
                    returned[i] = gap;
                    if !gap {
                        first[i] = number;
                    }
                }
            }
        });
    }
}

/// Advances bounded flat-stripe motion for one frame, selecting repeat, empty,
/// or full observation.
#[expect(
    clippy::too_many_arguments,
    reason = "plateau state, frame luminance, critical difference, frame bounds and bands"
)]
fn observe_plateau(
    plateau: &mut plateau::PlateauMotion,
    luminance: &[u32],
    critical: CriticalDifference,
    number: u32,
    turn_from: u32,
    is_repeat: bool,
    has_possible_edge: bool,
    bands: &Bands,
) {
    if is_repeat {
        plateau.observe_repeat(turn_from, bands);
    } else if !has_possible_edge {
        plateau.observe_empty(luminance.len());
    } else {
        plateau.observe(luminance, critical, number, turn_from, bands);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::TimeBase;
    use crate::pattern::scan::tests::CRITICAL;
    use crate::viewing_condition::ViewingCondition;

    #[test]
    fn a_repeated_map_measures_each_frame_as_a_fresh_scan_does() {
        let (width, height) = (128, 64);
        let band = Band::new(ViewingCondition::Default, 128, 64);
        let bands = Bands::new(width);
        let levels: Vec<_> = (0..=255)
            .map(|code| code * LUMINANCE_UNITS_PER_CD_M2)
            .collect();
        let key = DetectorKey {
            photometry: 0,
            critical_difference: CRITICAL,
            least_pairs: 6,
            checkerboards_exempt: true,
            time_on_screen: Interval::fraction(1, 2),
        };
        let mut cached =
            PatternDetector::new(key, band, width, width * height, GreyCodes::new(levels));
        cached.ask_for(9);
        let mut rescanned = cached.clone();
        let mut staging = Staging::default();
        let mut timeline = Timeline::new(TimeBase::new(1, 20).unwrap());
        let bright = 200 * LUMINANCE_UNITS_PER_CD_M2;
        let blank = vec![0; width * height];
        let stripes = |phase: usize| {
            (0..width * height)
                .map(|i| {
                    if ((i % width + phase) / 3).is_multiple_of(2) {
                        bright
                    } else {
                        0
                    }
                })
                .collect::<Vec<_>>()
        };
        let one = stripes(0);
        let two = stripes(1);
        // Hold past maturity, move both ways, then return after a gap.
        let sequence = [
            (&blank, 3),
            (&one, 13),
            (&two, 1),
            (&one, 16),
            (&blank, 3),
            (&one, 13),
        ];
        let mut saw_pattern = false;
        for (plane, length) in sequence {
            for repeat in 0..length {
                let pts = i64::from(timeline.frames());
                timeline.push(pts);
                let range = (0, *plane.iter().max().unwrap());
                let number = timeline.frames();
                cached.scan(
                    number,
                    plane,
                    repeat > 0,
                    range,
                    &timeline,
                    &bands,
                    &mut staging,
                );
                rescanned.scan(number, plane, false, range, &timeline, &bands, &mut staging);
                assert_eq!(
                    cached.classes, rescanned.classes,
                    "motion at frame {number}"
                );
                assert_eq!(
                    cached.plateau.claim, rescanned.plateau.claim,
                    "claims at frame {number}"
                );
                let end = i128::from(pts + 1);
                let cached = cached.measure(end, &timeline, &bands).unwrap();
                let rescanned = rescanned.measure(end, &timeline, &bands).unwrap();
                assert_eq!(cached.dropped, rescanned.dropped);
                assert_eq!(
                    cached.patterns, rescanned.patterns,
                    "areas at frame {number}"
                );
                saw_pattern |= !cached.patterns.patterns.is_empty();
            }
        }
        assert!(saw_pattern);
    }

    #[test]
    fn shared_claims_expire_on_a_repeated_picture() {
        let band = Band::new(ViewingCondition::Default, 96, 96);
        let bands = Bands::new(96);
        let levels = (0..=255)
            .map(|code| code * LUMINANCE_UNITS_PER_CD_M2)
            .collect();
        let key = DetectorKey {
            photometry: 0,
            critical_difference: CRITICAL,
            least_pairs: 6,
            checkerboards_exempt: true,
            time_on_screen: Interval::fraction(1, 2),
        };
        let mut peer = PatternDetector::new(key, band, 96, 96 * 96, GreyCodes::new(levels));
        let mut follower = peer.clone();
        let mut staging = Staging::default();
        let mut timeline = Timeline::new(TimeBase::new(1, 1000).unwrap());
        let bright = 200 * LUMINANCE_UNITS_PER_CD_M2;
        // The stripes reverse at 300 ms. Their final turn expires one second later.
        for (pts, end, shift) in [
            (0, 100, 2),
            (100, 300, 1),
            (300, 700, 2),
            (700, 1299, 2),
            (1299, 1300, 2),
            (1300, 1400, 2),
        ] {
            let plane: Vec<_> = (0..96_usize * 96)
                .map(|i| {
                    let (x, y) = (i % 96, i / 96);
                    let center = (24..72).contains(&x) && (24..72).contains(&y);
                    let phase = if center { 0 } else { shift };
                    if ((x + y + phase) / 5).is_multiple_of(2) {
                        0
                    } else {
                        bright
                    }
                })
                .collect();
            timeline.push(pts);
            let number = timeline.frames();
            let repeated = pts > 300;
            peer.scan(
                number,
                &plane,
                repeated,
                (0, bright),
                &timeline,
                &bands,
                &mut staging,
            );
            assert_eq!(
                peer.plateau.claim.contains(&plateau::BOTH_AXES),
                (300..1300).contains(&pts)
            );
            follower.scan_with_peer(
                number,
                &plane,
                repeated,
                (0, bright),
                &timeline,
                &bands,
                &mut staging,
                Some(SharedPeer {
                    detector: &peer,
                    synced_state: true,
                }),
            );
            let measured = follower
                .measure_with_claims(end, &timeline, &bands, Some(peer.plateau_claims()))
                .unwrap();
            let direct = peer.measure(end, &timeline, &bands).unwrap();
            assert_eq!(measured.patterns, direct.patterns, "areas at {pts} ms");
        }
    }
}
