//! In place of the sift, which needs AVX2.

use super::runs::{Reads, Sifted};
use super::{FastLaneLimitsQ, FastRowMajorQ, PlaneView};
use crate::pattern::Band;

/// No processor of this family has a sift.
#[derive(Clone, Copy)]
pub(in crate::pattern) enum SiftRule {}

impl SiftRule {
    pub(in crate::pattern) const fn new(
        _view: PlaneView<'_>,
        _width: usize,
        _height: usize,
        _limits: FastLaneLimitsQ,
        _has_peer: bool,
        _band: &Band,
        _least: u8,
    ) -> Option<Self> {
        None
    }
}

impl FastRowMajorQ {
    #[expect(
        clippy::unused_self,
        clippy::trivially_copy_pass_by_ref,
        reason = "the form of the sift with AVX2"
    )]
    pub(in crate::pattern) const fn sift(
        &mut self,
        rule: &SiftRule,
        _reads: Reads,
        _active: [&[bool]; 4],
    ) -> &Sifted {
        match *rule {}
    }
}
