//! A possible flash on an object that moves: the lit area of the frame swings back and forth over
//! the area limit more often than the flash limit allows. It draws a warning and never changes a
//! verdict.
//!
//! The count of each pixel asks how often that pixel changes, so an object that flashes while it
//! moves away from each pixel in time stays within the limit. The count over the whole frame, in
//! [`super::moving_count`], finds it where its changes overlap by more than half. The lit area does not depend on
//! where the object is: movement lights as many pixels as it darkens, a flash lights or darkens
//! them all at once. The measure and its numbers are decided in
//! `docs/adr/0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md`.

use std::collections::VecDeque;

use super::admission::FrameSize;
use super::clock::FrameNumber;
use super::counting::Bounds;
use super::detection::FastCritical;
use crate::analysis::{FrameTime, Warning, WarningKind};
use crate::conversion;
use crate::frame::Frame;
use crate::photometry::Photometer;
use crate::rule_set::{AreaLimit, CriticalDifference};
use crate::viewing_condition::Window;

/// The least number of samples of a frame that has as many pixels. A frame has one sample per
/// square cell of pixels, and the cells are as large as this number allows.
const LEAST_SAMPLES: usize = 2_048;

/// The samples examined together for one that may turn.
const SAMPLES_AT_ONCE: usize = 32;

/// The pixels that stand for the frame: one in each cell of a grid. The cells have the same size
/// to within one pixel, so each sample stands for the same share of the frame. The place inside
/// the cell differs from cell to cell, so that no fine regular pattern lines up with the samples.
#[derive(Debug)]
pub(crate) struct Samples {
    frame: FrameSize,
    columns: usize,
    rows: usize,
    /// The column and row of each sample, in row order of the cells.
    places: Vec<(usize, usize)>,
    /// Per 16-row band, `(pixel_offset_in_band, sample_index)` sorted by `pixel_offset_in_band`,
    /// so batch paths can read sample luminances directly from L1D-hot tile planes.
    by_band: Vec<Vec<(usize, usize)>>,
}

impl Samples {
    pub(crate) fn of(frame: FrameSize) -> Self {
        let pixels = frame.width * frame.height;
        let side = (pixels / LEAST_SAMPLES).isqrt().max(1);
        let (columns, rows) = (frame.width.div_ceil(side), frame.height.div_ceil(side));
        let places: Vec<(usize, usize)> = (0..rows)
            .flat_map(|row| (0..columns).map(move |column| (column, row)))
            .map(|(column, row)| {
                let mixed = mix((row * columns + column) as u64);
                let inside = |cells, cell, length, mixed: u64| {
                    let start = edge(cells, cell, length);
                    let end = edge(cells, cell + 1, length);
                    start
                        + usize::try_from(mixed % (end - start) as u64)
                            .expect("less than the side of a cell")
                };
                (
                    inside(columns, column, frame.width, mixed & 0xFFFF_FFFF),
                    inside(rows, row, frame.height, mixed >> 32),
                )
            })
            .collect();
        let num_bands = frame.height.div_ceil(crate::bands::BAND_ROWS);
        let mut by_band = vec![Vec::new(); num_bands];
        for (sample_idx, &(col, row)) in places.iter().enumerate() {
            let band = row / crate::bands::BAND_ROWS;
            let row_in_band = row - band * crate::bands::BAND_ROWS;
            by_band[band].push((row_in_band * frame.width + col, sample_idx));
        }
        for band_list in &mut by_band {
            band_list.sort_unstable_by_key(|&(px, _)| px);
        }
        Self {
            frame,
            columns,
            rows,
            places,
            by_band,
        }
    }

    /// Number of samples across the frame.
    pub(crate) fn count(&self) -> usize {
        self.places.len()
    }

    /// The `(pixel_offset_in_band, sample_index)` pairs belonging to 16-row `band`,
    /// sorted by `pixel_offset_in_band`.
    pub(crate) fn band_samples(&self, band: usize) -> &[(usize, usize)] {
        self.by_band.get(band).map_or(&[], Vec::as_slice)
    }

    /// The luminance of every sample of `frame` under each of `photometers`. One that no lit area
    /// reads is `None` and stays empty.
    pub(crate) fn measure(&self, frame: &Frame, photometers: &[Option<&Photometer>]) -> Levels {
        let colours = conversion::rgb_pixels(frame, &self.places);
        let under = |photometer: &Photometer| {
            colours
                .iter()
                .map(|&rgb| photometer.luminance(rgb))
                .collect()
        };
        Levels {
            luminance: photometers
                .iter()
                .map(|photometer| photometer.map_or_default(under))
                .collect(),
        }
    }

    /// Reads the luminance of every sample directly from already-measured full-frame luminance
    /// planes (`row * width + col`), avoiding redundant RGB conversion and photometry lookups.
    pub(crate) fn read_from_planes(&self, planes: &[Option<&[u32]>]) -> Levels {
        let width = self.frame.width;
        Levels {
            luminance: planes
                .iter()
                .map(|plane| {
                    plane.map_or_default(|lum| {
                        self.places
                            .iter()
                            .map(|&(col, row)| lum[row * width + col])
                            .collect()
                    })
                })
                .collect(),
        }
    }

    /// The pixels `samples` samples stand for.
    fn pixels(&self, samples: u64) -> u64 {
        let pixels = u128::from(self.frame_pixels()) * u128::from(samples);
        let count = self.places.len() as u128;
        u64::try_from((pixels + count / 2) / count).expect("no more than the frame has")
    }

    fn frame_pixels(&self) -> u64 {
        self.frame.width as u64 * self.frame.height as u64
    }

    /// The pixels of the cells in the given columns and rows of the grid, the ends included.
    fn bounds(&self, cells: Cells) -> Bounds {
        let across = |column| edge(self.columns, column, self.frame.width);
        let down = |row| edge(self.rows, row, self.frame.height);
        let position = |at| u32::try_from(at).expect("a frame's sides fit in 32 bits");
        Bounds {
            left: position(across(cells.left)),
            top: position(down(cells.top)),
            right: position(across(cells.right + 1)),
            bottom: position(down(cells.bottom + 1)),
        }
    }
}

/// Where cell `cell` of `cells` begins on a side of `length` pixels.
fn edge(cells: usize, cell: usize, length: usize) -> usize {
    cell * length / cells
}

/// Bits that differ from one `value` to the next, by the finalizer of `SplitMix64`.
fn mix(value: u64) -> u64 {
    let mut mixed = value.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
}

/// The luminance of the samples of one frame, in units of 1/65,536 cd/m2.
#[derive(Debug, Default)]
pub(crate) struct Levels {
    /// The samples under each photometric model.
    luminance: Vec<Vec<u32>>,
}

impl Levels {
    pub(crate) const fn from_luminance(luminance: Vec<Vec<u32>>) -> Self {
        Self { luminance }
    }
}

/// A rectangle of cells, its last column and row included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cells {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Cells {
    fn with(area: Option<Self>, column: usize, row: usize) -> Self {
        area.map_or(
            Self {
                left: column,
                top: row,
                right: column,
                bottom: row,
            },
            |area| Self {
                left: area.left.min(column),
                top: area.top.min(row),
                right: area.right.max(column),
                bottom: area.bottom.max(row),
            },
        )
    }
}

/// The turns of every sample under one critical difference. A sample turns up when its luminance
/// has risen by the critical difference from the lowest since it last turned down, and the other
/// way round, so its turns alternate. This is the reading of a transition between turning points.
#[derive(Debug)]
pub(crate) struct LitArea {
    /// The place of its photometric model in [`Levels`].
    pub(crate) photometry: usize,
    pub(crate) critical_difference: CriticalDifference,
    critical: FastCritical,
    /// No smaller change reaches the critical difference. `None` when none does.
    least_change: Option<u32>,
    /// The lowest and the highest luminance of each sample since it last turned. Empty before
    /// the first frame.
    lowest: Vec<u32>,
    highest: Vec<u32>,
    /// Every bit set for a sample that can turn up, and none for one that turned up last.
    can_rise: Vec<u32>,
    /// Every bit set for a sample that can turn down, and none for one that turned down last.
    can_fall: Vec<u32>,
    /// How many turns a sample keeps: one more than the transition limit.
    pub(crate) kept: usize,
    /// The frames of the last turns of each sample, `kept` a sample, 0 for none.
    turns: Vec<FrameNumber>,
    /// The place in `turns` of the oldest turn of each sample.
    oldest: Vec<u8>,
    /// The samples that turned up less those that turned down, since the first frame.
    lit: i64,
    /// Where samples turned up in the newest frame, and where they turned down.
    turned_up: Option<Cells>,
    turned_down: Option<Cells>,
}

impl LitArea {
    pub(crate) fn new(
        photometry: usize,
        critical_difference: CriticalDifference,
        kept: usize,
    ) -> Self {
        let critical = FastCritical::new(critical_difference);
        Self {
            photometry,
            critical_difference,
            critical,
            least_change: critical.min_change(),
            lowest: Vec::new(),
            highest: Vec::new(),
            can_rise: Vec::new(),
            can_fall: Vec::new(),
            kept,
            turns: Vec::new(),
            oldest: Vec::new(),
            lit: 0,
            turned_up: None,
            turned_down: None,
        }
    }

    /// Whether the first frame has initialized per-sample extrema.
    pub(crate) fn is_initialized(&self) -> bool {
        !self.lowest.is_empty()
    }

    /// Advances a frame whose sample luminances are identical to the previous frame.
    /// Once initialized, no sample can reach a new extremum or turn on an unchanged frame.
    pub(crate) fn repeat(&mut self) {
        self.turned_up = None;
        self.turned_down = None;
    }

    /// Takes the frame `number` with the luminance `levels` of `samples`.
    pub(crate) fn advance(&mut self, samples: &Samples, levels: &Levels, number: FrameNumber) {
        let count = samples.places.len();
        let now = &levels.luminance[self.photometry];
        self.turned_up = None;
        self.turned_down = None;
        let Some(least_change) = self.least_change else {
            return;
        };
        if self.lowest.is_empty() {
            self.lowest.clone_from(now);
            self.highest.clone_from(now);
            self.can_rise = vec![u32::MAX; count];
            self.can_fall = vec![u32::MAX; count];
            self.turns = vec![0; count * self.kept];
            self.oldest = vec![0; count];
            return;
        }
        for first in (0..count).step_by(SAMPLES_AT_ONCE) {
            let these = first..count.min(first + SAMPLES_AT_ONCE);
            let mut largest = 0;
            for ((((&now, lowest), highest), can_rise), can_fall) in now[these.clone()]
                .iter()
                .zip(&mut self.lowest[these.clone()])
                .zip(&mut self.highest[these.clone()])
                .zip(&self.can_rise[these.clone()])
                .zip(&self.can_fall[these.clone()])
            {
                *lowest = now.min(*lowest);
                *highest = now.max(*highest);
                largest = largest
                    .max((now - *lowest) & can_rise)
                    .max((*highest - now) & can_fall);
            }
            if largest >= least_change {
                for index in these {
                    // Most of them are nowhere near a turn.
                    let rise = (now[index] - self.lowest[index]) & self.can_rise[index];
                    let fall = (self.highest[index] - now[index]) & self.can_fall[index];
                    if rise.max(fall) >= least_change {
                        self.turn(samples.columns, index, now[index], number);
                    }
                }
            }
        }
    }

    /// Turns the sample at `index` when its luminance `now` is the critical difference away from
    /// its lowest or its highest.
    fn turn(&mut self, columns: usize, index: usize, now: u32, number: FrameNumber) {
        let up = self.can_rise[index] != 0 && self.critical.is_reached(self.lowest[index], now);
        let down = self.can_fall[index] != 0 && self.critical.is_reached(now, self.highest[index]);
        if !up && !down {
            return;
        }
        let area = if up {
            self.lit += 1;
            &mut self.turned_up
        } else {
            self.lit -= 1;
            &mut self.turned_down
        };
        *area = Some(Cells::with(*area, index % columns, index / columns));
        self.can_rise[index] = if up { 0 } else { u32::MAX };
        self.can_fall[index] = if up { u32::MAX } else { 0 };
        self.lowest[index] = now;
        self.highest[index] = now;
        let oldest = usize::from(self.oldest[index]);
        self.turns[index * self.kept + oldest] = number;
        self.oldest[index] =
            u8::try_from((oldest + 1) % self.kept).expect("a transition limit below 255");
    }

    /// How many samples turned more often than the transition limit since the frame
    /// `window_from`.
    fn over_the_transition_limit(&self, window_from: FrameNumber) -> u64 {
        self.turns
            .chunks_exact(self.kept)
            .zip(&self.oldest)
            .filter(|&(turns, &oldest)| turns[usize::from(oldest)] >= window_from)
            .count() as u64
    }
}

/// One swing of the lit area: it went up or down by more than the area limit.
#[derive(Clone, Copy, Debug)]
struct Swing {
    number: FrameNumber,
    at: FrameTime,
    /// The largest change so far, in samples.
    samples: u64,
    /// Where samples turned that way in the frame that took the swing over the area limit.
    cells: Option<Cells>,
}

/// The limits of a rule set for a swing.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SwingLimits {
    pub(crate) clause: &'static str,
    /// The share of the whole frame a swing has to exceed.
    pub(crate) frame: AreaLimit,
    /// The rule set's own area limit and the window it is a share of, which a swing has to
    /// exceed too, or `None` when it is `frame`.
    pub(crate) window: Option<(AreaLimit, Window)>,
    pub(crate) transitions: usize,
}

/// The possible flashes on moving objects of one rule set, with the warnings found so far.
#[derive(Debug)]
pub(crate) struct MovingFlashState {
    /// The index of the lit area it reads.
    pub(crate) lit_area: usize,
    limits: SwingLimits,
    /// Whether the lit area swung up last, or `None` before its first swing.
    up: Option<bool>,
    /// The smallest and the largest lit area since the last swing began. Before the first swing,
    /// since the first frame.
    smallest: i64,
    largest: i64,
    /// Where the newest swing began.
    from: i64,
    /// The swings of the counting window, oldest first.
    swings: VecDeque<Swing>,
    open: Option<Warning>,
    closed: Vec<Warning>,
}

impl MovingFlashState {
    pub(crate) fn new(lit_area: usize, limits: SwingLimits) -> Self {
        Self {
            lit_area,
            limits,
            up: None,
            smallest: 0,
            largest: 0,
            from: 0,
            swings: VecDeque::new(),
            open: None,
            closed: Vec::new(),
        }
    }

    /// Whether `count` samples are over the area limit.
    fn is_over_the_area_limit(&self, count: u64, samples: &Samples) -> bool {
        self.limits
            .frame
            .is_exceeded(count, samples.places.len() as u64)
            && self.limits.window.is_none_or(|(limit, window)| {
                limit.is_exceeded(samples.pixels(count), window.field_pixels())
            })
    }

    /// Takes the newest frame, which `lit_area` has taken. `window_from` is the oldest frame of
    /// the counting window that ends with it. Only a frame that `reports` can draw a warning, and
    /// `clip` gives the time a warning may name.
    pub(crate) fn track(
        &mut self,
        lit_area: &LitArea,
        samples: &Samples,
        (number, at): (FrameNumber, FrameTime),
        window_from: FrameNumber,
        reports: bool,
        clip: impl Fn(FrameTime) -> FrameTime,
    ) {
        self.swing(lit_area, samples, number, at);
        while self
            .swings
            .front()
            .is_some_and(|swing| swing.number < window_from)
        {
            self.swings.pop_front();
        }
        // Where enough pixels turn that often themselves, the count behind the verdict has seen
        // the flashes, whatever it made of them.
        let hidden = self.swings.len() > self.limits.transitions
            && !self
                .is_over_the_area_limit(lit_area.over_the_transition_limit(window_from), samples);
        if !(hidden && reports) {
            self.closed.extend(self.open.take());
            return;
        }
        let largest = self.swings.iter().map(|swing| swing.samples).max();
        let area_pixels = samples.pixels(largest.unwrap_or_default());
        let bounds = self
            .swings
            .iter()
            .filter_map(|swing| swing.cells)
            .map(|cells| samples.bounds(cells))
            .reduce(Bounds::union);
        let (Some(first), Some(bounds)) = (self.swings.front(), bounds) else {
            return;
        };
        let start = clip(first.at);
        // The first of these swings can belong to the warning before.
        if self.open.is_none()
            && self
                .closed
                .last()
                .is_some_and(|before| start.frame <= before.end.frame + 1)
        {
            self.open = self.closed.pop();
        }
        let open = self.open.get_or_insert(Warning {
            kind: WarningKind::MovingFlash,
            clause: self.limits.clause,
            start,
            end: at,
            area_pixels,
            region_pixels: samples.frame_pixels(),
            bounds,
        });
        open.end = at;
        open.area_pixels = open.area_pixels.max(area_pixels);
        open.bounds = open.bounds.union(bounds);
    }

    /// Adds a swing, or what the newest one grew by.
    fn swing(&mut self, lit_area: &LitArea, samples: &Samples, number: FrameNumber, at: FrameTime) {
        let lit = lit_area.lit;
        self.smallest = self.smallest.min(lit);
        self.largest = self.largest.max(lit);
        let rise = lit.abs_diff(self.smallest);
        let fall = self.largest.abs_diff(lit);
        let up = if self.up != Some(true) && self.is_over_the_area_limit(rise, samples) {
            true
        } else if self.up != Some(false) && self.is_over_the_area_limit(fall, samples) {
            false
        } else {
            let reached = if self.up == Some(true) {
                self.largest
            } else {
                self.smallest
            };
            if let Some(newest) = self.swings.back_mut() {
                newest.samples = newest.samples.max(reached.abs_diff(self.from));
            }
            return;
        };
        self.up = Some(up);
        let (from, change, cells) = if up {
            (self.smallest, rise, lit_area.turned_up)
        } else {
            (self.largest, fall, lit_area.turned_down)
        };
        self.from = from;
        self.smallest = lit;
        self.largest = lit;
        self.swings.push_back(Swing {
            number,
            at,
            samples: change,
            cells,
        });
    }

    /// The warnings, in order.
    pub(crate) fn finish(mut self) -> Vec<Warning> {
        self.closed.extend(self.open);
        self.closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::BAND_ROWS;

    #[test]
    fn band_samples_cover_every_grid_point_at_exact_band_offset() {
        let width = 320_usize;
        let height = 180_usize;
        let samples = Samples::of(FrameSize { width, height });
        let plane: Vec<u32> = (0..width * height)
            .map(|i| u32::try_from(i * 17 + 5).expect("fits u32"))
            .collect();
        let mut gathered = vec![0_u32; samples.count()];
        let mut seen = vec![false; samples.count()];
        let num_bands = height.div_ceil(BAND_ROWS);
        for band in 0..num_bands {
            let first = band * BAND_ROWS * width;
            for &(px_in_band, sample_idx) in samples.band_samples(band) {
                assert!(!seen[sample_idx], "duplicate sample index {sample_idx}");
                seen[sample_idx] = true;
                gathered[sample_idx] = plane[first + px_in_band];
            }
        }
        assert!(seen.iter().all(|&s| s), "all samples must be covered");
        let expected: Vec<u32> = samples
            .places
            .iter()
            .map(|&(col, row)| plane[row * width + col])
            .collect();
        assert_eq!(gathered, expected);
        let levels = Levels::from_luminance(vec![gathered]);
        assert_eq!(levels.luminance[0], expected);
    }

    #[test]
    fn a_frame_turns_the_same_samples_as_a_look_at_each_of_them() {
        let samples = Samples::of(FrameSize {
            width: 192,
            height: 108,
        });
        for rule_set in crate::rule_set::RULE_SETS {
            let critical_difference = rule_set.luminance_flash.critical_difference;
            let mut area = LitArea::new(0, critical_difference, 4);
            let mut plain = LitArea::new(0, critical_difference, 4);
            let step = area.least_change.expect("a difference that can be reached");
            for number in 1..=40 {
                // Changes just below, at and just above the least one, from dark to bright.
                let now: Vec<u32> = (0..samples.count())
                    .map(|sample| {
                        let mixed = mix((sample * 64) as u64 + u64::from(number));
                        let part = |shift: u32, of: u64| {
                            u32::try_from((mixed >> shift) % of).expect("a small number")
                        };
                        let base = u32::try_from(sample % 13).expect("a small number") * step;
                        base + part(0, 4) * (step / 2) + part(32, 3)
                    })
                    .collect();
                area.advance(&samples, &Levels::from_luminance(vec![now.clone()]), number);
                if plain.is_initialized() {
                    plain.repeat();
                    for (index, &now) in now.iter().enumerate() {
                        plain.lowest[index] = plain.lowest[index].min(now);
                        plain.highest[index] = plain.highest[index].max(now);
                        plain.turn(samples.columns, index, now, number);
                    }
                } else {
                    plain.advance(&samples, &Levels::from_luminance(vec![now]), number);
                }
                assert_eq!(area.lowest, plain.lowest, "frame {number}");
                assert_eq!(area.highest, plain.highest, "frame {number}");
                assert_eq!(area.turns, plain.turns, "frame {number}");
                assert_eq!(area.lit, plain.lit, "frame {number}");
                assert_eq!(area.oldest, plain.oldest, "frame {number}");
                assert_eq!(area.can_rise, plain.can_rise, "frame {number}");
                assert_eq!(area.can_fall, plain.can_fall, "frame {number}");
                assert_eq!(area.turned_up, plain.turned_up, "frame {number}");
                assert_eq!(area.turned_down, plain.turned_down, "frame {number}");
            }
            assert!(
                area.turns.iter().any(|&number| number > 0),
                "a sample turned"
            );
        }
    }

    #[test]
    fn read_from_planes_and_repeat_match_advance_exactly() {
        let width = 192_usize;
        let height = 108_usize;
        let samples = Samples::of(FrameSize { width, height });
        let plane0: Vec<u32> = (0..width * height)
            .map(|i| u32::try_from((i % 200) * 65_536).expect("fits u32"))
            .collect();
        let plane1: Vec<u32> = (0..width * height)
            .map(|i| u32::try_from(((i * 7) % 200) * 65_536).expect("fits u32"))
            .collect();
        let levels0 = samples.read_from_planes(&[Some(&plane0), None]);
        let levels1 = samples.read_from_planes(&[Some(&plane1), None]);
        assert_eq!(levels0.luminance[1], [] as [u32; 0]);
        assert_eq!(levels0.luminance[0].len(), samples.count());

        let crit = crate::rule_set::ITU_R_BT1702_3
            .luminance_flash
            .critical_difference;
        let mut fast = LitArea::new(0, crit, 4);
        let mut ref_area = LitArea::new(0, crit, 4);
        assert!(!fast.is_initialized());
        fast.advance(&samples, &levels0, 1);
        ref_area.advance(&samples, &levels0, 1);
        assert!(fast.is_initialized());

        // Repeated frame 2: `repeat()` must match `advance(&levels0, 2)` bit-for-bit.
        fast.repeat();
        ref_area.advance(&samples, &levels0, 2);
        assert_eq!(fast.lit, ref_area.lit);
        assert_eq!(fast.lowest, ref_area.lowest);
        assert_eq!(fast.highest, ref_area.highest);
        assert_eq!(fast.can_rise, ref_area.can_rise);
        assert_eq!(fast.can_fall, ref_area.can_fall);
        assert_eq!(fast.turns, ref_area.turns);
        assert_eq!(fast.oldest, ref_area.oldest);
        assert!(fast.turned_up.is_none() && ref_area.turned_up.is_none());
        assert!(fast.turned_down.is_none() && ref_area.turned_down.is_none());

        // Changed frame 3, then repeated frame 4.
        fast.advance(&samples, &levels1, 3);
        ref_area.advance(&samples, &levels1, 3);
        assert_eq!(fast.lit, ref_area.lit);
        assert_eq!(fast.turns, ref_area.turns);
        fast.repeat();
        ref_area.advance(&samples, &levels1, 4);
        assert_eq!(fast.lit, ref_area.lit);
        assert_eq!(fast.lowest, ref_area.lowest);
        assert_eq!(fast.highest, ref_area.highest);
        assert_eq!(fast.turns, ref_area.turns);
        assert!(fast.turned_up.is_none() && ref_area.turned_up.is_none());
        assert!(fast.turned_down.is_none() && ref_area.turned_down.is_none());
    }
}
