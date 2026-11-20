//! Red transition detection: whether a pixel changed between a saturated red
//! and a colour far enough from it on the CIE 1976 u'v' diagram.
//!
//! The rule is decided in
//! `docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md`.

use super::clock::FrameNumber;
use super::detection::Direction;
use crate::photometry::Photometer;
use crate::rule_set::ChromaticityDistance;

/// What the red test reads of one frame under one photometric model.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RedPlanes<'a> {
    /// Whether each pixel is a saturated red.
    pub(crate) saturated_red: &'a [bool],
    /// The R'G'B' code values of each pixel, which its chromaticity comes
    /// from.
    pub(crate) code_values: &'a [[u16; 3]],
}

impl RedPlanes<'_> {
    /// The `pixels` pixels of the planes from `first` on.
    pub(crate) fn band(self, first: usize, pixels: usize) -> Self {
        Self {
            saturated_red: &self.saturated_red[first..][..pixels],
            code_values: &self.code_values[first..][..pixels],
        }
    }
}

/// A red transition of one pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RedTransition {
    direction: Direction,
    /// Whether the colour on the other side of the saturated red is black,
    /// which has no chromaticity.
    against_black: bool,
}

/// The red transition of `pixel` at the newest frame, if it has one.
///
/// A red transition needs an earlier frame, among those a luminance
/// transition is compared with, at which the pixel was on the other side of
/// the saturated-red test and far from its colour now. The newest such frame
/// decides. Chromaticity is measured only once the saturated-red flags
/// differ, which is rare, so a frame without red costs one comparison per
/// pixel and earlier frame.
///
/// A pixel whose code values are the same as in the frame before has no
/// transition at this frame, although the earlier frame is still among
/// those. The transition is dated at the frames in which the pixel
/// changes, which is what the admission rules compare between pixels:
/// without this, the synchrony gate adds a pixel that turned red up to 66 ms
/// ago to an area that changes now. See
/// `docs/adr/0071-a-transition-is-dated-at-the-frames-in-which-the-pixel-changes.md`.
fn transition(
    pixel: usize,
    now: RedPlanes<'_>,
    earlier: &[RedPlanes<'_>],
    photometer: &Photometer,
    distance: ChromaticityDistance,
) -> Option<RedTransition> {
    let red = now.saturated_red[pixel];
    let before = earlier.first()?;
    if before.code_values[pixel] == now.code_values[pixel] {
        return None;
    }
    let mut colour_now = None;
    for frame in earlier {
        if frame.saturated_red[pixel] == red {
            continue;
        }
        let colour =
            *colour_now.get_or_insert_with(|| photometer.chromaticity(now.code_values[pixel]));
        let colour_then = photometer.chromaticity(frame.code_values[pixel]);
        if distance.separates(colour, colour_then) {
            return Some(RedTransition {
                direction: if red {
                    Direction::Rising
                } else {
                    Direction::Falling
                },
                against_black: colour.is_none() || colour_then.is_none(),
            });
        }
    }
    None
}

/// What red detection found at one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Detected {
    /// Whether any pixel has a red transition.
    pub(crate) any: bool,
    /// Whether any red transition was between a saturated red and black.
    pub(crate) against_black: bool,
}

/// The red transition of every pixel of a band of the newest frame.
///
/// `now` holds the band at the newest frame and `earlier` the same band at
/// the earlier frames it is compared with, newest first. `transitions` gets one
/// transition or `None` per pixel of the band.
pub(crate) fn detect(
    now: RedPlanes<'_>,
    earlier: &[RedPlanes<'_>],
    photometer: &Photometer,
    distance: ChromaticityDistance,
    transitions: &mut [Option<Direction>],
) -> Detected {
    let mut detected = Detected::default();
    // Most frames have no pixel that changed sides of the saturated-red
    // test, and comparing whole bands finds that out faster than a pass over
    // the pixels.
    if earlier
        .iter()
        .all(|frame| frame.saturated_red == now.saturated_red)
    {
        transitions.fill(None);
        return detected;
    }
    for (pixel, transition_of_pixel) in transitions.iter_mut().enumerate() {
        let found = transition(pixel, now, earlier, photometer, distance);
        if let Some(found) = found {
            detected.any = true;
            detected.against_black |= found.against_black;
        }
        *transition_of_pixel = found.map(|found| found.direction);
    }
    detected
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Channel {
    Red,
    Green,
    Blue,
}

/// A monotone excursion in one linear-light component. The two fixed light
/// values can be recovered from the other components of the current sample.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ChannelLeg {
    origin: u16,
    /// The last frame before movement away from the extreme.
    pub(crate) origin_frame: FrameNumber,
    /// The newest break in the sequence of qualifying legs on this axis.
    pub(crate) continuous_from: FrameNumber,
    channel: Option<Channel>,
    origin_red: bool,
    emitted: bool,
}

impl ChannelLeg {
    fn advance(
        &mut self,
        before: [u16; 3],
        now: [u16; 3],
        before_red: bool,
        now_red: bool,
        number: FrameNumber,
        light: &[u32],
    ) -> Option<[u16; 3]> {
        let measured = |code| light[usize::from(code).min(light.len() - 1)];
        let changed = |i: usize| before[i] != now[i] && measured(before[i]) != measured(now[i]);
        let channel = match (changed(0), changed(1), changed(2)) {
            (false, false, false) => return None,
            (true, false, false) => Channel::Red,
            (false, true, false) => Channel::Green,
            (false, false, true) => Channel::Blue,
            _ => {
                self.continuous_from = number;
                self.channel = None;
                return None;
            }
        };
        let index = channel as usize;
        let previous = before[index];
        if self.channel != Some(channel)
            || (now[index] > previous && self.origin > previous)
            || (now[index] < previous && self.origin < previous)
        {
            if self.channel != Some(channel) || !self.emitted {
                self.continuous_from = number;
            }
            self.origin_frame = number - 1;
            self.channel = Some(channel);
            self.origin = previous;
            self.origin_red = before_red;
            self.emitted = false;
        }
        if self.emitted || self.origin_red == now_red {
            return None;
        }
        let mut origin = now;
        origin[index] = self.origin;
        Some(origin)
    }
}

/// Adds red transitions whose endpoints lie on one observed monotone RGB leg.
/// A change to a second channel ends the comparison at its previous sample.
pub(crate) fn detect_single_channel(
    number: FrameNumber,
    legs: &mut [ChannelLeg],
    before: RedPlanes<'_>,
    now: RedPlanes<'_>,
    photometer: &Photometer,
    distance: ChromaticityDistance,
    transitions: &mut [Option<Direction>],
) -> bool {
    let mut added = false;
    for (i, (leg, transition)) in legs.iter_mut().zip(transitions).enumerate() {
        let Some(origin) = leg.advance(
            before.code_values[i],
            now.code_values[i],
            before.saturated_red[i],
            now.saturated_red[i],
            number,
            photometer.table(),
        ) else {
            continue;
        };
        if let (Some(start), Some(end)) = (
            photometer.chromaticity(origin),
            photometer.chromaticity(now.code_values[i]),
        ) && distance.separates(Some(start), Some(end))
        {
            *transition = Some(if now.saturated_red[i] {
                Direction::Rising
            } else {
                Direction::Falling
            });
            leg.emitted = true;
            added = true;
        }
    }
    added
}
