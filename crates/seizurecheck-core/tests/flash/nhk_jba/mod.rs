//! The NHK/JBA guideline, revision of 1 April 2020. No published test media
//! exist for it, so every limit of the rule set has a test of its own here,
//! at the limit and on both sides of it.

mod critical_difference;
mod frame_rates;
mod hdr;
mod moving_in_relaxed_tier;
mod red;
mod red_in_relaxed_tier;
mod relaxed_tier;
mod results;
mod scene_changes;
mod sdr_video;
mod slow_inversions;
pub mod trace_scene;

use seizurecheck_core::analysis::{Analysis, Failure, Limit, RuleSetResult, Verdict, WarningKind};
use seizurecheck_core::rule_set::{FlashKind, NHK_JBA_2020, RULE_SETS, RuleSet, RuleSetId};
use seizurecheck_testgen::{ColourEncoding, Layer, Mask, Rational, VideoDefinition};

use crate::support::{Video, analyse, analyse_at_milliseconds};

/// A limit of the rule set that a video broke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    /// Rule 1 (1): more than 3 red flashes within one second.
    RedFlashes,
    /// Rule 1 (3): more than 3 luminance flashes within one second where vivid
    /// red is present in the flash area and denies the relaxed tier.
    LuminanceFlashes,
    /// Rule 1 (3): more than 5 flashes within one second.
    RelaxedFlashes,
    /// Rule 1 (3): a luminance change above 40 cd/m2.
    RelaxedStrength,
    /// Rule 1 (3): more than 2 seconds in a row.
    RelaxedDuration,
    /// Rule 2: more than 3 scene changes within one second.
    SceneChanges,
}

/// What the rule set found on a video.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// A pass without a warning.
    Nothing,
    /// A pass with the warning that the relaxed tier of rule 1 (3) was used.
    RelaxedTier,
    /// A fail, with the limits it broke in the order of the failures, each
    /// limit once.
    Broke(Vec<Broken>),
}

/// The result of the rule set on `definition`.
///
/// The rule set is analysed on its own and together with the others, where
/// it shares work. Both must give the same result, or the sharing is wrong.
pub fn result(definition: &VideoDefinition) -> RuleSetResult {
    result_with(|rule_sets| analyse(definition, rule_sets))
}

/// The result of the rule set on the frames of `definition` shown at the
/// millisecond `times`, analysed like [`result`].
pub fn result_at_milliseconds(definition: &VideoDefinition, times: &[i64]) -> RuleSetResult {
    result_with(|rule_sets| analyse_at_milliseconds(definition, times, rule_sets))
}

/// The result of the rule set from `analyse`, which analyses one video
/// against the rule sets it is given, alone and together with the others.
fn result_with(analyse: impl Fn(&[RuleSet]) -> Analysis) -> RuleSetResult {
    let alone = analyse(&[NHK_JBA_2020]);
    let together = analyse(&RULE_SETS);
    let shared = together
        .result(RuleSetId::NhkJba)
        .expect("a selected rule set");
    assert_eq!(
        &alone.results[0], shared,
        "the rule set gives another result on its own than together with the others"
    );
    alone
        .results
        .into_iter()
        .next()
        .expect("one selected rule set")
}

/// The limit a failure broke, as the tests name it.
pub fn broken(failure: &Failure) -> Broken {
    match (failure.kind, failure.limit) {
        (FlashKind::Red, Limit::Flashes) => Broken::RedFlashes,
        (FlashKind::Luminance, Limit::Flashes) => Broken::LuminanceFlashes,
        (FlashKind::Luminance, Limit::RelaxedFlashes) => Broken::RelaxedFlashes,
        (FlashKind::Luminance, Limit::RelaxedStrength) => Broken::RelaxedStrength,
        (FlashKind::Luminance, Limit::RelaxedDuration { .. }) => Broken::RelaxedDuration,
        (FlashKind::Luminance, Limit::SceneChanges) => Broken::SceneChanges,
        (kind, limit) => panic!("the rule set has no failure of a {kind} at {limit:?}"),
    }
}

/// What a result holds, as the tests name it.
pub fn found_in(result: &RuleSetResult) -> Found {
    let mut limits: Vec<Broken> = Vec::new();
    for failure in &result.failures {
        let limit = broken(failure);
        if !limits.contains(&limit) {
            limits.push(limit);
        }
    }
    // The warning of a small flash that is large in the view is no part of
    // the rules tested here.
    let mut warnings = result
        .warnings
        .iter()
        .filter(|warning| warning.kind != WarningKind::LargeInView)
        .peekable();
    let no_warning = warnings.peek().is_none();
    for warning in warnings {
        assert_eq!(warning.kind, WarningKind::RelaxedTier);
    }
    match (result.verdict, limits.is_empty(), no_warning) {
        (Verdict::Pass, true, true) => Found::Nothing,
        (Verdict::Pass, true, false) => Found::RelaxedTier,
        (Verdict::Fail, false, _) => Found::Broke(limits),
        (verdict, ..) => panic!(
            "a {verdict:?} with the failures {:?}: the verdict is a fail exactly when there is a \
             failure",
            result.failures
        ),
    }
}

/// What the rule set found on `definition`.
pub fn found(definition: &VideoDefinition) -> Found {
    found_in(&result(definition))
}

/// A video of 8-bit sRGB at `frame_rate` in which the first `area_pixels`
/// pixels of a `width` by `height` frame show `colours`, on a background of
/// the first of them.
pub fn video(
    frame_rate: (u32, u32),
    (width, height): (u32, u32),
    area_pixels: usize,
    colours: Vec<[u16; 3]>,
) -> Video {
    Video {
        width,
        height,
        bit_depth: 8,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate,
        background: colours[0],
        area_pixels,
        colours,
    }
}

/// What the rule set found on such a video.
pub fn found_on(
    frame_rate: (u32, u32),
    size: (u32, u32),
    area_pixels: usize,
    colours: Vec<[u16; 3]>,
) -> Found {
    found(&video(frame_rate, size, area_pixels, colours).definition())
}

/// One colour per frame for `frames` frames: `first`, and from each listed
/// frame on the colour listed with it.
pub fn steps(first: [u16; 3], changes: &[(usize, [u16; 3])], frames: usize) -> Vec<[u16; 3]> {
    (0..frames)
        .map(|frame| {
            changes
                .iter()
                .rev()
                .find(|&&(change, _)| change <= frame)
                .map_or(first, |&(_, colour)| colour)
        })
        .collect()
}

/// A video of 8-bit sRGB at 30 frames per second with several areas side by
/// side in row order: each shows its own colours on its number of pixels,
/// and the rest of the frame stays at `background`.
pub fn areas(
    size: (u32, u32),
    background: [u16; 3],
    areas: Vec<(usize, Vec<[u16; 3]>)>,
) -> VideoDefinition {
    areas_at(THIRTY, size, background, areas)
}

/// The same at `frame_rate`.
pub fn areas_at(
    (numerator, denominator): (u32, u32),
    (width, height): (u32, u32),
    background: [u16; 3],
    areas: Vec<(usize, Vec<[u16; 3]>)>,
) -> VideoDefinition {
    let pixels = usize::try_from(width * height).expect("a small frame");
    let mut from = 0;
    let layers = areas
        .into_iter()
        .map(|(count, colours)| {
            let covered = (0..pixels)
                .map(|pixel| (from..from + count).contains(&pixel))
                .collect();
            from += count;
            Layer {
                mask: Mask::new(width, height, covered).expect("one value per pixel"),
                colours: colours.into_iter().map(Some).collect(),
            }
        })
        .collect();
    VideoDefinition {
        width,
        height,
        bit_depth: 8,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate: Rational {
            numerator,
            denominator,
        },
        lead_in: 0,
        background,
        layers,
    }
}

/// 30 frames per second.
pub const THIRTY: (u32, u32) = (30, 1);

/// Eight by eight pixels: a quarter of the frame is 16 pixels.
pub const EIGHT_BY_EIGHT: (u32, u32) = (8, 8);

/// 8-bit sRGB grey 108, 29.99 cd/m2. With `GENTLE_BRIGHT` it makes a change
/// of 24.11 cd/m2: a transition, and within the 40 cd/m2 of the relaxed tier.
pub const GENTLE_DARK: [u16; 3] = [108, 108, 108];
/// 8-bit sRGB grey 142, 54.10 cd/m2.
pub const GENTLE_BRIGHT: [u16; 3] = [142, 142, 142];
