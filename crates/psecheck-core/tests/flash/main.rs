//! The flash analysis through its public interface: test definitions are
//! rendered to frames, the frames go through the `Analyzer`, and the verdict
//! per rule set is compared with a literal.
//!
//! Every limit of the three rule sets has a test on each side of it. Where
//! code values can reach a limit exactly, a test sits on the limit itself.
//! The luminances, red shares and chromaticity distances named in the
//! comments come from the formulas of `docs/architecture/analysis-model.md`,
//! evaluated outside this code base with 60-digit decimal arithmetic.

mod analyzer;
mod area;
mod count;
mod fast_flashes;
mod frame_rates;
mod luminance;
mod pacing;
mod red;
mod red_video;
mod result_digest;
mod sdr_video;
mod support;
mod trace;
mod transitions;
