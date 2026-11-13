//! Analysis core of psecheck.
//!
//! This crate is where the analysis goes: it takes decoded video frames and
//! gives, for each photosensitive epilepsy standard, a pass or fail of the
//! video against that standard. It holds the first two stages so far:
//!
//! - [`frame`] and [`colour`]: the frame a decoder hands over, with its
//!   timestamp and colour description.
//! - [`conversion`]: `Y'CbCr` to R'G'B' code values, in integers.
//! - [`photometry`]: R'G'B' code values to screen luminance, the
//!   saturated-red flag and chromaticity, for SDR content.
//!
//! No stage detects a flash yet, so the crate gives no verdict.
//! `docs/architecture/analysis-model.md` in the repository is the design.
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

pub mod colour;
pub mod conversion;
pub mod frame;
pub mod photometry;
