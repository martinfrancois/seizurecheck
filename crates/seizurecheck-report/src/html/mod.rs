//! The HTML report: one file for people, with no script and nothing that moves.
//!
//! `view` turns a [`Report`] into strings and drawing coordinates, and the template
//! `templates/report.html` lays them out. The template escapes every value it prints, so a value
//! from the input file can't add markup. Why it is built this way is in
//! `docs/adr/0062-html-report-is-one-templated-file-with-stills-from-the-caller.md`.

mod brief;
mod format;
mod palette;
mod view;

pub(crate) use view::repository_url;

use std::collections::BTreeMap;
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::thread;

use askama::Template as _;
use base64::Engine as _;

use crate::ReportError;
use crate::model::{
    Area, EmptyFrameSlots, Failure, FailureKind, Interpretation, Measurement, PhotometricModel,
    Report, RuleSetResult, Time, TimeRange, UnstatedLength, ViewingCondition, Warning, Window,
};

/// A still frame from a failure, decoded by the caller. The report never decodes video.
#[derive(Debug, Clone, PartialEq)]
pub struct Still {
    /// The identifier of the rule set the failure belongs to.
    pub rule_set: String,
    /// The failure's position in the rule set's list of failures, from 0.
    pub failure: usize,
    /// When the frame is shown in the video.
    pub time: Time,
    /// The frame's pixels.
    pub image: StillImage,
    /// The failure's display focus or flash area, in the still's own pixels: a caller that scales the frame
    /// scales the outline with it.
    pub outline: Option<Window>,
}

/// An image of 8-bit sRGB pixels, row by row from the top left, three bytes per pixel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StillImage {
    /// Width in pixels.
    pub width: NonZeroU32,
    /// Height in pixels.
    pub height: NonZeroU32,
    /// Red, green and blue of each pixel.
    pub rgb: Vec<u8>,
}

impl Report {
    /// The report as one HTML file, with the given still frames next to their failures.
    ///
    /// # Errors
    ///
    /// Returns a [`ReportError`] when a still frame names a failure the report does not have,
    /// its pixel data does not match its size, or its outline reaches outside it.
    ///
    /// # Panics
    ///
    /// Never in practice: the template writes into a `String`, and every value it prints
    /// formats without error.
    pub fn to_html(&self, stills: &[Still]) -> Result<String, ReportError> {
        self.to_html_with_threads(stills, NonZeroUsize::MIN)
    }

    /// Like [`Self::to_html`], with independent PNG encoders for distinct images.
    ///
    /// # Errors
    ///
    /// The same invalid still frames as in [`Self::to_html`].
    ///
    /// # Panics
    ///
    /// The report template fails to render.
    pub fn to_html_with_threads(
        &self,
        stills: impl AsRef<[Still]>,
        threads: NonZeroUsize,
    ) -> Result<String, ReportError> {
        let page = self.page_with_pictures(stills.as_ref(), threads)?;
        // Owned thumbnails can be released before allocating the HTML.
        drop(stills);
        Ok(page.render().expect("the report template renders"))
    }

    fn page_with_pictures(
        &self,
        stills: &[Still],
        threads: NonZeroUsize,
    ) -> Result<view::Page, ReportError> {
        let mut entries = Vec::with_capacity(stills.len());
        let mut unique = BTreeMap::new();
        let mut images = Vec::new();
        for still in stills {
            let failures = self
                .rule_sets
                .iter()
                .find(|rule_set| rule_set.id == still.rule_set)
                .map_or(0, |rule_set| rule_set.failures.len());
            if still.failure >= failures {
                return Err(ReportError::StillForUnknownFailure {
                    rule_set: still.rule_set.clone(),
                    failure: still.failure,
                });
            }
            let source = self.presentation.as_ref().and_then(|presentation| {
                presentation
                    .failures
                    .iter()
                    .find(|failure| {
                        failure.rule_set == still.rule_set
                            && failure.failure == still.failure as u64
                    })
                    .map(|failure| &failure.still)
            });
            if source.is_some_and(|source| {
                source.time.cmp_exact(still.time) != std::cmp::Ordering::Equal
            }) {
                return Err(ReportError::Presentation {
                    reason: "the HTML still must have its reported presentation time",
                });
            }
            validate_still(still)?;
            let image = &still.image;
            let key = (image.width, image.height, image.rgb.as_slice());
            let index = *unique.entry(key).or_insert_with(|| {
                images.push(image);
                images.len() - 1
            });
            entries.push((still, source, index));
        }
        let urls = encode_images(&images, threads);
        let encoded: Vec<_> = entries
            .into_iter()
            .map(|(still, source, index)| view::EncodedStill {
                still,
                source,
                data_uri: Arc::clone(&urls[index]),
            })
            .collect();
        Ok(view::Page::new(self, &encoded))
    }
}

impl Measurement {
    /// The measurement in the words of the HTML report, for example "at least 7 transitions in
    /// one second (the limit is 6; more than 6 fails)". A summary that prints these words says
    /// the same as the report.
    #[must_use]
    pub fn in_words(&self) -> String {
        view::measurement(self)
    }
}

impl Area {
    /// The area in the words of the HTML report, for example "100% of the frame (the limit is
    /// 25%; more than 25% fails)".
    #[must_use]
    pub fn in_words(&self) -> String {
        view::area(self)
    }
}

impl Time {
    /// The time as the HTML report writes it, `m:ss.hh`, rounded down to the hundredth of a
    /// second.
    #[must_use]
    pub fn in_words(self) -> String {
        format::time(self)
    }
}

impl TimeRange {
    /// The note the HTML report starts with, for example "Only part of the file was checked:
    /// from 0:02.00 to 0:05.00. seizurecheck read from 0:00.85, so that the flashes and patterns
    /// just before the range count. Each verdict covers this time range only and says nothing
    /// about the rest of the file. A check of the whole file can give another result in this time
    /// range."
    #[must_use]
    pub fn in_words(self) -> String {
        view::time_range_note(self)
    }

    /// The time range in the brief words of the terminal summary, for example "0:02.00–0:05.00
    /// only, read from 0:00.85; the verdicts say nothing about the rest of the file, and a
    /// check of the whole file can differ in this range".
    #[must_use]
    pub fn in_brief_words(self) -> String {
        brief::time_range(self)
    }

    /// The sentences of [`TimeRange::in_words`], each on its own.
    #[must_use]
    pub fn in_sentences(self) -> [String; 4] {
        view::time_range_sentences(self)
    }
}

/// The sentence of the HTML report that says how transitions, which the measurements count, make
/// flashes, which the standards and most readers speak of.
pub const TRANSITIONS_MAKE_FLASHES: &str = view::TRANSITIONS_MAKE_FLASHES;

/// How many rule sets were checked and how many of them fail and pass, in the words the HTML
/// report opens with, for example "6 rule sets checked: 6 fail, 0 pass."
#[must_use]
pub fn verdict_counts_in_words<'a>(
    rule_sets: impl IntoIterator<Item = &'a RuleSetResult>,
) -> String {
    view::counts(rule_sets)
}

impl UnstatedLength {
    /// The note the HTML report gives when the selected video stream has no verified length.
    #[must_use]
    pub fn in_words(&self) -> String {
        view::unstated_length_note(self)
    }
}

impl EmptyFrameSlots {
    /// The note the HTML report gives under its heading, for example "The frames sit on the
    /// grid of 25 frames per second, and one slot of that grid holds no frame, at 0:00.20. Each
    /// such slot lost its frame, ..."
    #[must_use]
    pub fn in_words(&self) -> String {
        view::empty_frame_slots_note(self)
    }
}

impl ViewingCondition {
    /// The viewing condition in the words of the HTML report, for example "a screen of 23in
    /// diagonal (509.2×286.4 mm), seen from 71cm (710 mm)".
    #[must_use]
    pub fn in_words(&self) -> String {
        view::viewing_description(self)
    }

    /// What the default viewing condition assumes, for example "the video fills a 1920 x 1080
    /// CSS-pixel display; patterns are seen from 3.2 to 9 picture heights", the part on patterns
    /// only when `patterns` is true, or `None` for a stated screen or a stated size shown at.
    #[must_use]
    pub fn assumption_in_words(&self, patterns: bool) -> Option<String> {
        view::viewing_assumption(self, patterns)
    }

    /// The viewing condition in the brief words of the terminal summary, for example "assumed
    /// 1920×1080 full screen, patterns seen from 3.2–9 screen heights away", with the distances
    /// of patterns only when `patterns` is true, "23in diagonal (509.2×286.4 mm), seen from
    /// 71cm (710 mm), as you stated", or "shown at 300×200 CSS pixels, as you stated".
    #[must_use]
    pub fn in_brief_words(&self, patterns: bool) -> String {
        brief::viewing(self, patterns)
    }
}

impl PhotometricModel {
    /// The model in the words of the HTML report, for example "a BT.1886 display, white at 200
    /// cd/m2".
    #[must_use]
    pub fn in_words(self) -> String {
        view::photometric_model(self)
    }
}

impl Failure {
    /// The limit the failure broke in the words of the HTML report, for example "Limit: the
    /// flashes of the relaxed tier", or `None` for the flash limit and the area of a pattern,
    /// which the measurements name.
    #[must_use]
    pub fn limit_in_words(&self) -> Option<String> {
        view::limit(self)
    }

    /// The failure's area with its label, for example "Flash area: 25.2% of the frame (the limit
    /// is 25%; more than 25% fails)".
    #[must_use]
    pub fn area_in_words(&self) -> String {
        view::labelled_area(self)
    }

    /// What the pattern check found in a failing pattern, one statement each, or none for a
    /// flash or a scene change.
    #[must_use]
    pub fn pattern_found_in_words(&self) -> Vec<String> {
        self.pattern
            .as_ref()
            .map(|found| view::pattern_found(found, &self.area))
            .unwrap_or_default()
    }

    /// How many of the failure's transitions are balanced in the words of the HTML report, for
    /// example "61% of the transitions of this failure are balanced", or `None` for a failure
    /// without the numbers and for one that names no interpretation.
    #[must_use]
    pub fn balanced_transitions_in_words(&self) -> Option<String> {
        view::balanced_transitions(self)
    }

    /// Which interpretations the failure rests on in the words of the HTML report, for example
    /// "This failure rests on one interpretation alone, and under its lenient reading seizurecheck
    /// would not report it: the 9 frames are 360 ms, 9 frames at 25 frames per second
    /// (nine-frames-are-360-ms)." `interpretations` is the list of the failure's rule set, which
    /// gives the words each interpretation is named by.
    #[must_use]
    pub fn lenient_readings_in_words(&self, interpretations: &[Interpretation]) -> String {
        view::lenient_readings(self, interpretations)
    }

    /// The failure in the brief words of the terminal summary: its kind and each measured value
    /// against its limit, for example "luminance flashes: 7+ transitions a second (max 6), 56.2%
    /// of the frame (max 25%)".
    #[must_use]
    pub fn in_brief_words(&self) -> String {
        brief::failure(self)
    }

    /// What the HTML report says of a failure whose clause is a recommendation, or `None`.
    #[must_use]
    pub fn recommendation_in_words(&self) -> Option<&'static str> {
        self.recommendation.then_some(view::RECOMMENDATION)
    }
}

impl RuleSetResult {
    /// The verdict under the lenient readings seizurecheck evaluates in the words of the HTML
    /// report, or `None` for a pass.
    #[must_use]
    pub fn verdict_under_lenient_readings_in_words(&self) -> Option<&'static str> {
        view::verdict_under_lenient_readings(self)
    }

    /// The failures from the earliest start to the latest. A result lists its flash failures
    /// before its pattern failures; failures that start at the same time keep that order.
    #[must_use]
    pub fn failures_in_time_order(&self) -> Vec<&Failure> {
        let mut failures: Vec<&Failure> = self.failures.iter().collect();
        failures.sort_by(|first, second| first.start.cmp_exact(second.start));
        failures
    }
}

impl Warning {
    /// The warning in the brief words of the terminal summary: what it means and its area,
    /// for example "warning: flashing within the limits only under the relaxed tier, on 100% of
    /// the frame (limit 25%)".
    #[must_use]
    pub fn in_brief_words(&self) -> String {
        brief::warning(self)
    }

    /// The warning in the words of the HTML report: its kind, span, what it means, its clause
    /// and its area.
    #[must_use]
    pub fn in_words(&self) -> String {
        view::warning_text(self)
    }
}

impl FailureKind {
    /// The kind as the HTML report heads its failures, for example "Luminance flashes".
    #[must_use]
    pub fn in_words(self) -> &'static str {
        view::kind_label(self)
    }
}

fn validate_still(still: &Still) -> Result<(), ReportError> {
    let image = &still.image;
    let expected = u64::from(image.width.get()) * u64::from(image.height.get()) * 3;
    if u64::try_from(image.rgb.len()).ok() != Some(expected) {
        return Err(ReportError::StillSizeMismatch {
            rule_set: still.rule_set.clone(),
            failure: still.failure,
        });
    }
    if still.outline.is_some_and(|outline| !fits(outline, image)) {
        return Err(ReportError::OutlineOutsideStill {
            rule_set: still.rule_set.clone(),
            failure: still.failure,
        });
    }
    Ok(())
}

/// The caller handles one batch, and also picks up any batch whose worker could not start.
fn encode_images(images: &[&StillImage], threads: NonZeroUsize) -> Vec<Arc<str>> {
    fn encode(batch: &[&StillImage]) -> Vec<Arc<str>> {
        batch
            .iter()
            .map(|image| Arc::from(png_data_uri(image)))
            .collect()
    }

    // Cap temporary PNG buffers as well as the number of workers.
    let chunk = images.len().div_ceil(threads.get().min(12)).max(1);
    if images.len() <= chunk {
        return encode(images);
    }
    thread::scope(|scope| {
        let (first, others) = images.split_at(chunk);
        let batches: Vec<_> = others
            .chunks(chunk)
            .map(|batch| {
                let worker = thread::Builder::new().spawn_scoped(scope, move || encode(batch));
                (batch, worker)
            })
            .collect();
        let mut urls = encode(first);
        for (batch, worker) in batches {
            urls.extend(match worker {
                Ok(handle) => handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
                Err(_) => encode(batch),
            });
        }
        urls
    })
}

/// The still frame as a `data:` address of a PNG image, so the report needs no other file.
fn png_data_uri(image: &StillImage) -> String {
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, image.width.get(), image.height.get());
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        // A plain PNG has one frame; the encoder writes an animation only when asked to.
        let mut writer = encoder
            .write_header()
            .expect("writing a PNG header to memory can't fail");
        writer
            .write_image_data(&image.rgb)
            .expect("the pixel data was checked against the size");
    }
    let base64 = base64::engine::general_purpose::STANDARD.encode(&png);
    format!("data:image/png;base64,{base64}")
}

fn fits(outline: Window, image: &StillImage) -> bool {
    u64::from(outline.x) + u64::from(outline.width.get()) <= u64::from(image.width.get())
        && u64::from(outline.y) + u64::from(outline.height.get()) <= u64::from(image.height.get())
}
