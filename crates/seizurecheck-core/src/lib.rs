//! Analysis core of seizurecheck.
//!
//! This crate takes decoded video frames and gives, for each photosensitive
//! epilepsy standard, a pass or fail of the video against that standard:
//!
//! - [`frame`] and [`colour`]: the frame a decoder hands over, with its
//!   timestamp and colour description.
//! - [`conversion`]: `Y'CbCr` to R'G'B' code values, in integers.
//! - [`photometry`]: R'G'B' code values to screen luminance, the
//!   saturated-red flag and chromaticity, for SDR, PQ and HLG content.
//! - [`rule_set`]: the limits of each standard as data.
//! - [`viewing_condition`]: the screen size and viewing distance a verdict
//!   assumes, for the rule sets that limit flashes to a share of the
//!   viewer's field of view.
//! - [`pattern`]: the failures and warnings of the pattern check, which the
//!   analysis runs for the rule sets with a pattern rule.
//! - [`analysis`]: the [`analysis::Analyzer`], which takes the frames of a
//!   video and gives a verdict per rule set, with the failures behind it.
//! - [`time_range`]: a part of a video to report on in place of the whole,
//!   and the margins around it the analysis reads.
//!
//! The rule sets hold the limits for luminance flashes and red flashes of
//! ITU-R BT.1702-3, of the Ofcom Guidance Notes, Section 2, Annex 1, of WCAG
//! Success Criterion 2.3.1, of ISO 9241-391:2016, of the Trace
//! Center 2024 proposal, which is not a standard, and of the NHK/JBA
//! guideline, with its relaxed tier and its limit on scene changes, for SDR
//! and HDR content. ITU-R, Ofcom, ISO and NHK/JBA also hold their rules for
//! regular patterns; WCAG and the Trace proposal have none.
//! `docs/architecture/analysis-model.md` in the repository is the design of
//! the flash check and `docs/architecture/pattern-model.md` of the pattern
//! check.
//!
//! Three rules apply to everything added here:
//!
//! - **No `FFmpeg`.** This crate must not depend on `FFmpeg` or on any crate
//!   that links it. Decoding lives behind an interface in a crate of its own,
//!   so the decoder can be replaced and a browser build can feed frames from
//!   another source.
//! - **No `unsafe`.** The attribute below makes the compiler reject it, and no
//!   inner `allow` can switch it back on.
//! - **Same verdict on every platform.** Arithmetic that can change a verdict
//!   must give identical results on x86-64 and ARM64 and on Linux, macOS and
//!   Windows. `docs/agents/rust-style.md` in the repository says how.

#![forbid(unsafe_code)]

#[cfg(test)]
extern crate self as seizurecheck_core;

pub mod analysis;
mod bands;
pub mod colour;
pub mod colour_conversion;
pub mod conversion;
mod flash;
pub mod frame;
pub mod pattern;
pub mod photometry;
pub mod presentation;
pub mod rule_set;
#[cfg(target_arch = "x86_64")]
mod simd;
pub mod time_range;
pub mod viewing_condition;
