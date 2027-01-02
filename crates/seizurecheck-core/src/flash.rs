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
pub(crate) mod code_share;
pub(crate) mod concurrent;
pub(crate) mod counting;
#[cfg(target_arch = "x86_64")]
mod counting_avx2;
pub(crate) mod counting_bs;
pub(crate) mod detection;
#[cfg(target_arch = "x86_64")]
mod detection_avx2;
pub(crate) mod extended;
mod fine_strip;
pub(crate) mod history;
pub(crate) mod in_view;
pub(crate) mod map;
pub(crate) mod marked;
pub(crate) mod moving;
pub(crate) mod moving_count;
pub(crate) mod red;
pub(crate) mod scene;
pub(crate) mod tier;
pub(crate) mod window;

/// Bit `k` is `hit(&block[k])`, for a block of at most 64 values. Packing
/// fixed chunks of 16 lets the compiler use byte masks instead of shifting
/// each bit into place.
#[inline]
pub(crate) fn mask_of<T>(block: &[T], hit: impl Fn(&T) -> bool) -> u64 {
    debug_assert!(block.len() <= 64, "a mask holds 64 values");
    let (chunks, rest) = block.as_chunks::<16>();
    let mut mask = 0_u64;
    for (index, chunk) in chunks.iter().enumerate() {
        let mut bits = 0_u16;
        for (bit, value) in chunk.iter().enumerate() {
            bits |= u16::from(hit(value)) << bit;
        }
        mask |= u64::from(bits) << (16 * index);
    }
    let start = 16 * chunks.len();
    for (bit, value) in rest.iter().enumerate() {
        mask |= u64::from(hit(value)) << (start + bit);
    }
    mask
}
