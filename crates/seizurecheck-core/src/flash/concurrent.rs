//! The WCAG area exception for two separated bursts, see
//! `docs/adr/0282-bound-wcag-area-for-sequential-bursts.md`.

use std::collections::VecDeque;

use super::clock::FrameNumber;
use super::counting::Bounds;
use crate::bands::{Bands, same};
use crate::conversion::CodeValues;
use crate::photometry::component_changed;
use crate::rule_set::{AreaLimit, FlashRule};

/// The bounding rectangle of every change in displayed RGB, including changes
/// that did not reach a flash threshold. A partial rectangle already over the
/// area limit suffices to rule out a small rectangle for this picture.
pub(crate) fn changed_bounds<C: CodeValues>(
    width: usize,
    first_row: usize,
    before: &[C],
    now: &[C],
    light: &[u32],
    too_large: impl Fn(Bounds) -> bool,
) -> Option<Bounds> {
    let mut changed: Option<Bounds> = None;
    for (y, (old, new)) in before
        .chunks_exact(width)
        .zip(now.chunks_exact(width))
        .enumerate()
    {
        if same(old, new) {
            continue;
        }
        let moved = |(a, b): (&C, &C)| {
            let (a, b) = (a.rgb(), b.rgb());
            (0..3).any(|channel| component_changed(light, a[channel], b[channel]))
        };
        let mut pairs = old.iter().zip(new);
        let Some(left) = pairs.clone().position(moved) else {
            continue;
        };
        let right = pairs
            .rposition(moved)
            .expect("the row has a change in light")
            + 1;
        let top = u32::try_from(first_row + y).expect("frame height fits u32");
        let row = Bounds {
            left: u32::try_from(left).expect("frame width fits u32"),
            right: u32::try_from(right).expect("frame width fits u32"),
            top,
            bottom: top + 1,
        };
        let bounds = changed.map_or(row, |prior| prior.union(row));
        if too_large(bounds) {
            return Some(bounds);
        }
        changed = Some(bounds);
    }
    changed
}

/// Mask-accelerated 8-bit [`changed_bounds`] over `SoA` `(r, g, b)` planes using precomputed
/// 64-pixel `changed_mask` bitsets. Skips unchanged 64-pixel blocks in O(1) and scans only
/// changed pixels from row edges inward.
#[expect(
    clippy::too_many_arguments,
    clippy::similar_names,
    reason = "SoA prev/now RGB planes, geometry, change mask, transfer LUT, and early-out predicate"
)]
pub(crate) fn changed_bounds_masked_8_soa(
    width: usize,
    first_row: usize,
    before_r: &[u8],
    before_g: &[u8],
    before_b: &[u8],
    now_r: &[u8],
    now_g: &[u8],
    now_b: &[u8],
    changed_mask: &[u64],
    light: &[u32; 256],
    too_large: impl Fn(Bounds) -> bool,
) -> Option<Bounds> {
    let rows = before_r.len() / width;
    let light_diff = |i: usize| -> bool {
        light[usize::from(before_r[i])] != light[usize::from(now_r[i])]
            || light[usize::from(before_g[i])] != light[usize::from(now_g[i])]
            || light[usize::from(before_b[i])] != light[usize::from(now_b[i])]
    };
    if !width.is_multiple_of(64) {
        let mut changed: Option<Bounds> = None;
        for y in 0..rows {
            let row0 = y * width;
            let Some(left) = (0..width).find(|&x| light_diff(row0 + x)) else {
                continue;
            };
            let right = (left..width)
                .rev()
                .find(|&x| light_diff(row0 + x))
                .expect("the row has a change in light")
                + 1;
            let top = u32::try_from(first_row + y).expect("frame height fits u32");
            let row = Bounds {
                left: u32::try_from(left).expect("frame width fits u32"),
                right: u32::try_from(right).expect("frame width fits u32"),
                top,
                bottom: top + 1,
            };
            let bounds = changed.map_or(row, |prior| prior.union(row));
            if too_large(bounds) {
                return Some(bounds);
            }
            changed = Some(bounds);
        }
        return changed;
    }
    let blocks_per_row = width / 64;
    let mut changed: Option<Bounds> = None;
    for (y, row_masks) in changed_mask.chunks_exact(blocks_per_row).enumerate() {
        let row0 = y * width;
        let mut left = None;
        'find_left: for (bx, &m0) in row_masks.iter().enumerate() {
            let mut m = m0;
            if m == 0 {
                continue;
            }
            let base = bx * 64;
            while m != 0 {
                let k = m.trailing_zeros() as usize;
                m &= m - 1;
                let x = base + k;
                if light_diff(row0 + x) {
                    left = Some(x);
                    break 'find_left;
                }
            }
        }
        let Some(left) = left else {
            continue;
        };
        let mut right = left;
        'find_right: for (bx, &m0) in row_masks.iter().enumerate().rev() {
            let mut m = m0;
            if m == 0 {
                continue;
            }
            let base = bx * 64;
            if base + 63 < left {
                break;
            }
            while m != 0 {
                let k = 63 - (m.leading_zeros() as usize);
                m &= !(1_u64 << k);
                let x = base + k;
                if x <= left {
                    break 'find_right;
                }
                if light_diff(row0 + x) {
                    right = x;
                    break 'find_right;
                }
            }
        }
        let top = u32::try_from(first_row + y).expect("frame height fits u32");
        let row = Bounds {
            left: u32::try_from(left).expect("frame width fits u32"),
            right: u32::try_from(right + 1).expect("frame width fits u32"),
            top,
            bottom: top + 1,
        };
        let bounds = changed.map_or(row, |prior| prior.union(row));
        if too_large(bounds) {
            return Some(bounds);
        }
        changed = Some(bounds);
    }
    changed
}

/// O(1)-per-64px-word [`changed_bounds`] directly from a row-aligned `light_changed_mask`
/// (`width % 64 == 0`), where bit `x & 63` of `row_masks[x >> 6]` is 1 iff at least one RGB
/// channel's photometric light changed (`table[prev] != table[now]`).
///
/// Sound ONLY when the photometry's `light_classes_8` clamp range matches the `sc_clamp_low`
/// used to construct `light_changed_mask` (i.e. `class_clamp_8 == Some((low, 255))`).
pub(crate) fn changed_bounds_from_mask_64(
    width: usize,
    first_row: usize,
    light_changed_mask: &[u64],
    too_large: impl Fn(Bounds) -> bool,
) -> Option<Bounds> {
    debug_assert!(width.is_multiple_of(64));
    let blocks_per_row = width / 64;
    debug_assert!(light_changed_mask.len().is_multiple_of(blocks_per_row));
    let mut changed: Option<Bounds> = None;
    for (y, row_masks) in light_changed_mask.chunks_exact(blocks_per_row).enumerate() {
        let Some(left_bx) = row_masks.iter().position(|&m| m != 0) else {
            continue;
        };
        let left = left_bx * 64 + row_masks[left_bx].trailing_zeros() as usize;
        let right_bx = left_bx
            + row_masks[left_bx..]
                .iter()
                .rposition(|&m| m != 0)
                .expect("left_bx is non-zero");
        let right = right_bx * 64 + (63 - row_masks[right_bx].leading_zeros() as usize);
        let top = u32::try_from(first_row + y).expect("frame height fits u32");
        let row = Bounds {
            left: u32::try_from(left).expect("frame width fits u32"),
            right: u32::try_from(right + 1).expect("frame width fits u32"),
            top,
            bottom: top + 1,
        };
        let bounds = changed.map_or(row, |prior| prior.union(row));
        if too_large(bounds) {
            return Some(bounds);
        }
        changed = Some(bounds);
    }
    changed
}

/// Each entry stores the last frame of a run of identical rectangles. Holds
/// add no entry. Storage covers the counting second and its sampled lookback.
#[derive(Debug)]
pub(crate) struct SmallBursts {
    limit: AreaLimit,
    region_pixels: u64,
    changes: VecDeque<(FrameNumber, Bounds)>,
    /// Earliest possible motion of each sampled transition still counted.
    sampled: VecDeque<(FrameNumber, FrameNumber)>,
    /// The newest RGB change that the retained rectangles cannot cover.
    uncovered_through: FrameNumber,
    last_gradual: FrameNumber,
    within_limit: bool,
    /// A failure just after the exemption ends can come from an earlier
    /// count even if an unrelated pixel changes now. See ADR 0457.
    pub(crate) previously_within_limit: bool,
}

impl SmallBursts {
    pub(crate) fn for_rule(rule: &FlashRule, pixels: u64) -> Option<[Self; 2]> {
        rule.bounds_concurrent_area()
            .then(|| std::array::from_fn(|_| Self::new(rule.area, pixels)))
    }

    fn new(limit: AreaLimit, region_pixels: u64) -> Self {
        Self {
            limit,
            region_pixels,
            changes: VecDeque::new(),
            sampled: VecDeque::new(),
            uncovered_through: 0,
            last_gradual: 0,
            within_limit: true,
            previously_within_limit: true,
        }
    }

    fn too_large(&self, bounds: Bounds) -> bool {
        let pixels = u64::from(bounds.right - bounds.left) * u64::from(bounds.bottom - bounds.top);
        self.limit.is_exceeded(pixels, self.region_pixels)
    }

    /// Keep the full lookback of any sampled transition in this second.
    /// A gradual change between extrema can start arbitrarily far back.
    pub(crate) fn include_sources(
        &mut self,
        number: FrameNumber,
        window_from: FrameNumber,
        sampled_from: Option<FrameNumber>,
        gradual: bool,
    ) -> FrameNumber {
        if gradual {
            self.last_gradual = number;
        }
        while self
            .sampled
            .front()
            .is_some_and(|(at, _)| *at < window_from)
        {
            self.sampled.pop_front();
        }
        if let Some(from) = sampled_from {
            self.sampled.push_back((number, from));
        }
        self.sampled
            .front()
            .map_or(window_from, |&(_, from)| from.min(window_from))
    }

    pub(crate) fn picture_changes<C: CodeValues>(
        &self,
        bands: &Bands,
        before: &[C],
        now: &[C],
        light: &[u32],
    ) -> Option<Bounds> {
        let jobs = bands.of(before).zip(bands.of(now)).enumerate().collect();
        bands
            .run(jobs, |(index, (old, new))| {
                changed_bounds(
                    bands.width(),
                    Bands::first_row(index),
                    old,
                    new,
                    light,
                    |b| self.too_large(b),
                )
            })
            .into_iter()
            .flatten()
            .reduce(Bounds::union)
    }

    pub(crate) fn observe(
        &mut self,
        number: FrameNumber,
        window_from: FrameNumber,
        changed: Option<Bounds>,
    ) {
        while self
            .changes
            .front()
            .is_some_and(|(end, _)| *end < window_from)
        {
            let (end, _) = self.changes.pop_front().expect("the front exists");
            self.uncovered_through = self.uncovered_through.max(end);
        }
        if let Some(bounds) = changed {
            if self.too_large(bounds) {
                self.uncovered_through = number;
                self.changes.clear();
            } else if let Some((end, _)) = self.changes.back_mut().filter(|(_, b)| *b == bounds) {
                *end = number;
            } else {
                self.changes.push_back((number, bounds));
            }
        }
        self.previously_within_limit = self.within_limit;
        self.within_limit = self.uncovered_through < window_from && self.fit_two_rectangles();
    }

    /// A gradual luminance transition blocks only the seconds that count it.
    /// Sampled lookback extends the RGB coverage, not the count itself.
    pub(crate) fn covers(&self, window_from: FrameNumber) -> bool {
        self.within_limit && self.last_gradual < window_from
    }

    /// Take the longest prefix whose union fits. Any valid first group ends
    /// no later, so shrinking its second group to the remaining suffix still fits.
    fn fit_two_rectangles(&self) -> bool {
        let mut current: Option<Bounds> = None;
        let mut split = false;
        for &(_, bounds) in &self.changes {
            let union = current.map_or(bounds, |prior| prior.union(bounds));
            if self.too_large(union) {
                if split {
                    return false;
                }
                split = true;
                current = Some(bounds);
            } else {
                current = Some(union);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule_set::WCAG_2_3_1;

    #[test]
    fn every_certified_window_bounds_the_overlap_of_pixel_activity() {
        // All four-frame sequences of change masks on three pixels. A
        // two-pixel rectangle fits. The separated end pixels test the gap
        // inside a rectangle, including when only those two pixels move.
        let bands = Bands::new(3);
        for sequence in 0..8_u32.pow(4) {
            for start in 0..4 {
                let mut bursts = SmallBursts::new(WCAG_2_3_1.luminance_flash.area, 8);
                let mut before = [[0; 3]; 3];
                let mut masks = Vec::new();
                for frame in 0..4 {
                    let mask = (sequence >> (3 * frame)) & 7;
                    let mut now = before;
                    for (x, pixel) in now.iter_mut().enumerate() {
                        if mask & (1 << x) != 0 {
                            pixel[0] ^= 1;
                        }
                    }
                    // The final observation advances the count window,
                    // including when the picture itself stayed still.
                    let from = if frame == 3 { start + 1 } else { 1 };
                    let changed =
                        bursts.picture_changes::<[u16; 3]>(&bands, &before, &now, &[0, 1]);
                    bursts.observe(frame + 1, from, changed);
                    before = now;
                    if frame >= start {
                        masks.push(mask);
                    }
                }
                let small = |group: &[u32]| {
                    let pixels = group.iter().fold(0, |union, &mask| union | mask);
                    pixels & 5 != 5
                };
                let any_split = (0..=masks.len()).any(|i| small(&masks[..i]) && small(&masks[i..]));
                assert_eq!(bursts.within_limit, any_split, "{sequence} from {start}");
                if any_split {
                    for t in 0..masks.len() {
                        let spans = (0..3)
                            .filter(|x| {
                                masks[..=t].iter().any(|m| m & (1 << x) != 0)
                                    && masks[t..].iter().any(|m| m & (1 << x) != 0)
                            })
                            .count();
                        assert!(spans <= 2);
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        reason = "exhaustive 256x256 clamp proof plus randomized 64-case differential test"
    )]
    fn changed_bounds_from_mask_64_matches_soa_for_narrow_bt1886_and_ofcom() {
        use crate::colour::{Primaries, Range};
        use crate::flash::red::{class_clamp_8, light_classes_8};
        use crate::frame::BitDepth;
        use crate::photometry::{Photometer, PhotometricModel};

        let bt = Photometer::new(
            PhotometricModel::Bt1886,
            BitDepth::new(8).unwrap(),
            Range::Narrow,
            Primaries::Bt709,
        );
        let ofcom = Photometer::new(
            PhotometricModel::OfcomTable,
            BitDepth::new(8).unwrap(),
            Range::Narrow,
            Primaries::Bt709,
        );
        let t_bt: &[u32; 256] = bt.table().try_into().unwrap();
        let t_ofcom: &[u32; 256] = ofcom.table().try_into().unwrap();
        let c_bt = light_classes_8(t_bt).unwrap();
        let c_ofcom = light_classes_8(t_ofcom).unwrap();
        let (low_bt, hi_bt) = class_clamp_8(&c_bt).unwrap();
        let (low_ofcom, hi_ofcom) = class_clamp_8(&c_ofcom).unwrap();
        assert_eq!((low_bt, hi_bt), (low_ofcom, hi_ofcom));
        assert_eq!(hi_bt, 255);
        let low = low_bt;

        // Exhaustive 256x256 proof that clamped byte inequality == table inequality for BOTH tables.
        for a in 0..=255_u8 {
            for b in 0..=255_u8 {
                let clamped = a.max(low) != b.max(low);
                assert_eq!(t_bt[usize::from(a)] != t_bt[usize::from(b)], clamped);
                assert_eq!(t_ofcom[usize::from(a)] != t_ofcom[usize::from(b)], clamped);
            }
        }

        // Differential test across 2-row 256px tiles with sub-black noise (0..=16),
        // empty rows, single-pixel changes, wide spans, and early-out `too_large`.
        let width = 256_usize;
        let rows = 4_usize;
        let len = width * rows;
        let bpr = width / 64;
        let mut seed = 0x517c_c1b7_2722_0a95_u64;
        let mut next = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            seed
        };

        for case in 0..64 {
            let mut pr = vec![10_u8; len];
            let mut pg = vec![10_u8; len];
            let mut pb = vec![10_u8; len];
            let mut nr = vec![10_u8; len];
            let mut ng = vec![10_u8; len];
            let mut nb = vec![10_u8; len];

            // Inject sub-black RGB noise (0..=low) everywhere that must NOT trigger light change.
            for i in 0..len {
                pr[i] = (next() % u64::from(low + 1)) as u8;
                pg[i] = (next() % u64::from(low + 1)) as u8;
                pb[i] = (next() % u64::from(low + 1)) as u8;
                nr[i] = (next() % u64::from(low + 1)) as u8;
                ng[i] = (next() % u64::from(low + 1)) as u8;
                nb[i] = (next() % u64::from(low + 1)) as u8;
            }
            if case > 0 {
                let n_edits = (case % 7) + 1;
                for _ in 0..n_edits {
                    let y = (next() as usize) % rows;
                    let x = (next() as usize) % width;
                    let idx = y * width + x;
                    let val = low + 1 + ((next() as u8) % (255 - low));
                    match next() % 3 {
                        0 => nr[idx] = val,
                        1 => ng[idx] = val,
                        _ => nb[idx] = val,
                    }
                }
            }

            let mut changed_mask = vec![0_u64; rows * bpr];
            let mut light_changed_mask = vec![0_u64; rows * bpr];
            for y in 0..rows {
                for bx in 0..bpr {
                    let mut ch = 0_u64;
                    let mut lch = 0_u64;
                    for k in 0..64 {
                        let i = y * width + bx * 64 + k;
                        if pr[i] != nr[i] || pg[i] != ng[i] || pb[i] != nb[i] {
                            ch |= 1_u64 << k;
                        }
                        if pr[i].max(low) != nr[i].max(low)
                            || pg[i].max(low) != ng[i].max(low)
                            || pb[i].max(low) != nb[i].max(low)
                        {
                            lch |= 1_u64 << k;
                        }
                    }
                    changed_mask[y * bpr + bx] = ch;
                    light_changed_mask[y * bpr + bx] = lch;
                }
            }

            for max_area in [0_u64, 32, 200, u64::MAX] {
                let too_large = |b: Bounds| {
                    u64::from(b.right - b.left) * u64::from(b.bottom - b.top) > max_area
                };
                let fast = changed_bounds_from_mask_64(width, 10, &light_changed_mask, too_large);
                let ref_bt = changed_bounds_masked_8_soa(
                    width,
                    10,
                    &pr,
                    &pg,
                    &pb,
                    &nr,
                    &ng,
                    &nb,
                    &changed_mask,
                    t_bt,
                    too_large,
                );
                let ref_ofcom = changed_bounds_masked_8_soa(
                    width,
                    10,
                    &pr,
                    &pg,
                    &pb,
                    &nr,
                    &ng,
                    &nb,
                    &changed_mask,
                    t_ofcom,
                    too_large,
                );
                assert_eq!(
                    fast, ref_bt,
                    "BT.1886 mismatch case={case} max_area={max_area}"
                );
                assert_eq!(
                    fast, ref_ofcom,
                    "Ofcom mismatch case={case} max_area={max_area}"
                );
            }
        }
    }
}
