//! A flash that a rule set allows because it covers little of the frame,
//! and that still covers much of the view on the screen assumed. It draws a
//! warning and never changes a verdict, see
//! `docs/adr/0533-a-flash-within-the-area-limit-that-is-large-in-the-view-draws-a-warning.md`.

use super::counting::Bounds;
use crate::analysis::{FrameTime, Warning, WarningKind};

/// The warnings for one kind of flash of one rule set.
#[derive(Debug)]
pub(crate) struct LargeInView {
    clause: &'static str,
    /// The most pixels that are not yet large in the view.
    most_pixels: u64,
    /// The pixels of the frame.
    region_pixels: u64,
    open: Option<Warning>,
    closed: Vec<Warning>,
}

impl LargeInView {
    pub(crate) fn new(clause: &'static str, most_pixels: u64, region_pixels: u64) -> Self {
        Self {
            clause,
            most_pixels,
            region_pixels,
            open: None,
            closed: Vec::new(),
        }
    }

    /// Whether a flash of `pixels` is large in the view.
    pub(crate) fn is_large(&self, pixels: u64) -> bool {
        pixels > self.most_pixels
    }

    /// Takes in the frame at `at`, given its flash area and the rectangle
    /// around it where that is large in the view and the result reports the
    /// frame. A frame without one ends the warning.
    pub(crate) fn track(&mut self, at: FrameTime, large: Option<(u64, Bounds)>) {
        let Some((pixels, bounds)) = large else {
            self.closed.extend(self.open.take());
            return;
        };
        let open = self.open.get_or_insert(Warning {
            kind: WarningKind::LargeInView,
            clause: self.clause,
            start: at,
            end: at,
            area_pixels: pixels,
            region_pixels: self.region_pixels,
            bounds,
        });
        open.end = at;
        open.area_pixels = open.area_pixels.max(pixels);
        open.bounds = open.bounds.union(bounds);
    }

    /// The warnings in the order they begin.
    pub(crate) fn finish(mut self) -> Vec<Warning> {
        self.closed.extend(self.open.take());
        self.closed
    }
}
