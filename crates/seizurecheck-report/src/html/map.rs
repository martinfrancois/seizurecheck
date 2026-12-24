//! The flash map: where in the picture the counted transitions of the whole video lie, as white
//! squares over one darkened frame, with a legend in numbers. Why it looks like this:
//! `docs/adr/0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md`.

use std::fmt::Write as _;
use std::sync::Arc;

use super::{ValidatedPngDataUri, format};
use crate::model::{FlashMap, Report, Time};

/// How many sizes a square can have.
const STEPS: u32 = 5;

/// The part of a cell's side that the largest square fills, in percent, so that a gap of the
/// darkened frame stays between two of them.
const LARGEST: u32 = 90;

/// The side of a sample in the legend, on which every square starts at a whole number.
pub(super) const SAMPLE: u32 = 100;

/// The frame of the video that the flash maps are drawn over.
#[derive(Debug, Clone, PartialEq)]
pub struct MapFrame {
    /// When the frame is shown in the video.
    pub time: Time,
    /// The frame, which may be scaled down.
    pub data_uri: ValidatedPngDataUri,
}

/// The flash map of one rule set as the page shows it.
pub(super) struct MapView {
    pub(super) width: u32,
    pub(super) height: u32,
    /// The frame, on the first map of the page; the other maps repeat that one.
    pub(super) frame: Option<Arc<str>>,
    /// Whether the page has a frame to draw the maps over.
    pub(super) has_frame: bool,
    /// The squares, as the data of one SVG path.
    pub(super) squares: String,
    pub(super) caption: String,
    pub(super) legend: Vec<MapStep>,
}

/// One size of square in the legend.
pub(super) struct MapStep {
    /// The side of the square on a sample of [`SAMPLE`] by [`SAMPLE`], and how far it lies from
    /// the edges.
    pub(super) side: u32,
    pub(super) offset: u32,
    pub(super) label: String,
}

/// A cell with transitions: how many, over how many pixels.
#[derive(Clone, Copy)]
struct Amount {
    transitions: u64,
    pixels: u64,
}

impl Amount {
    fn per_pixel(self) -> f64 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a number to read, rounded to a few digits"
        )]
        let (transitions, pixels) = (self.transitions as f64, self.pixels as f64);
        transitions / pixels
    }

    fn is_more_than(self, other: Self) -> bool {
        u128::from(self.transitions) * u128::from(other.pixels)
            > u128::from(other.transitions) * u128::from(self.pixels)
    }

    /// The size of the square, from 1 to [`STEPS`], where `most` has the largest.
    fn step(self, most: Self) -> u32 {
        let part = u128::from(STEPS) * u128::from(self.transitions) * u128::from(most.pixels);
        let whole = u128::from(most.transitions) * u128::from(self.pixels);
        u32::try_from(part.div_ceil(whole)).expect("no more than the largest step")
    }
}

/// The flash map of a rule set of `report`, over `frame` when the caller has one. It holds the
/// picture of the frame when it is the `first` map of the page.
pub(super) fn view(
    map: &FlashMap,
    report: &Report,
    frame: Option<&MapFrame>,
    first: bool,
) -> MapView {
    let [width, height] = [report.video.width, report.video.height];
    let cell = map.cell_pixels.get();
    let mut cells = Vec::new();
    for row in 0..map.rows.get() {
        for column in 0..map.columns.get() {
            let transitions = map.transitions_at(column, row);
            if transitions > 0 {
                let [x, y] = [column * cell, row * cell];
                let size = [cell.min(width - x), cell.min(height - y)];
                let pixels = u64::from(size[0]) * u64::from(size[1]);
                let amount = Amount {
                    transitions,
                    pixels,
                };
                cells.push(([x, y], size, amount));
            }
        }
    }
    let most = cells
        .iter()
        .map(|&(_, _, amount)| amount)
        .reduce(|most, next| if next.is_more_than(most) { next } else { most });
    let mut squares = String::new();
    for &([x, y], [across, down], amount) in &cells {
        let step = amount.step(most.expect("a cell with transitions"));
        let part = f64::from(step * LARGEST) / f64::from(100 * STEPS);
        let [side, tall] = [across, down].map(|length| f64::from(length) * part);
        let left = f64::from(x) + (f64::from(across) - side) / 2.0;
        let top = f64::from(y) + (f64::from(down) - tall) / 2.0;
        let [left, top, side, tall] =
            [left, top, side, tall].map(|value| format::decimal(value, 2));
        write!(squares, "M{left} {top}h{side}v{tall}h-{side}z").expect("writes into a string");
    }
    let parts = u64::from(map.columns.get()) * u64::from(map.rows.get());
    let over = frame.map_or_else(String::new, |frame| {
        format!(
            ", over the darkened frame at {}",
            format::moment(frame.time)
        )
    });
    let what = if report.time_range.is_some() {
        "time range"
    } else {
        "video"
    };
    let caption = format!(
        "Where the picture flashed in the whole {what}{over}. The larger a square, the more \
         luminance and red transitions this rule set took into account in that part of the \
         picture. {} of {} parts have some. The map shows where flashing happened, not where the \
         video fails: many transitions can add up in a part without enough of the picture \
         flashing within one second. A cut to a brighter or darker scene adds transitions too. The \
         separate counts of scene changes, moving flashes and red areas are not in the map, so a \
         part without a square can still have flashed.",
        format::grouped(u64::try_from(cells.len()).expect("a count of cells")),
        format::grouped(parts),
    );
    MapView {
        width,
        height,
        frame: frame
            .filter(|_| first)
            .map(|frame| Arc::clone(&frame.data_uri.0)),
        has_frame: frame.is_some(),
        squares,
        caption,
        legend: most.map_or_else(Vec::new, |most| legend(most.per_pixel())),
    }
}

/// What each size of square stands for, when the largest amount is `most` transitions per pixel.
fn legend(most: f64) -> Vec<MapStep> {
    let bound = |step: u32| most * f64::from(step) / f64::from(STEPS);
    // Enough places for two digits of the smallest bound.
    let places = (0..12)
        .find(|&places| bound(1) * 10_f64.powi(places) >= 10.0)
        .unwrap_or(12);
    let places = usize::try_from(places).expect("a number of places");
    let words = |step| format::decimal(bound(step), places);
    (1..=STEPS)
        .map(|step| {
            let side = step * SAMPLE * LARGEST / (100 * STEPS);
            let label = if step == 1 {
                format!("up to {} transitions per pixel", words(1))
            } else {
                format!("{} to {}", words(step - 1), words(step))
            };
            MapStep {
                side,
                offset: (SAMPLE - side) / 2,
                label,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Amount, legend};

    #[test]
    fn the_largest_amount_has_the_largest_square_and_the_smallest_still_shows() {
        let amount = |transitions, pixels| Amount {
            transitions,
            pixels,
        };
        let most = amount(1_000, 100);
        let steps = [
            (1, 100),
            (200, 100),
            (201, 100),
            (999, 100),
            (1_000, 100),
            (500, 50),
        ]
        .map(|(transitions, pixels)| amount(transitions, pixels).step(most));
        assert_eq!(steps, [1, 1, 2, 5, 5, 5]);
    }

    #[test]
    fn the_legend_gives_the_bounds_of_each_square_in_numbers() {
        let labels =
            |most| -> Vec<String> { legend(most).into_iter().map(|step| step.label).collect() };
        assert_eq!(
            labels(8.0),
            [
                "up to 1.6 transitions per pixel",
                "1.6 to 3.2",
                "3.2 to 4.8",
                "4.8 to 6.4",
                "6.4 to 8"
            ]
        );
        assert_eq!(labels(0.05)[0], "up to 0.01 transitions per pixel");
        assert_eq!(labels(12_000.0)[4], "9600 to 12000");
    }
}
