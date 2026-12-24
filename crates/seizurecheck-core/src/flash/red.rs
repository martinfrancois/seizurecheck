//! Red transition detection: whether a pixel changed between a saturated red
//! and a colour far enough from it on the CIE 1976 u'v' diagram.
//!
//! The rule is decided in
//! `docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md`.

use core::cmp::Ordering;

use super::clock::FrameNumber;
use super::detection::{Direction, pack_flags_64};
use crate::bands::same;
use crate::colour::Primaries;
use crate::conversion::CodeValues;
use crate::photometry::{
    ExactChromaticity, Photometer, RedTest, component_changed, is_saturated_red,
};
use crate::rule_set::ChromaticityDistance;

/// What the red test reads of one frame under one photometric model.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RedPlanes<'a, C> {
    /// Whether each pixel is a saturated red under the red test the stage
    /// goes by.
    pub(crate) saturated_red: &'a [bool],
    /// The R'G'B' code values of each pixel, which its chromaticity comes
    /// from.
    pub(crate) code_values: &'a [C],
}

impl<C> RedPlanes<'_, C> {
    /// The `pixels` pixels of the planes from `first` on.
    pub(crate) fn band(self, first: usize, pixels: usize) -> Self {
        Self {
            saturated_red: &self.saturated_red[first..][..pixels],
            code_values: &self.code_values[first..][..pixels],
        }
    }
}

/// A red transition of one pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RedTransition {
    then: [u16; 3],
    direction: Direction,
    /// Whether the colour on the other side of the saturated red is black,
    /// which has no chromaticity.
    against_black: bool,
}

/// The red transition of `pixel` at the newest frame, if it has one.
///
/// A red transition needs an earlier frame, among those a luminance
/// transition is compared with, at which the pixel was on the other side of
/// the saturated-red test and far from its colour now. The newest such frame
/// decides. Chromaticity is measured only once the saturated-red flags
/// differ, which is rare, so a frame without red costs one comparison per
/// pixel and earlier frame.
///
/// A pixel whose code values are the same as in the frame before has no
/// transition at this frame, although the earlier frame is still among
/// those. The transition is dated at the frames in which the pixel
/// changes, which is what the admission rules compare between pixels:
/// without this, the synchrony gate adds a pixel that turned red up to 66 ms
/// ago to an area that changes now. See
/// `docs/adr/0071-a-transition-is-dated-at-the-frames-in-which-the-pixel-changes.md`.
/// For BT.709 primaries, every non-zero colour with `2 * R >= 5 * (G + B)` (`R/(R+G+B) >= 5/7`)
/// lies within CIE 1976 u'v' distance `0.1824 < 0.2 = 1/5` of every saturated red (`R >= 4*(G+B)`).
/// Because projective maps preserve convex hulls, the maximum distance is attained at extreme
/// vertices and no exact chromaticity calculation is needed.
#[inline]
/// Exact BT.709 fast-path proving a non-red pixel is strictly within chromaticity distance
/// `1/5` of EVERY saturated red (`R >= 4*(G + B)`) in BT.709 primaries.
///
/// The saturated-red region in CIE 1976 `(u', v')` is the triangle with vertices `(1,0,0)`,
/// `(4,1,0)`, and `(4,0,1)`. Any linear light `(r, g, b)` with `r > 0` satisfying all three
/// inequalities below lies strictly within distance `0.1998 < 1/5` of all three vertices,
/// catching ~89% of within-fifth non-reds in integer arithmetic without evaluating `chroma8`.
fn bt709_within_fifth_of_saturated_red(code: [u16; 3], table: &[u32; 256]) -> bool {
    if code[0] <= code[1] || code[0] <= code[2] {
        return false;
    }
    let r = u64::from(table[usize::from(code[0].min(255))]);
    if r == 0 {
        return false;
    }
    let g = u64::from(table[usize::from(code[1].min(255))]);
    let b = u64::from(table[usize::from(code[2].min(255))]);
    let r128 = r << 7;
    r128 >= 257 * g + 72 * b && r128 >= 206 * g + 122 * b && r128 >= 120 * g + 186 * b
}

/// Fast 64-bit integer proof given a pre-reduced `a_uv = reduce_chroma8(table, uvd, a)`.
#[inline]
fn chroma8_fifth_fast_with(
    [u1, v1, d1]: [u64; 3],
    table: &[u32; 256],
    uvd: &[[u64; 3]; 3],
    b: [u8; 3],
) -> Option<(bool, bool)> {
    let [u2, v2, d2] = reduce_chroma8(table, uvd, b);
    if d1 == 0 || d2 == 0 {
        return Some((d1 != d2, true));
    }
    if u1 <= d1 && v1 <= d1 && u2 <= d2 && v2 <= d2 {
        let du = (u1 * d2).abs_diff(u2 * d1);
        let dv = (v1 * d2).abs_diff(v2 * d1);
        let dd = d1 * d2;
        let dist_sq = du * du + dv * dv;
        let hi = ((dd * 206) >> 10) + 1;
        if dist_sq > hi * hi {
            return Some((true, false));
        }
        let lo = (dd * 204) >> 10;
        if dist_sq < lo * lo {
            return Some((false, false));
        }
    }
    None
}

/// Fast 64-bit integer proof that two 8-bit colours are strictly farther than `1/5`
/// (`Some((true, against_black))`) or strictly closer than `1/5` (`Some((false, false))`)
/// using [`reduce_chroma8`]. Returns `None` only in the `~0.002`-wide boundary band around `0.2`.
#[inline]
fn chroma8_fifth_fast(
    table: &[u32; 256],
    uvd: &[[u64; 3]; 3],
    a: [u8; 3],
    b: [u8; 3],
) -> Option<(bool, bool)> {
    chroma8_fifth_fast_with(reduce_chroma8(table, uvd, a), table, uvd, b)
}

#[expect(
    clippy::too_many_arguments,
    reason = "per-pixel sampled red transition check sharing caller-owned chromaticity caches"
)]
fn transition<C: CodeValues>(
    pixel: usize,
    now: RedPlanes<'_, C>,
    earlier: &[RedPlanes<'_, C>],
    photometer: &Photometer,
    bt709_fifth_table: Option<&[u32; 256]>,
    chroma8_fifth: Option<(&[u32; 256], [[u64; 3]; 3])>,
    distance: ChromaticityDistance,
    last_now: &mut Option<(C, Option<ExactChromaticity>)>,
    last_pair: &mut Option<(C, C, bool, bool)>,
) -> Option<RedTransition> {
    let red = now.saturated_red[pixel];
    let before = earlier.first()?;
    let now_code = now.code_values[pixel];
    if before.code_values[pixel] == now_code {
        return None;
    }
    if !red
        && let Some(table) = bt709_fifth_table
        && bt709_within_fifth_of_saturated_red(now_code.rgb(), table)
    {
        return None;
    }
    let mut colour_now: Option<Option<ExactChromaticity>> = None;
    for frame in earlier {
        if frame.saturated_red[pixel] == red {
            continue;
        }
        let then_code = frame.code_values[pixel];
        if red
            && let Some(table) = bt709_fifth_table
            && bt709_within_fifth_of_saturated_red(then_code.rgb(), table)
        {
            continue;
        }
        let (separated, against_black) = if let Some((c_now, c_then, sep, blk)) = *last_pair
            && c_now == now_code
            && c_then == then_code
        {
            (sep, blk)
        } else if let Some((table, uvd)) = chroma8_fifth
            && let Some(now_b) = C::as_bytes(core::slice::from_ref(&now_code))
            && let Some(then_b) = C::as_bytes(core::slice::from_ref(&then_code))
            && let Some((sep, blk)) = chroma8_fifth_fast(table, &uvd, now_b[0], then_b[0])
        {
            *last_pair = Some((now_code, then_code, sep, blk));
            (sep, blk)
        } else {
            let colour = *colour_now.get_or_insert_with(|| {
                if let Some((cached_code, cached_colour)) = *last_now
                    && cached_code == now_code
                {
                    cached_colour
                } else {
                    let measured =
                        if let Some(bytes) = C::as_bytes(core::slice::from_ref(&now_code)) {
                            photometer.chroma8_exact(bytes[0])
                        } else {
                            photometer.chromaticity(now_code.rgb())
                        };
                    *last_now = Some((now_code, measured));
                    measured
                }
            });
            let colour_then = if let Some(bytes) = C::as_bytes(core::slice::from_ref(&then_code)) {
                photometer.chroma8_exact(bytes[0])
            } else {
                photometer.chromaticity(then_code.rgb())
            };
            let sep = distance.separates(colour, colour_then);
            let blk = colour.is_none() || colour_then.is_none();
            *last_pair = Some((now_code, then_code, sep, blk));
            (sep, blk)
        };
        if separated {
            return Some(RedTransition {
                then: then_code.rgb(),
                direction: if red {
                    Direction::Rising
                } else {
                    Direction::Falling
                },
                against_black,
            });
        }
    }
    None
}

/// What red detection found at one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Detected {
    /// Whether any pixel has a red transition.
    pub(crate) any: bool,
    /// Whether any red transition was between a saturated red and black.
    pub(crate) against_black: bool,
    /// The common colours of all sampled transitions, if they agree. No
    /// admission rule can then select a different pair. See
    /// `docs/adr/0457-report-red-transition-luminances.md`.
    pub(crate) pair: Option<Colours>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Colours {
    pub(crate) red: [u16; 3],
    pub(crate) other: [u16; 3],
}

impl Detected {
    pub(crate) fn include(&mut self, other: Self) {
        if !self.any {
            self.pair = other.pair;
        } else if other.any && self.pair != other.pair {
            self.pair = None;
        }
        self.any |= other.any;
        self.against_black |= other.against_black;
    }

    #[inline]
    fn record(&mut self, red: bool, now: [u16; 3], then: [u16; 3], black: bool) {
        if !self.any || self.pair.is_some() {
            let (red, other) = if red { (now, then) } else { (then, now) };
            self.include(Self {
                any: true,
                pair: Some(Colours { red, other }),
                against_black: black,
            });
        } else {
            self.against_black |= black;
        }
    }
}

/// The red transition of every pixel of a band of the newest frame.
///
/// `now` holds the band at the newest frame and `earlier` the same band at
/// the earlier frames it is compared with, newest first. `transitions` gets one
/// transition or `None` per pixel of the band.
pub(crate) fn detect<C: CodeValues>(
    now: RedPlanes<'_, C>,
    earlier: &[RedPlanes<'_, C>],
    photometer: &Photometer,
    distance: ChromaticityDistance,
    transitions: &mut [Option<Direction>],
) -> Detected {
    let mut detected = Detected::default();
    transitions.fill(None);
    let Some((before, rest)) = earlier.split_first() else {
        return detected;
    };
    let bt709_fifth_table: Option<&[u32; 256]> = if photometer.primaries() == Primaries::Bt709
        && distance.numerator == 1
        && distance.denominator == 5
    {
        photometer.table().try_into().ok()
    } else {
        None
    };
    let chroma8_fifth = if distance.numerator == 1 && distance.denominator == 5 {
        photometer
            .table()
            .try_into()
            .ok()
            .map(|t: &[u32; 256]| (t, photometer.uvd_matrix()))
    } else {
        None
    };
    let mut last_now = None;
    let mut last_pair = None;
    let mut visit = |pixel: usize| {
        if let Some(found) = transition(
            pixel,
            now,
            earlier,
            photometer,
            bt709_fifth_table,
            chroma8_fifth,
            distance,
            &mut last_now,
            &mut last_pair,
        ) {
            detected.record(
                now.saturated_red[pixel],
                now.code_values[pixel].rgb(),
                found.then,
                found.against_black,
            );
            transitions[pixel] = Some(found.direction);
        }
    };
    let (blocks, tail) = now.saturated_red.as_chunks::<8>();
    // A byte is nonzero only if the pixel changed sides of the red test.
    // At 25 frames per second the lookback fits two earlier frames.
    let word = |flags: &[bool; 8]| u64::from_le_bytes(flags.map(u8::from));
    let first = before.saturated_red.as_chunks::<8>().0;
    for (i, (current, previous)) in blocks.iter().zip(first).enumerate() {
        let red = word(current);
        let mut candidates = red ^ word(previous);
        for plane in rest {
            candidates |= red ^ word(&plane.saturated_red.as_chunks::<8>().0[i]);
        }
        while candidates != 0 {
            visit(i * 8 + candidates.trailing_zeros() as usize / 8);
            candidates &= candidates - 1;
        }
    }
    for i in 0..tail.len() {
        visit(blocks.len() * 8 + i);
    }
    detected
}

/// Fused 8-bit sampled red detection for two `1/5` chromaticity rules sharing identical
/// `now` and `earlier` planes (e.g., `> 1/5` for WCAG/ITU-R/NHK and `>= 1/5` for Trace),
/// backed by a persistent [`BeyondCache`] shared with `share_pair` for the same photometer.
/// Both output slices must already be cleared to `None` by the caller.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "shared planes, bit-packed red masks, photometer, two 1/5 distances, persistent cache, and two pre-cleared bitmask outputs"
)]
pub(crate) fn detect_pair_fifth_8_soa(
    now_r: &[u8],
    now_g: &[u8],
    now_b: &[u8],
    now_red_bits: &[u64],
    earlier_codes: &[(&[u8], &[u8], &[u8])],
    earlier_red_bits: &[&[u64]],
    changed_mask: Option<&[u64]>,
    photometer: &Photometer,
    dist_a: ChromaticityDistance,
    dist_b: ChromaticityDistance,
    cache: &mut BeyondCache,
    rise_a: &mut [u64],
    fall_a: &mut [u64],
    rise_b: &mut [u64],
    fall_b: &mut [u64],
) -> (Detected, Detected) {
    let mut det_a = Detected::default();
    let mut det_b = Detected::default();
    let Some(&(before_r, before_g, before_b)) = earlier_codes.first() else {
        return (det_a, det_b);
    };
    let Some((first_red_bits, rest_red_bits)) = earlier_red_bits.split_first() else {
        return (det_a, det_b);
    };
    let table_8: Option<&[u32; 256]> = photometer.table().try_into().ok();
    let bt709_fifth_table: Option<&[u32; 256]> = if photometer.primaries() == Primaries::Bt709 {
        table_8
    } else {
        None
    };
    let fast_bt709_table: Option<&[u32; 256]> =
        bt709_fifth_table.filter(|t| t[255] < (1_u32 << 24));
    let has_changed_mask = changed_mask.is_some();
    let uvd = photometer.uvd_matrix();
    let strict_then_incl = dist_a.comparison == crate::rule_set::Comparison::MoreThan
        && dist_b.comparison == crate::rule_set::Comparison::OrMore;
    let pixels = now_r.len();
    let num_blocks = pixels.div_ceil(64);
    for blk_idx in 0..num_blocks {
        let base = blk_idx * 64;
        let len = (pixels - base).min(64);
        let valid = if len == 64 {
            !0_u64
        } else {
            (1_u64 << len) - 1
        };
        let cm = changed_mask.map_or(valid, |masks| masks[blk_idx] & valid);
        if cm == 0 {
            continue;
        }
        let nr = now_red_bits[blk_idx];
        let mut cand = nr ^ first_red_bits[blk_idx];
        for &rb in rest_red_bits {
            cand |= nr ^ rb[blk_idx];
        }
        cand &= cm;
        if cand == 0 {
            continue;
        }
        let mut ra_w = 0_u64;
        let mut fa_w = 0_u64;
        let mut rb_w = 0_u64;
        let mut fb_w = 0_u64;
        while cand != 0 {
            let k = cand.trailing_zeros() as usize;
            cand &= cand - 1;
            let pixel = base + k;
            let now_code = [now_r[pixel], now_g[pixel], now_b[pixel]];
            if !has_changed_mask && [before_r[pixel], before_g[pixel], before_b[pixel]] == now_code
            {
                continue;
            }
            let red = ((nr >> k) & 1) != 0;
            if !red
                && let Some(table) = bt709_fifth_table
                && bt709_within_fifth_of_saturated_red(now_code.map(u16::from), table)
            {
                continue;
            }
            let mut found_a = None;
            let mut found_b = None;
            let mut now_uv: Option<[u64; 3]> = None;
            let mut now_uv32: Option<[u32; 3]> = None;
            for (&(ec_r, ec_g, ec_b), er) in earlier_codes.iter().zip(earlier_red_bits) {
                if (((er[blk_idx] >> k) & 1) != 0) == red {
                    continue;
                }
                let then_code = [ec_r[pixel], ec_g[pixel], ec_b[pixel]];
                if let Some(table) = bt709_fifth_table {
                    if red && bt709_within_fifth_of_saturated_red(then_code.map(u16::from), table) {
                        continue;
                    }
                    let (red_pt, non_red) = if red {
                        (now_code, then_code)
                    } else {
                        (then_code, now_code)
                    };
                    let rr = u64::from(table[usize::from(red_pt[0])]);
                    let ro = u64::from(table[usize::from(red_pt[1])])
                        + u64::from(table[usize::from(red_pt[2])]);
                    let pure_far = ro == 0
                        && (non_red[0] <= non_red[1]
                            || non_red[0] <= non_red[2]
                            || u64::from(table[usize::from(non_red[0])])
                                <= u64::from(table[usize::from(non_red[1])])
                                    + u64::from(table[usize::from(non_red[2])]));
                    let near_pure_far = !pure_far
                        && rr >= (ro << 4)
                        && ((non_red[0] <= non_red[1] && non_red[0] <= non_red[2])
                            || (u64::from(table[usize::from(non_red[0])]) << 1)
                                <= u64::from(table[usize::from(non_red[1])])
                                    + u64::from(table[usize::from(non_red[2])]));
                    if pure_far || near_pure_far {
                        let blk = table[usize::from(non_red[0])] == 0
                            && table[usize::from(non_red[1])] == 0
                            && table[usize::from(non_red[2])] == 0;
                        if found_a.is_none() {
                            found_a = Some((blk, then_code));
                        }
                        if found_b.is_none() {
                            found_b = Some((blk, then_code));
                        }
                        break;
                    }
                }
                let (key, slot) = BeyondCache::key_idx(now_code, then_code);
                let entry = cache.slots[slot];
                let cached =
                    if strict_then_incl && (entry & 0x0000_FFFF_FFFF_FFFF) == key && entry != 0 {
                        let tag = entry >> 48;
                        if (tag & BEYOND_TAG_HAS_PAIR) != 0 {
                            Some((
                                (tag & BEYOND_TAG_SEP_GT) != 0,
                                (tag & BEYOND_TAG_SEP_GE) != 0,
                                (tag & BEYOND_TAG_BLACK) != 0,
                            ))
                        } else if (tag & BEYOND_TAG_SEP_GT) != 0 {
                            let non_red = if red { then_code } else { now_code };
                            let blk = table_8.is_some_and(|t| {
                                t[usize::from(non_red[0])] == 0
                                    && t[usize::from(non_red[1])] == 0
                                    && t[usize::from(non_red[2])] == 0
                            });
                            cache.slots[slot] = key | BeyondCache::pack_pair_tag(true, true, blk);
                            Some((true, true, blk))
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                let (sep_a, sep_b, blk) = if let Some(hit) = cached {
                    hit
                } else if let Some(table) = fast_bt709_table
                    && let Some((sep, blk)) = bt709_fifth_fast_pair_with(
                        *now_uv32.get_or_insert_with(|| bt709_uvd32(table, now_code)),
                        table,
                        then_code,
                    )
                {
                    if strict_then_incl {
                        cache.slots[slot] = key | BeyondCache::pack_pair_tag(sep, sep, blk);
                    }
                    (sep, sep, blk)
                } else if let Some(table) = table_8
                    && let Some((sep, blk)) = chroma8_fifth_fast_with(
                        *now_uv.get_or_insert_with(|| reduce_chroma8(table, &uvd, now_code)),
                        table,
                        &uvd,
                        then_code,
                    )
                {
                    if strict_then_incl {
                        cache.slots[slot] = key | BeyondCache::pack_pair_tag(sep, sep, blk);
                    }
                    (sep, sep, blk)
                } else {
                    let c_now = photometer.chroma8_exact(now_code);
                    let c_then = photometer.chroma8_exact(then_code);
                    let sa = dist_a.separates(c_now, c_then);
                    let sb = dist_b.separates(c_now, c_then);
                    let blk = c_now.is_none() || c_then.is_none();
                    if strict_then_incl {
                        cache.slots[slot] = key | BeyondCache::pack_pair_tag(sa, sb, blk);
                    }
                    (sa, sb, blk)
                };
                if found_a.is_none() && sep_a {
                    found_a = Some((blk, then_code));
                }
                if found_b.is_none() && sep_b {
                    found_b = Some((blk, then_code));
                }
                if found_a.is_some() && found_b.is_some() {
                    break;
                }
            }
            let bit = 1_u64 << k;
            if let Some((blk, then_code)) = found_a {
                det_a.record(red, now_code.map(u16::from), then_code.map(u16::from), blk);
                if red {
                    ra_w |= bit;
                } else {
                    fa_w |= bit;
                }
            }
            if let Some((blk, then_code)) = found_b {
                det_b.record(red, now_code.map(u16::from), then_code.map(u16::from), blk);
                if red {
                    rb_w |= bit;
                } else {
                    fb_w |= bit;
                }
            }
        }
        if ra_w != 0 {
            rise_a[blk_idx] = ra_w;
        }
        if fa_w != 0 {
            fall_a[blk_idx] = fa_w;
        }
        if rb_w != 0 {
            rise_b[blk_idx] = rb_w;
        }
        if fb_w != 0 {
            fall_b[blk_idx] = fb_w;
        }
    }
    (det_a, det_b)
}

/// Fast 8-bit single-rule sampled red detection for strict `> 1/5` chromaticity (e.g., Ofcom/ISO),
/// using bit-packed red masks, `changed_mask`, BT.709 fast filters, and a persistent [`BeyondCache`]
/// shared with `share_pair` for the same photometer. Output bitmask slices must already be cleared.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "planes, bit-packed red masks, changed_mask, photometer, strict 1/5 distance, persistent cache, and pre-cleared outputs"
)]
pub(crate) fn detect_sampled_fifth_8_soa(
    now_r: &[u8],
    now_g: &[u8],
    now_b: &[u8],
    now_red_bits: &[u64],
    earlier_codes: &[(&[u8], &[u8], &[u8])],
    earlier_red_bits: &[&[u64]],
    changed_mask: Option<&[u64]>,
    photometer: &Photometer,
    distance: ChromaticityDistance,
    cache: &mut BeyondCache,
    rise_out: &mut [u64],
    fall_out: &mut [u64],
) -> Detected {
    let mut det = Detected::default();
    let Some(&(before_r, before_g, before_b)) = earlier_codes.first() else {
        return det;
    };
    let Some((first_red_bits, rest_red_bits)) = earlier_red_bits.split_first() else {
        return det;
    };
    let table_8: Option<&[u32; 256]> = photometer.table().try_into().ok();
    let bt709_fifth_table: Option<&[u32; 256]> = if photometer.primaries() == Primaries::Bt709 {
        table_8
    } else {
        None
    };
    let has_changed_mask = changed_mask.is_some();
    let uvd = photometer.uvd_matrix();
    let pixels = now_r.len();
    let num_blocks = pixels.div_ceil(64);
    for blk_idx in 0..num_blocks {
        let base = blk_idx * 64;
        let len = (pixels - base).min(64);
        let valid = if len == 64 {
            !0_u64
        } else {
            (1_u64 << len) - 1
        };
        let cm = changed_mask.map_or(valid, |masks| masks[blk_idx] & valid);
        if cm == 0 {
            continue;
        }
        let nr = now_red_bits[blk_idx];
        let mut cand = nr ^ first_red_bits[blk_idx];
        for &rb in rest_red_bits {
            cand |= nr ^ rb[blk_idx];
        }
        cand &= cm;
        if cand == 0 {
            continue;
        }
        let mut r_w = 0_u64;
        let mut f_w = 0_u64;
        while cand != 0 {
            let k = cand.trailing_zeros() as usize;
            cand &= cand - 1;
            let pixel = base + k;
            let now_code = [now_r[pixel], now_g[pixel], now_b[pixel]];
            if !has_changed_mask && [before_r[pixel], before_g[pixel], before_b[pixel]] == now_code
            {
                continue;
            }
            let red = ((nr >> k) & 1) != 0;
            if !red
                && let Some(table) = bt709_fifth_table
                && bt709_within_fifth_of_saturated_red(now_code.map(u16::from), table)
            {
                continue;
            }
            let mut now_uv: Option<[u64; 3]> = None;
            let mut now_uv32: Option<[u32; 3]> = None;
            for (&(ec_r, ec_g, ec_b), er) in earlier_codes.iter().zip(earlier_red_bits) {
                if (((er[blk_idx] >> k) & 1) != 0) == red {
                    continue;
                }
                let then_code = [ec_r[pixel], ec_g[pixel], ec_b[pixel]];
                if let Some(table) = bt709_fifth_table {
                    if red && bt709_within_fifth_of_saturated_red(then_code.map(u16::from), table) {
                        continue;
                    }
                    let (red_pt, non_red) = if red {
                        (now_code, then_code)
                    } else {
                        (then_code, now_code)
                    };
                    let rr = u64::from(table[usize::from(red_pt[0])]);
                    let ro = u64::from(table[usize::from(red_pt[1])])
                        + u64::from(table[usize::from(red_pt[2])]);
                    let pure_far = ro == 0
                        && (non_red[0] <= non_red[1]
                            || non_red[0] <= non_red[2]
                            || u64::from(table[usize::from(non_red[0])])
                                <= u64::from(table[usize::from(non_red[1])])
                                    + u64::from(table[usize::from(non_red[2])]));
                    let near_pure_far = !pure_far
                        && rr >= (ro << 4)
                        && ((non_red[0] <= non_red[1] && non_red[0] <= non_red[2])
                            || (u64::from(table[usize::from(non_red[0])]) << 1)
                                <= u64::from(table[usize::from(non_red[1])])
                                    + u64::from(table[usize::from(non_red[2])]));
                    if pure_far || near_pure_far {
                        let blk = table[usize::from(non_red[0])] == 0
                            && table[usize::from(non_red[1])] == 0
                            && table[usize::from(non_red[2])] == 0;
                        det.record(red, now_code.map(u16::from), then_code.map(u16::from), blk);
                        let bit = 1_u64 << k;
                        if red {
                            r_w |= bit;
                        } else {
                            f_w |= bit;
                        }
                        break;
                    }
                }
                let (key, slot) = BeyondCache::key_idx(now_code, then_code);
                let entry = cache.slots[slot];
                let (sep, blk) = if (entry & 0x0000_FFFF_FFFF_FFFF) == key && entry != 0 {
                    let tag = entry >> 48;
                    let s = (tag & BEYOND_TAG_SEP_GT) != 0;
                    if (tag & BEYOND_TAG_HAS_PAIR) != 0 {
                        (s, (tag & BEYOND_TAG_BLACK) != 0)
                    } else if s {
                        let non_red = if red { then_code } else { now_code };
                        let b = table_8.is_some_and(|t| {
                            t[usize::from(non_red[0])] == 0
                                && t[usize::from(non_red[1])] == 0
                                && t[usize::from(non_red[2])] == 0
                        });
                        (true, b)
                    } else {
                        (false, false)
                    }
                } else if let Some(table) = bt709_fifth_table
                    && table[255] < (1_u32 << 24)
                    && let Some((s, b)) = bt709_fifth_fast_pair_with(
                        *now_uv32.get_or_insert_with(|| bt709_uvd32(table, now_code)),
                        table,
                        then_code,
                    )
                {
                    cache.slots[slot] = key | BeyondCache::pack_pair_tag(s, s, b);
                    (s, b)
                } else if let Some(table) = table_8
                    && let Some((s, b)) = chroma8_fifth_fast_with(
                        *now_uv.get_or_insert_with(|| reduce_chroma8(table, &uvd, now_code)),
                        table,
                        &uvd,
                        then_code,
                    )
                {
                    cache.slots[slot] = key | BeyondCache::pack_pair_tag(s, s, b);
                    (s, b)
                } else {
                    let c_now = photometer.chroma8_exact(now_code);
                    let c_then = photometer.chroma8_exact(then_code);
                    let s = distance.separates(c_now, c_then);
                    let b = c_now.is_none() || c_then.is_none();
                    cache.slots[slot] = key | ((BEYOND_TAG_VALID | (u64::from(s) << 1)) << 48);
                    (s, b)
                };
                if sep {
                    det.record(red, now_code.map(u16::from), then_code.map(u16::from), blk);
                    let bit = 1_u64 << k;
                    if red {
                        r_w |= bit;
                    } else {
                        f_w |= bit;
                    }
                    break;
                }
            }
        }
        if r_w != 0 {
            rise_out[blk_idx] = r_w;
        }
        if f_w != 0 {
            fall_out[blk_idx] = f_w;
        }
    }
    det
}

/// What the count of synchronized excursions reads of a pixel at a frame
/// where the pixel has a transition.
pub(crate) trait Excursion {
    /// The last frame that showed the colour the transition is measured
    /// from.
    fn origin_frame(&self) -> FrameNumber;
    /// The newest break in the pixel's sequence of transitions.
    fn continuous_from(&self) -> FrameNumber;
}

/// Per-pixel excursion lookup for synchronized red cohorts.
pub(crate) trait ExcursionSource {
    fn len(&self) -> usize;
    fn origin_frame(&self, index: usize) -> FrameNumber;
    fn continuous_from(&self, index: usize) -> FrameNumber;
}

impl<T: Excursion> ExcursionSource for [T] {
    fn len(&self) -> usize {
        self.len()
    }

    fn origin_frame(&self, index: usize) -> FrameNumber {
        self[index].origin_frame()
    }

    fn continuous_from(&self, index: usize) -> FrameNumber {
        self[index].continuous_from()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Channel {
    Red,
    Green,
    Blue,
}

/// A monotone excursion in one linear-light component. The two fixed light
/// values can be recovered from the other components of the current sample.
///
/// Whether the origin was a saturated red and whether the leg emitted its
/// transition share one byte, so that a leg takes 12 bytes per pixel, not 16.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ChannelLeg {
    origin: u16,
    /// The last frame before movement away from the extreme.
    origin_frame: FrameNumber,
    /// The newest break in the sequence of qualifying legs on this axis.
    pub(crate) continuous_from: FrameNumber,
    channel: Option<Channel>,
    /// [`Self::ORIGIN_RED`] and [`Self::EMITTED`].
    marks: u8,
}

// A larger leg costs every pixel under WCAG 4 bytes, see
// docs/adr/0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md.
const _: () = assert!(size_of::<ChannelLeg>() == 12);

impl ChannelLeg {
    /// The mark of a leg whose origin was a saturated red.
    const ORIGIN_RED: u8 = 1;
    /// The mark of a leg that emitted its transition.
    const EMITTED: u8 = 2;

    const fn origin_red(self) -> bool {
        self.marks & Self::ORIGIN_RED != 0
    }

    const fn emitted(self) -> bool {
        self.marks & Self::EMITTED != 0
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "inlined into both 8-bit and wide single-channel band loops"
    )]
    fn advance_single(
        &mut self,
        channel: Channel,
        before: [u16; 3],
        now: [u16; 3],
        before_red: bool,
        now_red: bool,
        number: FrameNumber,
    ) -> Option<[u16; 3]> {
        let index = channel as usize;
        let previous = before[index];
        if self.channel != Some(channel)
            || (now[index] > previous && self.origin > previous)
            || (now[index] < previous && self.origin < previous)
        {
            if self.channel != Some(channel) || !self.emitted() {
                self.continuous_from = number;
            }
            self.origin_frame = number - 1;
            self.channel = Some(channel);
            self.origin = previous;
            self.marks = if before_red { Self::ORIGIN_RED } else { 0 };
        }
        if self.emitted() || self.origin_red() == now_red {
            return None;
        }
        let mut origin = now;
        origin[index] = self.origin;
        Some(origin)
    }

    #[cfg(test)]
    fn advance(
        &mut self,
        before: [u16; 3],
        now: [u16; 3],
        before_red: bool,
        now_red: bool,
        number: FrameNumber,
        light: &[u32],
    ) -> Option<[u16; 3]> {
        let changed = |i: usize| component_changed(light, before[i], now[i]);
        let channel = match (changed(0), changed(1), changed(2)) {
            (false, false, false) => return None,
            (true, false, false) => Channel::Red,
            (false, true, false) => Channel::Green,
            (false, false, true) => Channel::Blue,
            _ => {
                self.continuous_from = number;
                self.channel = None;
                return None;
            }
        };
        self.advance_single(channel, before, now, before_red, now_red, number)
    }
}

/// Maps each 8-bit code value to a monotonic light-equivalence class so
/// `class[a] != class[b]` holds iff `table[a] != table[b]`.
pub(crate) fn light_classes_8(table: &[u32]) -> Option<[u8; 256]> {
    if table.len() != 256 || !table.is_sorted() {
        return None;
    }
    let mut classes = [0_u8; 256];
    let mut current = 0_u8;
    for i in 1..256 {
        if table[i] != table[i - 1] {
            current += 1;
        }
        classes[i] = current;
    }
    Some(classes)
}

/// Visits changed code values, skipping a whole stretch when both pictures agree.
fn changed_pixels<C: CodeValues>(
    before: &[C],
    now: &[C],
    mut visit: impl FnMut(usize, [u16; 3], [u16; 3]),
) {
    const BLOCK: usize = 64;
    for (block, (before, now)) in before.chunks(BLOCK).zip(now.chunks(BLOCK)).enumerate() {
        if before == now {
            continue;
        }
        for (offset, (&shown, &seen)) in before.iter().zip(now).enumerate() {
            if shown != seen {
                visit(block * BLOCK + offset, shown.rgb(), seen.rgb());
            }
        }
    }
}

#[inline]
#[expect(
    clippy::too_many_arguments,
    reason = "single-channel leg transition emission shared by 8-bit and wide loops"
)]
fn emit_single_channel(
    leg: &mut ChannelLeg,
    channel: Channel,
    shown: [u16; 3],
    seen: [u16; 3],
    before_red: bool,
    now_red: bool,
    number: FrameNumber,
    photometer: &Photometer,
    distance: ChromaticityDistance,
    transition: &mut Option<Direction>,
) -> bool {
    let Some(origin) = leg.advance_single(channel, shown, seen, before_red, now_red, number) else {
        return false;
    };
    if photometer.primaries() == Primaries::Bt709
        && distance.numerator == 1
        && distance.denominator == 5
        && let Ok(table) = <&[u32; 256]>::try_from(photometer.table())
        && origin[0] <= 255
        && origin[1] <= 255
        && origin[2] <= 255
        && seen[0] <= 255
        && seen[1] <= 255
        && seen[2] <= 255
    {
        let other_end = if now_red { origin } else { seen };
        if bt709_within_fifth_of_saturated_red(other_end, table) {
            return false;
        }
        #[expect(clippy::cast_possible_truncation, reason = "checked <= 255 above")]
        let p1 = [origin[0] as u8, origin[1] as u8, origin[2] as u8];
        #[expect(clippy::cast_possible_truncation, reason = "checked <= 255 above")]
        let p2 = [seen[0] as u8, seen[1] as u8, seen[2] as u8];
        if let Some((separated, against_black)) = bt709_fifth_fast_pair(table, p1, p2) {
            if separated && !against_black {
                *transition = Some(if now_red {
                    Direction::Rising
                } else {
                    Direction::Falling
                });
                leg.marks |= ChannelLeg::EMITTED;
                return true;
            }
            return false;
        }
    }
    if let (Some(start), Some(end)) = (
        photometer.chromaticity(origin),
        photometer.chromaticity(seen),
    ) && distance.separates(Some(start), Some(end))
    {
        *transition = Some(if now_red {
            Direction::Rising
        } else {
            Direction::Falling
        });
        leg.marks |= ChannelLeg::EMITTED;
        return true;
    }
    false
}

/// Adds red transitions whose endpoints lie on one observed monotone RGB leg.
/// A change to a second channel ends the comparison at its previous sample.
///
/// `active` holds one bit per pixel of the band: bit `i` is set iff
/// `legs[i].channel.is_some()`. When >= 2 channels change and bit `i` is clear,
/// `legs[i]` is untouched because `continuous_from` is overwritten before it
/// can ever be read on a future single-channel leg.
#[expect(
    clippy::too_many_arguments,
    reason = "frame number, band leg state, active bitset, before/now planes, photometer, classes, distance and output"
)]
pub(crate) fn detect_single_channel<C: CodeValues>(
    number: FrameNumber,
    legs: &mut [ChannelLeg],
    active: &mut [u64],
    before: RedPlanes<'_, C>,
    now: RedPlanes<'_, C>,
    shares: RedShares<'_>,
    classes_8: Option<&[u8; 256]>,
    no_red_either: bool,
    distance: ChromaticityDistance,
    changed_mask: Option<&[u64]>,
    transitions: &mut [Option<Direction>],
) -> bool {
    const BLOCK: usize = 64;
    let photometer = shares.photometer;
    if let (Some(before_8), Some(now_8), Some(classes)) = (
        C::as_bytes(before.code_values),
        C::as_bytes(now.code_values),
        classes_8,
    ) {
        return detect_single_channel_8(
            number,
            legs,
            active,
            before_8,
            now_8,
            before.saturated_red,
            now.saturated_red,
            shares,
            classes,
            no_red_either,
            distance,
            changed_mask,
            transitions,
        );
    }
    let light = photometer.table();
    let mut added = false;
    for (block_idx, (before_blk, now_blk)) in before
        .code_values
        .chunks(BLOCK)
        .zip(now.code_values.chunks(BLOCK))
        .enumerate()
    {
        if before_blk == now_blk {
            continue;
        }
        let mut active_word = active[block_idx];
        let mut word_changed = false;
        let base = block_idx * BLOCK;
        for (offset, (&shown, &seen)) in before_blk.iter().zip(now_blk).enumerate() {
            if shown == seen {
                continue;
            }
            let shown = shown.rgb();
            let seen = seen.rgb();
            let c0 = component_changed(light, shown[0], seen[0]);
            let c1 = component_changed(light, shown[1], seen[1]);
            let c2 = component_changed(light, shown[2], seen[2]);
            let count = u8::from(c0) + u8::from(c1) + u8::from(c2);
            if count == 0 {
                continue;
            }
            let bit = 1_u64 << offset;
            if count > 1 {
                if active_word & bit != 0 {
                    active_word &= !bit;
                    word_changed = true;
                    let leg = &mut legs[base + offset];
                    leg.continuous_from = number;
                    leg.channel = None;
                }
                continue;
            }
            let channel = if c0 {
                Channel::Red
            } else if c1 {
                Channel::Green
            } else {
                Channel::Blue
            };
            if active_word & bit == 0 {
                active_word |= bit;
                word_changed = true;
            }
            let i = base + offset;
            added |= emit_single_channel(
                &mut legs[i],
                channel,
                shown,
                seen,
                before.saturated_red[i],
                now.saturated_red[i],
                number,
                photometer,
                distance,
                &mut transitions[i],
            );
        }
        if word_changed {
            active[block_idx] = active_word;
        }
    }
    added
}

/// Whether a non-red leg on `channel` that moved from `shown` to `seen` can never reach a
/// saturated red in the content's own primaries by going on along that channel: either it
/// moves away from red, or even the extreme code value of the channel stays below
/// `R >= 4 * (G + B)` with the other two components held.
#[inline]
fn leg_is_doomed_8(
    channel: Channel,
    shown: [u8; 3],
    seen: [u8; 3],
    table: &[u32; 256],
    min_light: u64,
    max_light: u64,
) -> bool {
    match channel {
        Channel::Red => {
            seen[0] < shown[0]
                || max_light
                    < 4 * (u64::from(table[usize::from(seen[1])])
                        + u64::from(table[usize::from(seen[2])]))
        }
        Channel::Green => {
            seen[1] > shown[1] || {
                let r = u64::from(table[usize::from(seen[0])]);
                r == 0 || r < 4 * (min_light + u64::from(table[usize::from(seen[2])]))
            }
        }
        Channel::Blue => {
            seen[2] > shown[2] || {
                let r = u64::from(table[usize::from(seen[0])]);
                r == 0 || r < 4 * (u64::from(table[usize::from(seen[1])]) + min_light)
            }
        }
    }
}

/// The bounds `(low, high)` such that `classes[a] != classes[b]` holds iff
/// `a.clamp(low, high) != b.clamp(low, high)`, when the classes change at every code value
/// from their first change to their last.
pub(crate) fn class_clamp_8(classes: &[u8; 256]) -> Option<(u8, u8)> {
    let steps = || (1..256).filter(|&i| classes[i] != classes[i - 1]);
    let first = steps().next()?;
    let last = steps().next_back()?;
    (steps().count() == last - first + 1)
        .then(|| Some((u8::try_from(first - 1).ok()?, u8::try_from(last).ok()?)))
        .flatten()
}

/// Largest 8-bit code `c` with `4 * table[c] <= table[255]` (for monotone tables):
/// any G or B byte strictly above this proves a Red-channel leg cannot reach `R/(R+G+B) >= 4/5`.
pub(crate) fn compute_max_gb_for_red(table: &[u32; 256]) -> u8 {
    let max_light = u64::from(table[255]);
    u8::try_from(
        table
            .partition_point(|&v| 4 * u64::from(v) <= max_light)
            .saturating_sub(1),
    )
    .expect("table index fits in u8")
}

/// Precomputed per-photometry lookup tables for `detect_single_channel_8_with_masks`
/// so doomed-leg pruning never rebuilds two 512B tables per 2-row tile.
#[derive(Clone, Debug)]
pub(crate) struct SingleChannelLut {
    pub(crate) sorted: bool,
    pub(crate) max_other_for_red: [i16; 256],
    pub(crate) max_other_for_gb: [i16; 256],
}

impl SingleChannelLut {
    #[expect(
        clippy::cast_sign_loss,
        reason = "hi >= 0 and gb + 1 >= 0 are checked immediately before indexing table"
    )]
    pub(crate) fn new(table: &[u32; 256]) -> Self {
        let sorted = table.is_sorted();
        let mut max_other_for_red = [-1_i16; 256];
        let mut max_other_for_gb = [-1_i16; 256];
        if sorted {
            let min_light = u64::from(table[0]);
            let max_light = u64::from(table[255]);
            let mut hi = 255_isize;
            for c in 0..256 {
                let vc = u64::from(table[c]);
                while hi >= 0 && 4 * (vc + u64::from(table[hi as usize])) > max_light {
                    hi -= 1;
                }
                #[expect(clippy::cast_possible_truncation, reason = "hi in -1..=255")]
                {
                    max_other_for_red[c] = hi as i16;
                }
            }
            let mut gb = -1_isize;
            for r in 0..256 {
                let vr = u64::from(table[r]);
                if vr == 0 {
                    max_other_for_gb[r] = -1;
                    continue;
                }
                while gb + 1 < 256 && 4 * (min_light + u64::from(table[(gb + 1) as usize])) <= vr {
                    gb += 1;
                }
                #[expect(clippy::cast_possible_truncation, reason = "gb in -1..=255")]
                {
                    max_other_for_gb[r] = gb as i16;
                }
            }
        }
        Self {
            sorted,
            max_other_for_red,
            max_other_for_gb,
        }
    }

    /// Returns `true` iff every non-doomed leg under `other` is also non-doomed under `self`.
    pub(crate) fn covers(&self, other: &Self) -> bool {
        self.sorted
            && other.sorted
            && (0..256).all(|c| {
                other.max_other_for_red[c] <= self.max_other_for_red[c]
                    && other.max_other_for_gb[c] <= self.max_other_for_gb[c]
            })
    }
}

/// Specialized 8-bit single-channel scan using precomputed per-64-pixel `(single, multi)`
/// clamped-class change bitmasks and bit-packed red masks so blocks with zero single-channel
/// pixels skip RGB loads and emit directly into `(rise_out, fall_out)` bitmasks.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "8-bit single-channel leg state, planes, precomputed single/multi bitmasks, and bitmask outputs"
)]
pub(crate) fn detect_single_channel_8_with_masks_soa(
    number: FrameNumber,
    legs: &mut [ChannelLeg],
    active: &mut [u64],
    before_r: &[u8],
    before_g: &[u8],
    before_b: &[u8],
    now_r: &[u8],
    now_g: &[u8],
    now_b: &[u8],
    before_red_bits: &[u64],
    now_red_bits: &[u64],
    shares: RedShares<'_>,
    classes: &[u8; 256],
    clamp_low: u8,
    max_gb_for_red: u8,
    sc_lut: &SingleChannelLut,
    no_red_either: bool,
    distance: ChromaticityDistance,
    single_masks: &[u64],
    multi_masks: &[u64],
    toward_masks: &[u64],
    rise_out: &mut [u64],
    fall_out: &mut [u64],
) -> bool {
    const BLOCK: usize = 64;
    let photometer = shares.photometer;
    let table: &[u32; 256] = photometer
        .table()
        .try_into()
        .expect("8-bit classes imply a 256-entry table");
    let own_test = shares.test == RedTest::Own;
    let min_light = u64::from(table[0]);
    let max_light = u64::from(table[255]);
    let _ = (classes, max_gb_for_red);
    let table_sorted = own_test && sc_lut.sorted;
    let max_other_for_red = &sc_lut.max_other_for_red;
    let max_other_for_gb = &sc_lut.max_other_for_gb;
    let mut added = false;
    let num_blocks = now_r.len().div_ceil(BLOCK);
    for block_idx in 0..num_blocks {
        let mut active_word = active[block_idx];
        let mut word_changed = false;
        let multi = multi_masks[block_idx];
        if active_word & multi != 0 {
            active_word &= !multi;
            word_changed = true;
        }
        let mut cand_mask = single_masks[block_idx];
        let (b_red_w, n_red_w) = if no_red_either {
            (0_u64, 0_u64)
        } else {
            (before_red_bits[block_idx], now_red_bits[block_idx])
        };
        if own_test {
            cand_mask &= active_word | toward_masks[block_idx] | b_red_w | n_red_w;
        }
        if cand_mask == 0 {
            if word_changed {
                active[block_idx] = active_word;
            }
            continue;
        }
        let base = block_idx * BLOCK;
        let mut rise_w = 0_u64;
        let mut fall_w = 0_u64;
        while cand_mask != 0 {
            let offset = cand_mask.trailing_zeros() as usize;
            cand_mask &= cand_mask - 1;
            let bit = 1_u64 << offset;
            let i = base + offset;
            let b_red = (b_red_w & bit) != 0;
            let n_red = (n_red_w & bit) != 0;
            let sr0 = before_r[i];
            let nr0 = now_r[i];
            if active_word & bit == 0 {
                let (channel, shown, seen) = if sr0.max(clamp_low) == nr0.max(clamp_low) {
                    let sg0 = before_g[i];
                    let ng0 = now_g[i];
                    if sg0.max(clamp_low) == ng0.max(clamp_low) {
                        let sb0 = before_b[i];
                        let nb0 = now_b[i];
                        if own_test
                            && !b_red
                            && !n_red
                            && table_sorted
                            && (nb0 > sb0 || i16::from(ng0) > max_other_for_gb[usize::from(nr0)])
                        {
                            continue;
                        }
                        (Channel::Blue, [sr0, sg0, sb0], [nr0, ng0, nb0])
                    } else {
                        if own_test
                            && !b_red
                            && !n_red
                            && table_sorted
                            && (ng0 > sg0
                                || i16::from(now_b[i]) > max_other_for_gb[usize::from(nr0)])
                        {
                            continue;
                        }
                        (
                            Channel::Green,
                            [sr0, sg0, before_b[i]],
                            [nr0, ng0, now_b[i]],
                        )
                    }
                } else {
                    if own_test
                        && !b_red
                        && !n_red
                        && table_sorted
                        && (nr0 < sr0
                            || i16::from(now_b[i]) > max_other_for_red[usize::from(now_g[i])])
                    {
                        continue;
                    }
                    (
                        Channel::Red,
                        [sr0, before_g[i], before_b[i]],
                        [nr0, now_g[i], now_b[i]],
                    )
                };
                if own_test
                    && !b_red
                    && !n_red
                    && !table_sorted
                    && leg_is_doomed_8(channel, shown, seen, table, min_light, max_light)
                {
                    continue;
                }
                active_word |= bit;
                word_changed = true;
                let marks = if b_red { ChannelLeg::ORIGIN_RED } else { 0 };
                legs[i] = ChannelLeg {
                    origin: u16::from(shown[channel as usize]),
                    origin_frame: number - 1,
                    continuous_from: number,
                    channel: Some(channel),
                    marks,
                };
                if b_red == n_red {
                    continue;
                }
                let mut tr_slot = None;
                if emit_single_channel(
                    &mut legs[i],
                    channel,
                    shown.map(u16::from),
                    seen.map(u16::from),
                    b_red,
                    n_red,
                    number,
                    photometer,
                    distance,
                    &mut tr_slot,
                ) {
                    added = true;
                    match tr_slot {
                        Some(Direction::Rising) => rise_w |= bit,
                        Some(Direction::Falling) => fall_w |= bit,
                        None => {}
                    }
                }
                continue;
            }
            let shown = [sr0, before_g[i], before_b[i]];
            let seen = [nr0, now_g[i], now_b[i]];
            let channel = if shown[0].max(clamp_low) != seen[0].max(clamp_low) {
                Channel::Red
            } else if shown[1].max(clamp_low) != seen[1].max(clamp_low) {
                Channel::Green
            } else {
                Channel::Blue
            };
            let mut tr_slot = None;
            if emit_single_channel(
                &mut legs[i],
                channel,
                shown.map(u16::from),
                seen.map(u16::from),
                b_red,
                n_red,
                number,
                photometer,
                distance,
                &mut tr_slot,
            ) {
                added = true;
                match tr_slot {
                    Some(Direction::Rising) => rise_w |= bit,
                    Some(Direction::Falling) => fall_w |= bit,
                    None => {}
                }
            }
            let leg = &legs[i];
            if own_test && !n_red && !leg.emitted() && !leg.origin_red() {
                let doomed = if table_sorted {
                    match channel {
                        Channel::Red => {
                            seen[0] < shown[0]
                                || i16::from(seen[2]) > max_other_for_red[usize::from(seen[1])]
                        }
                        Channel::Green => {
                            seen[1] > shown[1]
                                || i16::from(seen[2]) > max_other_for_gb[usize::from(seen[0])]
                        }
                        Channel::Blue => {
                            seen[2] > shown[2]
                                || i16::from(seen[1]) > max_other_for_gb[usize::from(seen[0])]
                        }
                    }
                } else {
                    leg_is_doomed_8(channel, shown, seen, table, min_light, max_light)
                };
                if doomed {
                    active_word &= !bit;
                    word_changed = true;
                }
            }
        }
        if rise_w != 0 {
            rise_out[block_idx] = rise_w;
        }
        if fall_w != 0 {
            fall_out[block_idx] = fall_w;
        }
        if word_changed {
            active[block_idx] = active_word;
        }
    }
    added
}

/// Fused dual-photometry 8-bit single-channel scan for detached `(BT.1886, Ofcom)` pairs:
/// reads `single_masks`/`multi_masks`/`toward_masks` and RGB planes once, determines the changed
/// channel once, and short-circuits both detectors on doomed legs when `a_covers_b`.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "fused dual-photometry 8-bit single-channel scan over shared precomputed bitmasks"
)]
pub(crate) fn detect_single_channel_pair_8_soa(
    number: FrameNumber,
    legs_a: &mut [ChannelLeg],
    active_a: &mut [u64],
    legs_b: &mut [ChannelLeg],
    active_b: &mut [u64],
    before_r: &[u8],
    before_g: &[u8],
    before_b: &[u8],
    now_r: &[u8],
    now_g: &[u8],
    now_b: &[u8],
    before_red_a: &[u64],
    now_red_a: &[u64],
    before_red_b: &[u64],
    now_red_b: &[u64],
    shares_a: RedShares<'_>,
    shares_b: RedShares<'_>,
    clamp_low: u8,
    sc_lut_a: &SingleChannelLut,
    sc_lut_b: &SingleChannelLut,
    a_covers_b: bool,
    no_red_either_a: bool,
    no_red_either_b: bool,
    distance_a: ChromaticityDistance,
    distance_b: ChromaticityDistance,
    single_masks: &[u64],
    multi_masks: &[u64],
    toward_masks: &[u64],
    rise_out_a: &mut [u64],
    fall_out_a: &mut [u64],
    rise_out_b: &mut [u64],
    fall_out_b: &mut [u64],
) -> (bool, bool) {
    const BLOCK: usize = 64;
    #[inline]
    fn is_doomed_sorted(
        channel: Channel,
        shown: [u8; 3],
        seen: [u8; 3],
        mor: &[i16; 256],
        mog: &[i16; 256],
    ) -> bool {
        match channel {
            Channel::Red => seen[0] < shown[0] || i16::from(seen[2]) > mor[usize::from(seen[1])],
            Channel::Green => seen[1] > shown[1] || i16::from(seen[2]) > mog[usize::from(seen[0])],
            Channel::Blue => seen[2] > shown[2] || i16::from(seen[1]) > mog[usize::from(seen[0])],
        }
    }

    let photo_a = shares_a.photometer;
    let photo_b = shares_b.photometer;
    let table_a: &[u32; 256] = photo_a
        .table()
        .try_into()
        .expect("8-bit classes imply a 256-entry table");
    let table_b: &[u32; 256] = photo_b
        .table()
        .try_into()
        .expect("8-bit classes imply a 256-entry table");
    let own_a = shares_a.test == RedTest::Own;
    let own_b = shares_b.test == RedTest::Own;
    let min_a = u64::from(table_a[0]);
    let max_a = u64::from(table_a[255]);
    let min_b = u64::from(table_b[0]);
    let max_b = u64::from(table_b[255]);
    let sorted_a = own_a && sc_lut_a.sorted;
    let sorted_b = own_b && sc_lut_b.sorted;
    let mor_a = &sc_lut_a.max_other_for_red;
    let mog_a = &sc_lut_a.max_other_for_gb;
    let mor_b = &sc_lut_b.max_other_for_red;
    let mog_b = &sc_lut_b.max_other_for_gb;
    let fast_cover = a_covers_b && sorted_a && sorted_b;

    let mut added_a = false;
    let mut added_b = false;
    let num_blocks = now_r.len().div_ceil(BLOCK);
    for block_idx in 0..num_blocks {
        let mut act_a = active_a[block_idx];
        let mut act_b = active_b[block_idx];
        let mut ch_a = false;
        let mut ch_b = false;
        let multi = multi_masks[block_idx];
        if act_a & multi != 0 {
            act_a &= !multi;
            ch_a = true;
        }
        if act_b & multi != 0 {
            act_b &= !multi;
            ch_b = true;
        }
        let single = single_masks[block_idx];
        let (b_red_a, n_red_a) = if no_red_either_a {
            (0_u64, 0_u64)
        } else {
            (before_red_a[block_idx], now_red_a[block_idx])
        };
        let (b_red_b, n_red_b) = if no_red_either_b {
            (0_u64, 0_u64)
        } else {
            (before_red_b[block_idx], now_red_b[block_idx])
        };
        let toward = toward_masks[block_idx];
        let cand_a = if own_a {
            single & (act_a | toward | b_red_a | n_red_a)
        } else {
            single
        };
        let cand_b = if own_b {
            single & (act_b | toward | b_red_b | n_red_b)
        } else {
            single
        };
        let mut cand_u = cand_a | cand_b;
        if cand_u == 0 {
            if ch_a {
                active_a[block_idx] = act_a;
            }
            if ch_b {
                active_b[block_idx] = act_b;
            }
            continue;
        }
        let base = block_idx * BLOCK;
        let mut rise_a = 0_u64;
        let mut fall_a = 0_u64;
        let mut rise_b = 0_u64;
        let mut fall_b = 0_u64;
        while cand_u != 0 {
            let offset = cand_u.trailing_zeros() as usize;
            cand_u &= cand_u - 1;
            let bit = 1_u64 << offset;
            let i = base + offset;
            let do_a = (cand_a & bit) != 0;
            let do_b = (cand_b & bit) != 0;
            let bra = (b_red_a & bit) != 0;
            let nra = (n_red_a & bit) != 0;
            let brb = (b_red_b & bit) != 0;
            let nrb = (n_red_b & bit) != 0;
            let sr0 = before_r[i];
            let nr0 = now_r[i];
            let (channel, shown, seen) = if sr0.max(clamp_low) == nr0.max(clamp_low) {
                let sg0 = before_g[i];
                let ng0 = now_g[i];
                if sg0.max(clamp_low) == ng0.max(clamp_low) {
                    let sb0 = before_b[i];
                    let nb0 = now_b[i];
                    if fast_cover
                        && do_a
                        && do_b
                        && (act_a & bit) == 0
                        && (act_b & bit) == 0
                        && !bra
                        && !nra
                        && !brb
                        && !nrb
                        && (nb0 > sb0 || i16::from(ng0) > mog_a[usize::from(nr0)])
                    {
                        continue;
                    }
                    (Channel::Blue, [sr0, sg0, sb0], [nr0, ng0, nb0])
                } else {
                    let nb0 = now_b[i];
                    if fast_cover
                        && do_a
                        && do_b
                        && (act_a & bit) == 0
                        && (act_b & bit) == 0
                        && !bra
                        && !nra
                        && !brb
                        && !nrb
                        && (ng0 > sg0 || i16::from(nb0) > mog_a[usize::from(nr0)])
                    {
                        continue;
                    }
                    (Channel::Green, [sr0, sg0, before_b[i]], [nr0, ng0, nb0])
                }
            } else {
                let ng0 = now_g[i];
                let nb0 = now_b[i];
                if fast_cover
                    && do_a
                    && do_b
                    && (act_a & bit) == 0
                    && (act_b & bit) == 0
                    && !bra
                    && !nra
                    && !brb
                    && !nrb
                    && (nr0 < sr0 || i16::from(nb0) > mor_a[usize::from(ng0)])
                {
                    continue;
                }
                (
                    Channel::Red,
                    [sr0, before_g[i], before_b[i]],
                    [nr0, ng0, nb0],
                )
            };

            let mut a_fresh_doomed = false;
            if do_a {
                if (act_a & bit) == 0 {
                    let doomed = own_a
                        && !bra
                        && !nra
                        && if sorted_a {
                            is_doomed_sorted(channel, shown, seen, mor_a, mog_a)
                        } else {
                            leg_is_doomed_8(channel, shown, seen, table_a, min_a, max_a)
                        };
                    if doomed {
                        a_fresh_doomed = true;
                    } else {
                        act_a |= bit;
                        ch_a = true;
                        let marks = if bra { ChannelLeg::ORIGIN_RED } else { 0 };
                        legs_a[i] = ChannelLeg {
                            origin: u16::from(shown[channel as usize]),
                            origin_frame: number - 1,
                            continuous_from: number,
                            channel: Some(channel),
                            marks,
                        };
                        if bra != nra {
                            let mut tr_slot = None;
                            if emit_single_channel(
                                &mut legs_a[i],
                                channel,
                                shown.map(u16::from),
                                seen.map(u16::from),
                                bra,
                                nra,
                                number,
                                photo_a,
                                distance_a,
                                &mut tr_slot,
                            ) {
                                added_a = true;
                                match tr_slot {
                                    Some(Direction::Rising) => rise_a |= bit,
                                    Some(Direction::Falling) => fall_a |= bit,
                                    None => {}
                                }
                            }
                        }
                    }
                } else {
                    let mut tr_slot = None;
                    if emit_single_channel(
                        &mut legs_a[i],
                        channel,
                        shown.map(u16::from),
                        seen.map(u16::from),
                        bra,
                        nra,
                        number,
                        photo_a,
                        distance_a,
                        &mut tr_slot,
                    ) {
                        added_a = true;
                        match tr_slot {
                            Some(Direction::Rising) => rise_a |= bit,
                            Some(Direction::Falling) => fall_a |= bit,
                            None => {}
                        }
                    }
                    let leg = &legs_a[i];
                    if own_a && !nra && !leg.emitted() && !leg.origin_red() {
                        let doomed = if sorted_a {
                            is_doomed_sorted(channel, shown, seen, mor_a, mog_a)
                        } else {
                            leg_is_doomed_8(channel, shown, seen, table_a, min_a, max_a)
                        };
                        if doomed {
                            act_a &= !bit;
                            ch_a = true;
                        }
                    }
                }
            }

            if do_b {
                if (act_b & bit) == 0 {
                    if fast_cover && a_fresh_doomed && !brb && !nrb {
                        continue;
                    }
                    let doomed = own_b
                        && !brb
                        && !nrb
                        && if sorted_b {
                            is_doomed_sorted(channel, shown, seen, mor_b, mog_b)
                        } else {
                            leg_is_doomed_8(channel, shown, seen, table_b, min_b, max_b)
                        };
                    if !doomed {
                        act_b |= bit;
                        ch_b = true;
                        let marks = if brb { ChannelLeg::ORIGIN_RED } else { 0 };
                        legs_b[i] = ChannelLeg {
                            origin: u16::from(shown[channel as usize]),
                            origin_frame: number - 1,
                            continuous_from: number,
                            channel: Some(channel),
                            marks,
                        };
                        if brb != nrb {
                            let mut tr_slot = None;
                            if emit_single_channel(
                                &mut legs_b[i],
                                channel,
                                shown.map(u16::from),
                                seen.map(u16::from),
                                brb,
                                nrb,
                                number,
                                photo_b,
                                distance_b,
                                &mut tr_slot,
                            ) {
                                added_b = true;
                                match tr_slot {
                                    Some(Direction::Rising) => rise_b |= bit,
                                    Some(Direction::Falling) => fall_b |= bit,
                                    None => {}
                                }
                            }
                        }
                    }
                } else {
                    let mut tr_slot = None;
                    if emit_single_channel(
                        &mut legs_b[i],
                        channel,
                        shown.map(u16::from),
                        seen.map(u16::from),
                        brb,
                        nrb,
                        number,
                        photo_b,
                        distance_b,
                        &mut tr_slot,
                    ) {
                        added_b = true;
                        match tr_slot {
                            Some(Direction::Rising) => rise_b |= bit,
                            Some(Direction::Falling) => fall_b |= bit,
                            None => {}
                        }
                    }
                    let leg = &legs_b[i];
                    if own_b && !nrb && !leg.emitted() && !leg.origin_red() {
                        let doomed = if sorted_b {
                            is_doomed_sorted(channel, shown, seen, mor_b, mog_b)
                        } else {
                            leg_is_doomed_8(channel, shown, seen, table_b, min_b, max_b)
                        };
                        if doomed {
                            act_b &= !bit;
                            ch_b = true;
                        }
                    }
                }
            }
        }
        if rise_a != 0 {
            rise_out_a[block_idx] = rise_a;
        }
        if fall_a != 0 {
            fall_out_a[block_idx] = fall_a;
        }
        if rise_b != 0 {
            rise_out_b[block_idx] = rise_b;
        }
        if fall_b != 0 {
            fall_out_b[block_idx] = fall_b;
        }
        if ch_a {
            active_a[block_idx] = act_a;
        }
        if ch_b {
            active_b[block_idx] = act_b;
        }
    }
    (added_a, added_b)
}

#[expect(
    clippy::too_many_arguments,
    reason = "specialized 8-bit single-channel band scan"
)]
#[expect(
    clippy::too_many_lines,
    reason = "per-pixel single-channel leg scan; the block skip, change mask and leg updates share one block's values (ADR 0310)"
)]
fn detect_single_channel_8(
    number: FrameNumber,
    legs: &mut [ChannelLeg],
    active: &mut [u64],
    before_codes: &[[u8; 3]],
    now_codes: &[[u8; 3]],
    before_red: &[bool],
    now_red: &[bool],
    shares: RedShares<'_>,
    classes: &[u8; 256],
    no_red_either: bool,
    distance: ChromaticityDistance,
    changed_mask: Option<&[u64]>,
    transitions: &mut [Option<Direction>],
) -> bool {
    const BLOCK: usize = 64;
    let photometer = shares.photometer;
    let table: &[u32; 256] = photometer
        .table()
        .try_into()
        .expect("8-bit classes imply a 256-entry table");
    let own_test = shares.test == RedTest::Own;
    let min_light = u64::from(table[0]);
    let max_light = u64::from(table[255]);
    let class_clamp = class_clamp_8(classes);
    let mut added = false;
    for (block_idx, (before_blk, now_blk)) in before_codes
        .chunks(BLOCK)
        .zip(now_codes.chunks(BLOCK))
        .enumerate()
    {
        let mut active_word = active[block_idx];
        let pre_mask = changed_mask.map(|masks| masks[block_idx]);
        if pre_mask == Some(0) {
            continue;
        }
        if pre_mask.is_none() && same(before_blk.as_flattened(), now_blk.as_flattened()) {
            continue;
        }
        let sparse_mask = pre_mask.filter(|&m| m.count_ones() <= 8);
        let mut word_changed = false;
        let base = block_idx * BLOCK;
        let mut cand_mask = if let Some(mask) = sparse_mask {
            mask
        } else if let Some((low, high)) = class_clamp {
            let mut flags = [0_u8; BLOCK];
            if active_word == 0 && own_test && no_red_either {
                for ((flag, &shown), &seen) in flags.iter_mut().zip(before_blk).zip(now_blk) {
                    let r0 = shown[0].clamp(low, high);
                    let r1 = seen[0].clamp(low, high);
                    let g0 = shown[1].clamp(low, high);
                    let g1 = seen[1].clamp(low, high);
                    let b0 = shown[2].clamp(low, high);
                    let b1 = seen[2].clamp(low, high);
                    let sum = u8::from(r0 != r1) + u8::from(g0 != g1) + u8::from(b0 != b1);
                    #[expect(
                        clippy::needless_bitwise_bool,
                        reason = "branch-free direction check enables auto-vectorization"
                    )]
                    let toward_red = (r1 > r0) | (g1 < g0) | (b1 < b0);
                    *flag = u8::from((sum == 1) && toward_red);
                }
                pack_flags_64(&flags, now_blk.len())
            } else {
                let mut multi = [0_u8; BLOCK];
                for (((flag, mflag), &shown), &seen) in flags
                    .iter_mut()
                    .zip(multi.iter_mut())
                    .zip(before_blk)
                    .zip(now_blk)
                {
                    let r0 = shown[0].clamp(low, high);
                    let r1 = seen[0].clamp(low, high);
                    let g0 = shown[1].clamp(low, high);
                    let g1 = seen[1].clamp(low, high);
                    let b0 = shown[2].clamp(low, high);
                    let b1 = seen[2].clamp(low, high);
                    let sum = u8::from(r0 != r1) + u8::from(g0 != g1) + u8::from(b0 != b1);
                    *flag = u8::from(sum == 1);
                    *mflag = u8::from(sum > 1);
                }
                if active_word != 0 {
                    let multi_mask = pack_flags_64(&multi, now_blk.len());
                    if active_word & multi_mask != 0 {
                        active_word &= !multi_mask;
                        word_changed = true;
                    }
                }
                pack_flags_64(&flags, now_blk.len())
            }
        } else {
            let mut mask = 0_u64;
            let mut multi_mask = 0_u64;
            for (offset, (&shown, &seen)) in before_blk.iter().zip(now_blk).enumerate() {
                let c0 = classes[usize::from(shown[0])] != classes[usize::from(seen[0])];
                let c1 = classes[usize::from(shown[1])] != classes[usize::from(seen[1])];
                let c2 = classes[usize::from(shown[2])] != classes[usize::from(seen[2])];
                let count = u8::from(c0) + u8::from(c1) + u8::from(c2);
                mask |= u64::from(count == 1) << offset;
                multi_mask |= u64::from(count > 1) << offset;
            }
            if active_word & multi_mask != 0 {
                active_word &= !multi_mask;
                word_changed = true;
            }
            mask
        };
        while cand_mask != 0 {
            let offset = cand_mask.trailing_zeros() as usize;
            cand_mask &= cand_mask - 1;
            let shown = before_blk[offset];
            let seen = now_blk[offset];
            let bit = 1_u64 << offset;
            let c0 = classes[usize::from(shown[0])] != classes[usize::from(seen[0])];
            let c1 = classes[usize::from(shown[1])] != classes[usize::from(seen[1])];
            let c2 = classes[usize::from(shown[2])] != classes[usize::from(seen[2])];
            let count = u8::from(c0) + u8::from(c1) + u8::from(c2);
            if count == 0 {
                continue;
            }
            if count > 1 {
                if active_word & bit != 0 {
                    // Lazy clear: the next fresh start overwrites `legs[i]` completely without
                    // reading stale fields, avoiding a DRAM miss on multi-channel changes.
                    active_word &= !bit;
                    word_changed = true;
                }
                continue;
            }
            let i = base + offset;
            let (b_red, n_red) = if no_red_either {
                (false, false)
            } else {
                (before_red[i], now_red[i])
            };
            let channel = if c0 {
                Channel::Red
            } else if c1 {
                Channel::Green
            } else {
                Channel::Blue
            };
            if active_word & bit == 0 {
                // Under `RedTest::Own`, a fresh non-red monotonic single-channel leg that
                // cannot possibly reach `R > 0 && R >= 4*(G + B)` by continuing along its
                // channel can never emit, and any reversal or channel switch overwrites
                // `continuous_from`. Skipping it avoids reading or writing `legs[i]`.
                if own_test
                    && !b_red
                    && !n_red
                    && leg_is_doomed_8(channel, shown, seen, table, min_light, max_light)
                {
                    continue;
                }
                active_word |= bit;
                word_changed = true;
                let marks = if b_red { ChannelLeg::ORIGIN_RED } else { 0 };
                legs[i] = ChannelLeg {
                    origin: u16::from(shown[channel as usize]),
                    origin_frame: number - 1,
                    continuous_from: number,
                    channel: Some(channel),
                    marks,
                };
                if b_red == n_red {
                    continue;
                }
            }
            added |= emit_single_channel(
                &mut legs[i],
                channel,
                shown.map(u16::from),
                seen.map(u16::from),
                b_red,
                n_red,
                number,
                photometer,
                distance,
                &mut transitions[i],
            );
            // A leg that has emitted nothing, did not start at a saturated red and cannot reach
            // one along its channel ends without emitting, and its next start overwrites all of
            // it, as for a leg never started.
            let leg = &legs[i];
            if own_test
                && !n_red
                && !leg.emitted()
                && !leg.origin_red()
                && leg_is_doomed_8(channel, shown, seen, table, min_light, max_light)
            {
                active_word &= !bit;
                word_changed = true;
            }
        }
        if word_changed {
            active[block_idx] = active_word;
        }
    }
    added
}

impl Excursion for ChannelLeg {
    fn origin_frame(&self) -> FrameNumber {
        self.origin_frame
    }

    fn continuous_from(&self) -> FrameNumber {
        self.continuous_from
    }
}

/// What a pixel has shown since its newest frame without light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    /// No light yet.
    #[default]
    Dark,
    /// Light, and no red transition yet. `red` says whether the pixel has
    /// shown a saturated red.
    Before { red: bool },
    /// The last red transition went this way. `countered` says whether the
    /// share has moved back from its extreme since.
    After {
        direction: Direction,
        countered: bool,
    },
}

/// Where one pixel stands between the peaks and valleys of its red share,
/// the `R / (R + G + B)` of WCAG's working definition of a red flash. A red
/// transition runs from one turning point of the share to the next, however
/// many frames that takes and whichever components change. See
/// `docs/adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ShareExtrema {
    /// At a transition, the turning point it is measured from. After the
    /// share has moved back from `extreme`, the state farthest back since:
    /// the lowest share since a peak, the highest since a valley. Before
    /// the first transition, the state with the lowest share.
    turning: [u16; 3],
    /// The state with the highest share since a rise began, or the lowest
    /// since a fall began. Before the first transition, the saturated red
    /// with the highest share, once the pixel has shown one.
    extreme: [u16; 3],
    /// The last frame that showed `turning`. While the pixel holds a
    /// colour, this and `extreme_frame` wait for its next change.
    origin_frame: FrameNumber,
    /// The last frame that showed `extreme`.
    extreme_frame: FrameNumber,
    /// The newest break in the sequence of transitions: a frame without
    /// light, which has no red share, or the origin of a transition that
    /// follows a reversal that was not one.
    pub(crate) continuous_from: FrameNumber,
    phase: Phase,
}

impl Excursion for ShareExtrema {
    fn origin_frame(&self) -> FrameNumber {
        self.origin_frame
    }

    fn continuous_from(&self) -> FrameNumber {
        self.continuous_from
    }
}

/// How the red shares of two states with light compare, on the light of
/// [`Photometer::share_light`]. `r / (r + o)` against `r' / (r' + o')` is
/// `r * o'` against `r' * o`, where `o` is the green and blue light
/// together: the two sides differ by `r * s' - r' * s` with the sums `s`
/// and `s'` of the three components, which are above zero for any light,
/// also where a component of BT.709 light is below zero. A component stays
/// below 2^49, so a product stays below 2^100.
fn compare_shares(
    [red, green, blue]: [i64; 3],
    [other_red, other_green, other_blue]: [i64; 3],
) -> Ordering {
    let product = |one: i64, other: i64| i128::from(one) * i128::from(other);
    product(red, other_green + other_blue).cmp(&product(other_red, green + blue))
}

/// The photometer and the red test that a reading of the red share goes by.
#[derive(Clone, Copy)]
pub(crate) struct RedShares<'a> {
    pub(crate) photometer: &'a Photometer,
    pub(crate) test: RedTest,
}

/// One sample of a pixel that differs from the frame before.
#[derive(Clone, Copy)]
struct Sample<'a> {
    before: [u16; 3],
    now: [u16; 3],
    now_red: bool,
    number: FrameNumber,
    photometer: &'a Photometer,
    /// The red test `now_red` and the red shares go by.
    test: RedTest,
    distance: ChromaticityDistance,
}

impl Sample<'_> {
    /// The light the red share of `state` is taken from.
    fn light(&self, state: [u16; 3]) -> [i64; 3] {
        self.photometer.share_light(self.test, state)
    }

    /// Whether the sample is more than the chromaticity distance from
    /// `state`, which has light as the sample does.
    fn is_far_from(&self, state: [u16; 3]) -> bool {
        let photometer = self.photometer;
        self.distance.separates(
            photometer.chromaticity(state),
            photometer.chromaticity(self.now),
        )
    }
}

impl ShareExtrema {
    /// A `Dark` state carrying a prior darkness break at `continuous_from`.
    pub(crate) fn with_continuous_from(continuous_from: FrameNumber) -> Self {
        Self {
            continuous_from,
            ..Self::default()
        }
    }

    /// Exact post-coupling state after a universally-coupled `(t1, t2)` transition pair
    /// (`s == 1 -> s == 0` for `Falling`, or `s == 0 -> s == 1` for `Rising`).
    pub(crate) fn after_coupled(
        direction: Direction,
        turning: [u16; 3],
        origin_frame: FrameNumber,
        extreme: [u16; 3],
        extreme_frame: FrameNumber,
        continuous_from: FrameNumber,
    ) -> Self {
        Self {
            turning,
            extreme,
            origin_frame,
            extreme_frame,
            continuous_from,
            phase: Phase::After {
                direction,
                countered: false,
            },
        }
    }

    /// Advances this exact `ShareExtrema` state by one changed 8-bit `RedTest::Own` pixel sample.
    #[cfg(test)]
    #[inline]
    pub(crate) fn advance_own8(
        &mut self,
        before: [u8; 3],
        now: [u8; 3],
        now_red: bool,
        number: FrameNumber,
        photometer: &Photometer,
        distance: ChromaticityDistance,
    ) -> Option<Direction> {
        let sample = Sample {
            before: before.map(u16::from),
            now: now.map(u16::from),
            now_red,
            number,
            photometer,
            test: RedTest::Own,
            distance,
        };
        self.advance(&sample)
    }

    /// Advances this exact `ShareExtrema` state by one changed 8-bit `RedTest::Own` pixel sample,
    /// accelerating chromaticity checks via [`is_far_pair_8`] and `cache` (100% bit-exact with
    /// [`Self::advance`]).
    #[inline]
    #[expect(
        clippy::too_many_arguments,
        clippy::cast_possible_truncation,
        reason = "hot cached 8-bit RedTest::Own ShareExtrema step for Level-1.5"
    )]
    pub(crate) fn advance_own8_cached(
        &mut self,
        before: [u8; 3],
        now: [u8; 3],
        now_red: bool,
        number: FrameNumber,
        photometer: &Photometer,
        table: &[u32; 256],
        distance: ChromaticityDistance,
        cache: &mut BeyondCache,
    ) -> Option<Direction> {
        let sample = Sample {
            before: before.map(u16::from),
            now: now.map(u16::from),
            now_red,
            number,
            photometer,
            test: RedTest::Own,
            distance,
        };
        self.advance_with_far(&sample, |state| {
            is_far_pair_8(
                photometer,
                table,
                distance,
                [state[0] as u8, state[1] as u8, state[2] as u8],
                now,
                cache,
            )
        })
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "shared ShareExtrema transition core parameterized by chromaticity predicate"
    )]
    fn advance_with_far(
        &mut self,
        sample: &Sample<'_>,
        mut is_far: impl FnMut([u16; 3]) -> bool,
    ) -> Option<Direction> {
        let Sample {
            before,
            now,
            now_red,
            number,
            ..
        } = *sample;
        let is_own_grey = sample.test == RedTest::Own && now[0] == now[1] && now[1] == now[2];
        if is_own_grey {
            let light = sample.photometer.table()[usize::from(now[0])];
            if light == 0 {
                *self = Self {
                    continuous_from: number,
                    ..Self::default()
                };
                return None;
            }
            if let Phase::Before { red: false } = self.phase
                && self.turning[0] == self.turning[1]
                && self.turning[1] == self.turning[2]
            {
                if before == self.extreme {
                    self.extreme_frame = number - 1;
                }
                self.turning = now;
                self.origin_frame = number;
                return None;
            }
        }
        let seen = sample.light(now);
        if seen == [0; 3] {
            *self = Self {
                continuous_from: number,
                ..Self::default()
            };
            return None;
        }
        match self.phase {
            Phase::Dark => {
                let shown = sample.light(before);
                if shown == [0; 3] {
                    self.start(now, number, now_red);
                    return None;
                }
                let red = is_saturated_red(shown);
                self.start(before, number - 1, red);
                self.first_transition_with_far(sample, seen, red, &mut is_far)
            }
            Phase::Before { red } => {
                if before == self.turning {
                    self.origin_frame = number - 1;
                }
                if before == self.extreme {
                    self.extreme_frame = number - 1;
                }
                self.first_transition_with_far(sample, seen, red, &mut is_far)
            }
            Phase::After {
                direction,
                countered,
            } => {
                if before == self.extreme {
                    self.extreme_frame = number - 1;
                }
                if countered && before == self.turning {
                    self.origin_frame = number - 1;
                }
                self.next_transition_with_far(sample, seen, direction, countered, &mut is_far)
            }
        }
    }

    /// Takes a sample and gives the transition it completes.
    #[expect(
        clippy::inline_always,
        reason = "with two widths of code values the loop over the pixels calls this from two \
                  places and no longer inlines it; with `ChannelLeg::advance` that cost 1% more \
                  instructions on red frames of 10-bit video"
    )]
    #[inline(always)]
    fn advance(&mut self, sample: &Sample<'_>) -> Option<Direction> {
        self.advance_with_far(sample, |state| sample.is_far_from(state))
    }

    /// The first colour with light is the lowest and the highest share so
    /// far.
    fn start(&mut self, first: [u16; 3], frame: FrameNumber, red: bool) {
        self.turning = first;
        self.extreme = first;
        self.origin_frame = frame;
        self.extreme_frame = frame;
        self.phase = Phase::Before { red };
    }

    /// Before the first transition a rise is measured from the lowest share
    /// so far and a fall from the saturated red with the highest. A pixel
    /// that has shown no red needs no highest share, because its first red
    /// has it.
    fn first_transition_with_far(
        &mut self,
        sample: &Sample<'_>,
        seen: [i64; 3],
        red_shown: bool,
        is_far: &mut impl FnMut([u16; 3]) -> bool,
    ) -> Option<Direction> {
        let Sample {
            now,
            now_red,
            number,
            ..
        } = *sample;
        let lowest = sample.light(self.turning);
        if now_red {
            if !is_saturated_red(lowest) && is_far(self.turning) {
                // The lowest share so far stays the turning point.
                self.extreme = now;
                self.extreme_frame = number;
                return Some(self.enter(Direction::Rising));
            }
            if !red_shown || compare_shares(seen, sample.light(self.extreme)) != Ordering::Less {
                self.extreme = now;
                self.extreme_frame = number;
                self.phase = Phase::Before { red: true };
            }
        } else if red_shown && is_far(self.extreme) {
            self.turn(now, number);
            return Some(self.enter(Direction::Falling));
        }
        if compare_shares(seen, lowest) != Ordering::Greater {
            self.turning = now;
            self.origin_frame = number;
        }
        None
    }

    fn next_transition_with_far(
        &mut self,
        sample: &Sample<'_>,
        seen: [i64; 3],
        direction: Direction,
        countered: bool,
        is_far: &mut impl FnMut([u16; 3]) -> bool,
    ) -> Option<Direction> {
        let Sample {
            now,
            now_red,
            number,
            ..
        } = *sample;
        let (back, entered, reversed) = match direction {
            Direction::Rising => (Ordering::Less, now_red, Direction::Falling),
            Direction::Falling => (Ordering::Greater, !now_red, Direction::Rising),
        };
        if compare_shares(seen, sample.light(self.extreme)) != back {
            self.extreme = now;
            self.extreme_frame = number;
            self.enter(direction);
            return None;
        }
        if !entered && is_far(self.extreme) {
            self.turn(now, number);
            return Some(self.enter(reversed));
        }
        if countered {
            let farthest_back = sample.light(self.turning);
            if entered && is_saturated_red(farthest_back) != now_red && is_far(self.turning) {
                self.continuous_from = self.origin_frame;
                self.extreme = now;
                self.extreme_frame = number;
                return Some(self.enter(direction));
            }
            if compare_shares(seen, farthest_back) == back.reverse() {
                return None;
            }
        }
        self.turning = now;
        self.origin_frame = number;
        self.phase = Phase::After {
            direction,
            countered: true,
        };
        None
    }

    /// The extreme becomes the turning point, and `now` the first sample
    /// of the change away from it.
    fn turn(&mut self, now: [u16; 3], number: FrameNumber) {
        self.turning = self.extreme;
        self.origin_frame = self.extreme_frame;
        self.extreme = now;
        self.extreme_frame = number;
    }

    /// Starts the stretch after a transition in `direction`, or after a new
    /// extreme, in which the share has not moved back yet.
    fn enter(&mut self, direction: Direction) -> Direction {
        self.phase = Phase::After {
            direction,
            countered: false,
        };
        direction
    }
}

const PHASE_DARK: u8 = 0;
const PHASE_BEFORE_NOT_RED: u8 = 1;
const PHASE_BEFORE_ZERO_RED: u8 = 2;
const PHASE_BEFORE_RED: u8 = 3;
const PHASE_AFTER_RISING: u8 = 4;
const PHASE_AFTER_RISING_COUNTERED: u8 = 5;
const PHASE_AFTER_FALLING: u8 = 6;
const PHASE_AFTER_FALLING_COUNTERED: u8 = 7;
const PHASE_BASE_MASK: u8 = 0x07;
const PHASE_FOLDED_FALL_BIT: u8 = 0x08;
const PHASE_VALUE_MASK: u8 = 0x0F;
/// Bit 4 of `HotShare8.phase`: only set on `PHASE_BEFORE_RED` or
/// `PHASE_AFTER_RISING_COUNTERED` when `hot.turning` is proven never to emit a
/// rising transition against any saturated red (either `turning` itself is
/// saturated red, or BT.709 3-halfspace proves it within `1/5` of every red).
const PHASE_TURNING_SAFE_RED_BIT: u8 = 0x10;

/// Hot 4-byte per-pixel state for 8-bit own-primaries red-share tracking:
/// `[turning_r, turning_g, turning_b, phase]`. Halves DRAM streaming traffic
/// (8.3 MB at 1080p vs 16.6 MB) because `origin_frame` is only touched when
/// `turning` changes or matches `shown`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HotShare8 {
    turning: [u8; 3],
    phase: u8,
}

/// Cold 12-byte per-pixel state touched only on dark, saturated-red, or post-transition pixels.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ColdShare8 {
    extreme: [u8; 3],
    _pad: u8,
    extreme_frame: FrameNumber,
    pub(crate) continuous_from: FrameNumber,
}

const _: () = assert!(size_of::<HotShare8>() == 4);
const _: () = assert!(size_of::<ColdShare8>() == 12);

impl ShareExtrema {
    fn from_8(hot: HotShare8, origin_frame: FrameNumber, cold: ColdShare8) -> Self {
        let phase = match hot.phase & PHASE_BASE_MASK {
            PHASE_DARK => Phase::Dark,
            PHASE_BEFORE_NOT_RED | PHASE_BEFORE_ZERO_RED => Phase::Before { red: false },
            PHASE_BEFORE_RED => Phase::Before { red: true },
            PHASE_AFTER_RISING => Phase::After {
                direction: Direction::Rising,
                countered: false,
            },
            PHASE_AFTER_RISING_COUNTERED => Phase::After {
                direction: Direction::Rising,
                countered: true,
            },
            PHASE_AFTER_FALLING => Phase::After {
                direction: Direction::Falling,
                countered: false,
            },
            _ => Phase::After {
                direction: Direction::Falling,
                countered: true,
            },
        };
        Self {
            turning: hot.turning.map(u16::from),
            extreme: cold.extreme.map(u16::from),
            origin_frame,
            extreme_frame: cold.extreme_frame,
            continuous_from: cold.continuous_from,
            phase,
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "8-bit video code values are in 0..=255"
    )]
    fn to_8(self, table: &[u32; 256]) -> (HotShare8, FrameNumber, ColdShare8) {
        let turning = self.turning.map(|c| c as u8);
        let phase = match self.phase {
            Phase::Dark => PHASE_DARK,
            Phase::Before { red: false } => {
                if table[usize::from(turning[0])] == 0 {
                    PHASE_BEFORE_ZERO_RED
                } else {
                    PHASE_BEFORE_NOT_RED
                }
            }
            Phase::Before { red: true } => {
                let tr = u64::from(table[usize::from(turning[0])]);
                let to = u64::from(table[usize::from(turning[1])])
                    + u64::from(table[usize::from(turning[2])]);
                if tr > 0 && tr >= (to << 2) {
                    PHASE_BEFORE_RED | PHASE_TURNING_SAFE_RED_BIT
                } else {
                    PHASE_BEFORE_RED
                }
            }
            Phase::After {
                direction: Direction::Rising,
                countered: false,
            } => PHASE_AFTER_RISING,
            Phase::After {
                direction: Direction::Rising,
                countered: true,
            } => PHASE_AFTER_RISING_COUNTERED,
            Phase::After {
                direction: Direction::Falling,
                countered: false,
            } => PHASE_AFTER_FALLING,
            Phase::After {
                direction: Direction::Falling,
                countered: true,
            } => PHASE_AFTER_FALLING_COUNTERED,
        };
        (
            HotShare8 { turning, phase },
            self.origin_frame,
            ColdShare8 {
                extreme: self.extreme.map(|c| c as u8),
                _pad: 0,
                extreme_frame: self.extreme_frame,
                continuous_from: self.continuous_from,
            },
        )
    }
}

const SHARE_RATIO_SCALE: u64 = 4_096;
const SHARE_EXTREME_UV_BIT: u16 = 0x4000;
/// Uninitialized `block_max_ratio` sentinel (unreachable by `encode_min_ratio`, since `uq <= 30`
/// caps valid packed UV values at `0x7FEF`).
pub(crate) const SHARE_BMR_UNINIT: u16 = 0x7FFD;
/// Dedicated `PHASE_DARK` sentinel excluded from `block_max_ratio` (tracked in `block_dark_mask`)
/// so dark pixels never poison lit pixels in the same 64-pixel block.
const SHARE_DARK: u16 = 0x7FFE;
const SHARE_RATIO_SENTINEL: u16 = 0x7FFF;
const SHARE_WAS_TURNING_BIT: u16 = 0x8000;

/// 128-entry reciprocal upper-bound table (`ceil(2^20 / (128 + k))`) for division-free
/// conservative ratio encoding (`q >= ceil(4096 * s_r / s_o)`).
#[expect(
    clippy::cast_possible_truncation,
    reason = "k < 128 and ceil(2^20 / (128 + k)) <= 8192 fit in u32 and u16"
)]
const RECIP_HI: [u16; 128] = {
    let mut t = [0_u16; 128];
    let mut k = 0_usize;
    while k < 128 {
        let d = 128 + k as u32;
        t[k] = ((1_u32 << 20).div_ceil(d)) as u16;
        k += 1;
    }
    t
};

#[cold]
#[inline(never)]
fn ratio_upper_bound_4096_cold(s_r: u64, s_o: u64) -> u64 {
    (s_r * SHARE_RATIO_SCALE).div_ceil(s_o)
}

/// Division-free upper bound `q_upper >= ceil(4096 * s_r / s_o)`, or `SHARE_RATIO_SENTINEL`
/// when `s_o == 0` or `q_upper >= SHARE_EXTREME_UV_BIT`. Exact `2048` on exact grey `[c, c, c]`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::cast_possible_truncation,
    reason = "division-free conservative upper bound using 256-byte RECIP_HI L1 LUT"
)]
fn ratio_upper_bound_4096(s_r: u64, s_o: u64) -> u16 {
    if s_o == 0 {
        return SHARE_RATIO_SENTINEL;
    }
    let q = if let Ok(so32) = u32::try_from(s_o) {
        let lz = so32.leading_zeros();
        let idx = (((so32 << lz) >> 24) as usize) - 128;
        ((s_r * u64::from(RECIP_HI[idx])) >> (32 - lz)) + 1
    } else {
        ratio_upper_bound_4096_cold(s_r, s_o)
    };
    if q < u64::from(SHARE_EXTREME_UV_BIT) {
        q as u16
    } else {
        SHARE_RATIO_SENTINEL
    }
}

/// Fast 32-bit BT.709 CIE 1976 `(4X, 9Y, X+15Y+3Z)` reduction for SDR (`table[255] < 2^24`).
/// Preserves full linear precision on dark pixels (`< 2^19`, ~8 cd/m²) with max per-point
/// `(u', v')` error `<= 0.00043` across the entire 8-bit gamut.
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::many_single_char_names,
    reason = "compact 32-bit BT.709 uvd reduction for both dark and bright SDR pixels"
)]
fn bt709_uvd32(table: &[u32; 256], [r, g, b]: [u8; 3]) -> [u32; 3] {
    let mut rl = table[usize::from(r)];
    let mut gl = table[usize::from(g)];
    let mut bl = table[usize::from(b)];
    let mx = rl | gl | bl;
    if mx == 0 {
        return [0, 0, 0];
    }
    if mx >= (1_u32 << 19) {
        rl >>= 5;
        gl >>= 5;
        bl >>= 5;
    }
    let u = 422 * rl + 366 * gl + 185 * bl;
    let v = 490 * rl + 1648 * gl + 166 * bl;
    let d = 937 * rl + 2929 * gl + 1053 * bl;
    let sh = 17_u32.saturating_sub(d.leading_zeros());
    [u >> sh, v >> sh, d >> sh]
}

/// Reduces an 8-bit colour's exact chromaticity `(4X, 9Y, X+15Y+3Z)` to 15-bit precision
/// directly from the 1 KiB linear light table and 72-byte `uvd` matrix (L1-resident).
#[inline]
#[expect(
    clippy::many_single_char_names,
    reason = "r, g, b, u, v, d chromaticity coordinates"
)]
fn reduce_chroma8(table: &[u32; 256], uvd: &[[u64; 3]; 3], [r, g, b]: [u8; 3]) -> [u64; 3] {
    let rl = u64::from(table[usize::from(r)]);
    let gl = u64::from(table[usize::from(g)]);
    let bl = u64::from(table[usize::from(b)]);
    let u = uvd[0][0] * rl + uvd[0][1] * gl + uvd[0][2] * bl;
    let v = uvd[1][0] * rl + uvd[1][1] * gl + uvd[1][2] * bl;
    let d = uvd[2][0] * rl + uvd[2][1] * gl + uvd[2][2] * bl;
    let shift = 50_u32.saturating_sub(d.leading_zeros());
    [u >> shift, v >> shift, d >> shift]
}

/// Pure-integer proof that `seen` lies strictly within chromaticity distance `1/5` of the
/// quantized saturated red extreme stored in `packed_uv` (`(q5:5, uq:5, vq:4)` with `tag = 1`).
///
/// The 5+4-bit `1/128` cell center has max Euclidean error `sqrt(2)/256 = 0.005524`, and
/// `reduce_chroma8` has max error `sqrt(2)/16384 = 0.000086`, total `<= 0.005611`.
/// Comparing squared distance against `(198/1024)^2 = 0.193359^2` leaves a `> 0.0010`
/// safety margin below `1/5 = 0.20`.
#[inline]
fn within_fifth_of_quantized_uv([us, vs, ds]: [u64; 3], packed_uv: u16) -> bool {
    let uq = u64::from((packed_uv >> 4) & 0x1F);
    let vq = u64::from(packed_uv & 0x0F);
    let u_mid = 260 + 8 * uq;
    let v_mid = 444 + 8 * vq;
    let du = (us << 10).abs_diff(u_mid * ds);
    let dv = (vs << 10).abs_diff(v_mid * ds);
    let lim = 198 * ds;
    du * du + dv * dv < lim * lim
}

/// Conservative two-sided quantized-UV check: `Some(true)` guarantees `< 1/5` (`lim_lo = 198`),
/// `Some(false)` guarantees `> 1/5` (`lim_hi = 211`, when `ds > 0`), `None` needs exact check.
#[inline]
fn classify_fifth_of_quantized_uv([us, vs, ds]: [u64; 3], packed_uv: u16) -> Option<bool> {
    if ds == 0 {
        return None;
    }
    let uq = u64::from((packed_uv >> 4) & 0x1F);
    let vq = u64::from(packed_uv & 0x0F);
    let u_mid = 260 + 8 * uq;
    let v_mid = 444 + 8 * vq;
    let du = (us << 10).abs_diff(u_mid * ds);
    let dv = (vs << 10).abs_diff(v_mid * ds);
    let dist2 = du * du + dv * dv;
    let lim_lo = 198 * ds;
    if dist2 < lim_lo * lim_lo {
        Some(true)
    } else {
        let lim_hi = 211 * ds;
        if dist2 >= lim_hi * lim_hi {
            Some(false)
        } else {
            None
        }
    }
}

#[inline]
fn bt709_fifth_fast_pair_with(
    [u1, v1, d1]: [u32; 3],
    table: &[u32; 256],
    p2: [u8; 3],
) -> Option<(bool, bool)> {
    let [u2, v2, d2] = bt709_uvd32(table, p2);
    if d1 == 0 || d2 == 0 {
        return Some((d1 != d2, true));
    }
    let du = u64::from((u1 * d2).abs_diff(u2 * d1));
    let dv = u64::from((v1 * d2).abs_diff(v2 * d1));
    let dist2 = du * du + dv * dv;
    let dd = u64::from(d1) * u64::from(d2);
    let lo = (dd * 200) >> 10;
    if dist2 < lo * lo {
        return Some((false, false));
    }
    let hi = ((dd * 210) >> 10) + 1;
    if dist2 >= hi * hi {
        return Some((true, false));
    }
    None
}

/// Fast 32-bit BT.709 CIE 1976 `(u', v')` 1/5 distance check returning `Some((separated, against_black))`
/// when outside the narrow ambiguity margin, or `None` to fall back to 64-bit / exact math.
#[inline]
fn bt709_fifth_fast_pair(table: &[u32; 256], p1: [u8; 3], p2: [u8; 3]) -> Option<(bool, bool)> {
    bt709_fifth_fast_pair_with(bt709_uvd32(table, p1), table, p2)
}

/// Non-linear 32-entry upper-bound thresholds (scaled by 64) for post-red `q5` turning-ratio
/// pruning: `1/32` resolution across `[0.0, 0.75]` (`q5 = 1..=24`, covering grey `32/64 = 0.5`)
/// plus coarse steps up to `4.0` (`q5 = 25..=30`); `q5 = 31` disables pruning (stored as `0`
/// so branchless `u32` multiply cannot overflow when `q5 == 31`).
const Q5_THRESH: [u16; 32] = [
    0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 42, 44, 46, 48,
    64, 80, 96, 128, 192, 256, 0,
];

#[cold]
#[inline(never)]
fn encode_q5_div_cold(tr: u64, to: u64) -> u64 {
    (tr << 6).div_ceil(to)
}

/// Computes the 5-bit non-linear upper-bound index `q5` into [`Q5_THRESH`] for a non-red RGB
/// sample (`31` when denominator is zero or ratio > `4.0`).
#[inline]
fn encode_q5_rgb(rgb: [u8; 3], table: &[u32; 256]) -> u16 {
    let tr = u64::from(table[usize::from(rgb[0])]);
    if tr == 0 {
        return 0;
    }
    let to = u64::from(table[usize::from(rgb[1])]) + u64::from(table[usize::from(rgb[2])]);
    if to == 0 {
        return 31;
    }
    let c64 = if let Ok(to32) = u32::try_from(to) {
        let lz = to32.leading_zeros();
        let idx = (((to32 << lz) >> 24) as usize) - 128;
        ((tr * u64::from(RECIP_HI[idx])) >> (38 - lz)) + 1
    } else {
        encode_q5_div_cold(tr, to)
    };
    if c64 <= 48 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "c64.div_ceil(2) <= 24 fits u16"
        )]
        {
            c64.div_ceil(2) as u16
        }
    } else if c64 <= 64 {
        25
    } else if c64 <= 80 {
        26
    } else if c64 <= 96 {
        27
    } else if c64 <= 128 {
        28
    } else if c64 <= 192 {
        29
    } else if c64 <= 256 {
        30
    } else {
        31
    }
}

/// Computes the 5-bit non-linear upper-bound index `q5` into [`Q5_THRESH`] for post-red
/// inline turning-ratio pruning (`31` when `PHASE_AFTER_RISING` or ratio > `4.0`).
#[inline]
fn encode_q5(h: HotShare8, table: &[u32; 256]) -> u16 {
    if (h.phase & PHASE_VALUE_MASK) == PHASE_AFTER_RISING {
        return 31;
    }
    encode_q5_rgb(h.turning, table)
}

/// Division-free BT.709 quantized extreme UV encoder using [`bt709_uvd32`] and [`RECIP_HI`]
/// with 1 exact compare-and-adjust (zero hardware `div` instructions), preventing `0x7FFF`
/// `block_max_ratio` poisoning on all non-clamped BT.709 saturated reds.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::similar_names,
    reason = "u128 and v128 are range-checked to fit 5-bit and 4-bit fields"
)]
fn encode_extreme_uv_bt709_fast(extreme: [u8; 3], table: &[u32; 256]) -> u16 {
    let [u, v, d] = bt709_uvd32(table, extreme);
    if d < 128 {
        return u16::MAX;
    }
    let shift = 24 - d.leading_zeros();
    let idx = ((d >> shift) as usize) - 128;
    let recip = u64::from(RECIP_HI[idx]);
    let mut u128 = ((u64::from(u) * recip) >> (shift + 13)) as u32;
    let u_num = u << 7;
    if u128 * d > u_num {
        u128 -= 1;
    }
    let mut v128 = ((u64::from(v) * recip) >> (shift + 13)) as u32;
    let v_num = v << 7;
    if v128 * d > v_num {
        v128 -= 1;
    }
    if (32..63).contains(&u128) && (55..=70).contains(&v128) {
        return (((u128 - 32) as u16) << 4) | ((v128 - 55) as u16);
    }
    u16::MAX
}

/// Computes the packed 9-bit `(uq:5, vq:4)` quantized chromaticity bucket for `extreme`,
/// or `u16::MAX` when dark or outside the saturated-red bucket range.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::similar_names,
    reason = "u128 and v128 are range-checked to fit 5-bit and 4-bit fields"
)]
fn encode_extreme_uv_bits(extreme: [u8; 3], table: &[u32; 256], uvd: &[[u64; 3]; 3]) -> u16 {
    let [us, vs, ds] = reduce_chroma8(table, uvd, extreme);
    if ds > 0 {
        let d32 = ds as u32;
        let u128 = ((us as u32) << 7) / d32;
        let v128 = ((vs as u32) << 7) / d32;
        if (32..63).contains(&u128) && (55..=70).contains(&v128) {
            let uq = (u128 - 32) as u16;
            let vq = (v128 - 55) as u16;
            return (uq << 4) | vq;
        }
    }
    u16::MAX
}

/// First 8-bit code value `c` from which `table[k] > table[k - 1]` holds for all `k >= c`.
fn strict_increasing_from_8(table: &[u32; 256]) -> u8 {
    let mut s = 255_usize;
    while s > 0 && table[s] > table[s - 1] {
        s -= 1;
    }
    u8::try_from((s + 1).min(255)).unwrap_or(255)
}

/// Encodes per-pixel fast-path state into `u16`:
/// - `0x0000..0x4000` (with bit 15 = `seen == h.turning`): upper bound `ceil(R * 4096 / (G + B))`
///   for idle non-red phases (`PHASE_BEFORE_ZERO_RED`, `PHASE_BEFORE_NOT_RED`, folded `PHASE_AFTER_FALLING`).
/// - `0x4000..0x7FFF` (with bit 15 = `q5 < 31 && seen == h.turning`): packed `(q5:5, uq:5, vq:4)`
///   combining turning-ratio bound `q5` and quantized `(u'_e, v'_e)` of `cold.extreme` for
///   `PHASE_BEFORE_RED`, `PHASE_AFTER_RISING`, and `PHASE_AFTER_RISING_COUNTERED` when `distance == 1/5`.
/// - `0x7FFF`: sentinel forcing the exact `ShareBand::advance` path.
#[inline]
fn encode_min_ratio(
    h: HotShare8,
    extreme: [u8; 3],
    seen: [u8; 3],
    table: &[u32; 256],
    uvd: &[[u64; 3]; 3],
    is_fifth: bool,
) -> u16 {
    let base_phase = h.phase & 7;
    if base_phase == PHASE_DARK {
        return SHARE_DARK;
    }
    if base_phase == PHASE_BEFORE_ZERO_RED {
        return if seen == h.turning {
            SHARE_WAS_TURNING_BIT
        } else {
            0
        };
    }
    if base_phase == PHASE_BEFORE_NOT_RED {
        let q = if h.turning[0] == h.turning[1] && h.turning[1] == h.turning[2] {
            2048
        } else {
            let tr = u64::from(table[usize::from(h.turning[0])]);
            let to = u64::from(table[usize::from(h.turning[1])])
                + u64::from(table[usize::from(h.turning[2])]);
            ratio_upper_bound_4096(tr, to)
        };
        return if q < SHARE_EXTREME_UV_BIT && seen == h.turning {
            q | SHARE_WAS_TURNING_BIT
        } else {
            q
        };
    }
    if is_fifth
        && matches!(
            h.phase & PHASE_VALUE_MASK,
            PHASE_BEFORE_RED | PHASE_AFTER_RISING | PHASE_AFTER_RISING_COUNTERED
        )
    {
        let uv_bits = encode_extreme_uv_bits(extreme, table, uvd);
        if uv_bits != u16::MAX {
            let q5 = encode_q5(h, table);
            let mut packed = SHARE_EXTREME_UV_BIT | (q5 << 9) | uv_bits;
            if q5 < 31 && seen == h.turning {
                packed |= SHARE_WAS_TURNING_BIT;
            }
            return packed;
        }
    }
    if is_fifth && (h.phase & PHASE_VALUE_MASK) == PHASE_AFTER_FALLING_COUNTERED && seen != extreme
    {
        let [tr, tg, tb] = light_8(table, h.turning);
        if tr > 0 && tr >= ((tg + tb) << 2) {
            let uv_bits = encode_extreme_uv_bits(h.turning, table, uvd);
            if uv_bits != u16::MAX {
                let q5 = encode_q5_rgb(extreme, table);
                return SHARE_EXTREME_UV_BIT | (q5 << 9) | uv_bits;
            }
        }
    }
    SHARE_RATIO_SENTINEL
}

/// Storage for per-pixel red-share extrema: hot/warm/cold split for 8-bit own-primaries video,
/// full `ShareExtrema` otherwise.
#[derive(Debug, Default)]
pub(crate) enum ShareStates {
    #[default]
    Empty,
    EightOwn {
        hot: Vec<HotShare8>,
        origins: Vec<FrameNumber>,
        cold: Vec<ColdShare8>,
        min_ratio: Vec<u16>,
        block_max_ratio: Vec<u16>,
        block_dark_mask: Vec<u64>,
        block_uv_mask: Vec<u64>,
    },
    General(Vec<ShareExtrema>),
}

impl ShareStates {
    pub(crate) fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    pub(crate) fn origins_slice(&self) -> Option<&[FrameNumber]> {
        match self {
            Self::EightOwn { origins, .. } => Some(origins.as_slice()),
            Self::Empty | Self::General(_) => None,
        }
    }

    pub(crate) fn init_eight_own(&mut self, pixels: usize, last_dark: &[FrameNumber]) {
        let hot = vec![HotShare8::default(); pixels];
        let origins = vec![0_u32; pixels];
        let mut cold = vec![ColdShare8::default(); pixels];
        let min_ratio = vec![SHARE_DARK; pixels];
        let blocks = pixels.div_ceil(64);
        let block_max_ratio = vec![SHARE_BMR_UNINIT; blocks];
        let block_dark_mask = vec![0_u64; blocks];
        let block_uv_mask = vec![0_u64; blocks];
        if !last_dark.is_empty() {
            for (slot, &dark_at) in cold.iter_mut().zip(last_dark) {
                slot.continuous_from = dark_at;
            }
        }
        *self = Self::EightOwn {
            hot,
            origins,
            cold,
            min_ratio,
            block_max_ratio,
            block_dark_mask,
            block_uv_mask,
        };
    }

    pub(crate) fn init_general(&mut self, pixels: usize, last_dark: &[FrameNumber]) {
        let mut states = vec![ShareExtrema::default(); pixels];
        if !last_dark.is_empty() {
            for (state, &dark_at) in states.iter_mut().zip(last_dark) {
                *state = ShareExtrema::with_continuous_from(dark_at);
            }
        }
        *self = Self::General(states);
    }
}

impl ExcursionSource for ShareStates {
    fn len(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::EightOwn { hot, .. } => hot.len(),
            Self::General(states) => states.len(),
        }
    }

    fn origin_frame(&self, index: usize) -> FrameNumber {
        match self {
            Self::Empty => 0,
            Self::EightOwn { origins, .. } => origins[index],
            Self::General(states) => states[index].origin_frame(),
        }
    }

    fn continuous_from(&self, index: usize) -> FrameNumber {
        match self {
            Self::Empty => 0,
            Self::EightOwn { cold, .. } => cold[index].continuous_from,
            Self::General(states) => states[index].continuous_from(),
        }
    }
}

/// The light of 8-bit code values in the content's own primaries.
#[inline]
fn light_8(table: &[u32; 256], code: [u8; 3]) -> [u64; 3] {
    code.map(|c| u64::from(table[usize::from(c)]))
}

/// [`compare_shares`] on own-primaries light from a 256-entry table: entries are at most
/// 2^30, so each product stays below 2^61.
#[inline]
fn compare_shares_8(
    [red, green, blue]: [u64; 3],
    [other_red, other_green, other_blue]: [u64; 3],
) -> Ordering {
    (red * (other_green + other_blue)).cmp(&(other_red * (green + blue)))
}

/// [`ShareExtrema::advance`] for a pixel after a falling red transition and a sample with
/// light that is no saturated red, where no chromaticity decides. Returns `false`, with the
/// state untouched, when the turning point is a saturated red, whose distance decides.
#[inline]
fn after_falling_not_red_8(
    hot: &mut HotShare8,
    origin_frame: &mut FrameNumber,
    cold: &mut ColdShare8,
    shown: [u8; 3],
    seen: [u8; 3],
    table: &[u32; 256],
    number: FrameNumber,
) -> bool {
    let countered = (hot.phase & PHASE_VALUE_MASK) == PHASE_AFTER_FALLING_COUNTERED;
    let seen_light = light_8(table, seen);
    if compare_shares_8(seen_light, light_8(table, cold.extreme)) != Ordering::Greater {
        if countered && shown == hot.turning {
            *origin_frame = number - 1;
        }
        cold.extreme = seen;
        cold.extreme_frame = number;
        hot.phase = PHASE_AFTER_FALLING;
        return true;
    }
    if countered {
        let turning_light = light_8(table, hot.turning);
        let [red, green, blue] = turning_light;
        if red > 0 && red >= 4 * (green + blue) {
            return false;
        }
        if shown == cold.extreme {
            cold.extreme_frame = number - 1;
        }
        if compare_shares_8(seen_light, turning_light) == Ordering::Less {
            if shown == hot.turning {
                *origin_frame = number - 1;
            }
            return true;
        }
    } else if shown == cold.extreme {
        cold.extreme_frame = number - 1;
    }
    hot.turning = seen;
    *origin_frame = number;
    hot.phase = PHASE_AFTER_FALLING_COUNTERED;
    true
}

/// One independent 8-bit share detector on a band of the shared RGB input.
pub(crate) struct ShareBand<'a> {
    pub(crate) hot: &'a mut [HotShare8],
    pub(crate) origins: &'a mut [FrameNumber],
    pub(crate) cold: &'a mut [ColdShare8],
    pub(crate) min_ratio: &'a mut [u16],
    pub(crate) block_max_ratio: Option<&'a mut [u16]>,
    pub(crate) block_dark_mask: Option<&'a mut [u64]>,
    pub(crate) block_uv_mask: Option<&'a mut [u64]>,
    pub(crate) table: &'a [u32; 256],
    pub(crate) flags: &'a [bool],
    pub(crate) prev_flags: &'a [bool],
    pub(crate) flags_bits: Option<&'a [u64]>,
    pub(crate) prev_flags_bits: Option<&'a [u64]>,
    pub(crate) no_red_now: bool,
    pub(crate) no_red_prev: bool,
    pub(crate) photometer: &'a Photometer,
    pub(crate) distance: ChromaticityDistance,
    pub(crate) transitions: &'a mut [Option<Direction>],
    pub(crate) rise: Option<&'a mut [u64]>,
    pub(crate) fall: Option<&'a mut [u64]>,
}

/// Fast baseline-x86-64 density heuristic (no POPCNT): clears up to 4 bits in parallel from
/// the low and high 32-bit halves (`<= 8` bits total guarantees `false`, `>= 9` bits guarantees
/// `true`). Avoids both 12-op SWAR `count_ones()` and misclassifying grainy blocks as sparse.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "parallel half-clear density test replacing SWAR count_ones() on baseline x86-64"
)]
const fn is_dense_u64(m: u64) -> bool {
    #[expect(clippy::cast_possible_truncation, reason = "low 32 bits of mask")]
    let mut lo = m as u32;
    let mut hi = (m >> 32) as u32;
    lo &= lo.wrapping_sub(1);
    hi &= hi.wrapping_sub(1);
    lo &= lo.wrapping_sub(1);
    hi &= hi.wrapping_sub(1);
    lo &= lo.wrapping_sub(1);
    hi &= hi.wrapping_sub(1);
    lo &= lo.wrapping_sub(1);
    hi &= hi.wrapping_sub(1);
    (lo | hi) != 0
}

const BEYOND_TAG_VALID: u64 = 1 << 0;
const BEYOND_TAG_SEP_GT: u64 = 1 << 1;
const BEYOND_TAG_HAS_PAIR: u64 = 1 << 2;
const BEYOND_TAG_SEP_GE: u64 = 1 << 3;
const BEYOND_TAG_BLACK: u64 = 1 << 4;

/// 512-slot direct-mapped symmetric cache for `(point, seen)` chromaticity-distance checks
/// (4 KiB in L1D; packed canonical `(lo | hi<<24 | tag<<48)` `u64` entries, zero XOR collisions).
#[derive(Clone, Debug)]
pub(crate) struct BeyondCache {
    slots: [u64; 512],
}

impl Default for BeyondCache {
    fn default() -> Self {
        Self::new()
    }
}

impl BeyondCache {
    #[inline]
    pub(crate) fn new() -> Self {
        Self {
            slots: [0_u64; 512],
        }
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "canonical symmetric cache key + index"
    )]
    fn key_idx(a: [u8; 3], b: [u8; 3]) -> (u64, usize) {
        let pa = u32::from(a[0]) | (u32::from(a[1]) << 8) | (u32::from(a[2]) << 16);
        let pb = u32::from(b[0]) | (u32::from(b[1]) << 8) | (u32::from(b[2]) << 16);
        let (lo, hi) = if pa <= pb { (pa, pb) } else { (pb, pa) };
        let key = u64::from(lo) | (u64::from(hi) << 24);
        let idx = ((lo.wrapping_mul(0x9E37_79B1) ^ hi.wrapping_mul(0x85EB_CA6B)) >> 23) as usize;
        (key, idx)
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        clippy::similar_names,
        reason = "pack 5-bit result tag into bits 48..53"
    )]
    fn pack_pair_tag(sep_gt: bool, sep_ge: bool, blk: bool) -> u64 {
        (BEYOND_TAG_VALID
            | BEYOND_TAG_HAS_PAIR
            | (u64::from(sep_gt) << 1)
            | (u64::from(sep_ge) << 3)
            | (u64::from(blk) << 4))
            << 48
    }
}

/// Fast 8-bit integer proof that `code` lies strictly within `1/5` of every BT.709 saturated red.
#[inline]
pub(crate) fn within_fifth_of_saturated_red_8(
    photometer: &Photometer,
    table: &[u32; 256],
    distance: ChromaticityDistance,
    code: [u8; 3],
) -> bool {
    photometer.primaries() == Primaries::Bt709
        && distance.numerator == 1
        && distance.denominator == 5
        && bt709_within_fifth_of_saturated_red(code.map(u16::from), table)
}

/// Exact 8-bit chromaticity separation test between `a` and `b` using `BeyondCache` and fast
/// integer BT.709 / general 1/5 proofs before falling back to exact `chroma8_exact`.
#[inline]
pub(crate) fn is_far_pair_8(
    photometer: &Photometer,
    table: &[u32; 256],
    distance: ChromaticityDistance,
    a: [u8; 3],
    b: [u8; 3],
    cache: &mut BeyondCache,
) -> bool {
    let is_fifth = distance.numerator == 1 && distance.denominator == 5;
    if is_fifth {
        let strict = distance.comparison == crate::rule_set::Comparison::MoreThan;
        let (key, slot) = BeyondCache::key_idx(a, b);
        let entry = cache.slots[slot];
        if (entry & 0x0000_FFFF_FFFF_FFFF) == key && entry != 0 {
            let tag = entry >> 48;
            if (tag & BEYOND_TAG_HAS_PAIR) != 0 {
                return if strict {
                    (tag & BEYOND_TAG_SEP_GT) != 0
                } else {
                    (tag & BEYOND_TAG_SEP_GE) != 0
                };
            }
            if strict {
                return (tag & BEYOND_TAG_SEP_GT) != 0;
            }
        }
        if photometer.primaries() == Primaries::Bt709
            && table[255] < (1_u32 << 24)
            && let Some((sep, blk)) = bt709_fifth_fast_pair(table, a, b)
        {
            cache.slots[slot] = key | BeyondCache::pack_pair_tag(sep, sep, blk);
            return sep;
        }
        let uvd = photometer.uvd_matrix();
        if let Some((sep, blk)) = chroma8_fifth_fast(table, &uvd, a, b) {
            cache.slots[slot] = key | BeyondCache::pack_pair_tag(sep, sep, blk);
            return sep;
        }
        let ca = photometer.chroma8_exact(a);
        let cb = photometer.chroma8_exact(b);
        let strict_sep = ChromaticityDistance {
            comparison: crate::rule_set::Comparison::MoreThan,
            ..distance
        }
        .separates(ca, cb);
        let inclusive_sep = ChromaticityDistance {
            comparison: crate::rule_set::Comparison::OrMore,
            ..distance
        }
        .separates(ca, cb);
        let blk = ca.is_none() || cb.is_none();
        cache.slots[slot] = key | BeyondCache::pack_pair_tag(strict_sep, inclusive_sep, blk);
        return if strict { strict_sep } else { inclusive_sep };
    }
    distance.separates(photometer.chroma8_exact(a), photometer.chroma8_exact(b))
}

impl ShareBand<'_> {
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "hot transition write routed to bitmask or Option slice"
    )]
    fn emit_transition(&mut self, i: usize, dir: Direction) {
        if let (Some(rise), Some(fall)) = (self.rise.as_deref_mut(), self.fall.as_deref_mut()) {
            let blk = i >> 6;
            let bit = 1_u64 << (i & 63);
            match dir {
                Direction::Rising => rise[blk] |= bit,
                Direction::Falling => fall[blk] |= bit,
            }
        } else {
            self.transitions[i] = Some(dir);
        }
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "hot per-pixel red bit lookup")]
    fn is_red_now(&self, i: usize) -> bool {
        if self.no_red_now {
            false
        } else if let Some(bits) = self.flags_bits {
            ((bits[i >> 6] >> (i & 63)) & 1) != 0
        } else {
            self.flags[i]
        }
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "hot per-pixel prev red bit lookup")]
    fn is_red_prev(&self, i: usize) -> bool {
        if self.no_red_prev {
            false
        } else if let Some(bits) = self.prev_flags_bits {
            ((bits[i >> 6] >> (i & 63)) & 1) != 0
        } else {
            self.prev_flags[i]
        }
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "hot per-64-pixel red block mask")]
    fn red_block_now(&self, block: usize) -> u64 {
        if self.no_red_now {
            0
        } else if let Some(bits) = self.flags_bits {
            bits[block]
        } else {
            let base = block * 64;
            pack_bool_64(
                self.flags[base..base + 64]
                    .try_into()
                    .expect("64-pixel flags block"),
            )
        }
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "hot per-64-pixel prev red block mask")]
    fn red_block_prev(&self, block: usize) -> u64 {
        if self.no_red_prev {
            0
        } else if let Some(bits) = self.prev_flags_bits {
            bits[block]
        } else {
            let base = block * 64;
            pack_bool_64(
                self.prev_flags[base..base + 64]
                    .try_into()
                    .expect("64-pixel prev flags block"),
            )
        }
    }

    /// Before the first rise the endpoints bracket all seen shares.
    /// After a rise with a counter, only a new high can discard the low
    /// without checking its distance from the current red.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        clippy::too_many_arguments,
        reason = "both calls in the paired loop use halves of the same packed light values"
    )]
    fn red_range(
        &mut self,
        i: usize,
        number: FrameNumber,
        shown: [u8; 3],
        seen: [u8; 3],
        red: u64,
        other: u64,
        beyond_cache: &mut BeyondCache,
    ) -> bool {
        let hot = &mut self.hot[i];
        let cold = &mut self.cold[i];
        let raw_phase = hot.phase;
        let first = (raw_phase & PHASE_VALUE_MASK) == PHASE_BEFORE_RED;
        let turning_safe_red = raw_phase & PHASE_TURNING_SAFE_RED_BIT != 0;
        let [lr, lg, lb] = light_8(self.table, hot.turning);
        let [hr, hg, hb] = light_8(self.table, cold.extreme);
        let low = red * (lg + lb) <= lr * other;
        let high = red * (hg + hb) >= hr * other;
        if shown == hot.turning {
            self.origins[i] = number - 1;
        }
        let turning_is_red = lr > 0 && lr >= 4 * (lg + lb);
        if !turning_safe_red
            && (first || !high)
            && !turning_is_red
            && Self::beyond_cached(
                self.photometer,
                self.distance,
                self.table,
                hot.turning,
                seen,
                true,
                beyond_cache,
            )
        {
            if !first {
                cold.continuous_from = self.origins[i];
            }
            cold.extreme = seen;
            cold.extreme_frame = number;
            hot.phase = PHASE_AFTER_RISING;
            self.emit_transition(i, Direction::Rising);
            return true;
        }
        if high {
            cold.extreme = seen;
            cold.extreme_frame = number;
            if !first {
                hot.phase = PHASE_AFTER_RISING;
                return false;
            }
        } else if shown == cold.extreme {
            cold.extreme_frame = number - 1;
        }
        if low {
            hot.turning = seen;
            self.origins[i] = number;
            hot.phase |= PHASE_TURNING_SAFE_RED_BIT;
        } else if !turning_safe_red
            && (turning_is_red
                || (self.distance.numerator == 1
                    && self.distance.denominator == 5
                    && self.photometer.primaries() == Primaries::Bt709
                    && bt709_within_fifth_of_saturated_red(hot.turning.map(u16::from), self.table)))
        {
            hot.phase |= PHASE_TURNING_SAFE_RED_BIT;
        }
        false
    }

    #[inline]
    fn beyond_cached(
        photometer: &Photometer,
        distance: ChromaticityDistance,
        table: &[u32; 256],
        point: [u8; 3],
        seen: [u8; 3],
        seen_red: bool,
        cache: &mut BeyondCache,
    ) -> bool {
        let (key, idx) = BeyondCache::key_idx(point, seen);
        let entry = cache.slots[idx];
        if (entry & 0x0000_FFFF_FFFF_FFFF) == key && entry != 0 {
            return ((entry >> 48) & BEYOND_TAG_SEP_GT) != 0;
        }
        let res = Self::beyond(photometer, distance, table, point, seen, seen_red);
        cache.slots[idx] = key | ((BEYOND_TAG_VALID | (u64::from(res) << 1)) << 48);
        res
    }

    #[inline]
    fn beyond(
        photometer: &Photometer,
        distance: ChromaticityDistance,
        table: &[u32; 256],
        point: [u8; 3],
        seen: [u8; 3],
        seen_red: bool,
    ) -> bool {
        if distance.numerator == 1 && distance.denominator == 5 {
            if photometer.primaries() == Primaries::Bt709 {
                let (red_pt, non_red) = if seen_red {
                    (seen, point)
                } else {
                    (point, seen)
                };
                if bt709_within_fifth_of_saturated_red(non_red.map(u16::from), table) {
                    return false;
                }
                // Pure BT.709 red primary (1,0,0) has minimum distance 0.21238 > 0.2 to {R <= G + B}.
                // Any BT.709 red with R >= 16*(G+B) has minimum distance 0.20875 > 0.2 to {R <= 0.5*(G+B)}.
                let rr = u64::from(table[usize::from(red_pt[0])]);
                let ro = u64::from(table[usize::from(red_pt[1])])
                    + u64::from(table[usize::from(red_pt[2])]);
                if ro == 0
                    && (non_red[0] <= non_red[1]
                        || non_red[0] <= non_red[2]
                        || u64::from(table[usize::from(non_red[0])])
                            <= u64::from(table[usize::from(non_red[1])])
                                + u64::from(table[usize::from(non_red[2])]))
                {
                    return true;
                }
                if rr >= (ro << 4)
                    && ((non_red[0] <= non_red[1] && non_red[0] <= non_red[2])
                        || (u64::from(table[usize::from(non_red[0])]) << 1)
                            <= u64::from(table[usize::from(non_red[1])])
                                + u64::from(table[usize::from(non_red[2])]))
                {
                    return true;
                }
                if table[255] < (1_u32 << 24)
                    && let Some((sep, _)) = bt709_fifth_fast_pair(table, point, seen)
                {
                    return sep;
                }
            }
            let uvd = photometer.uvd_matrix();
            if let Some((sep, _)) = chroma8_fifth_fast(table, &uvd, point, seen) {
                return sep;
            }
        }
        distance.separates(
            photometer.chroma8_exact(point),
            photometer.chroma8_exact(seen),
        )
    }

    /// Resolve a coloured change directly in the byte representation.
    /// The first turning point can itself be red. Later, only the counter
    /// to an established extreme can restart a same-direction sequence.
    #[expect(
        clippy::too_many_lines,
        reason = "handles all ShareBand coloured phase transitions in one pass"
    )]
    fn coloured(
        &mut self,
        i: usize,
        number: FrameNumber,
        shown: [u8; 3],
        seen: [u8; 3],
        red: bool,
        beyond_cache: &mut BeyondCache,
    ) -> Option<Direction> {
        let hot = &mut self.hot[i];
        let cold = &mut self.cold[i];
        let origin = &mut self.origins[i];
        let light = light_8(self.table, seen);
        let saturated = |[r, g, b]: [u64; 3]| r > 0 && r >= 4 * (g + b);
        let mut far = |point| {
            Self::beyond_cached(
                self.photometer,
                self.distance,
                self.table,
                point,
                seen,
                red,
                beyond_cache,
            )
        };
        if shown == cold.extreme {
            cold.extreme_frame = number - 1;
        }
        let base = hot.phase & PHASE_VALUE_MASK;
        if base <= PHASE_BEFORE_RED {
            if shown == hot.turning {
                *origin = number - 1;
            }
            if red {
                let lowest = light_8(self.table, hot.turning);
                if !saturated(lowest) && far(hot.turning) {
                    cold.extreme = seen;
                    cold.extreme_frame = number;
                    hot.phase = PHASE_AFTER_RISING;
                    return Some(Direction::Rising);
                }
                if base != PHASE_BEFORE_RED
                    || compare_shares_8(light, light_8(self.table, cold.extreme)) != Ordering::Less
                {
                    cold.extreme = seen;
                    cold.extreme_frame = number;
                }
                let mut next_phase = PHASE_BEFORE_RED;
                if compare_shares_8(light, lowest) != Ordering::Greater {
                    hot.turning = seen;
                    *origin = number;
                    next_phase |= PHASE_TURNING_SAFE_RED_BIT;
                } else if (hot.phase & PHASE_TURNING_SAFE_RED_BIT != 0)
                    || saturated(lowest)
                    || (self.distance.numerator == 1
                        && self.distance.denominator == 5
                        && self.photometer.primaries() == Primaries::Bt709
                        && bt709_within_fifth_of_saturated_red(
                            hot.turning.map(u16::from),
                            self.table,
                        ))
                {
                    next_phase |= PHASE_TURNING_SAFE_RED_BIT;
                }
                hot.phase = next_phase;
            } else if far(cold.extreme) {
                hot.turning = cold.extreme;
                *origin = cold.extreme_frame;
                cold.extreme = seen;
                cold.extreme_frame = number;
                hot.phase = PHASE_AFTER_FALLING;
                return Some(Direction::Falling);
            } else if compare_shares_8(light, light_8(self.table, hot.turning)) != Ordering::Greater
            {
                hot.turning = seen;
                *origin = number;
                hot.phase = base;
            }
            return None;
        }
        let rising = base < PHASE_AFTER_FALLING;
        let countered = base & 1 != 0;
        if countered && shown == hot.turning {
            *origin = number - 1;
        }
        let back = if rising {
            Ordering::Less
        } else {
            Ordering::Greater
        };
        // After a rising transition, `cold.extreme` is always saturated red (share >= 4/5).
        // Any non-red sample has share < 4/5, so it is strictly below `cold.extreme`.
        if (!rising || red) && compare_shares_8(light, light_8(self.table, cold.extreme)) != back {
            cold.extreme = seen;
            cold.extreme_frame = number;
            hot.phase = base & !1;
            return None;
        }
        if rising != red && far(cold.extreme) {
            hot.turning = cold.extreme;
            *origin = cold.extreme_frame;
            cold.extreme = seen;
            cold.extreme_frame = number;
            hot.phase = if red {
                PHASE_AFTER_RISING
            } else {
                PHASE_AFTER_FALLING
            };
            return Some(if red {
                Direction::Rising
            } else {
                Direction::Falling
            });
        }
        if countered {
            let turn = light_8(self.table, hot.turning);
            if rising == red && saturated(turn) != red && far(hot.turning) {
                cold.continuous_from = *origin;
                cold.extreme = seen;
                cold.extreme_frame = number;
                hot.phase = base & !1;
                return Some(if red {
                    Direction::Rising
                } else {
                    Direction::Falling
                });
            }
            if compare_shares_8(light, turn) == back.reverse() {
                return None;
            }
        }
        hot.turning = seen;
        *origin = number;
        hot.phase = (base | 1)
            | if rising
                && (red
                    || (self.distance.numerator == 1
                        && self.distance.denominator == 5
                        && self.photometer.primaries() == Primaries::Bt709
                        && bt709_within_fifth_of_saturated_red(seen.map(u16::from), self.table)))
            {
                PHASE_TURNING_SAFE_RED_BIT
            } else {
                0
            };
        None
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "the specialised phase updates and the general advance share one pixel and its history"
    )]
    fn advance(
        &mut self,
        i: usize,
        number: FrameNumber,
        shown: [u8; 3],
        seen: [u8; 3],
        now_red: bool,
        min_nonzero: usize,
        beyond_cache: &mut BeyondCache,
    ) -> bool {
        let table = self.table;
        let hot = &mut self.hot;
        let cold = &mut self.cold;
        let origins = &mut self.origins;
        let h = &mut hot[i];
        if !now_red {
            let seen_r_zero = usize::from(seen[0]) < min_nonzero;
            // Any dark pixel resets every phase to `PHASE_DARK` without invoking `ShareExtrema`.
            if seen_r_zero
                && usize::from(seen[1]) < min_nonzero
                && usize::from(seen[2]) < min_nonzero
            {
                if h.phase != PHASE_DARK {
                    *h = HotShare8::default();
                    origins[i] = 0;
                    cold[i] = ColdShare8 {
                        continuous_from: number,
                        ..ColdShare8::default()
                    };
                }
                return false;
            }
            // A non-red counter to a fall cannot emit before another red.
            // That red outweighs every such counter, so retain only the minimum.
            if h.phase == PHASE_AFTER_FALLING {
                h.turning = cold[i].extreme;
                origins[i] = cold[i].extreme_frame;
                h.phase = 8 | if usize::from(h.turning[0]) < min_nonzero {
                    PHASE_BEFORE_ZERO_RED
                } else {
                    PHASE_BEFORE_NOT_RED
                };
            }
            match h.phase & 7 {
                PHASE_DARK => {
                    if usize::from(shown[0]) < min_nonzero
                        && usize::from(shown[1]) < min_nonzero
                        && usize::from(shown[2]) < min_nonzero
                    {
                        h.turning = seen;
                        origins[i] = number;
                        cold[i].continuous_from = number - 1;
                        h.phase = if seen_r_zero {
                            PHASE_BEFORE_ZERO_RED
                        } else {
                            PHASE_BEFORE_NOT_RED
                        };
                        return false;
                    }
                }
                PHASE_BEFORE_ZERO_RED => {
                    if !seen_r_zero {
                        if shown == h.turning {
                            origins[i] = number - 1;
                        }
                        return false;
                    }
                    h.turning = seen;
                    origins[i] = number;
                    return false;
                }
                PHASE_BEFORE_NOT_RED => {
                    if seen_r_zero {
                        h.turning = seen;
                        origins[i] = number;
                        h.phase = (h.phase & 8) | PHASE_BEFORE_ZERO_RED;
                        return false;
                    }
                    if shown == h.turning {
                        origins[i] = number - 1;
                    }
                    if seen[0] == seen[1] && seen[1] == seen[2] {
                        // Grey pixel has exact red share 1/3 (R / (G + B) = 1/2).
                        let t = h.turning;
                        if t[0] == t[1] && t[1] == t[2] {
                            h.turning = seen;
                            origins[i] = number;
                            return false;
                        }
                        let base_red = u64::from(table[usize::from(t[0])]);
                        let base_other = u64::from(table[usize::from(t[1])])
                            + u64::from(table[usize::from(t[2])]);
                        if base_other <= 2 * base_red {
                            h.turning = seen;
                            origins[i] = number;
                        }
                        return false;
                    }
                    let seen_red = table[usize::from(seen[0])];
                    let seen_other = table[usize::from(seen[1])] + table[usize::from(seen[2])];
                    let base_red = table[usize::from(h.turning[0])];
                    let base_other =
                        table[usize::from(h.turning[1])] + table[usize::from(h.turning[2])];
                    // Table entries are <= MAX_LIGHT = 2^30, so seen_red * base_other <= 2^61 fits u64.
                    if u64::from(seen_red) * u64::from(base_other)
                        <= u64::from(base_red) * u64::from(seen_other)
                    {
                        h.turning = seen;
                        origins[i] = number;
                    }
                    return false;
                }
                PHASE_AFTER_FALLING | PHASE_AFTER_FALLING_COUNTERED
                    if after_falling_not_red_8(
                        h,
                        &mut origins[i],
                        &mut cold[i],
                        shown,
                        seen,
                        table,
                        number,
                    ) =>
                {
                    return false;
                }
                // PHASE_AFTER_RISING / PHASE_AFTER_RISING_COUNTERED and other phases fall through.
                _ => {}
            }
        }
        if h.phase & PHASE_FOLDED_FALL_BIT != 0 {
            cold[i].extreme = h.turning;
            cold[i].extreme_frame = origins[i];
            h.phase = PHASE_AFTER_FALLING;
        }
        if h.phase != PHASE_DARK {
            if let Some(direction) = self.coloured(i, number, shown, seen, now_red, beyond_cache) {
                self.emit_transition(i, direction);
                return true;
            }
            return false;
        }
        if usize::from(shown[0]) < min_nonzero
            && usize::from(shown[1]) < min_nonzero
            && usize::from(shown[2]) < min_nonzero
        {
            cold[i].continuous_from = number - 1;
        }
        let mut state = ShareExtrema::from_8(*h, origins[i], cold[i]);
        let found = state.advance(&Sample {
            before: shown.map(u16::from),
            now: seen.map(u16::from),
            now_red,
            number,
            photometer: self.photometer,
            test: RedTest::Own,
            distance: self.distance,
        });
        (*h, origins[i], cold[i]) = state.to_8(table);

        if let Some(direction) = found {
            self.emit_transition(i, direction);
            true
        } else {
            false
        }
    }
}

/// Cold slow-path pixel handler for [`share_pair`]'s 14-bit fast loop (handles genuine
/// new minima, dark resets, saturated-red pixels, and post-red extremes).
#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "outlined cold slow path keeps registers clean inside share_pair's hot loop"
)]
fn share_pair_slow_one(
    band: &mut ShareBand<'_>,
    i: usize,
    number: FrameNumber,
    prior: [u8; 3],
    current: [u8; 3],
    red: bool,
    r_raw: u16,
    min_nonzero: usize,
    uvd: &[[u64; 3]; 3],
    fifth: bool,
    bt709: bool,
    flat_low: u8,
    clamped_red_uv: &[u16; 256],
    cache: &mut BeyondCache,
) -> bool {
    let q = r_raw & !SHARE_WAS_TURNING_BIT;
    let cur_r = usize::from(current[0]);
    let s_r = u64::from(band.table[cur_r]);
    let s_o = u64::from(band.table[usize::from(current[1])])
        + u64::from(band.table[usize::from(current[2])]);
    if !red && q != 0 && q < SHARE_EXTREME_UV_BIT && s_r * SHARE_RATIO_SCALE > u64::from(q) * s_o {
        if r_raw != q {
            band.origins[i] = number - 1;
            band.min_ratio[i] = q;
        }
        return false;
    }
    if !red && s_r == 0 && s_o == 0 {
        if band.hot[i].phase != PHASE_DARK {
            band.hot[i] = HotShare8::default();
            band.origins[i] = 0;
            band.cold[i] = ColdShare8 {
                continuous_from: number,
                ..ColdShare8::default()
            };
        }
        if r_raw != SHARE_DARK {
            band.min_ratio[i] = SHARE_DARK;
        }
        return false;
    }
    let first = band.hot[i];
    let base_7 = first.phase & 7;
    if !red && cur_r < min_nonzero && s_o > 0 && base_7.wrapping_sub(PHASE_BEFORE_NOT_RED) <= 1 {
        band.hot[i].turning = current;
        band.origins[i] = number;
        band.hot[i].phase = (first.phase & 8) | PHASE_BEFORE_ZERO_RED;
        band.min_ratio[i] = SHARE_WAS_TURNING_BIT;
        return false;
    }
    if !red && cur_r >= min_nonzero && base_7.wrapping_sub(PHASE_BEFORE_NOT_RED) <= 1 {
        if base_7 == PHASE_BEFORE_ZERO_RED {
            if prior == first.turning {
                band.origins[i] = number - 1;
            }
            if r_raw != 0 {
                band.min_ratio[i] = 0;
            }
            return false;
        }
        let [tr, tg, tb] = light_8(band.table, first.turning);
        let better = s_r * (tg + tb) <= tr * s_o;
        let refresh = better || (prior == first.turning);
        if refresh {
            if better {
                band.hot[i].turning = current;
            }
            band.origins[i] = number - u32::from(!better);
        }
        if band.hot[i] != first {
            let q_base = if current[0] == current[1] && current[1] == current[2] {
                2048
            } else {
                ratio_upper_bound_4096(s_r, s_o)
            };
            band.min_ratio[i] = if q_base < SHARE_EXTREME_UV_BIT {
                q_base | SHARE_WAS_TURNING_BIT
            } else {
                SHARE_RATIO_SENTINEL
            };
        } else if r_raw != q {
            band.min_ratio[i] = if q < SHARE_EXTREME_UV_BIT && current == band.hot[i].turning {
                q | SHARE_WAS_TURNING_BIT
            } else {
                q
            };
        } else if q < SHARE_EXTREME_UV_BIT && current == band.hot[i].turning {
            band.min_ratio[i] = q | SHARE_WAS_TURNING_BIT;
        }
        return false;
    }
    let prev_ext = if red { band.cold[i].extreme } else { [0; 3] };
    let emitted = if red
        && matches!(
            first.phase & PHASE_VALUE_MASK,
            PHASE_AFTER_RISING_COUNTERED | PHASE_BEFORE_RED
        ) {
        band.red_range(i, number, prior, current, s_r, s_o, cache)
    } else {
        band.advance(i, number, prior, current, red, min_nonzero, cache)
    };
    if red {
        let new_base = band.hot[i].phase & PHASE_VALUE_MASK;
        if matches!(
            new_base,
            PHASE_BEFORE_RED | PHASE_AFTER_RISING | PHASE_AFTER_RISING_COUNTERED
        ) {
            // Preserve valid quantized extreme UV bits whenever `cold.extreme` did not change,
            // avoiding `reduce_chroma8` and two 32-bit divisions on the next non-red frame.
            if band.cold[i].extreme != prev_ext {
                let new_ext = band.cold[i].extreme;
                let uv = if new_ext[1] < flat_low && new_ext[2] < flat_low {
                    clamped_red_uv[usize::from(new_ext[0])]
                } else if fifth && bt709 && band.table[255] < (1_u32 << 24) {
                    encode_extreme_uv_bt709_fast(new_ext, band.table)
                } else {
                    u16::MAX
                };
                if uv == u16::MAX {
                    band.min_ratio[i] = SHARE_RATIO_SENTINEL;
                } else {
                    let q5 = encode_q5(band.hot[i], band.table);
                    let wt = if q5 < 31 && current == band.hot[i].turning {
                        SHARE_WAS_TURNING_BIT
                    } else {
                        0
                    };
                    band.min_ratio[i] = SHARE_EXTREME_UV_BIT | (q5 << 9) | uv | wt;
                }
            } else if (SHARE_EXTREME_UV_BIT..SHARE_BMR_UNINIT).contains(&q) {
                if band.hot[i] != first || current == band.hot[i].turning {
                    let q5 = encode_q5(band.hot[i], band.table);
                    let wt = if q5 < 31 && current == band.hot[i].turning {
                        SHARE_WAS_TURNING_BIT
                    } else {
                        0
                    };
                    band.min_ratio[i] = SHARE_EXTREME_UV_BIT | (q5 << 9) | (q & 0x01FF) | wt;
                } else if r_raw != q {
                    band.min_ratio[i] = q;
                }
            } else if band.hot[i].phase != first.phase
                || band.hot[i].turning != first.turning
                || q < SHARE_EXTREME_UV_BIT
                || (r_raw & SHARE_WAS_TURNING_BIT) != 0
            {
                band.min_ratio[i] = SHARE_RATIO_SENTINEL;
            }
            return emitted;
        }
    }
    // A turning point that comes back is still held when no field but its frame changes.
    if band.hot[i] != first
        || current == band.hot[i].turning
        || (red && band.cold[i].extreme != prev_ext)
        || r_raw >= SHARE_BMR_UNINIT
        || r_raw & SHARE_WAS_TURNING_BIT != 0
    {
        band.min_ratio[i] = encode_min_ratio(
            band.hot[i],
            band.cold[i].extreme,
            current,
            band.table,
            uvd,
            fifth,
        );
    }
    emitted
}

/// Inline zero-division, zero-chromaticity update for saturated-red pixels in idle non-red
/// phases (`PHASE_BEFORE_{ZERO,NOT}_RED` + folded `PHASE_AFTER_FALLING` -> Rising), `PHASE_DARK`,
/// `PHASE_AFTER_RISING`, `PHASE_TURNING_SAFE_RED_BIT`, or `PHASE_AFTER_RISING_COUNTERED` (`high`).
/// Preserves/writes `clamped_red_uv[r]` on clamped-GB reds `(g < flat_low && b < flat_low)` for
/// both BT.1886 and Ofcom instead of nuking `min_ratio` to `0x7FFF`.
/// Returns `(handled, ratio_dirty, emitted)`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::if_not_else,
    reason = "bounds-check-free single-pixel red jitter fast path eliminating cold calls and chromaticity/division overhead"
)]
fn try_red_jitter_fast(
    hot: &mut HotShare8,
    cold: &mut ColdShare8,
    origin: &mut FrameNumber,
    min_ratio: &mut u16,
    table: &[u32; 256],
    number: FrameNumber,
    prior: [u8; 3],
    current: [u8; 3],
    min_u8: u8,
    flat_low: u8,
    clamped_red_uv: &[u16; 256],
    q_far_excl: &[u16; 256],
    fifth: bool,
    bt709: bool,
) -> (bool, bool, bool) {
    let h = *hot;
    let is_clamped = current[1] < flat_low && current[2] < flat_low;
    let fast_bt709 = fifth && bt709 && table[255] < (1_u32 << 24);
    let uv_of = |rgb: [u8; 3]| -> u16 {
        if rgb[1] < flat_low && rgb[2] < flat_low {
            clamped_red_uv[usize::from(rgb[0])]
        } else if fast_bt709 {
            encode_extreme_uv_bt709_fast(rgb, table)
        } else {
            u16::MAX
        }
    };
    let ra = *min_ratio;
    let qa = ra & !SHARE_WAS_TURNING_BIT;
    if qa < SHARE_EXTREME_UV_BIT {
        let far_opt = if (is_clamped && qa < q_far_excl[usize::from(current[0])])
            || (fast_bt709 && qa <= 2048 && {
                let s_r = u64::from(table[usize::from(current[0])]);
                let s_o = u64::from(table[usize::from(current[1])])
                    + u64::from(table[usize::from(current[2])]);
                s_r >= (s_o << 4)
            }) {
            Some(true)
        } else if fast_bt709 {
            bt709_fifth_fast_pair(table, current, h.turning).map(|(sep, _)| sep)
        } else {
            None
        };
        if let Some(far) = far_opt {
            if far {
                if prior == h.turning {
                    *origin = number - 1;
                }
                cold.extreme = current;
                cold.extreme_frame = number;
                hot.phase = PHASE_AFTER_RISING;
                let cur_uv = uv_of(current);
                let new_r = if cur_uv != u16::MAX {
                    SHARE_EXTREME_UV_BIT | (31 << 9) | cur_uv
                } else {
                    SHARE_RATIO_SENTINEL
                };
                let dirty = ra != new_r;
                if dirty {
                    *min_ratio = new_r;
                }
                return (true, dirty, true);
            }
            if (h.phase & PHASE_FOLDED_FALL_BIT) != 0 {
                let ext = h.turning;
                let ext_frame = if prior == ext { number - 1 } else { *origin };
                cold.extreme = ext;
                cold.extreme_frame = ext_frame;
                hot.turning = current;
                *origin = number;
                hot.phase = PHASE_AFTER_FALLING_COUNTERED;
                let cur_uv = uv_of(current);
                let new_r = if cur_uv == u16::MAX {
                    SHARE_RATIO_SENTINEL
                } else {
                    let q5 = encode_q5_rgb(ext, table);
                    SHARE_EXTREME_UV_BIT | (q5 << 9) | cur_uv
                };
                let dirty = ra != new_r;
                if dirty {
                    *min_ratio = new_r;
                }
                return (true, dirty, false);
            }
            if prior == h.turning {
                *origin = number - 1;
            }
            cold.extreme = current;
            cold.extreme_frame = number;
            hot.phase = PHASE_BEFORE_RED;
            let cur_uv = uv_of(current);
            let new_r = if cur_uv != u16::MAX {
                let q5 = encode_q5(*hot, table);
                SHARE_EXTREME_UV_BIT | (q5 << 9) | cur_uv
            } else {
                SHARE_RATIO_SENTINEL
            };
            let dirty = ra != new_r;
            if dirty {
                *min_ratio = new_r;
            }
            return (true, dirty, false);
        }
        return (false, false, false);
    }
    if h.phase == PHASE_DARK {
        if prior[0] < min_u8 && prior[1] < min_u8 && prior[2] < min_u8 {
            *hot = HotShare8 {
                turning: current,
                phase: PHASE_BEFORE_RED | PHASE_TURNING_SAFE_RED_BIT,
            };
            *origin = number;
            cold.extreme = current;
            cold.extreme_frame = number;
            cold.continuous_from = number - 1;
            let cur_uv = uv_of(current);
            let new_r = if cur_uv != u16::MAX {
                SHARE_EXTREME_UV_BIT | (31 << 9) | cur_uv
            } else {
                SHARE_RATIO_SENTINEL
            };
            let dirty = ra != new_r;
            if dirty {
                *min_ratio = new_r;
            }
            return (true, dirty, false);
        }
        return (false, false, false);
    }
    if h.phase == PHASE_AFTER_FALLING && fast_bt709 {
        let ext = cold.extreme;
        if let Some((far, _)) = bt709_fifth_fast_pair(table, current, ext) {
            if prior == ext {
                cold.extreme_frame = number - 1;
            }
            if far {
                hot.turning = ext;
                *origin = cold.extreme_frame;
                cold.extreme = current;
                cold.extreme_frame = number;
                hot.phase = PHASE_AFTER_RISING;
                let cur_uv = uv_of(current);
                let new_r = if cur_uv != u16::MAX {
                    SHARE_EXTREME_UV_BIT | (31 << 9) | cur_uv
                } else {
                    SHARE_RATIO_SENTINEL
                };
                let dirty = ra != new_r;
                if dirty {
                    *min_ratio = new_r;
                }
                return (true, dirty, true);
            }
            hot.turning = current;
            *origin = number;
            hot.phase = PHASE_AFTER_FALLING_COUNTERED;
            let cur_uv = uv_of(current);
            let new_r = if cur_uv == u16::MAX {
                SHARE_RATIO_SENTINEL
            } else {
                let q5 = encode_q5_rgb(ext, table);
                SHARE_EXTREME_UV_BIT | (q5 << 9) | cur_uv
            };
            let dirty = ra != new_r;
            if dirty {
                *min_ratio = new_r;
            }
            return (true, dirty, false);
        }
        return (false, false, false);
    }
    if h.phase == PHASE_AFTER_FALLING_COUNTERED && fast_bt709 {
        let ext = cold.extreme;
        if let Some((far, _)) = bt709_fifth_fast_pair(table, current, ext) {
            if prior == ext {
                cold.extreme_frame = number - 1;
            }
            if prior == h.turning {
                *origin = number - 1;
            }
            if far {
                hot.turning = ext;
                *origin = cold.extreme_frame;
                cold.extreme = current;
                cold.extreme_frame = number;
                hot.phase = PHASE_AFTER_RISING;
                let cur_uv = uv_of(current);
                let new_r = if cur_uv != u16::MAX {
                    SHARE_EXTREME_UV_BIT | (31 << 9) | cur_uv
                } else {
                    SHARE_RATIO_SENTINEL
                };
                let dirty = ra != new_r;
                if dirty {
                    *min_ratio = new_r;
                }
                return (true, dirty, true);
            }
            let s_r = u64::from(table[usize::from(current[0])]);
            let s_o = u64::from(table[usize::from(current[1])])
                + u64::from(table[usize::from(current[2])]);
            let [tr, tg, tb] = light_8(table, h.turning);
            let mut turn_updated = false;
            if s_r * (tg + tb) >= tr * s_o {
                hot.turning = current;
                *origin = number;
                turn_updated = true;
            }
            let has_uv = (SHARE_EXTREME_UV_BIT..SHARE_BMR_UNINIT).contains(&qa);
            let new_r = if !turn_updated && has_uv {
                qa
            } else {
                let cur_uv = uv_of(hot.turning);
                if cur_uv == u16::MAX {
                    SHARE_RATIO_SENTINEL
                } else {
                    let q5 = if has_uv {
                        (qa >> 9) & 0x1F
                    } else {
                        encode_q5_rgb(ext, table)
                    };
                    SHARE_EXTREME_UV_BIT | (q5 << 9) | cur_uv
                }
            };
            let dirty = ra != new_r;
            if dirty {
                *min_ratio = new_r;
            }
            return (true, dirty, false);
        }
        return (false, false, false);
    }
    if h.phase == PHASE_AFTER_RISING {
        if current == cold.extreme {
            cold.extreme_frame = number;
            return (true, false, false);
        }
        let s_r = u64::from(table[usize::from(current[0])]);
        let s_o =
            u64::from(table[usize::from(current[1])]) + u64::from(table[usize::from(current[2])]);
        let [hr, hg, hb] = light_8(table, cold.extreme);
        if s_r * (hg + hb) >= hr * s_o {
            cold.extreme = current;
            cold.extreme_frame = number;
            let cur_uv = uv_of(current);
            let new_r = if cur_uv != u16::MAX {
                SHARE_EXTREME_UV_BIT | (31 << 9) | cur_uv
            } else {
                SHARE_RATIO_SENTINEL
            };
            let dirty = ra != new_r;
            if dirty {
                *min_ratio = new_r;
            }
            return (true, dirty, false);
        }
        if prior == cold.extreme {
            cold.extreme_frame = number - 1;
        }
        hot.turning = current;
        *origin = number;
        hot.phase = PHASE_AFTER_RISING_COUNTERED | PHASE_TURNING_SAFE_RED_BIT;
        let new_r = if (SHARE_EXTREME_UV_BIT..SHARE_BMR_UNINIT).contains(&qa) {
            SHARE_EXTREME_UV_BIT | (31 << 9) | (qa & 0x01FF)
        } else {
            SHARE_RATIO_SENTINEL
        };
        let dirty = new_r != ra;
        if dirty {
            *min_ratio = new_r;
        }
        return (true, dirty, false);
    }
    if h.phase & PHASE_TURNING_SAFE_RED_BIT != 0 {
        let s_r = u64::from(table[usize::from(current[0])]);
        let s_o =
            u64::from(table[usize::from(current[1])]) + u64::from(table[usize::from(current[2])]);
        let first = (h.phase & PHASE_VALUE_MASK) == PHASE_BEFORE_RED;
        let [lr, lg, lb] = light_8(table, h.turning);
        let high = if current == cold.extreme {
            true
        } else {
            let [hr, hg, hb] = light_8(table, cold.extreme);
            s_r * (hg + hb) >= hr * s_o
        };
        let low = s_r * (lg + lb) <= lr * s_o;
        if prior == h.turning {
            *origin = number - 1;
        }
        let has_uv = (SHARE_EXTREME_UV_BIT..SHARE_BMR_UNINIT).contains(&qa);
        let mut ext_changed = false;
        let mut invalidate = (ra & SHARE_WAS_TURNING_BIT) != 0;
        if high {
            if cold.extreme != current {
                cold.extreme = current;
                ext_changed = true;
            }
            cold.extreme_frame = number;
            if !first {
                hot.phase = PHASE_AFTER_RISING;
                let new_r = if !ext_changed && has_uv {
                    SHARE_EXTREME_UV_BIT | (31 << 9) | (qa & 0x01FF)
                } else {
                    let cur_uv = uv_of(current);
                    if cur_uv != u16::MAX {
                        SHARE_EXTREME_UV_BIT | (31 << 9) | cur_uv
                    } else {
                        SHARE_RATIO_SENTINEL
                    }
                };
                let dirty = new_r != ra;
                if dirty {
                    *min_ratio = new_r;
                }
                return (true, dirty, false);
            }
        } else if prior == cold.extreme {
            cold.extreme_frame = number - 1;
        }
        if low {
            hot.turning = current;
            *origin = number;
            invalidate = true;
        }
        let new_r = if ext_changed {
            let cur_uv = uv_of(current);
            if cur_uv != u16::MAX {
                let q5 = if low {
                    31
                } else if has_uv {
                    (qa >> 9) & 0x1F
                } else {
                    encode_q5(*hot, table)
                };
                SHARE_EXTREME_UV_BIT | (q5 << 9) | cur_uv
            } else {
                SHARE_RATIO_SENTINEL
            }
        } else if low {
            if has_uv {
                SHARE_EXTREME_UV_BIT | (31 << 9) | (qa & 0x01FF)
            } else {
                SHARE_RATIO_SENTINEL
            }
        } else if invalidate {
            if has_uv { qa } else { SHARE_RATIO_SENTINEL }
        } else {
            ra
        };
        let dirty = new_r != ra;
        if dirty {
            *min_ratio = new_r;
        }
        return (true, dirty, false);
    }
    let base_p = h.phase & PHASE_VALUE_MASK;
    if (base_p == PHASE_BEFORE_RED || base_p == PHASE_AFTER_RISING_COUNTERED) && fast_bt709 {
        let first = base_p == PHASE_BEFORE_RED;
        let s_r = u64::from(table[usize::from(current[0])]);
        let s_o =
            u64::from(table[usize::from(current[1])]) + u64::from(table[usize::from(current[2])]);
        let high = if current == cold.extreme {
            true
        } else {
            let [hr, hg, hb] = light_8(table, cold.extreme);
            s_r * (hg + hb) >= hr * s_o
        };
        if !first && high {
            if prior == h.turning {
                *origin = number - 1;
            }
            let ext_changed = cold.extreme != current;
            cold.extreme = current;
            cold.extreme_frame = number;
            hot.phase = PHASE_AFTER_RISING;
            let has_uv = (SHARE_EXTREME_UV_BIT..SHARE_BMR_UNINIT).contains(&qa);
            let new_r = if !ext_changed && has_uv {
                SHARE_EXTREME_UV_BIT | (31 << 9) | (qa & 0x01FF)
            } else {
                let cur_uv = uv_of(current);
                if cur_uv != u16::MAX {
                    SHARE_EXTREME_UV_BIT | (31 << 9) | cur_uv
                } else {
                    SHARE_RATIO_SENTINEL
                }
            };
            let dirty = new_r != ra;
            if dirty {
                *min_ratio = new_r;
            }
            return (true, dirty, false);
        }
        let [lr, lg, lb] = light_8(table, h.turning);
        let turning_is_red = lr > 0 && lr >= 4 * (lg + lb);
        let far_opt = if turning_is_red {
            Some(false)
        } else {
            bt709_fifth_fast_pair(table, current, h.turning).map(|(f, _)| f)
        };
        if let Some(far) = far_opt {
            if prior == h.turning {
                *origin = number - 1;
            }
            if far {
                if !first {
                    cold.continuous_from = *origin;
                }
                cold.extreme = current;
                cold.extreme_frame = number;
                hot.phase = PHASE_AFTER_RISING;
                let cur_uv = uv_of(current);
                let new_r = if cur_uv != u16::MAX {
                    SHARE_EXTREME_UV_BIT | (31 << 9) | cur_uv
                } else {
                    SHARE_RATIO_SENTINEL
                };
                let dirty = new_r != ra;
                if dirty {
                    *min_ratio = new_r;
                }
                return (true, dirty, true);
            }
            let has_uv = (SHARE_EXTREME_UV_BIT..SHARE_BMR_UNINIT).contains(&qa);
            let mut ext_changed = false;
            let mut invalidate = (ra & SHARE_WAS_TURNING_BIT) != 0;
            if high {
                if cold.extreme != current {
                    cold.extreme = current;
                    ext_changed = true;
                }
                cold.extreme_frame = number;
            } else if prior == cold.extreme {
                cold.extreme_frame = number - 1;
            }
            let low = s_r * (lg + lb) <= lr * s_o;
            if low {
                hot.turning = current;
                *origin = number;
                hot.phase = base_p | PHASE_TURNING_SAFE_RED_BIT;
                invalidate = true;
            } else if turning_is_red {
                hot.phase = base_p | PHASE_TURNING_SAFE_RED_BIT;
            }
            let new_r = if ext_changed {
                let cur_uv = uv_of(current);
                if cur_uv != u16::MAX {
                    let q5 = if low {
                        31
                    } else if has_uv {
                        (qa >> 9) & 0x1F
                    } else {
                        encode_q5(*hot, table)
                    };
                    SHARE_EXTREME_UV_BIT | (q5 << 9) | cur_uv
                } else {
                    SHARE_RATIO_SENTINEL
                }
            } else if low {
                if has_uv {
                    SHARE_EXTREME_UV_BIT | (31 << 9) | (qa & 0x01FF)
                } else {
                    SHARE_RATIO_SENTINEL
                }
            } else if invalidate {
                if has_uv { qa } else { SHARE_RATIO_SENTINEL }
            } else {
                ra
            };
            let dirty = new_r != ra;
            if dirty {
                *min_ratio = new_r;
            }
            return (true, dirty, false);
        }
    }
    (false, false, false)
}

const Q_BUCKETS: [u16; 16] = [
    1, 4, 16, 64, 128, 256, 512, 768, 1024, 1536, 2048, 3072, 4096, 6144, 8192, 16383,
];

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "4-step branchless bucket lookup once per 64-pixel block"
)]
fn q_bucket(max_q: u16) -> usize {
    let mut lo = 0_usize;
    if max_q > Q_BUCKETS[lo + 8] {
        lo += 8;
    }
    if max_q > Q_BUCKETS[lo + 4] {
        lo += 4;
    }
    if max_q > Q_BUCKETS[lo + 2] {
        lo += 2;
    }
    if max_q > Q_BUCKETS[lo] {
        lo += 1;
    }
    if max_q > Q_BUCKETS[lo] {
        lo += 1;
    }
    lo.min(15)
}

/// Compact 1 KiB per-tier scaled 16-bit light LUT for 8-wide baseline-SSE2 `pmulhuw` UV/q5 filtering.
struct UvLightTier {
    /// `floor(table[c] / 2^shift)` in `0..=65534`.
    lo16: [u16; 256],
    /// `ceil(table[c] / 2^(shift + 1))` in `0..=32767` (`hi16[g] + hi16[b] <= 65534`).
    hi16: [u16; 256],
}

/// 16-bit scaled CIE 1976 `(u, v, d)` matrix for 8-wide baseline-SSE2 `pmulhuw` projection.
#[derive(Clone, Copy)]
struct UvMatrix16 {
    u: [u16; 3],
    v: [u16; 3],
    d: [u16; 3],
    valid: bool,
}

/// Precomputed per-photometry-pair constants for [`share_pair_with_tables`], hoisted out of
/// the per-tile hot loop so 32-bit scaled light tables, clamped-red UV tables, red-entry
/// `q_far_excl` tables, and pure-byte block-max `safe_gb` tables are built once per batch.
pub(crate) struct SharePairTables {
    fast_16: bool,
    b_red_subset_of_a: bool,
    lo16: [u32; 256],
    hi16: [u32; 256],
    dark16: [u32; 256],
    dark16_limit: u16,
    lo32_a: [u32; 256],
    hi32_a: [u32; 256],
    lo32_b: [u32; 256],
    hi32_b: [u32; 256],
    dark_exact_limit_a: u16,
    dark_exact_limit_b: u16,
    min_a: usize,
    min_b: usize,
    min_a_u8: u8,
    min_b_u8: u8,
    min_ok: bool,
    strict_a: u8,
    strict_b: u8,
    flat_low_a: u8,
    flat_low_b: u8,
    clamped_red_uv_a: [u16; 256],
    clamped_red_uv_b: [u16; 256],
    q_far_excl_a: [u16; 256],
    q_far_excl_b: [u16; 256],
    min_r_both: [u8; 16],
    safe_gb_both: [[u8; 256]; 16],
    min_r_a_only: [u8; 16],
    safe_gb_a_only: [[u8; 256]; 16],
    min_r_b_only: [u8; 16],
    safe_gb_b_only: [[u8; 256]; 16],
    uvd_bt709_a: [[u64; 256]; 3],
    uvd_bt709_b: [[u64; 256]; 3],
    safe_uv_gb_a: [u8; 256],
    safe_uv_gb_b: [u8; 256],
    uv_mat_a: UvMatrix16,
    uv_bright_a: UvLightTier,
    uv_dark_a: UvLightTier,
    uv_dark_limit_a: u8,
    uv_mat_b: UvMatrix16,
    uv_bright_b: UvLightTier,
    uv_dark_b: UvLightTier,
    uv_dark_limit_b: u8,
}

fn compute_clamped_red_tables(
    table: &[u32; 256],
    photometer: &Photometer,
    distance: ChromaticityDistance,
) -> (u8, [u16; 256], [u16; 256]) {
    let flat_low =
        u8::try_from(table.iter().take_while(|&&v| v == table[0]).count()).unwrap_or(255);
    let mut clamped_uv = [u16::MAX; 256];
    let mut q_far_excl = [0_u16; 256];
    if !(distance.numerator == 1 && distance.denominator == 5) {
        return (flat_low, clamped_uv, q_far_excl);
    }
    let uvd = photometer.uvd_matrix();
    let uv_scaled = |r: u64, g: u64, b: u64| -> Option<(i128, i128)> {
        let u = u128::from(uvd[0][0]) * u128::from(r)
            + u128::from(uvd[0][1]) * u128::from(g)
            + u128::from(uvd[0][2]) * u128::from(b);
        let v = u128::from(uvd[1][0]) * u128::from(r)
            + u128::from(uvd[1][1]) * u128::from(g)
            + u128::from(uvd[1][2]) * u128::from(b);
        let d = u128::from(uvd[2][0]) * u128::from(r)
            + u128::from(uvd[2][1]) * u128::from(g)
            + u128::from(uvd[2][2]) * u128::from(b);
        if d == 0 {
            return None;
        }
        #[expect(
            clippy::cast_possible_wrap,
            reason = "u/d and v/d <= 1 so scaled <= 1_000_000"
        )]
        Some((((u * 1_000_000) / d) as i128, ((v * 1_000_000) / d) as i128))
    };
    let seg_dist_gt_fifth = |p: (i128, i128), a: (i128, i128), b: (i128, i128)| -> bool {
        const LIM2: i128 = 200_500 * 200_500;
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let px = p.0 - a.0;
        let py = p.1 - a.1;
        let dot = px * dx + py * dy;
        let len2 = dx * dx + dy * dy;
        if dot <= 0 {
            px * px + py * py > LIM2
        } else if dot >= len2 {
            let qx = p.0 - b.0;
            let qy = p.1 - b.1;
            qx * qx + qy * qy > LIM2
        } else {
            let cross = px * dy - py * dx;
            cross * cross > LIM2 * len2
        }
    };
    let vg = uv_scaled(0, 1, 0);
    let vb = uv_scaled(0, 0, 1);
    let base_c = u64::from(table[0]);
    for r in 0..256 {
        #[expect(clippy::cast_possible_truncation, reason = "r < 256")]
        let r_u8 = r as u8;
        clamped_uv[r] = encode_extreme_uv_bits([r_u8, 0, 0], table, &uvd);
        let rl = u64::from(table[r]);
        if rl > 0
            && rl >= 8 * base_c
            && let (Some(p), Some(vg), Some(vb)) = (uv_scaled(rl, base_c, base_c), vg, vb)
            && seg_dist_gt_fifth(p, vg, vb)
        {
            // Binary-search largest `q in 0..=16383` such that every point in convex cone
            // `R <= (q/4096)*(G+B)` lies strictly > 0.2005 (> 1/5) away from `[r, 0, 0]`.
            let check_q = |q: u16| -> bool {
                let Some(vrg) = uv_scaled(u64::from(q), 4096, 0) else {
                    return false;
                };
                let Some(vrb) = uv_scaled(u64::from(q), 0, 4096) else {
                    return false;
                };
                seg_dist_gt_fifth(p, vb, vrb)
                    && seg_dist_gt_fifth(p, vrb, vrg)
                    && seg_dist_gt_fifth(p, vrg, vg)
            };
            if check_q(0) {
                let mut lo = 0_u16;
                let mut hi = 16_383_u16;
                while lo < hi {
                    let mid = lo + (hi - lo).div_ceil(2);
                    if check_q(mid) {
                        lo = mid;
                    } else {
                        hi = mid - 1;
                    }
                }
                q_far_excl[r] = lo + 1;
            }
        }
    }
    (flat_low, clamped_uv, q_far_excl)
}

impl SharePairTables {
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        clippy::cast_possible_truncation,
        reason = "precomputes dual-photometer ratio, safe_gb, and BT.709 UV lookup tables; 8-bit table indices and scaled coefficients are range-checked"
    )]
    pub(crate) fn new(
        table_a: &[u32; 256],
        table_b: &[u32; 256],
        photometer_a: &Photometer,
        photometer_b: &Photometer,
        distance_a: ChromaticityDistance,
        distance_b: ChromaticityDistance,
        b_red_subset_of_a: bool,
    ) -> Self {
        const MAX_SCALED_32: u32 = 102_400;
        let min_a = table_a.iter().position(|&v| v > 0).unwrap_or(256);
        let min_b = table_b.iter().position(|&v| v > 0).unwrap_or(256);
        let strict_a = strict_increasing_from_8(table_a);
        let strict_b = strict_increasing_from_8(table_b);
        let (flat_low_a, clamped_red_uv_a, q_far_excl_a) =
            compute_clamped_red_tables(table_a, photometer_a, distance_a);
        let (flat_low_b, clamped_red_uv_b, q_far_excl_b) =
            compute_clamped_red_tables(table_b, photometer_b, distance_b);
        let max_t = table_a[255].max(table_b[255]);
        let fast_16 = max_t <= (65_535 << 8) && table_a.is_sorted() && table_b.is_sorted();
        let shift16 = if max_t <= (65_535 << 7) { 7_u32 } else { 8_u32 };
        let div16 = 1_u32 << shift16;
        let lo16 = if fast_16 {
            core::array::from_fn(|i| (table_a[i] >> shift16) | ((table_b[i] >> shift16) << 16))
        } else {
            [0_u32; 256]
        };
        let hi16 = if fast_16 {
            core::array::from_fn(|i| {
                table_a[i].div_ceil(div16) | (table_b[i].div_ceil(div16) << 16)
            })
        } else {
            [0_u32; 256]
        };
        let dark16_limit = u16::try_from(
            table_a
                .iter()
                .zip(table_b.iter())
                .take_while(|&(&va, &vb)| va <= 65_535 && vb <= 65_535)
                .count(),
        )
        .unwrap_or(256);
        let dark16 = core::array::from_fn(|i| {
            if i < usize::from(dark16_limit) {
                table_a[i] | (table_b[i] << 16)
            } else {
                0
            }
        });
        let build_scaled = |t: &[u32; 256]| -> ([u32; 256], [u32; 256], u16) {
            let dark_limit =
                u16::try_from(t.iter().take_while(|&&v| v <= MAX_SCALED_32).count()).unwrap_or(256);
            if !fast_16 {
                return ([0; 256], [0; 256], dark_limit);
            }
            let mut shift = 0_u32;
            while t[255].div_ceil(1_u32 << shift) > MAX_SCALED_32 {
                shift += 1;
            }
            let div = 1_u32 << shift;
            let lo = core::array::from_fn(|i| t[i] >> shift);
            let hi = core::array::from_fn(|i| t[i].div_ceil(div));
            (lo, hi, dark_limit)
        };
        let (lo32_a, hi32_a, dark_exact_limit_a) = build_scaled(table_a);
        let (lo32_b, hi32_b, dark_exact_limit_b) = build_scaled(table_b);
        let min_ok = min_a < 256 && min_b < 256;
        let min_a_u8 = u8::try_from(min_a).unwrap_or(255);
        let min_b_u8 = u8::try_from(min_b).unwrap_or(255);
        let mut min_r_both = [255_u8; 16];
        let mut safe_gb_both = [[0_u8; 256]; 16];
        let mut min_r_a_only = [255_u8; 16];
        let mut safe_gb_a_only = [[0_u8; 256]; 16];
        let mut min_r_b_only = [255_u8; 16];
        let mut safe_gb_b_only = [[0_u8; 256]; 16];
        if fast_16 && min_ok {
            let min_ab = min_a.max(min_b);
            for (bi, &q) in Q_BUCKETS.iter().enumerate() {
                let q2 = 2 * u64::from(q);
                let mut first_both = 256_usize;
                let mut m_both = 0_usize;
                for r in min_ab..256 {
                    let ra = u64::from(table_a[r]) * 4096;
                    let rb = u64::from(table_b[r]) * 4096;
                    if ra > q2 * u64::from(table_a[0]) && rb > q2 * u64::from(table_b[0]) {
                        if first_both == 256 {
                            first_both = r;
                        }
                        while m_both + 1 < 256
                            && ra > q2 * u64::from(table_a[m_both + 1])
                            && rb > q2 * u64::from(table_b[m_both + 1])
                        {
                            m_both += 1;
                        }
                        safe_gb_both[bi][r] = m_both as u8;
                    }
                }
                let mut first_a = 256_usize;
                let mut m_a = 0_usize;
                for r in min_a..256 {
                    let ra = u64::from(table_a[r]) * 4096;
                    if ra > q2 * u64::from(table_a[0]) {
                        if first_a == 256 {
                            first_a = r;
                        }
                        while m_a + 1 < 256 && ra > q2 * u64::from(table_a[m_a + 1]) {
                            m_a += 1;
                        }
                        safe_gb_a_only[bi][r] = m_a as u8;
                    }
                }
                let mut first_b = 256_usize;
                let mut m_b = 0_usize;
                for r in min_b..256 {
                    let rb = u64::from(table_b[r]) * 4096;
                    if rb > q2 * u64::from(table_b[0]) {
                        if first_b == 256 {
                            first_b = r;
                        }
                        while m_b + 1 < 256 && rb > q2 * u64::from(table_b[m_b + 1]) {
                            m_b += 1;
                        }
                        safe_gb_b_only[bi][r] = m_b as u8;
                    }
                }
                min_r_both[bi] = u8::try_from(first_both).unwrap_or(255);
                min_r_a_only[bi] = u8::try_from(first_a).unwrap_or(255);
                min_r_b_only[bi] = u8::try_from(first_b).unwrap_or(255);
            }
        }
        let build_uvd_bt709 = |t: &[u32; 256]| -> [[u64; 256]; 3] {
            if !fast_16 {
                return [[0_u64; 256]; 3];
            }
            let r_tbl = core::array::from_fn(|i| {
                let v = u64::from(t[i]);
                let u = (422 * v) >> 15;
                let gv = (490 * v) >> 15;
                let d = (937 * v) >> 15;
                u | (gv << 21) | (d << 42)
            });
            let g_tbl = core::array::from_fn(|i| {
                let v = u64::from(t[i]);
                let u = (366 * v) >> 15;
                let gv = (1648 * v) >> 15;
                let d = (2929 * v) >> 15;
                u | (gv << 21) | (d << 42)
            });
            let b_tbl = core::array::from_fn(|i| {
                let v = u64::from(t[i]);
                let u = (185 * v) >> 15;
                let gv = (166 * v) >> 15;
                let d = (1053 * v) >> 15;
                u | (gv << 21) | (d << 42)
            });
            [r_tbl, g_tbl, b_tbl]
        };
        let uvd_bt709_a = build_uvd_bt709(table_a);
        let uvd_bt709_b = build_uvd_bt709(table_b);
        let build_safe_uv_gb = |lo32: &[u32; 256],
                                hi32: &[u32; 256],
                                min_nz: usize,
                                photometer: &Photometer,
                                distance: ChromaticityDistance|
         -> [u8; 256] {
            let mut tbl = [0_u8; 256];
            if !fast_16
                || min_nz >= 256
                || photometer.primaries() != Primaries::Bt709
                || !(distance.numerator == 1 && distance.denominator == 5)
            {
                return tbl;
            }
            let mut m = 0_usize;
            for r in min_nz..256 {
                let r128 = lo32[r] << 7;
                if r128 == 0 || r128 < 329 * hi32[0] {
                    continue;
                }
                while m + 1 < r && r128 >= 329 * hi32[m + 1] {
                    m += 1;
                }
                if r > m && r128 >= 329 * hi32[m] {
                    // Store exclusive upper bound `m + 1` (so `0` means unsafe / always fails `<`).
                    tbl[r] = (m + 1) as u8;
                }
            }
            tbl
        };
        let safe_uv_gb_a = build_safe_uv_gb(&lo32_a, &hi32_a, min_a, photometer_a, distance_a);
        let safe_uv_gb_b = build_safe_uv_gb(&lo32_b, &hi32_b, min_b, photometer_b, distance_b);
        let build_uv_light = |t: &[u32; 256],
                              photometer: &Photometer,
                              distance: ChromaticityDistance|
         -> (UvMatrix16, UvLightTier, UvLightTier, u8) {
            let empty_tier = || UvLightTier {
                lo16: [0_u16; 256],
                hi16: [0_u16; 256],
            };
            let empty_mat = UvMatrix16 {
                u: [0; 3],
                v: [0; 3],
                d: [0; 3],
                valid: false,
            };
            if !fast_16 || t[255] == 0 || !(distance.numerator == 1 && distance.denominator == 5) {
                return (empty_mat, empty_tier(), empty_tier(), 0);
            }
            let uvd = photometer.uvd_matrix();
            let d_sum = u128::from(uvd[2][0]) + u128::from(uvd[2][1]) + u128::from(uvd[2][2]);
            if d_sum == 0 {
                return (empty_mat, empty_tier(), empty_tier(), 0);
            }
            let mut u_c = [0_u16; 3];
            let mut v_c = [0_u16; 3];
            let mut d_c = [0_u16; 3];
            let mut u_tot = 0_u32;
            let mut v_tot = 0_u32;
            let mut d_tot = 0_u32;
            for ch in 0..3 {
                let uc = ((u128::from(uvd[0][ch]) * 32_760 + (d_sum >> 1)) / d_sum) as u32;
                let vc = ((u128::from(uvd[1][ch]) * 32_760 + (d_sum >> 1)) / d_sum) as u32;
                let dc = ((u128::from(uvd[2][ch]) * 32_760 + (d_sum >> 1)) / d_sum) as u32;
                u_c[ch] = uc as u16;
                v_c[ch] = vc as u16;
                d_c[ch] = dc as u16;
                u_tot += uc;
                v_tot += vc;
                d_tot += dc;
            }
            if u_tot > 32_767 || v_tot > 32_767 || d_tot > 32_767 {
                return (empty_mat, empty_tier(), empty_tier(), 0);
            }
            let mat = UvMatrix16 {
                u: u_c,
                v: v_c,
                d: d_c,
                valid: true,
            };
            let build_tier = |max_code: usize| -> UvLightTier {
                let mut shift = 0_u32;
                while t[max_code].div_ceil(1_u32 << (shift + 1)) > 32_767 {
                    shift += 1;
                }
                let div_hi = 1_u32 << (shift + 1);
                let mut lo16 = [0_u16; 256];
                let mut hi16 = [0_u16; 256];
                for c in 0..=max_code {
                    lo16[c] = (t[c] >> shift).min(65_534) as u16;
                    hi16[c] = t[c].div_ceil(div_hi) as u16;
                }
                UvLightTier { lo16, hi16 }
            };
            let bright = build_tier(255);
            let mut dark_lim = 0_usize;
            for c in 0..256 {
                if u64::from(t[c]) * 12 <= u64::from(t[255]) {
                    dark_lim = c;
                } else {
                    break;
                }
            }
            let (dark, dark_lim_u8) = if dark_lim > 0 && t[dark_lim] > 0 {
                (build_tier(dark_lim), dark_lim as u8)
            } else {
                (empty_tier(), 0)
            };
            (mat, bright, dark, dark_lim_u8)
        };
        let (uv_mat_a, uv_bright_a, uv_dark_a, uv_dark_limit_a) =
            build_uv_light(table_a, photometer_a, distance_a);
        let (uv_mat_b, uv_bright_b, uv_dark_b, uv_dark_limit_b) =
            build_uv_light(table_b, photometer_b, distance_b);
        Self {
            fast_16,
            b_red_subset_of_a,
            lo16,
            hi16,
            dark16,
            dark16_limit,
            lo32_a,
            hi32_a,
            lo32_b,
            hi32_b,
            dark_exact_limit_a,
            dark_exact_limit_b,
            min_a,
            min_b,
            min_a_u8,
            min_b_u8,
            min_ok,
            strict_a,
            strict_b,
            flat_low_a,
            flat_low_b,
            clamped_red_uv_a,
            clamped_red_uv_b,
            q_far_excl_a,
            q_far_excl_b,
            min_r_both,
            safe_gb_both,
            min_r_a_only,
            safe_gb_a_only,
            min_r_b_only,
            safe_gb_b_only,
            uvd_bt709_a,
            uvd_bt709_b,
            safe_uv_gb_a,
            safe_uv_gb_b,
            uv_mat_a,
            uv_bright_a,
            uv_dark_a,
            uv_dark_limit_a,
            uv_mat_b,
            uv_bright_b,
            uv_dark_b,
            uv_dark_limit_b,
        }
    }
}

/// Fast 16-bit register-only BT.709 half-plane check proving `current` lies strictly within `1/5`
/// of every BT.709 saturated red.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "inline post-red skip avoids cold function calls on warm non-red pixels"
)]
fn bt709_safe_16(s16: u32, g16: u32, b16: u32, cur_gt_gb: bool) -> bool {
    let r128 = s16 << 7;
    cur_gt_gb
        && s16 > 0
        && r128 >= 257 * g16 + 72 * b16
        && r128 >= 206 * g16 + 122 * b16
        && r128 >= 120 * g16 + 186 * b16
}

/// Fast branchless packed-21-bit `(u, v, d)` BT.709 CIE 1976 distance check against the
/// 5+4-bit extreme stored in `q` (`0x4000..0x7FFF`), replacing 9 multiplies with 3 table adds.
/// Worst-case combined error when `d >= 1024` is `<= 0.0102`; `193/1024 = 0.1885`,
/// `216/1024 = 0.2109`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::similar_names,
    reason = "inline branchless packed-UVD post-red check replaces 9 multiplies with 3 table adds"
)]
fn fast_uv_packed_bt709_check(
    uvd_bt709: &[[u64; 256]; 3],
    q: u16,
    table: &[u32; 256],
    current: [u8; 3],
) -> Option<bool> {
    let packed = uvd_bt709[0][usize::from(current[0])]
        + uvd_bt709[1][usize::from(current[1])]
        + uvd_bt709[2][usize::from(current[2])];
    let d_raw = packed >> 42;
    let (u, v, d) = if d_raw >= 1024 {
        (packed & 0x1F_FFFF, (packed >> 21) & 0x1F_FFFF, d_raw)
    } else {
        let [u32_, v32_, d32_] = bt709_uvd32(table, current);
        if d32_ == 0 {
            return None;
        }
        (u64::from(u32_), u64::from(v32_), u64::from(d32_))
    };
    let u_mid = 260 + 8 * u64::from((q >> 4) & 0x1F);
    let v_mid = 444 + 8 * u64::from(q & 0x0F);
    let du = (u << 10).abs_diff(u_mid * d);
    let dv = (v << 10).abs_diff(v_mid * d);
    let dist2 = du * du + dv * dv;
    let lim_lo = 193 * d;
    if dist2 < lim_lo * lim_lo {
        Some(true)
    } else {
        let lim_hi = 216 * d;
        if dist2 >= lim_hi * lim_hi {
            Some(false)
        } else {
            None
        }
    }
}

/// Outlined turning-point update for a non-red pixel already proven within 1/5 of the
/// quantized saturated-red `cold.extreme` UV bucket (skips redundant chromaticity checks).
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "outlined cold extreme-UV turning check to keep share_pair hot loop register-clean"
)]
fn share_pair_extreme_uv_update_turning(
    band: &mut ShareBand<'_>,
    i: usize,
    number: FrameNumber,
    prior: [u8; 3],
    current: [u8; 3],
    raw_ratio: u16,
    q_ratio: u16,
    bt709_safe: bool,
    was_red: bool,
) -> bool {
    if was_red && prior == band.cold[i].extreme {
        band.cold[i].extreme_frame = number - 1;
    }
    let h = band.hot[i];
    let base_p = h.phase & PHASE_VALUE_MASK;
    let safe_bit = if bt709_safe {
        PHASE_TURNING_SAFE_RED_BIT
    } else {
        0
    };
    let uv_bits = q_ratio & 0x01FF;
    if base_p == PHASE_AFTER_RISING {
        band.hot[i].turning = current;
        band.origins[i] = number;
        band.hot[i].phase = PHASE_AFTER_RISING_COUNTERED | safe_bit;
        let new_q5 = encode_q5(band.hot[i], band.table);
        let wt = if new_q5 < 31 {
            SHARE_WAS_TURNING_BIT
        } else {
            0
        };
        let new_r = SHARE_EXTREME_UV_BIT | (new_q5 << 9) | uv_bits | wt;
        band.min_ratio[i] = new_r;
        return new_r != raw_ratio;
    }
    if current == h.turning {
        band.hot[i].phase = base_p | safe_bit;
        band.origins[i] = number;
        let q5 = (q_ratio >> 9) & 0x1F;
        if q5 < 31 && raw_ratio == q_ratio {
            band.min_ratio[i] = q_ratio | SHARE_WAS_TURNING_BIT;
            return true;
        }
        return false;
    }
    let [tr, tg, tb] = light_8(band.table, h.turning);
    let sr = u64::from(band.table[usize::from(current[0])]);
    let ob = u64::from(band.table[usize::from(current[1])])
        + u64::from(band.table[usize::from(current[2])]);
    let better = sr * (tg + tb) <= tr * ob;
    if better {
        band.hot[i].turning = current;
        band.hot[i].phase = base_p | safe_bit;
        band.origins[i] = number;
        let new_q5 = encode_q5(band.hot[i], band.table);
        let wt = if new_q5 < 31 {
            SHARE_WAS_TURNING_BIT
        } else {
            0
        };
        let new_r = SHARE_EXTREME_UV_BIT | (new_q5 << 9) | uv_bits | wt;
        band.min_ratio[i] = new_r;
        new_r != raw_ratio
    } else {
        if prior == h.turning {
            band.origins[i] = number - 1;
        }
        if raw_ratio == q_ratio {
            false
        } else {
            band.min_ratio[i] = q_ratio;
            true
        }
    }
}

/// Outlined exact-chromaticity fallback when `fast_uv16_bt709_check` is inconclusive (or
/// primaries are not BT.709). Returns `(handled, emitted, ratio_dirty)`.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "outlined exact quantized-UV check keeps share_pair hot loop register-clean"
)]
fn share_pair_extreme_uv_exact(
    band: &mut ShareBand<'_>,
    i: usize,
    number: FrameNumber,
    prior: [u8; 3],
    current: [u8; 3],
    raw_ratio: u16,
    q_ratio: u16,
    uvd: &[[u64; 3]; 3],
    was_red: bool,
) -> (bool, bool, bool) {
    match classify_fifth_of_quantized_uv(reduce_chroma8(band.table, uvd, current), q_ratio) {
        Some(true) => {
            let d = share_pair_extreme_uv_update_turning(
                band, i, number, prior, current, raw_ratio, q_ratio, false, was_red,
            );
            (true, false, d)
        }
        Some(false) => {
            let cold = &mut band.cold[i];
            if was_red && prior == cold.extreme {
                cold.extreme_frame = number - 1;
            }
            band.hot[i].turning = cold.extreme;
            band.origins[i] = cold.extreme_frame;
            cold.extreme = current;
            cold.extreme_frame = number;
            band.hot[i].phase = PHASE_AFTER_FALLING;
            band.emit_transition(i, Direction::Falling);
            band.min_ratio[i] = SHARE_RATIO_SENTINEL;
            (true, true, true)
        }
        None => (false, false, false),
    }
}

/// Visit changed RGB values once. If neither detector has seen red yet,
/// both need only the order of two red shares, each under its own transfer table.
pub(crate) fn share_pair(
    number: FrameNumber,
    before: &[[u8; 3]],
    now: &[[u8; 3]],
    changed_mask: Option<&[u64]>,
    a: &mut ShareBand<'_>,
    b: &mut ShareBand<'_>,
) -> (bool, bool) {
    let tables = SharePairTables::new(
        a.table,
        b.table,
        a.photometer,
        b.photometer,
        a.distance,
        b.distance,
        b.photometer.red_is_subset_of(a.photometer),
    );
    let mut cache_a = BeyondCache::new();
    let mut cache_b = BeyondCache::new();
    share_pair_with_tables(
        number,
        before,
        now,
        changed_mask,
        a,
        b,
        &tables,
        &mut cache_a,
        &mut cache_b,
    )
}

#[inline]
fn pack_bool_64(flags: &[bool; 64]) -> u64 {
    let mut bytes = [0_u8; 64];
    for (b, &f) in bytes.iter_mut().zip(flags) {
        *b = u8::from(f);
    }
    pack_flags_64(&bytes, 64)
}

#[inline]
fn pack_msb_u16_64(vals: &[u16; 64]) -> u64 {
    let mut flags = [0_u8; 64];
    for (f, &v) in flags.iter_mut().zip(vals) {
        *f = u8::from(v >= SHARE_WAS_TURNING_BIT);
    }
    pack_flags_64(&flags, 64)
}

/// Incremental per-block summary of `(block_max_ratio, block_dark_mask, block_uv_mask)`.
/// Avoids 64-pixel `compute_block_ratio_summary` rescans on `WAS_TURNING` clears, `UV -> UV`
/// updates, and non-max `min_ratio` writes.
#[derive(Clone, Copy)]
struct BlockMeta {
    bmr: u16,
    dm: u64,
    um: u64,
    changed: bool,
    bmr_rescan: bool,
    full_rescan: bool,
}

impl BlockMeta {
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        clippy::similar_names,
        reason = "O(1) incremental block_max_ratio/dark_mask/uv_mask updater"
    )]
    fn update(&mut self, old_v: u16, new_v: u16, bit: u64) {
        if old_v == new_v {
            return;
        }
        let old_q = old_v & !SHARE_WAS_TURNING_BIT;
        let new_q = new_v & !SHARE_WAS_TURNING_BIT;
        let new_dark = new_v == SHARE_DARK;
        let new_uv = new_q >= SHARE_EXTREME_UV_BIT && !new_dark;
        let old_dm = self.dm;
        let old_um = self.um;
        if new_dark {
            self.dm |= bit;
            self.um &= !bit;
        } else if new_uv {
            self.dm &= !bit;
            self.um |= bit;
        } else {
            self.dm &= !bit;
            self.um &= !bit;
        }
        if self.dm != old_dm || self.um != old_um {
            self.changed = true;
        }
        let cur_max_q = self.bmr & !SHARE_WAS_TURNING_BIT;
        let old_in_bmr = old_q < SHARE_EXTREME_UV_BIT;
        let new_in_bmr = new_q < SHARE_EXTREME_UV_BIT;
        if new_in_bmr {
            let new_bmr = cur_max_q.max(new_q)
                | (self.bmr & SHARE_WAS_TURNING_BIT)
                | (new_v & SHARE_WAS_TURNING_BIT);
            if new_bmr != self.bmr {
                self.bmr = new_bmr;
                self.changed = true;
            }
        }
        if old_in_bmr && old_q == cur_max_q && (!new_in_bmr || new_q < old_q) {
            self.bmr_rescan = true;
            self.changed = true;
        }
    }
}

#[inline]
fn recompute_bmr_only(vals: &[u16; 64]) -> u16 {
    let mut max_q = 0_u16;
    let mut any_wt = 0_u16;
    for &v in vals {
        let q_raw = v & !SHARE_WAS_TURNING_BIT;
        if q_raw < SHARE_EXTREME_UV_BIT {
            max_q = max_q.max(q_raw);
            any_wt |= v & SHARE_WAS_TURNING_BIT;
        }
    }
    max_q | any_wt
}

/// Pure-SSE2 LUT-free filter for `bmr_q == 2048` blocks: passes every pixel with
/// `r >= strict_r && r > g && r > b`.
#[inline(never)]
#[expect(
    clippy::needless_bitwise_bool,
    reason = "branchless bitwise logic preserves SSE2 auto-vectorization"
)]
fn eval_gt_gb_strict(seen64: &[[u8; 3]; 64], mask: u64, strict_r: u8) -> u64 {
    if is_dense_u64(mask) {
        let mut fail = [0_u8; 64];
        let mut any_fail = 0_u8;
        for k in 0..64 {
            let [r, g, b] = seen64[k];
            let f = u8::from(!((r >= strict_r) & (r > g) & (r > b)));
            fail[k] = f;
            any_fail |= f;
        }
        if any_fail == 0 {
            0
        } else {
            mask & pack_flags_64(&fail, 64)
        }
    } else {
        let mut rem = mask;
        let mut kept = 0_u64;
        while rem != 0 {
            let k = rem.trailing_zeros() as usize;
            rem &= rem - 1;
            let [r, g, b] = seen64[k];
            if !((r >= strict_r) & (r > g) & (r > b)) {
                kept |= 1_u64 << k;
            }
        }
        kept
    }
}

#[inline(never)]
fn compute_block_ratio_summary(vals: &[u16]) -> (u16, u64, u64) {
    let mut max_q = 0_u16;
    let mut any_wt = 0_u16;
    let mut dark_flags = [0_u8; 64];
    let mut uv_flags = [0_u8; 64];
    let mut any_dark = 0_u8;
    let mut any_uv = 0_u8;
    for ((df, uf), &v) in dark_flags.iter_mut().zip(uv_flags.iter_mut()).zip(vals) {
        let is_dark = v == SHARE_DARK;
        let q_raw = v & !SHARE_WAS_TURNING_BIT;
        let is_uv = q_raw >= SHARE_EXTREME_UV_BIT && !is_dark;
        let d = u8::from(is_dark);
        let u = u8::from(is_uv);
        *df = d;
        *uf = u;
        any_dark |= d;
        any_uv |= u;
        if q_raw < SHARE_EXTREME_UV_BIT {
            max_q = max_q.max(q_raw);
            any_wt |= v & SHARE_WAS_TURNING_BIT;
        }
    }
    let dark_mask = if any_dark != 0 {
        pack_flags_64(&dark_flags, vals.len())
    } else {
        0
    };
    let uv_mask = if any_uv != 0 {
        pack_flags_64(&uv_flags, vals.len())
    } else {
        0
    };
    (max_q | any_wt, dark_mask, uv_mask)
}

#[inline(never)]
fn eval_still_dark(seen: &[[u8; 3]; 64], mask: u64, min_u8: u8) -> u64 {
    if min_u8 == 0 {
        return 0;
    }
    let t1 = mask & mask.wrapping_sub(1);
    let t2 = t1 & t1.wrapping_sub(1);
    let t3 = t2 & t2.wrapping_sub(1);
    if (t3 & t3.wrapping_sub(1)) == 0 {
        let mut rem = mask;
        let mut out = 0_u64;
        while rem != 0 {
            let k = rem.trailing_zeros() as usize;
            rem &= rem - 1;
            let c = seen[k];
            if c[0] < min_u8 && c[1] < min_u8 && c[2] < min_u8 {
                out |= 1_u64 << k;
            }
        }
        return out;
    }
    let mut flags = [0_u8; 64];
    let mut any = 0_u8;
    for (flag, c) in flags.iter_mut().zip(seen) {
        let d = u8::from(c[0].max(c[1]).max(c[2]) < min_u8);
        *flag = d;
        any |= d;
    }
    if any != 0 {
        mask & pack_flags_64(&flags, 64)
    } else {
        0
    }
}

/// Outlined slow path for rare non-red pixels that need `ShareBand` method calls
/// (`emit_transition`, `extreme_uv_update_turning`, `extreme_uv_exact`, `AFTER_FALLING_COUNTERED`,
/// or `share_pair_slow_one`), keeping [`share_pair_todo_nonred`] bounds-check-free and compact.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "outlined slow non-red handler keeps share_pair_todo_nonred zero-bounds-check"
)]
fn share_pair_todo_nonred_slow(
    band: &mut ShareBand<'_>,
    base: usize,
    mut slow_mask: u64,
    shown: &[[u8; 3]; 64],
    seen: &[[u8; 3]; 64],
    number: FrameNumber,
    min_nz: usize,
    uvd: &[[u64; 3]; 3],
    fifth: bool,
    bt709: bool,
    flat_low: u8,
    clamped_red_uv: &[u16; 256],
    cache: &mut BeyondCache,
    meta: &mut BlockMeta,
) -> bool {
    let mut any = false;
    let red_prev_mask = band.red_block_prev(base >> 6);
    while slow_mask != 0 {
        let offset = slow_mask.trailing_zeros() as usize;
        slow_mask &= slow_mask - 1;
        let bit = 1_u64 << offset;
        let i = base + offset;
        let current = seen[offset];
        let r = current[0];
        let g = current[1];
        let bl = current[2];
        let ra = band.min_ratio[i];
        let qa = ra & !SHARE_WAS_TURNING_BIT;
        let mut handled_inline = false;
        if (SHARE_EXTREME_UV_BIT..SHARE_BMR_UNINIT).contains(&qa)
            && band.hot[i].phase != PHASE_AFTER_FALLING_COUNTERED
        {
            let was_red = ((red_prev_mask >> offset) & 1) != 0;
            let (handled, em, _d) = share_pair_extreme_uv_exact(
                band,
                i,
                number,
                shown[offset],
                current,
                ra,
                qa,
                uvd,
                was_red,
            );
            if handled {
                any |= em;
                handled_inline = true;
            }
        } else if band.hot[i].phase == PHASE_AFTER_FALLING_COUNTERED {
            let prior = shown[offset];
            let ext = band.cold[i].extreme;
            let turn = band.hot[i].turning;
            let s_r = u64::from(band.table[usize::from(r)]);
            let s_o =
                u64::from(band.table[usize::from(g)]) + u64::from(band.table[usize::from(bl)]);
            let [er, eg, eb] = light_8(band.table, ext);
            if s_r * (eg + eb) <= er * s_o {
                if prior == turn {
                    band.origins[i] = number - 1;
                }
                band.cold[i].extreme = current;
                band.cold[i].extreme_frame = number;
                band.hot[i].phase = PHASE_AFTER_FALLING;
                if ra != SHARE_RATIO_SENTINEL {
                    band.min_ratio[i] = SHARE_RATIO_SENTINEL;
                }
                handled_inline = true;
            } else {
                let [tr, tg, tb] = light_8(band.table, turn);
                let turn_is_red = tr > 0 && tr >= 4 * (tg + tb);
                let mut far_handled = !turn_is_red;
                let mut fell = false;
                if turn_is_red
                    && fifth
                    && bt709
                    && band.table[255] < (1_u32 << 24)
                    && let Some((far, _)) = bt709_fifth_fast_pair(band.table, turn, current)
                {
                    far_handled = true;
                    fell = far;
                }
                if far_handled {
                    if prior == ext {
                        band.cold[i].extreme_frame = number - 1;
                    }
                    if prior == turn {
                        band.origins[i] = number - 1;
                    }
                    if fell {
                        band.cold[i].continuous_from = band.origins[i];
                        band.cold[i].extreme = current;
                        band.cold[i].extreme_frame = number;
                        band.hot[i].phase = PHASE_AFTER_FALLING;
                        band.emit_transition(i, Direction::Falling);
                        any = true;
                    } else if s_r * (tg + tb) >= tr * s_o {
                        band.hot[i].turning = current;
                        band.origins[i] = number;
                    }
                    if fell && ra != SHARE_RATIO_SENTINEL {
                        band.min_ratio[i] = SHARE_RATIO_SENTINEL;
                    }
                    handled_inline = true;
                }
            }
        }
        if !handled_inline {
            any |= share_pair_slow_one(
                band,
                i,
                number,
                shown[offset],
                current,
                false,
                ra,
                min_nz,
                uvd,
                fifth,
                bt709,
                flat_low,
                clamped_red_uv,
                cache,
            );
        }
        let new_ra = band.min_ratio[i];
        if new_ra != ra {
            meta.update(ra, new_ra, bit);
        }
    }
    any
}

/// Outlined handler for non-red changed pixels in a 64-pixel block that failed the fast idle
/// ratio proof (`PHASE_DARK`, post-red `EXTREME_UV`, or genuine new turning minima).
/// Pre-slices all 4 per-pixel band arrays to `&mut [T; 64]` once for zero per-pixel bounds checks,
/// handles `EXTREME_UV` (including `was_red`, `q5 == 31`, turning updates, and batched `fall_w`
/// emissions) in a single pass, and updates `meta` incrementally without 64-pixel rescans.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "outlined single-pass non-red handler keeps share_pair_with_tables compact and zero-bounds-check"
)]
fn share_pair_todo_nonred(
    band: &mut ShareBand<'_>,
    base: usize,
    mut todo_mask: u64,
    shown: &[[u8; 3]; 64],
    seen: &[[u8; 3]; 64],
    number: FrameNumber,
    min_nz: usize,
    min_u8: u8,
    strict: u8,
    lo32: &[u32; 256],
    hi32: &[u32; 256],
    uvd_bt709: &[[u64; 256]; 3],
    safe_uv_gb: &[u8; 256],
    uvd: &[[u64; 3]; 3],
    fifth: bool,
    bt709: bool,
    flat_low: u8,
    clamped_red_uv: &[u16; 256],
    cache: &mut BeyondCache,
    meta: &mut BlockMeta,
) -> bool {
    let mut fall_w = 0_u64;
    let mut slow_mask = 0_u64;
    let red_prev_mask = band.red_block_prev(base >> 6);
    {
        let table = band.table;
        let mr_blk: &mut [u16; 64] = (&mut band.min_ratio[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let hot_blk: &mut [HotShare8; 64] = (&mut band.hot[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let orig_blk: &mut [FrameNumber; 64] = (&mut band.origins[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let cold_blk: &mut [ColdShare8; 64] = (&mut band.cold[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        while todo_mask != 0 {
            let offset = todo_mask.trailing_zeros() as usize;
            todo_mask &= todo_mask - 1;
            let bit = 1_u64 << offset;
            let current = seen[offset];
            let r = current[0];
            let g = current[1];
            let bl = current[2];
            let ra = mr_blk[offset];
            let qa = ra & !SHARE_WAS_TURNING_BIT;
            // 1. ALL dark pixels (already dark OR non-dark -> dark reset) handled inline.
            if r < min_u8 && g < min_u8 && bl < min_u8 {
                if hot_blk[offset].phase != PHASE_DARK {
                    hot_blk[offset] = HotShare8::default();
                    orig_blk[offset] = 0;
                    cold_blk[offset] = ColdShare8 {
                        continuous_from: number,
                        ..ColdShare8::default()
                    };
                }
                if ra != SHARE_DARK {
                    mr_blk[offset] = SHARE_DARK;
                    meta.update(ra, SHARE_DARK, bit);
                }
                continue;
            }
            // 2. Idle non-red phases (`qa < SHARE_EXTREME_UV_BIT`): zero-red, exact grey, or exact ratio.
            if qa < SHARE_EXTREME_UV_BIT {
                if r < min_u8 {
                    hot_blk[offset].turning = current;
                    orig_blk[offset] = number;
                    hot_blk[offset].phase = (hot_blk[offset].phase & 8) | PHASE_BEFORE_ZERO_RED;
                    if ra != SHARE_WAS_TURNING_BIT {
                        mr_blk[offset] = SHARE_WAS_TURNING_BIT;
                        meta.update(ra, SHARE_WAS_TURNING_BIT, bit);
                    }
                    continue;
                }
                if qa != 0 {
                    // Hoist exact grey / Ofcom clamped-black (`qa == 2048`) ABOVE `table` loads.
                    if qa == 2048
                        && ((r == g && g == bl)
                            || (min_u8 == 0 && r < strict && g < strict && bl < strict))
                    {
                        let t = hot_blk[offset].turning;
                        if (t[0] == t[1] && t[1] == t[2])
                            || (min_u8 == 0 && t[0] < strict && t[1] < strict && t[2] < strict)
                        {
                            hot_blk[offset].turning = current;
                            orig_blk[offset] = number;
                            let target = 2048 | SHARE_WAS_TURNING_BIT;
                            if ra != target {
                                mr_blk[offset] = target;
                                meta.update(ra, target, bit);
                            }
                            continue;
                        }
                    }
                    let s_r = u64::from(table[usize::from(r)]);
                    let s_o = u64::from(table[usize::from(g)]) + u64::from(table[usize::from(bl)]);
                    if (s_r << 12) > u64::from(qa) * s_o {
                        if ra != qa {
                            orig_blk[offset] = number - 1;
                            mr_blk[offset] = qa;
                            meta.update(ra, qa, bit);
                        }
                        continue;
                    }
                    let first_turning = hot_blk[offset].turning;
                    if current == first_turning {
                        orig_blk[offset] = number;
                        let target = qa | SHARE_WAS_TURNING_BIT;
                        if ra != target {
                            mr_blk[offset] = target;
                            meta.update(ra, target, bit);
                        }
                        continue;
                    }
                    let [tr, tg, tb] = light_8(table, first_turning);
                    if s_r * (tg + tb) <= tr * s_o {
                        hot_blk[offset].turning = current;
                        orig_blk[offset] = number;
                        let q_base = if r == g && g == bl {
                            2048
                        } else {
                            ratio_upper_bound_4096(s_r, s_o)
                        };
                        let q_new = if q_base < SHARE_EXTREME_UV_BIT {
                            q_base | SHARE_WAS_TURNING_BIT
                        } else {
                            SHARE_RATIO_SENTINEL
                        };
                        if ra != q_new {
                            mr_blk[offset] = q_new;
                            meta.update(ra, q_new, bit);
                        }
                    } else {
                        if shown[offset] == first_turning {
                            orig_blk[offset] = number - 1;
                        }
                        if ra != qa {
                            mr_blk[offset] = qa;
                            meta.update(ra, qa, bit);
                        }
                    }
                    continue;
                }
            } else if qa < SHARE_BMR_UNINIT {
                // 3. Single-pass post-red `EXTREME_UV` handler using branchless packed 21-bit
                // `(u, v, d)` LUTs (hoisting `bt709_safe_16` out of the hot path and resolving
                // ambiguous `None` inline via `bt709_fifth_fast_pair` to bypass `slow_mask`).
                if bt709 {
                    let was_red = ((red_prev_mask >> offset) & 1) != 0;
                    let uv_bits = qa & 0x01FF;
                    let uv_excl = safe_uv_gb[usize::from(r)];
                    let (mut uv_res, mut safe_opt) = if g < uv_excl && bl < uv_excl {
                        (Some(true), Some(true))
                    } else {
                        (
                            fast_uv_packed_bt709_check(uvd_bt709, qa, table, current),
                            None,
                        )
                    };
                    if uv_res.is_none() {
                        let cur_gt_gb = r > g && r > bl;
                        let s = cur_gt_gb
                            && bt709_safe_16(
                                lo32[usize::from(r)],
                                hi32[usize::from(g)],
                                hi32[usize::from(bl)],
                                true,
                            );
                        safe_opt = Some(s);
                        if s {
                            uv_res = Some(true);
                        } else if fifth && table[255] < (1_u32 << 24) {
                            let red_ref = if hot_blk[offset].phase == PHASE_AFTER_FALLING_COUNTERED
                            {
                                hot_blk[offset].turning
                            } else {
                                cold_blk[offset].extreme
                            };
                            if let Some((far, _)) = bt709_fifth_fast_pair(table, red_ref, current) {
                                uv_res = Some(!far);
                            }
                        }
                    }
                    match uv_res {
                        Some(true) => {
                            let q5 = usize::from((qa >> 9) & 0x1F);
                            #[expect(
                                clippy::needless_bitwise_bool,
                                reason = "collapse 4 short-circuit branches in EXTREME_UV fast-skip into 1 branch"
                            )]
                            let fast_noop = (r >= min_u8)
                                & !was_red
                                & (q5 < 31)
                                & ((q5 == 0)
                                    | ((lo32[usize::from(r)] << 6)
                                        > u32::from(Q5_THRESH[q5])
                                            * (hi32[usize::from(g)] + hi32[usize::from(bl)])));
                            if fast_noop {
                                if ra != qa {
                                    orig_blk[offset] = number - 1;
                                    mr_blk[offset] = qa;
                                }
                                continue;
                            }
                            let h = hot_blk[offset];
                            let base_p = h.phase & PHASE_VALUE_MASK;
                            if base_p == PHASE_AFTER_FALLING_COUNTERED {
                                if was_red && shown[offset] == h.turning {
                                    orig_blk[offset] = number - 1;
                                }
                                let [er, eg, eb] = light_8(table, cold_blk[offset].extreme);
                                let sr = u64::from(table[usize::from(r)]);
                                let ob = u64::from(table[usize::from(g)])
                                    + u64::from(table[usize::from(bl)]);
                                if sr * (eg + eb) <= er * ob {
                                    cold_blk[offset].extreme = current;
                                    cold_blk[offset].extreme_frame = number;
                                    hot_blk[offset].phase = PHASE_AFTER_FALLING;
                                    mr_blk[offset] = SHARE_RATIO_SENTINEL;
                                }
                                continue;
                            }
                            if was_red && shown[offset] == cold_blk[offset].extreme {
                                cold_blk[offset].extreme_frame = number - 1;
                            }
                            let safe = safe_opt.unwrap_or_else(|| {
                                r > g
                                    && r > bl
                                    && bt709_safe_16(
                                        lo32[usize::from(r)],
                                        hi32[usize::from(g)],
                                        hi32[usize::from(bl)],
                                        true,
                                    )
                            });
                            let safe_bit = if safe { PHASE_TURNING_SAFE_RED_BIT } else { 0 };
                            if base_p == PHASE_AFTER_RISING {
                                hot_blk[offset].turning = current;
                                orig_blk[offset] = number;
                                hot_blk[offset].phase = PHASE_AFTER_RISING_COUNTERED | safe_bit;
                                let new_q5 = encode_q5(hot_blk[offset], table);
                                let wt = if new_q5 < 31 {
                                    SHARE_WAS_TURNING_BIT
                                } else {
                                    0
                                };
                                mr_blk[offset] =
                                    SHARE_EXTREME_UV_BIT | (new_q5 << 9) | uv_bits | wt;
                            } else if current == h.turning {
                                hot_blk[offset].phase = base_p | safe_bit;
                                orig_blk[offset] = number;
                                if q5 < 31 && ra == qa {
                                    mr_blk[offset] = qa | SHARE_WAS_TURNING_BIT;
                                }
                            } else {
                                let [tr, tg, tb] = light_8(table, h.turning);
                                let sr = u64::from(table[usize::from(r)]);
                                let ob = u64::from(table[usize::from(g)])
                                    + u64::from(table[usize::from(bl)]);
                                if sr * (tg + tb) <= tr * ob {
                                    hot_blk[offset].turning = current;
                                    hot_blk[offset].phase = base_p | safe_bit;
                                    orig_blk[offset] = number;
                                    let new_q5 = encode_q5(hot_blk[offset], table);
                                    let wt = if new_q5 < 31 {
                                        SHARE_WAS_TURNING_BIT
                                    } else {
                                        0
                                    };
                                    mr_blk[offset] =
                                        SHARE_EXTREME_UV_BIT | (new_q5 << 9) | uv_bits | wt;
                                } else {
                                    if shown[offset] == h.turning {
                                        orig_blk[offset] = number - 1;
                                    }
                                    if ra != qa {
                                        mr_blk[offset] = qa;
                                    }
                                }
                            }
                            continue;
                        }
                        Some(false) => {
                            let cold = &mut cold_blk[offset];
                            if hot_blk[offset].phase == PHASE_AFTER_FALLING_COUNTERED {
                                let [er, eg, eb] = light_8(table, cold.extreme);
                                let sr = u64::from(table[usize::from(r)]);
                                let ob = u64::from(table[usize::from(g)])
                                    + u64::from(table[usize::from(bl)]);
                                if was_red && shown[offset] == hot_blk[offset].turning {
                                    orig_blk[offset] = number - 1;
                                }
                                if sr * (eg + eb) <= er * ob {
                                    cold.extreme = current;
                                    cold.extreme_frame = number;
                                    hot_blk[offset].phase = PHASE_AFTER_FALLING;
                                    mr_blk[offset] = SHARE_RATIO_SENTINEL;
                                } else {
                                    cold.continuous_from = orig_blk[offset];
                                    cold.extreme = current;
                                    cold.extreme_frame = number;
                                    hot_blk[offset].phase = PHASE_AFTER_FALLING;
                                    fall_w |= bit;
                                    mr_blk[offset] = SHARE_RATIO_SENTINEL;
                                }
                                continue;
                            }
                            if was_red && shown[offset] == cold.extreme {
                                cold.extreme_frame = number - 1;
                            }
                            hot_blk[offset].turning = cold.extreme;
                            orig_blk[offset] = cold.extreme_frame;
                            cold.extreme = current;
                            cold.extreme_frame = number;
                            hot_blk[offset].phase = PHASE_AFTER_FALLING;
                            fall_w |= bit;
                            mr_blk[offset] = SHARE_RATIO_SENTINEL;
                            continue;
                        }
                        None => {}
                    }
                }
            } else if qa == SHARE_DARK {
                // 4a. `PHASE_DARK` -> non-dark wake-up when `shown` was dark.
                let prev = shown[offset];
                if prev[0] < min_u8 && prev[1] < min_u8 && prev[2] < min_u8 {
                    hot_blk[offset].turning = current;
                    orig_blk[offset] = number;
                    cold_blk[offset].extreme = current;
                    cold_blk[offset].extreme_frame = number;
                    cold_blk[offset].continuous_from = number - 1;
                    let new_ra = if r < min_u8 {
                        hot_blk[offset].phase = PHASE_BEFORE_ZERO_RED;
                        SHARE_WAS_TURNING_BIT
                    } else {
                        hot_blk[offset].phase = PHASE_BEFORE_NOT_RED;
                        let q_base = if r == g && g == bl {
                            2048
                        } else {
                            let s_r = u64::from(table[usize::from(r)]);
                            let s_o = u64::from(table[usize::from(g)])
                                + u64::from(table[usize::from(bl)]);
                            ratio_upper_bound_4096(s_r, s_o)
                        };
                        if q_base < SHARE_EXTREME_UV_BIT {
                            q_base | SHARE_WAS_TURNING_BIT
                        } else {
                            SHARE_RATIO_SENTINEL
                        }
                    };
                    mr_blk[offset] = new_ra;
                    meta.update(ra, new_ra, bit);
                    continue;
                }
            } else if qa == SHARE_RATIO_SENTINEL && hot_blk[offset].phase == PHASE_AFTER_FALLING {
                // 4b. Inline `PHASE_AFTER_FALLING` folding on subsequent non-red frame.
                let turn = cold_blk[offset].extreme;
                hot_blk[offset].turning = turn;
                orig_blk[offset] = cold_blk[offset].extreme_frame;
                let new_ra = if turn[0] < min_u8 {
                    hot_blk[offset].phase = PHASE_FOLDED_FALL_BIT | PHASE_BEFORE_ZERO_RED;
                    if r < min_u8 {
                        hot_blk[offset].turning = current;
                        orig_blk[offset] = number;
                        SHARE_WAS_TURNING_BIT
                    } else {
                        if shown[offset] == turn {
                            orig_blk[offset] = number - 1;
                        }
                        0
                    }
                } else if r < min_u8 {
                    hot_blk[offset].turning = current;
                    orig_blk[offset] = number;
                    hot_blk[offset].phase = PHASE_FOLDED_FALL_BIT | PHASE_BEFORE_ZERO_RED;
                    SHARE_WAS_TURNING_BIT
                } else {
                    hot_blk[offset].phase = PHASE_FOLDED_FALL_BIT | PHASE_BEFORE_NOT_RED;
                    let s_r = u64::from(table[usize::from(r)]);
                    let s_o = u64::from(table[usize::from(g)]) + u64::from(table[usize::from(bl)]);
                    let [tr, tg, tb] = light_8(table, turn);
                    let to = tg + tb;
                    if s_r * to <= tr * s_o {
                        hot_blk[offset].turning = current;
                        orig_blk[offset] = number;
                        let q_base = if r == g && g == bl {
                            2048
                        } else {
                            ratio_upper_bound_4096(s_r, s_o)
                        };
                        if q_base < SHARE_EXTREME_UV_BIT {
                            q_base | SHARE_WAS_TURNING_BIT
                        } else {
                            SHARE_RATIO_SENTINEL
                        }
                    } else {
                        if shown[offset] == turn {
                            orig_blk[offset] = number - 1;
                        }
                        if turn[0] == turn[1] && turn[1] == turn[2] {
                            2048
                        } else {
                            ratio_upper_bound_4096(tr, to)
                        }
                    }
                };
                mr_blk[offset] = new_ra;
                meta.update(ra, new_ra, bit);
                continue;
            }
            slow_mask |= bit;
        }
    }
    let mut any = false;
    if fall_w != 0 {
        any = true;
        if let Some(fall) = band.fall.as_deref_mut() {
            fall[base >> 6] |= fall_w;
        } else {
            let mut m = fall_w;
            while m != 0 {
                let k = m.trailing_zeros() as usize;
                m &= m - 1;
                band.transitions[base + k] = Some(Direction::Falling);
            }
        }
    }
    if slow_mask != 0 {
        any |= share_pair_todo_nonred_slow(
            band,
            base,
            slow_mask,
            shown,
            seen,
            number,
            min_nz,
            uvd,
            fifth,
            bt709,
            flat_low,
            clamped_red_uv,
            cache,
            meta,
        );
    }
    any
}

/// Outlined red-only handler for a single detector (`red_a` or `red_b`) replacing the dual
/// `share_pair_block_general`, so `b` stays on its 1-LUT fast path for all `red_a && !red_b` pixels.
/// Updates `meta` incrementally without 64-pixel rescans on `try_red_jitter_fast`.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "outlined single-detector saturated-red handler keeps share_pair_with_tables lean"
)]
fn share_pair_red_one(
    band: &mut ShareBand<'_>,
    base: usize,
    mut red_mask: u64,
    shown: &[[u8; 3]; 64],
    seen: &[[u8; 3]; 64],
    number: FrameNumber,
    min_nz: usize,
    min_u8: u8,
    uvd: &[[u64; 3]; 3],
    fifth: bool,
    bt709: bool,
    flat_low: u8,
    clamped_red_uv: &[u16; 256],
    q_far_excl: &[u16; 256],
    cache: &mut BeyondCache,
    meta: &mut BlockMeta,
) -> bool {
    let mut any = false;
    let mut rise_w = 0_u64;
    let mut slow_mask = 0_u64;
    {
        let hot_blk: &mut [HotShare8; 64] = (&mut band.hot[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let cold_blk: &mut [ColdShare8; 64] = (&mut band.cold[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let orig_blk: &mut [FrameNumber; 64] = (&mut band.origins[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let mr_blk: &mut [u16; 64] = (&mut band.min_ratio[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let table = band.table;
        while red_mask != 0 {
            let offset = red_mask.trailing_zeros() as usize;
            red_mask &= red_mask - 1;
            let old_ra = mr_blk[offset];
            let (handled, _d, em) = try_red_jitter_fast(
                &mut hot_blk[offset],
                &mut cold_blk[offset],
                &mut orig_blk[offset],
                &mut mr_blk[offset],
                table,
                number,
                shown[offset],
                seen[offset],
                min_u8,
                flat_low,
                clamped_red_uv,
                q_far_excl,
                fifth,
                bt709,
            );
            if handled {
                let new_ra = mr_blk[offset];
                if new_ra != old_ra {
                    meta.update(old_ra, new_ra, 1_u64 << offset);
                }
                if em {
                    rise_w |= 1_u64 << offset;
                }
            } else {
                slow_mask |= 1_u64 << offset;
            }
        }
    }
    if rise_w != 0 {
        any = true;
        if let Some(rise) = band.rise.as_deref_mut() {
            rise[base >> 6] |= rise_w;
        } else {
            let mut m = rise_w;
            while m != 0 {
                let k = m.trailing_zeros() as usize;
                m &= m - 1;
                band.transitions[base + k] = Some(Direction::Rising);
            }
        }
    }
    if slow_mask != 0 {
        meta.full_rescan = true;
        meta.changed = true;
        while slow_mask != 0 {
            let offset = slow_mask.trailing_zeros() as usize;
            slow_mask &= slow_mask - 1;
            let i = base + offset;
            let ra = band.min_ratio[i];
            any |= share_pair_slow_one(
                band,
                i,
                number,
                shown[offset],
                seen[offset],
                true,
                ra,
                min_nz,
                uvd,
                fifth,
                bt709,
                flat_low,
                clamped_red_uv,
                cache,
            );
        }
    }
    any
}

#[inline(never)]
#[expect(
    clippy::needless_bitwise_bool,
    reason = "branchless bitwise logic preserves SSE2 auto-vectorization"
)]
fn eval_safe_gb(seen64: &[[u8; 3]; 64], mask: u64, min_r: u8, safe_gb: &[u8; 256]) -> u64 {
    let mut kept = 0_u64;
    for q in 0..4 {
        let shift = q * 16;
        let qm = ((mask >> shift) & 0xFFFF) as u32;
        if qm == 0 {
            continue;
        }
        let base = shift;
        if qm.count_ones() <= 6 {
            let mut rem = qm;
            let mut q_kept = 0_u32;
            while rem != 0 {
                let off = rem.trailing_zeros() as usize;
                rem &= rem - 1;
                let cur = seen64[base + off];
                let r = cur[0];
                let lim = safe_gb[usize::from(r)];
                if !((r >= min_r) & (cur[1] <= lim) & (cur[2] <= lim)) {
                    q_kept |= 1_u32 << off;
                }
            }
            kept |= u64::from(q_kept) << shift;
        } else {
            let mut q_fail = 0_u32;
            for off in 0..16 {
                let cur = seen64[base + off];
                let r = cur[0];
                let lim = safe_gb[usize::from(r)];
                q_fail |= u32::from(!((r >= min_r) & (cur[1] <= lim) & (cur[2] <= lim))) << off;
            }
            kept |= u64::from(q_fail & qm) << shift;
        }
    }
    kept
}

#[inline(never)]
fn eval_min_r_only(seen64: &[[u8; 3]; 64], mask: u64, min_r: u8) -> u64 {
    if min_r == 0 {
        return 0;
    }
    if is_dense_u64(mask) {
        let mut out = 0_u64;
        for (k, &[r, _, _]) in seen64.iter().enumerate() {
            out |= u64::from(r < min_r) << k;
        }
        mask & out
    } else {
        let mut rem = mask;
        let mut kept = 0_u64;
        while rem != 0 {
            let k = rem.trailing_zeros() as usize;
            rem &= rem - 1;
            if seen64[k][0] < min_r {
                kept |= 1_u64 << k;
            }
        }
        kept
    }
}

#[inline(never)]
fn clear_was_turning_block(
    band: &mut ShareBand<'_>,
    base: usize,
    pass_mask: u64,
    number: FrameNumber,
    meta: &mut BlockMeta,
) {
    let r64: &[u16; 64] = band.min_ratio[base..base + 64]
        .try_into()
        .expect("64-pixel block");
    let msb_all = pack_msb_u16_64(r64);
    let mut clr = pass_mask & msb_all;
    if clr == 0 {
        if (msb_all & !meta.dm & !meta.um) == 0 && (meta.bmr & SHARE_WAS_TURNING_BIT) != 0 {
            meta.bmr &= !SHARE_WAS_TURNING_BIT;
            meta.changed = true;
        }
        return;
    }
    let cleared = clr;
    let mr_blk: &mut [u16; 64] = (&mut band.min_ratio[base..base + 64])
        .try_into()
        .expect("64-pixel block");
    let orig_blk: &mut [FrameNumber; 64] = (&mut band.origins[base..base + 64])
        .try_into()
        .expect("64-pixel block");
    while clr != 0 {
        let k = clr.trailing_zeros() as usize;
        clr &= clr - 1;
        orig_blk[k] = number - 1;
        mr_blk[k] &= !SHARE_WAS_TURNING_BIT;
    }
    if ((msb_all & !cleared) & !meta.dm & !meta.um) == 0 && (meta.bmr & SHARE_WAS_TURNING_BIT) != 0
    {
        meta.bmr &= !SHARE_WAS_TURNING_BIT;
        meta.changed = true;
    }
}

/// Single-detector non-red 4-wide `u32` SSE2 ratio filter. On dark/shadow blocks
/// (`max(r,g,b) < dark_exact_limit`), uses exact unshifted `(band.table, band.table)` with zero
/// quantization false positives while keeping identical 4-wide `u32` SSE2 vectorization.
/// Returns `todo_mask` (`bmr_q`/`dm`/`um` are invariant under `WAS_TURNING` clears).
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::needless_bitwise_bool,
    reason = "single-detector 4-wide SSE2 ratio filter uses branchless bitwise logic to preserve auto-vectorization"
)]
fn filter_nonred_one(
    band: &mut ShareBand<'_>,
    base: usize,
    seen64: &[[u8; 3]; 64],
    mut mask: u64,
    min_u8: u8,
    strict: u8,
    lo32: &[u32; 256],
    hi32: &[u32; 256],
    dark_exact_limit: u16,
    max_rgb_opt: Option<u8>,
    number: FrameNumber,
) -> u64 {
    if is_dense_u64(mask) {
        let max_rgb = max_rgb_opt.unwrap_or_else(|| {
            let mut m = 0_u8;
            for &c in seen64.as_flattened() {
                m = m.max(c);
            }
            m
        });
        let (lo_use, hi_use) = if u16::from(max_rgb) < dark_exact_limit {
            (band.table, band.table)
        } else {
            (lo32, hi32)
        };
        let r64: &[u16; 64] = band.min_ratio[base..base + 64]
            .try_into()
            .expect("64-pixel block");
        let mut todo = [0_u8; 64];
        let mut wt = [0_u8; 64];
        let mut any_todo = 0_u8;
        let mut any_wt = 0_u8;
        for k in 0..64 {
            let cur = seen64[k];
            let r = cur[0];
            let g = cur[1];
            let bl = cur[2];
            let raw = r64[k];
            let q = raw & !SHARE_WAS_TURNING_BIT;
            let q_mul = u32::from(q & 0x3FFF);
            let sr = lo_use[usize::from(r)];
            let o = hi_use[usize::from(g)] + hi_use[usize::from(bl)];
            let cur_ge_gb = (r >= g) & (r >= bl);
            let cur_gt_gb = cur_ge_gb & ((r > g) | (r > bl));
            let thresh = 2048 + u16::from(cur_gt_gb & (r >= strict));
            let ok = (q < SHARE_EXTREME_UV_BIT)
                & ((((q == 0) | (cur_ge_gb & (q < thresh))) & (r >= min_u8))
                    | ((sr << 12) > q_mul * o));
            let n = u8::from(!ok);
            let w = u8::from(ok & (raw >= SHARE_WAS_TURNING_BIT));
            todo[k] = n;
            wt[k] = w;
            any_todo |= n;
            any_wt |= w;
        }
        if any_wt != 0 {
            let mut clr = mask & pack_flags_64(&wt, 64);
            if clr != 0 {
                let mr_blk: &mut [u16; 64] = (&mut band.min_ratio[base..base + 64])
                    .try_into()
                    .expect("64-pixel block");
                let orig_blk: &mut [FrameNumber; 64] = (&mut band.origins[base..base + 64])
                    .try_into()
                    .expect("64-pixel block");
                while clr != 0 {
                    let k = clr.trailing_zeros() as usize;
                    clr &= clr - 1;
                    orig_blk[k] = number - 1;
                    mr_blk[k] &= !SHARE_WAS_TURNING_BIT;
                }
            }
        }
        if any_todo != 0 {
            mask & pack_flags_64(&todo, 64)
        } else {
            0
        }
    } else {
        let r_blk: &mut [u16; 64] = (&mut band.min_ratio[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let orig: &mut [FrameNumber; 64] = (&mut band.origins[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let mut m = 0_u64;
        while mask != 0 {
            let offset = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let cur = seen64[offset];
            let r = cur[0];
            let g = cur[1];
            let bl = cur[2];
            let raw = r_blk[offset];
            let q = raw & !SHARE_WAS_TURNING_BIT;
            let cur_ge_gb = r >= g && r >= bl;
            let cur_gt_gb = cur_ge_gb && (r > g || r > bl);
            let thresh = 2048 + u16::from(cur_gt_gb && r >= strict);
            let mut ok = r >= min_u8 && (q == 0 || (cur_ge_gb && q < thresh));
            if !ok && q != 0 && q < SHARE_EXTREME_UV_BIT && !(q == 2048 && r == g && g == bl) {
                let s_r = u64::from(band.table[usize::from(r)]);
                let s_o =
                    u64::from(band.table[usize::from(g)]) + u64::from(band.table[usize::from(bl)]);
                ok = (s_r << 12) > u64::from(q) * s_o;
            }
            if ok {
                if raw != q {
                    orig[offset] = number - 1;
                    r_blk[offset] = q;
                }
            } else {
                m |= 1_u64 << offset;
            }
        }
        m
    }
}

/// Fused dual-detector 16-bit ratio filter sharing a single `seen64` de-interleave and 3 packed
/// LUT loads (`lo16`/`hi16`, or exact unshifted `dark16` when `max_rgb < dark16_limit`) across
/// both `a` and `b`. Returns `(todo_a, todo_b)` (`bmr_q`/`dm`/`um` are invariant under
/// `WAS_TURNING` clears).
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::needless_bitwise_bool,
    reason = "fused dual-detector ratio filter uses branchless bitwise logic to preserve SSE2 auto-vectorization"
)]
fn filter_nonred_both(
    a: &mut ShareBand<'_>,
    b: &mut ShareBand<'_>,
    base: usize,
    seen64: &[[u8; 3]; 64],
    rem_a: u64,
    rem_b: u64,
    min_a_u8: u8,
    min_b_u8: u8,
    strict_a: u8,
    strict_b: u8,
    tables: &SharePairTables,
    max_rgb_opt: Option<u8>,
    number: FrameNumber,
) -> (u64, u64) {
    let mut ma = 0_u64;
    let mut mb = 0_u64;
    let mut nr_mask = rem_a | rem_b;
    if is_dense_u64(nr_mask) {
        let max_rgb = max_rgb_opt.unwrap_or_else(|| {
            let mut m = 0_u8;
            for &c in seen64.as_flattened() {
                m = m.max(c);
            }
            m
        });
        let (lo_use, hi_use) = if u16::from(max_rgb) < tables.dark16_limit {
            (&tables.dark16, &tables.dark16)
        } else {
            (&tables.lo16, &tables.hi16)
        };
        let ra64: &[u16; 64] = a.min_ratio[base..base + 64]
            .try_into()
            .expect("64-pixel block");
        let rb64: &[u16; 64] = b.min_ratio[base..base + 64]
            .try_into()
            .expect("64-pixel block");
        let mut todo_a = [0_u8; 64];
        let mut todo_b = [0_u8; 64];
        let mut wt_a = [0_u8; 64];
        let mut wt_b = [0_u8; 64];
        let mut any_a_todo = 0_u8;
        let mut any_b_todo = 0_u8;
        let mut any_a_wt = 0_u8;
        let mut any_b_wt = 0_u8;
        for k in 0..64 {
            let cur = seen64[k];
            let r = cur[0];
            let g = cur[1];
            let bl = cur[2];
            let cr = lo_use[usize::from(r)];
            let cg = hi_use[usize::from(g)];
            let cb = hi_use[usize::from(bl)];
            let ra = ra64[k];
            let rb = rb64[k];
            let qa = ra & !SHARE_WAS_TURNING_BIT;
            let qb = rb & !SHARE_WAS_TURNING_BIT;
            let qma = u32::from(qa & 0x3FFF);
            let qmb = u32::from(qb & 0x3FFF);
            let sra16 = cr & 0xffff;
            let oa16 = (cg & 0xffff) + (cb & 0xffff);
            let srb16 = cr >> 16;
            let ob16 = (cg >> 16) + (cb >> 16);
            let cur_ge_gb = (r >= g) & (r >= bl);
            let cur_gt_gb = cur_ge_gb & ((r > g) | (r > bl));
            let thresh_a = 2048 + u16::from(cur_gt_gb & (r >= strict_a));
            let thresh_b = 2048 + u16::from(cur_gt_gb & (r >= strict_b));
            let ok_a = (qa < SHARE_EXTREME_UV_BIT)
                & ((((qa == 0) | (cur_ge_gb & (qa < thresh_a))) & (r >= min_a_u8))
                    | ((sra16 << 12) > qma * oa16));
            let ok_b = (qb < SHARE_EXTREME_UV_BIT)
                & ((((qb == 0) | (cur_ge_gb & (qb < thresh_b))) & (r >= min_b_u8))
                    | ((srb16 << 12) > qmb * ob16));
            let na = u8::from(!ok_a);
            let nb = u8::from(!ok_b);
            let wa = u8::from(ok_a & (ra >= SHARE_WAS_TURNING_BIT));
            let wb = u8::from(ok_b & (rb >= SHARE_WAS_TURNING_BIT));
            todo_a[k] = na;
            todo_b[k] = nb;
            wt_a[k] = wa;
            wt_b[k] = wb;
            any_a_todo |= na;
            any_b_todo |= nb;
            any_a_wt |= wa;
            any_b_wt |= wb;
        }
        if any_a_wt != 0 {
            let mut clr = rem_a & pack_flags_64(&wt_a, 64);
            if clr != 0 {
                let mr_blk: &mut [u16; 64] = (&mut a.min_ratio[base..base + 64])
                    .try_into()
                    .expect("64-pixel block");
                let orig_blk: &mut [FrameNumber; 64] = (&mut a.origins[base..base + 64])
                    .try_into()
                    .expect("64-pixel block");
                while clr != 0 {
                    let k = clr.trailing_zeros() as usize;
                    clr &= clr - 1;
                    orig_blk[k] = number - 1;
                    mr_blk[k] &= !SHARE_WAS_TURNING_BIT;
                }
            }
        }
        if any_b_wt != 0 {
            let mut clr = rem_b & pack_flags_64(&wt_b, 64);
            if clr != 0 {
                let mr_blk: &mut [u16; 64] = (&mut b.min_ratio[base..base + 64])
                    .try_into()
                    .expect("64-pixel block");
                let orig_blk: &mut [FrameNumber; 64] = (&mut b.origins[base..base + 64])
                    .try_into()
                    .expect("64-pixel block");
                while clr != 0 {
                    let k = clr.trailing_zeros() as usize;
                    clr &= clr - 1;
                    orig_blk[k] = number - 1;
                    mr_blk[k] &= !SHARE_WAS_TURNING_BIT;
                }
            }
        }
        if any_a_todo != 0 {
            ma = rem_a & pack_flags_64(&todo_a, 64);
        }
        if any_b_todo != 0 {
            mb = rem_b & pack_flags_64(&todo_b, 64);
        }
    } else {
        let ra_blk: &mut [u16; 64] = (&mut a.min_ratio[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let rb_blk: &mut [u16; 64] = (&mut b.min_ratio[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let orig_a: &mut [FrameNumber; 64] = (&mut a.origins[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let orig_b: &mut [FrameNumber; 64] = (&mut b.origins[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        while nr_mask != 0 {
            let offset = nr_mask.trailing_zeros() as usize;
            nr_mask &= nr_mask - 1;
            let bit = 1_u64 << offset;
            let need_a = (rem_a & bit) != 0;
            let need_b = (rem_b & bit) != 0;
            let current = seen64[offset];
            let r = current[0];
            let g = current[1];
            let bl = current[2];
            let ra = ra_blk[offset];
            let rb = rb_blk[offset];
            let qa = ra & !SHARE_WAS_TURNING_BIT;
            let qb = rb & !SHARE_WAS_TURNING_BIT;
            let cur_ge_gb = r >= g && r >= bl;
            let cur_gt_gb = cur_ge_gb && (r > g || r > bl);
            let is_grey = r == g && g == bl;
            let thresh_a = 2048 + u16::from(cur_gt_gb && r >= strict_a);
            let thresh_b = 2048 + u16::from(cur_gt_gb && r >= strict_b);
            let mut ok_a = !need_a || (r >= min_a_u8 && (qa == 0 || (cur_ge_gb && qa < thresh_a)));
            let mut ok_b = !need_b || (r >= min_b_u8 && (qb == 0 || (cur_ge_gb && qb < thresh_b)));
            if !ok_a && qa != 0 && qa < SHARE_EXTREME_UV_BIT && !(qa == 2048 && is_grey) {
                let s_r = u64::from(a.table[usize::from(r)]);
                let s_o = u64::from(a.table[usize::from(g)]) + u64::from(a.table[usize::from(bl)]);
                ok_a = (s_r << 12) > u64::from(qa) * s_o;
            }
            if !ok_b && qb != 0 && qb < SHARE_EXTREME_UV_BIT && !(qb == 2048 && is_grey) {
                let s_r = u64::from(b.table[usize::from(r)]);
                let s_o = u64::from(b.table[usize::from(g)]) + u64::from(b.table[usize::from(bl)]);
                ok_b = (s_r << 12) > u64::from(qb) * s_o;
            }
            if need_a {
                if ok_a {
                    if ra != qa {
                        orig_a[offset] = number - 1;
                        ra_blk[offset] = qa;
                    }
                } else {
                    ma |= bit;
                }
            }
            if need_b {
                if ok_b {
                    if rb != qb {
                        orig_b[offset] = number - 1;
                        rb_blk[offset] = qb;
                    }
                } else {
                    mb |= bit;
                }
            }
        }
    }
    (ma, mb)
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    clippy::many_single_char_names,
    reason = "outlined short-block tail keeps share_pair_with_tables inside L1I"
)]
fn share_pair_short_block(
    number: FrameNumber,
    block: usize,
    base: usize,
    mut rem: u64,
    shown: &[[u8; 3]],
    seen: &[[u8; 3]],
    a: &mut ShareBand<'_>,
    b: &mut ShareBand<'_>,
    tables: &SharePairTables,
    uvd_a: &[[u64; 3]; 3],
    uvd_b: &[[u64; 3]; 3],
    fifth_a: bool,
    fifth_b: bool,
    bt709_a: bool,
    bt709_b: bool,
    cache_a: &mut BeyondCache,
    cache_b: &mut BeyondCache,
) -> (bool, bool) {
    let mut any_a = false;
    let mut any_b = false;
    let no_red_a = a.no_red_now;
    let no_red_b = b.no_red_now;
    let len = seen.len();
    while rem != 0 {
        let offset = rem.trailing_zeros() as usize;
        rem &= rem - 1;
        let i = base + offset;
        let current = seen[offset];
        let ra = a.min_ratio[i];
        let rb = b.min_ratio[i];
        any_a |= share_pair_slow_one(
            a,
            i,
            number,
            shown[offset],
            current,
            !no_red_a && a.is_red_now(i),
            ra,
            tables.min_a,
            uvd_a,
            fifth_a,
            bt709_a,
            tables.flat_low_a,
            &tables.clamped_red_uv_a,
            cache_a,
        );
        any_b |= share_pair_slow_one(
            b,
            i,
            number,
            shown[offset],
            current,
            !no_red_b && b.is_red_now(i),
            rb,
            tables.min_b,
            uvd_b,
            fifth_b,
            bt709_b,
            tables.flat_low_b,
            &tables.clamped_red_uv_b,
            cache_b,
        );
    }
    if let (Some(bmr), Some(dm), Some(um)) = (
        a.block_max_ratio.as_deref_mut(),
        a.block_dark_mask.as_deref_mut(),
        a.block_uv_mask.as_deref_mut(),
    ) {
        let (m, d, u) = compute_block_ratio_summary(&a.min_ratio[base..base + len]);
        bmr[block] = m;
        dm[block] = d;
        um[block] = u;
    }
    if let (Some(bmr), Some(dm), Some(um)) = (
        b.block_max_ratio.as_deref_mut(),
        b.block_dark_mask.as_deref_mut(),
        b.block_uv_mask.as_deref_mut(),
    ) {
        let (m, d, u) = compute_block_ratio_summary(&b.min_ratio[base..base + len]);
        bmr[block] = m;
        dm[block] = d;
        um[block] = u;
    }
    (any_a, any_b)
}

/// Like [`share_pair`], reusing precomputed [`SharePairTables`] and persistent [`BeyondCache`]s
/// across tiles and frames.
#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::many_single_char_names,
    clippy::similar_names,
    reason = "paired two-table red share fast path with unchanged-block and monotone-ratio pruning"
)]
pub(crate) fn share_pair_with_tables(
    number: FrameNumber,
    before: &[[u8; 3]],
    now: &[[u8; 3]],
    changed_mask: Option<&[u64]>,
    a: &mut ShareBand<'_>,
    b: &mut ShareBand<'_>,
    tables: &SharePairTables,
    cache_a: &mut BeyondCache,
    cache_b: &mut BeyondCache,
) -> (bool, bool) {
    let uvd_a = a.photometer.uvd_matrix();
    let uvd_b = b.photometer.uvd_matrix();
    let fifth_a = a.distance.numerator == 1 && a.distance.denominator == 5;
    let fifth_b = b.distance.numerator == 1 && b.distance.denominator == 5;
    if !tables.fast_16 {
        return share_pair_slow_tables(
            number,
            before,
            now,
            changed_mask,
            a,
            b,
            tables,
            uvd_a,
            uvd_b,
            fifth_a,
            fifth_b,
            cache_a,
            cache_b,
        );
    }
    let min_a = tables.min_a;
    let min_b = tables.min_b;
    let strict_a = tables.strict_a;
    let strict_b = tables.strict_b;
    let bt709_a = a.photometer.primaries() == Primaries::Bt709 && fifth_a;
    let bt709_b = b.photometer.primaries() == Primaries::Bt709 && fifth_b;
    let no_red_a = a.no_red_now;
    let no_red_b = b.no_red_now;
    let b_subset_a = tables.b_red_subset_of_a;
    let min_ok = tables.min_ok;
    let min_a_u8 = tables.min_a_u8;
    let min_b_u8 = tables.min_b_u8;
    let mut any_a = false;
    let mut any_b = false;

    for (block, (shown, seen)) in before.chunks(64).zip(now.chunks(64)).enumerate() {
        let mask = if let Some(masks) = changed_mask {
            masks[block]
        } else {
            let mut flags = [0_u8; 64];
            for ((flag, prior), current) in flags.iter_mut().zip(shown).zip(seen) {
                *flag = u8::from(prior != current);
            }
            pack_flags_64(&flags, seen.len())
        };
        if mask == 0 {
            continue;
        }
        let base = block * 64;
        if !(min_ok && seen.len() == 64) {
            let (ea, eb) = share_pair_short_block(
                number, block, base, mask, shown, seen, a, b, tables, &uvd_a, &uvd_b, fifth_a,
                fifth_b, bt709_a, bt709_b, cache_a, cache_b,
            );
            any_a |= ea;
            any_b |= eb;
            continue;
        }
        let shown64: &[[u8; 3]; 64] = shown.try_into().expect("64-pixel block");
        let seen64: &[[u8; 3]; 64] = seen.try_into().expect("64-pixel block");
        let red_mask_a = if no_red_a { 0 } else { a.red_block_now(block) };
        let red_mask_b = if no_red_b || (b_subset_a && red_mask_a == 0) {
            0
        } else {
            b.red_block_now(block)
        };
        let red_a = mask & red_mask_a;
        let red_b = mask & red_mask_b;
        let non_red_a = mask & !red_a;
        let non_red_b = mask & !red_b;
        let (bmr_a, dark_a, uv_a) = match (
            a.block_max_ratio.as_deref_mut(),
            a.block_dark_mask.as_deref_mut(),
            a.block_uv_mask.as_deref_mut(),
        ) {
            (Some(bmr), Some(dm), Some(um)) => {
                if bmr[block] == SHARE_BMR_UNINIT {
                    let (m, d, u) = compute_block_ratio_summary(&a.min_ratio[base..base + 64]);
                    bmr[block] = m;
                    dm[block] = d;
                    um[block] = u;
                }
                (bmr[block], dm[block], um[block])
            }
            _ => (SHARE_RATIO_SENTINEL, 0, 0),
        };
        let (bmr_b, dark_b, uv_b) = match (
            b.block_max_ratio.as_deref_mut(),
            b.block_dark_mask.as_deref_mut(),
            b.block_uv_mask.as_deref_mut(),
        ) {
            (Some(bmr), Some(dm), Some(um)) => {
                if bmr[block] == SHARE_BMR_UNINIT {
                    let (m, d, u) = compute_block_ratio_summary(&b.min_ratio[base..base + 64]);
                    bmr[block] = m;
                    dm[block] = d;
                    um[block] = u;
                }
                (bmr[block], dm[block], um[block])
            }
            _ => (SHARE_RATIO_SENTINEL, 0, 0),
        };
        let mut meta_a = BlockMeta {
            bmr: bmr_a,
            dm: dark_a,
            um: uv_a,
            changed: false,
            bmr_rescan: false,
            full_rescan: false,
        };
        let mut meta_b = BlockMeta {
            bmr: bmr_b,
            dm: dark_b,
            um: uv_b,
            changed: false,
            bmr_rescan: false,
            full_rescan: false,
        };
        let bmr_qa = bmr_a & !SHARE_WAS_TURNING_BIT;
        let bmr_qb = bmr_b & !SHARE_WAS_TURNING_BIT;
        if (non_red_a | non_red_b) != 0 {
            let mut wake_a = non_red_a & uv_a;
            let mut wake_b = non_red_b & uv_b;
            let non_uv_a = non_red_a & !uv_a;
            let non_uv_b = non_red_b & !uv_b;
            let dark_ch_a = non_uv_a & dark_a;
            let dark_ch_b = non_uv_b & dark_b;
            if min_a_u8 == min_b_u8 {
                let dark_ch_u = dark_ch_a | dark_ch_b;
                if dark_ch_u != 0 {
                    // Still-dark pixels emit no transitions and defer `cold.continuous_from`
                    // until wake-up (`number - 1`), which is Cohorts-identical to eager dark
                    // writes because no transition can occur during `[d, wake - 1]`.
                    let sd = eval_still_dark(seen64, dark_ch_u, min_a_u8);
                    wake_a |= dark_ch_a & !sd;
                    wake_b |= dark_ch_b & !sd;
                }
            } else {
                if dark_ch_a != 0 {
                    let sd = eval_still_dark(seen64, dark_ch_a, min_a_u8);
                    wake_a |= dark_ch_a & !sd;
                }
                if dark_ch_b != 0 {
                    let sd = eval_still_dark(seen64, dark_ch_b, min_b_u8);
                    wake_b |= dark_ch_b & !sd;
                }
            }
            let lit_a = non_uv_a & !dark_a;
            let lit_b = non_uv_b & !dark_b;
            let eval_safe_dispatch =
                |lit: u64, bmr_q: u16, min_r_lim: u8, safe_gb: &[u8; 256], strict_lim: u8| -> u64 {
                    if bmr_q == 2048 {
                        eval_gt_gb_strict(seen64, lit, strict_lim)
                    } else {
                        eval_safe_gb(seen64, lit, min_r_lim, safe_gb)
                    }
                };
            let (rem_a, rem_b) = if lit_a != 0
                && lit_b != 0
                && bmr_qa < SHARE_EXTREME_UV_BIT
                && bmr_qb < SHARE_EXTREME_UV_BIT
            {
                let lit_union = lit_a | lit_b;
                if bmr_qa == 0 && bmr_qb == 0 {
                    let fail_mask = eval_min_r_only(seen64, lit_union, min_a_u8.max(min_b_u8));
                    let pass_a = lit_a & !fail_mask;
                    let pass_b = lit_b & !fail_mask;
                    if pass_a != 0 && bmr_a >= SHARE_WAS_TURNING_BIT {
                        clear_was_turning_block(a, base, pass_a, number, &mut meta_a);
                    }
                    if pass_b != 0 && bmr_b >= SHARE_WAS_TURNING_BIT {
                        clear_was_turning_block(b, base, pass_b, number, &mut meta_b);
                    }
                    if min_a_u8 == min_b_u8 {
                        wake_a |= lit_a & fail_mask;
                        wake_b |= lit_b & fail_mask;
                        (0, 0)
                    } else {
                        (lit_a & fail_mask, lit_b & fail_mask)
                    }
                } else {
                    let fail_mask = if bmr_qa == 0 {
                        let bi = q_bucket(bmr_qb);
                        eval_safe_dispatch(
                            lit_union,
                            bmr_qb,
                            tables.min_r_b_only[bi].max(min_a_u8),
                            &tables.safe_gb_b_only[bi],
                            strict_b.max(min_a_u8).max(min_b_u8),
                        )
                    } else if bmr_qb == 0 {
                        let bi = q_bucket(bmr_qa);
                        eval_safe_dispatch(
                            lit_union,
                            bmr_qa,
                            tables.min_r_a_only[bi].max(min_b_u8),
                            &tables.safe_gb_a_only[bi],
                            strict_a.max(min_a_u8).max(min_b_u8),
                        )
                    } else {
                        let bmr_max = bmr_qa.max(bmr_qb);
                        let bi = q_bucket(bmr_max);
                        eval_safe_dispatch(
                            lit_union,
                            bmr_max,
                            tables.min_r_both[bi],
                            &tables.safe_gb_both[bi],
                            strict_a.max(strict_b).max(min_a_u8).max(min_b_u8),
                        )
                    };
                    let pass_a = lit_a & !fail_mask;
                    let pass_b = lit_b & !fail_mask;
                    if pass_a != 0 && bmr_a >= SHARE_WAS_TURNING_BIT {
                        clear_was_turning_block(a, base, pass_a, number, &mut meta_a);
                    }
                    if pass_b != 0 && bmr_b >= SHARE_WAS_TURNING_BIT {
                        clear_was_turning_block(b, base, pass_b, number, &mut meta_b);
                    }
                    (lit_a & fail_mask, lit_b & fail_mask)
                }
            } else {
                let ra_rem = if lit_a == 0 {
                    0
                } else if bmr_qa < SHARE_EXTREME_UV_BIT {
                    if bmr_qa == 0 {
                        let fail = eval_min_r_only(seen64, lit_a, min_a_u8);
                        let pass = lit_a & !fail;
                        if pass != 0 && bmr_a >= SHARE_WAS_TURNING_BIT {
                            clear_was_turning_block(a, base, pass, number, &mut meta_a);
                        }
                        wake_a |= fail;
                        0
                    } else {
                        let bi = q_bucket(bmr_qa);
                        let fail = eval_safe_dispatch(
                            lit_a,
                            bmr_qa,
                            tables.min_r_a_only[bi],
                            &tables.safe_gb_a_only[bi],
                            strict_a.max(min_a_u8),
                        );
                        let pass = lit_a & !fail;
                        if pass != 0 && bmr_a >= SHARE_WAS_TURNING_BIT {
                            clear_was_turning_block(a, base, pass, number, &mut meta_a);
                        }
                        fail
                    }
                } else {
                    lit_a
                };
                let rb_rem = if lit_b == 0 {
                    0
                } else if bmr_qb < SHARE_EXTREME_UV_BIT {
                    if bmr_qb == 0 {
                        let fail = eval_min_r_only(seen64, lit_b, min_b_u8);
                        let pass = lit_b & !fail;
                        if pass != 0 && bmr_b >= SHARE_WAS_TURNING_BIT {
                            clear_was_turning_block(b, base, pass, number, &mut meta_b);
                        }
                        wake_b |= fail;
                        0
                    } else {
                        let bi = q_bucket(bmr_qb);
                        let fail = eval_safe_dispatch(
                            lit_b,
                            bmr_qb,
                            tables.min_r_b_only[bi],
                            &tables.safe_gb_b_only[bi],
                            strict_b.max(min_b_u8),
                        );
                        let pass = lit_b & !fail;
                        if pass != 0 && bmr_b >= SHARE_WAS_TURNING_BIT {
                            clear_was_turning_block(b, base, pass, number, &mut meta_b);
                        }
                        fail
                    }
                } else {
                    lit_b
                };
                (ra_rem, rb_rem)
            };
            let mut ma = wake_a;
            let mut mb = wake_b;
            if rem_a != 0 && rem_b != 0 {
                let (fa, fb) = filter_nonred_both(
                    a, b, base, seen64, rem_a, rem_b, min_a_u8, min_b_u8, strict_a, strict_b,
                    tables, None, number,
                );
                ma |= fa;
                mb |= fb;
            } else if rem_a != 0 {
                ma |= filter_nonred_one(
                    a,
                    base,
                    seen64,
                    rem_a,
                    min_a_u8,
                    strict_a,
                    &tables.lo32_a,
                    &tables.hi32_a,
                    tables.dark_exact_limit_a,
                    None,
                    number,
                );
            } else if rem_b != 0 {
                mb |= filter_nonred_one(
                    b,
                    base,
                    seen64,
                    rem_b,
                    min_b_u8,
                    strict_b,
                    &tables.lo32_b,
                    &tables.hi32_b,
                    tables.dark_exact_limit_b,
                    None,
                    number,
                );
            }
            if ma != 0 {
                any_a |= share_pair_todo_nonred(
                    a,
                    base,
                    ma,
                    shown64,
                    seen64,
                    number,
                    min_a,
                    min_a_u8,
                    strict_a,
                    &tables.lo32_a,
                    &tables.hi32_a,
                    &tables.uvd_bt709_a,
                    &tables.safe_uv_gb_a,
                    &uvd_a,
                    fifth_a,
                    bt709_a,
                    tables.flat_low_a,
                    &tables.clamped_red_uv_a,
                    cache_a,
                    &mut meta_a,
                );
            }
            if mb != 0 {
                any_b |= share_pair_todo_nonred(
                    b,
                    base,
                    mb,
                    shown64,
                    seen64,
                    number,
                    min_b,
                    min_b_u8,
                    strict_b,
                    &tables.lo32_b,
                    &tables.hi32_b,
                    &tables.uvd_bt709_b,
                    &tables.safe_uv_gb_b,
                    &uvd_b,
                    fifth_b,
                    bt709_b,
                    tables.flat_low_b,
                    &tables.clamped_red_uv_b,
                    cache_b,
                    &mut meta_b,
                );
            }
        }
        if red_a != 0 {
            any_a |= share_pair_red_one(
                a,
                base,
                red_a,
                shown64,
                seen64,
                number,
                min_a,
                min_a_u8,
                &uvd_a,
                fifth_a,
                bt709_a,
                tables.flat_low_a,
                &tables.clamped_red_uv_a,
                &tables.q_far_excl_a,
                cache_a,
                &mut meta_a,
            );
        }
        if red_b != 0 {
            any_b |= share_pair_red_one(
                b,
                base,
                red_b,
                shown64,
                seen64,
                number,
                min_b,
                min_b_u8,
                &uvd_b,
                fifth_b,
                bt709_b,
                tables.flat_low_b,
                &tables.clamped_red_uv_b,
                &tables.q_far_excl_b,
                cache_b,
                &mut meta_b,
            );
        }
        if meta_a.changed
            && let (Some(bmr), Some(dm), Some(um)) = (
                a.block_max_ratio.as_deref_mut(),
                a.block_dark_mask.as_deref_mut(),
                a.block_uv_mask.as_deref_mut(),
            )
        {
            if meta_a.full_rescan {
                let (m, d, u) = compute_block_ratio_summary(&a.min_ratio[base..base + 64]);
                bmr[block] = m;
                dm[block] = d;
                um[block] = u;
            } else {
                if meta_a.bmr_rescan {
                    let r64: &[u16; 64] = a.min_ratio[base..base + 64]
                        .try_into()
                        .expect("64-pixel block");
                    meta_a.bmr = recompute_bmr_only(r64);
                }
                bmr[block] = meta_a.bmr;
                dm[block] = meta_a.dm;
                um[block] = meta_a.um;
            }
        }
        if meta_b.changed
            && let (Some(bmr), Some(dm), Some(um)) = (
                b.block_max_ratio.as_deref_mut(),
                b.block_dark_mask.as_deref_mut(),
                b.block_uv_mask.as_deref_mut(),
            )
        {
            if meta_b.full_rescan {
                let (m, d, u) = compute_block_ratio_summary(&b.min_ratio[base..base + 64]);
                bmr[block] = m;
                dm[block] = d;
                um[block] = u;
            } else {
                if meta_b.bmr_rescan {
                    let r64: &[u16; 64] = b.min_ratio[base..base + 64]
                        .try_into()
                        .expect("64-pixel block");
                    meta_b.bmr = recompute_bmr_only(r64);
                }
                bmr[block] = meta_b.bmr;
                dm[block] = meta_b.dm;
                um[block] = meta_b.um;
            }
        }
    }
    (any_a, any_b)
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "outlined non-SDR slow-tables fallback keeps share_pair_with_tables inside L1I"
)]
fn share_pair_slow_tables(
    number: FrameNumber,
    before: &[[u8; 3]],
    now: &[[u8; 3]],
    changed_mask: Option<&[u64]>,
    a: &mut ShareBand<'_>,
    b: &mut ShareBand<'_>,
    tables: &SharePairTables,
    uvd_a: [[u64; 3]; 3],
    uvd_b: [[u64; 3]; 3],
    fifth_a: bool,
    fifth_b: bool,
    cache_a: &mut BeyondCache,
    cache_b: &mut BeyondCache,
) -> (bool, bool) {
    let min_a = tables.min_a;
    let min_b = tables.min_b;
    let strict_a = tables.strict_a;
    let strict_b = tables.strict_b;
    let bt709_a = a.photometer.primaries() == Primaries::Bt709 && fifth_a;
    let bt709_b = b.photometer.primaries() == Primaries::Bt709 && fifth_b;
    let mut any_a = false;
    let mut any_b = false;

    // Each channel occupies a 32-bit lane. Even the sum of green and blue
    // fits in a lane because no channel exceeds 2^30.
    let both: [u64; 256] =
        core::array::from_fn(|i| u64::from(a.table[i]) | (u64::from(b.table[i]) << 32));
    let lights = |[r, g, b]: [u8; 3]| {
        (
            both[usize::from(r)],
            both[usize::from(g)] + both[usize::from(b)],
        )
    };
    let idle = |phase: u8| (phase & 7).wrapping_sub(PHASE_BEFORE_NOT_RED) <= 1;
    let range = |phase: u8| {
        matches!(
            phase & PHASE_VALUE_MASK,
            PHASE_AFTER_RISING_COUNTERED | PHASE_BEFORE_RED
        )
    };
    for (block, (shown, seen)) in before.chunks(64).zip(now.chunks(64)).enumerate() {
        let mut mask = if let Some(masks) = changed_mask {
            masks[block]
        } else {
            let mut flags = [0_u8; 64];
            for ((flag, prior), current) in flags.iter_mut().zip(shown).zip(seen) {
                *flag = u8::from(prior != current);
            }
            pack_flags_64(&flags, seen.len())
        };
        while mask != 0 {
            let offset = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let i = block * 64 + offset;
            let prior = shown[offset];
            let current = seen[offset];
            let red_a = a.is_red_now(i);
            let red_b = b.is_red_now(i);
            let ra = a.min_ratio[i];
            let rb = b.min_ratio[i];
            let qa = ra & !SHARE_WAS_TURNING_BIT;
            let qb = rb & !SHARE_WAS_TURNING_BIT;
            let cur_r_u8 = current[0];
            let cur_r = usize::from(cur_r_u8);
            let cur_gt_gb = cur_r_u8 > current[1] && cur_r_u8 > current[2];
            let mut done_a = false;
            let mut done_b = false;
            if !red_a
                && ((qa == 0 && cur_r >= min_a)
                    || (qa <= 2_048 && cur_gt_gb && cur_r_u8 >= strict_a))
            {
                if ra != qa {
                    a.origins[i] = number - 1;
                    a.min_ratio[i] = qa;
                }
                done_a = true;
            }
            if !red_b
                && ((qb == 0 && cur_r >= min_b)
                    || (qb <= 2_048 && cur_gt_gb && cur_r_u8 >= strict_b))
            {
                if rb != qb {
                    b.origins[i] = number - 1;
                    b.min_ratio[i] = qb;
                }
                done_b = true;
            }
            if done_a && done_b {
                continue;
            }
            let (current_red, other) = lights(current);
            let sra = current_red & 0xffff_ffff;
            let srb = current_red >> 32;
            let oa = other & 0xffff_ffff;
            let ob = other >> 32;
            if !done_a
                && !red_a
                && qa != 0
                && qa < SHARE_EXTREME_UV_BIT
                && sra * SHARE_RATIO_SCALE > u64::from(qa) * oa
            {
                if ra != qa {
                    a.origins[i] = number - 1;
                    a.min_ratio[i] = qa;
                }
                done_a = true;
            }
            if !done_b
                && !red_b
                && qb != 0
                && qb < SHARE_EXTREME_UV_BIT
                && srb * SHARE_RATIO_SCALE > u64::from(qb) * ob
            {
                if rb != qb {
                    b.origins[i] = number - 1;
                    b.min_ratio[i] = qb;
                }
                done_b = true;
            }
            if done_a && done_b {
                continue;
            }
            if !done_a
                && !red_a
                && (SHARE_EXTREME_UV_BIT..SHARE_BMR_UNINIT).contains(&qa)
                && cur_r >= min_a
                && !a.is_red_prev(i)
                && ((bt709_a && (sra << 7) >= 257 * oa)
                    || within_fifth_of_quantized_uv(reduce_chroma8(a.table, &uvd_a, current), qa))
            {
                let first = a.hot[i];
                let base_p = first.phase & PHASE_VALUE_MASK;
                let uv_bits = qa & 0x01FF;
                if base_p == PHASE_AFTER_FALLING_COUNTERED {
                    let [er, eg, eb] = light_8(a.table, a.cold[i].extreme);
                    if sra * (eg + eb) <= er * oa {
                        a.cold[i].extreme = current;
                        a.cold[i].extreme_frame = number;
                        a.hot[i].phase = PHASE_AFTER_FALLING;
                        a.min_ratio[i] = SHARE_RATIO_SENTINEL;
                    }
                } else if base_p == PHASE_AFTER_RISING {
                    a.hot[i].turning = current;
                    a.origins[i] = number;
                    a.hot[i].phase = PHASE_AFTER_RISING_COUNTERED;
                    let new_q5 = encode_q5(a.hot[i], a.table);
                    let wt = if new_q5 < 31 {
                        SHARE_WAS_TURNING_BIT
                    } else {
                        0
                    };
                    a.min_ratio[i] = SHARE_EXTREME_UV_BIT | (new_q5 << 9) | uv_bits | wt;
                } else {
                    let [ar, ag, ab] = light_8(a.table, first.turning);
                    let better_a = sra * (ag + ab) <= ar * oa;
                    if better_a {
                        a.hot[i].turning = current;
                        a.hot[i].phase = base_p;
                        a.origins[i] = number;
                        let new_q5 = encode_q5(a.hot[i], a.table);
                        let wt = if new_q5 < 31 {
                            SHARE_WAS_TURNING_BIT
                        } else {
                            0
                        };
                        a.min_ratio[i] = SHARE_EXTREME_UV_BIT | (new_q5 << 9) | uv_bits | wt;
                    } else {
                        if prior == first.turning {
                            a.origins[i] = number - 1;
                        }
                        if ra != qa {
                            a.min_ratio[i] = qa;
                        }
                    }
                }
                done_a = true;
            }
            if !done_b
                && !red_b
                && (SHARE_EXTREME_UV_BIT..SHARE_BMR_UNINIT).contains(&qb)
                && cur_r >= min_b
                && !b.is_red_prev(i)
                && ((bt709_b && (srb << 7) >= 257 * ob)
                    || within_fifth_of_quantized_uv(reduce_chroma8(b.table, &uvd_b, current), qb))
            {
                let second = b.hot[i];
                let base_p = second.phase & PHASE_VALUE_MASK;
                let uv_bits = qb & 0x01FF;
                if base_p == PHASE_AFTER_FALLING_COUNTERED {
                    let [er, eg, eb] = light_8(b.table, b.cold[i].extreme);
                    if srb * (eg + eb) <= er * ob {
                        b.cold[i].extreme = current;
                        b.cold[i].extreme_frame = number;
                        b.hot[i].phase = PHASE_AFTER_FALLING;
                        b.min_ratio[i] = SHARE_RATIO_SENTINEL;
                    }
                } else if base_p == PHASE_AFTER_RISING {
                    b.hot[i].turning = current;
                    b.origins[i] = number;
                    b.hot[i].phase = PHASE_AFTER_RISING_COUNTERED;
                    let new_q5 = encode_q5(b.hot[i], b.table);
                    let wt = if new_q5 < 31 {
                        SHARE_WAS_TURNING_BIT
                    } else {
                        0
                    };
                    b.min_ratio[i] = SHARE_EXTREME_UV_BIT | (new_q5 << 9) | uv_bits | wt;
                } else {
                    let [br, bg, bb] = light_8(b.table, second.turning);
                    let better_b = srb * (bg + bb) <= br * ob;
                    if better_b {
                        b.hot[i].turning = current;
                        b.hot[i].phase = base_p;
                        b.origins[i] = number;
                        let new_q5 = encode_q5(b.hot[i], b.table);
                        let wt = if new_q5 < 31 {
                            SHARE_WAS_TURNING_BIT
                        } else {
                            0
                        };
                        b.min_ratio[i] = SHARE_EXTREME_UV_BIT | (new_q5 << 9) | uv_bits | wt;
                    } else {
                        if prior == second.turning {
                            b.origins[i] = number - 1;
                        }
                        if rb != qb {
                            b.min_ratio[i] = qb;
                        }
                    }
                }
                done_b = true;
            }
            if done_a && done_b {
                continue;
            }
            if !done_a {
                let first = a.hot[i];
                if !red_a && cur_r >= min_a && idle(first.phase) {
                    let [ar, ag, ab] = light_8(a.table, first.turning);
                    let better_a = sra * (ag + ab) <= ar * oa;
                    let refresh_a = better_a || (prior == first.turning);
                    if refresh_a {
                        if better_a {
                            a.hot[i].turning = current;
                        }
                        a.origins[i] = number - u32::from(!better_a);
                    }
                    if a.hot[i] != first || ra & SHARE_WAS_TURNING_BIT != 0 {
                        a.min_ratio[i] =
                            encode_min_ratio(a.hot[i], [0; 3], current, a.table, &uvd_a, fifth_a);
                    } else if qa < SHARE_EXTREME_UV_BIT && current == a.hot[i].turning {
                        a.min_ratio[i] = qa | SHARE_WAS_TURNING_BIT;
                    }
                } else {
                    let prev_ext = if red_a { a.cold[i].extreme } else { [0; 3] };
                    if red_a && range(first.phase) {
                        any_a |= a.red_range(i, number, prior, current, sra, oa, cache_a);
                    } else {
                        any_a |= a.advance(i, number, prior, current, red_a, min_a, cache_a);
                    }
                    if a.hot[i] != first
                        || current == a.hot[i].turning
                        || (red_a && a.cold[i].extreme != prev_ext)
                        || ra >= SHARE_BMR_UNINIT
                        || ra & SHARE_WAS_TURNING_BIT != 0
                    {
                        a.min_ratio[i] = encode_min_ratio(
                            a.hot[i],
                            a.cold[i].extreme,
                            current,
                            a.table,
                            &uvd_a,
                            fifth_a,
                        );
                    }
                }
            }
            if !done_b {
                let second = b.hot[i];
                if !red_b && cur_r >= min_b && idle(second.phase) {
                    let [br, bg, bb] = light_8(b.table, second.turning);
                    let better_b = srb * (bg + bb) <= br * ob;
                    let refresh_b = better_b || (prior == second.turning);
                    if refresh_b {
                        if better_b {
                            b.hot[i].turning = current;
                        }
                        b.origins[i] = number - u32::from(!better_b);
                    }
                    if b.hot[i] != second || rb & SHARE_WAS_TURNING_BIT != 0 {
                        b.min_ratio[i] =
                            encode_min_ratio(b.hot[i], [0; 3], current, b.table, &uvd_b, fifth_b);
                    } else if qb < SHARE_EXTREME_UV_BIT && current == b.hot[i].turning {
                        b.min_ratio[i] = qb | SHARE_WAS_TURNING_BIT;
                    }
                } else {
                    let prev_ext = if red_b { b.cold[i].extreme } else { [0; 3] };
                    if red_b && range(second.phase) {
                        any_b |= b.red_range(i, number, prior, current, srb, ob, cache_b);
                    } else {
                        any_b |= b.advance(i, number, prior, current, red_b, min_b, cache_b);
                    }
                    if b.hot[i] != second
                        || current == b.hot[i].turning
                        || (red_b && b.cold[i].extreme != prev_ext)
                        || rb >= SHARE_BMR_UNINIT
                        || rb & SHARE_WAS_TURNING_BIT != 0
                    {
                        b.min_ratio[i] = encode_min_ratio(
                            b.hot[i],
                            b.cold[i].extreme,
                            current,
                            b.table,
                            &uvd_b,
                            fifth_b,
                        );
                    }
                }
            }
        }
    }
    (any_a, any_b)
}

/// Pure-SSE2 LUT-free filter on `SoA` `&[u8; 64]` for `bmr_q == 2048` blocks: passes every pixel
/// with `r >= strict_r && r > g && r > b`.
#[inline(never)]
#[expect(
    clippy::needless_bitwise_bool,
    reason = "branchless SSE2 auto-vectorizable comparison"
)]
fn eval_gt_gb_strict_soa(
    r64: &[u8; 64],
    g64: &[u8; 64],
    b64: &[u8; 64],
    mask: u64,
    strict_r: u8,
) -> u64 {
    if is_dense_u64(mask) {
        let mut fail = [0_u8; 64];
        let mut any_fail = 0_u8;
        for k in 0..64 {
            let r = r64[k];
            let gb = g64[k].max(b64[k]);
            let f = u8::from(!((r >= strict_r) & (r > gb)));
            fail[k] = f;
            any_fail |= f;
        }
        if any_fail == 0 {
            0
        } else {
            mask & pack_flags_64(&fail, 64)
        }
    } else {
        let mut rem = mask;
        let mut kept = 0_u64;
        while rem != 0 {
            let k = rem.trailing_zeros() as usize;
            rem &= rem - 1;
            let r = r64[k];
            if !((r >= strict_r) & (r > g64[k]) & (r > b64[k])) {
                kept |= 1_u64 << k;
            }
        }
        kept
    }
}

/// Pure-SSE2 `max(r, g, b) < min_u8` filter on contiguous `SoA` `&[u8; 64]` planes.
#[inline(never)]
fn eval_still_dark_soa(
    r64: &[u8; 64],
    g64: &[u8; 64],
    b64: &[u8; 64],
    mask: u64,
    min_u8: u8,
) -> u64 {
    if min_u8 == 0 || mask == 0 {
        return 0;
    }
    let t1 = mask & mask.wrapping_sub(1);
    let t2 = t1 & t1.wrapping_sub(1);
    let t3 = t2 & t2.wrapping_sub(1);
    if (t3 & t3.wrapping_sub(1)) == 0 {
        let mut rem = mask;
        let mut out = 0_u64;
        while rem != 0 {
            let k = rem.trailing_zeros() as usize;
            rem &= rem - 1;
            if r64[k] < min_u8 && g64[k] < min_u8 && b64[k] < min_u8 {
                out |= 1_u64 << k;
            }
        }
        return out;
    }
    let mut flags = [0_u8; 64];
    let mut any = 0_u8;
    for k in 0..64 {
        let d = u8::from(r64[k].max(g64[k]).max(b64[k]) < min_u8);
        flags[k] = d;
        any |= d;
    }
    if any != 0 {
        mask & pack_flags_64(&flags, 64)
    } else {
        0
    }
}

/// Pure-SSE2 `r < min_r` filter touching ONLY the single 64-byte `r64` cache line.
#[inline(never)]
fn eval_min_r_only_soa(r64: &[u8; 64], mask: u64, min_r: u8) -> u64 {
    if min_r == 0 || mask == 0 {
        return 0;
    }
    if is_dense_u64(mask) {
        let mut flags = [0_u8; 64];
        let mut any = 0_u8;
        for k in 0..64 {
            let f = u8::from(r64[k] < min_r);
            flags[k] = f;
            any |= f;
        }
        if any == 0 {
            0
        } else {
            mask & pack_flags_64(&flags, 64)
        }
    } else {
        let mut rem = mask;
        let mut kept = 0_u64;
        while rem != 0 {
            let k = rem.trailing_zeros() as usize;
            rem &= rem - 1;
            if r64[k] < min_r {
                kept |= 1_u64 << k;
            }
        }
        kept
    }
}

/// 16-pixel quarter helper for [`eval_safe_gb_soa`]: avoids SWAR `count_ones()` and LLVM
/// outer-loop vectorization bloat while running 16-wide baseline-SSE2 `pmaxub` + `psubusb`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::needless_bitwise_bool,
    reason = "unrolled 16-pixel SSE2 quarter helper for eval_safe_gb_soa"
)]
fn eval_safe_gb_q16(
    r16: &[u8; 16],
    g16: &[u8; 16],
    b16: &[u8; 16],
    qm: u32,
    min_r: u8,
    safe_gb: &[u8; 256],
) -> u32 {
    let t1 = qm & qm.wrapping_sub(1);
    let t2 = t1 & t1.wrapping_sub(1);
    let t3 = t2 & t2.wrapping_sub(1);
    if (t3 & t3.wrapping_sub(1)) == 0 {
        let mut rem = qm;
        let mut q_kept = 0_u32;
        while rem != 0 {
            let off = rem.trailing_zeros() as usize;
            rem &= rem - 1;
            let r = r16[off];
            let lim = safe_gb[usize::from(r)];
            if !((r >= min_r) & (g16[off] <= lim) & (b16[off] <= lim)) {
                q_kept |= 1_u32 << off;
            }
        }
        return q_kept;
    }
    let mut lim16 = [0_u8; 16];
    for off in 0..16 {
        lim16[off] = safe_gb[usize::from(r16[off])];
    }
    let mut fail16 = [0_u8; 16];
    for off in 0..16 {
        let r = r16[off];
        let gb = g16[off].max(b16[off]);
        fail16[off] = u8::from(!((r >= min_r) & (gb <= lim16[off])));
    }
    let lo = u64::from_le_bytes([
        fail16[0], fail16[1], fail16[2], fail16[3], fail16[4], fail16[5], fail16[6], fail16[7],
    ]);
    let hi = u64::from_le_bytes([
        fail16[8], fail16[9], fail16[10], fail16[11], fail16[12], fail16[13], fail16[14],
        fail16[15],
    ]);
    let m_lo = (lo.wrapping_mul(0x0102_0408_1020_4080) >> 56) as u32;
    let m_hi = (hi.wrapping_mul(0x0102_0408_1020_4080) >> 56) as u32;
    (m_lo | (m_hi << 8)) & qm
}

/// `SoA` `safe_gb` filter using 16-wide SSE2 `pmaxub(g, b)` on active quarters.
#[inline(never)]
fn eval_safe_gb_soa(
    r64: &[u8; 64],
    g64: &[u8; 64],
    b64: &[u8; 64],
    mask: u64,
    min_r: u8,
    safe_gb: &[u8; 256],
) -> u64 {
    let mut kept = 0_u64;
    let q0 = (mask & 0xFFFF) as u32;
    if q0 != 0 {
        let r16: &[u8; 16] = r64[0..16].try_into().expect("16 bytes");
        let g16: &[u8; 16] = g64[0..16].try_into().expect("16 bytes");
        let b16: &[u8; 16] = b64[0..16].try_into().expect("16 bytes");
        let f0 = eval_safe_gb_q16(r16, g16, b16, q0, min_r, safe_gb);
        if q0 == 0xFFFF && f0 == 0xFFFF {
            return mask;
        }
        kept |= u64::from(f0);
    }
    let q1 = ((mask >> 16) & 0xFFFF) as u32;
    if q1 != 0 {
        let r16: &[u8; 16] = r64[16..32].try_into().expect("16 bytes");
        let g16: &[u8; 16] = g64[16..32].try_into().expect("16 bytes");
        let b16: &[u8; 16] = b64[16..32].try_into().expect("16 bytes");
        kept |= u64::from(eval_safe_gb_q16(r16, g16, b16, q1, min_r, safe_gb)) << 16;
    }
    let q2 = ((mask >> 32) & 0xFFFF) as u32;
    if q2 != 0 {
        let r16: &[u8; 16] = r64[32..48].try_into().expect("16 bytes");
        let g16: &[u8; 16] = g64[32..48].try_into().expect("16 bytes");
        let b16: &[u8; 16] = b64[32..48].try_into().expect("16 bytes");
        kept |= u64::from(eval_safe_gb_q16(r16, g16, b16, q2, min_r, safe_gb)) << 32;
    }
    let q3 = ((mask >> 48) & 0xFFFF) as u32;
    if q3 != 0 {
        let r16: &[u8; 16] = r64[48..64].try_into().expect("16 bytes");
        let g16: &[u8; 16] = g64[48..64].try_into().expect("16 bytes");
        let b16: &[u8; 16] = b64[48..64].try_into().expect("16 bytes");
        kept |= u64::from(eval_safe_gb_q16(r16, g16, b16, q3, min_r, safe_gb)) << 48;
    }
    kept
}

/// Single-detector `SoA` non-red filter with a LUT-free 16-wide SSE2 pre-pass that resolves
/// `qa == 0`, `cur_ge_gb && qa < thresh`, `r < min_u8`, `qa >= SHARE_EXTREME_UV_BIT`, and exact
/// grey `qa == 2048` before touching any transfer LUT.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::needless_bitwise_bool,
    clippy::similar_names,
    reason = "single-detector SoA SSE2 pre-pass + ratio filter keeps share_pair_with_tables_soa compact"
)]
fn filter_nonred_one_soa(
    band: &mut ShareBand<'_>,
    base: usize,
    r64: &[u8; 64],
    g64: &[u8; 64],
    b64: &[u8; 64],
    mut mask: u64,
    min_u8: u8,
    strict: u8,
    lo32: &[u32; 256],
    hi32: &[u32; 256],
    dark_exact_limit: u16,
    may_have_wt: bool,
    number: FrameNumber,
) -> (u64, bool) {
    if !is_dense_u64(mask) {
        let r_blk: &mut [u16; 64] = (&mut band.min_ratio[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let orig: &mut [FrameNumber; 64] = (&mut band.origins[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let mut m = 0_u64;
        while mask != 0 {
            let offset = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let r = r64[offset];
            let g = g64[offset];
            let bl = b64[offset];
            let raw = r_blk[offset];
            let q = raw & !SHARE_WAS_TURNING_BIT;
            let gb = g.max(bl);
            let cur_ge_gb = r >= gb;
            let cur_gt_gb = r > gb;
            let thresh = 2048 + u16::from(cur_gt_gb && r >= strict);
            let mut ok = r >= min_u8 && (q == 0 || (cur_ge_gb && q < thresh));
            if !ok && q != 0 && q < SHARE_EXTREME_UV_BIT && !(q == 2048 && r == g && g == bl) {
                let s_r = u64::from(band.table[usize::from(r)]);
                let s_o =
                    u64::from(band.table[usize::from(g)]) + u64::from(band.table[usize::from(bl)]);
                ok = (s_r << 12) > u64::from(q) * s_o;
            }
            if ok {
                if raw != q {
                    orig[offset] = number - 1;
                    r_blk[offset] = q;
                }
            } else {
                m |= 1_u64 << offset;
            }
        }
        return (m, false);
    }

    let r_blk: &[u16; 64] = band.min_ratio[base..base + 64]
        .try_into()
        .expect("64-pixel block");
    let mut fast_ok = [0_u8; 64];
    let mut def_fail = [0_u8; 64];
    let mut any_fast_ok = 0_u8;
    let mut any_def_fail = 0_u8;
    let mut max_rgb = 0_u8;
    for k in 0..64 {
        let r = r64[k];
        let g = g64[k];
        let bl = b64[k];
        let gb = g.max(bl);
        max_rgb = max_rgb.max(r.max(gb));
        let q = r_blk[k] & !SHARE_WAS_TURNING_BIT;
        let cur_ge_gb = r >= gb;
        let cur_gt_gb = r > gb;
        let is_grey = (r == g) & (g == bl);
        let thresh = 2048 + u16::from(cur_gt_gb & (r >= strict));
        let q_lt_uv = q < SHARE_EXTREME_UV_BIT;
        let r_ok = r >= min_u8;
        let fok = q_lt_uv & r_ok & ((q == 0) | (cur_ge_gb & (q < thresh)));
        let df = !q_lt_uv | !r_ok | ((q == 2048) & is_grey);
        let f1 = u8::from(fok);
        let d1 = u8::from(df);
        fast_ok[k] = f1;
        def_fail[k] = d1;
        any_fast_ok |= f1;
        any_def_fail |= d1;
    }
    let ok_fast_mask = if any_fast_ok != 0 {
        mask & pack_flags_64(&fast_ok, 64)
    } else {
        0
    };
    let fail_def_mask = if any_def_fail != 0 {
        mask & pack_flags_64(&def_fail, 64)
    } else {
        0
    };
    let mut lut_mask = mask & !(ok_fast_mask | fail_def_mask);
    let mut ok_mask = ok_fast_mask;
    if lut_mask != 0 {
        if is_dense_u64(lut_mask) {
            let (lo_use, hi_use) = if u16::from(max_rgb) < dark_exact_limit {
                (band.table, band.table)
            } else {
                (lo32, hi32)
            };
            let mut lut_ok = [0_u8; 64];
            let mut any_lut_ok = 0_u8;
            for k in 0..64 {
                let q_mul = u32::from(r_blk[k] & 0x3FFF);
                let sr = lo_use[usize::from(r64[k])];
                let o = hi_use[usize::from(g64[k])] + hi_use[usize::from(b64[k])];
                let f = u8::from((sr << 12) > q_mul * o);
                lut_ok[k] = f;
                any_lut_ok |= f;
            }
            if any_lut_ok != 0 {
                ok_mask |= lut_mask & pack_flags_64(&lut_ok, 64);
            }
        } else {
            while lut_mask != 0 {
                let k = lut_mask.trailing_zeros() as usize;
                lut_mask &= lut_mask - 1;
                let q = r_blk[k] & !SHARE_WAS_TURNING_BIT;
                let s_r = u64::from(band.table[usize::from(r64[k])]);
                let s_o = u64::from(band.table[usize::from(g64[k])])
                    + u64::from(band.table[usize::from(b64[k])]);
                if (s_r << 12) > u64::from(q) * s_o {
                    ok_mask |= 1_u64 << k;
                }
            }
        }
    }
    if may_have_wt && ok_mask != 0 {
        let msb = pack_msb_u16_64(r_blk);
        let mut clr = ok_mask & msb;
        if clr != 0 {
            let mr_blk: &mut [u16; 64] = (&mut band.min_ratio[base..base + 64])
                .try_into()
                .expect("64-pixel block");
            let orig_blk: &mut [FrameNumber; 64] = (&mut band.origins[base..base + 64])
                .try_into()
                .expect("64-pixel block");
            while clr != 0 {
                let k = clr.trailing_zeros() as usize;
                clr &= clr - 1;
                orig_blk[k] = number - 1;
                mr_blk[k] &= !SHARE_WAS_TURNING_BIT;
            }
        }
    }
    (mask & !ok_mask, any_def_fail == 0)
}

/// Fused dual-detector `SoA` non-red filter: shares one 16-wide SSE2 LUT-free pre-pass across
/// both `a` and `b`, skips packed LUT gathers whenever `lut_union == 0`, uses exact `u64`
/// arithmetic on sparse `lut_union`, and runs a compact 12-line packed `lo16`/`hi16` ratio check
/// only when `lut_union` is dense.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::needless_bitwise_bool,
    clippy::similar_names,
    reason = "outlined fused dual-detector SoA SSE2 pre-pass + packed ratio filter"
)]
fn filter_nonred_both_soa(
    a: &mut ShareBand<'_>,
    b: &mut ShareBand<'_>,
    base: usize,
    r64: &[u8; 64],
    g64: &[u8; 64],
    b64: &[u8; 64],
    rem_a: u64,
    rem_b: u64,
    min_a_u8: u8,
    min_b_u8: u8,
    strict_a: u8,
    strict_b: u8,
    tables: &SharePairTables,
    may_have_wt_a: bool,
    may_have_wt_b: bool,
    number: FrameNumber,
) -> (u64, u64) {
    let mut nr_mask = rem_a | rem_b;
    if !is_dense_u64(nr_mask) {
        let mut ma = 0_u64;
        let mut mb = 0_u64;
        let ra_blk: &mut [u16; 64] = (&mut a.min_ratio[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let rb_blk: &mut [u16; 64] = (&mut b.min_ratio[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let orig_a: &mut [FrameNumber; 64] = (&mut a.origins[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let orig_b: &mut [FrameNumber; 64] = (&mut b.origins[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        while nr_mask != 0 {
            let offset = nr_mask.trailing_zeros() as usize;
            nr_mask &= nr_mask - 1;
            let bit = 1_u64 << offset;
            let need_a = (rem_a & bit) != 0;
            let need_b = (rem_b & bit) != 0;
            let r = r64[offset];
            let g = g64[offset];
            let bl = b64[offset];
            let ra = ra_blk[offset];
            let rb = rb_blk[offset];
            let qa = ra & !SHARE_WAS_TURNING_BIT;
            let qb = rb & !SHARE_WAS_TURNING_BIT;
            let gb = g.max(bl);
            let cur_ge_gb = r >= gb;
            let cur_gt_gb = r > gb;
            let is_grey = r == g && g == bl;
            let thresh_a = 2048 + u16::from(cur_gt_gb && r >= strict_a);
            let thresh_b = 2048 + u16::from(cur_gt_gb && r >= strict_b);
            let mut ok_a = !need_a || (r >= min_a_u8 && (qa == 0 || (cur_ge_gb && qa < thresh_a)));
            let mut ok_b = !need_b || (r >= min_b_u8 && (qb == 0 || (cur_ge_gb && qb < thresh_b)));
            if !ok_a && qa != 0 && qa < SHARE_EXTREME_UV_BIT && !(qa == 2048 && is_grey) {
                let s_r = u64::from(a.table[usize::from(r)]);
                let s_o = u64::from(a.table[usize::from(g)]) + u64::from(a.table[usize::from(bl)]);
                ok_a = (s_r << 12) > u64::from(qa) * s_o;
            }
            if !ok_b && qb != 0 && qb < SHARE_EXTREME_UV_BIT && !(qb == 2048 && is_grey) {
                let s_r = u64::from(b.table[usize::from(r)]);
                let s_o = u64::from(b.table[usize::from(g)]) + u64::from(b.table[usize::from(bl)]);
                ok_b = (s_r << 12) > u64::from(qb) * s_o;
            }
            if need_a {
                if ok_a {
                    if ra != qa {
                        orig_a[offset] = number - 1;
                        ra_blk[offset] = qa;
                    }
                } else {
                    ma |= bit;
                }
            }
            if need_b {
                if ok_b {
                    if rb != qb {
                        orig_b[offset] = number - 1;
                        rb_blk[offset] = qb;
                    }
                } else {
                    mb |= bit;
                }
            }
        }
        return (ma, mb);
    }

    let ra64: &[u16; 64] = a.min_ratio[base..base + 64]
        .try_into()
        .expect("64-pixel block");
    let rb64: &[u16; 64] = b.min_ratio[base..base + 64]
        .try_into()
        .expect("64-pixel block");
    let mut fast_ok_a = [0_u8; 64];
    let mut fast_ok_b = [0_u8; 64];
    let mut def_fail_a = [0_u8; 64];
    let mut def_fail_b = [0_u8; 64];
    let mut any_fok_a = 0_u8;
    let mut any_fok_b = 0_u8;
    let mut any_df_a = 0_u8;
    let mut any_df_b = 0_u8;
    for k in 0..64 {
        let r = r64[k];
        let g = g64[k];
        let bl = b64[k];
        let gb = g.max(bl);
        let cur_ge_gb = r >= gb;
        let cur_gt_gb = r > gb;
        let is_grey = (r == g) & (g == bl);
        let qa = ra64[k] & !SHARE_WAS_TURNING_BIT;
        let qb = rb64[k] & !SHARE_WAS_TURNING_BIT;
        let thresh_a = 2048 + u16::from(cur_gt_gb & (r >= strict_a));
        let thresh_b = 2048 + u16::from(cur_gt_gb & (r >= strict_b));
        let qa_lt_uv = qa < SHARE_EXTREME_UV_BIT;
        let qb_lt_uv = qb < SHARE_EXTREME_UV_BIT;
        let ra_ok = r >= min_a_u8;
        let rb_ok = r >= min_b_u8;
        let fa = u8::from(qa_lt_uv & ra_ok & ((qa == 0) | (cur_ge_gb & (qa < thresh_a))));
        let fb = u8::from(qb_lt_uv & rb_ok & ((qb == 0) | (cur_ge_gb & (qb < thresh_b))));
        let da = u8::from(!qa_lt_uv | !ra_ok | ((qa == 2048) & is_grey));
        let db = u8::from(!qb_lt_uv | !rb_ok | ((qb == 2048) & is_grey));
        fast_ok_a[k] = fa;
        fast_ok_b[k] = fb;
        def_fail_a[k] = da;
        def_fail_b[k] = db;
        any_fok_a |= fa;
        any_fok_b |= fb;
        any_df_a |= da;
        any_df_b |= db;
    }
    let mut ok_a = if any_fok_a != 0 {
        rem_a & pack_flags_64(&fast_ok_a, 64)
    } else {
        0
    };
    let mut ok_b = if any_fok_b != 0 {
        rem_b & pack_flags_64(&fast_ok_b, 64)
    } else {
        0
    };
    let fail_a = if any_df_a != 0 {
        rem_a & pack_flags_64(&def_fail_a, 64)
    } else {
        0
    };
    let fail_b = if any_df_b != 0 {
        rem_b & pack_flags_64(&def_fail_b, 64)
    } else {
        0
    };
    let lut_a = rem_a & !(ok_a | fail_a);
    let lut_b = rem_b & !(ok_b | fail_b);
    let mut lut_union = lut_a | lut_b;
    if lut_union != 0 {
        if is_dense_u64(lut_union) {
            let mut max_rgb = 0_u8;
            for k in 0..64 {
                max_rgb = max_rgb.max(r64[k].max(g64[k]).max(b64[k]));
            }
            if lut_b == 0 {
                let (lo_use, hi_use) = if u16::from(max_rgb) < tables.dark_exact_limit_a {
                    (a.table, a.table)
                } else {
                    (&tables.lo32_a, &tables.hi32_a)
                };
                let mut lut_ok = [0_u8; 64];
                let mut any_ok = 0_u8;
                for k in 0..64 {
                    let qma = u32::from(ra64[k] & 0x3FFF);
                    let sr = lo_use[usize::from(r64[k])];
                    let o = hi_use[usize::from(g64[k])] + hi_use[usize::from(b64[k])];
                    let f = u8::from((sr << 12) > qma * o);
                    lut_ok[k] = f;
                    any_ok |= f;
                }
                if any_ok != 0 {
                    ok_a |= lut_a & pack_flags_64(&lut_ok, 64);
                }
            } else if lut_a == 0 {
                let (lo_use, hi_use) = if u16::from(max_rgb) < tables.dark_exact_limit_b {
                    (b.table, b.table)
                } else {
                    (&tables.lo32_b, &tables.hi32_b)
                };
                let mut lut_ok = [0_u8; 64];
                let mut any_ok = 0_u8;
                for k in 0..64 {
                    let qmb = u32::from(rb64[k] & 0x3FFF);
                    let sr = lo_use[usize::from(r64[k])];
                    let o = hi_use[usize::from(g64[k])] + hi_use[usize::from(b64[k])];
                    let f = u8::from((sr << 12) > qmb * o);
                    lut_ok[k] = f;
                    any_ok |= f;
                }
                if any_ok != 0 {
                    ok_b |= lut_b & pack_flags_64(&lut_ok, 64);
                }
            } else {
                let (lo_use, hi_use) = if u16::from(max_rgb) < tables.dark16_limit {
                    (&tables.dark16, &tables.dark16)
                } else {
                    (&tables.lo16, &tables.hi16)
                };
                for chunk in 0..8 {
                    let shift = chunk * 8;
                    let lm = ((lut_union >> shift) & 0xFF) as u8;
                    if lm == 0 {
                        continue;
                    }
                    let t1 = lm & lm.wrapping_sub(1);
                    if (t1 & t1.wrapping_sub(1)) == 0 {
                        let mut rem = lm;
                        while rem != 0 {
                            let k = shift + rem.trailing_zeros() as usize;
                            rem &= rem - 1;
                            let bit = 1_u64 << k;
                            let cr = lo_use[usize::from(r64[k])];
                            let cg = hi_use[usize::from(g64[k])];
                            let cb = hi_use[usize::from(b64[k])];
                            let sra = cr & 0xffff;
                            let oa = (cg & 0xffff) + (cb & 0xffff);
                            let srb = cr >> 16;
                            let ob = (cg >> 16) + (cb >> 16);
                            let qma = u32::from(ra64[k] & 0x3FFF);
                            let qmb = u32::from(rb64[k] & 0x3FFF);
                            if (sra << 12) > qma * oa {
                                ok_a |= lut_a & bit;
                            }
                            if (srb << 12) > qmb * ob {
                                ok_b |= lut_b & bit;
                            }
                        }
                    } else {
                        let mut fa8 = [0_u8; 8];
                        let mut fb8 = [0_u8; 8];
                        for j in 0..8 {
                            let k = shift + j;
                            let cr = lo_use[usize::from(r64[k])];
                            let cg = hi_use[usize::from(g64[k])];
                            let cb = hi_use[usize::from(b64[k])];
                            let sra = cr & 0xffff;
                            let oa = (cg & 0xffff) + (cb & 0xffff);
                            let srb = cr >> 16;
                            let ob = (cg >> 16) + (cb >> 16);
                            let qma = u32::from(ra64[k] & 0x3FFF);
                            let qmb = u32::from(rb64[k] & 0x3FFF);
                            fa8[j] = u8::from((sra << 12) > qma * oa);
                            fb8[j] = u8::from((srb << 12) > qmb * ob);
                        }
                        let ma8 = u64::from_le_bytes(fa8).wrapping_mul(0x0102_0408_1020_4080) >> 56;
                        let mb8 = u64::from_le_bytes(fb8).wrapping_mul(0x0102_0408_1020_4080) >> 56;
                        ok_a |= lut_a & (ma8 << shift);
                        ok_b |= lut_b & (mb8 << shift);
                    }
                }
            }
        } else {
            while lut_union != 0 {
                let k = lut_union.trailing_zeros() as usize;
                lut_union &= lut_union - 1;
                let bit = 1_u64 << k;
                let ru = usize::from(r64[k]);
                let gu = usize::from(g64[k]);
                let bu = usize::from(b64[k]);
                if (lut_a & bit) != 0 {
                    let qa = ra64[k] & !SHARE_WAS_TURNING_BIT;
                    let s_r = u64::from(a.table[ru]);
                    let s_o = u64::from(a.table[gu]) + u64::from(a.table[bu]);
                    if (s_r << 12) > u64::from(qa) * s_o {
                        ok_a |= bit;
                    }
                }
                if (lut_b & bit) != 0 {
                    let qb = rb64[k] & !SHARE_WAS_TURNING_BIT;
                    let s_r = u64::from(b.table[ru]);
                    let s_o = u64::from(b.table[gu]) + u64::from(b.table[bu]);
                    if (s_r << 12) > u64::from(qb) * s_o {
                        ok_b |= bit;
                    }
                }
            }
        }
    }
    if may_have_wt_a && ok_a != 0 {
        let mut clr = ok_a & pack_msb_u16_64(ra64);
        if clr != 0 {
            let mr_blk: &mut [u16; 64] = (&mut a.min_ratio[base..base + 64])
                .try_into()
                .expect("64-pixel block");
            let orig_blk: &mut [FrameNumber; 64] = (&mut a.origins[base..base + 64])
                .try_into()
                .expect("64-pixel block");
            while clr != 0 {
                let k = clr.trailing_zeros() as usize;
                clr &= clr - 1;
                orig_blk[k] = number - 1;
                mr_blk[k] &= !SHARE_WAS_TURNING_BIT;
            }
        }
    }
    if may_have_wt_b && ok_b != 0 {
        let mut clr = ok_b & pack_msb_u16_64(rb64);
        if clr != 0 {
            let mr_blk: &mut [u16; 64] = (&mut b.min_ratio[base..base + 64])
                .try_into()
                .expect("64-pixel block");
            let orig_blk: &mut [FrameNumber; 64] = (&mut b.origins[base..base + 64])
                .try_into()
                .expect("64-pixel block");
            while clr != 0 {
                let k = clr.trailing_zeros() as usize;
                clr &= clr - 1;
                orig_blk[k] = number - 1;
                mr_blk[k] &= !SHARE_WAS_TURNING_BIT;
            }
        }
    }
    (rem_a & !ok_a, rem_b & !ok_b)
}

/// Compact register-clean idle non-red ratio updater for pixels guaranteed to be non-dark,
/// `r >= min_u8`, and `qa < SHARE_EXTREME_UV_BIT`. Zero `cold`/`uvd`/`EXTREME_UV` state in loop.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::similar_names,
    reason = "register-clean hot idle ratio updater without EXTREME_UV or cold state"
)]
fn share_pair_todo_ratio_soa(
    table: &[u32; 256],
    hot_blk: &mut [HotShare8; 64],
    orig_blk: &mut [FrameNumber; 64],
    mr_blk: &mut [u16; 64],
    mut todo_ratio: u64,
    pr64: &[u8; 64],
    pg64: &[u8; 64],
    pb64: &[u8; 64],
    r64: &[u8; 64],
    g64: &[u8; 64],
    b64: &[u8; 64],
    number: FrameNumber,
    min_u8: u8,
    strict: u8,
    meta: &mut BlockMeta,
) -> u64 {
    let mut slow_mask = 0_u64;
    while todo_ratio != 0 {
        let offset = todo_ratio.trailing_zeros() as usize;
        todo_ratio &= todo_ratio - 1;
        let bit = 1_u64 << offset;
        let r = r64[offset];
        let g = g64[offset];
        let bl = b64[offset];
        let current = [r, g, bl];
        let ra = mr_blk[offset];
        let qa = ra & !SHARE_WAS_TURNING_BIT;
        if qa == 0 {
            slow_mask |= bit;
            continue;
        }
        // Hoist exact grey / Ofcom clamped-black (`qa == 2048`) ABOVE `table` loads.
        if qa == 2048
            && ((r == g && g == bl) || (min_u8 == 0 && r < strict && g < strict && bl < strict))
        {
            let t = hot_blk[offset].turning;
            if (t[0] == t[1] && t[1] == t[2])
                || (min_u8 == 0 && t[0] < strict && t[1] < strict && t[2] < strict)
            {
                hot_blk[offset].turning = current;
                orig_blk[offset] = number;
                let target = 2048 | SHARE_WAS_TURNING_BIT;
                if ra != target {
                    mr_blk[offset] = target;
                    if (meta.bmr & SHARE_WAS_TURNING_BIT) == 0 {
                        meta.bmr |= SHARE_WAS_TURNING_BIT;
                        meta.changed = true;
                    }
                }
                continue;
            }
        }
        let s_r = u64::from(table[usize::from(r)]);
        let s_o = u64::from(table[usize::from(g)]) + u64::from(table[usize::from(bl)]);
        if (s_r << 12) > u64::from(qa) * s_o {
            if ra != qa {
                orig_blk[offset] = number - 1;
                mr_blk[offset] = qa;
            }
            continue;
        }
        let first_turning = hot_blk[offset].turning;
        if current == first_turning {
            orig_blk[offset] = number;
            let target = qa | SHARE_WAS_TURNING_BIT;
            if ra != target {
                mr_blk[offset] = target;
                if (meta.bmr & SHARE_WAS_TURNING_BIT) == 0 {
                    meta.bmr |= SHARE_WAS_TURNING_BIT;
                    meta.changed = true;
                }
            }
            continue;
        }
        let [tr, tg, tb] = light_8(table, first_turning);
        if s_r * (tg + tb) <= tr * s_o {
            hot_blk[offset].turning = current;
            orig_blk[offset] = number;
            let q_base = if r == g && g == bl {
                2048
            } else {
                ratio_upper_bound_4096(s_r, s_o)
            };
            let q_new = if q_base < SHARE_EXTREME_UV_BIT {
                q_base | SHARE_WAS_TURNING_BIT
            } else {
                SHARE_RATIO_SENTINEL
            };
            if ra != q_new {
                mr_blk[offset] = q_new;
                meta.update(ra, q_new, bit);
            }
        } else {
            if [pr64[offset], pg64[offset], pb64[offset]] == first_turning {
                orig_blk[offset] = number - 1;
            }
            if ra != qa {
                mr_blk[offset] = qa;
            }
        }
    }
    slow_mask
}

/// Outlined handler for `PHASE_DARK -> non-dark` wake-up pixels (`todo_rem & meta.dm`).
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::similar_names,
    reason = "outlined dark wake-up keeps share_pair_todo_ratio_soa register-clean"
)]
fn share_pair_todo_dark_wake_soa(
    table: &[u32; 256],
    hot_blk: &mut [HotShare8; 64],
    orig_blk: &mut [FrameNumber; 64],
    cold_blk: &mut [ColdShare8; 64],
    mr_blk: &mut [u16; 64],
    mut mask: u64,
    pr64: &[u8; 64],
    pg64: &[u8; 64],
    pb64: &[u8; 64],
    r64: &[u8; 64],
    g64: &[u8; 64],
    b64: &[u8; 64],
    number: FrameNumber,
    min_u8: u8,
    meta: &mut BlockMeta,
) -> u64 {
    let mut slow_mask = 0_u64;
    while mask != 0 {
        let offset = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        let bit = 1_u64 << offset;
        let ra = mr_blk[offset];
        if pr64[offset] < min_u8 && pg64[offset] < min_u8 && pb64[offset] < min_u8 {
            let r = r64[offset];
            let g = g64[offset];
            let bl = b64[offset];
            let current = [r, g, bl];
            hot_blk[offset].turning = current;
            orig_blk[offset] = number;
            cold_blk[offset].extreme = current;
            cold_blk[offset].extreme_frame = number;
            cold_blk[offset].continuous_from = number - 1;
            let new_ra = if r < min_u8 {
                hot_blk[offset].phase = PHASE_BEFORE_ZERO_RED;
                SHARE_WAS_TURNING_BIT
            } else {
                hot_blk[offset].phase = PHASE_BEFORE_NOT_RED;
                let q_base = if r == g && g == bl {
                    2048
                } else {
                    let s_r = u64::from(table[usize::from(r)]);
                    let s_o = u64::from(table[usize::from(g)]) + u64::from(table[usize::from(bl)]);
                    ratio_upper_bound_4096(s_r, s_o)
                };
                if q_base < SHARE_EXTREME_UV_BIT {
                    q_base | SHARE_WAS_TURNING_BIT
                } else {
                    SHARE_RATIO_SENTINEL
                }
            };
            mr_blk[offset] = new_ra;
            meta.update(ra, new_ra, bit);
        } else {
            slow_mask |= bit;
        }
    }
    slow_mask
}

/// Single-pixel `UvLightTier` + `UvMatrix16` + `safe_uv_gb` check returning `(noop_ok, uv_ok)`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::too_many_arguments,
    reason = "inline single-pixel UV/q5 check shared by sparse blocks and single-bit chunks"
)]
fn eval_uv_scalar_one(
    r: u8,
    g: u8,
    bl: u8,
    qa: u16,
    min_u8: u8,
    mat: UvMatrix16,
    tier: &UvLightTier,
    safe_uv_gb: &[u8; 256],
) -> (bool, bool) {
    let q5 = (qa >> 9) & 0x1F;
    let gb = g.max(bl);
    let safe_ok = gb < safe_uv_gb[usize::from(r)];
    let rl = tier.lo16[usize::from(r)];
    let gh = tier.hi16[usize::from(g)];
    let bh = tier.hi16[usize::from(bl)];
    let uv_ok = if safe_ok {
        true
    } else {
        let gl = gh << 1;
        let bl2 = bh << 1;
        let u_val = (((u32::from(rl) * u32::from(mat.u[0])) >> 16) as u16)
            + (((u32::from(gl) * u32::from(mat.u[1])) >> 16) as u16)
            + (((u32::from(bl2) * u32::from(mat.u[2])) >> 16) as u16);
        let v_val = (((u32::from(rl) * u32::from(mat.v[0])) >> 16) as u16)
            + (((u32::from(gl) * u32::from(mat.v[1])) >> 16) as u16)
            + (((u32::from(bl2) * u32::from(mat.v[2])) >> 16) as u16);
        let d_val = (((u32::from(rl) * u32::from(mat.d[0])) >> 16) as u16)
            + (((u32::from(gl) * u32::from(mat.d[1])) >> 16) as u16)
            + (((u32::from(bl2) * u32::from(mat.d[2])) >> 16) as u16);
        let uq = (qa >> 4) & 0x1F;
        let vq = qa & 0x0F;
        let u_est = ((u32::from(d_val) * u32::from(16640_u16 + (uq << 9))) >> 16) as u16;
        let v_est = ((u32::from(d_val) * u32::from(28416_u16 + (vq << 9))) >> 16) as u16;
        let du = u_val.abs_diff(u_est);
        let dv = v_val.abs_diff(v_est);
        let mx = du.max(dv);
        let mn = du.min(dv);
        let l1 = mx.saturating_add(mn >> 2);
        let l2 = (mx - (mx >> 3)).saturating_add((mn >> 1) + (mn >> 4));
        let dist_ub = l1.max(l2);
        let lim = ((u32::from(d_val) * 12700_u32) >> 16) as u16;
        (d_val > 0) & (dist_ub.saturating_add(8) < lim)
    };
    if !uv_ok || r < min_u8 || q5 == 31 {
        return (false, uv_ok);
    }
    let q5_ok = if q5 == 0 {
        true
    } else {
        let ohi = gh + bh;
        let s24 = q5.saturating_sub(24);
        let s27 = q5.saturating_sub(27);
        let s28 = q5.saturating_sub(28);
        let q_half = q5 + (s24 << 3) - s24 + (s27 << 3) + (s28 << 4);
        let (q_mul, r_cmp) = if q5 <= 24 {
            (q5 << 11, rl >> 1)
        } else {
            (q_half << 8, rl >> 4)
        };
        let rhs = (((u32::from(ohi) * u32::from(q_mul)) >> 16) as u16).saturating_add(1);
        r_cmp >= rhs
    };
    (q5_ok, true)
}

/// 8-wide chunked baseline-SSE2 `pmulhuw` matrix + 2-tier scale + `safe_uv_gb`
/// fast-skip filter for `EXTREME_UV` and `PHASE_AFTER_FALLING_COUNTERED` pixels.
///
/// Uses the 1 KiB `UvLightTier` (`lo16`/`hi16`) tables with 8-wide SSE2 `pmulhuw` matrix
/// multiply, 2-secant octagon distance bound (`<= 4%` overestimate), and zero-gather
/// piecewise-linear `Q5_THRESH` check.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::needless_bitwise_bool,
    clippy::cast_possible_wrap,
    reason = "chunked 8-wide baseline-SSE2 2-tier pmulhuw UV/q5 fast-skip filter"
)]
fn filter_uv_one_soa(
    band: &mut ShareBand<'_>,
    base: usize,
    block: usize,
    r64: &[u8; 64],
    g64: &[u8; 64],
    b64: &[u8; 64],
    uv_mask: u64,
    min_u8: u8,
    mat: UvMatrix16,
    bright: &UvLightTier,
    dark: &UvLightTier,
    dark_limit: u8,
    safe_uv_gb: &[u8; 256],
    number: FrameNumber,
) -> (u64, u64) {
    if !mat.valid {
        return (uv_mask, 0);
    }
    let red_prev = if band.no_red_prev {
        0
    } else {
        band.red_block_prev(block)
    };
    let cand = uv_mask & !red_prev;
    let rem_red_prev = uv_mask & red_prev;
    if cand == 0 {
        return (rem_red_prev, 0);
    }
    let t1 = cand & cand.wrapping_sub(1);
    let t2 = t1 & t1.wrapping_sub(1);
    let t3 = t2 & t2.wrapping_sub(1);
    if (t3 & t3.wrapping_sub(1)) == 0 {
        let mr_blk: &mut [u16; 64] = (&mut band.min_ratio[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let orig_blk: &mut [FrameNumber; 64] = (&mut band.origins[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let mut iter = cand;
        let mut rem = rem_red_prev;
        let mut proven_within = 0_u64;
        while iter != 0 {
            let k = iter.trailing_zeros() as usize;
            iter &= iter - 1;
            let bit = 1_u64 << k;
            let r = r64[k];
            let g = g64[k];
            let bl = b64[k];
            let ra = mr_blk[k];
            let qa = ra & !SHARE_WAS_TURNING_BIT;
            let tier = if dark_limit != 0 && r.max(g).max(bl) <= dark_limit {
                dark
            } else {
                bright
            };
            let (noop, uv_ok) = eval_uv_scalar_one(r, g, bl, qa, min_u8, mat, tier, safe_uv_gb);
            if noop {
                if ra != qa {
                    orig_blk[k] = number - 1;
                    mr_blk[k] = qa;
                }
            } else {
                rem |= bit;
                if uv_ok {
                    proven_within |= bit;
                }
            }
        }
        return (rem, proven_within);
    }

    let mut max_rgb = 0_u8;
    for k in 0..64 {
        max_rgb = max_rgb.max(r64[k].max(g64[k]).max(b64[k]));
    }
    let tier = if dark_limit != 0 && max_rgb <= dark_limit {
        dark
    } else {
        bright
    };
    let mr64: &[u16; 64] = band.min_ratio[base..base + 64]
        .try_into()
        .expect("64-pixel block");
    let mut noop_mask = 0_u64;
    let mut uv_ok_mask = 0_u64;
    let mut wt_mask = 0_u64;
    for chunk in 0..8 {
        let shift = chunk * 8;
        let cm = ((cand >> shift) & 0xFF) as u8;
        if cm == 0 {
            continue;
        }
        if (cm & cm.wrapping_sub(1)) == 0 {
            let k = shift + cm.trailing_zeros() as usize;
            let bit = 1_u64 << k;
            let r = r64[k];
            let g = g64[k];
            let bl = b64[k];
            let ra = mr64[k];
            let qa = ra & !SHARE_WAS_TURNING_BIT;
            let (noop, uv_ok) = eval_uv_scalar_one(r, g, bl, qa, min_u8, mat, tier, safe_uv_gb);
            if noop {
                noop_mask |= bit;
                if ra != qa {
                    wt_mask |= bit;
                }
            } else if uv_ok {
                uv_ok_mask |= bit;
            }
            continue;
        }
        let r8: &[u8; 8] = r64[shift..shift + 8].try_into().expect("8 bytes");
        let g8: &[u8; 8] = g64[shift..shift + 8].try_into().expect("8 bytes");
        let b8: &[u8; 8] = b64[shift..shift + 8].try_into().expect("8 bytes");
        let mr8: &[u16; 8] = mr64[shift..shift + 8].try_into().expect("8 u16s");
        let mut rl_arr = [0_u16; 8];
        let mut gh_arr = [0_u16; 8];
        let mut bh_arr = [0_u16; 8];
        let mut sgb_arr = [0_u8; 8];
        for k in 0..8 {
            let rk = usize::from(r8[k]);
            rl_arr[k] = tier.lo16[rk];
            gh_arr[k] = tier.hi16[usize::from(g8[k])];
            bh_arr[k] = tier.hi16[usize::from(b8[k])];
            sgb_arr[k] = safe_uv_gb[rk];
        }
        let mut noop_b = [0_u8; 8];
        let mut uv_b = [0_u8; 8];
        let mut wt_b = [0_u8; 8];
        for k in 0..8 {
            let rl = rl_arr[k];
            let gh = gh_arr[k];
            let bh = bh_arr[k];
            let gl = gh << 1;
            let bl = bh << 1;
            let u = (((u32::from(rl) * u32::from(mat.u[0])) >> 16) as u16)
                + (((u32::from(gl) * u32::from(mat.u[1])) >> 16) as u16)
                + (((u32::from(bl) * u32::from(mat.u[2])) >> 16) as u16);
            let v = (((u32::from(rl) * u32::from(mat.v[0])) >> 16) as u16)
                + (((u32::from(gl) * u32::from(mat.v[1])) >> 16) as u16)
                + (((u32::from(bl) * u32::from(mat.v[2])) >> 16) as u16);
            let d = (((u32::from(rl) * u32::from(mat.d[0])) >> 16) as u16)
                + (((u32::from(gl) * u32::from(mat.d[1])) >> 16) as u16)
                + (((u32::from(bl) * u32::from(mat.d[2])) >> 16) as u16);

            let ra = mr8[k];
            let qa = ra & 0x7FFF;
            let q5 = (qa >> 9) & 0x1F;
            let uq = (qa >> 4) & 0x1F;
            let vq = qa & 0x0F;
            let u_mid = 16640_u16 + (uq << 9);
            let v_mid = 28416_u16 + (vq << 9);
            let u_est = ((u32::from(d) * u32::from(u_mid)) >> 16) as u16;
            let v_est = ((u32::from(d) * u32::from(v_mid)) >> 16) as u16;
            let du = u.abs_diff(u_est) as i16;
            let dv = v.abs_diff(v_est) as i16;
            let mx = du.max(dv).min(16383);
            let mn = du.min(dv).min(16383);
            let l1 = mx + (mn >> 2);
            let l2 = mx - (mx >> 3) + (mn >> 1) + (mn >> 4);
            let dist_ub = l1.max(l2);
            let lim = ((u32::from(d) * 12700_u32) >> 16) as i16;
            let rk_u8 = r8[k];
            let gb = g8[k].max(b8[k]);
            let safe_ok = gb < sgb_arr[k];
            let uv_ok = safe_ok | ((d > 0) & ((dist_ub + 8) < lim));

            let ohi = gh + bh;
            let s24 = q5.saturating_sub(24);
            let s27 = q5.saturating_sub(27);
            let s28 = q5.saturating_sub(28);
            let q_half = q5 + (s24 << 3) - s24 + (s27 << 3) + (s28 << 4);
            let q_mul = if q5 <= 24 { q5 << 11 } else { q_half << 8 };
            let r_cmp = if q5 <= 24 { rl >> 1 } else { rl >> 4 };
            let rhs = (((u32::from(ohi) * u32::from(q_mul)) >> 16) as u16).saturating_add(1);
            let q5_ok = (q5 < 31) & ((q5 == 0) | (r_cmp >= rhs));
            let r_ok = rk_u8 >= min_u8;

            let pass = u8::from(uv_ok & q5_ok & r_ok);
            noop_b[k] = pass;
            uv_b[k] = u8::from(uv_ok);
            wt_b[k] = pass & u8::from((ra as i16) < 0);
        }
        let n8 = (u64::from_le_bytes(noop_b).wrapping_mul(0x0102_0408_1020_4080) >> 56) as u8;
        let u8_m = (u64::from_le_bytes(uv_b).wrapping_mul(0x0102_0408_1020_4080) >> 56) as u8;
        let w8 = (u64::from_le_bytes(wt_b).wrapping_mul(0x0102_0408_1020_4080) >> 56) as u8;
        let nm = n8 & cm;
        noop_mask |= u64::from(nm) << shift;
        uv_ok_mask |= u64::from(u8_m & cm & !nm) << shift;
        wt_mask |= u64::from(w8 & nm) << shift;
    }
    if wt_mask != 0 {
        let mr_blk: &mut [u16; 64] = (&mut band.min_ratio[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let orig_blk: &mut [FrameNumber; 64] = (&mut band.origins[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let mut clr = wt_mask;
        while clr != 0 {
            let k = clr.trailing_zeros() as usize;
            clr &= clr - 1;
            orig_blk[k] = number - 1;
            mr_blk[k] &= !SHARE_WAS_TURNING_BIT;
        }
    }
    (uv_mask & !noop_mask, uv_ok_mask)
}

/// Outlined handler for post-red `EXTREME_UV` and `PHASE_AFTER_FALLING` non-red pixels
/// (`todo_rem & meta.um`). Returns `(fall_w, slow_mask)`.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "outlined EXTREME_UV and AFTER_FALLING handler keeps hot ratio loop inside L1I"
)]
fn share_pair_todo_uv_soa(
    table: &[u32; 256],
    hot_blk: &mut [HotShare8; 64],
    orig_blk: &mut [FrameNumber; 64],
    cold_blk: &mut [ColdShare8; 64],
    mr_blk: &mut [u16; 64],
    mut mask: u64,
    proven_within_mask: u64,
    red_prev_mask: u64,
    pr64: &[u8; 64],
    pg64: &[u8; 64],
    pb64: &[u8; 64],
    r64: &[u8; 64],
    g64: &[u8; 64],
    b64: &[u8; 64],
    number: FrameNumber,
    min_u8: u8,
    lo32: &[u32; 256],
    hi32: &[u32; 256],
    uvd_bt709: &[[u64; 256]; 3],
    safe_uv_gb: &[u8; 256],
    fifth: bool,
    bt709: bool,
    meta: &mut BlockMeta,
) -> (u64, u64) {
    let mut fall_w = 0_u64;
    let mut slow_mask = 0_u64;
    while mask != 0 {
        let offset = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        let bit = 1_u64 << offset;
        let r = r64[offset];
        let g = g64[offset];
        let bl = b64[offset];
        let current = [r, g, bl];
        let ra = mr_blk[offset];
        let qa = ra & !SHARE_WAS_TURNING_BIT;
        if (SHARE_EXTREME_UV_BIT..SHARE_BMR_UNINIT).contains(&qa) {
            if bt709 {
                let was_red = ((red_prev_mask >> offset) & 1) != 0;
                let uv_bits = qa & 0x01FF;
                let (mut uv_res, mut safe_opt) = if ((proven_within_mask >> offset) & 1) != 0 {
                    (Some(true), None)
                } else {
                    let uv_excl = safe_uv_gb[usize::from(r)];
                    if g < uv_excl && bl < uv_excl {
                        (Some(true), Some(true))
                    } else {
                        (
                            fast_uv_packed_bt709_check(uvd_bt709, qa, table, current),
                            None,
                        )
                    }
                };
                if uv_res.is_none() {
                    let cur_gt_gb = r > g && r > bl;
                    let s = cur_gt_gb
                        && bt709_safe_16(
                            lo32[usize::from(r)],
                            hi32[usize::from(g)],
                            hi32[usize::from(bl)],
                            true,
                        );
                    safe_opt = Some(s);
                    if s {
                        uv_res = Some(true);
                    } else if fifth
                        && table[255] < (1_u32 << 24)
                        && let Some((far, _)) = bt709_fifth_fast_pair(
                            table,
                            if hot_blk[offset].phase == PHASE_AFTER_FALLING_COUNTERED {
                                hot_blk[offset].turning
                            } else {
                                cold_blk[offset].extreme
                            },
                            current,
                        )
                    {
                        uv_res = Some(!far);
                    }
                }
                match uv_res {
                    Some(true) => {
                        let q5 = usize::from((qa >> 9) & 0x1F);
                        #[expect(
                            clippy::needless_bitwise_bool,
                            reason = "collapse 4 short-circuit branches in EXTREME_UV fast-skip into 1 branch"
                        )]
                        let fast_noop = (r >= min_u8)
                            & !was_red
                            & (q5 < 31)
                            & ((q5 == 0)
                                | ((lo32[usize::from(r)] << 6)
                                    > u32::from(Q5_THRESH[q5])
                                        * (hi32[usize::from(g)] + hi32[usize::from(bl)])));
                        if fast_noop {
                            if ra != qa {
                                orig_blk[offset] = number - 1;
                                mr_blk[offset] = qa;
                            }
                            continue;
                        }
                        let prior = [pr64[offset], pg64[offset], pb64[offset]];
                        let h = hot_blk[offset];
                        let base_p = h.phase & PHASE_VALUE_MASK;
                        if base_p == PHASE_AFTER_FALLING_COUNTERED {
                            if was_red && prior == h.turning {
                                orig_blk[offset] = number - 1;
                            }
                            let [er, eg, eb] = light_8(table, cold_blk[offset].extreme);
                            let sr = u64::from(table[usize::from(r)]);
                            let ob = u64::from(table[usize::from(g)])
                                + u64::from(table[usize::from(bl)]);
                            if sr * (eg + eb) <= er * ob {
                                cold_blk[offset].extreme = current;
                                cold_blk[offset].extreme_frame = number;
                                hot_blk[offset].phase = PHASE_AFTER_FALLING;
                                mr_blk[offset] = SHARE_RATIO_SENTINEL;
                            }
                            continue;
                        }
                        if was_red && prior == cold_blk[offset].extreme {
                            cold_blk[offset].extreme_frame = number - 1;
                        }
                        let compute_safe_bit = || -> u8 {
                            let safe = safe_opt.unwrap_or_else(|| {
                                r > g
                                    && r > bl
                                    && bt709_safe_16(
                                        lo32[usize::from(r)],
                                        hi32[usize::from(g)],
                                        hi32[usize::from(bl)],
                                        true,
                                    )
                            });
                            if safe { PHASE_TURNING_SAFE_RED_BIT } else { 0 }
                        };
                        if base_p == PHASE_AFTER_RISING {
                            hot_blk[offset].turning = current;
                            orig_blk[offset] = number;
                            hot_blk[offset].phase =
                                PHASE_AFTER_RISING_COUNTERED | compute_safe_bit();
                            let new_q5 = encode_q5(hot_blk[offset], table);
                            let wt = if new_q5 < 31 {
                                SHARE_WAS_TURNING_BIT
                            } else {
                                0
                            };
                            mr_blk[offset] = SHARE_EXTREME_UV_BIT | (new_q5 << 9) | uv_bits | wt;
                        } else if current == h.turning {
                            hot_blk[offset].phase = base_p | compute_safe_bit();
                            orig_blk[offset] = number;
                            if q5 < 31 && ra == qa {
                                mr_blk[offset] = qa | SHARE_WAS_TURNING_BIT;
                            }
                        } else {
                            let [tr, tg, tb] = light_8(table, h.turning);
                            let sr = u64::from(table[usize::from(r)]);
                            let ob = u64::from(table[usize::from(g)])
                                + u64::from(table[usize::from(bl)]);
                            if sr * (tg + tb) <= tr * ob {
                                hot_blk[offset].turning = current;
                                hot_blk[offset].phase = base_p | compute_safe_bit();
                                orig_blk[offset] = number;
                                let new_q5 = encode_q5(hot_blk[offset], table);
                                let wt = if new_q5 < 31 {
                                    SHARE_WAS_TURNING_BIT
                                } else {
                                    0
                                };
                                mr_blk[offset] =
                                    SHARE_EXTREME_UV_BIT | (new_q5 << 9) | uv_bits | wt;
                            } else {
                                if prior == h.turning {
                                    orig_blk[offset] = number - 1;
                                }
                                if ra != qa {
                                    mr_blk[offset] = qa;
                                }
                            }
                        }
                        continue;
                    }
                    Some(false) => {
                        let cold = &mut cold_blk[offset];
                        let prior = [pr64[offset], pg64[offset], pb64[offset]];
                        if hot_blk[offset].phase == PHASE_AFTER_FALLING_COUNTERED {
                            let [er, eg, eb] = light_8(table, cold.extreme);
                            let sr = u64::from(table[usize::from(r)]);
                            let ob = u64::from(table[usize::from(g)])
                                + u64::from(table[usize::from(bl)]);
                            if was_red && prior == hot_blk[offset].turning {
                                orig_blk[offset] = number - 1;
                            }
                            if sr * (eg + eb) <= er * ob {
                                cold.extreme = current;
                                cold.extreme_frame = number;
                                hot_blk[offset].phase = PHASE_AFTER_FALLING;
                                mr_blk[offset] = SHARE_RATIO_SENTINEL;
                            } else {
                                cold.continuous_from = orig_blk[offset];
                                cold.extreme = current;
                                cold.extreme_frame = number;
                                hot_blk[offset].phase = PHASE_AFTER_FALLING;
                                fall_w |= bit;
                                mr_blk[offset] = SHARE_RATIO_SENTINEL;
                            }
                            continue;
                        }
                        if was_red && prior == cold.extreme {
                            cold.extreme_frame = number - 1;
                        }
                        hot_blk[offset].turning = cold.extreme;
                        orig_blk[offset] = cold.extreme_frame;
                        cold.extreme = current;
                        cold.extreme_frame = number;
                        hot_blk[offset].phase = PHASE_AFTER_FALLING;
                        fall_w |= bit;
                        mr_blk[offset] = SHARE_RATIO_SENTINEL;
                        continue;
                    }
                    None => {}
                }
            }
        } else if qa == SHARE_RATIO_SENTINEL && hot_blk[offset].phase == PHASE_AFTER_FALLING {
            let prior = [pr64[offset], pg64[offset], pb64[offset]];
            let turn = cold_blk[offset].extreme;
            hot_blk[offset].turning = turn;
            orig_blk[offset] = cold_blk[offset].extreme_frame;
            let new_ra = if turn[0] < min_u8 {
                hot_blk[offset].phase = PHASE_FOLDED_FALL_BIT | PHASE_BEFORE_ZERO_RED;
                if r < min_u8 {
                    hot_blk[offset].turning = current;
                    orig_blk[offset] = number;
                    SHARE_WAS_TURNING_BIT
                } else {
                    if prior == turn {
                        orig_blk[offset] = number - 1;
                    }
                    0
                }
            } else if r < min_u8 {
                hot_blk[offset].turning = current;
                orig_blk[offset] = number;
                hot_blk[offset].phase = PHASE_FOLDED_FALL_BIT | PHASE_BEFORE_ZERO_RED;
                SHARE_WAS_TURNING_BIT
            } else {
                hot_blk[offset].phase = PHASE_FOLDED_FALL_BIT | PHASE_BEFORE_NOT_RED;
                let s_r = u64::from(table[usize::from(r)]);
                let s_o = u64::from(table[usize::from(g)]) + u64::from(table[usize::from(bl)]);
                let [tr, tg, tb] = light_8(table, turn);
                let to = tg + tb;
                if s_r * to <= tr * s_o {
                    hot_blk[offset].turning = current;
                    orig_blk[offset] = number;
                    let q_base = if r == g && g == bl {
                        2048
                    } else {
                        ratio_upper_bound_4096(s_r, s_o)
                    };
                    if q_base < SHARE_EXTREME_UV_BIT {
                        q_base | SHARE_WAS_TURNING_BIT
                    } else {
                        SHARE_RATIO_SENTINEL
                    }
                } else {
                    if prior == turn {
                        orig_blk[offset] = number - 1;
                    }
                    if turn[0] == turn[1] && turn[1] == turn[2] {
                        2048
                    } else {
                        ratio_upper_bound_4096(tr, to)
                    }
                }
            };
            mr_blk[offset] = new_ra;
            meta.update(ra, new_ra, bit);
            continue;
        }
        slow_mask |= bit;
    }
    (fall_w, slow_mask)
}

/// Outlined slow non-red fallback on `SoA` planes.
#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "outlined slow non-red SoA fallback keeps hot ratio loop compact"
)]
fn share_pair_todo_nonred_slow_soa(
    band: &mut ShareBand<'_>,
    base: usize,
    mut slow_mask: u64,
    pr64: &[u8; 64],
    pg64: &[u8; 64],
    pb64: &[u8; 64],
    r64: &[u8; 64],
    g64: &[u8; 64],
    b64: &[u8; 64],
    number: FrameNumber,
    min_nz: usize,
    uvd: &[[u64; 3]; 3],
    fifth: bool,
    bt709: bool,
    flat_low: u8,
    clamped_red_uv: &[u16; 256],
    cache: &mut BeyondCache,
    meta: &mut BlockMeta,
) -> bool {
    let mut any = false;
    let red_prev_mask = band.red_block_prev(base >> 6);
    while slow_mask != 0 {
        let offset = slow_mask.trailing_zeros() as usize;
        slow_mask &= slow_mask - 1;
        let bit = 1_u64 << offset;
        let i = base + offset;
        let prior = [pr64[offset], pg64[offset], pb64[offset]];
        let r = r64[offset];
        let g = g64[offset];
        let bl = b64[offset];
        let current = [r, g, bl];
        let ra = band.min_ratio[i];
        let qa = ra & !SHARE_WAS_TURNING_BIT;
        let mut handled_inline = false;
        if (SHARE_EXTREME_UV_BIT..SHARE_BMR_UNINIT).contains(&qa)
            && band.hot[i].phase != PHASE_AFTER_FALLING_COUNTERED
        {
            let was_red = ((red_prev_mask >> offset) & 1) != 0;
            let (handled, em, _d) =
                share_pair_extreme_uv_exact(band, i, number, prior, current, ra, qa, uvd, was_red);
            if handled {
                any |= em;
                handled_inline = true;
            }
        } else if band.hot[i].phase == PHASE_AFTER_FALLING_COUNTERED {
            let ext = band.cold[i].extreme;
            let turn = band.hot[i].turning;
            let s_r = u64::from(band.table[usize::from(r)]);
            let s_o =
                u64::from(band.table[usize::from(g)]) + u64::from(band.table[usize::from(bl)]);
            let [er, eg, eb] = light_8(band.table, ext);
            if s_r * (eg + eb) <= er * s_o {
                if prior == turn {
                    band.origins[i] = number - 1;
                }
                band.cold[i].extreme = current;
                band.cold[i].extreme_frame = number;
                band.hot[i].phase = PHASE_AFTER_FALLING;
                if ra != SHARE_RATIO_SENTINEL {
                    band.min_ratio[i] = SHARE_RATIO_SENTINEL;
                }
                handled_inline = true;
            } else {
                let [tr, tg, tb] = light_8(band.table, turn);
                let turn_is_red = tr > 0 && tr >= 4 * (tg + tb);
                let mut far_handled = !turn_is_red;
                let mut fell = false;
                if turn_is_red
                    && fifth
                    && bt709
                    && band.table[255] < (1_u32 << 24)
                    && let Some((far, _)) = bt709_fifth_fast_pair(band.table, turn, current)
                {
                    far_handled = true;
                    fell = far;
                }
                if far_handled {
                    if prior == ext {
                        band.cold[i].extreme_frame = number - 1;
                    }
                    if prior == turn {
                        band.origins[i] = number - 1;
                    }
                    if fell {
                        band.cold[i].continuous_from = band.origins[i];
                        band.cold[i].extreme = current;
                        band.cold[i].extreme_frame = number;
                        band.hot[i].phase = PHASE_AFTER_FALLING;
                        band.emit_transition(i, Direction::Falling);
                        any = true;
                    } else if s_r * (tg + tb) >= tr * s_o {
                        band.hot[i].turning = current;
                        band.origins[i] = number;
                    }
                    if fell && ra != SHARE_RATIO_SENTINEL {
                        band.min_ratio[i] = SHARE_RATIO_SENTINEL;
                    }
                    handled_inline = true;
                }
            }
        }
        if !handled_inline {
            any |= share_pair_slow_one(
                band,
                i,
                number,
                prior,
                current,
                false,
                ra,
                min_nz,
                uvd,
                fifth,
                bt709,
                flat_low,
                clamped_red_uv,
                cache,
            );
        }
        let new_ra = band.min_ratio[i];
        if new_ra != ra {
            meta.update(ra, new_ra, bit);
        }
    }
    any
}

/// Phase-split `SoA` non-red handler: peels off new-dark and zero-red pixels via 16-wide SSE2
/// bitmasks, runs the compact zero-spill idle ratio updater on `!(meta.dm | meta.um)`, and
/// dispatches dark wake-ups and post-red `EXTREME_UV`/`AFTER_FALLING` to outlined cold helpers.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "phase-split SoA non-red dispatcher keeps hot idle ratio loop register-clean"
)]
fn share_pair_todo_nonred_soa(
    band: &mut ShareBand<'_>,
    base: usize,
    todo_mask: u64,
    proven_within_mask: u64,
    skip_dark_and_zero_r: bool,
    pr64: &[u8; 64],
    pg64: &[u8; 64],
    pb64: &[u8; 64],
    r64: &[u8; 64],
    g64: &[u8; 64],
    b64: &[u8; 64],
    number: FrameNumber,
    min_nz: usize,
    min_u8: u8,
    strict: u8,
    lo32: &[u32; 256],
    hi32: &[u32; 256],
    uvd_bt709: &[[u64; 256]; 3],
    safe_uv_gb: &[u8; 256],
    uvd: &[[u64; 3]; 3],
    fifth: bool,
    bt709: bool,
    flat_low: u8,
    clamped_red_uv: &[u16; 256],
    cache: &mut BeyondCache,
    meta: &mut BlockMeta,
) -> bool {
    let mut fall_w = 0_u64;
    let mut slow_mask = 0_u64;
    let red_prev_mask = band.red_block_prev(base >> 6);
    {
        let table = band.table;
        let mr_blk: &mut [u16; 64] = (&mut band.min_ratio[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let hot_blk: &mut [HotShare8; 64] = (&mut band.hot[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let orig_blk: &mut [FrameNumber; 64] = (&mut band.origins[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let cold_blk: &mut [ColdShare8; 64] = (&mut band.cold[base..base + 64])
            .try_into()
            .expect("64-pixel block");

        // 1. Peel off all newly dark pixels via 16-wide SSE2 bitmask (skip pixels already proven
        // non-dark by `filter_uv_one_soa` or `filter_nonred_one_soa`).
        let dark_cand = todo_mask & !proven_within_mask;
        let todo_rem = if !skip_dark_and_zero_r && min_u8 != 0 && dark_cand != 0 {
            let mut todo_dark = eval_still_dark_soa(r64, g64, b64, dark_cand, min_u8);
            let rem = todo_mask & !todo_dark;
            while todo_dark != 0 {
                let offset = todo_dark.trailing_zeros() as usize;
                todo_dark &= todo_dark - 1;
                let bit = 1_u64 << offset;
                if hot_blk[offset].phase != PHASE_DARK {
                    hot_blk[offset] = HotShare8::default();
                    orig_blk[offset] = 0;
                    cold_blk[offset] = ColdShare8 {
                        continuous_from: number,
                        ..ColdShare8::default()
                    };
                }
                let ra = mr_blk[offset];
                if ra != SHARE_DARK {
                    mr_blk[offset] = SHARE_DARK;
                    meta.update(ra, SHARE_DARK, bit);
                }
            }
            if rem == 0 {
                return false;
            }
            rem
        } else {
            todo_mask
        };

        // Partition remaining non-dark pixels by exact pre-update phase masks.
        let todo_idle = todo_rem & !(meta.dm | meta.um);
        let todo_dark_wake = todo_rem & meta.dm;
        let todo_uv = todo_rem & meta.um;

        // 2. Peel off zero-red non-dark idle pixels via 1-cache-line SSE2 `r < min_u8`.
        if todo_idle != 0 {
            let todo_ratio = if !skip_dark_and_zero_r && min_u8 != 0 {
                let mut todo_zero_r = eval_min_r_only_soa(r64, todo_idle, min_u8);
                let rem = todo_idle & !todo_zero_r;
                while todo_zero_r != 0 {
                    let offset = todo_zero_r.trailing_zeros() as usize;
                    todo_zero_r &= todo_zero_r - 1;
                    let bit = 1_u64 << offset;
                    hot_blk[offset].turning = [r64[offset], g64[offset], b64[offset]];
                    orig_blk[offset] = number;
                    hot_blk[offset].phase = (hot_blk[offset].phase & 8) | PHASE_BEFORE_ZERO_RED;
                    let ra = mr_blk[offset];
                    if ra != SHARE_WAS_TURNING_BIT {
                        mr_blk[offset] = SHARE_WAS_TURNING_BIT;
                        meta.update(ra, SHARE_WAS_TURNING_BIT, bit);
                    }
                }
                rem
            } else {
                todo_idle
            };
            if todo_ratio != 0 {
                slow_mask |= share_pair_todo_ratio_soa(
                    table, hot_blk, orig_blk, mr_blk, todo_ratio, pr64, pg64, pb64, r64, g64, b64,
                    number, min_u8, strict, meta,
                );
            }
        }

        // 3. Dark wake-ups (`PHASE_DARK -> non-dark`).
        if todo_dark_wake != 0 {
            slow_mask |= share_pair_todo_dark_wake_soa(
                table,
                hot_blk,
                orig_blk,
                cold_blk,
                mr_blk,
                todo_dark_wake,
                pr64,
                pg64,
                pb64,
                r64,
                g64,
                b64,
                number,
                min_u8,
                meta,
            );
        }

        // 4. Post-red `EXTREME_UV` and `PHASE_AFTER_FALLING`.
        if todo_uv != 0 {
            let (fw, sm) = share_pair_todo_uv_soa(
                table,
                hot_blk,
                orig_blk,
                cold_blk,
                mr_blk,
                todo_uv,
                proven_within_mask,
                red_prev_mask,
                pr64,
                pg64,
                pb64,
                r64,
                g64,
                b64,
                number,
                min_u8,
                lo32,
                hi32,
                uvd_bt709,
                safe_uv_gb,
                fifth,
                bt709,
                meta,
            );
            fall_w |= fw;
            slow_mask |= sm;
        }
    }

    let mut any = false;
    if fall_w != 0 {
        any = true;
        if let Some(fall) = band.fall.as_deref_mut() {
            fall[base >> 6] |= fall_w;
        } else {
            let mut m = fall_w;
            while m != 0 {
                let k = m.trailing_zeros() as usize;
                m &= m - 1;
                band.transitions[base + k] = Some(Direction::Falling);
            }
        }
    }
    if slow_mask != 0 {
        any |= share_pair_todo_nonred_slow_soa(
            band,
            base,
            slow_mask,
            pr64,
            pg64,
            pb64,
            r64,
            g64,
            b64,
            number,
            min_nz,
            uvd,
            fifth,
            bt709,
            flat_low,
            clamped_red_uv,
            cache,
            meta,
        );
    }
    any
}

/// Outlined red-only `SoA` handler for a single detector (`red_a` or `red_b`).
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::similar_names,
    reason = "outlined single-detector SoA saturated-red handler keeps share_pair_with_tables_soa lean"
)]
fn share_pair_red_one_soa(
    band: &mut ShareBand<'_>,
    base: usize,
    mut red_mask: u64,
    pr64: &[u8; 64],
    pg64: &[u8; 64],
    pb64: &[u8; 64],
    r64: &[u8; 64],
    g64: &[u8; 64],
    b64: &[u8; 64],
    number: FrameNumber,
    min_nz: usize,
    min_u8: u8,
    uvd: &[[u64; 3]; 3],
    fifth: bool,
    bt709: bool,
    flat_low: u8,
    clamped_red_uv: &[u16; 256],
    q_far_excl: &[u16; 256],
    cache: &mut BeyondCache,
    meta: &mut BlockMeta,
) -> bool {
    let mut any = false;
    let mut rise_w = 0_u64;
    let mut slow_mask = 0_u64;
    {
        let hot_blk: &mut [HotShare8; 64] = (&mut band.hot[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let cold_blk: &mut [ColdShare8; 64] = (&mut band.cold[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let orig_blk: &mut [FrameNumber; 64] = (&mut band.origins[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let mr_blk: &mut [u16; 64] = (&mut band.min_ratio[base..base + 64])
            .try_into()
            .expect("64-pixel block");
        let table = band.table;
        while red_mask != 0 {
            let offset = red_mask.trailing_zeros() as usize;
            red_mask &= red_mask - 1;
            let old_ra = mr_blk[offset];
            let prior = [pr64[offset], pg64[offset], pb64[offset]];
            let current = [r64[offset], g64[offset], b64[offset]];
            let (handled, _d, em) = try_red_jitter_fast(
                &mut hot_blk[offset],
                &mut cold_blk[offset],
                &mut orig_blk[offset],
                &mut mr_blk[offset],
                table,
                number,
                prior,
                current,
                min_u8,
                flat_low,
                clamped_red_uv,
                q_far_excl,
                fifth,
                bt709,
            );
            if handled {
                let new_ra = mr_blk[offset];
                if new_ra != old_ra {
                    meta.update(old_ra, new_ra, 1_u64 << offset);
                }
                if em {
                    rise_w |= 1_u64 << offset;
                }
            } else {
                slow_mask |= 1_u64 << offset;
            }
        }
    }
    if rise_w != 0 {
        any = true;
        if let Some(rise) = band.rise.as_deref_mut() {
            rise[base >> 6] |= rise_w;
        } else {
            let mut m = rise_w;
            while m != 0 {
                let k = m.trailing_zeros() as usize;
                m &= m - 1;
                band.transitions[base + k] = Some(Direction::Rising);
            }
        }
    }
    if slow_mask != 0 {
        meta.full_rescan = true;
        meta.changed = true;
        while slow_mask != 0 {
            let offset = slow_mask.trailing_zeros() as usize;
            slow_mask &= slow_mask - 1;
            let i = base + offset;
            let ra = band.min_ratio[i];
            let prior = [pr64[offset], pg64[offset], pb64[offset]];
            let current = [r64[offset], g64[offset], b64[offset]];
            any |= share_pair_slow_one(
                band,
                i,
                number,
                prior,
                current,
                true,
                ra,
                min_nz,
                uvd,
                fifth,
                bt709,
                flat_low,
                clamped_red_uv,
                cache,
            );
        }
    }
    any
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    clippy::many_single_char_names,
    reason = "outlined short-block SoA tail keeps share_pair_with_tables_soa inside L1I"
)]
fn share_pair_short_block_soa(
    number: FrameNumber,
    block: usize,
    base: usize,
    len: usize,
    mut rem: u64,
    before_r: &[u8],
    before_g: &[u8],
    before_b: &[u8],
    now_r: &[u8],
    now_g: &[u8],
    now_b: &[u8],
    a: &mut ShareBand<'_>,
    b: &mut ShareBand<'_>,
    tables: &SharePairTables,
    uvd_a: &[[u64; 3]; 3],
    uvd_b: &[[u64; 3]; 3],
    fifth_a: bool,
    fifth_b: bool,
    bt709_a: bool,
    bt709_b: bool,
    cache_a: &mut BeyondCache,
    cache_b: &mut BeyondCache,
) -> (bool, bool) {
    let mut any_a = false;
    let mut any_b = false;
    let no_red_a = a.no_red_now;
    let no_red_b = b.no_red_now;
    while rem != 0 {
        let offset = rem.trailing_zeros() as usize;
        rem &= rem - 1;
        let i = base + offset;
        let prior = [before_r[i], before_g[i], before_b[i]];
        let current = [now_r[i], now_g[i], now_b[i]];
        let ra = a.min_ratio[i];
        let rb = b.min_ratio[i];
        any_a |= share_pair_slow_one(
            a,
            i,
            number,
            prior,
            current,
            !no_red_a && a.is_red_now(i),
            ra,
            tables.min_a,
            uvd_a,
            fifth_a,
            bt709_a,
            tables.flat_low_a,
            &tables.clamped_red_uv_a,
            cache_a,
        );
        any_b |= share_pair_slow_one(
            b,
            i,
            number,
            prior,
            current,
            !no_red_b && b.is_red_now(i),
            rb,
            tables.min_b,
            uvd_b,
            fifth_b,
            bt709_b,
            tables.flat_low_b,
            &tables.clamped_red_uv_b,
            cache_b,
        );
    }
    if let (Some(bmr), Some(dm), Some(um)) = (
        a.block_max_ratio.as_deref_mut(),
        a.block_dark_mask.as_deref_mut(),
        a.block_uv_mask.as_deref_mut(),
    ) {
        let (m, d, u) = compute_block_ratio_summary(&a.min_ratio[base..base + len]);
        bmr[block] = m;
        dm[block] = d;
        um[block] = u;
    }
    if let (Some(bmr), Some(dm), Some(um)) = (
        b.block_max_ratio.as_deref_mut(),
        b.block_dark_mask.as_deref_mut(),
        b.block_uv_mask.as_deref_mut(),
    ) {
        let (m, d, u) = compute_block_ratio_summary(&b.min_ratio[base..base + len]);
        bmr[block] = m;
        dm[block] = d;
        um[block] = u;
    }
    (any_a, any_b)
}

/// Structure-of-Arrays variant of [`share_pair_with_tables`], reading contiguous `(r, g, b)`
/// tile planes directly with 16-wide baseline-SSE2 filtering and phase-split non-red handling.
#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::similar_names,
    clippy::many_single_char_names,
    reason = "paired two-table SoA red share fast path with unchanged-block and SSE2 ratio pruning"
)]
pub(crate) fn share_pair_with_tables_soa(
    number: FrameNumber,
    before_r: &[u8],
    before_g: &[u8],
    before_b: &[u8],
    now_r: &[u8],
    now_g: &[u8],
    now_b: &[u8],
    changed_mask: Option<&[u64]>,
    a: &mut ShareBand<'_>,
    b: &mut ShareBand<'_>,
    tables: &SharePairTables,
    cache_a: &mut BeyondCache,
    cache_b: &mut BeyondCache,
) -> (bool, bool) {
    let uvd_a = a.photometer.uvd_matrix();
    let uvd_b = b.photometer.uvd_matrix();
    let fifth_a = a.distance.numerator == 1 && a.distance.denominator == 5;
    let fifth_b = b.distance.numerator == 1 && b.distance.denominator == 5;
    if !tables.fast_16 {
        let before: Vec<[u8; 3]> = (0..now_r.len())
            .map(|i| [before_r[i], before_g[i], before_b[i]])
            .collect();
        let now: Vec<[u8; 3]> = (0..now_r.len())
            .map(|i| [now_r[i], now_g[i], now_b[i]])
            .collect();
        return share_pair_slow_tables(
            number,
            &before,
            &now,
            changed_mask,
            a,
            b,
            tables,
            uvd_a,
            uvd_b,
            fifth_a,
            fifth_b,
            cache_a,
            cache_b,
        );
    }
    let min_a = tables.min_a;
    let min_b = tables.min_b;
    let strict_a = tables.strict_a;
    let strict_b = tables.strict_b;
    let bt709_a = a.photometer.primaries() == Primaries::Bt709 && fifth_a;
    let bt709_b = b.photometer.primaries() == Primaries::Bt709 && fifth_b;
    let no_red_a = a.no_red_now;
    let no_red_b = b.no_red_now;
    let b_subset_a = tables.b_red_subset_of_a;
    let min_ok = tables.min_ok;
    let min_a_u8 = tables.min_a_u8;
    let min_b_u8 = tables.min_b_u8;
    let mut any_a = false;
    let mut any_b = false;
    let pixels = now_r.len();
    let num_blocks = pixels.div_ceil(64);

    for block in 0..num_blocks {
        let base = block * 64;
        let len = (pixels - base).min(64);
        let mask = if let Some(masks) = changed_mask {
            masks[block]
        } else {
            let mut flags = [0_u8; 64];
            for (k, slot) in flags.iter_mut().take(len).enumerate() {
                let idx = base + k;
                #[expect(
                    clippy::needless_bitwise_bool,
                    reason = "branchless SSE2-friendly SoA change detection"
                )]
                let diff = (before_r[idx] != now_r[idx])
                    | (before_g[idx] != now_g[idx])
                    | (before_b[idx] != now_b[idx]);
                *slot = u8::from(diff);
            }
            pack_flags_64(&flags, len)
        };
        if mask == 0 {
            continue;
        }
        if !(min_ok && len == 64) {
            let (ea, eb) = share_pair_short_block_soa(
                number, block, base, len, mask, before_r, before_g, before_b, now_r, now_g, now_b,
                a, b, tables, &uvd_a, &uvd_b, fifth_a, fifth_b, bt709_a, bt709_b, cache_a, cache_b,
            );
            any_a |= ea;
            any_b |= eb;
            continue;
        }
        let pr64: &[u8; 64] = before_r[base..base + 64]
            .try_into()
            .expect("64-pixel block");
        let pg64: &[u8; 64] = before_g[base..base + 64]
            .try_into()
            .expect("64-pixel block");
        let pb64: &[u8; 64] = before_b[base..base + 64]
            .try_into()
            .expect("64-pixel block");
        let r64: &[u8; 64] = now_r[base..base + 64].try_into().expect("64-pixel block");
        let g64: &[u8; 64] = now_g[base..base + 64].try_into().expect("64-pixel block");
        let b64: &[u8; 64] = now_b[base..base + 64].try_into().expect("64-pixel block");

        let red_mask_a = if no_red_a { 0 } else { a.red_block_now(block) };
        let red_mask_b = if no_red_b || (b_subset_a && red_mask_a == 0) {
            0
        } else {
            b.red_block_now(block)
        };
        let red_a = mask & red_mask_a;
        let red_b = mask & red_mask_b;
        let non_red_a = mask & !red_a;
        let non_red_b = mask & !red_b;

        let (bmr_a, dark_a, uv_a) = match (
            a.block_max_ratio.as_deref_mut(),
            a.block_dark_mask.as_deref_mut(),
            a.block_uv_mask.as_deref_mut(),
        ) {
            (Some(bmr), Some(dm), Some(um)) => {
                if bmr[block] == SHARE_BMR_UNINIT {
                    let (m, d, u) = compute_block_ratio_summary(&a.min_ratio[base..base + 64]);
                    bmr[block] = m;
                    dm[block] = d;
                    um[block] = u;
                }
                (bmr[block], dm[block], um[block])
            }
            _ => compute_block_ratio_summary(&a.min_ratio[base..base + 64]),
        };
        let (bmr_b, dark_b, uv_b) = match (
            b.block_max_ratio.as_deref_mut(),
            b.block_dark_mask.as_deref_mut(),
            b.block_uv_mask.as_deref_mut(),
        ) {
            (Some(bmr), Some(dm), Some(um)) => {
                if bmr[block] == SHARE_BMR_UNINIT {
                    let (m, d, u) = compute_block_ratio_summary(&b.min_ratio[base..base + 64]);
                    bmr[block] = m;
                    dm[block] = d;
                    um[block] = u;
                }
                (bmr[block], dm[block], um[block])
            }
            _ => compute_block_ratio_summary(&b.min_ratio[base..base + 64]),
        };
        let mut meta_a = BlockMeta {
            bmr: bmr_a,
            dm: dark_a,
            um: uv_a,
            changed: false,
            bmr_rescan: false,
            full_rescan: false,
        };
        let mut meta_b = BlockMeta {
            bmr: bmr_b,
            dm: dark_b,
            um: uv_b,
            changed: false,
            bmr_rescan: false,
            full_rescan: false,
        };
        let bmr_qa = bmr_a & !SHARE_WAS_TURNING_BIT;
        let bmr_qb = bmr_b & !SHARE_WAS_TURNING_BIT;
        let may_have_wt_a = (bmr_a & SHARE_WAS_TURNING_BIT) != 0;
        let may_have_wt_b = (bmr_b & SHARE_WAS_TURNING_BIT) != 0;

        if (non_red_a | non_red_b) != 0 {
            let mut wake_a = non_red_a & uv_a;
            let mut wake_b = non_red_b & uv_b;
            let mut proven_uv_a = 0_u64;
            let mut proven_uv_b = 0_u64;
            if (wake_a | wake_b) != 0 {
                if wake_a != 0 && fifth_a {
                    let (rem_u, p_u) = filter_uv_one_soa(
                        a,
                        base,
                        block,
                        r64,
                        g64,
                        b64,
                        wake_a,
                        min_a_u8,
                        tables.uv_mat_a,
                        &tables.uv_bright_a,
                        &tables.uv_dark_a,
                        tables.uv_dark_limit_a,
                        &tables.safe_uv_gb_a,
                        number,
                    );
                    wake_a = rem_u;
                    proven_uv_a = p_u;
                }
                if wake_b != 0 && fifth_b {
                    let (rem_u, p_u) = filter_uv_one_soa(
                        b,
                        base,
                        block,
                        r64,
                        g64,
                        b64,
                        wake_b,
                        min_b_u8,
                        tables.uv_mat_b,
                        &tables.uv_bright_b,
                        &tables.uv_dark_b,
                        tables.uv_dark_limit_b,
                        &tables.safe_uv_gb_b,
                        number,
                    );
                    wake_b = rem_u;
                    proven_uv_b = p_u;
                }
            }
            let non_uv_a = non_red_a & !uv_a;
            let non_uv_b = non_red_b & !uv_b;
            let dark_ch_a = non_uv_a & dark_a;
            let dark_ch_b = non_uv_b & dark_b;
            if min_a_u8 == min_b_u8 {
                let dark_ch_u = dark_ch_a | dark_ch_b;
                if dark_ch_u != 0 {
                    // Still-dark pixels emit no transitions and defer `cold.continuous_from`
                    // until wake-up (`number - 1`), avoiding 24 MiB `cold` writes on dark jitter.
                    // Invariant: while a pixel stays in `PHASE_DARK` across `[d, wake - 1]`, it
                    // emits zero transitions so `Cohorts::history[0].date < d <= wake - 1`, making
                    // `history[0].date < continuous_from.max(from)` identical for every `from >= 1`.
                    let sd = eval_still_dark_soa(r64, g64, b64, dark_ch_u, min_a_u8);
                    wake_a |= dark_ch_a & !sd;
                    wake_b |= dark_ch_b & !sd;
                }
            } else {
                if dark_ch_a != 0 {
                    let sd = eval_still_dark_soa(r64, g64, b64, dark_ch_a, min_a_u8);
                    wake_a |= dark_ch_a & !sd;
                }
                if dark_ch_b != 0 {
                    let sd = eval_still_dark_soa(r64, g64, b64, dark_ch_b, min_b_u8);
                    wake_b |= dark_ch_b & !sd;
                }
            }
            let lit_a = non_uv_a & !dark_a;
            let lit_b = non_uv_b & !dark_b;
            let eval_safe_dispatch =
                |lit: u64, bmr_q: u16, min_r_lim: u8, safe_gb: &[u8; 256], strict_lim: u8| -> u64 {
                    if bmr_q == 2048 {
                        eval_gt_gb_strict_soa(r64, g64, b64, lit, strict_lim)
                    } else {
                        eval_safe_gb_soa(r64, g64, b64, lit, min_r_lim, safe_gb)
                    }
                };
            let (rem_a, rem_b) = if lit_a != 0
                && lit_b != 0
                && bmr_qa < SHARE_EXTREME_UV_BIT
                && bmr_qb < SHARE_EXTREME_UV_BIT
            {
                let lit_union = lit_a | lit_b;
                if bmr_qa == 0 && bmr_qb == 0 {
                    let fail_mask = eval_min_r_only_soa(r64, lit_union, min_a_u8.max(min_b_u8));
                    let pass_a = lit_a & !fail_mask;
                    let pass_b = lit_b & !fail_mask;
                    if pass_a != 0 && may_have_wt_a {
                        clear_was_turning_block(a, base, pass_a, number, &mut meta_a);
                    }
                    if pass_b != 0 && may_have_wt_b {
                        clear_was_turning_block(b, base, pass_b, number, &mut meta_b);
                    }
                    if min_a_u8 == min_b_u8 {
                        wake_a |= lit_a & fail_mask;
                        wake_b |= lit_b & fail_mask;
                        (0, 0)
                    } else {
                        (lit_a & fail_mask, lit_b & fail_mask)
                    }
                } else {
                    let fail_mask = if bmr_qa == 0 {
                        let bi = q_bucket(bmr_qb);
                        eval_safe_dispatch(
                            lit_union,
                            bmr_qb,
                            tables.min_r_b_only[bi].max(min_a_u8),
                            &tables.safe_gb_b_only[bi],
                            strict_b.max(min_a_u8).max(min_b_u8),
                        )
                    } else if bmr_qb == 0 {
                        let bi = q_bucket(bmr_qa);
                        eval_safe_dispatch(
                            lit_union,
                            bmr_qa,
                            tables.min_r_a_only[bi].max(min_b_u8),
                            &tables.safe_gb_a_only[bi],
                            strict_a.max(min_a_u8).max(min_b_u8),
                        )
                    } else {
                        let bmr_max = bmr_qa.max(bmr_qb);
                        let bi = q_bucket(bmr_max);
                        eval_safe_dispatch(
                            lit_union,
                            bmr_max,
                            tables.min_r_both[bi],
                            &tables.safe_gb_both[bi],
                            strict_a.max(strict_b).max(min_a_u8).max(min_b_u8),
                        )
                    };
                    let pass_a = lit_a & !fail_mask;
                    let pass_b = lit_b & !fail_mask;
                    if pass_a != 0 && may_have_wt_a {
                        clear_was_turning_block(a, base, pass_a, number, &mut meta_a);
                    }
                    if pass_b != 0 && may_have_wt_b {
                        clear_was_turning_block(b, base, pass_b, number, &mut meta_b);
                    }
                    (lit_a & fail_mask, lit_b & fail_mask)
                }
            } else {
                let ra_rem = if lit_a == 0 {
                    0
                } else if bmr_qa < SHARE_EXTREME_UV_BIT {
                    if bmr_qa == 0 {
                        let fail = eval_min_r_only_soa(r64, lit_a, min_a_u8);
                        let pass = lit_a & !fail;
                        if pass != 0 && may_have_wt_a {
                            clear_was_turning_block(a, base, pass, number, &mut meta_a);
                        }
                        wake_a |= fail;
                        0
                    } else {
                        let bi = q_bucket(bmr_qa);
                        let fail = eval_safe_dispatch(
                            lit_a,
                            bmr_qa,
                            tables.min_r_a_only[bi],
                            &tables.safe_gb_a_only[bi],
                            strict_a.max(min_a_u8),
                        );
                        let pass = lit_a & !fail;
                        if pass != 0 && may_have_wt_a {
                            clear_was_turning_block(a, base, pass, number, &mut meta_a);
                        }
                        fail
                    }
                } else {
                    lit_a
                };
                let rb_rem = if lit_b == 0 {
                    0
                } else if bmr_qb < SHARE_EXTREME_UV_BIT {
                    if bmr_qb == 0 {
                        let fail = eval_min_r_only_soa(r64, lit_b, min_b_u8);
                        let pass = lit_b & !fail;
                        if pass != 0 && may_have_wt_b {
                            clear_was_turning_block(b, base, pass, number, &mut meta_b);
                        }
                        wake_b |= fail;
                        0
                    } else {
                        let bi = q_bucket(bmr_qb);
                        let fail = eval_safe_dispatch(
                            lit_b,
                            bmr_qb,
                            tables.min_r_b_only[bi],
                            &tables.safe_gb_b_only[bi],
                            strict_b.max(min_b_u8),
                        );
                        let pass = lit_b & !fail;
                        if pass != 0 && may_have_wt_b {
                            clear_was_turning_block(b, base, pass, number, &mut meta_b);
                        }
                        fail
                    }
                } else {
                    lit_b
                };
                (ra_rem, rb_rem)
            };
            let wt_a_now = (meta_a.bmr & SHARE_WAS_TURNING_BIT) != 0;
            let wt_b_now = (meta_b.bmr & SHARE_WAS_TURNING_BIT) != 0;
            let mut ma = wake_a;
            let mut mb = wake_b;
            let mut skip_dz_a = false;
            let mut skip_dz_b = false;
            if rem_a != 0 && rem_b != 0 {
                let (fa, fb) = filter_nonred_both_soa(
                    a, b, base, r64, g64, b64, rem_a, rem_b, min_a_u8, min_b_u8, strict_a,
                    strict_b, tables, wt_a_now, wt_b_now, number,
                );
                ma |= fa;
                mb |= fb;
            } else if rem_a != 0 {
                let (fa, all_r_ge) = filter_nonred_one_soa(
                    a,
                    base,
                    r64,
                    g64,
                    b64,
                    rem_a,
                    min_a_u8,
                    strict_a,
                    &tables.lo32_a,
                    &tables.hi32_a,
                    tables.dark_exact_limit_a,
                    wt_a_now,
                    number,
                );
                ma |= fa;
                skip_dz_a = wake_a == 0 && all_r_ge;
            } else if rem_b != 0 {
                let (fb, all_r_ge) = filter_nonred_one_soa(
                    b,
                    base,
                    r64,
                    g64,
                    b64,
                    rem_b,
                    min_b_u8,
                    strict_b,
                    &tables.lo32_b,
                    &tables.hi32_b,
                    tables.dark_exact_limit_b,
                    wt_b_now,
                    number,
                );
                mb |= fb;
                skip_dz_b = wake_b == 0 && all_r_ge;
            }
            if ma != 0 {
                any_a |= share_pair_todo_nonred_soa(
                    a,
                    base,
                    ma,
                    proven_uv_a,
                    skip_dz_a,
                    pr64,
                    pg64,
                    pb64,
                    r64,
                    g64,
                    b64,
                    number,
                    min_a,
                    min_a_u8,
                    strict_a,
                    &tables.lo32_a,
                    &tables.hi32_a,
                    &tables.uvd_bt709_a,
                    &tables.safe_uv_gb_a,
                    &uvd_a,
                    fifth_a,
                    bt709_a,
                    tables.flat_low_a,
                    &tables.clamped_red_uv_a,
                    cache_a,
                    &mut meta_a,
                );
            }
            if mb != 0 {
                any_b |= share_pair_todo_nonred_soa(
                    b,
                    base,
                    mb,
                    proven_uv_b,
                    skip_dz_b,
                    pr64,
                    pg64,
                    pb64,
                    r64,
                    g64,
                    b64,
                    number,
                    min_b,
                    min_b_u8,
                    strict_b,
                    &tables.lo32_b,
                    &tables.hi32_b,
                    &tables.uvd_bt709_b,
                    &tables.safe_uv_gb_b,
                    &uvd_b,
                    fifth_b,
                    bt709_b,
                    tables.flat_low_b,
                    &tables.clamped_red_uv_b,
                    cache_b,
                    &mut meta_b,
                );
            }
        }
        if red_a != 0 {
            any_a |= share_pair_red_one_soa(
                a,
                base,
                red_a,
                pr64,
                pg64,
                pb64,
                r64,
                g64,
                b64,
                number,
                min_a,
                min_a_u8,
                &uvd_a,
                fifth_a,
                bt709_a,
                tables.flat_low_a,
                &tables.clamped_red_uv_a,
                &tables.q_far_excl_a,
                cache_a,
                &mut meta_a,
            );
        }
        if red_b != 0 {
            any_b |= share_pair_red_one_soa(
                b,
                base,
                red_b,
                pr64,
                pg64,
                pb64,
                r64,
                g64,
                b64,
                number,
                min_b,
                min_b_u8,
                &uvd_b,
                fifth_b,
                bt709_b,
                tables.flat_low_b,
                &tables.clamped_red_uv_b,
                &tables.q_far_excl_b,
                cache_b,
                &mut meta_b,
            );
        }
        if meta_a.changed
            && let (Some(bmr), Some(dm), Some(um)) = (
                a.block_max_ratio.as_deref_mut(),
                a.block_dark_mask.as_deref_mut(),
                a.block_uv_mask.as_deref_mut(),
            )
        {
            if meta_a.full_rescan {
                let (m, d, u) = compute_block_ratio_summary(&a.min_ratio[base..base + 64]);
                bmr[block] = m;
                dm[block] = d;
                um[block] = u;
            } else {
                if meta_a.bmr_rescan {
                    let r64: &[u16; 64] = a.min_ratio[base..base + 64]
                        .try_into()
                        .expect("64-pixel block");
                    meta_a.bmr = recompute_bmr_only(r64);
                }
                bmr[block] = meta_a.bmr;
                dm[block] = meta_a.dm;
                um[block] = meta_a.um;
            }
        }
        if meta_b.changed
            && let (Some(bmr), Some(dm), Some(um)) = (
                b.block_max_ratio.as_deref_mut(),
                b.block_dark_mask.as_deref_mut(),
                b.block_uv_mask.as_deref_mut(),
            )
        {
            if meta_b.full_rescan {
                let (m, d, u) = compute_block_ratio_summary(&b.min_ratio[base..base + 64]);
                bmr[block] = m;
                dm[block] = d;
                um[block] = u;
            } else {
                if meta_b.bmr_rescan {
                    let r64: &[u16; 64] = b.min_ratio[base..base + 64]
                        .try_into()
                        .expect("64-pixel block");
                    meta_b.bmr = recompute_bmr_only(r64);
                }
                bmr[block] = meta_b.bmr;
                dm[block] = meta_b.dm;
                um[block] = meta_b.um;
            }
        }
    }
    (any_a, any_b)
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "outlined short/slow single-detector fallback keeps share_single_with_tables_soa inside L1I"
)]
fn share_single_short_block_soa(
    number: FrameNumber,
    block: usize,
    base: usize,
    len: usize,
    mut rem: u64,
    before_r: &[u8],
    before_g: &[u8],
    before_b: &[u8],
    now_r: &[u8],
    now_g: &[u8],
    now_b: &[u8],
    band: &mut ShareBand<'_>,
    tables: &SharePairTables,
    uvd: &[[u64; 3]; 3],
    fifth: bool,
    bt709: bool,
    cache: &mut BeyondCache,
) -> bool {
    let mut any = false;
    let no_red = band.no_red_now;
    while rem != 0 {
        let offset = rem.trailing_zeros() as usize;
        rem &= rem - 1;
        let i = base + offset;
        let prior = [before_r[i], before_g[i], before_b[i]];
        let current = [now_r[i], now_g[i], now_b[i]];
        let ra = band.min_ratio[i];
        any |= share_pair_slow_one(
            band,
            i,
            number,
            prior,
            current,
            !no_red && band.is_red_now(i),
            ra,
            tables.min_a,
            uvd,
            fifth,
            bt709,
            tables.flat_low_a,
            &tables.clamped_red_uv_a,
            cache,
        );
    }
    if let (Some(bmr), Some(dm), Some(um)) = (
        band.block_max_ratio.as_deref_mut(),
        band.block_dark_mask.as_deref_mut(),
        band.block_uv_mask.as_deref_mut(),
    ) {
        let (m, d, u) = compute_block_ratio_summary(&band.min_ratio[base..base + len]);
        bmr[block] = m;
        dm[block] = d;
        um[block] = u;
    }
    any
}

/// Single-detector `SoA` red-share fast path reusing [`SharePairTables`] (built with
/// `(table, table)`) and the 16-wide baseline-SSE2 `SoA` block filters (`block_max_ratio`,
/// `block_dark_mask`, `block_uv_mask`, `filter_nonred_one_soa`, `share_pair_todo_nonred_soa`,
/// `share_pair_red_one_soa`). Zero heap allocations on the hot path.
#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::similar_names,
    reason = "single-detector SoA red share fast path with block summary and SSE2 ratio pruning"
)]
pub(crate) fn share_single_with_tables_soa(
    number: FrameNumber,
    before_r: &[u8],
    before_g: &[u8],
    before_b: &[u8],
    now_r: &[u8],
    now_g: &[u8],
    now_b: &[u8],
    changed_mask: Option<&[u64]>,
    band: &mut ShareBand<'_>,
    tables: &SharePairTables,
    cache: &mut BeyondCache,
) -> bool {
    let uvd = band.photometer.uvd_matrix();
    let fifth = band.distance.numerator == 1 && band.distance.denominator == 5;
    let bt709 = band.photometer.primaries() == Primaries::Bt709 && fifth;
    let min_nz = tables.min_a;
    let strict = tables.strict_a;
    let min_u8 = tables.min_a_u8;
    let fast_ok = tables.fast_16 && tables.min_ok;
    let no_red = band.no_red_now;
    let mut any = false;
    let pixels = now_r.len();
    let num_blocks = pixels.div_ceil(64);

    for block in 0..num_blocks {
        let base = block * 64;
        let len = (pixels - base).min(64);
        let mask = if let Some(masks) = changed_mask {
            masks[block]
        } else {
            let mut flags = [0_u8; 64];
            for (k, slot) in flags.iter_mut().take(len).enumerate() {
                let idx = base + k;
                #[expect(
                    clippy::needless_bitwise_bool,
                    reason = "branchless SSE2-friendly SoA change detection"
                )]
                let diff = (before_r[idx] != now_r[idx])
                    | (before_g[idx] != now_g[idx])
                    | (before_b[idx] != now_b[idx]);
                *slot = u8::from(diff);
            }
            pack_flags_64(&flags, len)
        };
        if mask == 0 {
            continue;
        }
        if !(fast_ok && len == 64) {
            any |= share_single_short_block_soa(
                number, block, base, len, mask, before_r, before_g, before_b, now_r, now_g, now_b,
                band, tables, &uvd, fifth, bt709, cache,
            );
            continue;
        }
        let pr64: &[u8; 64] = before_r[base..base + 64]
            .try_into()
            .expect("64-pixel block");
        let pg64: &[u8; 64] = before_g[base..base + 64]
            .try_into()
            .expect("64-pixel block");
        let pb64: &[u8; 64] = before_b[base..base + 64]
            .try_into()
            .expect("64-pixel block");
        let r64: &[u8; 64] = now_r[base..base + 64].try_into().expect("64-pixel block");
        let g64: &[u8; 64] = now_g[base..base + 64].try_into().expect("64-pixel block");
        let b64: &[u8; 64] = now_b[base..base + 64].try_into().expect("64-pixel block");

        let red_mask = if no_red { 0 } else { band.red_block_now(block) };
        let red_ch = mask & red_mask;
        let non_red = mask & !red_ch;

        let (bmr_init, dark_init, uv_init) = match (
            band.block_max_ratio.as_deref_mut(),
            band.block_dark_mask.as_deref_mut(),
            band.block_uv_mask.as_deref_mut(),
        ) {
            (Some(bmr), Some(dm), Some(um)) => {
                if bmr[block] == SHARE_BMR_UNINIT {
                    let (m, d, u) = compute_block_ratio_summary(&band.min_ratio[base..base + 64]);
                    bmr[block] = m;
                    dm[block] = d;
                    um[block] = u;
                }
                (bmr[block], dm[block], um[block])
            }
            _ => compute_block_ratio_summary(&band.min_ratio[base..base + 64]),
        };
        let mut meta = BlockMeta {
            bmr: bmr_init,
            dm: dark_init,
            um: uv_init,
            changed: false,
            bmr_rescan: false,
            full_rescan: false,
        };
        let bmr_q = bmr_init & !SHARE_WAS_TURNING_BIT;
        let may_have_wt = (bmr_init & SHARE_WAS_TURNING_BIT) != 0;

        if non_red != 0 {
            let mut wake = non_red & uv_init;
            let mut proven_uv = 0_u64;
            if wake != 0 && fifth {
                let (rem_u, p_u) = filter_uv_one_soa(
                    band,
                    base,
                    block,
                    r64,
                    g64,
                    b64,
                    wake,
                    min_u8,
                    tables.uv_mat_a,
                    &tables.uv_bright_a,
                    &tables.uv_dark_a,
                    tables.uv_dark_limit_a,
                    &tables.safe_uv_gb_a,
                    number,
                );
                wake = rem_u;
                proven_uv = p_u;
            }
            let non_uv = non_red & !uv_init;
            let dark_ch = non_uv & dark_init;
            if dark_ch != 0 {
                // Still-dark pixels defer `cold.continuous_from` until wake-up (`number - 1`).
                let sd = eval_still_dark_soa(r64, g64, b64, dark_ch, min_u8);
                wake |= dark_ch & !sd;
            }
            let lit = non_uv & !dark_init;
            let rem = if lit == 0 {
                0
            } else if bmr_q < SHARE_EXTREME_UV_BIT {
                if bmr_q == 0 {
                    let fail = eval_min_r_only_soa(r64, lit, min_u8);
                    let pass = lit & !fail;
                    if pass != 0 && may_have_wt {
                        clear_was_turning_block(band, base, pass, number, &mut meta);
                    }
                    wake |= fail;
                    0
                } else {
                    let bi = q_bucket(bmr_q);
                    let fail = if bmr_q == 2048 {
                        eval_gt_gb_strict_soa(r64, g64, b64, lit, strict.max(min_u8))
                    } else {
                        eval_safe_gb_soa(
                            r64,
                            g64,
                            b64,
                            lit,
                            tables.min_r_a_only[bi],
                            &tables.safe_gb_a_only[bi],
                        )
                    };
                    let pass = lit & !fail;
                    if pass != 0 && may_have_wt {
                        clear_was_turning_block(band, base, pass, number, &mut meta);
                    }
                    fail
                }
            } else {
                lit
            };
            let wt_now = (meta.bmr & SHARE_WAS_TURNING_BIT) != 0;
            let mut todo = wake;
            let mut skip_dz = false;
            if rem != 0 {
                let (f_rem, all_r_ge) = filter_nonred_one_soa(
                    band,
                    base,
                    r64,
                    g64,
                    b64,
                    rem,
                    min_u8,
                    strict,
                    &tables.lo32_a,
                    &tables.hi32_a,
                    tables.dark_exact_limit_a,
                    wt_now,
                    number,
                );
                todo |= f_rem;
                skip_dz = wake == 0 && all_r_ge;
            }
            if todo != 0 {
                any |= share_pair_todo_nonred_soa(
                    band,
                    base,
                    todo,
                    proven_uv,
                    skip_dz,
                    pr64,
                    pg64,
                    pb64,
                    r64,
                    g64,
                    b64,
                    number,
                    min_nz,
                    min_u8,
                    strict,
                    &tables.lo32_a,
                    &tables.hi32_a,
                    &tables.uvd_bt709_a,
                    &tables.safe_uv_gb_a,
                    &uvd,
                    fifth,
                    bt709,
                    tables.flat_low_a,
                    &tables.clamped_red_uv_a,
                    cache,
                    &mut meta,
                );
            }
        }
        if red_ch != 0 {
            any |= share_pair_red_one_soa(
                band,
                base,
                red_ch,
                pr64,
                pg64,
                pb64,
                r64,
                g64,
                b64,
                number,
                min_nz,
                min_u8,
                &uvd,
                fifth,
                bt709,
                tables.flat_low_a,
                &tables.clamped_red_uv_a,
                &tables.q_far_excl_a,
                cache,
                &mut meta,
            );
        }
        if meta.changed
            && let (Some(bmr), Some(dm), Some(um)) = (
                band.block_max_ratio.as_deref_mut(),
                band.block_dark_mask.as_deref_mut(),
                band.block_uv_mask.as_deref_mut(),
            )
        {
            if meta.full_rescan {
                let (m, d, u) = compute_block_ratio_summary(&band.min_ratio[base..base + 64]);
                bmr[block] = m;
                dm[block] = d;
                um[block] = u;
            } else {
                if meta.bmr_rescan {
                    let r64_mr: &[u16; 64] = band.min_ratio[base..base + 64]
                        .try_into()
                        .expect("64-pixel block");
                    meta.bmr = recompute_bmr_only(r64_mr);
                }
                bmr[block] = meta.bmr;
                dm[block] = meta.dm;
                um[block] = meta.um;
            }
        }
    }
    any
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "8-bit share history and frame inputs"
)]
pub(crate) fn detect_share_extrema_8_own(
    number: FrameNumber,
    hot: &mut [HotShare8],
    origins: &mut [FrameNumber],
    cold: &mut [ColdShare8],
    min_ratio: &mut [u16],
    before: RedPlanes<'_, [u8; 3]>,
    now: RedPlanes<'_, [u8; 3]>,
    table: &[u32; 256],
    no_red_now: bool,
    photometer: &Photometer,
    distance: ChromaticityDistance,
    changed_mask: Option<&[u64]>,
    transitions: &mut [Option<Direction>],
) -> bool {
    let mut band = ShareBand {
        hot,
        origins,
        cold,
        min_ratio,
        block_max_ratio: None,
        block_dark_mask: None,
        block_uv_mask: None,
        table,
        flags: now.saturated_red,
        prev_flags: before.saturated_red,
        flags_bits: None,
        prev_flags_bits: None,
        no_red_now,
        no_red_prev: false,
        photometer,
        distance,
        transitions,
        rise: None,
        fall: None,
    };
    let min_nonzero = table.iter().position(|&v| v > 0).unwrap_or(256);
    let strict_inc = strict_increasing_from_8(table);
    let uvd = photometer.uvd_matrix();
    let is_fifth = distance.numerator == 1 && distance.denominator == 5;
    let mut beyond_cache = BeyondCache::new();
    let mut added = false;
    for (block, (shown, seen)) in before
        .code_values
        .chunks(64)
        .zip(now.code_values.chunks(64))
        .enumerate()
    {
        let mut mask = if let Some(masks) = changed_mask {
            masks[block]
        } else {
            let mut flags = [0_u8; 64];
            for ((flag, x), y) in flags.iter_mut().zip(shown).zip(seen) {
                *flag = u8::from(x != y);
            }
            pack_flags_64(&flags, seen.len())
        };
        while mask != 0 {
            let offset = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let i = block * 64 + offset;
            let current = seen[offset];
            let now_red = !no_red_now && band.flags[i];
            let r = band.min_ratio[i];
            let q = r & !SHARE_WAS_TURNING_BIT;
            if !now_red {
                if q < SHARE_EXTREME_UV_BIT {
                    let skip = if q == 0 {
                        usize::from(current[0]) >= min_nonzero
                    } else if q <= 2_048
                        && current[0] >= strict_inc
                        && current[0] > current[1]
                        && current[0] > current[2]
                    {
                        true
                    } else {
                        let sr = u64::from(table[usize::from(current[0])]);
                        let so = u64::from(table[usize::from(current[1])])
                            + u64::from(table[usize::from(current[2])]);
                        sr * SHARE_RATIO_SCALE > u64::from(q) * so
                    };
                    if skip {
                        if r != q {
                            band.origins[i] = number - 1;
                            band.min_ratio[i] = q;
                        }
                        continue;
                    }
                } else if (SHARE_EXTREME_UV_BIT..SHARE_BMR_UNINIT).contains(&q)
                    && usize::from(current[0]) >= min_nonzero
                    && !band.prev_flags[i]
                    && within_fifth_of_quantized_uv(reduce_chroma8(table, &uvd, current), q)
                {
                    let h = band.hot[i];
                    let base_p = h.phase & PHASE_VALUE_MASK;
                    let uv_bits = q & 0x01FF;
                    if base_p == PHASE_AFTER_FALLING_COUNTERED {
                        let [sr, sg, sb] = light_8(table, current);
                        let [er, eg, eb] = light_8(table, band.cold[i].extreme);
                        if sr * (eg + eb) <= er * (sg + sb) {
                            band.cold[i].extreme = current;
                            band.cold[i].extreme_frame = number;
                            band.hot[i].phase = PHASE_AFTER_FALLING;
                            band.min_ratio[i] = SHARE_RATIO_SENTINEL;
                        }
                    } else if base_p == PHASE_AFTER_RISING {
                        band.hot[i].turning = current;
                        band.origins[i] = number;
                        band.hot[i].phase = PHASE_AFTER_RISING_COUNTERED;
                        let new_q5 = encode_q5(band.hot[i], table);
                        let wt = if new_q5 < 31 {
                            SHARE_WAS_TURNING_BIT
                        } else {
                            0
                        };
                        band.min_ratio[i] = SHARE_EXTREME_UV_BIT | (new_q5 << 9) | uv_bits | wt;
                    } else {
                        let [sr, sg, sb] = light_8(table, current);
                        let [tr, tg, tb] = light_8(table, h.turning);
                        let better = sr * (tg + tb) <= tr * (sg + sb);
                        if better {
                            band.hot[i].turning = current;
                            band.hot[i].phase = base_p;
                            band.origins[i] = number;
                            let new_q5 = encode_q5(band.hot[i], table);
                            let wt = if new_q5 < 31 {
                                SHARE_WAS_TURNING_BIT
                            } else {
                                0
                            };
                            band.min_ratio[i] = SHARE_EXTREME_UV_BIT | (new_q5 << 9) | uv_bits | wt;
                        } else {
                            if shown[offset] == h.turning {
                                band.origins[i] = number - 1;
                            }
                            if r != q {
                                band.min_ratio[i] = q;
                            }
                        }
                    }
                    continue;
                }
            } else if min_nonzero < 256 {
                static NO_UV: [u16; 256] = [u16::MAX; 256];
                static NO_FAR: [u16; 256] = [0; 256];
                let (handled, _, em) = try_red_jitter_fast(
                    &mut band.hot[i],
                    &mut band.cold[i],
                    &mut band.origins[i],
                    &mut band.min_ratio[i],
                    band.table,
                    number,
                    shown[offset],
                    current,
                    u8::try_from(min_nonzero).unwrap_or(0),
                    0,
                    &NO_UV,
                    &NO_FAR,
                    false,
                    false,
                );
                if handled {
                    if em {
                        band.emit_transition(i, Direction::Rising);
                        added = true;
                    }
                    continue;
                }
            }
            let prev_hot = band.hot[i];
            let prev_ext = if now_red {
                band.cold[i].extreme
            } else {
                [0; 3]
            };
            added |= band.advance(
                i,
                number,
                shown[offset],
                current,
                now_red,
                min_nonzero,
                &mut beyond_cache,
            );
            let new_hot = band.hot[i];
            if now_red
                && matches!(
                    new_hot.phase & PHASE_VALUE_MASK,
                    PHASE_BEFORE_RED | PHASE_AFTER_RISING | PHASE_AFTER_RISING_COUNTERED
                )
            {
                if band.cold[i].extreme != prev_ext
                    || new_hot.phase != prev_hot.phase
                    || new_hot.turning != prev_hot.turning
                    || q < SHARE_EXTREME_UV_BIT
                    || (r & SHARE_WAS_TURNING_BIT) != 0
                {
                    band.min_ratio[i] = SHARE_RATIO_SENTINEL;
                }
            } else if new_hot == prev_hot && !now_red && q < SHARE_EXTREME_UV_BIT {
                band.min_ratio[i] = if current == new_hot.turning {
                    q | SHARE_WAS_TURNING_BIT
                } else {
                    q
                };
            } else if new_hot != prev_hot
                || now_red
                || q >= SHARE_EXTREME_UV_BIT
                || r & SHARE_WAS_TURNING_BIT != 0
            {
                band.min_ratio[i] = encode_min_ratio(
                    new_hot,
                    band.cold[i].extreme,
                    current,
                    table,
                    &uvd,
                    is_fifth,
                );
            }
        }
    }
    added
}

/// Adds the red transitions between the turning points of each pixel's red
/// share. A transition is dated at the first frame that is on the other
/// side of the saturated-red test from the turning point and far enough
/// from it. `shares` names the red test the planes hold, which the shares
/// follow.
pub(crate) fn detect_share_extrema<C: CodeValues>(
    number: FrameNumber,
    states: &mut [ShareExtrema],
    before: RedPlanes<'_, C>,
    now: RedPlanes<'_, C>,
    shares: RedShares<'_>,
    distance: ChromaticityDistance,
    transitions: &mut [Option<Direction>],
) -> bool {
    let mut added = false;
    changed_pixels(before.code_values, now.code_values, |i, shown, seen| {
        let found = states[i].advance(&Sample {
            before: shown,
            now: seen,
            now_red: now.saturated_red[i],
            number,
            photometer: shares.photometer,
            test: shares.test,
            distance,
        });
        if found.is_some() {
            transitions[i] = found;
            added = true;
        }
    });
    added
}

/// Whether any changed pixel in a greyscale band has zero light in `table`.
pub(crate) fn any_changed_to_dark<C: CodeValues>(before: &[C], now: &[C], table: &[u32]) -> bool {
    let max_index = table.len() - 1;
    let mut found = false;
    changed_pixels(before, now, |_, _, seen| {
        if table[usize::from(seen[0]).min(max_index)] == 0 {
            found = true;
        }
    });
    found
}

/// Records `number` in `last_dark` for every changed pixel in a greyscale band
/// whose new sample has zero light in `table`.
pub(crate) fn record_grey_darkness<C: CodeValues>(
    number: FrameNumber,
    before: &[C],
    now: &[C],
    table: &[u32],
    last_dark: &mut [FrameNumber],
) {
    let max_index = table.len() - 1;
    changed_pixels(before, now, |i, _, seen| {
        if table[usize::from(seen[0]).min(max_index)] == 0 {
            last_dark[i] = number;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour::{Primaries, Range};
    use crate::frame::BitDepth;
    use crate::photometry::PhotometricModel;
    use crate::rule_set::ITU_R_BT1702_3;

    /// Compares eager `detect_share_extrema` from frame 1 against lazy
    /// `record_grey_darkness` + materialization on the first non-grey frame.
    fn assert_lazy_matches_eager(photometer: &Photometer, test: RedTest, frames: &[Vec<[u8; 3]>]) {
        let pixels = frames[0].len();
        let distance = ITU_R_BT1702_3.red_flash.chromaticity_distance;
        let shares = RedShares { photometer, test };
        let is_red = |rgb: [u16; 3]| match test {
            RedTest::Own => photometer.luminance_and_own_red(rgb).1,
            RedTest::Bt709 => photometer.is_red_in_bt709(rgb),
        };
        let mut eager_states = vec![ShareExtrema::default(); pixels];
        let mut lazy_states: Vec<ShareExtrema> = Vec::new();
        let mut last_dark: Vec<FrameNumber> = Vec::new();
        let mut ever_non_grey = false;

        for (idx, frame) in frames.iter().enumerate() {
            let number = u32::try_from(idx + 1).expect("frame index fits");
            let non_grey = frame.iter().any(|&[r, g, b]| r != g || g != b);
            ever_non_grey |= non_grey;
            if idx == 0 {
                continue;
            }
            let prev = &frames[idx - 1];
            let prev_red: Vec<bool> = prev.iter().map(|c| is_red(c.rgb())).collect();
            let now_red: Vec<bool> = frame.iter().map(|c| is_red(c.rgb())).collect();
            let before = RedPlanes {
                saturated_red: &prev_red,
                code_values: prev,
            };
            let now = RedPlanes {
                saturated_red: &now_red,
                code_values: frame,
            };

            let mut eager_tr = vec![None; pixels];
            let eager_any = detect_share_extrema(
                number,
                &mut eager_states,
                before,
                now,
                shares,
                distance,
                &mut eager_tr,
            );

            let mut lazy_tr = vec![None; pixels];
            let lazy_any = if ever_non_grey {
                if lazy_states.is_empty() {
                    lazy_states = if last_dark.is_empty() {
                        vec![ShareExtrema::default(); pixels]
                    } else {
                        last_dark
                            .drain(..)
                            .map(ShareExtrema::with_continuous_from)
                            .collect()
                    };
                }
                detect_share_extrema(
                    number,
                    &mut lazy_states,
                    before,
                    now,
                    shares,
                    distance,
                    &mut lazy_tr,
                )
            } else {
                if any_changed_to_dark(prev, frame, photometer.table()) {
                    if last_dark.is_empty() {
                        last_dark.resize(pixels, 0);
                    }
                    record_grey_darkness(number, prev, frame, photometer.table(), &mut last_dark);
                }
                false
            };

            assert_eq!(lazy_any, eager_any, "any mismatch at frame {number}");
            assert_eq!(lazy_tr, eager_tr, "transitions mismatch at frame {number}");
            if ever_non_grey {
                for i in 0..pixels {
                    if eager_tr[i].is_some() {
                        assert_eq!(
                            lazy_states[i].origin_frame(),
                            eager_states[i].origin_frame(),
                            "origin_frame mismatch for pixel {i} at frame {number}"
                        );
                        assert_eq!(
                            lazy_states[i].continuous_from(),
                            eager_states[i].continuous_from(),
                            "continuous_from mismatch for pixel {i} at frame {number}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn lazy_red_share_matches_eager_across_grey_dark_and_red_sequences() {
        // 7 pixels covering:
        // 0: grey -> black -> grey -> red -> grey -> red
        // 1: black -> grey -> red -> grey -> red
        // 2: grey -> grey -> red -> black -> red
        // 3: grey -> black -> grey -> grey (while other pixel turns non-grey) -> pink -> red
        // 4: black -> black -> grey -> red
        // 5: grey -> light_grey -> green -> red
        // 6: narrow-black (0) -> narrow-black (16) -> grey -> red
        let g = [128, 128, 128];
        let lg = [200, 200, 200];
        let b0 = [0, 0, 0];
        let b16 = [16, 16, 16];
        let red = [255, 0, 0];
        let pink = [200, 100, 100];
        let green = [0, 200, 0];
        let frames = vec![
            vec![g, b0, g, g, b0, g, b0],
            vec![b0, g, g, b0, b0, lg, b16],
            vec![g, g, g, lg, g, lg, g],
            vec![red, red, red, lg, red, green, red],
            vec![g, g, b0, pink, g, red, g],
            vec![red, red, red, red, red, g, red],
        ];
        for (model, range, primaries, test) in [
            (
                PhotometricModel::Srgb,
                Range::Full,
                Primaries::Bt709,
                RedTest::Own,
            ),
            (
                PhotometricModel::Bt1886,
                Range::Narrow,
                Primaries::Bt2020,
                RedTest::Own,
            ),
            (
                PhotometricModel::Bt1886,
                Range::Narrow,
                Primaries::Bt2020,
                RedTest::Bt709,
            ),
            (
                PhotometricModel::Srgb,
                Range::Full,
                Primaries::P3Cinema,
                RedTest::Bt709,
            ),
        ] {
            let photometer = Photometer::new(model, BitDepth::new(8).unwrap(), range, primaries);
            assert_lazy_matches_eager(&photometer, test, &frames);
        }
    }

    fn random_red_frames_8(pixels: usize) -> Vec<Vec<[u8; 3]>> {
        let palette: [[u8; 3]; 16] = [
            [0, 0, 0],
            [15, 15, 15],
            [16, 16, 16],
            [16, 16, 120],
            [16, 120, 16],
            [80, 80, 80],
            [200, 200, 200],
            [255, 0, 0],
            [235, 16, 16],
            [220, 40, 40],
            [220, 100, 40],
            [220, 100, 100],
            [180, 100, 100],
            [240, 16, 16],
            [100, 20, 20],
            [255, 255, 255],
        ];
        let mut seed = 0xfeed_face_cafe_babe_u64;
        let mut frames: Vec<Vec<[u8; 3]>> = Vec::new();
        for f in 0_usize..24 {
            let mut frame = vec![[0_u8; 3]; pixels];
            for (i, slot) in frame.iter_mut().enumerate() {
                if f > 0 && i / 64 == 1 && f.is_multiple_of(4) {
                    *slot = frames[f - 1][i];
                } else if f > 0 && f % 3 == 1 {
                    let mut pixel = frames[f - 1][i];
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let ch = usize::try_from(seed >> 62).expect("2 bits") % 3;
                    let pick = usize::try_from(seed >> 56).expect("byte");
                    pixel[ch] = palette[pick % palette.len()][ch];
                    *slot = pixel;
                } else {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let pick = usize::try_from(seed >> 56).expect("byte");
                    *slot = palette[pick % palette.len()];
                }
            }
            frames.push(frame);
        }
        frames
    }

    #[test]
    fn class_clamp_8_matches_classes() {
        let mut plateau = [0_u32; 256];
        for (i, light) in plateau.iter_mut().enumerate() {
            *light = u32::try_from(i.clamp(20, 240)).expect("byte");
        }
        let mut tables = vec![plateau.to_vec()];
        for (model, range) in [
            (PhotometricModel::Bt1886, Range::Narrow),
            (PhotometricModel::OfcomTable, Range::Narrow),
            (PhotometricModel::Srgb, Range::Full),
        ] {
            let photometer =
                Photometer::new(model, BitDepth::new(8).unwrap(), range, Primaries::Bt709);
            tables.push(photometer.table().to_vec());
        }
        let mut clamped = 0;
        for table in tables {
            let classes = light_classes_8(&table).expect("8-bit monotonic table");
            let Some((low, high)) = class_clamp_8(&classes) else {
                continue;
            };
            clamped += 1;
            for a in 0..=255_u8 {
                for b in 0..=255_u8 {
                    assert_eq!(
                        classes[usize::from(a)] != classes[usize::from(b)],
                        a.clamp(low, high) != b.clamp(low, high),
                    );
                }
            }
        }
        assert!(clamped >= 2);
        let mut interior = [0_u8; 256];
        for (i, class) in interior.iter_mut().enumerate() {
            *class = u8::try_from(i.min(100) + i.saturating_sub(101)).expect("byte");
        }
        assert_eq!(class_clamp_8(&interior), None);
    }

    #[test]
    fn sampled_red_matches_each_pixel_across_word_and_band_edges() {
        let photometer = Photometer::new(
            PhotometricModel::Bt1886,
            BitDepth::new(8).unwrap(),
            Range::Narrow,
            Primaries::Bt709,
        );
        let distance = ITU_R_BT1702_3.red_flash.chromaticity_distance;
        let frames = random_red_frames_8(139);
        let flags: Vec<Vec<_>> = frames
            .iter()
            .map(|codes| {
                codes
                    .iter()
                    .map(|&c| photometer.luminance_and_own_red(c.rgb()).1)
                    .collect()
            })
            .collect();
        let planes: Vec<_> = frames
            .iter()
            .zip(&flags)
            .map(|(codes, red)| RedPlanes {
                saturated_red: red,
                code_values: codes,
            })
            .collect();
        let mut actual = vec![Some(Direction::Falling); 139];
        for (number, now) in planes.iter().enumerate().skip(4) {
            for count in 0..=4 {
                let earlier: Vec<_> = planes[..number].iter().rev().copied().take(count).collect();
                let found = detect(*now, &earlier, &photometer, distance, &mut actual);
                let mut expected = Detected::default();
                for (index, &direction) in actual.iter().enumerate() {
                    let each = transition(
                        index,
                        *now,
                        &earlier,
                        &photometer,
                        None,
                        None,
                        distance,
                        &mut None,
                        &mut None,
                    );
                    assert_eq!(direction, each.map(|t| t.direction));
                    if let Some(t) = each {
                        expected.record(
                            now.saturated_red[index],
                            now.code_values[index].rgb(),
                            t.then,
                            t.against_black,
                        );
                    }
                }
                assert_eq!(found, expected);
            }
        }
    }

    #[test]
    fn fast_single_channel_8_matches_reference() {
        let pixels = 131;
        let frames = random_red_frames_8(pixels);
        let distance = ITU_R_BT1702_3.red_flash.chromaticity_distance;
        for (model, range) in [
            (PhotometricModel::Bt1886, Range::Narrow),
            (PhotometricModel::OfcomTable, Range::Narrow),
            (PhotometricModel::Srgb, Range::Full),
        ] {
            let photometer =
                Photometer::new(model, BitDepth::new(8).unwrap(), range, Primaries::Bt709);
            let classes = light_classes_8(photometer.table()).expect("8-bit monotonic table");
            let mut expected_legs = vec![ChannelLeg::default(); pixels];
            let mut actual_legs = vec![ChannelLeg::default(); pixels];
            let mut active = vec![0_u64; pixels.div_ceil(64)];
            for idx in 1..frames.len() {
                let number = u32::try_from(idx + 1).expect("frame fits");
                let prev = &frames[idx - 1];
                let curr = &frames[idx];
                let prev_red: Vec<bool> = prev
                    .iter()
                    .map(|c| photometer.luminance_and_own_red(c.rgb()).1)
                    .collect();
                let curr_red: Vec<bool> = curr
                    .iter()
                    .map(|c| photometer.luminance_and_own_red(c.rgb()).1)
                    .collect();
                let mut expected_tr = vec![None; pixels];
                let mut expected_any = false;
                for i in 0..pixels {
                    if prev[i] != curr[i]
                        && let Some(origin) = expected_legs[i].advance(
                            prev[i].rgb(),
                            curr[i].rgb(),
                            prev_red[i],
                            curr_red[i],
                            number,
                            photometer.table(),
                        )
                        && let (Some(s), Some(e)) = (
                            photometer.chromaticity(origin),
                            photometer.chromaticity(curr[i].rgb()),
                        )
                        && distance.separates(Some(s), Some(e))
                    {
                        expected_tr[i] = Some(if curr_red[i] {
                            Direction::Rising
                        } else {
                            Direction::Falling
                        });
                        expected_legs[i].marks |= ChannelLeg::EMITTED;
                        expected_any = true;
                    }
                }
                let before = RedPlanes {
                    saturated_red: &prev_red,
                    code_values: prev,
                };
                let now = RedPlanes {
                    saturated_red: &curr_red,
                    code_values: curr,
                };
                let no_red_either = !prev_red.contains(&true) && !curr_red.contains(&true);
                let mut actual_tr = vec![None; pixels];
                let actual_any = detect_single_channel(
                    number,
                    &mut actual_legs,
                    &mut active,
                    before,
                    now,
                    RedShares {
                        photometer: &photometer,
                        test: RedTest::Own,
                    },
                    Some(&classes),
                    no_red_either,
                    distance,
                    None,
                    &mut actual_tr,
                );
                assert_eq!(actual_any, expected_any);
                assert_eq!(actual_tr, expected_tr);
                for i in 0..pixels {
                    if expected_tr[i].is_some() {
                        assert_eq!(
                            actual_legs[i].origin_frame(),
                            expected_legs[i].origin_frame()
                        );
                        assert_eq!(
                            actual_legs[i].continuous_from(),
                            expected_legs[i].continuous_from()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn fast_share_extrema_8_own_matches_reference() {
        let pixels = 131;
        let mut frames = random_red_frames_8(pixels);
        frames.extend(held_colours(pixels, 2_000, 0x9E37_79B9));
        let distance = ITU_R_BT1702_3.red_flash.chromaticity_distance;
        for (model, range) in [
            (PhotometricModel::Bt1886, Range::Narrow),
            (PhotometricModel::OfcomTable, Range::Narrow),
            (PhotometricModel::Srgb, Range::Full),
        ] {
            let photometer =
                Photometer::new(model, BitDepth::new(8).unwrap(), range, Primaries::Bt709);
            let table: &[u32; 256] = photometer.table().try_into().expect("256 entries");
            let shares = RedShares {
                photometer: &photometer,
                test: RedTest::Own,
            };
            let mut expected_states = vec![ShareExtrema::default(); pixels];
            let mut last_tr = vec![0_u32; pixels];
            let mut hot = vec![HotShare8::default(); pixels];
            let mut origins = vec![0_u32; pixels];
            let mut cold = vec![ColdShare8::default(); pixels];
            let mut min_ratio = vec![SHARE_RATIO_SENTINEL; pixels];
            for idx in 1..frames.len() {
                let number = u32::try_from(idx + 1).expect("frame fits");
                let prev = &frames[idx - 1];
                let curr = &frames[idx];
                let prev_red: Vec<bool> = prev
                    .iter()
                    .map(|c| photometer.luminance_and_own_red(c.rgb()).1)
                    .collect();
                let curr_red: Vec<bool> = curr
                    .iter()
                    .map(|c| photometer.luminance_and_own_red(c.rgb()).1)
                    .collect();
                let before = RedPlanes {
                    saturated_red: &prev_red,
                    code_values: prev,
                };
                let now = RedPlanes {
                    saturated_red: &curr_red,
                    code_values: curr,
                };
                let mut expected_tr = vec![None; pixels];
                let expected_any = detect_share_extrema(
                    number,
                    &mut expected_states,
                    before,
                    now,
                    shares,
                    distance,
                    &mut expected_tr,
                );
                let no_red_now = !curr_red.contains(&true);
                let mut actual_tr = vec![None; pixels];
                let actual_any = detect_share_extrema_8_own(
                    number,
                    &mut hot,
                    &mut origins,
                    &mut cold,
                    &mut min_ratio,
                    before,
                    now,
                    table,
                    no_red_now,
                    &photometer,
                    distance,
                    None,
                    &mut actual_tr,
                );
                assert_eq!(actual_any, expected_any);
                assert_eq!(actual_tr, expected_tr);
                for i in 0..pixels {
                    if expected_tr[i].is_some() {
                        assert_eq!(origins[i], expected_states[i].origin_frame());
                        let got = cold[i].continuous_from;
                        let exp = expected_states[i].continuous_from();
                        assert!(
                            got >= exp && got < number,
                            "px={i} frame={number} got={got} exp={exp}"
                        );
                        if last_tr[i] > 0 {
                            assert_eq!(
                                last_tr[i] < got,
                                last_tr[i] < exp,
                                "px={i} frame={number} prev_tr={} got={got} exp={exp}",
                                last_tr[i]
                            );
                        }
                        last_tr[i] = number;
                    }
                }
            }
        }
    }
    fn share_test_frames(pixels: usize) -> Vec<Vec<[u8; 3]>> {
        let mut frames = Vec::new();
        for j in 0_u8..100 {
            frames.push(
                (0..pixels)
                    .map(|i| {
                        let x = u8::try_from(i % 194).unwrap();
                        let r = if i % 2 == 0 { 16 } else { 17 + x };
                        let g = 17 + x;
                        match j {
                            0..=2 => [r, g, g],
                            3..=7 => [r, g, 45 + x],
                            8..=20 => [g + 18, g, g],
                            21..=24 => [g + 19, g, g],
                            25 => [235, 16, 16],
                            26 => [16, 16, 16],
                            _ => [17 + (j * 2).abs_diff(x), 150, g],
                        }
                    })
                    .collect::<Vec<[u8; 3]>>(),
            );
        }
        frames.extend(held_colours(pixels, 200, 0x9E37_79B9));
        frames
    }

    /// Pixels that hold one colour for one to three frames and then another, and come back to
    /// the first, as in a flash, before they move on to two other colours.
    fn held_colours(pixels: usize, frames: usize, mut state: u64) -> Vec<Vec<[u8; 3]>> {
        let mut below = move |n: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            u8::try_from((state >> 20) % n).unwrap()
        };
        let mut out = vec![vec![[0_u8; 3]; pixels]; frames];
        for i in 0..pixels {
            let mut at = 0;
            while at < frames {
                let mut colour = || match below(5) {
                    0 => [16 + below(12), 16 + below(6), 16 + below(6)],
                    1 => [235 - below(100), 16 + below(30), 16 + below(30)],
                    2 | 3 => {
                        let g = 16 + below(80);
                        [g + below(16), g, g + below(8)]
                    }
                    _ => [16 + below(220), 16 + below(220), 16 + below(220)],
                };
                let pair = [colour(), colour()];
                let hold = usize::from(1 + below(3));
                let len = hold * usize::from(1 + below(8));
                for (k, frame) in out.iter_mut().skip(at).take(len).enumerate() {
                    frame[i] = pair[k / hold % 2];
                }
                at += len;
            }
        }
        out
    }

    fn check_share_histories(frames: &[Vec<[u8; 3]>]) {
        check_share_histories_of(
            [PhotometricModel::Bt1886, PhotometricModel::OfcomTable],
            frames,
        );
    }

    #[expect(
        clippy::too_many_lines,
        reason = "differential test checking share histories across photometers"
    )]
    fn check_share_histories_of(models: [PhotometricModel; 2], frames: &[Vec<[u8; 3]>]) {
        let pixels = frames[0].len();
        let distance = ITU_R_BT1702_3.red_flash.chromaticity_distance;
        let photos = models.map(|model| {
            Photometer::new(
                model,
                BitDepth::new(8).unwrap(),
                Range::Narrow,
                Primaries::Bt709,
            )
        });
        let mut states = [0, 1].map(|_| {
            (
                vec![HotShare8::default(); pixels],
                vec![0_u32; pixels],
                vec![ColdShare8::default(); pixels],
                vec![SHARE_RATIO_SENTINEL; pixels],
                vec![ShareExtrema::default(); pixels],
            )
        });
        let mut last_tr = [0, 1].map(|_| vec![0_u32; pixels]);
        for idx in 1..frames.len() {
            let number = u32::try_from(idx + 1).unwrap();
            let prev = &frames[idx - 1];
            let curr = &frames[idx];
            let prev_flags = photos.each_ref().map(|photo| {
                prev.iter()
                    .map(|c| photo.luminance_and_own_red(c.rgb()).1)
                    .collect::<Vec<_>>()
            });
            let flags = photos.each_ref().map(|photo| {
                curr.iter()
                    .map(|c| photo.luminance_and_own_red(c.rgb()).1)
                    .collect::<Vec<_>>()
            });
            let mut transitions = [0, 1].map(|_| vec![None; pixels]);
            let [mut first, mut second]: [ShareBand<'_>; 2] = [0, 1]
                .into_iter()
                .zip(states.iter_mut())
                .zip(transitions.iter_mut())
                .map(|((k, (hot, origins, cold, min_ratio, _)), tr)| ShareBand {
                    hot,
                    origins,
                    cold,
                    min_ratio,
                    block_max_ratio: None,
                    block_dark_mask: None,
                    block_uv_mask: None,
                    table: photos[k].table().try_into().unwrap(),
                    flags: &flags[k],
                    prev_flags: &prev_flags[k],
                    flags_bits: None,
                    prev_flags_bits: None,
                    no_red_now: !flags[k].contains(&true),
                    no_red_prev: !prev_flags[k].contains(&true),
                    photometer: &photos[k],
                    distance,
                    transitions: tr,
                    rise: None,
                    fall: None,
                })
                .collect::<Vec<_>>()
                .try_into()
                .ok()
                .unwrap_or_else(|| unreachable!());
            let (a, b) = share_pair(number, prev, curr, None, &mut first, &mut second);
            for k in 0..2 {
                let (_, origins, cold, _, expected_states) = &mut states[k];
                let prior: Vec<_> = prev
                    .iter()
                    .map(|c| photos[k].luminance_and_own_red(c.rgb()).1)
                    .collect();
                let mut expected = vec![None; pixels];
                let any = detect_share_extrema(
                    number,
                    expected_states,
                    RedPlanes {
                        saturated_red: &prior,
                        code_values: prev,
                    },
                    RedPlanes {
                        saturated_red: &flags[k],
                        code_values: curr,
                    },
                    RedShares {
                        photometer: &photos[k],
                        test: RedTest::Own,
                    },
                    distance,
                    &mut expected,
                );
                assert_eq!(any, [a, b][k]);
                assert_eq!(expected, transitions[k]);
                for i in 0..pixels {
                    if expected[i].is_some() {
                        assert_eq!(
                            origins[i],
                            expected_states[i].origin_frame(),
                            "det={k} px={i} frame={number}"
                        );
                        let got = cold[i].continuous_from;
                        let exp = expected_states[i].continuous_from();
                        assert!(
                            got >= exp && got < number,
                            "det={k} px={i} frame={number} got={got} exp={exp}"
                        );
                        if last_tr[k][i] > 0 {
                            assert_eq!(
                                last_tr[k][i] < got,
                                last_tr[k][i] < exp,
                                "det={k} px={i} frame={number} prev_tr={} got={got} exp={exp}",
                                last_tr[k][i]
                            );
                        }
                        last_tr[k][i] = number;
                    }
                }
            }
        }
    }

    #[test]
    fn a_red_change_starts_at_the_last_frame_of_a_held_colour() {
        use PhotometricModel::{Bt1886, OfcomTable, Pq, Srgb};
        for (models, seed) in [
            ([Bt1886, OfcomTable], 1),
            ([OfcomTable, Bt1886], 2),
            ([Bt1886, Srgb], 3),
            ([Pq, Srgb], 4),
        ] {
            check_share_histories_of(models, &held_colours(2_048, 200, seed * 0x9E37_79B9));
        }
    }

    #[test]
    fn paired_share_matches_both_scalar_histories() {
        let pixels = 1031;
        let mut frames = share_test_frames(pixels);
        let mut seed = 6_172_849_u32;
        for i in 0..500 {
            frames.push(
                (0..pixels)
                    .map(|_| {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        let [a, b, c, _] = seed.to_le_bytes();
                        match i % 41 {
                            0 | 9 | 18 => [235, 16, 16],
                            1 | 19 => [25, 225, 114],
                            8 | 10 => [235, 99, 16],
                            16 => [16; 3],
                            _ => [a, b, c],
                        }
                    })
                    .collect(),
            );
        }
        frames.extend(random_red_frames_8(pixels));
        check_share_histories(&frames);
    }

    #[test]
    fn saturated_pairs_keep_both_extremes_and_dates() {
        let pixels = 257;
        let mut frames = share_test_frames(pixels);
        for sequence in 0..32 {
            for step in 0..26 {
                let mut frame = Vec::with_capacity(pixels);
                for i in 0..pixels {
                    let key = 17 * i + 13 * sequence;
                    let noise = (key * 37 + step * 11) % 27;
                    let channel = u8::try_from(noise).unwrap();
                    let high = u8::try_from(190 + key % 44).unwrap();
                    frame.push(match step {
                        0 => [16; 3],
                        1 if (i + sequence) % 2 == 0 => [18, 200, 235],
                        2..=4 => [high, 16, 16],
                        6..=8 => [high, 38, 22],
                        12 => [high, 64, 78],
                        14..=16 => [high, 28, 22],
                        24 => [17, 210, 185],
                        25 => [235, 16, 16],
                        _ => [high, 16 + channel, 48 - channel],
                    });
                }
                frames.push(frame);
            }
        }
        frames.extend(random_red_frames_8(pixels));
        check_share_histories(&frames);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::many_single_char_names,
        reason = "differential test covering dark/zero-red/grey/non-red/EXTREME_UV/red/divergent cases"
    )]
    fn share_pair_with_tables_soa_matches_aos_bit_for_bit() {
        let depth = BitDepth::new(8).expect("8-bit");
        let photos = [
            Photometer::new(
                PhotometricModel::Bt1886,
                depth,
                Range::Narrow,
                Primaries::Bt709,
            ),
            Photometer::new(
                PhotometricModel::Srgb,
                depth,
                Range::Narrow,
                Primaries::Bt709,
            ),
        ];
        let distance = ITU_R_BT1702_3.red_flash.chromaticity_distance;
        let table_a: &[u32; 256] = photos[0].table().try_into().unwrap();
        let table_b: &[u32; 256] = photos[1].table().try_into().unwrap();
        let b_sub_a = photos[1].red_is_subset_of(&photos[0]);
        let tables = SharePairTables::new(
            table_a, table_b, &photos[0], &photos[1], distance, distance, b_sub_a,
        );

        for (pixels, use_meta) in [(256_usize, true), (256_usize, false), (263_usize, true)] {
            let blocks = pixels.div_ceil(64);
            let mut frames = share_test_frames(pixels);
            let mut seed = 0x5EED_CAFE_u32;
            for step in 0..180 {
                let mut f = Vec::with_capacity(pixels);
                for px in 0..pixels {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let [a, b, c, d] = seed.to_le_bytes();
                    let v = match (step % 19, px / 64) {
                        (0 | 4, _) => [16, 16, 16], // dark / back to dark
                        (1, 0) => [10, 200, 150],   // zero-red non-dark
                        (1, 1) => [120, 120, 120],  // exact grey
                        (2, _) => [235, 16, 16],    // saturated red
                        (3, 0) => [235, 95, 16],    // near-red non-red (EXTREME_UV)
                        (3, 1) => [220, 220, 220],  // bright grey -> fall
                        (5, _) => [128, 128, 128],  // wake to grey
                        (6, _) => [129, 129, 129],  // grey jitter
                        (7, _) => [230, 50, 20],    // divergent red between BT.1886 and sRGB
                        (8, _) if d.trailing_zeros() >= 3 => frames.last().unwrap()[px], // unchanged pixel
                        (9, _) => [20, 25, 22],    // dark exact range
                        (10, _) => [180, 100, 90], // r > g, r > b non-red
                        (11, _) => [60, 180, 170], // r < g, b ratio drop
                        _ => [a, b, c],
                    };
                    f.push(v);
                }
                frames.push(f);
            }

            let init_state = || {
                (
                    vec![HotShare8::default(); pixels],
                    vec![0_u32; pixels],
                    vec![ColdShare8::default(); pixels],
                    vec![SHARE_DARK; pixels],
                    vec![SHARE_BMR_UNINIT; blocks],
                    vec![0_u64; blocks],
                    vec![0_u64; blocks],
                )
            };
            let mut aos_states = [init_state(), init_state()];
            let mut soa_states = [init_state(), init_state()];
            let mut aos_caches = [BeyondCache::new(), BeyondCache::new()];
            let mut soa_caches = [BeyondCache::new(), BeyondCache::new()];

            let pack_red_bits = |frame: &[[u8; 3]], photo: &Photometer| -> (Vec<u64>, bool) {
                let mut bits = vec![0_u64; blocks];
                let mut any = false;
                for (i, &c) in frame.iter().enumerate() {
                    if photo.luminance_and_own_red(c.rgb()).1 {
                        bits[i >> 6] |= 1_u64 << (i & 63);
                        any = true;
                    }
                }
                (bits, any)
            };

            let mut prev_red_bits = [
                pack_red_bits(&frames[0], &photos[0]),
                pack_red_bits(&frames[0], &photos[1]),
            ];

            for (idx, pair) in frames.windows(2).enumerate() {
                let number = u32::try_from(idx + 1).unwrap();
                let prev = &pair[0];
                let curr = &pair[1];
                let mut changed = vec![0_u64; blocks];
                for i in 0..pixels {
                    if prev[i] != curr[i] {
                        changed[i >> 6] |= 1_u64 << (i & 63);
                    }
                }
                let now_red_bits = [
                    pack_red_bits(curr, &photos[0]),
                    pack_red_bits(curr, &photos[1]),
                ];

                let mut aos_rise = [vec![0_u64; blocks], vec![0_u64; blocks]];
                let mut aos_fall = [vec![0_u64; blocks], vec![0_u64; blocks]];
                let (aos_any_a, aos_any_b) = {
                    let [s0, s1] = &mut aos_states;
                    let [r0, r1] = &mut aos_rise;
                    let [f0, f1] = &mut aos_fall;
                    let [c0, c1] = &mut aos_caches;
                    let mut b0 = ShareBand {
                        hot: &mut s0.0,
                        origins: &mut s0.1,
                        cold: &mut s0.2,
                        min_ratio: &mut s0.3,
                        block_max_ratio: use_meta.then_some(&mut s0.4[..]),
                        block_dark_mask: use_meta.then_some(&mut s0.5[..]),
                        block_uv_mask: use_meta.then_some(&mut s0.6[..]),
                        table: table_a,
                        flags: &[],
                        prev_flags: &[],
                        flags_bits: Some(&now_red_bits[0].0),
                        prev_flags_bits: Some(&prev_red_bits[0].0),
                        no_red_now: !now_red_bits[0].1,
                        no_red_prev: !prev_red_bits[0].1,
                        photometer: &photos[0],
                        distance,
                        transitions: &mut [],
                        rise: Some(r0),
                        fall: Some(f0),
                    };
                    let mut b1 = ShareBand {
                        hot: &mut s1.0,
                        origins: &mut s1.1,
                        cold: &mut s1.2,
                        min_ratio: &mut s1.3,
                        block_max_ratio: use_meta.then_some(&mut s1.4[..]),
                        block_dark_mask: use_meta.then_some(&mut s1.5[..]),
                        block_uv_mask: use_meta.then_some(&mut s1.6[..]),
                        table: table_b,
                        flags: &[],
                        prev_flags: &[],
                        flags_bits: Some(&now_red_bits[1].0),
                        prev_flags_bits: Some(&prev_red_bits[1].0),
                        no_red_now: !now_red_bits[1].1,
                        no_red_prev: !prev_red_bits[1].1,
                        photometer: &photos[1],
                        distance,
                        transitions: &mut [],
                        rise: Some(r1),
                        fall: Some(f1),
                    };
                    share_pair_with_tables(
                        number,
                        prev,
                        curr,
                        Some(&changed),
                        &mut b0,
                        &mut b1,
                        &tables,
                        c0,
                        c1,
                    )
                };

                let prev_r: Vec<u8> = prev.iter().map(|c| c[0]).collect();
                let prev_g: Vec<u8> = prev.iter().map(|c| c[1]).collect();
                let prev_b: Vec<u8> = prev.iter().map(|c| c[2]).collect();
                let curr_r: Vec<u8> = curr.iter().map(|c| c[0]).collect();
                let curr_g: Vec<u8> = curr.iter().map(|c| c[1]).collect();
                let curr_b: Vec<u8> = curr.iter().map(|c| c[2]).collect();

                let mut soa_rise = [vec![0_u64; blocks], vec![0_u64; blocks]];
                let mut soa_fall = [vec![0_u64; blocks], vec![0_u64; blocks]];
                let (soa_any_a, soa_any_b) = {
                    let [s0, s1] = &mut soa_states;
                    let [r0, r1] = &mut soa_rise;
                    let [f0, f1] = &mut soa_fall;
                    let [c0, c1] = &mut soa_caches;
                    let mut b0 = ShareBand {
                        hot: &mut s0.0,
                        origins: &mut s0.1,
                        cold: &mut s0.2,
                        min_ratio: &mut s0.3,
                        block_max_ratio: use_meta.then_some(&mut s0.4[..]),
                        block_dark_mask: use_meta.then_some(&mut s0.5[..]),
                        block_uv_mask: use_meta.then_some(&mut s0.6[..]),
                        table: table_a,
                        flags: &[],
                        prev_flags: &[],
                        flags_bits: Some(&now_red_bits[0].0),
                        prev_flags_bits: Some(&prev_red_bits[0].0),
                        no_red_now: !now_red_bits[0].1,
                        no_red_prev: !prev_red_bits[0].1,
                        photometer: &photos[0],
                        distance,
                        transitions: &mut [],
                        rise: Some(r0),
                        fall: Some(f0),
                    };
                    let mut b1 = ShareBand {
                        hot: &mut s1.0,
                        origins: &mut s1.1,
                        cold: &mut s1.2,
                        min_ratio: &mut s1.3,
                        block_max_ratio: use_meta.then_some(&mut s1.4[..]),
                        block_dark_mask: use_meta.then_some(&mut s1.5[..]),
                        block_uv_mask: use_meta.then_some(&mut s1.6[..]),
                        table: table_b,
                        flags: &[],
                        prev_flags: &[],
                        flags_bits: Some(&now_red_bits[1].0),
                        prev_flags_bits: Some(&prev_red_bits[1].0),
                        no_red_now: !now_red_bits[1].1,
                        no_red_prev: !prev_red_bits[1].1,
                        photometer: &photos[1],
                        distance,
                        transitions: &mut [],
                        rise: Some(r1),
                        fall: Some(f1),
                    };
                    share_pair_with_tables_soa(
                        number,
                        &prev_r,
                        &prev_g,
                        &prev_b,
                        &curr_r,
                        &curr_g,
                        &curr_b,
                        Some(&changed),
                        &mut b0,
                        &mut b1,
                        &tables,
                        c0,
                        c1,
                    )
                };

                assert_eq!(
                    (soa_any_a, soa_any_b),
                    (aos_any_a, aos_any_b),
                    "any mismatch frame={number} pixels={pixels} use_meta={use_meta}"
                );
                assert_eq!(
                    soa_rise, aos_rise,
                    "rise mismatch frame={number} pixels={pixels} use_meta={use_meta}"
                );
                assert_eq!(
                    soa_fall, aos_fall,
                    "fall mismatch frame={number} pixels={pixels} use_meta={use_meta}"
                );
                for k in 0..2 {
                    assert_eq!(
                        soa_states[k].0, aos_states[k].0,
                        "hot mismatch det={k} frame={number} pixels={pixels} use_meta={use_meta}"
                    );
                    assert_eq!(
                        soa_states[k].1, aos_states[k].1,
                        "origins mismatch det={k} frame={number} pixels={pixels} use_meta={use_meta}"
                    );
                    for i in 0..pixels {
                        assert_eq!(
                            soa_states[k].2[i].extreme, aos_states[k].2[i].extreme,
                            "cold.extreme mismatch det={k} px={i} frame={number} pixels={pixels} use_meta={use_meta}"
                        );
                        assert_eq!(
                            soa_states[k].2[i].extreme_frame, aos_states[k].2[i].extreme_frame,
                            "cold.extreme_frame mismatch det={k} px={i} frame={number} pixels={pixels} use_meta={use_meta}"
                        );
                        assert_eq!(
                            soa_states[k].2[i].continuous_from, aos_states[k].2[i].continuous_from,
                            "cold.continuous_from mismatch det={k} px={i} frame={number} pixels={pixels} use_meta={use_meta}"
                        );
                    }
                    assert_eq!(
                        soa_states[k].3, aos_states[k].3,
                        "min_ratio mismatch det={k} frame={number} pixels={pixels} use_meta={use_meta}"
                    );
                }
                prev_red_bits = now_red_bits;
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::many_single_char_names,
        clippy::similar_names,
        reason = "differential test verifying share_single_with_tables_soa vs detect_share_extrema_8_own"
    )]
    fn share_single_with_tables_soa_matches_legacy_bit_for_bit() {
        let depth = BitDepth::new(8).expect("8-bit");
        let dist_fifth = ITU_R_BT1702_3.red_flash.chromaticity_distance;
        let dist_three_tenths = ChromaticityDistance {
            numerator: 3,
            denominator: 10,
            comparison: crate::rule_set::Comparison::OrMore,
        };
        for model in [PhotometricModel::Bt1886, PhotometricModel::Srgb] {
            let photo = Photometer::new(model, depth, Range::Narrow, Primaries::Bt709);
            let table: &[u32; 256] = photo.table().try_into().unwrap();
            for distance in [dist_fifth, dist_three_tenths] {
                let tables =
                    SharePairTables::new(table, table, &photo, &photo, distance, distance, true);
                for (pixels, use_meta) in [(256_usize, true), (256_usize, false), (263_usize, true)]
                {
                    let blocks = pixels.div_ceil(64);
                    let mut frames = share_test_frames(pixels);
                    let mut seed = 0xBEEF_4321_u32;
                    for step in 0..160 {
                        let mut f = Vec::with_capacity(pixels);
                        for px in 0..pixels {
                            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                            let [a, b, c, d] = seed.to_le_bytes();
                            let v = match (step % 17, px / 64) {
                                (0 | 4, _) => [16, 16, 16],
                                (1, 0) => [10, 200, 150],
                                (1, 1) => [120, 120, 120],
                                (2, _) => [235, 16, 16],
                                (3, 0) => [235, 95, 16],
                                (3, 1) => [220, 220, 220],
                                (5, _) => [128, 128, 128],
                                (6, _) => [129, 129, 129],
                                (7, _) => [230, 50, 20],
                                (8, _) if d.trailing_zeros() >= 3 => frames.last().unwrap()[px],
                                (9, _) => [20, 25, 22],
                                (10, _) => [180, 100, 90],
                                (11, _) => [60, 180, 170],
                                _ => [a, b, c],
                            };
                            f.push(v);
                        }
                        frames.push(f);
                    }

                    let mut ref_hot = vec![HotShare8::default(); pixels];
                    let mut ref_orig = vec![0_u32; pixels];
                    let mut ref_cold = vec![ColdShare8::default(); pixels];
                    let mut ref_mr = vec![SHARE_DARK; pixels];

                    let mut soa_hot = vec![HotShare8::default(); pixels];
                    let mut soa_orig = vec![0_u32; pixels];
                    let mut soa_cold = vec![ColdShare8::default(); pixels];
                    let mut soa_mr = vec![SHARE_DARK; pixels];
                    let mut soa_bmr = vec![SHARE_BMR_UNINIT; blocks];
                    let mut soa_dm = vec![0_u64; blocks];
                    let mut soa_um = vec![0_u64; blocks];
                    let mut cache = BeyondCache::new();

                    let red_flags = |frame: &[[u8; 3]]| -> (Vec<bool>, Vec<u64>, bool) {
                        let mut bools = vec![false; pixels];
                        let mut bits = vec![0_u64; blocks];
                        let mut any = false;
                        for (i, &c) in frame.iter().enumerate() {
                            if photo.luminance_and_own_red(c.rgb()).1 {
                                bools[i] = true;
                                bits[i >> 6] |= 1_u64 << (i & 63);
                                any = true;
                            }
                        }
                        (bools, bits, any)
                    };

                    let mut prev_red = red_flags(&frames[0]);
                    for (idx, pair) in frames.windows(2).enumerate() {
                        let number = u32::try_from(idx + 1).unwrap();
                        let prev = &pair[0];
                        let curr = &pair[1];
                        let mut changed = vec![0_u64; blocks];
                        for i in 0..pixels {
                            if prev[i] != curr[i] {
                                changed[i >> 6] |= 1_u64 << (i & 63);
                            }
                        }
                        let now_red = red_flags(curr);

                        let mut ref_tr = vec![None; pixels];
                        let ref_any = detect_share_extrema_8_own(
                            number,
                            &mut ref_hot,
                            &mut ref_orig,
                            &mut ref_cold,
                            &mut ref_mr,
                            RedPlanes {
                                saturated_red: &prev_red.0,
                                code_values: prev,
                            },
                            RedPlanes {
                                saturated_red: &now_red.0,
                                code_values: curr,
                            },
                            table,
                            !now_red.2,
                            &photo,
                            distance,
                            Some(&changed),
                            &mut ref_tr,
                        );

                        let prev_r: Vec<u8> = prev.iter().map(|c| c[0]).collect();
                        let prev_g: Vec<u8> = prev.iter().map(|c| c[1]).collect();
                        let prev_b: Vec<u8> = prev.iter().map(|c| c[2]).collect();
                        let curr_r: Vec<u8> = curr.iter().map(|c| c[0]).collect();
                        let curr_g: Vec<u8> = curr.iter().map(|c| c[1]).collect();
                        let curr_b: Vec<u8> = curr.iter().map(|c| c[2]).collect();
                        let mut soa_rise = vec![0_u64; blocks];
                        let mut soa_fall = vec![0_u64; blocks];
                        let mut band = ShareBand {
                            hot: &mut soa_hot,
                            origins: &mut soa_orig,
                            cold: &mut soa_cold,
                            min_ratio: &mut soa_mr,
                            block_max_ratio: use_meta.then_some(&mut soa_bmr[..]),
                            block_dark_mask: use_meta.then_some(&mut soa_dm[..]),
                            block_uv_mask: use_meta.then_some(&mut soa_um[..]),
                            table,
                            flags: &[],
                            prev_flags: &[],
                            flags_bits: Some(&now_red.1),
                            prev_flags_bits: Some(&prev_red.1),
                            no_red_now: !now_red.2,
                            no_red_prev: !prev_red.2,
                            photometer: &photo,
                            distance,
                            transitions: &mut [],
                            rise: Some(&mut soa_rise),
                            fall: Some(&mut soa_fall),
                        };
                        let soa_any = share_single_with_tables_soa(
                            number,
                            &prev_r,
                            &prev_g,
                            &prev_b,
                            &curr_r,
                            &curr_g,
                            &curr_b,
                            Some(&changed),
                            &mut band,
                            &tables,
                            &mut cache,
                        );

                        assert_eq!(
                            soa_any, ref_any,
                            "any mismatch model={model:?} dist={distance:?} frame={number} px={pixels} meta={use_meta}"
                        );
                        for (i, &tr) in ref_tr.iter().enumerate() {
                            let bit = 1_u64 << (i & 63);
                            let got_tr = if (soa_rise[i >> 6] & bit) != 0 {
                                Some(Direction::Rising)
                            } else if (soa_fall[i >> 6] & bit) != 0 {
                                Some(Direction::Falling)
                            } else {
                                None
                            };
                            assert_eq!(
                                got_tr, tr,
                                "tr mismatch model={model:?} dist={distance:?} frame={number} px={i} meta={use_meta}"
                            );
                            if tr.is_some() {
                                assert_eq!(soa_orig[i], ref_orig[i]);
                                assert_eq!(
                                    soa_cold[i].continuous_from,
                                    ref_cold[i].continuous_from
                                );
                            }
                        }
                        prev_red = now_red;
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::many_single_char_names,
        clippy::similar_names,
        reason = "differential test proving deferred still-dark continuous_from is 100% Cohorts-exact"
    )]
    fn still_dark_jitter_deferral_matches_eager_cohorts_bit_for_bit() {
        let depth = BitDepth::new(8).expect("8-bit");
        let dist = ITU_R_BT1702_3.red_flash.chromaticity_distance;
        let photo_a = Photometer::new(
            PhotometricModel::Bt1886,
            depth,
            Range::Narrow,
            Primaries::Bt709,
        );
        let photo_b = Photometer::new(
            PhotometricModel::OfcomTable,
            depth,
            Range::Narrow,
            Primaries::Bt709,
        );
        let table_a: &[u32; 256] = photo_a.table().try_into().unwrap();
        let table_b: &[u32; 256] = photo_b.table().try_into().unwrap();
        let tables_single =
            SharePairTables::new(table_a, table_a, &photo_a, &photo_a, dist, dist, true);
        let tables_pair =
            SharePairTables::new(table_a, table_b, &photo_a, &photo_b, dist, dist, true);

        let pixels = 256_usize;
        let blocks = pixels / 64;
        // Build an adversarial sequence exercising:
        // - initial dark jitter (0 <-> 15 <-> 16, all zero light under narrow BT.1886)
        // - held dark frames (unchanged)
        // - wake-up into grey, zero-red, and direct saturated red
        // - red -> non-red -> dark -> multi-frame dark jitter -> wake-up -> red -> non-red
        // - non-dark countered reversals (updating continuous_from = origin_frame)
        let mut frames: Vec<Vec<[u8; 3]>> = Vec::new();
        let mut seed = 0x1730_CAFE_u32;
        for step in 0..90_usize {
            let mut f = Vec::with_capacity(pixels);
            for px in 0..pixels {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let [a, b, c, d] = seed.to_le_bytes();
                let v = match px % 8 {
                    0 => match step % 15 {
                        0 => [0, 0, 0],
                        1 | 10 => [15, 15, 15],
                        2 | 9 => [16, 16, 16],
                        3 | 4 => [15, 16, 15], // jitter + held dark
                        5 | 7 | 13 => [128, 128, 128],
                        11 => [16, 15, 16],
                        _ => [235, 16, 16], // red + direct wake into saturated red (step 12)
                    },
                    1 => match step % 12 {
                        0..=3 => [15 + u8::from(step % 2 == 0), 16, 15],
                        4 => [16, 180, 16], // zero-red wake-up
                        5 | 7 => [235, 16, 16],
                        6 => [220, 120, 120],
                        8 | 9 => [16, 16, 16],
                        10 => [15, 15, 15],
                        _ => [100, 100, 100],
                    },
                    2 => match step % 10 {
                        1 | 8 => [235, 16, 16],
                        3 | 5 => [15, 15, 15],
                        4 | 6 => [16, 16, 16],
                        _ => [128, 128, 128],
                    },
                    _ => {
                        if d < 110 {
                            [
                                14 + (a & 3).min(2),
                                14 + (b & 3).min(2),
                                14 + (c & 3).min(2),
                            ]
                        } else if d < 160 {
                            [235, 16 + (b & 15), 16 + (c & 15)]
                        } else if d < 200 {
                            [120, 120, 120]
                        } else {
                            [a, b, c]
                        }
                    }
                };
                f.push(v);
            }
            frames.push(f);
        }

        let mut eager_a = vec![ShareExtrema::default(); pixels];
        let mut eager_b = vec![ShareExtrema::default(); pixels];

        let mut s_hot = vec![HotShare8::default(); pixels];
        let mut s_orig = vec![0_u32; pixels];
        let mut s_cold = vec![ColdShare8::default(); pixels];
        let mut s_mr = vec![SHARE_DARK; pixels];
        let mut s_bmr = vec![SHARE_BMR_UNINIT; blocks];
        let mut s_dm = vec![0_u64; blocks];
        let mut s_um = vec![0_u64; blocks];
        let mut s_cache = BeyondCache::new();

        let mut pa_hot = vec![HotShare8::default(); pixels];
        let mut pa_orig = vec![0_u32; pixels];
        let mut pa_cold = vec![ColdShare8::default(); pixels];
        let mut pa_mr = vec![SHARE_DARK; pixels];
        let mut pa_bmr = vec![SHARE_BMR_UNINIT; blocks];
        let mut pa_dm = vec![0_u64; blocks];
        let mut pa_um = vec![0_u64; blocks];
        let mut pa_cache = BeyondCache::new();

        let mut pb_hot = vec![HotShare8::default(); pixels];
        let mut pb_orig = vec![0_u32; pixels];
        let mut pb_cold = vec![ColdShare8::default(); pixels];
        let mut pb_mr = vec![SHARE_DARK; pixels];
        let mut pb_bmr = vec![SHARE_BMR_UNINIT; blocks];
        let mut pb_dm = vec![0_u64; blocks];
        let mut pb_um = vec![0_u64; blocks];
        let mut pb_cache = BeyondCache::new();

        // Simulate `Cohorts` history transitions under 3 window policies (full, 24-frame, 4-frame)
        // for both eager `ShareExtrema` and deferred `SoA`, proving identical observable output.
        let mut hist_eager_a = [0, 1, 2].map(|_| vec![[0_u32; 7]; pixels]);
        let mut hist_single_a = [0, 1, 2].map(|_| vec![[0_u32; 7]; pixels]);
        let mut hist_pair_a = [0, 1, 2].map(|_| vec![[0_u32; 7]; pixels]);
        let mut hist_eager_b = [0, 1, 2].map(|_| vec![[0_u32; 7]; pixels]);
        let mut hist_pair_b = [0, 1, 2].map(|_| vec![[0_u32; 7]; pixels]);

        let step_cohort = |hist: &mut [u32; 7],
                           number: FrameNumber,
                           origin: FrameNumber,
                           cf: FrameNumber,
                           from: FrameNumber,
                           merge_from: Option<FrameNumber>|
         -> bool {
            if origin < from {
                *hist = [0; 7];
                return false;
            }
            let mut merged = false;
            if hist[0] < cf.max(from) {
                *hist = [0; 7];
            } else if merge_from.is_some_and(|mf| hist[1] >= mf) {
                merged = true;
                hist[1] = hist[0];
                hist[2..].fill(0);
            } else {
                hist.copy_within(..6, 1);
            }
            hist[0] = number;
            merged
        };

        let red_flags = |photo: &Photometer, frame: &[[u8; 3]]| -> (Vec<bool>, Vec<u64>, bool) {
            let mut bools = vec![false; pixels];
            let mut bits = vec![0_u64; blocks];
            let mut any = false;
            for (i, &c) in frame.iter().enumerate() {
                if photo.luminance_and_own_red(c.rgb()).1 {
                    bools[i] = true;
                    bits[i >> 6] |= 1_u64 << (i & 63);
                    any = true;
                }
            }
            (bools, bits, any)
        };

        let mut prev_red_a = red_flags(&photo_a, &frames[0]);
        let mut prev_red_b = red_flags(&photo_b, &frames[0]);
        let mut saw_still_dark_skip = false;
        let mut saw_post_dark_transition = false;

        for (idx, pair) in frames.windows(2).enumerate() {
            let number = u32::try_from(idx + 1).unwrap();
            let prev = &pair[0];
            let curr = &pair[1];
            let mut changed = vec![0_u64; blocks];
            for i in 0..pixels {
                if prev[i] != curr[i] {
                    changed[i >> 6] |= 1_u64 << (i & 63);
                }
            }
            let now_red_a = red_flags(&photo_a, curr);
            let now_red_b = red_flags(&photo_b, curr);

            let mut exp_tr_a = vec![None; pixels];
            let exp_any_a = detect_share_extrema(
                number,
                &mut eager_a,
                RedPlanes {
                    saturated_red: &prev_red_a.0,
                    code_values: prev,
                },
                RedPlanes {
                    saturated_red: &now_red_a.0,
                    code_values: curr,
                },
                RedShares {
                    photometer: &photo_a,
                    test: RedTest::Own,
                },
                dist,
                &mut exp_tr_a,
            );
            let mut exp_tr_b = vec![None; pixels];
            let exp_any_b = detect_share_extrema(
                number,
                &mut eager_b,
                RedPlanes {
                    saturated_red: &prev_red_b.0,
                    code_values: prev,
                },
                RedPlanes {
                    saturated_red: &now_red_b.0,
                    code_values: curr,
                },
                RedShares {
                    photometer: &photo_b,
                    test: RedTest::Own,
                },
                dist,
                &mut exp_tr_b,
            );

            let prev_r: Vec<u8> = prev.iter().map(|c| c[0]).collect();
            let prev_g: Vec<u8> = prev.iter().map(|c| c[1]).collect();
            let prev_b: Vec<u8> = prev.iter().map(|c| c[2]).collect();
            let curr_r: Vec<u8> = curr.iter().map(|c| c[0]).collect();
            let curr_g: Vec<u8> = curr.iter().map(|c| c[1]).collect();
            let curr_b: Vec<u8> = curr.iter().map(|c| c[2]).collect();

            let s_cold_cf_before: Vec<FrameNumber> =
                s_cold.iter().map(|c| c.continuous_from).collect();
            let s_was_dark: Vec<bool> = s_hot.iter().map(|h| h.phase == PHASE_DARK).collect();

            let mut s_rise = vec![0_u64; blocks];
            let mut s_fall = vec![0_u64; blocks];
            let mut s_band = ShareBand {
                hot: &mut s_hot,
                origins: &mut s_orig,
                cold: &mut s_cold,
                min_ratio: &mut s_mr,
                block_max_ratio: Some(&mut s_bmr),
                block_dark_mask: Some(&mut s_dm),
                block_uv_mask: Some(&mut s_um),
                table: table_a,
                flags: &[],
                prev_flags: &[],
                flags_bits: Some(&now_red_a.1),
                prev_flags_bits: Some(&prev_red_a.1),
                no_red_now: !now_red_a.2,
                no_red_prev: !prev_red_a.2,
                photometer: &photo_a,
                distance: dist,
                transitions: &mut [],
                rise: Some(&mut s_rise),
                fall: Some(&mut s_fall),
            };
            let s_any = share_single_with_tables_soa(
                number,
                &prev_r,
                &prev_g,
                &prev_b,
                &curr_r,
                &curr_g,
                &curr_b,
                Some(&changed),
                &mut s_band,
                &tables_single,
                &mut s_cache,
            );

            // Verify still-dark jitter pixels did NOT dirty `cold.continuous_from`!
            for i in 0..pixels {
                let is_ch = (changed[i >> 6] >> (i & 63)) & 1 != 0;
                if is_ch && s_was_dark[i] && s_hot[i].phase == PHASE_DARK {
                    assert_eq!(
                        s_cold[i].continuous_from, s_cold_cf_before[i],
                        "still-dark pixel {i} wrote cold.continuous_from at frame {number}"
                    );
                    saw_still_dark_skip = true;
                }
            }

            let mut pa_rise = vec![0_u64; blocks];
            let mut pa_fall = vec![0_u64; blocks];
            let mut pb_rise = vec![0_u64; blocks];
            let mut pb_fall = vec![0_u64; blocks];
            let (p_any_a, p_any_b) = {
                let mut ba = ShareBand {
                    hot: &mut pa_hot,
                    origins: &mut pa_orig,
                    cold: &mut pa_cold,
                    min_ratio: &mut pa_mr,
                    block_max_ratio: Some(&mut pa_bmr),
                    block_dark_mask: Some(&mut pa_dm),
                    block_uv_mask: Some(&mut pa_um),
                    table: table_a,
                    flags: &[],
                    prev_flags: &[],
                    flags_bits: Some(&now_red_a.1),
                    prev_flags_bits: Some(&prev_red_a.1),
                    no_red_now: !now_red_a.2,
                    no_red_prev: !prev_red_a.2,
                    photometer: &photo_a,
                    distance: dist,
                    transitions: &mut [],
                    rise: Some(&mut pa_rise),
                    fall: Some(&mut pa_fall),
                };
                let mut bb = ShareBand {
                    hot: &mut pb_hot,
                    origins: &mut pb_orig,
                    cold: &mut pb_cold,
                    min_ratio: &mut pb_mr,
                    block_max_ratio: Some(&mut pb_bmr),
                    block_dark_mask: Some(&mut pb_dm),
                    block_uv_mask: Some(&mut pb_um),
                    table: table_b,
                    flags: &[],
                    prev_flags: &[],
                    flags_bits: Some(&now_red_b.1),
                    prev_flags_bits: Some(&prev_red_b.1),
                    no_red_now: !now_red_b.2,
                    no_red_prev: !prev_red_b.2,
                    photometer: &photo_b,
                    distance: dist,
                    transitions: &mut [],
                    rise: Some(&mut pb_rise),
                    fall: Some(&mut pb_fall),
                };
                share_pair_with_tables_soa(
                    number,
                    &prev_r,
                    &prev_g,
                    &prev_b,
                    &curr_r,
                    &curr_g,
                    &curr_b,
                    Some(&changed),
                    &mut ba,
                    &mut bb,
                    &tables_pair,
                    &mut pa_cache,
                    &mut pb_cache,
                )
            };

            assert_eq!(s_any, exp_any_a, "single any mismatch frame={number}");
            assert_eq!(p_any_a, exp_any_a, "pair_a any mismatch frame={number}");
            assert_eq!(p_any_b, exp_any_b, "pair_b any mismatch frame={number}");

            let policies = [
                (1_u32, None),
                (
                    number.saturating_sub(24).max(1),
                    Some(number.saturating_sub(3).max(1)),
                ),
                (number.saturating_sub(4).max(1), None),
            ];
            for i in 0..pixels {
                let bit = 1_u64 << (i & 63);
                let tr_from = |r: &[u64], f: &[u64]| -> Option<Direction> {
                    if (r[i >> 6] & bit) != 0 {
                        Some(Direction::Rising)
                    } else if (f[i >> 6] & bit) != 0 {
                        Some(Direction::Falling)
                    } else {
                        None
                    }
                };
                assert_eq!(tr_from(&s_rise, &s_fall), exp_tr_a[i]);
                assert_eq!(tr_from(&pa_rise, &pa_fall), exp_tr_a[i]);
                assert_eq!(tr_from(&pb_rise, &pb_fall), exp_tr_b[i]);
                if exp_tr_a[i].is_some() {
                    saw_post_dark_transition |= s_cold[i].continuous_from > 0;
                    assert_eq!(s_orig[i], eager_a[i].origin_frame());
                    assert_eq!(pa_orig[i], eager_a[i].origin_frame());
                    for (pi, &(from, mf)) in policies.iter().enumerate() {
                        let me = step_cohort(
                            &mut hist_eager_a[pi][i],
                            number,
                            eager_a[i].origin_frame(),
                            eager_a[i].continuous_from(),
                            from,
                            mf,
                        );
                        let ms = step_cohort(
                            &mut hist_single_a[pi][i],
                            number,
                            s_orig[i],
                            s_cold[i].continuous_from,
                            from,
                            mf,
                        );
                        let mp = step_cohort(
                            &mut hist_pair_a[pi][i],
                            number,
                            pa_orig[i],
                            pa_cold[i].continuous_from,
                            from,
                            mf,
                        );
                        assert_eq!((ms, hist_single_a[pi][i]), (me, hist_eager_a[pi][i]));
                        assert_eq!((mp, hist_pair_a[pi][i]), (me, hist_eager_a[pi][i]));
                    }
                }
                if exp_tr_b[i].is_some() {
                    assert_eq!(pb_orig[i], eager_b[i].origin_frame());
                    for (pi, &(from, mf)) in policies.iter().enumerate() {
                        let me = step_cohort(
                            &mut hist_eager_b[pi][i],
                            number,
                            eager_b[i].origin_frame(),
                            eager_b[i].continuous_from(),
                            from,
                            mf,
                        );
                        let mp = step_cohort(
                            &mut hist_pair_b[pi][i],
                            number,
                            pb_orig[i],
                            pb_cold[i].continuous_from,
                            from,
                            mf,
                        );
                        assert_eq!((mp, hist_pair_b[pi][i]), (me, hist_eager_b[pi][i]));
                    }
                }
            }
            prev_red_a = now_red_a;
            prev_red_b = now_red_b;
        }

        assert!(saw_still_dark_skip, "expected still-dark jitter frames");
        assert!(
            saw_post_dark_transition,
            "expected transitions after dark breaks"
        );
    }
}
