//! The marked picture of a failure: its first frame, darkened, with the pixels over the limit in
//! white, or the reason why the report has none. Why it looks like this:
//! `docs/adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md`.

use std::num::{NonZeroU32, NonZeroU64};
use std::sync::{Arc, OnceLock};

use super::ahead::Picture;
use super::format;
use super::palette::{MARKED, MARKED_GROUND};
use super::view::{Rectangle, StillView};
use super::{StillData, StillImage, ValidatedPngDataUri};
use crate::model::{Failure, FailureKind, Limit, Window};

/// What the report shows of the pixels over the limit at the first frame of one failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    /// The identifier of the rule set the failure belongs to.
    pub rule_set: String,
    /// The failure's position in the rule set's list of failures, from 0.
    pub failure: usize,
    /// The marked picture, or why there is none.
    pub picture: MarkPicture,
}

/// A marked picture or why there is none, which can still be missing when the writing of the report
/// starts. Every clone gives the same one. Why:
/// `docs/adr/0675-marked-pixels-are-counted-in-the-place-of-ended-replay-workers.md`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkPicture(Arc<OnceLock<Result<MarkedPicture, NotMarked>>>);

impl From<Result<MarkedPicture, NotMarked>> for MarkPicture {
    fn from(picture: Result<MarkedPicture, NotMarked>) -> Self {
        Self(Arc::new(OnceLock::from(picture)))
    }
}

impl MarkPicture {
    /// Gives the picture or the reason. Only the first call counts. Whoever makes a report with an
    /// empty one has to call this at some point, because the writer waits for it.
    pub fn set(&self, picture: Result<MarkedPicture, NotMarked>) {
        // The first one may be in the report already.
        let _ = self.0.set(picture);
    }

    /// The picture or the reason, when it is there.
    #[must_use]
    pub fn get(&self) -> Option<&Result<MarkedPicture, NotMarked>> {
        self.0.get()
    }

    /// Waits for the picture or the reason.
    #[must_use]
    pub fn wait(&self) -> &Result<MarkedPicture, NotMarked> {
        self.0.wait()
    }
}

/// The first frame of a failure with the pixels over the limit marked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkedPicture {
    /// The width of the picture, in its own pixels.
    pub width: NonZeroU32,
    /// The height of the picture, in its own pixels.
    pub height: NonZeroU32,
    /// The picture [`StillImage::with_marked_pixels`] gives.
    pub data_uri: ValidatedPngDataUri,
    /// The rectangle the failure's still frames outline, in the picture's own pixels.
    pub outline: Option<Window>,
    /// How many pixels of the video's frame were over the limit.
    pub pixels: u64,
    /// The flash areas of the check and of the second count, when they, their readings or the
    /// rectangles around them differ.
    pub areas: Option<TwoAreas>,
    /// The pixels of the video's frame.
    pub frame_pixels: NonZeroU64,
    /// The fewest transitions a marked pixel saw within the second up to the frame.
    pub transitions: u32,
}

impl MarkedPicture {
    pub(super) fn holds_its_outline(&self) -> bool {
        self.outline
            .is_none_or(|outline| super::fits(outline, self.width, self.height))
    }
}

/// The flash area at the first frame of a failure in the check and in the second count that the
/// marked pixels come from. Why they can differ:
/// `docs/adr/0676-pixels-are-marked-when-the-second-count-is-within-2-percent.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TwoAreas {
    /// The pixels that the check counted. The verdict rests on them.
    pub check: u64,
    /// The pixels that the second count found, measured as those of the check are. They can be as
    /// many when another reading or the rectangle around them differs.
    pub second_count: u64,
    /// Whether both are the pixels in the window that holds the most, not in the whole frame.
    pub in_window: bool,
}

/// Why a failure has no marked picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotMarked {
    /// Scene changes are counted over the whole picture.
    CountedOverTheWholePicture,
    /// A flash that moves is counted over other pixels at each change.
    MovesAcrossThePicture,
    /// The pattern check keeps the rectangle around a pattern, not its pixels.
    Pattern,
    /// A synchronized red flash is found by an area that changes together.
    ChangesTogether,
    /// The failure was found in the fields of an interlaced file.
    FoundInFields,
    /// The failure was found with the light of another display than the first.
    SeveralDisplays,
    /// The failure comes after those the caller marks for each rule set, this many.
    AfterTheFirst(NonZeroU32),
    /// The frames before the failure could not be read or counted again with the same result. The
    /// areas are there when the second count found one, too far from that of the check.
    NotCountedAgain(Option<TwoAreas>),
}

impl TwoAreas {
    fn place(self) -> &'static str {
        if self.in_window {
            " in the window with the most of them"
        } else {
            ""
        }
    }

    fn second_count_in_words(self) -> String {
        if self.second_count == self.check {
            "as many, which may not all be the same pixels".to_owned()
        } else {
            format::grouped(self.second_count)
        }
    }
}

impl NotMarked {
    pub(super) fn in_words(self) -> String {
        match self {
            Self::CountedOverTheWholePicture => {
                "No pixels are marked: scene changes are counted over the whole picture.".to_owned()
            }
            Self::MovesAcrossThePicture => {
                "No pixels are marked: this flash moves across the picture, so each of its changes \
                 is on other pixels. The outline holds all of them."
                    .to_owned()
            }
            Self::Pattern => {
                "No pixels are marked: seizurecheck keeps the rectangle around a pattern, which is \
                 outlined, not the pixels of the pattern."
                    .to_owned()
            }
            Self::ChangesTogether => {
                "No pixels are marked: this red flash is an area that changes together, not a \
                 count for each pixel."
                    .to_owned()
            }
            Self::FoundInFields => {
                "No pixels are marked: seizurecheck marks them for failures found in the frames as \
                 decoded, not for those found in the fields."
                    .to_owned()
            }
            Self::SeveralDisplays => {
                "No pixels are marked: seizurecheck marks them only when it measures the file on \
                 one display."
                    .to_owned()
            }
            Self::AfterTheFirst(marked) => format!(
                "No pixels are marked: seizurecheck marks them for the first {marked} failures of \
                 each rule set whose pixels it can mark."
            ),
            Self::NotCountedAgain(areas) => {
                let reason = "No pixels are marked: seizurecheck could not count the frames before \
                              this failure a second time with the same result.";
                match areas {
                    None => reason.to_owned(),
                    Some(areas) => format!(
                        "{reason} The check counted {} pixels over the limit{}, the second count {}.",
                        format::grouped(areas.check),
                        areas.place(),
                        areas.second_count_in_words(),
                    ),
                }
            }
        }
    }
}

impl StillImage {
    /// The image in dark grey, with the pixels `marked` holds true for in white. The grey is so
    /// dark that white stands out from every pixel of it.
    ///
    /// # Panics
    ///
    /// Panics when `marked` has another length than the image has pixels.
    #[must_use]
    pub fn with_marked_pixels(&self, marked: &[bool]) -> Self {
        let pixels = self.rgb.as_chunks::<3>().0;
        assert_eq!(pixels.len(), marked.len(), "one mark for each pixel");
        let rgb = pixels
            .iter()
            .zip(marked)
            .flat_map(|(&[red, green, blue], &marked)| {
                if marked {
                    return MARKED;
                }
                // The luma weights of BT.709 in 1/256, which add up to 256.
                let luma =
                    (54 * u32::from(red) + 183 * u32::from(green) + 19 * u32::from(blue)) / 256;
                let grey = luma * u32::from(MARKED_GROUND) / 255;
                [u8::try_from(grey).expect("no brighter than the brightest ground"); 3]
            })
            .collect();
        Self {
            width: self.width,
            height: self.height,
            rgb,
        }
    }
}

/// The marked picture of `failure` as the page shows it.
pub(super) fn view(marked: &MarkedPicture, failure: &Failure) -> StillView {
    let counted = match failure.kind {
        FailureKind::RedFlash => "transitions into or out of saturated red",
        _ => "luminance transitions",
    };
    let strength = match failure.limit {
        Limit::RelaxedStrength { .. } => ", one of them stronger than the limit",
        _ => "",
    };
    let picture = format!(
        "The first frame, {}, darkened, with the pixels over the limit in white",
        format::moment(failure.start)
    );
    let changes = format!(
        "at least {} {counted}{strength} in the second up to this frame",
        marked.transitions
    );
    let caption = match marked.areas {
        None => format!(
            "{picture}: {} pixels, {}% of the frame, each with {changes}",
            format::grouped(marked.pixels),
            format::percent_rounded_down(marked.pixels, marked.frame_pixels),
        ),
        Some(areas) => {
            // Each count gives the larger of two ways of counting, and each way can find pixels
            // that the other does not.
            let found = if areas.in_window || marked.pixels == areas.second_count {
                "of the second count"
            } else {
                "that the second count found in its two ways of counting"
            };
            format!(
                "{picture}. The check counted {} pixels over the limit{}, a second count {}. The \
                 white pixels are all {} {found}, {}% of the frame, each with {changes}",
                format::grouped(areas.check),
                areas.place(),
                areas.second_count_in_words(),
                format::grouped(marked.pixels),
                format::percent_rounded_down(marked.pixels, marked.frame_pixels),
            )
        }
    };
    StillView {
        data_uri: Picture::new(StillData::from_validated_uri(marked.data_uri.clone())),
        width: marked.width.get(),
        height: marked.height.get(),
        outline: marked.outline.map(Rectangle::from),
        caption,
    }
}

#[cfg(test)]
mod tests {
    use super::StillImage;
    use crate::html::palette::{MARKED, MARKED_GROUND};
    use std::num::NonZeroU32;

    #[test]
    fn marked_pixels_are_white_on_a_ground_no_brighter_than_the_palette_allows() {
        let image = StillImage {
            width: NonZeroU32::new(4).expect("not 0"),
            height: NonZeroU32::MIN,
            rgb: vec![255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 0, 255],
        };

        let marked = image.with_marked_pixels(&[false, false, false, true]);

        assert_eq!(marked.rgb[..3], [MARKED_GROUND; 3]);
        assert_eq!(marked.rgb[3..6], [0; 3]);
        assert_eq!(marked.rgb[6..9], [18; 3]);
        assert_eq!(marked.rgb[9..], MARKED);
        assert_eq!((marked.width, marked.height), (image.width, image.height));
    }
}
