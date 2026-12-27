//! The marked picture of a failure: its first frame, darkened, with the pixels over the limit in
//! white, or the reason why the report has none. Why it looks like this:
//! `docs/adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md`.

use std::num::{NonZeroU32, NonZeroU64};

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
    pub picture: Result<MarkedPicture, NotMarked>,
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
    /// The pixels of the video's frame.
    pub frame_pixels: NonZeroU64,
    /// The fewest transitions a marked pixel saw within the second up to the frame.
    pub transitions: u32,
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
    /// The frames before the failure could not be read or counted again with the same result.
    NotCountedAgain,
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
            Self::NotCountedAgain => {
                "No pixels are marked: seizurecheck could not count the frames before this failure \
                 a second time with the same result."
                    .to_owned()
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
    let caption = format!(
        "The first frame, {}, darkened, with the pixels over the limit in white: {} pixels, {}% of \
         the frame, each with at least {} {counted}{strength} in the second up to this frame",
        format::moment(failure.start),
        format::grouped(marked.pixels),
        format::percent_rounded_down(marked.pixels, marked.frame_pixels),
        marked.transitions,
    );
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
