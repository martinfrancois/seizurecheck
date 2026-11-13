//! The HTML report: one file for people, with no script and nothing that moves.
//!
//! `view` turns a [`Report`] into strings and drawing coordinates, and the template
//! `templates/report.html` lays them out. The template escapes every value it prints, so a value
//! from the input file can't add markup. Why it is built this way is in
//! `docs/adr/0062-html-report-is-one-templated-file-with-stills-from-the-caller.md`.

mod format;
mod palette;
mod view;

use std::num::NonZeroU32;

use askama::Template as _;
use base64::Engine as _;

use crate::ReportError;
use crate::model::{Report, Time, Window};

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
    /// The flash area to outline, in the still's own pixels: a caller that scales the frame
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
        let mut encoded = Vec::with_capacity(stills.len());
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
            encoded.push(view::EncodedStill {
                still,
                data_uri: png_data_uri(still)?,
            });
        }
        let page = view::Page::new(self, &encoded);
        Ok(page.render().expect("the report template renders"))
    }
}

/// The still frame as a `data:` address of a PNG image, so the report needs no other file.
fn png_data_uri(still: &Still) -> Result<String, ReportError> {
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
    Ok(format!("data:image/png;base64,{base64}"))
}

fn fits(outline: Window, image: &StillImage) -> bool {
    u64::from(outline.x) + u64::from(outline.width.get()) <= u64::from(image.width.get())
        && u64::from(outline.y) + u64::from(outline.height.get()) <= u64::from(image.height.get())
}
