//! The stages between photometry and a verdict: transition detection,
//! counting and flash area.
//!
//! `docs/architecture/analysis-model.md` in the repository is the design.
//! Every stage here works on whole numbers: luminance in units of 1/65,536
//! cd/m2, time as frame numbers that the clock derives from exact timestamps,
//! and areas as pixel counts.

// Every comparison in these stages decides a verdict.
#![deny(clippy::float_arithmetic)]

pub(crate) mod clock;
pub(crate) mod counting;
pub(crate) mod detection;
