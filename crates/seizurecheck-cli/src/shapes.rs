//! The frames a video is measured in once its picture changes size. Where the shape changes too, one
//! frame can't stand for two shapes under all rule sets:
//!
//! - WCAG and Trace look at a window of fixed size on the screen. They get each picture as large as
//!   the screen shows it, with its shape and with black beside it.
//! - The other rule sets limit a share of the picture. They get each picture stretched to fill the
//!   frame, so that every share stays as it is.
//!
//! With `--shown-at` a page draws every picture at the size given, so all rule sets get it stretched.
//!
//! The frame has the shape of the screen in both. Why:
//! `docs/adr/0613-a-video-whose-shape-changes-is-measured-in-frames-of-the-shape-of-the-screen.md`.

use seizurecheck_core::pattern::holds_every_coarse_stripe;
use seizurecheck_core::rule_set::{Region, RuleSet};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_decode::{Options, OtherShapes, PictureSize, PictureSizes};

use crate::mapping::Entry;

/// The most pixels a frame can have that holds pictures of several shapes. No picture that FFmpeg
/// decodes has more, and a size on a web page could otherwise ask for terabytes.
const MOST_PIXELS: u64 = 268_435_455;

/// The frames that hold every picture of a file whose picture size changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Frames {
    /// All pictures have one shape, and each is enlarged to this size.
    Picture(PictureSize),
    /// The shape changes, and the frames have the shape of the screen.
    Screen(PictureSize),
    /// The shape changes, and a web page stretches each picture to the size it shows the file at.
    Page(PictureSize),
}

/// Why no frames hold the pictures of a file whose shape changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoFrames {
    /// Its pictures have none, however it is seen.
    Refused(&'static str),
    /// The size or the distance the user stated leaves none.
    Unfinished(&'static str),
}

impl Frames {
    /// The frames for pictures of `sizes`, or why `rule_sets` have none under `viewing_condition`.
    /// `on_its_side` says that a player turns the stored picture by a quarter turn.
    pub(crate) fn holding(
        rule_sets: &[RuleSet],
        sizes: PictureSizes,
        on_its_side: bool,
        viewing_condition: ViewingCondition,
    ) -> Result<Self, NoFrames> {
        if sizes.have_one_shape() {
            return Ok(Self::Picture(sizes.largest));
        }
        let (width, height) = viewing_condition
            .screen_shape()
            .ok_or(NoFrames::Unfinished(
                "the shape of the picture changes within the video, and a diagonal does not say \
                 which shape the screen has. State the width and height of the screen",
            ))?;
        let screen = if on_its_side {
            (height, width)
        } else {
            (width, height)
        };
        let size = sizes.on_a_screen(screen);
        if u64::from(size.width) * u64::from(size.height) > MOST_PIXELS {
            let reason = "the shape of the picture changes within the video, and a frame of the \
                          shape it is shown in that holds every picture has more than 268,435,455 \
                          pixels, the most seizurecheck analyses";
            return Err(match viewing_condition {
                ViewingCondition::Default => NoFrames::Refused(reason),
                ViewingCondition::Stated(_) | ViewingCondition::ShownAt(_) => {
                    NoFrames::Unfinished(reason)
                }
            });
        }
        let shown = if on_its_side {
            (size.height, size.width)
        } else {
            (size.width, size.height)
        };
        let mut patterns = rule_sets.iter().filter_map(|rule_set| rule_set.pattern);
        let every_stripe_counts = patterns.all(|rule| {
            let pairs = rule.stationary_pairs.min(rule.changing_pairs);
            holds_every_coarse_stripe(viewing_condition, shown, pairs)
        });
        if !every_stripe_counts {
            return Err(NoFrames::Unfinished(
                "the shape of the picture changes within the video. seizurecheck stretches the \
                 pictures to one shape for the pattern rules, and at the stated size or distance \
                 stripes can get too wide to count. Check the file without a stated size or \
                 distance, or select only rule sets without a pattern rule",
            ));
        }
        Ok(match viewing_condition {
            ViewingCondition::ShownAt(_) => Self::Page(size),
            ViewingCondition::Default | ViewingCondition::Stated(_) => Self::Screen(size),
        })
    }
}

/// Rule sets that measure the same frames, and how the file is read into those.
#[derive(Clone, Debug)]
pub(crate) struct Reading {
    pub(crate) rule_sets: Vec<RuleSet>,
    pub(crate) options: Options,
}

/// How each of `rule_sets` reads the file into `frames`, or as `options` say without any. The second
/// reading is there when the shape changes and the rule sets need the pictures in two ways.
pub(crate) fn readings(
    rule_sets: &[RuleSet],
    frames: Option<Frames>,
    options: &Options,
) -> (Reading, Option<Reading>) {
    let reading = |rule_sets, picture_size, other_shapes| Reading {
        rule_sets,
        options: Options {
            picture_size,
            other_shapes,
            ..options.clone()
        },
    };
    let size = match frames {
        None => {
            return (
                reading(rule_sets.to_vec(), None, OtherShapes::Refused),
                None,
            );
        }
        Some(Frames::Picture(size)) => {
            let enlarged = reading(rule_sets.to_vec(), Some(size), OtherShapes::Refused);
            return (enlarged, None);
        }
        Some(Frames::Page(size)) => {
            let stretched = reading(rule_sets.to_vec(), Some(size), OtherShapes::Stretched);
            return (stretched, None);
        }
        Some(Frames::Screen(size)) => Some(size),
    };
    let [windowed, whole] = read_on_their_own(rule_sets);
    let fitted = reading(windowed, size, OtherShapes::Fitted);
    let stretched = reading(whole, size, OtherShapes::Stretched);
    if stretched.rule_sets.is_empty() {
        (fitted, None)
    } else {
        let second = (!fitted.rule_sets.is_empty()).then_some(fitted);
        (stretched, second)
    }
}

/// The parts of `rule_sets` that can read the file on their own, as [`readings`] splits them.
pub(crate) fn read_on_their_own(rule_sets: &[RuleSet]) -> [Vec<RuleSet>; 2] {
    let (windowed, whole) = rule_sets.iter().copied().partition(has_a_window);
    [windowed, whole]
}

/// Whether the area limits of `rule_set` hold in a window on the screen.
fn has_a_window(rule_set: &RuleSet) -> bool {
    matches!(rule_set.luminance_flash.area.region, Region::Window { .. })
}

/// `entries` with those of another reading, in the order of `rule_sets`. Where both measured a rule set,
/// the other reading had the pictures in other colours, and its failures follow.
///
/// # Errors
///
/// When the report refuses to combine two results of a rule set.
pub(crate) fn joined(
    rule_sets: &[RuleSet],
    mut entries: Vec<Entry>,
    other: &[Entry],
) -> Result<Vec<Entry>, String> {
    for more in other {
        let Some(entry) = entries
            .iter_mut()
            .find(|entry| entry.result.id == more.result.id)
        else {
            entries.push(more.clone());
            continue;
        };
        entry.result = entry
            .result
            .clone()
            .measured_in_other_colours(more.result.clone())
            .map_err(|error| format!("the report is inconsistent: {error}"))?;
        entry.stills.extend_from_slice(&more.stills);
    }
    entries.sort_by_key(|entry| {
        rule_sets
            .iter()
            .position(|rule_set| rule_set.id.as_str() == entry.result.id)
    });
    Ok(entries)
}

/// How many failures `entries` list for each rule set of `other`.
pub(crate) fn listed_before(entries: &[Entry], other: &[Entry]) -> Vec<usize> {
    other
        .iter()
        .map(|more| {
            entries
                .iter()
                .find(|entry| entry.result.id == more.result.id)
                .map_or(0, |entry| entry.result.failures.len())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use seizurecheck_core::rule_set::{
        ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RuleSet, TRACE_2024, WCAG_2_3_1,
    };
    use seizurecheck_core::viewing_condition::{Length, LengthUnit, Screen, ViewingCondition};
    use seizurecheck_decode::{Options, OtherShapes, PictureSize, PictureSizes};

    use super::{Frames, NoFrames, Reading, readings};

    const SIZE: PictureSize = PictureSize {
        width: 640,
        height: 360,
    };

    /// How a reading brings pictures to its frames.
    type Way = (Option<PictureSize>, OtherShapes);

    /// The rule sets of each reading, with how it brings pictures to its frames.
    fn split(rule_sets: &[RuleSet], frames: Option<Frames>) -> Vec<(Vec<RuleSet>, Way)> {
        let (first, second) = readings(rule_sets, frames, &Options::default());
        std::iter::once(first)
            .chain(second)
            .map(|Reading { rule_sets, options }| {
                (rule_sets, (options.picture_size, options.other_shapes))
            })
            .collect()
    }

    #[test]
    fn one_shape_needs_one_reading() {
        let all = [WCAG_2_3_1, ITU_R_BT1702_3];
        assert_eq!(
            split(&all, None),
            [(all.to_vec(), (None, OtherShapes::Refused))]
        );
        assert_eq!(
            split(&all, Some(Frames::Picture(SIZE))),
            [(all.to_vec(), (Some(SIZE), OtherShapes::Refused))]
        );
    }

    #[test]
    fn a_shape_that_changes_is_fitted_for_a_window_and_stretched_for_a_share() {
        let windowed = vec![WCAG_2_3_1, TRACE_2024];
        let whole = vec![ISO_9241_391, ITU_R_BT1702_3, OFCOM_ANNEX_1, NHK_JBA_2020];
        let fitted = (windowed.clone(), (Some(SIZE), OtherShapes::Fitted));
        let stretched = (whole.clone(), (Some(SIZE), OtherShapes::Stretched));
        let frames = Some(Frames::Screen(SIZE));
        let all = [windowed.clone(), whole.clone()].concat();
        assert_eq!(split(&all, frames), [stretched.clone(), fitted.clone()]);
        assert_eq!(split(&windowed, frames), [fitted]);
        assert_eq!(split(&whole, frames), [stretched]);
    }

    #[test]
    fn a_page_stretches_every_picture() {
        let all = [WCAG_2_3_1, ITU_R_BT1702_3];
        assert_eq!(
            split(&all, Some(Frames::Page(SIZE))),
            [(all.to_vec(), (Some(SIZE), OtherShapes::Stretched))]
        );
    }

    const fn size(width: u32, height: u32) -> PictureSize {
        PictureSize { width, height }
    }

    fn both(one: PictureSize, other: PictureSize) -> PictureSizes {
        let mut sizes = PictureSizes::of(one);
        sizes.add(other);
        sizes
    }

    fn screen(distance: u32) -> ViewingCondition {
        ViewingCondition::stated(Screen::millimetres(480, 270), Length::millimetres(distance))
            .expect("a screen")
    }

    #[test]
    fn the_frames_have_the_shape_of_the_screen_as_the_picture_is_stored() {
        let sizes = both(size(640, 360), size(360, 640));
        let page = ViewingCondition::shown_at(300, 400).expect("a size above 0");
        let holding = |condition, on_its_side| {
            Frames::holding(&[ITU_R_BT1702_3], sizes, on_its_side, condition)
        };
        for (condition, on_its_side, expected) in [
            (
                ViewingCondition::Default,
                false,
                Frames::Screen(size(1137, 640)),
            ),
            (
                ViewingCondition::Default,
                true,
                Frames::Screen(size(640, 1137)),
            ),
            (screen(3000), false, Frames::Screen(size(1137, 640))),
            (screen(3000), true, Frames::Screen(size(640, 1137))),
            (page, false, Frames::Page(size(640, 853))),
            (page, true, Frames::Page(size(853, 640))),
        ] {
            assert_eq!(holding(condition, on_its_side), Ok(expected));
        }
        let one_shape = both(size(640, 360), size(1280, 720));
        for on_its_side in [false, true] {
            assert_eq!(
                Frames::holding(&[ITU_R_BT1702_3], one_shape, on_its_side, screen(600)),
                Ok(Frames::Picture(size(1280, 720)))
            );
        }
        let diagonal = Screen::Diagonal(Length::new(27, LengthUnit::Inch));
        let diagonal = ViewingCondition::stated(diagonal, Length::millimetres(600));
        let none = holding(diagonal.expect("a screen"), false).expect_err("no shape");
        assert!(
            matches!(none, NoFrames::Unfinished(why) if why.contains("a diagonal does not say")),
            "{none:?}"
        );
    }

    #[test]
    fn the_largest_frame_has_268_435_455_pixels() {
        let seen = |width, height, condition| {
            Frames::holding(
                &[WCAG_2_3_1],
                both(size(width, 1), size(1, height)),
                false,
                condition,
            )
        };
        let holding = |width, height| {
            let page = ViewingCondition::shown_at(width, height).expect("a size above 0");
            seen(width, height, page)
        };
        // 16,385 times 16,383 is one less than 16,384 times itself.
        assert_eq!(
            holding(16_385, 16_383),
            Ok(Frames::Page(size(16_385, 16_383)))
        );
        let none = holding(16_384, 16_384).expect_err("one pixel too many");
        let too_many = |why: &str| why.contains("more than 268,435,455 pixels");
        assert!(
            matches!(none, NoFrames::Unfinished(why) if too_many(why)),
            "{none:?}"
        );
        // 16 to 9 with a width of 30,000 pixels gives a height of 16,875.
        let none = seen(30_000, 1, ViewingCondition::Default).expect_err("too many pixels");
        assert!(
            matches!(none, NoFrames::Refused(why) if too_many(why)),
            "{none:?}"
        );
    }

    #[test]
    fn a_near_screen_has_no_frames_for_a_pattern_rule() {
        let sizes = both(size(640, 360), size(360, 640));
        let holding = |rule_sets: &[RuleSet], distance| {
            Frames::holding(rule_sets, sizes, false, screen(distance))
        };
        let frames = Ok(Frames::Screen(size(1137, 640)));
        assert_eq!(holding(&[WCAG_2_3_1, TRACE_2024], 600), frames);
        for rule_set in [ISO_9241_391, ITU_R_BT1702_3, OFCOM_ANNEX_1, NHK_JBA_2020] {
            let none = holding(&[WCAG_2_3_1, rule_set], 600).expect_err("too near");
            assert!(
                matches!(none, NoFrames::Unfinished(why) if why.contains("stripes can get too wide")),
                "{none:?}"
            );
            assert_eq!(holding(&[WCAG_2_3_1, rule_set], 3000), frames);
        }
    }
}
