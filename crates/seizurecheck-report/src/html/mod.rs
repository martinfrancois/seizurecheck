//! The HTML report: one file for people, with no script and nothing that moves.
//!
//! `view` turns a [`Report`] into strings and drawing coordinates, and the template
//! `templates/report.html` lays them out. The template escapes every value it prints, so a value
//! from the input file can't add markup. Why it is built this way is in
//! `docs/adr/0062-html-report-is-one-templated-file-with-stills-from-the-caller.md`.

mod brief;
mod format;
mod map;
mod marks;
mod palette;
mod view;

pub use map::MapFrame;
pub use marks::{Mark, MarkedPicture, NotMarked};
pub(crate) use view::{outside_the_time_range, repository_url};

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::File;
use std::io::{self, Read as _, Seek as _, SeekFrom};
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use askama::Template as _;
use base64::Engine as _;

use crate::ReportError;
use crate::model::{
    Area, DroppedPictures, EmptyFrameSlots, Failure, FailureKind, Interpretation, LargestFlashArea,
    Measurement, PhotometricModel, Report, RuleSetResult, StartLeftOut, Time, TimeRange,
    UnstatedLength, Video, ViewingCondition, Warning, Window,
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

/// A `data:image/png;base64,...` URI already validated as safe for direct embedding into the
/// HTML report, either because [`StillImage`] encoded it or because [`Self::parse`] checked it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedPngDataUri(Arc<str>);

impl ValidatedPngDataUri {
    /// Checks that `uri` is a `data:image/png;base64,...` URI containing only standard base64
    /// characters.
    #[must_use]
    pub fn parse(uri: Arc<str>) -> Option<Self> {
        is_valid_png_data_uri(&uri).then_some(Self(uri))
    }

    /// The underlying `data:image/png;base64,...` string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consumes the wrapper and returns the shared URI string.
    #[must_use]
    pub fn into_arc(self) -> Arc<str> {
        self.0
    }
}

/// Chunk size for streaming base64 encoding from raw or file-backed PNG bytes.
/// Must be a multiple of 3 so intermediate chunks emit no `=` padding.
const BASE64_STREAM_CHUNK: usize = 48 * 1024;

/// A pre-encoded PNG still frame ready to stream as a `data:image/png;base64,...` URI into an
/// HTML report without keeping the full base64 string in memory.
#[derive(Clone)]
pub struct StillData(StillDataRepr);

#[derive(Clone)]
enum StillDataRepr {
    InlineUri(Arc<str>),
    RawPng(Arc<[u8]>),
    SpilledPng {
        file: Arc<Mutex<File>>,
        offset: u64,
        len: u32,
    },
}

impl fmt::Debug for StillData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            StillDataRepr::InlineUri(uri) => f
                .debug_tuple("StillData::InlineUri")
                .field(&uri.len())
                .finish(),
            StillDataRepr::RawPng(bytes) => f
                .debug_tuple("StillData::RawPng")
                .field(&bytes.len())
                .finish(),
            StillDataRepr::SpilledPng { offset, len, .. } => f
                .debug_struct("StillData::SpilledPng")
                .field("offset", offset)
                .field("len", len)
                .finish_non_exhaustive(),
        }
    }
}

impl StillData {
    /// Wraps a pre-validated `data:image/png;base64,...` URI.
    #[must_use]
    pub fn from_validated_uri(uri: ValidatedPngDataUri) -> Self {
        Self(StillDataRepr::InlineUri(uri.0))
    }

    /// Wraps raw PNG bytes that will be base64-encoded on the fly when rendering HTML.
    #[must_use]
    pub fn from_png_bytes(bytes: Arc<[u8]>) -> Self {
        Self(StillDataRepr::RawPng(bytes))
    }

    /// References `len` raw PNG bytes starting at `offset` in a shared file, streamed and
    /// base64-encoded in fixed-size chunks when rendering HTML.
    #[must_use]
    pub fn from_png_file(file: Arc<Mutex<File>>, offset: u64, len: u32) -> Self {
        Self(StillDataRepr::SpilledPng { file, offset, len })
    }

    /// Returns `true` when this still's PNG bytes are stored in a backing spill file rather than
    /// retained in memory.
    #[must_use]
    pub fn is_spilled(&self) -> bool {
        matches!(self.0, StillDataRepr::SpilledPng { .. })
    }

    /// Materializes this still as a [`ValidatedPngDataUri`] in memory (used for single-image
    /// consumers such as the flash-map backdrop).
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`] when reading a file-backed PNG fails.
    pub fn to_validated_uri(&self) -> io::Result<ValidatedPngDataUri> {
        match &self.0 {
            StillDataRepr::InlineUri(uri) => Ok(ValidatedPngDataUri(Arc::clone(uri))),
            StillDataRepr::RawPng(bytes) => {
                let encoded_len = base64::encoded_len(bytes.len(), true).unwrap_or(0);
                let mut uri = String::with_capacity(DATA_URI_PREFIX.len() + encoded_len);
                uri.push_str(DATA_URI_PREFIX);
                base64::engine::general_purpose::STANDARD.encode_string(bytes, &mut uri);
                Ok(ValidatedPngDataUri(Arc::from(uri)))
            }
            StillDataRepr::SpilledPng { file, offset, len } => {
                let byte_len = usize::try_from(*len)
                    .map_err(|_| io::Error::other("spilled PNG length overflows usize"))?;
                let mut raw = vec![0_u8; byte_len];
                {
                    let mut guard = file
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    guard.seek(SeekFrom::Start(*offset))?;
                    guard.read_exact(&mut raw)?;
                }
                let encoded_len = base64::encoded_len(raw.len(), true).unwrap_or(0);
                let mut uri = String::with_capacity(DATA_URI_PREFIX.len() + encoded_len);
                uri.push_str(DATA_URI_PREFIX);
                base64::engine::general_purpose::STANDARD.encode_string(&raw, &mut uri);
                Ok(ValidatedPngDataUri(Arc::from(uri)))
            }
        }
    }
}

fn write_base64_chunk(chunk: &[u8], out: &mut [u8], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let written = base64::engine::general_purpose::STANDARD
        .encode_slice(chunk, out)
        .map_err(|_| fmt::Error)?;
    let text = std::str::from_utf8(&out[..written]).map_err(|_| fmt::Error)?;
    f.write_str(text)
}

impl fmt::Display for StillData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            StillDataRepr::InlineUri(uri) => f.write_str(uri),
            StillDataRepr::RawPng(bytes) => {
                f.write_str(DATA_URI_PREFIX)?;
                let mut encoded = vec![0_u8; BASE64_STREAM_CHUNK / 3 * 4 + 4];
                for chunk in bytes.chunks(BASE64_STREAM_CHUNK) {
                    write_base64_chunk(chunk, &mut encoded, f)?;
                }
                Ok(())
            }
            StillDataRepr::SpilledPng { file, offset, len } => {
                f.write_str(DATA_URI_PREFIX)?;
                let mut remaining = usize::try_from(*len).map_err(|_| fmt::Error)?;
                let mut pos = *offset;
                let mut raw = vec![0_u8; BASE64_STREAM_CHUNK.min(remaining)];
                let mut encoded = vec![0_u8; raw.len().div_ceil(3) * 4 + 4];
                let mut guard = file
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.seek(SeekFrom::Start(pos)).map_err(|_| fmt::Error)?;
                while remaining > 0 {
                    let take = remaining.min(raw.len());
                    guard.read_exact(&mut raw[..take]).map_err(|_| fmt::Error)?;
                    write_base64_chunk(&raw[..take], &mut encoded, f)?;
                    pos += u64::try_from(take).map_err(|_| fmt::Error)?;
                    remaining -= take;
                }
                let _ = pos;
                Ok(())
            }
        }
    }
}

impl StillImage {
    /// Encodes the image as raw PNG bytes into `png` (clearing any previous contents).
    ///
    /// # Panics
    ///
    /// Panics when `self.rgb.len()` does not match `self.width * self.height * 3`.
    pub fn encode_png_into(&self, png: &mut Vec<u8>) {
        png.clear();
        let mut encoder = png::Encoder::new(&mut *png, self.width.get(), self.height.get());
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        // A plain PNG has one frame; the encoder writes an animation only when asked to.
        let mut writer = encoder
            .write_header()
            .expect("writing a PNG header to memory can't fail");
        writer
            .write_image_data(&self.rgb)
            .expect("the pixel data was checked against the size");
    }

    /// Encodes the image as a `data:image/png;base64,...` URI using the report's PNG encoder.
    ///
    /// # Panics
    ///
    /// Panics when `self.rgb.len()` does not match `self.width * self.height * 3`.
    #[must_use]
    pub fn encode_png_data_uri(&self) -> Arc<str> {
        let mut png = Vec::new();
        png_data_uri_into(self, &mut png)
    }

    /// Encodes the image as a `data:image/png;base64,...` URI, reusing `scratch` for the
    /// temporary PNG bytes.
    ///
    /// # Panics
    ///
    /// Panics when `self.rgb.len()` does not match `self.width * self.height * 3`.
    #[must_use]
    pub fn encode_png_data_uri_with_scratch(&self, scratch: &mut Vec<u8>) -> Arc<str> {
        png_data_uri_into(self, scratch)
    }

    /// Encodes the image as a pre-validated PNG `data:` URI so the HTML writer does not need to
    /// re-scan the base64 bytes.
    ///
    /// # Panics
    ///
    /// Panics when `self.rgb.len()` does not match `self.width * self.height * 3`.
    #[must_use]
    pub fn encode_validated_png_data_uri(&self) -> ValidatedPngDataUri {
        ValidatedPngDataUri(self.encode_png_data_uri())
    }

    /// Like [`Self::encode_validated_png_data_uri`], reusing `scratch` for the temporary PNG
    /// bytes.
    ///
    /// # Panics
    ///
    /// Panics when `self.rgb.len()` does not match `self.width * self.height * 3`.
    #[must_use]
    pub fn encode_validated_png_data_uri_with_scratch(
        &self,
        scratch: &mut Vec<u8>,
    ) -> ValidatedPngDataUri {
        ValidatedPngDataUri(self.encode_png_data_uri_with_scratch(scratch))
    }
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
        self.to_html_with_marks(stills, &[], None, threads)
    }

    /// Like [`Self::to_html_with_threads`], with what each of `marks` says of the pixels over the
    /// limit at the first frame of its failure and with the flash maps drawn over `map_frame`.
    ///
    /// # Errors
    ///
    /// The same invalid still frames as in [`Self::to_html`], and a mark for a failure the report
    /// does not have or with an outline outside its picture.
    ///
    /// # Panics
    ///
    /// The report template fails to render.
    pub fn to_html_with_marks(
        &self,
        stills: impl AsRef<[Still]>,
        marks: &[Mark],
        map_frame: Option<&MapFrame>,
        threads: NonZeroUsize,
    ) -> Result<String, ReportError> {
        let page = self.page_with_pictures(stills.as_ref(), marks, map_frame, threads)?;
        // Owned thumbnails can be released before allocating the HTML.
        drop(stills);
        Ok(page.render().expect("the report template renders"))
    }

    /// Streams the HTML report directly to `writer` without buffering the whole document in memory.
    ///
    /// # Errors
    ///
    /// Returns `Err(ReportError)` for the same invalid still frames as in [`Self::to_html`],
    /// and `Ok(Err(io::Error))` when writing to `writer` fails.
    pub fn write_html_with_threads(
        &self,
        stills: impl AsRef<[Still]>,
        threads: NonZeroUsize,
        writer: &mut dyn io::Write,
    ) -> Result<io::Result<()>, ReportError> {
        let page = self.page_with_pictures(stills.as_ref(), &[], None, threads)?;
        drop(stills);
        Ok(page.write_into(writer))
    }

    /// Streams the HTML report directly to `writer` using still frames whose PNG `data:` URIs
    /// have already been encoded (for example via [`StillImage::encode_png_data_uri`]).
    ///
    /// Each item is `(rule_set, failure, time, width, height, outline, data_uri)`.
    ///
    /// # Errors
    ///
    /// Returns `Err(ReportError)` when a still names an unknown failure, disagrees with its
    /// reported presentation time, or has an outline reaching outside `(width, height)`.
    /// Returns `Ok(Err(io::Error))` when writing to `writer` fails.
    ///
    /// # Panics
    ///
    /// Panics if any `data_uri` is not a valid `data:image/png;base64,...` URI containing only
    /// standard base64 characters.
    pub fn write_html_with_encoded_stills<'a>(
        &self,
        stills: impl IntoIterator<
            Item = (
                &'a str,
                usize,
                Time,
                NonZeroU32,
                NonZeroU32,
                Option<Window>,
                Arc<str>,
            ),
        >,
        writer: &mut dyn io::Write,
    ) -> Result<io::Result<()>, ReportError> {
        let page = self.page_with_encoded_stills(stills)?;
        Ok(page.write_into(writer))
    }

    /// Validates pre-encoded still frames and returns a reusable writer closure that streams
    /// the HTML report directly to any [`io::Write`] without buffering the document in memory.
    ///
    /// Each item is `(rule_set, failure, time, width, height, outline, data_uri)`.
    ///
    /// # Errors
    ///
    /// Returns `Err(ReportError)` for the same invalid still frames as in
    /// [`Self::write_html_with_encoded_stills`].
    ///
    /// # Panics
    ///
    /// Panics if any `data_uri` is not a valid `data:image/png;base64,...` URI containing only
    /// standard base64 characters.
    #[expect(
        clippy::type_complexity,
        reason = "returns a boxed streaming writer closure without adding a new public wrapper type"
    )]
    pub fn html_writer_with_encoded_stills<'a>(
        &self,
        stills: impl IntoIterator<
            Item = (
                &'a str,
                usize,
                Time,
                NonZeroU32,
                NonZeroU32,
                Option<Window>,
                Arc<str>,
            ),
        >,
    ) -> Result<Box<dyn Fn(&mut dyn io::Write) -> io::Result<()> + Send + Sync>, ReportError> {
        let page = self.page_with_encoded_stills(stills)?;
        Ok(Box::new(move |writer: &mut dyn io::Write| {
            page.write_into(writer)
        }))
    }

    /// Like [`Self::write_html_with_encoded_stills`], accepting [`ValidatedPngDataUri`] values
    /// produced by [`StillImage::encode_validated_png_data_uri`] or [`ValidatedPngDataUri::parse`]
    /// so their base64 bytes are not re-scanned.
    ///
    /// # Errors
    ///
    /// Returns `Err(ReportError)` for the same invalid still frames as in
    /// [`Self::write_html_with_encoded_stills`], and `Ok(Err(io::Error))` when writing fails.
    pub fn write_html_with_validated_stills<'a>(
        &self,
        stills: impl IntoIterator<
            Item = (
                &'a str,
                usize,
                Time,
                NonZeroU32,
                NonZeroU32,
                Option<Window>,
                ValidatedPngDataUri,
            ),
        >,
        writer: &mut dyn io::Write,
    ) -> Result<io::Result<()>, ReportError> {
        let page = self.page_with_validated_stills(stills, &[], None)?;
        Ok(page.write_into(writer))
    }

    /// Like [`Self::html_writer_with_encoded_stills`], accepting [`ValidatedPngDataUri`] values
    /// so their base64 bytes are not re-scanned, with what each of `marks` says of the pixels
    /// over the limit at the first frame of its failure, and with the flash maps drawn over
    /// `map_frame`.
    ///
    /// # Errors
    ///
    /// Returns `Err(ReportError)` for the same invalid still frames as in
    /// [`Self::html_writer_with_encoded_stills`], and for a mark of a failure the report does not
    /// have or with an outline outside its picture.
    #[expect(
        clippy::type_complexity,
        reason = "returns a boxed streaming writer closure without adding a new public wrapper type"
    )]
    pub fn html_writer_with_validated_stills<'a>(
        &self,
        stills: impl IntoIterator<
            Item = (
                &'a str,
                usize,
                Time,
                NonZeroU32,
                NonZeroU32,
                Option<Window>,
                ValidatedPngDataUri,
            ),
        >,
        marks: &[Mark],
        map_frame: Option<&MapFrame>,
    ) -> Result<Box<dyn Fn(&mut dyn io::Write) -> io::Result<()> + Send + Sync>, ReportError> {
        let page = self.page_with_validated_stills(stills, marks, map_frame)?;
        Ok(Box::new(move |writer: &mut dyn io::Write| {
            page.write_into(writer)
        }))
    }

    /// Like [`Self::html_writer_with_validated_stills`], accepting [`StillData`] values that can
    /// stream raw or disk-spilled PNG bytes directly to the HTML writer without keeping base64
    /// strings in memory.
    ///
    /// # Errors
    ///
    /// Returns `Err(ReportError)` for the same invalid still frames and marks as in
    /// [`Self::html_writer_with_validated_stills`].
    #[expect(
        clippy::type_complexity,
        reason = "returns a boxed streaming writer closure without adding a new public wrapper type"
    )]
    pub fn html_writer_with_still_data<'a>(
        &self,
        stills: impl IntoIterator<
            Item = (
                &'a str,
                usize,
                Time,
                NonZeroU32,
                NonZeroU32,
                Option<Window>,
                StillData,
            ),
        >,
        marks: &[Mark],
        map_frame: Option<&MapFrame>,
    ) -> Result<Box<dyn Fn(&mut dyn io::Write) -> io::Result<()> + Send + Sync>, ReportError> {
        let page = self.page_with_still_data(stills, marks, map_frame)?;
        Ok(Box::new(move |writer: &mut dyn io::Write| {
            page.write_into(writer)
        }))
    }

    fn failure_and_presentation_tables(&self) -> FailureTables<'_> {
        let failure_counts: HashMap<&str, usize> = self
            .rule_sets
            .iter()
            .map(|rule_set| (rule_set.id.as_str(), rule_set.failures.len()))
            .collect();
        let mut presentation_sources: HashMap<(&str, usize), &crate::PresentationFailure> =
            HashMap::new();
        if let Some(presentation) = self.presentation.as_ref() {
            presentation_sources.reserve(presentation.failures.len());
            for failure in &presentation.failures {
                if let Ok(index) = usize::try_from(failure.failure) {
                    presentation_sources
                        .entry((failure.rule_set.as_str(), index))
                        .or_insert(failure);
                }
            }
        }
        (failure_counts, presentation_sources)
    }

    fn page_with_pictures(
        &self,
        stills: &[Still],
        marks: &[Mark],
        map_frame: Option<&MapFrame>,
        threads: NonZeroUsize,
    ) -> Result<view::Page, ReportError> {
        let (failure_counts, presentation_sources) = self.failure_and_presentation_tables();
        let mut entries = Vec::with_capacity(stills.len());
        let mut unique: HashMap<(NonZeroU32, NonZeroU32, u64), Vec<usize>> = HashMap::new();
        let mut images: Vec<&StillImage> = Vec::new();
        for still in stills {
            let failures = failure_counts
                .get(still.rule_set.as_str())
                .copied()
                .unwrap_or(0);
            if still.failure >= failures {
                return Err(ReportError::StillForUnknownFailure {
                    rule_set: still.rule_set.clone(),
                    failure: still.failure,
                });
            }
            let source = presentation_sources
                .get(&(still.rule_set.as_str(), still.failure))
                .map(|failure| source_of(failure, still.time))
                .transpose()?;
            validate_still(still)?;
            let image = &still.image;
            let hash = hash_bytes(&image.rgb);
            let bucket = unique.entry((image.width, image.height, hash)).or_default();
            let index =
                if let Some(&existing) = bucket.iter().find(|&&idx| images[idx].rgb == image.rgb) {
                    existing
                } else {
                    let idx = images.len();
                    images.push(image);
                    bucket.push(idx);
                    idx
                };
            entries.push((still, source, index));
        }
        let urls = encode_images(&images, threads);
        let encoded: Vec<_> = entries
            .into_iter()
            .map(|(still, source, index)| view::EncodedStill {
                rule_set: still.rule_set.as_str(),
                failure: still.failure,
                time: still.time,
                width: still.image.width,
                height: still.image.height,
                outline: still.outline,
                source,
                data_uri: StillData(StillDataRepr::InlineUri(Arc::clone(&urls[index]))),
            })
            .collect();
        self.check_marks(marks)?;
        Ok(view::Page::new(self, &encoded, marks, map_frame))
    }

    fn page_with_encoded_stills<'a>(
        &self,
        stills: impl IntoIterator<
            Item = (
                &'a str,
                usize,
                Time,
                NonZeroU32,
                NonZeroU32,
                Option<Window>,
                Arc<str>,
            ),
        >,
    ) -> Result<view::Page, ReportError> {
        self.page_with_encoded_stills_inner(stills, &[], None, true)
    }

    fn page_with_validated_stills<'a>(
        &self,
        stills: impl IntoIterator<
            Item = (
                &'a str,
                usize,
                Time,
                NonZeroU32,
                NonZeroU32,
                Option<Window>,
                ValidatedPngDataUri,
            ),
        >,
        marks: &[Mark],
        map_frame: Option<&MapFrame>,
    ) -> Result<view::Page, ReportError> {
        self.page_with_still_data(
            stills.into_iter().map(
                |(rule_set, failure, time, width, height, outline, data_uri)| {
                    (
                        rule_set,
                        failure,
                        time,
                        width,
                        height,
                        outline,
                        StillData::from_validated_uri(data_uri),
                    )
                },
            ),
            marks,
            map_frame,
        )
    }

    fn page_with_still_data<'a>(
        &self,
        stills: impl IntoIterator<
            Item = (
                &'a str,
                usize,
                Time,
                NonZeroU32,
                NonZeroU32,
                Option<Window>,
                StillData,
            ),
        >,
        marks: &[Mark],
        map_frame: Option<&MapFrame>,
    ) -> Result<view::Page, ReportError> {
        let (failure_counts, presentation_sources) = self.failure_and_presentation_tables();
        let mut encoded = Vec::new();
        for (rule_set, failure, time, width, height, outline, data_uri) in stills {
            let failures = failure_counts.get(rule_set).copied().unwrap_or(0);
            if failure >= failures {
                return Err(ReportError::StillForUnknownFailure {
                    rule_set: rule_set.to_owned(),
                    failure,
                });
            }
            let source = presentation_sources
                .get(&(rule_set, failure))
                .map(|presented| source_of(presented, time))
                .transpose()?;
            if outline.is_some_and(|outline| !fits(outline, width, height)) {
                return Err(ReportError::OutlineOutsideStill {
                    rule_set: rule_set.to_owned(),
                    failure,
                });
            }
            encoded.push(view::EncodedStill {
                rule_set,
                failure,
                time,
                width,
                height,
                outline,
                data_uri,
                source,
            });
        }
        self.check_marks(marks)?;
        Ok(view::Page::new(self, &encoded, marks, map_frame))
    }

    /// Refuses a mark for a failure the report does not have or with an outline outside its picture.
    fn check_marks(&self, marks: &[Mark]) -> Result<(), ReportError> {
        for mark in marks {
            let (rule_set, failure) = (mark.rule_set.clone(), mark.failure);
            let known = self
                .rule_sets
                .iter()
                .any(|result| result.id == rule_set && failure < result.failures.len());
            if !known {
                return Err(ReportError::StillForUnknownFailure { rule_set, failure });
            }
            if let Ok(marked) = &mark.picture
                && marked
                    .outline
                    .is_some_and(|outline| !fits(outline, marked.width, marked.height))
            {
                return Err(ReportError::OutlineOutsideStill { rule_set, failure });
            }
        }
        Ok(())
    }

    fn page_with_encoded_stills_inner<'a>(
        &self,
        stills: impl IntoIterator<
            Item = (
                &'a str,
                usize,
                Time,
                NonZeroU32,
                NonZeroU32,
                Option<Window>,
                Arc<str>,
            ),
        >,
        marks: &[Mark],
        map_frame: Option<&MapFrame>,
        validate_uris: bool,
    ) -> Result<view::Page, ReportError> {
        let (failure_counts, presentation_sources) = self.failure_and_presentation_tables();
        let mut checked_uris: HashSet<usize> = HashSet::new();
        let mut encoded = Vec::new();
        for (rule_set, failure, time, width, height, outline, data_uri) in stills {
            let failures = failure_counts.get(rule_set).copied().unwrap_or(0);
            if failure >= failures {
                return Err(ReportError::StillForUnknownFailure {
                    rule_set: rule_set.to_owned(),
                    failure,
                });
            }
            let source = presentation_sources
                .get(&(rule_set, failure))
                .map(|presented| source_of(presented, time))
                .transpose()?;
            if outline.is_some_and(|outline| !fits(outline, width, height)) {
                return Err(ReportError::OutlineOutsideStill {
                    rule_set: rule_set.to_owned(),
                    failure,
                });
            }
            if validate_uris {
                let addr = Arc::as_ptr(&data_uri).cast::<u8>().addr();
                if checked_uris.insert(addr) {
                    assert!(
                        is_valid_png_data_uri(&data_uri),
                        "pre-encoded still data_uri must be a valid data:image/png;base64,... URI"
                    );
                }
            }
            encoded.push(view::EncodedStill {
                rule_set,
                failure,
                time,
                width,
                height,
                outline,
                data_uri: StillData(StillDataRepr::InlineUri(data_uri)),
                source,
            });
        }
        self.check_marks(marks)?;
        Ok(view::Page::new(self, &encoded, marks, map_frame))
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
        view::time_range_note(&self)
    }

    /// The time range in the brief words of the terminal summary, for example "0:02.00–0:05.00
    /// only, read from 0:00.85; the verdicts say nothing about the rest of the file, and a
    /// check of the whole file can differ in this range".
    #[must_use]
    pub fn in_brief_words(self) -> String {
        brief::time_range(&self)
    }

    /// The sentences of [`TimeRange::in_words`], each on its own.
    #[must_use]
    pub fn in_sentences(self) -> [String; 4] {
        view::time_range_sentences(&self)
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

impl Video {
    /// The video in the brief words of the terminal summary, for example "25 frames over
    /// 0:01.00, 100×64, 25 fps, top field first, mpeg2video in mxf". The HTML report gives the
    /// same facts in its "About this report" box. For a check of a time range, the frames are
    /// the ones measured and the length is the file's, as in "75 frames measured, file 0:10.00
    /// long".
    #[must_use]
    pub fn in_brief_words(&self, of_a_time_range: bool) -> String {
        brief::video(self, of_a_time_range)
    }
}

impl StartLeftOut {
    /// What the HTML report and the terminal summary say about it, for example "the first
    /// 0:00.44 of the video, which predicts from pictures the file does not hold, ..."
    #[must_use]
    pub fn in_words(&self) -> String {
        view::start_left_out_note(self)
    }
}

impl DroppedPictures {
    /// What the HTML report and the terminal summary say about them, for example "3 pictures that
    /// FFmpeg dropped at 0:00.96, where the video goes on with a new sequence, ..." `in_range` says
    /// whether the verdicts cover a time range of the video alone.
    #[must_use]
    pub fn in_words(&self, in_range: bool) -> String {
        view::dropped_pictures_note(self, in_range)
    }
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
    /// CSS-pixel display; patterns are seen from 3 to 9 picture heights", the part on patterns
    /// only when `patterns` is true, or `None` for a stated screen or a stated size shown at.
    #[must_use]
    pub fn assumption_in_words(&self, patterns: bool) -> Option<String> {
        view::viewing_assumption(self, patterns)
    }

    /// The viewing condition in the brief words of the terminal summary, for example "assumed
    /// 1920×1080 full screen, patterns seen from 3–9 screen heights away", with the distances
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
    /// flash or a scene change. The report's viewing condition and video tell us which views
    /// give the cycles per degree and whether the page stretches the picture. On a stretched
    /// picture these figures are bounds.
    #[must_use]
    pub fn pattern_found_in_words(
        &self,
        viewing_condition: &ViewingCondition,
        video: &Video,
    ) -> Vec<String> {
        self.pattern.as_ref().map_or_default(|found| {
            view::pattern_found(
                found,
                &self.area,
                viewing_condition,
                viewing_condition.stretches(video),
            )
        })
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

    /// The frames the failure spans, the last one included, with their timecodes where the file
    /// states a timecode, for example "timecode 10:00:01:00–10:00:02:24, frames 25–74 (50
    /// frames)". For a failure past the first pass of a looping animated image, where it lies in
    /// the file, for example "in the second pass, 0:00.10 to 0:00.50 of the file". `None` for any
    /// other video without a frame rate.
    #[must_use]
    pub fn frames_in_words(&self) -> Option<String> {
        brief::frames_of(self.start, self.end)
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

    /// The stricter sides every failure rests on in the words of the verdict line, for example
    /// "every failure rests on the stricter side seizurecheck takes where the text is silent: the
    /// allowance applies only when the rises and the falls are both far enough apart
    /// (ofcom-pacing-follows-from-the-count)". `None` for a pass, for a fail with a failure
    /// that rests on none of them, and for a fail that leaves flashes that move elsewhere out of
    /// its failures.
    #[must_use]
    pub fn stricter_sides_in_words(&self) -> Option<String> {
        view::stricter_sides(self)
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

    /// The frames the warning spans, as [`Failure::frames_in_words`] gives them.
    #[must_use]
    pub fn frames_in_words(&self) -> Option<String> {
        brief::frames_of(self.start, self.end)
    }

    /// The warning in the words of the HTML report: its kind, span, what it means, its clause
    /// and its area.
    #[must_use]
    pub fn in_words(&self) -> String {
        view::warning_text(self)
    }
}

impl LargestFlashArea {
    /// The area in the brief words of the terminal summary, for example "largest luminance flash
    /// area: 24% of the frame (limit 25%)".
    #[must_use]
    pub fn in_brief_words(&self) -> String {
        brief::largest_flash_area(self)
    }

    /// The first frame that reached the area, with its timecode where the file states one, or
    /// where it lies in a later pass of a looping animated image. `None` for any other video
    /// without a frame rate.
    #[must_use]
    pub fn frame_in_words(&self) -> Option<String> {
        brief::frame_of(self.at)
    }

    /// The area in the words of the HTML report, with the time of the frame that reached it.
    #[must_use]
    pub fn in_words(&self) -> String {
        view::largest_flash_area(self)
    }
}

impl FailureKind {
    /// The kind as the HTML report heads its failures, for example "Luminance flashes".
    #[must_use]
    pub fn in_words(self) -> &'static str {
        view::kind_label(self)
    }
}

type FailureTables<'report> = (
    HashMap<&'report str, usize>,
    HashMap<(&'report str, usize), &'report crate::PresentationFailure>,
);

/// The source sample a still of a failure found in the fields shows: the sample of its first
/// still, or its last failing sample for the still of its last frame. A still at any other time
/// is refused.
fn source_of(
    failure: &crate::PresentationFailure,
    time: Time,
) -> Result<&crate::SourceSample, ReportError> {
    [&failure.still, &failure.last]
        .into_iter()
        .find(|source| source.time.cmp_exact(time) == std::cmp::Ordering::Equal)
        .ok_or(ReportError::Presentation {
            reason: "the HTML still must have its reported presentation time",
        })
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
    if still
        .outline
        .is_some_and(|outline| !fits(outline, image.width, image.height))
    {
        return Err(ReportError::OutlineOutsideStill {
            rule_set: still.rule_set.clone(),
            failure: still.failure,
        });
    }
    Ok(())
}

const DATA_URI_PREFIX: &str = "data:image/png;base64,";

fn is_valid_png_data_uri(uri: &str) -> bool {
    let Some(rest) = uri.strip_prefix(DATA_URI_PREFIX) else {
        return false;
    };
    rest.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

#[inline]
const fn wymix(a: u64, b: u64) -> u64 {
    let r = (a as u128).wrapping_mul(b as u128);
    let bytes = r.to_le_bytes();
    let lo = u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]);
    let hi = u64::from_le_bytes([
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
    ]);
    lo ^ hi
}

fn hash_bytes(data: &[u8]) -> u64 {
    const P0: u64 = 0xA076_1D64_78BD_642F;
    const P1: u64 = 0xE703_7ED1_A0B4_28DB;
    const P2: u64 = 0x8EBC_6AF0_9C88_C6E3;

    let mut s0 = wymix(P0 ^ u64::try_from(data.len()).unwrap_or(u64::MAX), P0);
    let mut s1 = P1;
    let (chunks, rem) = data.as_chunks::<16>();
    for c in chunks {
        let w0 = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        let w1 = u64::from_le_bytes([c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]]);
        s0 = wymix(s0 ^ w0, P1);
        s1 = wymix(s1 ^ w1, P2);
    }
    if !rem.is_empty() {
        let mut tail = [0_u8; 16];
        tail[..rem.len()].copy_from_slice(rem);
        let w0 = u64::from_le_bytes([
            tail[0], tail[1], tail[2], tail[3], tail[4], tail[5], tail[6], tail[7],
        ]);
        let w1 = u64::from_le_bytes([
            tail[8], tail[9], tail[10], tail[11], tail[12], tail[13], tail[14], tail[15],
        ]);
        s0 = wymix(s0 ^ w0, P1);
        s1 = wymix(s1 ^ w1, P2);
    }
    wymix(s0 ^ P0, s1 ^ P1)
}

/// Encodes all distinct images across up to `threads` workers using dynamic atomic work-stealing.
/// The caller participates in the same queue, so even if worker threads fail to spawn, every image
/// is still encoded.
fn encode_images(images: &[&StillImage], threads: NonZeroUsize) -> Vec<Arc<str>> {
    if images.is_empty() {
        return Vec::new();
    }
    let workers = threads.get().min(images.len()).max(1);
    if workers == 1 {
        let mut png_buf = Vec::new();
        return images
            .iter()
            .map(|image| png_data_uri_into(image, &mut png_buf))
            .collect();
    }
    let next = AtomicUsize::new(0);
    let run_worker = || {
        let mut png_buf = Vec::new();
        let mut local = Vec::new();
        loop {
            let idx = next.fetch_add(1, Ordering::Relaxed);
            let Some(&image) = images.get(idx) else {
                break;
            };
            local.push((idx, png_data_uri_into(image, &mut png_buf)));
        }
        local
    };
    thread::scope(|scope| {
        let handles: Vec<_> = (1..workers)
            .filter_map(|_| thread::Builder::new().spawn_scoped(scope, run_worker).ok())
            .collect();
        let mut slots: Vec<Option<Arc<str>>> = vec![None; images.len()];
        for (idx, uri) in run_worker() {
            slots[idx] = Some(uri);
        }
        for handle in handles {
            let part = handle
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            for (idx, uri) in part {
                slots[idx] = Some(uri);
            }
        }
        slots
            .into_iter()
            .map(|slot| slot.expect("every image is encoded once"))
            .collect()
    })
}

/// The still frame as a `data:` address of a PNG image, so the report needs no other file.
/// Reuses `png` across calls and encodes base64 directly into the final `String`.
fn png_data_uri_into(image: &StillImage, png: &mut Vec<u8>) -> Arc<str> {
    image.encode_png_into(png);
    let encoded_len = base64::encoded_len(png.len(), true).unwrap_or(0);
    let mut uri = String::with_capacity(DATA_URI_PREFIX.len() + encoded_len);
    uri.push_str(DATA_URI_PREFIX);
    base64::engine::general_purpose::STANDARD.encode_string(&*png, &mut uri);
    Arc::from(uri)
}

fn fits(outline: Window, width: NonZeroU32, height: NonZeroU32) -> bool {
    u64::from(outline.x) + u64::from(outline.width.get()) <= u64::from(width.get())
        && u64::from(outline.y) + u64::from(outline.height.get()) <= u64::from(height.get())
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
    use std::sync::Arc;

    use crate::model::{
        Area, CodeValueRange, ColourDescription, Comparison, CountEffect, CountLimit, CountScope,
        CountStretch, Curve, Failure, FailureKind, FrameRate, InputFile, Limit, Measurement,
        Number, PhotometricModel, Quantity, Report, RuleSetKind, RuleSetResult, Scan, Sha3Digest,
        Time, Verdict, Video, ViewingCondition, Window,
    };
    use crate::{ReportError, Still, StillImage};

    fn time(num: u64, den: u64) -> Time {
        Time::new(num, NonZeroU64::new(den).expect("non-zero denominator"))
    }

    fn sample_failure(start_num: u64, end_num: u64, kind: FailureKind) -> Failure {
        let pixels = NonZeroU32::new(1920 * 1080).expect("non-zero pixels");
        Failure {
            kind,
            found_in: None,
            measured_with: None,
            start: time(start_num, 24),
            end: time(end_num, 24),
            clause: "Test clause <1 & 2>".to_owned(),
            recommendation: false,
            limit: Limit::FlashLimit,
            measurements: vec![Measurement {
                quantity: Quantity::TransitionsInOneSecond,
                measured: Number::from(7),
                lower_bound: false,
                limit: Number::from(6),
                comparison: Comparison::MoreThan,
            }],
            area: Area::whole_frame(
                1920 * 1080,
                pixels,
                Number::new(0.25).expect("finite"),
                Comparison::MoreThan,
            ),
            focus: None,
            pattern: None,
            red_transition: (kind == FailureKind::RedFlash)
                .then_some(crate::RedTransition::NoCommonPair),
            balanced_transitions: None,
            interpretations: Vec::new(),
            rests_on_interpretation: false,
            rests_on: Vec::new(),
            removed_under_lenient_readings: false,
            lenient_readings_evaluated: Vec::new(),
            lenient_readings_not_evaluated: Vec::new(),
        }
    }

    fn sample_rule_set(id: &str, name: &str, failures: Vec<Failure>) -> RuleSetResult {
        RuleSetResult {
            id: id.to_owned(),
            name: name.to_owned(),
            short_name: name.to_owned(),
            edition: "2024".to_owned(),
            kind: RuleSetKind::Standard,
            pattern_rule: false,
            analysis_version: 1,
            verdict: Verdict::Fail,
            verdict_under_lenient_readings: Verdict::Fail,
            window: None,
            also_measured_with: Vec::new(),
            moving_flashes_elsewhere: false,
            other_windows: Vec::new(),
            flash_map: None,
            photometric_model: PhotometricModel {
                curve: Curve::Bt1886,
                peak_cd_m2: 200,
                stated_gamma: None,
            },
            count_limits: vec![CountLimit {
                kind: FailureKind::LuminanceFlash,
                limit: 6,
                effect: CountEffect::Fails,
            }],
            failures,
            warnings: Vec::new(),
            transition_counts_scope: CountScope::WholeVideo,
            transition_counts: vec![CountStretch {
                kind: FailureKind::LuminanceFlash,
                start: time(0, 24),
                until: time(24, 24),
                count: 7,
                lower_bound: false,
            }],
            largest_flash_areas: Some(Vec::new()),
            interpretations: Vec::new(),
            evidence_notes: Vec::new(),
        }
    }

    fn sample_report() -> Report {
        Report::new(
            "0.2.1",
            InputFile {
                name: "clip <test> & \"quotes\".mp4".to_owned(),
                size_bytes: 4096,
                sha3_256: Sha3Digest([0x5a; 32]),
            },
            Video {
                width: 1920,
                height: 1080,
                frames: 120,
                duration: Some(time(120, 24)),
                loop_duration: None,
                frame_rate: Some(FrameRate::new(24, NonZeroU64::MIN)),
                scan: Scan::Progressive,
                codec: "h264".to_owned(),
                container: "mov,mp4,m4a,3gp,3g2,mj2".to_owned(),
                stream: 0,
                timecode: None,
                colour: ColourDescription {
                    primaries: "bt709".to_owned(),
                    transfer: "bt709".to_owned(),
                    matrix: "bt709".to_owned(),
                    range: CodeValueRange::Limited,
                },
                empty_frame_slots: None,
                unstated_length: None,
                start_left_out: None,
                dropped_pictures: None,
            },
            ViewingCondition::Default {
                display_width_css_px: 1920,
                display_height_css_px: 1080,
                pattern_nearest_viewing_distance_picture_heights: Number::from(3),
                pattern_farthest_viewing_distance_picture_heights: Number::from(9),
            },
            Vec::new(),
            vec![
                sample_rule_set(
                    "rule-a",
                    "Rule A <alpha>",
                    vec![
                        sample_failure(0, 24, FailureKind::LuminanceFlash),
                        sample_failure(48, 72, FailureKind::RedFlash),
                    ],
                ),
                sample_rule_set(
                    "rule-b",
                    "Rule B & beta",
                    vec![
                        sample_failure(0, 24, FailureKind::LuminanceFlash),
                        sample_failure(72, 96, FailureKind::LuminanceFlash),
                    ],
                ),
            ],
        )
        .expect("consistent test report")
    }

    fn make_image(width: u32, height: u32, seed: u8) -> StillImage {
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        for y in 0..height {
            for x in 0..width {
                let r =
                    u8::try_from((x.wrapping_mul(17) + y.wrapping_mul(31) + u32::from(seed)) % 256)
                        .expect("mod 256");
                let g =
                    u8::try_from((x.wrapping_mul(13) ^ y.wrapping_mul(7) ^ u32::from(seed)) % 256)
                        .expect("mod 256");
                let b = seed.wrapping_add(u8::try_from((x + y) % 256).expect("mod 256"));
                rgb.extend_from_slice(&[r, g, b]);
            }
        }
        StillImage {
            width: NonZeroU32::new(width).expect("non-zero"),
            height: NonZeroU32::new(height).expect("non-zero"),
            rgb,
        }
    }

    fn sample_stills() -> Vec<Still> {
        let shared = make_image(32, 18, 1);
        let distinct_a = make_image(32, 18, 2);
        let distinct_b = make_image(24, 16, 3);
        let outline_a = Some(Window {
            x: 2,
            y: 3,
            width: NonZeroU32::new(10).expect("non-zero"),
            height: NonZeroU32::new(8).expect("non-zero"),
        });
        vec![
            Still {
                rule_set: "rule-a".to_owned(),
                failure: 0,
                time: time(0, 24),
                image: shared.clone(),
                outline: outline_a,
            },
            Still {
                rule_set: "rule-a".to_owned(),
                failure: 1,
                time: time(48, 24),
                image: distinct_a,
                outline: None,
            },
            // Shared pixels across rule sets: exercises HashMap deduplication + O(F+S) grouping.
            Still {
                rule_set: "rule-b".to_owned(),
                failure: 0,
                time: time(0, 24),
                image: shared,
                outline: outline_a,
            },
            Still {
                rule_set: "rule-b".to_owned(),
                failure: 1,
                time: time(72, 24),
                image: distinct_b,
                outline: Some(Window {
                    x: 0,
                    y: 0,
                    width: NonZeroU32::new(24).expect("non-zero"),
                    height: NonZeroU32::new(16).expect("non-zero"),
                }),
            },
        ]
    }

    #[test]
    fn streaming_and_pre_encoded_html_are_byte_identical_to_to_html() {
        let report = sample_report();
        let stills = sample_stills();

        let baseline = report.to_html(&stills).expect("baseline renders");
        // Verify HTML escaping still works on filenames and rule names.
        assert!(!baseline.contains("clip <test>"));
        assert!(baseline.contains("clip &#60;test&#62; &#38; &#34;quotes&#34;.mp4"));

        for threads in [1, 2, 4, 16] {
            let n = NonZeroUsize::new(threads).expect("non-zero");
            let rendered = report
                .to_html_with_threads(&stills, n)
                .expect("threaded renders");
            assert_eq!(
                rendered.as_bytes(),
                baseline.as_bytes(),
                "to_html_with_threads({threads}) must be byte-identical to to_html"
            );

            let mut streamed = Vec::new();
            report
                .write_html_with_threads(&stills, n, &mut streamed)
                .expect("valid stills")
                .expect("write to Vec succeeds");
            assert_eq!(
                streamed,
                baseline.as_bytes(),
                "write_html_with_threads({threads}) must be byte-identical to to_html"
            );
        }

        let mut scratch = Vec::new();
        let pre_encoded: Vec<_> = stills
            .iter()
            .map(|still| {
                let uri = still.image.encode_png_data_uri_with_scratch(&mut scratch);
                (
                    still.rule_set.as_str(),
                    still.failure,
                    still.time,
                    still.image.width,
                    still.image.height,
                    still.outline,
                    uri,
                )
            })
            .collect();

        let mut pre_streamed = Vec::new();
        report
            .write_html_with_encoded_stills(pre_encoded.iter().cloned(), &mut pre_streamed)
            .expect("valid pre-encoded stills")
            .expect("write to Vec succeeds");
        assert_eq!(
            pre_streamed,
            baseline.as_bytes(),
            "write_html_with_encoded_stills must be byte-identical to to_html"
        );

        let writer = report
            .html_writer_with_encoded_stills(pre_encoded)
            .expect("valid pre-encoded writer");
        let mut from_writer = Vec::new();
        writer(&mut from_writer).expect("writer succeeds");
        assert_eq!(
            from_writer,
            baseline.as_bytes(),
            "html_writer_with_encoded_stills must be byte-identical to to_html"
        );
    }

    #[test]
    fn pre_encoded_stills_validate_outline_and_unknown_failure() {
        let report = sample_report();
        let uri = make_image(8, 8, 9).encode_png_data_uri();
        let w = NonZeroU32::new(8).expect("non-zero");
        let err = report
            .write_html_with_encoded_stills(
                [(
                    "rule-a",
                    0,
                    time(0, 24),
                    w,
                    w,
                    Some(Window {
                        x: 5,
                        y: 0,
                        width: NonZeroU32::new(4).expect("non-zero"),
                        height: NonZeroU32::new(4).expect("non-zero"),
                    }),
                    Arc::clone(&uri),
                )],
                &mut Vec::new(),
            )
            .expect_err("outline exceeds width");
        assert_eq!(
            err,
            ReportError::OutlineOutsideStill {
                rule_set: "rule-a".to_owned(),
                failure: 0,
            }
        );

        let err = report
            .write_html_with_encoded_stills(
                [("rule-a", 99, time(0, 24), w, w, None, uri)],
                &mut Vec::new(),
            )
            .expect_err("unknown failure");
        assert_eq!(
            err,
            ReportError::StillForUnknownFailure {
                rule_set: "rule-a".to_owned(),
                failure: 99,
            }
        );
    }

    #[test]
    #[should_panic(expected = "valid data:image/png;base64")]
    fn pre_encoded_stills_reject_non_base64_data_uri() {
        let report = sample_report();
        let w = NonZeroU32::new(8).expect("non-zero");
        let bad: Arc<str> = Arc::from("data:image/png;base64,abc\"/><script>");
        let _ = report.write_html_with_encoded_stills(
            [("rule-a", 0, time(0, 24), w, w, None, bad)],
            &mut Vec::new(),
        );
    }

    #[test]
    fn validated_png_data_uri_matches_encoded_stills_and_rejects_invalid_input() {
        use crate::ValidatedPngDataUri;

        let report = sample_report();
        let img = make_image(8, 8, 17);
        let validated = img.encode_validated_png_data_uri();
        let mut scratch = Vec::new();
        let validated_scratch = img.encode_validated_png_data_uri_with_scratch(&mut scratch);
        assert_eq!(validated, validated_scratch);
        assert_eq!(validated.as_str(), img.encode_png_data_uri().as_ref());
        assert!(ValidatedPngDataUri::parse(Arc::clone(&validated.clone().into_arc())).is_some());
        assert!(
            ValidatedPngDataUri::parse(Arc::from("data:image/png;base64,abc\"/><script>"))
                .is_none()
        );
        assert!(ValidatedPngDataUri::parse(Arc::from("data:text/html;base64,AAAA")).is_none());

        let still = Still {
            rule_set: "rule-a".to_owned(),
            failure: 0,
            time: time(0, 24),
            image: img,
            outline: None,
        };
        let baseline = report.to_html(&[still]).expect("baseline html");
        let w = NonZeroU32::new(8).expect("non-zero");
        let mut streamed = Vec::new();
        report
            .write_html_with_validated_stills(
                [("rule-a", 0, time(0, 24), w, w, None, validated.clone())],
                &mut streamed,
            )
            .expect("valid")
            .expect("write succeeds");
        assert_eq!(streamed, baseline.as_bytes());

        let writer = report
            .html_writer_with_validated_stills(
                [("rule-a", 0, time(0, 24), w, w, None, validated)],
                &[],
                None,
            )
            .expect("valid writer");
        let mut from_writer = Vec::new();
        writer(&mut from_writer).expect("writer succeeds");
        assert_eq!(from_writer, baseline.as_bytes());
    }

    #[test]
    fn still_data_raw_and_spilled_stream_byte_identical_to_validated_uri() {
        use std::io::Write as _;

        // Large noisy image whose PNG exceeds BASE64_STREAM_CHUNK (48 KiB) to test multi-chunk streaming.
        let width = 320_u32;
        let height = 240_u32;
        let mut state = 0x1234_5678_9ABC_DEF0_u64;
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        for _ in 0..(width * height * 3) {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            rgb.push((state & 0xff) as u8);
        }
        let img = StillImage {
            width: NonZeroU32::new(width).expect("non-zero"),
            height: NonZeroU32::new(height).expect("non-zero"),
            rgb,
        };
        let expected = img.encode_validated_png_data_uri();
        let mut raw_png = Vec::new();
        img.encode_png_into(&mut raw_png);
        assert!(
            raw_png.len() > super::BASE64_STREAM_CHUNK,
            "test PNG should exceed one streaming chunk"
        );

        let from_raw = super::StillData::from_png_bytes(Arc::from(raw_png.as_slice()));
        assert_eq!(from_raw.to_string(), expected.as_str());
        assert_eq!(
            from_raw.to_validated_uri().expect("raw to uri").as_str(),
            expected.as_str()
        );

        let dir = std::env::temp_dir().join("seizurecheck-report-still-data-test");
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("spill.bin");
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(&path)
            .expect("open spill test file");
        let prefix = b"HEADER_BYTES_17!!";
        file.write_all(prefix).expect("write prefix");
        let offset = u64::try_from(prefix.len()).expect("offset fits");
        file.write_all(&raw_png).expect("write png");
        let _ = std::fs::remove_file(&path);

        let spilled = super::StillData::from_png_file(
            Arc::new(std::sync::Mutex::new(file)),
            offset,
            u32::try_from(raw_png.len()).expect("len fits u32"),
        );
        assert_eq!(spilled.to_string(), expected.as_str());
        assert_eq!(
            spilled.to_validated_uri().expect("spilled to uri").as_str(),
            expected.as_str()
        );
    }
}
