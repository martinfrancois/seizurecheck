//! The stages between photometry and a verdict: transition detection,
//! admission, counting and flash area.
//!
//! `docs/architecture/analysis-model.md` in the repository is the design.
//! Every stage here works on whole numbers: luminance in units of 1/65,536
//! cd/m2, chromaticity as exact fractions of integers on the CIE 1976 u'v'
//! diagram, time as frame numbers that the clock derives from exact
//! timestamps, and areas as pixel counts.

// Every comparison in these stages decides a verdict.
#![deny(clippy::float_arithmetic)]

pub(crate) mod admission;
pub(crate) mod balance;
pub(crate) mod clock;
pub(crate) mod concurrent;
pub(crate) mod counting;
pub(crate) mod detection;
pub(crate) mod extended;
pub(crate) mod history;
pub(crate) mod red;
pub(crate) mod scene;
pub(crate) mod tier;
pub(crate) mod window;
