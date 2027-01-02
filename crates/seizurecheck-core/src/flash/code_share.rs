//! Whether a pixel's red share lies above its lowest share so far, told from the code values.
//!
//! The light of BT.1886 is a pure power of the code value above black, `x^2.4`. So the share of
//! red rises above a stored one with `R / (G + B) = q` when `r > c * (g^2.4 + b^2.4)^(1/2.4)`,
//! where `c = q^(1/2.4)` and `r`, `g` and `b` are codes above black. The root is a norm of `g`
//! and `b`. Three chords bound it from above, less than 1.5% too high. All of that fits 16 bits,
//! so no light has to be looked up.
//!
//! The test may only miss: a pixel it passes has a share above the stored one, and one it does
//! not pass is compared exactly. The light table is rounded, which [`MARGIN`] covers. The tests
//! go through every colour with the tables of both ranges. The reasons are in
//! `docs/adr/0690-a-rising-red-share-is-told-from-the-code-values.md`.

#[cfg(target_arch = "x86_64")]
mod avx2;

use super::detection::pack_flags_64;
use crate::photometry::CodeSteps;

/// Bits after the point of a stored step.
const STEP_BITS: u32 = 13;
/// `(m, n)` of the chords `(m * larger + n * smaller) / 128` over the norm of green and blue.
pub(super) const CHORDS: [(u16, u16); 3] = [(128, 11), (119, 41), (99, 72)];
/// Bits after the point of a red code when it is compared.
pub(super) const COMPARED_BITS: u32 = 5;
/// What the compared red must be above the bound, in 1/32 of a code. Without it, rounding in the
/// light table lets some dark colours pass that lie at the stored share.
pub(super) const MARGIN: u16 = 1;

impl CodeSteps {
    /// Whether the red share of `[r, g, b]` is surely above the one stored as `step`.
    #[inline]
    pub(crate) fn surely_above(&self, [r, g, b]: [u8; 3], step: u16) -> bool {
        above([r, g, b], step, self.black, MARGIN)
    }

    /// The pixels of a block whose red share is not surely above the one stored in `steps`, and
    /// whether every pixel of the block has some red light. Ignores bits 14 and 15 of a step.
    #[inline]
    pub(crate) fn not_surely_above_64(
        &self,
        r: &[u8; 64],
        g: &[u8; 64],
        b: &[u8; 64],
        steps: &[u16; 64],
    ) -> (u64, bool) {
        #[cfg(target_arch = "x86_64")]
        if let Some(avx2) = crate::simd::avx2() {
            return avx2::not_surely_above_64(avx2, self.black, r, g, b, steps);
        }
        self.not_surely_above_64_plain(r, g, b, steps)
    }

    /// The form of [`Self::not_surely_above_64`] that runs on every processor.
    #[inline(never)]
    fn not_surely_above_64_plain(
        &self,
        r: &[u8; 64],
        g: &[u8; 64],
        b: &[u8; 64],
        steps: &[u16; 64],
    ) -> (u64, bool) {
        let mut open = [0_u8; 64];
        let mut least_red = u8::MAX;
        for k in 0..64 {
            open[k] = u8::from(!above(
                [r[k], g[k], b[k]],
                steps[k] & 0x3FFF,
                self.black,
                MARGIN,
            ));
            least_red = least_red.min(r[k]);
        }
        (pack_flags_64(&open, 64), least_red > self.black)
    }
}

/// See [`CodeSteps::surely_above`].
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "the body of a loop that must become 16-bit vector instructions"
)]
fn above([r, g, b]: [u8; 3], step: u16, black: u8, margin: u16) -> bool {
    let r = u16::from(r.saturating_sub(black));
    let g = g.saturating_sub(black);
    let b = b.saturating_sub(black);
    let larger = u16::from(g.max(b));
    let smaller = u16::from(g.min(b));
    let [first, second, third] = CHORDS.map(|(m, n)| m * larger + n * smaller);
    let norm = first.max(second).max(third);
    // 7 bits of the norm and 13 of the step, one doubling, less 16: 5 stay.
    let bound = ((u32::from(norm) * u32::from(step << 1)) >> 16) as u16;
    (r << COMPARED_BITS) > bound + margin
}

const _: () = assert!(7 + STEP_BITS + 1 - 16 == COMPARED_BITS);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour::{Primaries, Range};
    use crate::frame::BitDepth;
    use crate::photometry::{Photometer, PhotometricModel};
    use sha3::{Digest, Sha3_256};

    fn photometer(range: Range) -> Photometer {
        Photometer::new(
            PhotometricModel::Bt1886,
            BitDepth::new(8).expect("a bit depth"),
            range,
            Primaries::Bt709,
        )
    }

    /// Goes through every colour of `range`, green and blue swapped left out. For each it takes
    /// the highest step that still passes, and so every lower one, and returns how many colours
    /// have a ratio stored as that step that they are not above.
    fn wrongly_passed(range: Range, margin: u16) -> u64 {
        let photometer = photometer(range);
        let table = photometer.table();
        let steps = photometer.code_steps().expect("BT.1886 has steps");
        // The highest ratio that is stored as each step or a lower one.
        let highest: Vec<u64> = (0..0x4000_usize)
            .map(|step| steps.steps.partition_point(|&s| usize::from(s) <= step) as u64)
            .map(|above| above.saturating_sub(1))
            .collect();
        let mut wrong = 0;
        for g in 0..=255_u8 {
            for b in 0..=g {
                let other = u64::from(table[usize::from(g)]) + u64::from(table[usize::from(b)]);
                for r in 0..=255_u8 {
                    let passes = |step| above([r, g, b], step, steps.black, margin);
                    if !passes(0) {
                        continue;
                    }
                    let (mut low, mut high) = (0_u16, 0x3FFF_u16);
                    while low < high {
                        let middle = (low + high).div_ceil(2);
                        if passes(middle) {
                            low = middle;
                        } else {
                            high = middle - 1;
                        }
                    }
                    let red = u64::from(table[usize::from(r)]);
                    wrong +=
                        u64::from(red == 0 || red * 4_096 <= highest[usize::from(low)] * other);
                }
            }
        }
        wrong
    }

    #[test]
    fn no_colour_passes_at_or_below_the_stored_share() {
        for range in [Range::Narrow, Range::Full] {
            assert_eq!(wrongly_passed(range, MARGIN), 0, "{range:?}");
        }
    }

    #[test]
    fn without_the_margin_rounding_lets_colours_pass() {
        assert_ne!(wrongly_passed(Range::Narrow, 0), 0);
        assert_ne!(wrongly_passed(Range::Full, 0), 0);
    }

    /// The digest was computed outside this code base, from the formula in 60-digit decimal
    /// arithmetic: every step as two little-endian bytes, from the ratio 0 upwards.
    #[test]
    fn the_steps_have_their_pinned_digest() {
        for range in [Range::Narrow, Range::Full] {
            let photometer = photometer(range);
            let steps = photometer.code_steps().expect("BT.1886 has steps");
            let bytes: Vec<u8> = steps.steps.iter().flat_map(|s| s.to_le_bytes()).collect();
            let digest = Sha3_256::digest(&bytes);
            let digest: Vec<String> = digest.iter().map(|byte| format!("{byte:02x}")).collect();
            assert_eq!(
                digest.concat(),
                "2ff1ed5dce2652815da1bd1a29ec8f307e9eb11108543cd94842eff92e1d79cb",
                "{range:?}"
            );
        }
    }

    #[test]
    fn a_step_never_falls_and_tells_grey_from_its_neighbours() {
        let photometer = photometer(Range::Narrow);
        let steps = photometer.code_steps().expect("BT.1886 has steps");
        assert!(steps.steps.is_sorted());
        assert_eq!(steps.of(0), 0);
        assert!(steps.of(1) > 0 && steps.of(16_383) < 0x4000);
        assert!(steps.of(2_047) < steps.of(2_048) && steps.of(2_048) < steps.of(2_049));
    }

    #[test]
    fn only_the_curve_that_is_a_power_from_black_has_steps() {
        for model in [
            PhotometricModel::Srgb,
            PhotometricModel::OfcomTable,
            PhotometricModel::Gamma22,
            PhotometricModel::Gamma28,
            PhotometricModel::Pq,
            PhotometricModel::Hlg,
        ] {
            let photometer = Photometer::new(
                model,
                BitDepth::new(8).expect("a bit depth"),
                Range::Narrow,
                Primaries::Bt709,
            );
            assert!(photometer.code_steps().is_none(), "{model:?}");
        }
    }

    #[test]
    fn a_block_is_told_as_its_pixels_are() {
        let photometer = photometer(Range::Narrow);
        let steps = photometer.code_steps().expect("BT.1886 has steps");
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()
        };
        for _ in 0..2_000 {
            let mut planes = [[0_u8; 64]; 3];
            let mut stored = [0_u16; 64];
            for k in 0..64 {
                let random = next();
                for (plane, &byte) in planes.iter_mut().zip(&random) {
                    plane[k] = byte;
                }
                stored[k] = u16::from_le_bytes([random[3], random[4]]);
            }
            let [r, g, b] = &planes;
            let (open, all_red) = steps.not_surely_above_64(r, g, b, &stored);
            for k in 0..64 {
                let passes = steps.surely_above([r[k], g[k], b[k]], stored[k] & 0x3FFF);
                assert_eq!(open >> k & 1 == 0, passes, "pixel {k}");
            }
            assert_eq!(all_red, r.iter().all(|&red| red > steps.black));
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn the_form_for_avx2_tells_a_block_as_the_plain_loop_does() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let photometer = photometer(Range::Narrow);
        let mut steps = photometer.code_steps().expect("BT.1886 has steps").clone();
        let mut state = 0x0739_0690_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()
        };
        for round in 0..6_000 {
            steps.black = [16, 0, 255, 1, 254][round % 5];
            let mut planes = [[0_u8; 64]; 3];
            let mut stored = [0_u16; 64];
            for k in 0..64 {
                let random = next();
                for (plane, &byte) in planes.iter_mut().zip(&random) {
                    // Every third round holds the ends of the range and the codes beside black.
                    plane[k] = match (round % 3, byte % 4) {
                        (0, 0) => 0,
                        (0, 1) => 255,
                        (0, 2) => steps.black,
                        (0, _) => steps.black.saturating_add(1),
                        _ => byte,
                    };
                }
                stored[k] = match random[5] % 8 {
                    0 => 0,
                    1 => 0x3FFF,
                    2 => u16::MAX,
                    3 => 0xC000,
                    _ => u16::from_le_bytes([random[3], random[4]]),
                };
            }
            let [r, g, b] = &planes;
            assert_eq!(
                avx2::not_surely_above_64(avx2, steps.black, r, g, b, &stored),
                steps.not_surely_above_64_plain(r, g, b, &stored),
                "round {round}"
            );
        }
    }
}
